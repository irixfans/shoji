extern crate std;
use std::boxed::Box;
use std::vec;
use std::vec::Vec;

use super::*;

const BUS: u32 = 0x2000_0000;
const RATE_OF_CODE: [u32; 16] = [48000, 24000, 12000, 9600, 32000, 16000, 8000, 96000, 44100, 22050, 11025, 88200, 176400, 0, 192000, 64000];

/// The EEPROM image the board is assumed to carry: the Revolution 7.1 subsystem pair, CCS04 to CCS07, and the converter pins as
/// outputs with the clock and selects idle high and the mute line low. Made up for the tests; the real image was never captured.
const IMAGE: [u8; EEPROM_BYTES] =
    [0x36, 0x30, 0x14, 0x12, 0x13, 0x02, 0x43, 0x80, 0x01, 0x01, 0x7a, 0x00, 0x40, 0x85, 0xff, 0xbf, 0x72, 0x00, 0x00];

/// A software ICE1724 that follows the chips register contract for what the driver touches: the GPIO pins with their write mask
/// and direction, the two AKM write frames decoded from them, the I2C port and EEPROM, and the playback and first record engines
/// counting a ring down. Time only moves in `stall_us`, and the record count may be read only two sample frames after the start,
/// as the datasheet says. The tests show the driver keeps to that contract, not that the chip does.
struct Fake {
    ccs: [u8; 0x20],
    mt: [u8; 0x80],
    /// Every write as `(space, offset, bytes, value, time in us)`.
    writes: Vec<(Space, u32, u8, u32, u64)>,
    reads: Vec<(Space, u32)>,
    now: u64,
    eeprom: Option<Vec<u8>>,
    /// Reads of CCS13 that still show busy.
    busy: u32,
    stuck_busy: bool,
    pins: u32,
    frame: [(u32, u32); 2],
    /// Completed frames as `(chip address, register, value)`, and the refused ones.
    frames: Vec<(u32, u32, u8)>,
    rejects: u32,
    ak4381: [u8; 5],
    ak4355: [u8; 11],
    mem: *mut u8,
    play: Engine,
    record: Engine,
    /// The AC-link codec: whether it answers, and the register writes it took.
    codec_ready: bool,
    ac97: Vec<(u8, u16)>,
}

#[derive(Default, Clone, Copy)]
struct Engine {
    addr: u32,
    count: u32,
    pos: u32,
    started_at: Option<u64>,
}

impl Fake {
    fn new(mem: *mut u8) -> Self {
        let mut f = Fake {
            ccs: [0; 0x20],
            mt: [0; 0x80],
            writes: Vec::new(),
            reads: Vec::new(),
            now: 0,
            eeprom: None,
            busy: 0,
            stuck_busy: false,
            pins: 0,
            frame: [(0, 0); 2],
            frames: Vec::new(),
            rejects: 0,
            ak4381: [0; 5],
            ak4355: [0; 11],
            mem,
            play: Engine::default(),
            record: Engine::default(),
            codec_ready: true,
            ac97: Vec::new(),
        };
        // reset values (registers.toml)
        f.ccs[0x01] = 0xfe;
        f.ccs[0x04] = 0x0f;
        f.ccs[0x06] = 0x01;
        f.ccs[0x07] = 0x01;
        f.ccs[0x16] = 0xff;
        f.ccs[0x17] = 0xff;
        f.ccs[0x1f] = 0xff;
        f.mt[0x03] = 0xff;
        f.pins = f.read_pins();
        f
    }

    fn with_eeprom(mut self, image: &[u8]) -> Self {
        let mut e = vec![0xffu8; 256];
        e[..image.len()].copy_from_slice(image);
        self.eeprom = Some(e);
        self.ccs[0x13] = 0x80;
        self
    }

    fn dir(&self) -> u32 {
        u32::from_le_bytes([self.ccs[0x18], self.ccs[0x19], self.ccs[0x1a], 0]) & 0x7f_ffff
    }

    fn data(&self) -> u32 {
        u32::from_le_bytes([self.ccs[0x14], self.ccs[0x15], self.ccs[0x1e] & 0x7f, 0])
    }

    /// An output drives its data bit, an input reads its pull-up.
    fn read_pins(&self) -> u32 {
        (self.data() & self.dir()) | (0x7f_ffff & !self.dir())
    }

    fn rate(&self) -> u32 {
        RATE_OF_CODE[(self.mt[0x01] & 0xf) as usize]
    }

    fn decode_pins(&mut self) {
        let (old, new) = (self.pins, self.read_pins());
        self.pins = new;
        let rise = new & converter::CCLK != 0 && old & converter::CCLK == 0;
        for (port, cs) in [converter::SELECTS & 0x20, converter::SELECTS & 0x40].into_iter().enumerate() {
            let (was, now) = (old & cs == 0, new & cs == 0);
            if rise && was && now {
                let (n, w) = self.frame[port];
                self.frame[port] = (n + 1, w << 1 | (new & converter::CDOUT != 0) as u32);
            }
            if now && !was {
                self.frame[port] = (0, 0);
            } else if was && !now {
                self.latch(port);
            }
        }
    }

    fn latch(&mut self, port: usize) {
        let (n, w) = self.frame[port];
        let chip = if port == 0 { 1 } else { 3 };
        let (head, reg, v) = (w >> 8 & 0xff, (w >> 8) & 0x1f, w as u8);
        if n == 0 {
            return;
        }
        if n != 16 || head >> 6 != chip || head & 0x20 == 0 {
            self.rejects += 1;
            return;
        }
        let slot = if port == 0 { self.ak4381.get_mut(reg as usize) } else { self.ak4355.get_mut(reg as usize) };
        match slot {
            Some(s) => *s = v,
            None => self.rejects += 1,
        }
        self.frames.push((chip, reg, v));
    }

