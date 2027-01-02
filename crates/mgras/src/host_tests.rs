//! The register layout the host picks: an Indigo2 GIO board (HQ3) against the Octane's XIO widget (HQ4), and the set-up's two-engine
//! and unsupported-host paths.
use crate::head::TextHead;
use hal_display::Head;
use crate::*;
use cmd_core::{Accounting, Stall, Wait};
use mmio::rec::{Op as BusOp, Recorder};
use mmio::{Io, Lane};
use std::vec::Vec;

const BASE: u64 = 0x1f00_0000;
const GIO_ID: u32 = 0x0005_0190;
const XIO: u64 = 0x1_0000_0000;

struct Bus(Recorder);

impl Io for Bus {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.0.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.0.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        self.0.sync()
    }
}

impl Stall for Bus {
    fn stall_us(&mut self, us: u32) {
        self.0.now_ns += us as u64 * 1000;
    }
}

fn bus(regs: &[(u64, u32)]) -> Bus {
    let mut r = Recorder::new();
    r.regs.extend(regs.iter().map(|&(pa, v)| (pa, v as u64)));
    Bus(r)
}

fn gio_fifo() -> Fifo {
    Fifo::for_host(Host::Gio, BASE, Lane::Through)
}

/// A packet as a GIO board takes it: the header word, then the payload word.
fn words(p: u64) -> [(u64, u8, u64); 2] {
    [(BASE + 0x70080, 4, p >> 32), (BASE + 0x70084, 4, p & 0xffff_ffff)]
}

#[test]
fn an_indigo2_board_takes_packets_as_two_words_and_reads_a_seven_bit_level() {
    // bit 7 is not part of the level here: 0x9a reads as 26, room for one two-word packet below the mark of 28
    let mut b = bus(&[(BASE + 0x70004, 0x9a)]);
    let mut acct = Accounting::new();
    let cmd = [packet(0x45, 1, false), packet(0x46, 2, false), packet(0x47, 3, true)];
    gio_fifo().send(&mut b, &mut acct, &cmd).unwrap();
    assert_eq!(b.0.io_reads(), [(BASE + 0x70004, 4); 3]);
    assert_eq!(b.0.io_writes(), cmd.iter().flat_map(|&p| words(p)).collect::<Vec<_>>());
    assert_eq!(acct.sent, 3);
}

#[test]
fn the_octane_layout_still_reads_the_whole_low_byte() {
    // the same 0xbf is a level of 0xbf there, above the high mark: nothing is sent and the wait runs out
    let mut b = bus(&[(BASE + 0x20008, 0xbf)]);
    let mut acct = Accounting::new();
    let f = Fifo { wait: Wait { polls: 3, stall_us: 1 }, ..Fifo::for_host(Host::Xio, BASE, Lane::Through) };
    assert!(f.send(&mut b, &mut acct, &[packet(0x45, 1, false)]).is_err());
    assert!(b.0.io_writes().is_empty());
}

#[test]
fn a_gio_fifo_that_drains_late_is_waited_for() {
    // full for 5 s of polls, as a board is whose drain is held up
    struct Late(Bus, u32);
    impl Io for Late {
        fn io_read(&mut self, _pa: u64, _bytes: u8) -> u64 {
            self.1 += 1;
            if self.1 <= 500_000 { 0x40 } else { 0 }
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            self.0.io_write(pa, bytes, v)
        }
        fn sync(&mut self) {}
    }
    impl Stall for Late {
        fn stall_us(&mut self, _us: u32) {}
    }
    let mut acct = Accounting::new();
    gio_fifo().send(&mut Late(bus(&[]), 0), &mut acct, &[packet(0x1ff, 0, false)]).unwrap();
    assert!(!acct.is_dead());
}

#[test]
fn a_bounded_wait_on_a_full_indigo2_fifo_writes_nothing() {
    let mut b = bus(&[(BASE + 0x70004, 0x40)]);
    let mut acct = Accounting::new();
    let f = Fifo { wait: Wait { polls: 3, stall_us: 1 }, ..gio_fifo() };
    assert!(f.send(&mut b, &mut acct, &[packet(0x45, 1, false)]).is_err());
    assert!(acct.is_dead() && b.0.io_writes().is_empty());
}

