//! The board probe and the byte-lane probe. The probe follows the kernel's order: ports, the I2C probe (revision 4
//! and up), engine probe, HQ2 program counter, GE7 revision, then the monitor test.
use crate::{Lane, Window};
use gr2_defs::{clock, ge7, hq2, xmap5};
use mmio::Io;

pub const GE_SLOT_BASE: u64 = 0x68000;
pub const GE_SLOT_STRIDE: u64 = 0x400;
/// Offsets inside a GE7 slot of the five words the engine probe stores, and what it stores.
const GE_PROBE: [(u64, u32); 5] = [(0x0, 0x1f1f_1f1f), (0x7c, 0x2e2e_2e2e), (0xfc, 0x3d3d_3d3d), (0x17c, 0x4c4c_4c4c), (0x1fc, 0x5b5b_5b5b)];
/// XMAP5 chip 0's address-low port, the byte the lane probe writes.
const LANE_PORT: u64 = xmap5_chip(0) + xmap5::addrlo::OFFSET;
const LANE_PATTERN: u8 = 0x5a;

pub const fn xmap5_chip(n: u64) -> u64 {
    0x6c100 + 0x20 * n
}

/// XMAP5-side I2C controller probe byte, behind which an Indy or Indigo2 flat-panel adapter sits (ip22-startup).
const I2C_PROBE: u64 = 0x6c1e0;

/// What the board says it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pub revision: u8,
    /// Back-end (video board) version as the kernel decodes it, the inverted port2 bits 3:2; 2 on every
    /// Indigo, which the vendor's info tool prints as VB1.1 (one less).
    pub backend: u8,
    pub monitor: u8,
    /// 8, 16 or 24 bit planes, from which memory slots answer.
    pub planes: u8,
    pub z: bool,
    /// Highest answering geometry-engine slot plus one.
    pub engines: u8,
    /// GE7 revision field, bits 7:5 of the revision word's low byte.
    pub ge_rev: u8,
    /// The INIT token's operand, from the board revision ([`init_class`]).
    pub class: u8,
    pub width: u16,
    pub height: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// Monitor code 14 has no built-in timing: the vendor kernel loads none and the timing then comes from a user
    /// file, whose handling is unknown here.
    Monitor { code: u8 },
    /// The I2C probe answered, so a flat-panel adapter may sit on the board; its panel ID, clock and timing
    /// sets are not implemented.
    FlatPanel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeError {
    /// The probe word did not read 0xdeadbeef.
    NoBoard,
    /// The board-revision nibble reads zero.
    BadRevision,
    /// The back-end version reads zero after inversion.
    BadBackend,
    /// Monitor code 6: the vendor's kernel refuses the board, so do we.
    MonitorRefused,
    Unsupported(Unsupported),
}

/// Probes the board at `win`: the port decode of [`attach`] plus the I2C probe, the engine probe and the GE7
/// revision, which store to the board. The caller guards the window against a bus error when the slot is empty;
/// nothing is written to the board before the probe word reads back, and a refused board is not written to beyond
/// the I2C byte.
pub fn probe<B: Io>(win: &Window, b: &mut B) -> Result<Board, ProbeError> {
    let mut board = decode(win, b, true)?;
    board.engines = engines(win, b);
    win.rd(b, hq2::hq_gepc::OFFSET);
    win.wr(b, ge7::revision::OFFSET, 0);
    board.ge_rev = ((win.rd(b, ge7::revision::OFFSET) & 0xff) >> 5) as u8;
    Ok(board)
}

/// What a board that is already running says about itself, from port reads alone. The engine probe stores to the
/// geometry-engine slots and the revision probe stores to GE7, which a started board may be using (unknown), so
/// `engines` and `ge_rev` are 0 here, and the I2C probe is skipped because the start refused such a board.
pub fn attach<B: Io>(win: &Window, b: &mut B) -> Result<Board, ProbeError> {
    decode(win, b, false)
}