    fn engine_byte(&mut self, off: u32) -> Option<u8> {
        let (e, rec, o) = match off {
            0x10..=0x17 => (self.play, false, off - 0x10),
            0x20..=0x27 => (self.record, true, off - 0x20),
            _ => return None,
        };
        Some(match o {
            0..=3 => (e.addr >> (8 * o)) as u8,
            4..=7 => {
                let left = e.count - e.pos;
                if rec {
                    let at = e.started_at.expect("a record count read with the engine stopped");
                    assert!(self.now - at >= 2_000_000 / self.rate() as u64, "the record position is valid only after two sample frames");
                }
                (left >> (8 * (o - 4))) as u8
            }
            _ => 0,
        })
    }

    /// The playback engine moves `n` dwords out of the ring.
    fn play_dwords(&mut self, n: u32) -> Vec<u32> {
        assert!(self.mt[0x18] & 1 != 0, "the engine plays only while started");
        let base = ((self.play.addr - BUS) / 4) as usize;
        let mut out = Vec::new();
        for _ in 0..n {
            let at = base + self.play.pos as usize;
            out.push(unsafe { core::ptr::read_volatile(self.mem.cast::<u32>().add(at)) });
            self.play.pos = (self.play.pos + 1) % (self.play.count + 1);
        }
        out
    }

    /// The record engine stores the words of `src` into its ring.
    fn record_dwords(&mut self, src: &[u32]) {
        assert!(self.mt[0x18] & 2 != 0, "the engine records only while started");
        let base = ((self.record.addr - BUS) / 4) as usize;
        for &w in src {
            unsafe { core::ptr::write_volatile(self.mem.cast::<u32>().add(base + self.record.pos as usize), w) };
            self.record.pos = (self.record.pos + 1) % (self.record.count + 1);
        }
    }

    fn write_byte(&mut self, space: Space, off: u32, v: u8) {
        match space {
            Space::Ccs => match off {
                0x10 => {
                    self.ccs[0x10] = v;
                    if let (Some(e), true) = (&self.eeprom, v >> 1 == 0x50 && v & 1 == 0) {
                        self.ccs[0x12] = e[self.ccs[0x11] as usize];
                        self.busy = 3;
                    }
                }
                0x14 | 0x15 | 0x1e => {
                    let m = self.ccs[if off == 0x1e { 0x1f } else { off as usize + 2 }];
                    let old = self.ccs[off as usize];
                    self.ccs[off as usize] = (old & m) | (v & !m);
                    self.decode_pins();
                }
                0x16 | 0x17 | 0x18 | 0x19 | 0x1a | 0x1f => {
                    self.ccs[off as usize] = v;
                    self.decode_pins();
                }
                0x13 => {}
                _ => self.ccs[off as usize] = v,
            },
            Space::Mt => {
                self.mt[off as usize] = v;
                if off == 5 && v & 0x30 != 0 {
                    let data = u16::from_le_bytes([self.mt[6], self.mt[7]]);
                    self.ac97.push((self.mt[4], data));
                    self.mt[5] = v & !0x30;
                }
                let now = self.now;
                if off == 0x18 {
                    for (e, bit) in [(&mut self.play, 1u8), (&mut self.record, 2)] {
                        match (v & bit != 0, e.started_at.is_some()) {
                            (true, false) => e.started_at = Some(now),
                            (false, true) => e.started_at = None,
                            _ => {}
                        }
                    }
                }
                match off {
                    0x10..=0x13 => self.play.addr = u32::from_le_bytes([self.mt[0x10], self.mt[0x11], self.mt[0x12], self.mt[0x13]]),
                    0x14..=0x16 => {
                        self.play.count = u32::from_le_bytes([self.mt[0x14], self.mt[0x15], self.mt[0x16] & 7, 0]);
                        self.play.pos = 0;
                    }
                    0x20..=0x23 => self.record.addr = u32::from_le_bytes([self.mt[0x20], self.mt[0x21], self.mt[0x22], self.mt[0x23]]),
                    0x24 | 0x25 => {
                        self.record.count = u32::from_le_bytes([self.mt[0x24], self.mt[0x25], 0, 0]);
                        self.record.pos = 0;
                    }
                    // write-1-to-clear
                    0x1a => {}
                    _ => {}
                }
            }
        }
    }

    fn read_byte(&mut self, space: Space, off: u32) -> u8 {
        self.reads.push((space, off));
        match space {
            Space::Ccs => match off {
                0x13 => {
                    let busy = self.stuck_busy || self.busy > 0;
                    self.busy = self.busy.saturating_sub(1);
                    (self.ccs[0x13] & 0x80) | busy as u8
                }
                0x14 | 0x15 | 0x1e => (self.read_pins() >> (8 * match off { 0x14 => 0, 0x15 => 1, _ => 2 })) as u8,
                _ => self.ccs[off as usize],
            },
            Space::Mt if off == 5 => self.mt[5] & !0x08 | if self.codec_ready { 0x08 } else { 0 },
            Space::Mt => self.engine_byte(off).unwrap_or(self.mt[off as usize]),
        }
    }
}