#[test]
fn indigo2_idle_is_the_fifo_then_the_status_then_the_busy_word() {
    let mut b = bus(&[(BASE + 0x70004, 0), (BASE + 0x70000, 0x2), (BASE + 0x70104, 0)]);
    assert_eq!(gio_fifo().wait_idle(&mut b), Ok(()));
    assert_eq!(b.0.io_reads(), [(BASE + 0x70004, 4), (BASE + 0x70000, 4), (BASE + 0x70104, 4)]);
    let mut b = bus(&[(BASE + 0x70004, 0), (BASE + 0x70000, 0x2), (BASE + 0x70104, 0x1)]);
    let f = Fifo { wait: Wait { polls: 3, stall_us: 1 }, ..gio_fifo() };
    assert_eq!(f.wait_idle(&mut b), Err(NotIdle::Busy));
}

#[test]
fn the_gio_product_word_is_the_probe_the_kernel_makes() {
    let id = |raw| Identity::decode_on(Host::Gio, raw);
    assert!(id(GIO_ID).is_impact());
    // each test of the probe, broken in turn: product bits, 64-bit bit, ROM bit, the upper field
    for bad in [GIO_ID ^ 1, GIO_ID & !(1 << 16), GIO_ID | 1 << 17, GIO_ID | 1 << 19, GIO_ID & !(1 << 18)] {
        assert!(!id(bad).is_impact(), "{bad:#x}");
    }
    // the XIO identity rule does not accept it, nor this one an XIO word
    assert!(!Identity::decode(GIO_ID).is_impact());
    assert!(!id(0x2c00_3555).is_impact());
}

#[test]
fn the_gio_probe_finds_the_lane_from_the_product_word_and_only_reads() {
    let mut b = bus(&[(BASE, GIO_ID)]);
    assert_eq!(probe_lane_on(&mut b.0, Host::Gio, BASE).map(|(l, _)| l), Ok(Lane::Through));
    // a board that answers in either half of the doubleword, or both, is one board
    for regs in [&[(BASE + 4, GIO_ID)][..], &[(BASE, GIO_ID), (BASE + 4, GIO_ID)]] {
        for lane in gio::LANES {
            assert!(read_identity_on(&mut bus(regs).0, Host::Gio, lane, BASE).is_impact());
        }
    }
    assert_eq!(probe_lane_on(&mut bus(&[(BASE, GIO_ID.swap_bytes())]).0, Host::Gio, BASE), Err(ProbeError::NoMatch));
    assert!(b.0.io_writes().is_empty());
    assert_eq!(probe_lane_on(&mut bus(&[]).0, Host::Gio, BASE), Err(ProbeError::NoMatch));
}

#[test]
fn the_gio_state_check_reads_the_three_hq3_words() {
    let mut b = bus(&[(BASE, GIO_ID), (BASE + 0x70004, 0x80), (BASE + 0x70000, 0x2)]);
    let s = check_state_on(&mut b, Host::Gio, Lane::Through, BASE);
    assert!(s.is_impact() && s.quiescent());
    assert_eq!(b.0.io_reads(), [(BASE, 4), (BASE + 0x70004, 4), (BASE + 0x70000, 4)]);
    assert!(b.0.io_writes().is_empty());
    let busy = check_state_on(&mut bus(&[(BASE, GIO_ID), (BASE + 0x70004, 5), (BASE + 0x70000, 0x2)]), Host::Gio, Lane::Through, BASE);
    assert!(busy.is_impact() && !busy.quiescent());
}

#[test]
fn the_text_head_draws_on_an_indigo2_through_the_gio_port() {
    use hal_display::{Head, BLUE, WHITE};
    let mut h = TextHead::for_host(bus(&[(BASE + 0x70004, 0)]), Host::Gio, BASE, Lane::Through, 1280, 1024);
    h.reset(BLUE, WHITE).unwrap();
    let w = h.bus().0.io_writes();
    assert!(!w.is_empty() && w.chunks(2).all(|c| (c[0].0, c[0].1, c[1].0, c[1].1) == (BASE + 0x70080, 4, BASE + 0x70084, 4)));
}