fn decode<B: Io>(win: &Window, b: &mut B, i2c: bool) -> Result<Board, ProbeError> {
    if win.rd(b, hq2::probe_word::OFFSET) != hq2::PROBE_WORD {
        return Err(ProbeError::NoBoard);
    }
    let p0 = win.port_rd(b, clock::port0::OFFSET);
    let revision = !p0 & 0xf;
    if revision == 0 {
        return Err(ProbeError::BadRevision);
    }
    let p1 = win.port_rd(b, clock::port1::OFFSET);
    let p2 = win.port_rd(b, clock::port2::OFFSET);
    let p3 = win.port_rd(b, clock::port3::OFFSET);
    let late = revision >= 4;
    // revision 4 and up: back-end revision `port1 & 3` (3 fails), monitor `port0 >> 4`, depth and Z from port1
    let backend = if late { p1 & 3 } else { (!p2 & 0xc) >> 2 };
    if if late { backend == 3 } else { backend == 0 } {
        return Err(ProbeError::BadBackend);
    }
    if late && i2c && i2c_answers(win, b) {
        return Err(ProbeError::Unsupported(Unsupported::FlatPanel));
    }
    let monitor = if late { p0 >> 4 } else { (p1 & 1) | (p2 & 3) << 1 };
    let slot = |n: u32| (p3 >> (2 * n)) & 3 != 3;
    let (planes, z) = if late {
        (if p1 & 0x10 != 0 { 24 } else { 8 }, p1 & 0x20 != 0)
    } else {
        (
            match (slot(0), slot(1), slot(2)) {
                (true, true, true) => 24,
                (true, true, false) => 16,
                _ => 8,
            },
            (p1 >> 2) & 3 != 3,
        )
    };
    if monitor == 6 {
        return Err(ProbeError::MonitorRefused);
    }
    if late && monitor == 14 {
        return Err(ProbeError::Unsupported(Unsupported::Monitor { code: monitor }));
    }
    Ok(Board { revision, backend, monitor, planes, z, engines: 0, ge_rev: 0, class: init_class(revision), width: 1280, height: 1024 })
}

/// The `INIT` token's class word by board revision: 0 below 4, 1 for 4 and 9 to 11, 2 for 5 to 8 and 12 up.
pub const fn init_class(revision: u8) -> u8 {
    match revision {
        0..=3 => 0,
        4 | 9..=11 => 1,
        _ => 2,
    }
}

/// The kernel's I2C probe: 0x00, 0x55 then 0xaa to one byte, the last two read back. A board with no I2C
/// controller does not hold the values; whether a plain board answers at all is unknown (ip22-startup).
fn i2c_answers<B: Io>(win: &Window, b: &mut B) -> bool {
    win.port_wr(b, I2C_PROBE, 0x00);
    [0x55, 0xaa].into_iter().all(|v| {
        win.port_wr(b, I2C_PROBE, v);
        win.port_rd(b, I2C_PROBE) == v
    })
}

/// Slot 0 is taken as present; slots 1 to 7 each store five words and read them back, and the count is the
/// highest slot that returned all five, plus one. Every slot is tried; a miss does not end the loop.
fn engines<B: Io>(win: &Window, b: &mut B) -> u8 {
    let mut n = 1;
    for slot in 1..8u64 {
        let base = GE_SLOT_BASE + slot * GE_SLOT_STRIDE;
        for (off, v) in GE_PROBE {
            win.wr(b, base + off, v);
        }
        if GE_PROBE.iter().all(|&(off, v)| win.rd(b, base + off) == v) {
            n = slot as u8 + 1;
        }
    }
    n
}