impl Regs for Fake {
    fn read(&mut self, space: Space, off: u32, bytes: u8) -> u32 {
        (0..bytes as u32).fold(0, |a, i| a | (self.read_byte(space, off + i) as u32) << (8 * i))
    }

    fn write(&mut self, space: Space, off: u32, bytes: u8, v: u32) {
        self.writes.push((space, off, bytes, v, self.now));
        for i in 0..bytes as u32 {
            self.write_byte(space, off + i, (v >> (8 * i)) as u8);
        }
    }

    fn stall_us(&mut self, us: u32) {
        self.now += us as u64;
    }
}

/// A ring of host memory the fake engine and the driver share.
struct Mem(Box<[u32]>);

impl Mem {
    fn new(dwords: usize) -> Mem {
        Mem(vec![0xdead_beef; dwords].into_boxed_slice())
    }

    fn dma(&mut self) -> Dma {
        Dma { va: self.0.as_mut_ptr().cast(), bus: BUS }
    }
}

fn chip_with(mem: &mut Mem, image: Option<&[u8]>) -> Chip<Fake> {
    let f = Fake::new(mem.0.as_mut_ptr().cast());
    Chip::new(match image {
        Some(i) => f.with_eeprom(i),
        None => f,
    })
}

fn started(mem: &mut Mem) -> Chip<Fake> {
    let mut c = chip_with(mem, Some(&IMAGE));
    assert_eq!(c.init(SUBSYSTEM_REVOLUTION), Ok(ConfigSource::Eeprom));
    c.regs().writes.clear();
    c.regs().frames.clear();
    c
}

fn wrote(c: &mut Chip<Fake>, space: Space, off: u32) -> Vec<(u8, u32)> {
    c.regs().writes.iter().filter(|w| w.0 == space && w.1 == off).map(|w| (w.2, w.3)).collect()
}

#[test]
fn rate_table_snaps_as_the_shipped_driver_does() {
    // every row's own rate, just below each limit, and the limits themselves
    let rows = [
        (8000, 6), (9600, 3), (11025, 10), (12000, 2), (16000, 5), (22050, 9), (24000, 1),
        (32000, 4), (44100, 8), (48000, 0), (64000, 15), (88200, 11), (96000, 7), (176400, 12), (192000, 14),
    ];
    for (hz, code) in rows {
        assert_eq!(snap_rate(hz), Some((hz, code)), "{hz}");
        assert_eq!(RATE_OF_CODE[code as usize], hz, "the code is the datasheet's");
    }
    assert_eq!(snap_rate(8799), Some((8000, 6)));
    assert_eq!(snap_rate(8800), Some((9600, 3)));
    assert_eq!(snap_rate(45000), Some((44100, 8)));
    assert_eq!(snap_rate(46050), Some((48000, 0)));
    assert_eq!(snap_rate(184199), Some((176400, 12)));
    assert_eq!(snap_rate(184200), Some((192000, 14)));
    assert_eq!(snap_rate(500_000), Some((192000, 14)));
    assert_eq!(snap_rate(1), Some((8000, 6)));
    assert_eq!(snap_rate(0), None);
    // code 13 is never produced
    for hz in (1..250_000).step_by(37) {
        assert_ne!(snap_rate(hz).unwrap().1, 13);
    }
}

#[test]
fn samples_are_left_justified_in_32_bit_words() {
    assert_eq!(word_from_i16(0x1234), 0x1234_0000);
    assert_eq!(word_from_i16(-1), 0xffff_0000);
    assert_eq!(word_from_i24(0x12_3456), 0x1234_5600);
    assert_eq!(word_from_i24(-1), 0xffff_ff00);
    assert_eq!(i24_from_word(0xffff_ff00), -1);
    assert_eq!(i24_from_word(0x8000_0000), -0x80_0000);
    assert_eq!(i16_from_word(word_from_i16(i16::MIN)), i16::MIN);
    assert_eq!(i16_from_word(0x1234_5600), 0x1234);
}

#[test]
fn init_copies_the_eeprom_into_the_controller_in_the_shipped_order() {
    let mut m = Mem::new(16);
    let mut c = chip_with(&mut m, Some(&IMAGE));
    assert_eq!(c.init(SUBSYSTEM_REVOLUTION), Ok(ConfigSource::Eeprom));
    let f = c.regs();
    assert_eq!(&f.ccs[4..8], &IMAGE[6..10]);
    assert_eq!(f.dir(), 0x40007a);
    assert_eq!([f.ccs[0x16], f.ccs[0x17], f.ccs[0x1f]], [0x85, 0xff, 0xbf]);
    // CCS04..07, then the direction, the mask, the data
    let order: Vec<(Space, u32)> = f.writes.iter().map(|w| (w.0, w.1)).filter(|w| w.0 == Space::Ccs && [4, 5, 6, 7, 0x18, 0x16, 0x1f, 0x14, 0x1e].contains(&w.1)).collect();
    let first = |off: u32| order.iter().position(|w| w.1 == off).unwrap();
    assert!(first(4) < first(5) && first(5) < first(6) && first(6) < first(7) && first(7) < first(0x18));
    assert!(first(0x18) < first(0x16) && first(0x16) < first(0x1f) && first(0x1f) < first(0x14) && first(0x14) < first(0x1e));
    // the direction is one dword store, as is the shipped driver's, and a delay separates the groups
    let dir = f.writes.iter().find(|w| w.1 == 0x18).unwrap();
    assert_eq!((dir.2, dir.3), (4, 0x40007a));
    let mask = f.writes.iter().find(|w| w.1 == 0x16).unwrap();
    assert!(mask.4 >= dir.4 + 10);
    assert_eq!(c.analog_channels(), 8);
}