/// The set-up on an XIO board whose waits are all satisfied.
fn xio_board() -> Bus {
    bus(&[(XIO + 0x20008, 0), (XIO + 0x11020, 0x1008_0000), (XIO + 0x8000, 0)])
}

fn writes_of(b: &Bus) -> Vec<BusOp> {
    b.0.ops.iter().filter(|o| matches!(o, BusOp::IoWrite { .. })).cloned().collect()
}

#[test]
fn the_set_up_of_a_gio_board_keeps_the_heads_fifo_marks_and_selects_no_context() {
    let mut b = bus(&[(BASE + 0x70004, 0)]);
    start_desktop(&mut b, &gio_fifo(), &mut Accounting::new(), 1).unwrap();
    let w = b.0.io_writes();
    // cursor off and display on through the VC3, and window 0 in RGB through the XMAP, at the GIO board's offsets
    for want in [(BASE + 0x62038, 4, u64::from(VC3_CURSOR_OFF)), (BASE + 0x61e00, 4, u64::from(MAIN_MODE_RGB)), (BASE + 0x62038, 4, 0x1e00_1e00)] {
        assert!(w.contains(&want), "{want:x?}");
    }
    // the byte ports sit at the other end of their word
    assert!(w.contains(&(BASE + 0x61c0b, 1, 1)) && w.contains(&(BASE + 0x61c8b, 1, 0)));
    assert!(w.iter().all(|&(pa, ..)| pa - BASE < 0x8_0000 && pa - BASE != 0x5_0020), "no FIFO mark, no XIO offset");
    assert!(b.0.io_reads().iter().all(|&(pa, _)| pa == BASE + 0x70004));
    // two engines: both selected, and the configuration word the bring-up wrote is left alone
    let mut b = bus(&[(BASE + 0x70004, 0)]);
    start_desktop(&mut b, &gio_fifo(), &mut Accounting::new(), 2).unwrap();
    assert!(b.0.io_writes().iter().any(|&(pa, ..)| pa == BASE + 0x2c448));
    assert!(b.0.io_writes().iter().all(|&(pa, ..)| pa != BASE + 0x61d00));
}

#[test]
fn the_set_up_refuses_an_engine_count_it_does_not_handle_before_it_writes_anything() {
    for re in [0, 3] {
        let mut b = bus(&[]);
        let mut acct = Accounting::new();
        assert_eq!(start_desktop(&mut b, &Fifo::new(0x1_0000_0000, Lane::Through), &mut acct, re), Err(StartError::Unsupported));
        assert!(b.0.ops.is_empty());
    }
}

#[test]
fn a_two_engine_board_selects_both_engines_first_and_tells_the_pixel_processors_the_count() {
    const X: u64 = XIO;
    let mut two = xio_board();
    let mut one = xio_board();
    start_desktop(&mut two, &Fifo::new(X, Lane::Through), &mut Accounting::new(), 2).unwrap();
    start_desktop(&mut one, &Fifo::new(X, Lane::Through), &mut Accounting::new(), 1).unwrap();
    let w = |pa: u64, bytes: u8, v: u64| BusOp::IoWrite { pa: X + pa, bytes, v };
    let (two, one) = (writes_of(&two), writes_of(&one));
    // the one-engine sequence with two extra stores: the select before the raster state, the count after the XMAP index
    let select = w(0x2c448, 4, 4);
    let config = w(0x71d00, 4, 0x0018_073f);
    let first_raster = one.iter().position(|o| matches!(o, BusOp::IoWrite { bytes: 8, .. })).unwrap();
    let index = one.iter().position(|o| *o == w(0x71c88, 1, 0)).unwrap();
    let mut want = one.clone();
    want.insert(index + 1, config);
    want.insert(first_raster, select);
    assert_eq!(two, want);
}

