//! The board's DS2502 ID chip and the Ethernet address it holds, bit-banged on two bits of the MACE ISA
//! control word (docs/research/specs/spec-fw-env.md, "DS2502 ID chip": the O2 PROM's own routines,
//! replayed against the stock trace). Timings are the PROM's; interrupts are off for one byte at a time.
use crate::clock::stall;
use crate::Backend;
use mace::isa;

/// Control word bit 2 drives the line (clear pulls it low); bit 3 reads it.
const LINE_DRIVE: u64 = 0x4;
const LINE_SENSE: u64 = 0x8;

const CMD_READ_ROM: u8 = 0x33;
const CMD_READ_MEMORY: u8 = 0xf0;
const FAMILY_DS2502: u8 = 0x09;
const PRESENCE_POLLS: u32 = 150;
/// Bytes in the chip's memory; a read from an address returns the rest of them.
const MEMORY_BYTES: usize = 128;
/// Status bit 0: interrupts enabled.
const STATUS_IE: u32 = 1;

/// `xx:xx:xx:xx:xx:xx`, the length of the `eaddr` text without its terminator.
pub const TEXT_LEN: usize = 17;

#[derive(Debug, PartialEq, Eq)]
pub enum Ds2502Error {
    NoPresence,
    BadFamily,
    BadCrc,
}

/// The line and the clock the bit-banging needs, so a host test can stand a simulated part behind it.
pub trait Wire {
    fn word(&mut self) -> u64;
    fn set_word(&mut self, v: u64);
    fn delay_us(&mut self, us: u32);
    /// Held off around one byte (or a reset) so a late interrupt cannot stretch a slot.
    fn irq_off(&mut self);
    fn irq_on(&mut self);
}

/// The real line: the ISA control word, Count for delays and the CPU's interrupt enable.
pub struct IsaLine<'a, B: Backend> {
    b: &'a mut B,
    scale: u32,
    status: u32,
}

impl<'a, B: Backend> IsaLine<'a, B> {
    /// `scale` is Count ticks per microsecond.
    pub fn new(b: &'a mut B, scale: u32) -> Self {
        IsaLine { b, scale, status: 0 }
    }
}

impl<B: Backend> Wire for IsaLine<'_, B> {
    fn word(&mut self) -> u64 {
        isa::misc(self.b)
    }
    fn set_word(&mut self, v: u64) {
        isa::set_misc(self.b, v)
    }
    fn delay_us(&mut self, us: u32) {
        stall(self.b, self.scale, us)
    }
    fn irq_off(&mut self) {
        self.status = self.b.status();
        self.b.set_status(self.status & !STATUS_IE);
    }
    fn irq_on(&mut self) {
        self.b.set_status(self.status);
    }
}

/// One step of the Dallas CRC-8 (x^8 + x^5 + x^4 + 1) fed `bit`.
fn crc8_step(crc: u8, bit: u8) -> u8 {
    (crc >> 1) ^ if (crc ^ bit) & 1 != 0 { 0x8c } else { 0 }
}

fn crc8(crc: u8, byte: u8) -> u8 {
    (0..8).fold(crc, |c, k| crc8_step(c, (byte >> k) & 1))
}

/// Pulls the line low for `us` microseconds, then lets go. Read-modify-write keeps the lamp bits.
fn low_slot<W: Wire>(w: &mut W, us: u32) {
    let v = w.word();
    w.set_word(v & !LINE_DRIVE);
    w.delay_us(us);
    let v = w.word();
    w.set_word(v | LINE_DRIVE);
}

/// Reset pulse, then up to 150 reads for the chip's presence pulse (the line pulled low).
fn reset<W: Wire>(w: &mut W) -> Result<(), Ds2502Error> {
    w.irq_off();
    low_slot(w, 500);
    w.delay_us(15);
    let mut present = false;
    for _ in 0..PRESENCE_POLLS {
        if w.word() & LINE_SENSE == 0 {
            present = true;
            break;
        }
        w.delay_us(1);
    }
    w.irq_on();
    if !present {
        return Err(Ds2502Error::NoPresence);
    }
    w.delay_us(1000);
    Ok(())
}