#[test]
fn init_without_an_eeprom_writes_sane_defaults() {
    let mut m = Mem::new(16);
    let mut c = chip_with(&mut m, None);
    assert_eq!(c.init(SUBSYSTEM_REVOLUTION), Ok(ConfigSource::Defaults));
    let f = c.regs();
    assert_eq!(&f.ccs[4..8], &[0x43, 0x80, 0x01, 0x01]);
    // the converter pins are outputs and writable; nothing else is
    assert_eq!(f.dir(), converter::PINS);
    let mask = f.ccs[0x16] as u32 | (f.ccs[0x17] as u32) << 8 | (f.ccs[0x1f] as u32 & 0x7f) << 16;
    assert_eq!(mask, !converter::PINS & 0x7f_ffff);
    assert_eq!(f.rejects, 0);
    assert_eq!(c.analog_channels(), 8);
}

#[test]
fn a_blank_or_stuck_eeprom_is_no_eeprom() {
    let mut m = Mem::new(16);
    let mut c = chip_with(&mut m, Some(&[0xff; EEPROM_BYTES]));
    assert_eq!(c.init(SUBSYSTEM_REVOLUTION), Ok(ConfigSource::Defaults));
    let mut c = chip_with(&mut m, Some(&IMAGE));
    c.regs().stuck_busy = true;
    assert_eq!(c.init(SUBSYSTEM_REVOLUTION), Ok(ConfigSource::Defaults));
    assert!(c.regs().now >= 10 * 10_000, "the busy bit was polled for a bounded time");
}

#[test]
fn eeprom_bytes_are_read_after_the_byte_address_is_set() {
    let mut m = Mem::new(16);
    let mut c = chip_with(&mut m, Some(&IMAGE));
    c.init(SUBSYSTEM_REVOLUTION).unwrap();
    let w: Vec<(u32, u32)> = c.regs().writes.iter().filter(|w| w.1 == 0x10 || w.1 == 0x11).map(|w| (w.1, w.3)).collect();
    assert_eq!(w.len(), 2 * EEPROM_BYTES);
    for (i, pair) in w.chunks(2).enumerate() {
        assert_eq!(pair, [(0x11, i as u32), (0x10, 0xa0)]);
    }
}

#[test]
fn another_board_gets_the_four_ac97_registers_and_no_converter_frames() {
    let mut m = Mem::new(16);
    let mut c = chip_with(&mut m, Some(&IMAGE));
    assert_eq!(c.init(0x1724), Ok(ConfigSource::Eeprom));
    assert_eq!(c.variant(), Variant::Ac97);
    let f = c.regs();
    assert_eq!(f.ac97, [(0x18, 0x0808), (0x1a, 0), (0x0e, 0x8040), (0x1c, 0)]);
    assert!(f.frames.is_empty() && f.rejects == 0);
    assert_eq!(c.rate(), 48_000);
}

#[test]
fn the_ac97_board_without_an_eeprom_gets_only_the_shipped_default() {
    let mut m = Mem::new(16);
    let mut c = chip_with(&mut m, None);
    assert_eq!(c.init(0x1724), Ok(ConfigSource::Defaults));
    let w: Vec<(Space, u32)> = c.regs().writes.iter().filter(|w| w.0 == Space::Ccs).map(|w| (w.0, w.1)).collect();
    assert_eq!(w, [(Space::Ccs, 4)]);
    assert_eq!(c.regs().ccs[4], 0x40);
    assert_eq!(c.analog_channels(), 2);
}

#[test]
fn an_ac97_codec_that_never_answers_ends_init_with_a_timeout() {
    let mut m = Mem::new(16);
    let mut c = chip_with(&mut m, Some(&IMAGE));
    c.regs().codec_ready = false;
    assert_eq!(c.init(0x1724), Err(Error::Ac97Timeout));
    assert!(c.regs().ac97.is_empty());
}

#[test]
fn the_ac97_board_takes_48_khz_only() {
    let mut m = Mem::new(16);
    let mut c = chip_with(&mut m, Some(&IMAGE));
    c.init(0x1724).unwrap();
    c.regs().writes.clear();
    assert_eq!(c.set_rate(44_100), Err(Error::BadRate));
    assert_eq!(c.set_rate(48_000), Ok(48_000));
    assert!(c.regs().writes.is_empty());
}

#[test]
fn init_programs_both_converters_and_leaves_them_unmuted() {
    let mut m = Mem::new(16);
    let mut c = chip_with(&mut m, Some(&IMAGE));
    c.init(SUBSYSTEM_REVOLUTION).unwrap();
    let f = c.regs();
    assert_eq!(f.rejects, 0);
    let front: Vec<(u32, u8)> = f.frames.iter().filter(|x| x.0 == 1).map(|x| (x.1, x.2)).collect();
    assert_eq!(front, [(0, 0x0c), (1, 3), (2, 0), (3, 0xff), (4, 0xff), (0, 0x0f)]);
    let surround: Vec<(u32, u8)> = f.frames.iter().filter(|x| x.0 == 3).map(|x| (x.1, x.2)).collect();
    assert_eq!(surround.len(), 12);
    assert_eq!(surround[0], (1, 0x02), "reset and soft mute first");
    assert_eq!(*surround.last().unwrap(), (1, 0x01), "run last");
    assert_eq!(f.ak4381, [0x0f, 3, 0, 0xff, 0xff]);
    assert_eq!(f.ak4355[2], 14);
    assert_eq!(&f.ak4355[4..10], &[0xff; 6]);
    // pin 22 set is normal operation; the clock and selects idle high
    assert_ne!(f.pins & 1 << 22, 0);
    assert_eq!(f.pins & (converter::CCLK | converter::SELECTS), converter::CCLK | converter::SELECTS);
    assert_eq!(c.rate(), 48_000);
}