/// The raster device space behind the command port: what `device_addr` and `device_data` packets leave there.
#[derive(Default)]
struct Rdram {
    header: u32,
    addr: u32,
    words: std::collections::BTreeMap<u32, u32>,
    /// Every packet as (register, value).
    packets: Vec<(u32, u32)>,
    /// Writes outside the command port, data port reads and delays.
    direct: usize,
    reads: usize,
    delays: usize,
}

/// How the HQ3 decodes a little-endian processor's narrow accesses, and the slot reset from which its flags no longer clear.
#[derive(Clone, Copy)]
struct Hq3 {
    fixed_lanes: bool,
    /// Loads follow the other rule.
    split: bool,
    /// The lanes become fixed when the configuration word is written.
    config_fixes: bool,
    stuck_from: u32,
}
const FOLLOWS_BIT: Hq3 = Hq3 { fixed_lanes: false, split: false, config_fixes: false, stuck_from: u32::MAX };

/// An Indigo2 around the board: its registers, a count of the slot resets, the RDRAMs behind the port, the board's byte-lane
/// rule, its flags and every write as the board's own (big-endian) offset.
struct Machine(Bus, u32, Rdram, Hq3, u32, Vec<(u64, u8, u64)>);
impl Machine {
    fn new() -> Machine {
        Machine::with(FOLLOWS_BIT)
    }
    fn with(hq3: Hq3) -> Machine {
        let status = if hq3.fixed_lanes || hq3.config_fixes { 0x70004 } else { 0x70000 };
        Machine(bus(&[(BASE + status, 2)]), 0, Rdram::default(), hq3, 0, Vec::new())
    }
    /// The board's offset for an access: the bytes of a word swap ends under either rule, and fixed lanes swap the words as well.
    fn offset(&self, pa: u64, bytes: u8, fixed_lanes: bool) -> u64 {
        let end = match (bytes, fixed_lanes) {
            (1, false) => 3,
            (2, false) => 2,
            (4, false) => 0,
            (1, true) => 7,
            (2, true) => 6,
            (4, true) => 4,
            _ => panic!("a doubleword to a GIO board"),
        };
        (pa - BASE) ^ end
    }
}
impl Io for Machine {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let v = self.0.io_read(pa, bytes);
        match self.offset(pa, bytes, self.3.fixed_lanes != self.3.split) {
            0x50008 | 0x5000c => u64::from(self.4),
            at @ (0x50020 | 0x50024) => self.5.iter().rev().find(|w| w.0 == at).map_or(0, |w| w.2),
            // the pixel processor revision, and a link in sync
            0x61d00 if bytes == 1 => 1,
            0x61f80 => 0x0001_0101,
            0x7c574 => {
                self.2.reads += 1;
                u64::from(*self.2.words.get(&self.2.addr).unwrap_or(&0))
            }
            _ => v,
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        assert!(self.1 != 0, "nothing is written before the reset");
        let offset = self.offset(pa, bytes, self.3.fixed_lanes);
        self.5.push((offset, bytes, v));
        match offset {
            0x50008 => self.4 |= v as u32,
            0x5000c if self.1 < self.3.stuck_from => self.4 &= !(v as u32),
            0x5000c => {}
            0x50000 => self.3.fixed_lanes |= self.3.config_fixes,
            0x70080 => self.2.header = v as u32,
            0x70084 => {
                let (reg, v) = (self.2.header >> 8 & 0x3ff, v as u32);
                self.2.packets.push((reg, v));
                match reg {
                    0x15c => self.2.addr = v,
                    0x15d => drop(self.2.words.insert(self.2.addr, v)),
                    _ => {}
                }
            }
            _ => self.2.direct += 1,
        }
        self.0.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {}
}
impl Stall for Machine {
    fn stall_us(&mut self, us: u32) {
        self.2.delays += 1;
        self.0.stall_us(us)
    }
}
impl gio::Bus for Machine {
    fn board_reset(&mut self) {
        self.1 += 1;
    }
}
#[test]
fn the_bring_up_resets_the_board_times_it_and_leaves_the_raster_state_set() {
    let table: [u8; gio::TIMING_BYTES] = core::array::from_fn(|i| (i / 2) as u8);
    let timing = gio::Timing::new(&table).unwrap();
    assert!(gio::Timing::new(&table[1..]).is_none());
    let mut m = Machine::new();
    gio::bring_up(&mut m, &mut gio_fifo(), &mut Accounting::new(), &timing).unwrap();
    let w = m.0 .0.io_writes();
    let at = |off: u64| w.iter().filter(move |&&(pa, ..)| pa == BASE + off).map(|&(_, _, v)| v).collect::<Vec<_>>();
    // the board's control word goes through the timing gate the PROM's way
    assert_eq!(at(0x62408), [0x4000_0000, 0xc800_0000, 0xe800_0000]);
    // once among the looks at the byte lanes, once in the PROM's order
    assert_eq!(at(0x50114), [0x765b_900f; 2]);
    // one halfword to the VC3's SRAM port for each entry of both tables and the other blocks
    let sram: Vec<u64> = at(0x62190 ^ 2);
    let lines: Vec<u64> = (0..gio::LINE_HALFWORDS).map(|i| u64::from(u16::from_be_bytes([i as u8, i as u8]))).collect();
    assert_eq!(sram[..lines.len()], lines[..]);
    // the doubler takes 56 bits, the last one strobing
    let bits = at(0x60400 ^ 3);
    assert_eq!((bits.len(), bits[55] & 2), (56, 2));
    // the last thing sent is the raster state, then the unblank
    assert!(!at(0x70084).is_empty());
    assert_eq!(w.last(), Some(&(BASE + (0x60d88 ^ 3), 1, 3)));
    // the head starts the board again after a driver had it
    static TABLE: [u8; gio::TIMING_BYTES] = [0; gio::TIMING_BYTES];
    let m = Machine::new();
    let mut head = gio::GioHead::new(m, BASE, gio::Timing::new(&TABLE).unwrap(), 1280, 1024).unwrap();
    assert_eq!(head.bus().1, 1);
    head.driver_ran();
    assert_eq!(head.bus().1, 2);
}

#[test]
fn the_bring_up_writes_nothing_while_the_display_bus_is_full() {
    // the display-bus FIFO stays full for 5 s of polls
    struct Full(Machine, u32);
    impl Io for Full {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            if pa == BASE + 0x70100 && self.1 < 500_000 {
                self.1 += 1;
                return 0x1f;
            }
            self.0.io_read(pa, bytes)
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            assert!(self.1 == 0 || self.1 == 500_000, "written while full: {pa:#x}");
            self.0.io_write(pa, bytes, v)
        }
        fn sync(&mut self) {}
    }
    impl Stall for Full {
        fn stall_us(&mut self, _us: u32) {}
    }
    impl gio::Bus for Full {
        fn board_reset(&mut self) {
            self.0.board_reset()
        }
    }
    static TABLE: [u8; gio::TIMING_BYTES] = [0; gio::TIMING_BYTES];
    let mut f = Full(Machine::new(), 0);
    gio::bring_up(&mut f, &mut gio_fifo(), &mut Accounting::new(), &gio::Timing::new(&TABLE).unwrap()).unwrap();
    assert_eq!(f.1, 500_000);
}