/// Sends a byte least significant bit first: a one is a short low slot and a recovery wait, a zero one long slot.
fn write_byte<W: Wire>(w: &mut W, mut byte: u8) {
    w.irq_off();
    for _ in 0..8 {
        if byte & 1 != 0 {
            low_slot(w, 8);
            w.delay_us(60);
        } else {
            low_slot(w, 90);
        }
        byte >>= 1;
    }
    w.irq_on();
}

/// Each bit: a short low slot, 1 us, a sample of the line, then the slot's recovery.
fn read_byte<W: Wire>(w: &mut W) -> u8 {
    let mut byte = 0;
    w.irq_off();
    for k in 0..8 {
        low_slot(w, 8);
        w.delay_us(1);
        if w.word() & LINE_SENSE != 0 {
            byte |= 1 << k;
        }
        w.delay_us(100);
    }
    w.irq_on();
    byte
}

/// Read ROM: the family byte (9), six serial bytes and a CRC over all of them.
fn read_rom<W: Wire>(w: &mut W) -> Result<[u8; 6], Ds2502Error> {
    write_byte(w, CMD_READ_ROM);
    let family = read_byte(w);
    if family != FAMILY_DS2502 {
        return Err(Ds2502Error::BadFamily);
    }
    let mut serial = [0u8; 6];
    for s in serial.iter_mut() {
        *s = read_byte(w);
    }
    let sent = read_byte(w);
    let crc = serial.iter().fold(crc8(0, family), |c, &b| crc8(c, b));
    if crc8(crc, sent) != 0 {
        return Err(Ds2502Error::BadCrc);
    }
    Ok(serial)
}

/// Read memory from `addr`: the chip echoes a CRC of the command, then sends the rest of its memory and a CRC
/// over it. The first `out.len()` bytes are kept; the CRC covers every byte read.
fn read_memory<W: Wire>(w: &mut W, addr: u8, out: &mut [u8]) -> Result<(), Ds2502Error> {
    let cmd = [CMD_READ_MEMORY, addr, 0];
    for &b in &cmd {
        write_byte(w, b);
    }
    let cmd_crc = cmd.iter().fold(0, |c, &b| crc8(c, b));
    if read_byte(w) != cmd_crc {
        return Err(Ds2502Error::BadCrc);
    }
    let mut crc = 0;
    for i in 0..MEMORY_BYTES - addr as usize {
        let b = read_byte(w);
        crc = crc8(crc, b);
        if let Some(o) = out.get_mut(i) {
            *o = b;
        }
    }
    let sent = read_byte(w);
    if crc8(crc, sent) != 0 {
        return Err(Ds2502Error::BadCrc);
    }
    Ok(())
}

/// The board's Ethernet address: the first six bytes of the chip's memory, last byte first.
pub fn read_eaddr<W: Wire>(w: &mut W) -> Result<[u8; 6], Ds2502Error> {
    reset(w)?;
    read_rom(w)?;
    let mut mem = [0u8; 6];
    read_memory(w, 0, &mut mem)?;
    mem.reverse();
    Ok(mem)
}

/// `xx:xx:xx:xx:xx:xx` in lower-case hex.
pub fn eaddr_text(a: &[u8; 6]) -> [u8; TEXT_LEN] {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut t = [b':'; TEXT_LEN];
    for (i, &b) in a.iter().enumerate() {
        t[3 * i] = HEX[(b >> 4) as usize];
        t[3 * i + 1] = HEX[(b & 15) as usize];
    }
    t
}

pub fn is_eaddr(name: &[u8]) -> bool {
    name.eq_ignore_ascii_case(b"eaddr")
}