#[test]
fn a_frame_is_clocked_as_the_shipped_driver_sends_it() {
    let mut m = Mem::new(16);
    let mut c = started(&mut m);
    c.set_attenuation(0, 0x80);
    let f = c.regs();
    assert_eq!(f.frames, [(1, 3, 0x80)]);
    assert_eq!(f.rejects, 0);
    // 16 bits, each a clock fall, the data, a clock rise a microsecond apart, bracketed by the select
    let pins: Vec<u32> = f.writes.iter().filter(|w| w.1 == 0x14).map(|w| w.3).collect();
    assert_eq!(pins.len(), 2 + 16 * 3 + 1);
    assert_eq!(pins[0] & (converter::CCLK | converter::CDOUT), converter::CCLK, "data low and clock high first");
    assert_eq!(pins[1] & 0x20, 0, "the front select is asserted");
    assert_ne!(pins[1] & 0x40, 0, "the surround select is not");
    assert_eq!(*pins.last().unwrap() & converter::SELECTS, converter::SELECTS, "released last");
    let times: Vec<u64> = f.writes.iter().filter(|w| w.1 == 0x14).map(|w| w.4).collect();
    assert_eq!(times[times.len() - 1] - times[2], 16 * 3, "a microsecond between every edge");
}

#[test]
fn the_rate_sets_the_code_the_clock_ratio_and_the_converter_speed() {
    let mut m = Mem::new(16);
    let mut c = started(&mut m);
    c.regs().mt[0x02] = 0x04; // a bit the driver must leave alone
    assert_eq!(c.set_rate(96_000), Ok(96_000));
    {
        let f = c.regs();
        assert_eq!(f.mt[0x01], 7);
        assert_eq!(f.mt[0x02], 0x04);
        assert_eq!((f.ak4381[1], f.ak4355[2]), (11, 30));
    }
    assert_eq!(c.set_rate(192_001), Ok(192_000));
    {
        let f = c.regs();
        assert_eq!((f.mt[0x01], f.mt[0x02]), (14, 0x0c));
        assert_eq!((f.ak4381[1], f.ak4355[2]), (19, 46));
    }
    assert_eq!(c.set_rate(44_100), Ok(44_100));
    let f = c.regs();
    assert_eq!((f.mt[0x01], f.mt[0x02]), (8, 0x04));
    assert_eq!((f.ak4381[1], f.ak4355[2]), (3, 14));
    assert_eq!(f.rejects, 0);
}

#[test]
fn a_rate_change_pulses_the_converter_reset_and_reloads_them() {
    let mut m = Mem::new(16);
    let mut c = started(&mut m);
    c.set_rate(32_000).unwrap();
    let f = c.regs();
    let pulse: Vec<&(Space, u32, u8, u32, u64)> = f.writes.iter().filter(|w| w.0 == Space::Mt && w.1 == 5).collect();
    assert_eq!(pulse.iter().map(|w| w.3).collect::<Vec<_>>(), [0x80, 0x00]);
    assert!(pulse[1].4 >= pulse[0].4 + 10);
    // the converters are written after the pulse
    assert!(f.writes.iter().position(|w| w.1 == 0x14).unwrap() > f.writes.iter().position(|w| w.0 == Space::Mt && w.1 == 5).unwrap());
    assert_eq!(f.frames.len(), 6 + 12);
}

#[test]
fn the_same_rate_writes_nothing_and_zero_is_refused() {
    let mut m = Mem::new(16);
    let mut c = started(&mut m);
    assert_eq!(c.set_rate(48_000), Ok(48_000));
    assert_eq!(c.set_rate(50_000), Ok(48_000), "snapped to the rate already set");
    assert!(c.regs().writes.is_empty());
    assert_eq!(c.set_rate(0), Err(Error::BadRate));
}

#[test]
fn the_rate_does_not_change_while_a_stream_runs() {
    let mut m = Mem::new(64);
    let mut c = started(&mut m);
    let d = m.dma();
    c.begin_play(d, 64 * 4, 8).unwrap();
    assert_eq!(c.set_rate(96_000), Err(Error::Busy));
    c.end_play();
    assert_eq!(c.set_rate(96_000), Ok(96_000));
}

#[test]
fn no_interrupt_or_reset_register_is_ever_written() {
    let mut m = Mem::new(64);
    let mut c = chip_with(&mut m, Some(&IMAGE));
    c.init(SUBSYSTEM_REVOLUTION).unwrap();
    let d = m.dma();
    c.begin_play(d, 64 * 4, 8).unwrap();
    c.take_errors();
    c.end_play();
    c.set_rate(88_200).unwrap();
    // CCS00 soft reset, CCS01 and CCS02 interrupt mask and status, CCS1C power down; MT00 status, MT03 mask, MT1B pause, MT00..03
    for w in &c.regs().writes {
        let bad = match w.0 {
            Space::Ccs => matches!(w.1, 0 | 1 | 2 | 0x1c),
            Space::Mt => matches!(w.1, 0 | 3 | 0x1b),
        };
        assert!(!bad, "{:?} {:#x}", w.0, w.1);
    }
}