#[test]
fn the_bring_up_syncs_the_rdrams_calibrates_them_and_sets_every_raster_register() {
    static TABLE: [u8; gio::TIMING_BYTES] = [0; gio::TIMING_BYTES];
    let mut m = Machine::new();
    gio::bring_up(&mut m, &mut gio_fifo(), &mut Accounting::new(), &gio::Timing::new(&TABLE).unwrap()).unwrap();
    let p = &m.2.packets;
    let at = |want: (u32, u32)| p.iter().position(|&x| x == want).unwrap_or_else(|| panic!("{want:#x?} not sent"));
    // the engine side of the link, the 64 mode writes, each RDRAM's RAS interval, then the calibration and the registers
    let order = [at((0x15d, 0x7_4140)), at((0x15d, 0x4000_c0c2)), at((0x15c, 0x0000_0018)), at((0x161, 0x4300)), at((0x161, 0x4203))];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    assert_eq!(p.iter().filter(|&&x| x == (0x15d, 0x4000_c0c2)).count(), 64);
    // the clear is the one execute, and the screen masks are the screen's
    assert!(p.contains(&(0x045, 0x18)) && p.contains(&(0x147, 1279)) && p.contains(&(0x148, 1023)));
    // the calibrated memory word is put back and the mode register left holding a current code
    assert_eq!(m.2.words[&0x0400_0002], 0);
    assert_eq!(m.2.words[&0x0000_000c] & 0xff, 0xc2);
}

