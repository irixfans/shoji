//! The board probe and the byte-lane probe. The probe follows the kernel's order: ports, engine probe,
//! HQ2 program counter, GE7 revision, then the monitor test.
use crate::Window;
use gr2_defs::{clock, ge7, hq2, xmap5};
use mmio::{Io, Lane};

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

/// What the board says it is. Revisions below 4 only.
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
    /// The INIT token's operand: 0 below revision 4.
    pub class: u8,
    pub width: u16,
    pub height: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// Revision 4 and up: its start-up, clock and class are unread (request GR2-2).
    Revision { revision: u8 },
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

/// Probes the board at `win`. The caller guards the window against a bus error when the slot is empty;
/// nothing is written to the board before the probe word reads back.
pub fn probe<B: Io>(win: &Window, b: &mut B) -> Result<Board, ProbeError> {
    if win.rd(b, hq2::probe_word::OFFSET) != hq2::PROBE_WORD {
        return Err(ProbeError::NoBoard);
    }
    let p0 = win.port_rd(b, clock::port0::OFFSET);
    let revision = !p0 & 0xf;
    if revision == 0 {
        return Err(ProbeError::BadRevision);
    }
    if revision >= 4 {
        return Err(ProbeError::Unsupported(Unsupported::Revision { revision }));
    }
    let p1 = win.port_rd(b, clock::port1::OFFSET);
    let p2 = win.port_rd(b, clock::port2::OFFSET);
    let p3 = win.port_rd(b, clock::port3::OFFSET);
    let backend = (!p2 & 0xc) >> 2;
    if backend == 0 {
        return Err(ProbeError::BadBackend);
    }
    let engines = engines(win, b);
    win.rd(b, hq2::hq_gepc::OFFSET);
    win.wr(b, ge7::revision::OFFSET, 0);
    let ge_rev = ((win.rd(b, ge7::revision::OFFSET) & 0xff) >> 5) as u8;
    let monitor = (p1 & 1) | (p2 & 3) << 1;
    let slot = |n: u32| (p3 >> (2 * n)) & 3 != 3;
    let planes = match (slot(0), slot(1), slot(2)) {
        (true, true, true) => 24,
        (true, true, false) => 16,
        _ => 8,
    };
    let (width, height) = if monitor == 6 { (1024, 768) } else { (1280, 1024) };
    if monitor == 6 {
        return Err(ProbeError::MonitorRefused);
    }
    Ok(Board { revision, backend, monitor, planes, z: (p1 >> 2) & 3 != 3, engines, ge_rev, class: 0, width, height })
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

/// Finds which byte-lane rule a little-endian CPU needs for the byte ports: for each rule, write a
/// distinctive byte to XMAP5 chip 0's address-low port and read it back through the same rule. Exactly one
/// rule may stick; none or several settle nothing and the caller must refuse the start. Leaves the port 0.
pub fn probe_lane<B: Io>(base: u64, b: &mut B) -> Option<Lane> {
    let mut found = None;
    for lane in [Lane::Through, Lane::Xor4, Lane::Reversed] {
        let win = Window { base, lane };
        win.port_wr(b, LANE_PORT, 0);
        win.port_wr(b, LANE_PORT, LANE_PATTERN);
        let stuck = win.port_rd(b, LANE_PORT) == LANE_PATTERN;
        win.port_wr(b, LANE_PORT, 0);
        if stuck {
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
    }

    impl Model {
        fn new(ports: [u8; 4], ge: u64) -> Self {
            let m: BTreeMap<u64, u8> = [0x6c000, 0x6c004, 0x6c008, 0x6c00c].into_iter().zip(ports).collect();
            Model { ports: m, ge, ram: BTreeMap::new(), log: std::vec::Vec::new() }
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

    #[test]
    fn revision_4_returns_unsupported_after_reading_port0_only() {
        let mut m = Model::new([!4u8 & 0xf | 0x10, 0, 0, 0], 1);
        assert_eq!(probe(&WIN, &mut m).err(), Some(ProbeError::Unsupported(Unsupported::Revision { revision: 4 })));
        assert!(m.log.iter().all(|e| !e.0), "no store reaches the board");
        assert_eq!(m.log.len(), 2);
    }

    /// A byte port that only the true rule reaches: the model decodes raw accesses as `truth` issues them.
    struct LaneBoard {
        truth: Lane,
        reg: u8,
    }

    impl Io for LaneBoard {
        fn io_read(&mut self, pa: u64, _: u8) -> u64 {
            if pa == self.truth.addr(0x6c110, 4) {
                self.truth.wire32((self.reg as u32) << 24) as u64
            } else {
                0
            }
        }
        fn io_write(&mut self, pa: u64, _: u8, v: u64) {
            if pa == self.truth.addr(0x6c110, 4) {
                self.reg = (self.truth.wire32(v as u32) >> 24) as u8;
            }
        }
        fn sync(&mut self) {}
    }

    #[test]
    fn the_lane_probe_finds_the_one_rule_that_sticks() {
        for truth in [Lane::Through, Lane::Xor4, Lane::Reversed] {
            let mut b = LaneBoard { truth, reg: 0 };
            assert_eq!(probe_lane(0, &mut b), Some(truth));
            assert_eq!(b.reg, 0, "the port is left 0");
        }
    }

    #[test]
    fn the_lane_probe_refuses_when_nothing_or_everything_sticks() {
        struct Dead;
        impl Io for Dead {
            fn io_read(&mut self, _: u64, _: u8) -> u64 {
                0
            }
            fn io_write(&mut self, _: u64, _: u8, _: u64) {}
            fn sync(&mut self) {}
        }
        assert_eq!(probe_lane(0, &mut Dead), None);
        // a plain register file answers every rule's own write, so it settles nothing
        let mut r = mmio::rec::Recorder::new();
        assert_eq!(probe_lane(0, &mut r), None);
    }
}