#[test]
fn playback_programs_the_ring_and_starts_the_engine() {
    let mut m = Mem::new(1024);
    let mut c = started(&mut m);
    let d = m.dma();
    assert_eq!(c.begin_play(d, 1024 * 4, 8), Ok(()));
    assert_eq!(wrote(&mut c, Space::Mt, 0x19), [(1, 0)]);
    assert_eq!(wrote(&mut c, Space::Mt, 0x10), [(4, BUS)]);
    assert_eq!(wrote(&mut c, Space::Mt, 0x14), [(4, 1023)]);
    assert_eq!(wrote(&mut c, Space::Mt, 0x18), [(1, 1)]);
    assert!(m.0.iter().all(|&w| w == 0), "the ring is cleared");
    // a second start is refused
    assert_eq!(c.begin_play(d, 1024 * 4, 8), Err(Error::Running));
}

#[test]
fn a_stereo_stream_gives_the_other_slots_up() {
    // 96 dwords is a whole number of frames of 2, 4 and 6 channels
    let mut m = Mem::new(96);
    let mut c = started(&mut m);
    let d = m.dma();
    c.begin_play(d, 96 * 4, 2).unwrap();
    assert_eq!(wrote(&mut c, Space::Mt, 0x19), [(1, 3)]);
    c.end_play();
    c.begin_play(d, 96 * 4, 6).unwrap();
    assert_eq!(wrote(&mut c, Space::Mt, 0x19).last(), Some(&(1, 1)));
    c.end_play();
    c.begin_play(d, 96 * 4, 4).unwrap();
    assert_eq!(wrote(&mut c, Space::Mt, 0x19).last(), Some(&(1, 2)));
    c.end_play();
    assert_eq!(c.begin_play(d, 96 * 4, 3), Err(Error::BadChannels));
    assert_eq!(c.begin_play(d, 96 * 4, 0), Err(Error::BadChannels));
}

#[test]
fn played_samples_reach_the_engine_as_24_bit_words() {
    let mut m = Mem::new(8 * 4);
    let mut c = started(&mut m);
    let d = m.dma();
    c.begin_play(d, 8 * 4 * 4, 8).unwrap();
    for i in 0..4u64 {
        let s: Vec<i16> = (0..8).map(|k| (i as i16 + 1) * 100 + k as i16 - 400).collect();
        c.put_frame(i, &s);
    }
    let words = c.regs().play_dwords(32);
    for i in 0..4usize {
        for k in 0..8usize {
            let want = ((i as i16 + 1) * 100 + k as i16 - 400) as u16 as u32;
            assert_eq!(words[i * 8 + k], want << 16);
            assert_eq!(words[i * 8 + k] & 0xffff, 0, "the low 16 bits of a 24-bit word hold no sample");
        }
    }
    // an index past the ring wraps
    c.put_frame(4, &[7; 8]);
    assert_eq!(unsafe { core::ptr::read_volatile(d.va.cast::<u32>()) }, 7 << 16);
}

#[test]
fn the_played_frame_count_follows_the_count_register_across_wraps() {
    let mut m = Mem::new(8 * 16);
    let mut c = started(&mut m);
    let d = m.dma();
    assert_eq!(c.frames_played(), 0, "no stream, no frames");
    c.begin_play(d, 8 * 16 * 4, 8).unwrap();
    assert_eq!(c.frames_played(), 0);
    c.regs().play_dwords(8 * 5);
    assert_eq!(c.frames_played(), 5);
    c.regs().play_dwords(8 * 10);
    assert_eq!(c.frames_played(), 15);
    c.regs().play_dwords(8 * 3);
    assert_eq!(c.frames_played(), 18, "past the end of the ring");
    c.regs().play_dwords(8 * 14);
    assert_eq!(c.frames_played(), 32, "the position came round to the start again");
}

#[test]
fn a_count_beyond_the_ring_reads_as_the_start() {
    let mut m = Mem::new(16);
    let mut c = started(&mut m);
    let d = m.dma();
    c.begin_play(d, 16 * 4, 2).unwrap();
    c.regs().play_dwords(6);
    assert_eq!(c.frames_played(), 3);
    // the count register reads more than the ring holds (a glitch, or the engine reloading): the start, not a wild position
    c.regs().play.count = 99;
    c.regs().play.pos = 0;
    assert_eq!(c.frames_played(), 8, "moved on from the last look to the start of the ring");
}

#[test]
fn start_and_stop_are_read_modify_write_of_the_start_register() {
    let mut m = Mem::new(64);
    let mut c = started(&mut m);
    let d = m.dma();
    c.begin_play(d, 32 * 4, 8).unwrap();
    c.begin_record(Dma { bus: BUS + 0x1000, ..d }, 32 * 4).unwrap();
    c.end_play();
    c.end_record();
    let v: Vec<u32> = wrote(&mut c, Space::Mt, 0x18).iter().map(|w| w.1).collect();
    assert_eq!(v, [1, 3, 2, 0]);
    // stopping a stream that is not running writes nothing
    c.regs().writes.clear();
    c.end_play();
    c.end_record();
    assert!(c.regs().writes.is_empty());
}