#[test]
fn a_drive_current_word_holds_the_inverted_code_scattered() {
    use crate::raster::{current_code, current_word};
    // the fixed word of the RDRAM sync and the kernel's fallback
    assert_eq!(current_word(0x1a, true), 0x4000_c0c2);
    assert_eq!(current_word(25, true), 0x0040_c0c2);
    assert!((0..64).all(|c| current_code(current_word(c, false)) == c));
}

#[test]
fn the_rdram_sync_makes_the_kernels_count_of_stores_reads_and_delays() {
    // gr4 `indigo2-raster-cold-start.md`: the kernel's counts for one and two raster engines
    for (engines, stores, reads) in [(1, 234, 20), (2, 285, 32)] {
        let mut m = Machine::new();
        m.1 = 1;
        let mut r = gio::Regs { b: &mut m, base: BASE, lane: Lane::Through };
        crate::raster::Raster { r: &mut r, fifo: &gio_fifo(), acct: &mut Accounting::new() }.sync_rdrams(engines).unwrap();
        assert_eq!(m.2.packets.len() + m.2.direct, stores, "{engines}");
        assert_eq!(m.2.reads, reads);
        assert_eq!(m.2.delays, 69);
    }
}

static BLANK: [u8; gio::TIMING_BYTES] = [0; gio::TIMING_BYTES];

/// Starts the board, sets it up as the miniport does and draws: the rule found, every packet and every write but the probe's.
fn desktop(hq3: Hq3) -> (Lane, Vec<(u32, u32)>, Vec<(u64, u8, u64)>) {
    let mut m = Machine::with(hq3);
    let (mut fifo, mut acct) = (gio_fifo(), Accounting::new());
    gio::bring_up(&mut m, &mut fifo, &mut acct, &gio::Timing::new(&BLANK).unwrap()).unwrap();
    assert_eq!(m.4 & 1 << 24, 0, "the probe's flag is left clear");
    assert_eq!(gio::probe_lane(&mut m, BASE), Ok(fifo.lane), "the miniport finds it again");
    start_desktop(&mut m, &fifo, &mut acct, 1).unwrap();
    fifo.send_stream(&mut m, &mut acct, &[0x1234_5600]).unwrap();
    m.5.retain(|&(off, _, v)| !(matches!(off, 0x50008 | 0x5000c) && v == 1 << 24));
    (fifo.lane, m.2.packets, m.5)
}

/// Writes of each size at the offsets gr4 gives them, and the stream's word at the command port.
fn check_offsets(w: &[(u64, u8, u64)]) {
    for want in [(0x50114, 4, 0x765b_900f), (0x62190, 2, 0x0d7c), (0x61c08, 1, 1), (0x60d88, 1, 3), (0x61e00, 4, u64::from(MAIN_MODE_RGB))] {
        assert!(w.contains(&want), "{want:x?}");
    }
    assert_eq!(w.last(), Some(&(0x70080, 4, 0x1234_5600)));
}

#[test]
fn a_board_that_follows_the_little_endian_bit_is_found_and_started() {
    let (lane, packets, writes) = desktop(FOLLOWS_BIT);
    assert_eq!(lane, Lane::Through);
    assert!(packets.contains(&(0x147, 1279)));
    check_offsets(&writes);
}