/// Finds how a little-endian CPU reaches the byte ports: for each rule, write a distinctive byte to XMAP5 chip 0's
/// address-low port and read it back the same way. Byte accesses at the lane-equivalent address come first, as the host
/// contract advises, and decide alone when they stick; otherwise exactly one word-store rule may stick, and none or
/// several settle nothing, so the caller must refuse the start. Leaves the port 0.
pub fn probe_lane<B: Io>(base: u64, b: &mut B) -> Option<Lane> {
    let sticks = |b: &mut B, lane| {
        let win = Window { base, lane };
        win.port_wr(b, LANE_PORT, 0);
        win.port_wr(b, LANE_PORT, LANE_PATTERN);
        let stuck = win.port_rd(b, LANE_PORT) == LANE_PATTERN;
        win.port_wr(b, LANE_PORT, 0);
        stuck
    };
    if sticks(b, Lane::Narrow) {
        return Some(Lane::Narrow);
    }
    let mut found = None;
    for lane in [Lane::Through, Lane::Xor4, Lane::Reversed] {
        if sticks(b, lane) {
            if found.is_some() {
                return None;
            }
            found = Some(lane);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A board answering as the gr2 pages say an Indigo does; GE slots 0 to `ge - 1` hold what is stored.
    struct Model {
        ports: BTreeMap<u64, u8>,
        ge: u64,
        ram: BTreeMap<u64, u32>,
        log: std::vec::Vec<(bool, u64, u64)>,
        /// An I2C controller whose probe byte holds what is stored.
        i2c: bool,
        i2c_byte: u64,
    }

    impl Model {
        fn new(ports: [u8; 4], ge: u64) -> Self {
            let m: BTreeMap<u64, u8> = [0x6c000, 0x6c004, 0x6c008, 0x6c00c].into_iter().zip(ports).collect();
            Model { ports: m, ge, ram: BTreeMap::new(), log: std::vec::Vec::new(), i2c: false, i2c_byte: 0 }
        }
        fn slot_present(&self, pa: u64) -> bool {
            pa >= GE_SLOT_BASE + GE_SLOT_STRIDE && pa < GE_SLOT_BASE + self.ge * GE_SLOT_STRIDE
        }
    }

    impl Io for Model {
        fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
            self.log.push((false, pa, 0));
            if pa == 0x6a07c {
                return 0xdead_beef;
            }
            if pa == 0x6c1e0 {
                return if self.i2c { self.i2c_byte } else { 0 };
            }
            if let Some(p) = self.ports.get(&pa) {
                return (*p as u64) << 24;
            }
            if pa == 0x683f4 {
                return 0x40;
            }
            if self.slot_present(pa) {
                return *self.ram.get(&pa).unwrap_or(&0) as u64;
            }
            0
        }
        fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
            self.log.push((true, pa, v));
            if pa == 0x6c1e0 {
                self.i2c_byte = v;
            }
            if self.slot_present(pa) {
                self.ram.insert(pa, v as u32);
            }
        }
        fn sync(&mut self) {}
    }

    const WIN: Window = Window { base: 0, lane: Lane::Through };

    #[test]
    fn an_xz_probes_in_the_kernels_order() {
        let mut m = Model::new([0xdd, 0x04, 0x34, 0x15], 2);
        let b = probe(&WIN, &mut m).unwrap();
        assert_eq!((b.revision, b.backend, b.monitor, b.planes, b.z, b.engines, b.ge_rev), (2, 2, 0, 24, true, 2, 2));
        assert_eq!((b.width, b.height, b.class), (1280, 1024, 0));
        let reads: std::vec::Vec<u64> = m.log.iter().filter(|e| !e.0).map(|e| e.1).take(6).collect();
        assert_eq!(reads, [0x6a07c, 0x6c000, 0x6c004, 0x6c008, 0x6c00c, 0x68400 + 0]);
        // the probe ends with hq_gepc, then 0 to the GE7 revision word and a read of it
        let tail: std::vec::Vec<(bool, u64)> = m.log.iter().rev().take(3).rev().map(|e| (e.0, e.1)).collect();
        assert_eq!(tail, [(false, 0x6a06c), (true, 0x683f4), (false, 0x683f4)]);
        assert_eq!(m.log.iter().filter(|e| e.0).count(), 7 * 5 + 1);
    }

    #[test]
    fn the_variants_differ_in_engines_planes_and_z() {
        let cases = [([0xdd, 0x0c, 0x34, 0x3d], 1, 1, 8, false), ([0xdd, 0x04, 0x34, 0x15], 1, 1, 24, true), ([0xdd, 0x04, 0x34, 0x15], 4, 4, 24, true), ([0xdd, 0x04, 0x34, 0x35], 1, 1, 16, true)];
        for (ports, ge, n, planes, z) in cases {
            let b = probe(&WIN, &mut Model::new(ports, ge)).unwrap();
            assert_eq!((b.engines, b.planes, b.z), (n, planes, z), "{ports:x?}");
        }
    }

    #[test]
    fn the_monitor_code_joins_port1_bit0_and_port2_bits_1_0() {
        let b = probe(&WIN, &mut Model::new([0xdd, 0x05, 0x35, 0x15], 1)).unwrap();
        assert_eq!(b.monitor, 1 | 1 << 1);
    }

    #[test]
    fn refusals() {
        assert_eq!(probe(&WIN, &mut mmio::rec::Recorder::new()).err(), Some(ProbeError::NoBoard));
        assert_eq!(probe(&WIN, &mut Model::new([0xff, 0, 0x34, 0], 1)).err(), Some(ProbeError::BadRevision));
        assert_eq!(probe(&WIN, &mut Model::new([0xdd, 0x04, 0x3c, 0x15], 1)).err(), Some(ProbeError::BadBackend));
        // monitor code 6 = port1 bit 0 clear, port2 bits 1:0 = 3
        assert_eq!(probe(&WIN, &mut Model::new([0xdd, 0x04, 0x37, 0x15], 1)).err(), Some(ProbeError::MonitorRefused));
    }

    /// An Indy or Indigo2 board: port 0 holds the monitor code in bits 7:4 and the inverted revision below.
    fn late(rev: u8, monitor: u8, p1: u8) -> Model {
        Model::new([monitor << 4 | (!rev & 0xf), p1, 0, 0], 2)
    }

    #[test]
    fn a_revision_4_board_decodes_port0_for_monitor_and_port1_for_depth_z_and_backend() {
        let b = probe(&WIN, &mut late(4, 3, 0x32)).unwrap();
        assert_eq!((b.revision, b.monitor, b.backend, b.planes, b.z, b.class), (4, 3, 2, 24, true, 1));
        let b = probe(&WIN, &mut late(6, 1, 0x01)).unwrap();
        assert_eq!((b.monitor, b.backend, b.planes, b.z, b.class), (1, 1, 8, false, 2));
        assert_eq!((b.width, b.height), (1280, 1024));
    }

    #[test]
    fn the_init_class_follows_the_revision_table() {
        let got: std::vec::Vec<u8> = (0..16).map(init_class).collect();
        assert_eq!(got, [0, 0, 0, 0, 1, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2]);
    }

    #[test]
    fn revision_4_refuses_backend_3_monitor_6_and_monitor_14() {
        assert_eq!(probe(&WIN, &mut late(4, 0, 0x33)).err(), Some(ProbeError::BadBackend));
        assert_eq!(probe(&WIN, &mut late(4, 6, 0x32)).err(), Some(ProbeError::MonitorRefused));
        assert_eq!(probe(&WIN, &mut late(4, 14, 0x32)).err(), Some(ProbeError::Unsupported(Unsupported::Monitor { code: 14 })));
    }

    #[test]
    fn a_board_whose_i2c_byte_holds_values_is_refused_as_a_flat_panel_before_any_engine_store() {
        let mut m = late(4, 0, 0x32);
        m.i2c = true;
        assert_eq!(probe(&WIN, &mut m).err(), Some(ProbeError::Unsupported(Unsupported::FlatPanel)));
        assert!(m.log.iter().filter(|e| e.0).all(|e| e.1 == 0x6c1e0), "only the I2C byte is stored");
        // with no I2C controller the first read-back fails, the probe stops there and the board probes through
        let mut plain = late(4, 0, 0x32);
        probe(&WIN, &mut plain).unwrap();
        assert_eq!(plain.log.iter().filter(|e| e.1 == 0x6c1e0 && e.0).count(), 2);
    }

    #[test]
    fn attaching_to_a_running_board_reads_the_ports_and_stores_nothing() {
        for ports in [[0xdd, 0x04, 0x34, 0x15], [0x0b, 0x32, 0, 0]] {
            let mut m = Model::new(ports, 2);
            let b = attach(&WIN, &mut m).unwrap();
            assert_eq!((b.engines, b.ge_rev), (0, 0));
            assert!(m.log.iter().all(|e| !e.0), "{ports:x?}: no store reaches the board");
            // everything else matches a full probe of the same board
            let full = probe(&WIN, &mut Model::new(ports, 2)).unwrap();
            assert_eq!((b.revision, b.backend, b.monitor, b.planes, b.z, b.class), (full.revision, full.backend, full.monitor, full.planes, full.z, full.class));
        }
        assert_eq!(attach(&WIN, &mut Model::new([0xff, 0, 0x34, 0], 1)).err(), Some(ProbeError::BadRevision));
        // a flat-panel board was refused at start, so attach does not run the I2C probe
        let mut m = late(4, 0, 0x32);
        m.i2c = true;
        assert!(attach(&WIN, &mut m).is_ok());
    }

    #[test]
    fn a_refused_monitor_code_is_refused_before_the_engine_probe_stores() {
        let mut m = late(4, 14, 0x32);
        assert_eq!(probe(&WIN, &mut m).err(), Some(ProbeError::Unsupported(Unsupported::Monitor { code: 14 })));
        assert!(m.log.iter().filter(|e| e.0).all(|e| e.1 == 0x6c1e0));
    }

    #[test]
    fn an_indigo_board_never_touches_the_i2c_byte() {
        let mut m = Model::new([0xdd, 0x04, 0x34, 0x15], 1);
        probe(&WIN, &mut m).unwrap();
        assert!(m.log.iter().all(|e| e.1 != 0x6c1e0));
    }

    /// A byte port that only the true rule reaches: the model decodes raw accesses as `truth` issues them. A narrow
    /// board answers a byte at +3 of the port's word and nothing else.
    struct LaneBoard {
        truth: Lane,
        reg: u8,
    }

    impl Io for LaneBoard {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            match self.truth.word() {
                Some(w) if bytes == 4 && pa == w.addr(0x6c110, 4) => w.wire32((self.reg as u32) << 24) as u64,
                None if bytes == 1 && pa == 0x6c113 => self.reg as u64,
                _ => 0,
            }
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            match self.truth.word() {
                Some(w) if bytes == 4 && pa == w.addr(0x6c110, 4) => self.reg = (w.wire32(v as u32) >> 24) as u8,
                None if bytes == 1 && pa == 0x6c113 => self.reg = v as u8,
                _ => {}
            }
        }
        fn sync(&mut self) {}
    }

    #[test]
    fn the_lane_probe_finds_the_one_rule_that_sticks() {
        for truth in [Lane::Narrow, Lane::Through, Lane::Xor4, Lane::Reversed] {
            let mut b = LaneBoard { truth, reg: 0 };
            assert_eq!(probe_lane(0, &mut b), Some(truth));
            assert_eq!(b.reg, 0, "the port is left 0");
        }
    }

    #[test]
    fn byte_accesses_at_the_lane_equivalent_address_win_over_word_stores_when_both_stick() {
        // a board that holds a byte wherever it is stored answers every rule
        struct Echo(u8);
        impl Io for Echo {
            fn io_read(&mut self, _: u64, bytes: u8) -> u64 {
                if bytes == 4 { (self.0 as u64) << 24 } else { self.0 as u64 }
            }
            fn io_write(&mut self, _: u64, bytes: u8, v: u64) {
                self.0 = if bytes == 4 { (v >> 24) as u8 } else { v as u8 };
            }
            fn sync(&mut self) {}
        }
        assert_eq!(probe_lane(0, &mut Echo(0)), Some(Lane::Narrow));
    }

    #[test]
    fn the_lane_probe_refuses_when_nothing_sticks() {
        struct Dead;
        impl Io for Dead {
            fn io_read(&mut self, _: u64, _: u8) -> u64 {
                0
            }
            fn io_write(&mut self, _: u64, _: u8, _: u64) {}
            fn sync(&mut self) {}
        }
        assert_eq!(probe_lane(0, &mut Dead), None);
    }

    #[test]
    fn the_narrow_ports_are_reached_with_byte_and_half_word_accesses_at_plus_3_and_plus_2() {
        let mut r = mmio::rec::Recorder::new();
        let win = Window { base: 0x1f00_0000, lane: Lane::Narrow };
        win.port_wr(&mut r, 0x6c110, 0x5a);
        win.port16_wr(&mut r, 0x6c048, 0x1234);
        use mmio::rec::Op;
        assert_eq!(r.ops, [Op::IoWrite { pa: 0x1f06_c113, bytes: 1, v: 0x5a }, Op::IoWrite { pa: 0x1f06_c04a, bytes: 2, v: 0x1234 }]);
    }
}