/// The address text for the `eaddr` variable. The chip is read once; only a good read is kept, so an absent
/// or unreadable chip answers "no such variable" each time.
pub fn eaddr_variable<W: Wire>(w: &mut W, cache: &mut Option<[u8; 6]>) -> Option<[u8; TEXT_LEN]> {
    if cache.is_none() {
        *cache = read_eaddr(w).ok();
    }
    cache.as_ref().map(eaddr_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use crime::rule::wire64;
    use mace::isa::MISC;
    use std::vec::Vec;

    const BOARD: [u8; 6] = [0x08, 0x00, 0x69, 0xe1, 0x02, 0xa0];

    #[derive(Clone, Copy)]
    enum Mode {
        Cmd,
        Addr,
    }

    /// A DS2502 on a one-wire line with a microsecond clock: it judges each slot by how long the master held the line low.
    struct Part {
        present: bool,
        family: u8,
        serial: [u8; 6],
        mem: [u8; MEMORY_BYTES],
        /// Faults: XORed into the ROM CRC, the command echo and the data CRC.
        rom_crc_xor: u8,
        echo_xor: u8,
        data_crc_xor: u8,
        t: u64,
        low_at: Option<u64>,
        last_fall: Option<u64>,
        drive: bool,
        other: u64,
        hold: (u64, u64),
        mode: Mode,
        in_bits: Vec<u8>,
        cmd: Vec<u8>,
        out: std::collections::VecDeque<u8>,
        masked: bool,
        edges_in_window: u32,
        windows: u32,
        edges: u32,
        reads: u32,
    }

    impl Part {
        fn new() -> Self {
            let mut mem = [0xffu8; MEMORY_BYTES];
            for (i, b) in BOARD.iter().rev().enumerate() {
                mem[i] = *b;
            }
            Part {
                present: true,
                family: FAMILY_DS2502,
                serial: [0x11, 0x22, 0x33, 0x44, 0x55, 0x66],
                mem,
                rom_crc_xor: 0,
                echo_xor: 0,
                data_crc_xor: 0,
                t: 0,
                low_at: None,
                last_fall: None,
                drive: true,
                other: 0x30,
                hold: (0, 0),
                mode: Mode::Cmd,
                in_bits: Vec::new(),
                cmd: Vec::new(),
                out: Default::default(),
                masked: false,
                edges_in_window: 0,
                windows: 0,
                edges: 0,
                reads: 0,
            }
        }

        fn queue_byte(&mut self, b: u8) {
            for k in 0..8 {
                self.out.push_back((b >> k) & 1);
            }
        }

        fn byte_in(&mut self, b: u8) {
            match self.mode {
                Mode::Cmd => match b {
                    CMD_READ_ROM => {
                        let crc = self.serial.iter().fold(crc8(0, self.family), |c, &x| crc8(c, x));
                        self.queue_byte(self.family);
                        for s in self.serial {
                            self.queue_byte(s);
                        }
                        self.queue_byte(crc ^ self.rom_crc_xor);
                    }
                    CMD_READ_MEMORY => {
                        self.mode = Mode::Addr;
                        self.cmd = std::vec![b];
                    }
                    other => panic!("command {other:#x} is not one the driver sends"),
                },
                Mode::Addr => {
                    self.cmd.push(b);
                    if self.cmd.len() == 3 {
                        let crc = self.cmd.iter().fold(0, |c, &x| crc8(c, x));
                        self.queue_byte(crc ^ self.echo_xor);
                        let from = self.cmd[1] as usize;
                        let data: Vec<u8> = self.mem[from..].to_vec();
                        for &d in &data {
                            self.queue_byte(d);
                        }
                        let dc = data.iter().fold(0, |c, &x| crc8(c, x));
                        self.queue_byte(dc ^ self.data_crc_xor);
                        self.mode = Mode::Cmd;
                    }
                }
            }
        }

        fn rise(&mut self, fall: u64) {
            let width = self.t - fall;
            if !self.present {
                return;
            }
            if width >= 480 {
                self.mode = Mode::Cmd;
                self.in_bits.clear();
                self.out.clear();
                self.hold = (self.t + 15, self.t + 100);
            } else if let Some(bit) = self.out.pop_front() {
                assert!(width < 15, "a read slot is held low {width} us");
                self.reads += 1;
                if bit == 0 {
                    self.hold = (self.t, fall + 30);
                }
            } else {
                assert!(width < 15 || width >= 60, "a write slot of {width} us is neither a one nor a zero");
                self.in_bits.push(u8::from(width < 30));
                if self.in_bits.len() == 8 {
                    let b = self.in_bits.iter().enumerate().fold(0, |a, (k, &x)| a | x << k);
                    self.in_bits.clear();
                    self.byte_in(b);
                }
            }
        }
    }

    impl Wire for Part {
        fn word(&mut self) -> u64 {
            let low = !self.drive || (self.hold.0 <= self.t && self.t < self.hold.1);
            self.other | if self.drive { LINE_DRIVE } else { 0 } | if low { 0 } else { LINE_SENSE }
        }
        fn set_word(&mut self, v: u64) {
            assert_eq!(v & 0x30, self.other, "the lamp bits are kept");
            let drive = v & LINE_DRIVE != 0;
            if self.drive && !drive {
                assert!(self.masked, "a slot starts with interrupts on");
                if let Some(prev) = self.last_fall {
                    assert!(self.t - prev >= 60, "slots {} us apart", self.t - prev);
                }
                self.last_fall = Some(self.t);
                self.low_at = Some(self.t);
                self.edges += 1;
                self.edges_in_window += 1;
                assert!(self.edges_in_window <= 8, "interrupts off across more than one byte");
            } else if !self.drive && drive {
                let fall = self.low_at.take().unwrap();
                self.rise(fall);
            }
            self.drive = drive;
        }
        fn delay_us(&mut self, us: u32) {
            self.t += us as u64;
        }
        fn irq_off(&mut self) {
            assert!(!self.masked);
            self.masked = true;
            self.edges_in_window = 0;
            self.windows += 1;
        }
        fn irq_on(&mut self) {
            assert!(self.masked);
            self.masked = false;
        }
    }

    #[test]
    fn crc8_matches_the_dallas_check_value() {
        // the worked ROM example in Maxim application note 27: 02 1c b8 01 00 00 00, CRC a2
        assert_eq!([0x02, 0x1c, 0xb8, 0x01, 0x00, 0x00, 0x00].iter().fold(0, |c, &b| crc8(c, b)), 0xa2);
    }

    #[test]
    fn reads_the_address_the_part_holds_last_byte_first() {
        let mut p = Part::new();
        assert_eq!(read_eaddr(&mut p), Ok(BOARD));
        // reset, command, family, six serial, CRC, three command bytes, echo, 128 data, CRC: one window each
        assert_eq!(p.windows, 1 + 1 + 1 + 6 + 1 + 3 + 1 + 128 + 1);
        assert_eq!(p.reads, 8 * (1 + 6 + 1 + 1 + 128 + 1));
        assert!(!p.masked);
    }

    #[test]
    fn the_text_is_lower_case_hex_with_colons() {
        assert_eq!(&eaddr_text(&[0x08, 0x00, 0x69, 0xe1, 0x0f, 0xa0]), b"08:00:69:e1:0f:a0");
    }

    #[test]
    fn a_missing_part_is_no_presence_after_150_reads() {
        let mut p = Part::new();
        p.present = false;
        assert_eq!(read_eaddr(&mut p), Err(Ds2502Error::NoPresence));
        assert_eq!(p.windows, 1);
        assert!(!p.masked);
    }

    #[test]
    fn a_part_of_another_family_is_refused() {
        let mut p = Part::new();
        p.family = 0x01;
        assert_eq!(read_eaddr(&mut p), Err(Ds2502Error::BadFamily));
    }

    #[test]
    fn a_bad_rom_crc_is_refused() {
        let mut p = Part::new();
        p.rom_crc_xor = 0x10;
        assert_eq!(read_eaddr(&mut p), Err(Ds2502Error::BadCrc));
    }

    #[test]
    fn a_bad_command_echo_is_refused() {
        let mut p = Part::new();
        p.echo_xor = 1;
        assert_eq!(read_eaddr(&mut p), Err(Ds2502Error::BadCrc));
    }

    #[test]
    fn a_bad_data_crc_is_refused_rather_than_returning_a_wrong_address() {
        let mut p = Part::new();
        p.data_crc_xor = 0x80;
        assert_eq!(read_eaddr(&mut p), Err(Ds2502Error::BadCrc));
    }

    #[test]
    fn a_corrupt_byte_deep_in_memory_is_caught_by_the_whole_read_crc() {
        let mut p = Part::new();
        let good = p.mem;
        p.mem[100] ^= 0x01;
        // the part computes its CRC over what it holds, so make it send the CRC of the original
        let crc = good.iter().fold(0, |c, &x| crc8(c, x));
        let held = p.mem.iter().fold(0, |c, &x| crc8(c, x));
        p.data_crc_xor = crc ^ held;
        assert_eq!(read_eaddr(&mut p), Err(Ds2502Error::BadCrc));
    }

    #[test]
    fn only_eaddr_is_the_chips_variable_and_case_is_ignored() {
        assert!(is_eaddr(b"eaddr") && is_eaddr(b"EADDR"));
        assert!(!is_eaddr(b"eaddr2") && !is_eaddr(b"netaddr") && !is_eaddr(b""));
    }

    #[test]
    fn the_variable_reads_the_chip_once() {
        let mut p = Part::new();
        let mut cache = None;
        assert_eq!(eaddr_variable(&mut p, &mut cache), Some(*b"08:00:69:e1:02:a0"));
        let edges = p.edges;
        assert_eq!(eaddr_variable(&mut p, &mut cache), Some(*b"08:00:69:e1:02:a0"));
        assert_eq!(p.edges, edges);
    }

    #[test]
    fn an_absent_chip_gives_no_variable_and_is_asked_again_next_time() {
        let mut p = Part::new();
        p.present = false;
        let mut cache = None;
        assert_eq!(eaddr_variable(&mut p, &mut cache), None);
        p.present = true;
        assert_eq!(eaddr_variable(&mut p, &mut cache), Some(*b"08:00:69:e1:02:a0"));
    }

    #[test]
    fn the_line_keeps_the_lamp_bits_and_holds_interrupts_off_while_it_pulls() {
        let mut r = Recorder::with_clock(100_000_000, mmio::rec::RtClock { pa: 0, hz: 1, swapped: false });
        // lamps on, line released and reading high: no part answers
        set64(&mut r, MISC, 0x3c);
        r.status = 0x2000_0001;
        let scale = 100;
        assert_eq!(read_eaddr(&mut IsaLine::new(&mut r, scale)), Err(Ds2502Error::NoPresence));
        let w = writes(&r, 8);
        // the first low slot: bit 2 cleared with the lamps kept, then set again
        assert_eq!(&w[..2], &[(MISC, wire64(0x38)), (MISC, wire64(0x3c))]);
        // interrupts are off for the reset and back on after it
        assert_eq!(r.status, 0x2000_0001);
        let masked_first = r.ops.iter().position(|o| *o == Op::SetStatus(0x2000_0000));
        let first_write = r.ops.iter().position(|o| matches!(o, Op::IoWrite { bytes: 8, .. })).unwrap();
        assert!(masked_first.unwrap() < first_write);
        // 150 presence reads plus the two read-modify-write reads
        let reads = r.io_reads().iter().filter(|x| x.0 == MISC && x.1 == 8).count();
        assert_eq!(reads, 2 + 150);
    }
}