#[test]
fn record_programs_the_ring_and_waits_two_frames_before_the_position_is_read() {
    let mut m = Mem::new(64);
    let mut c = started(&mut m);
    let d = m.dma();
    c.regs().now = 1_000_000;
    c.begin_record(d, 64 * 4).unwrap();
    assert_eq!(wrote(&mut c, Space::Mt, 0x20), [(4, BUS)]);
    assert_eq!(wrote(&mut c, Space::Mt, 0x24), [(2, 63)], "a halfword count");
    assert_eq!(wrote(&mut c, Space::Mt, 0x18), [(1, 2)]);
    let start = c.regs().record.started_at.unwrap();
    // the fake panics if the count is read before two sample frames; this read is the proof
    assert_eq!(c.frames_recorded(), 0);
    assert!(c.regs().now - start >= 2_000_000 / 48_000);
}

#[test]
fn recorded_samples_come_back_as_16_bit_frames_and_the_count_wraps() {
    let mut m = Mem::new(2 * 8);
    let mut c = started(&mut m);
    let d = m.dma();
    c.begin_record(d, 2 * 8 * 4).unwrap();
    // five frames of a left ramp and a right ramp, 24-bit words
    let src: Vec<u32> = (0..5).flat_map(|i| [word_from_i24(0x1000 * (i + 1)), word_from_i24(-0x1000 * (i + 1))]).collect();
    c.regs().record_dwords(&src);
    assert_eq!(c.frames_recorded(), 5);
    assert_eq!(c.get_frame(0), (0x10, -0x10));
    assert_eq!(c.get_frame(4), (0x50, -0x50));
    // the ring is eight frames: five more wrap it
    c.regs().record_dwords(&[0u32; 10]);
    assert_eq!(c.frames_recorded(), 10);
    assert_eq!(c.get_frame(8), (0, 0), "index 8 is the ring's first frame again");
}

#[test]
fn the_ring_is_checked_before_anything_is_written() {
    let mut m = Mem::new(16);
    let mut c = started(&mut m);
    let ok = Dma { va: core::ptr::null_mut(), bus: BUS };
    let play = |c: &mut Chip<Fake>, dma: Dma, bytes: usize, ch: u8| c.begin_play(dma, bytes, ch);
    assert_eq!(play(&mut c, ok, 0, 8), Err(Error::BadRing));
    assert_eq!(play(&mut c, ok, 8 * 4 + 4, 8), Err(Error::BadRing), "not whole frames");
    assert_eq!(play(&mut c, ok, PLAY_MAX_BYTES + 32, 8), Err(Error::BadRing), "the 19-bit count");
    assert_eq!(play(&mut c, Dma { bus: BUS + 2, ..ok }, 64, 8), Err(Error::BadRing), "not dword aligned");
    assert_eq!(play(&mut c, Dma { bus: 0xffff_ffe0, ..ok }, 64, 8), Err(Error::BadRing), "past 4 GiB");
    assert_eq!(c.begin_record(ok, 0), Err(Error::BadRing));
    assert_eq!(c.begin_record(ok, 12), Err(Error::BadRing));
    assert_eq!(c.begin_record(ok, RECORD_MAX_BYTES + 8), Err(Error::BadRing), "the 16-bit count");
    assert!(c.regs().writes.is_empty());
}

#[test]
fn the_longest_rings_fit_the_count_registers() {
    let mut m = Mem::new(PLAY_MAX_BYTES / 4);
    let mut c = started(&mut m);
    let d = m.dma();
    c.begin_play(d, PLAY_MAX_BYTES, 8).unwrap();
    assert_eq!(wrote(&mut c, Space::Mt, 0x14), [(4, 0x7_ffff)]);
    c.end_play();
    c.begin_record(d, RECORD_MAX_BYTES).unwrap();
    assert_eq!(wrote(&mut c, Space::Mt, 0x24), [(2, 0xffff)]);
}

#[test]
fn reversed_lanes_swap_every_word_both_ways() {
    let mut m = Mem::new(16);
    let mut c = started(&mut m);
    c.set_lanes(Lanes::Reversed);
    let d = m.dma();
    c.begin_play(d, 16 * 4, 2).unwrap();
    c.put_frame(0, &[0x1234, -2]);
    assert_eq!(unsafe { core::ptr::read_volatile(d.va.cast::<u32>()) }, 0x1234_0000u32.swap_bytes());
    assert_eq!(unsafe { core::ptr::read_volatile(d.va.cast::<u32>().add(1)) }, 0xfffe_0000u32.swap_bytes());
    c.end_play();
    c.begin_record(d, 16 * 4).unwrap();
    unsafe {
        core::ptr::write_volatile(d.va.cast::<u32>(), word_from_i24(0x2a_0000).swap_bytes());
        core::ptr::write_volatile(d.va.cast::<u32>().add(1), word_from_i24(-0x30_0000).swap_bytes());
    }
    assert_eq!(c.get_frame(0), (0x2a00, -0x3000));
}

#[test]
fn the_error_flags_are_read_and_cleared_by_writing_them_back() {
    let mut m = Mem::new(16);
    let mut c = started(&mut m);
    assert_eq!(c.take_errors(), 0);
    assert!(wrote(&mut c, Space::Mt, 0x1a).is_empty());
    c.regs().mt[0x1a] = 0x03;
    assert_eq!(c.take_errors(), 3);
    assert_eq!(wrote(&mut c, Space::Mt, 0x1a), [(1, 3)]);
}

#[test]
fn an_attenuation_reaches_its_converter_register_and_survives_a_rate_change() {
    let mut m = Mem::new(16);
    let mut c = started(&mut m);
    c.set_attenuation(1, 0x40);
    c.set_attenuation(2, 0x41);
    c.set_attenuation(7, 0x42);
    c.set_attenuation(8, 0x43);
    assert_eq!(c.regs().frames, [(1, 4, 0x40), (3, 4, 0x41), (3, 9, 0x42)]);
    c.set_rate(96_000).unwrap();
    let f = c.regs();
    assert_eq!((f.ak4381[4], f.ak4355[4], f.ak4355[9]), (0x40, 0x41, 0x42));
}