#[test]
fn a_board_with_fixed_big_endian_lanes_is_found_and_started_with_the_same_writes() {
    let (lane, packets, writes) = desktop(Hq3 { fixed_lanes: true, ..FOLLOWS_BIT });
    assert_eq!(lane, Lane::Xor4);
    check_offsets(&writes);
    let (_, other_packets, other_writes) = desktop(FOLLOWS_BIT);
    assert!(packets == other_packets && writes == other_writes);
}

#[test]
fn a_board_whose_configuration_word_fixes_its_lanes_gets_the_next_word_by_the_new_rule() {
    let (lane, _, writes) = desktop(Hq3 { config_fixes: true, ..FOLLOWS_BIT });
    assert_eq!(lane, Lane::Xor4);
    check_offsets(&writes);
    // under the old rule the GIO word lands on the delay beside it
    assert!(writes.iter().all(|&(off, _, v)| off != 0x50110 || v == 0x8c));
}

#[test]
fn a_board_whose_loads_and_stores_follow_different_rules_is_refused() {
    for fixed_lanes in [false, true] {
        let mut m = Machine::with(Hq3 { fixed_lanes, split: true, ..FOLLOWS_BIT });
        gio::Bus::board_reset(&mut m);
        assert_eq!(gio::probe_lane(&mut m, BASE), Err(gio::BringUpError::Loads([0x14, 30])));
    }
}

#[test]
fn a_board_neither_rule_explains_is_refused_before_anything_else_is_written() {
    for fixed_lanes in [false, true] {
        let mut m = Machine::with(Hq3 { fixed_lanes, stuck_from: 1, ..FOLLOWS_BIT });
        let e = gio::bring_up(&mut m, &mut gio_fifo(), &mut Accounting::new(), &gio::Timing::new(&BLANK).unwrap());
        assert!(matches!(e, Err(gio::BringUpError::NoLane(_))), "{e:?}");
        assert!(m.5.iter().all(|&(off, ..)| matches!(off, 0x50008 | 0x5000c)));
        // one that stops answering when it is started again draws nothing more
        let m = Machine::with(Hq3 { fixed_lanes, stuck_from: 2, ..FOLLOWS_BIT });
        let mut head = gio::GioHead::new(m, BASE, gio::Timing::new(&BLANK).unwrap(), 1280, 1024).unwrap();
        head.driver_ran();
        assert!(head.fill(0, 0, 8, 8).is_err());
    }
}

#[test]
fn the_wrong_rule_is_not_taken_whatever_the_clear_register_reads_as() {
    /// Flags, the last word written, the rule, what the clear register reads as from the first two, and the FIFO marks.
    struct Flags(u32, u32, bool, fn(u32, u32) -> u32, [u32; 2]);
    impl Io for Flags {
        fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
            let at = if self.2 { pa ^ 4 } else { pa };
            u64::from(match at - BASE {
                0x50008 => self.0,
                0x5000c => self.3(self.0, self.1),
                mark => self.4[(mark - 0x50020) as usize / 4],
            })
        }
        fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
            let at = if self.2 { pa ^ 4 } else { pa };
            self.1 = v as u32;
            match at - BASE {
                0x50008 => self.0 |= self.1,
                0x5000c => self.0 &= !self.1,
                mark => self.4[(mark - 0x50020) as usize / 4] = self.1,
            }
        }
        fn sync(&mut self) {}
    }
    for (fixed, want) in [(false, Lane::Through), (true, Lane::Xor4)] {
        let reads: [fn(u32, u32) -> u32; 4] = [|flags, _| flags, |_, _| 0, |_, _| !0, |_, last| last];
        for clear_reads in reads {
            for before in [0, !0] {
                let mut b = Flags(before, 0, fixed, clear_reads, [0; 2]);
                assert_eq!(gio::probe_lane(&mut b, BASE), Ok(want));
                assert_eq!(b.0 & 1 << 24, 0);
            }
        }
        // inverted, both rules look right: refused
        assert!(gio::probe_lane(&mut Flags(0, 0, fixed, |flags, _| !flags, [0; 2]), BASE).is_err());
    }
}