#[test]
fn the_mute_line_is_pin_22() {
    let mut m = Mem::new(16);
    let mut c = started(&mut m);
    c.set_mute(true);
    assert_eq!(c.regs().pins & 1 << 22, 0);
    assert_eq!(wrote(&mut c, Space::Ccs, 0x1e).last().map(|w| w.1 & 0x40), Some(0));
    c.set_mute(false);
    assert_eq!(c.regs().pins & 1 << 22, 1 << 22);
    // no converter frame is disturbed
    assert_eq!(c.regs().rejects, 0);
}

#[test]
fn one_channel_configuration_is_two_analog_channels() {
    let mut image = IMAGE;
    image[6] = 0x40;
    let mut m = Mem::new(16);
    let mut c = chip_with(&mut m, Some(&image));
    c.init(SUBSYSTEM_REVOLUTION).unwrap();
    assert_eq!(c.analog_channels(), 2);
}

#[test]
fn the_scan_finds_the_card_behind_an_empty_slot_zero() {
    let mut calls = 0;
    let found = find_on_buses(|bus, slot, cfg| {
        calls += 1;
        match (bus, slot) {
            (0, 0) => 2, // an empty slot on a bus that exists
            (0, 1) => { cfg[0] = 0x0005 << 16 | 0x10a9; 0x40 }
            (0, 2) => 0x40, // present but another vendor's
            (1, 0) => 2,
            (1, 3) => {
                cfg[0] = 0x1724 << 16 | 0x1412;
                cfg[2] = 1;
                cfg[11] = 0x3630 << 16 | 0x1412;
                0x40
            }
            (_, _) => 2,
        }
    });
    assert_eq!(found, Some(Found { bus: 1, slot: 3, revision: 1, subsystem_vendor: 0x1412, subsystem_device: 0x3630 }));
    assert!(calls > SLOTS_PER_BUS as usize);
}

#[test]
fn the_scan_stops_at_the_first_missing_bus_and_ignores_short_reads() {
    assert_eq!(find_on_buses(|bus, slot, _| if bus == 0 && slot == 0 { 0 } else { panic!("read past a missing bus") }), None);
    // a slot that returns only the vendor and device words has no subsystem to read
    assert_eq!(
        find_on_buses(|bus, slot, cfg| {
            if bus > 0 { return 0 }
            cfg[0] = 0x1724 << 16 | 0x1412;
            if slot == 5 { 0x2c } else { 2 }
        }),
        None
    );
}

#[test]
fn the_two_windows_come_from_the_resource_list_in_order() {
    // an interrupt descriptor first, then a port window of 32 bytes and one of 128; a third window is ignored
    let w = [0, 0, 0, 0, 4, 2, 5, 0, 0, 1, 0x1000, 0, 0x20, 1, 0x1100, 0, 0x80, 3, 0x1_0000, 0, 0x4000];
    assert_eq!(bars(&w), Some(Bars { ccs: Bar { start: 0x1000, port: true }, mt: Bar { start: 0x1100, port: true } }));
    // memory-mapped windows work too, and a short second window or a missing one does not
    let mem = [0, 0, 0, 0, 2, 3, 0x9000_0000, 0, 0x20, 3, 0x9000_1000, 0, 0x80];
    assert_eq!(bars(&mem), Some(Bars { ccs: Bar { start: 0x9000_0000, port: false }, mt: Bar { start: 0x9000_1000, port: false } }));
    let short = [0, 0, 0, 0, 2, 1, 0x1000, 0, 0x20, 1, 0x1100, 0, 0x40];
    assert_eq!(bars(&short), None);
    assert_eq!(bars(&[0, 0, 0, 0, 1, 1, 0x1000, 0, 0x20]), None);
    assert_eq!(bars(&[0, 0]), None);
}

#[test]
fn a_ring_must_end_at_or_below_4_gib() {
    assert!(dma_fits(0xffff_f000, 0x1000));
    assert!(!dma_fits(0xffff_f000, 0x1004));
}

#[test]
fn arming_programs_the_ring_without_starting_and_the_data_survives_the_start() {
    let mut m = Mem::new(64);
    let mut c = started(&mut m);
    let d = m.dma();
    c.arm_play(d, 64 * 4, 2).unwrap();
    assert_eq!(wrote(&mut c, Space::Mt, 0x14), [(4, 63)]);
    assert!(wrote(&mut c, Space::Mt, 0x18).is_empty(), "the engine is not started by arming");
    c.put_frame(0, &[0x1111, -0x2222]);
    c.start_play();
    assert_eq!(wrote(&mut c, Space::Mt, 0x18), [(1, 1)]);
    // the ring was cleared at the arming, not again at the start, so the frame written in between is the first one played
    assert_eq!(c.regs().play_dwords(2), [0x1111 << 16, (-0x2222i16 as u16 as u32) << 16]);
    assert_eq!(c.arm_play(d, 64 * 4, 2), Err(Error::Running));
}

#[test]
fn a_start_without_arming_starts_nothing() {
    let mut m = Mem::new(64);
    let mut c = started(&mut m);
    c.start_play();
    assert!(c.regs().writes.is_empty());
}

mod wave;
