//! Which InfiniteReality product the pipe is, from the two reads IRIX's attach makes through the display-bus port.
//! Source: kona `platforms/ir/ir2e-ir3-products.md` (Q1, Q5, 12.1 to 12.3) and `platforms/ir/ir4-against-ir3.md`.
use crate::attach::Pipe;
use crate::xg::hip;
use kona_defs::hip::{host_vc_address, host_vc_data};
use mmio::Io;

/// Written to `HH_VC_ADDRESS` before the board-set read (established; what answers is unknown).
pub const SELECT_BOARD_SET: u32 = 0x8800;
/// The selector of the Reality read, which IRIX tests first.
pub const SELECT_REALITY: u32 = 0x0b00;
/// Bit 10 of the `SELECT_REALITY` read: set only on a Reality pipe (established).
const REALITY: u32 = 1 << 10;

/// The product, by the board-set number both IRIX and the pipe firmware store in the first word of the board record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Not read, or a product the two reads cannot name. IR2 and IR2E read alike: IRIX tells them apart by the board's
    /// one-wire text (`GE16-`), which this driver does not read.
    Unspecified,
    /// Onyx2 Reality: board set 2.
    Reality,
    /// InfiniteReality3, RM10 (an RM9 board with a TM8): board set 5.
    Ir3,
    /// InfiniteReality4, RM11 with TM9: board set 6.
    Ir4,
}

impl Kind {
    /// The board-set number as the display node carries it; 0 is `Unspecified`.
    pub const fn code(self) -> u32 {
        match self {
            Kind::Unspecified => 0,
            Kind::Reality => 2,
            Kind::Ir3 => 5,
            Kind::Ir4 => 6,
        }
    }

    pub const fn from_code(c: u32) -> Option<Kind> {
        match c {
            0 => Some(Kind::Unspecified),
            2 => Some(Kind::Reality),
            5 => Some(Kind::Ir3),
            6 => Some(Kind::Ir4),
            _ => None,
        }
    }

    /// The texture size code of the product's raster boards (bits 18:16 of the slot identity word): 4 is 256 MB and
    /// 6 is 1024 MB. None for an unspecified product.
    pub const fn texture_code(self) -> Option<u32> {
        match self {
            Kind::Unspecified | Kind::Reality => None,
            Kind::Ir3 => Some(4),
            Kind::Ir4 => Some(6),
        }
    }
}

/// Megabytes of texture memory per raster board for a texture size code, in the ladder `gfxinfo` prints. No board or
/// diagnostic path uses code 5; past 6 the code is unknown.
pub const fn texture_mb(code: u32) -> Option<u32> {
    match code {
        0 => Some(0),
        1 => Some(16),
        2 => Some(64),
        3 => Some(128),
        4 => Some(256),
        5 => Some(512),
        6 => Some(1024),
        _ => None,
    }
}

/// IRIX's decision from the two reads: bit 10 of the 0x0b00 read names Reality first, then bits 1:0 of the 0x8800 read
/// name IR3 (1) or IR4 (2). Anything else is left to a test this driver does not make.
pub const fn classify(board_set_read: u32, reality_read: u32) -> Kind {
    if reality_read & REALITY != 0 {
        return Kind::Reality;
    }
    match board_set_read & 3 {
        1 => Kind::Ir3,
        2 => Kind::Ir4,
        _ => Kind::Unspecified,
    }
}

/// A display node that names a kind must match what the probe reads now; an unspecified node (version 1, or a stage
/// that did not probe) claims nothing.
pub const fn node_agrees(node: Kind, probed: Kind) -> bool {
    matches!(node, Kind::Unspecified) || node.code() == probed.code()
}

/// Makes IRIX's two attach reads, 0x8800 then 0x0b00, each as an address write and a data read, under the pipe's lane rule.
/// Call it on an attached pipe. The source of both values is unknown (kona `ir2e-ir3-products.md`, Q5): only what the
/// kernel does with them is, so a pipe that answers otherwise reads as `Unspecified`.
pub fn probe<B: Io>(b: &mut B, pipe: &Pipe) -> Kind {
    let (addr, data) = (pipe.base + hip(host_vc_address::OFFSET), pipe.base + hip(host_vc_data::OFFSET));
    let mut read = |select: u32| {
        pipe.lanes.wr(b, addr, select);
        b.sync();
        pipe.lanes.rd(b, data)
    };
    let board_set = read(SELECT_BOARD_SET);
    let reality = read(SELECT_REALITY);
    classify(board_set, reality)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lanes::Lanes;
    use mmio::Lane;
    use std::collections::BTreeMap;
    use std::vec::Vec;

    const BASE: u64 = 0x2000_b000_000;

    /// A pipe's display-bus port: the data port returns what the last selector maps to, on the wire under the lane rule.
    struct Port {
        lane: Lane,
        answers: BTreeMap<u32, u32>,
        selected: u32,
        selects: Vec<u32>,
    }

    impl Port {
        fn new(lane: Lane, board_set: u32, reality: u32) -> Self {
            let answers = BTreeMap::from([(SELECT_BOARD_SET, board_set), (SELECT_REALITY, reality)]);
            Port { lane, answers, selected: 0, selects: Vec::new() }
        }
    }

    impl Io for Port {
        fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
            let off = pa - BASE;
            assert_eq!(off ^ if self.lane == Lane::Xor4 { 4 } else { 0 }, hip(host_vc_data::OFFSET), "only the data port is read");
            self.lane.wire32(self.answers.get(&self.selected).copied().unwrap_or(0)) as u64
        }

        fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
            let off = pa - BASE;
            assert_eq!(off ^ if self.lane == Lane::Xor4 { 4 } else { 0 }, hip(host_vc_address::OFFSET), "only the address port is written");
            self.selected = self.lane.wire32(v as u32);
            self.selects.push(self.selected);
        }

        fn sync(&mut self) {}
    }

    fn pipe(lane: Lane) -> Pipe {
        Pipe { base: BASE, lanes: Lanes { lane, sys_end: true }, revision: 0, map_entries: 0 }
    }

    #[test]
    fn the_board_set_bits_name_ir3_and_ir4() {
        assert_eq!(classify(1, 0), Kind::Ir3);
        assert_eq!(classify(2, 0), Kind::Ir4);
        // only bits 1:0 count
        assert_eq!(classify(0xffff_fffd, 0), Kind::Ir3);
        assert_eq!(classify(0x1234_5676, 0), Kind::Ir4);
    }

    #[test]
    fn the_other_codes_stay_unspecified() {
        assert_eq!(classify(0, 0), Kind::Unspecified);
        assert_eq!(classify(3, 0), Kind::Unspecified);
    }

    #[test]
    fn bit_10_names_reality_whatever_the_board_set_bits_say() {
        assert_eq!(classify(0, REALITY), Kind::Reality);
        assert_eq!(classify(1, REALITY), Kind::Reality);
        assert_eq!(classify(2, REALITY), Kind::Reality);
        // a clear bit 10 with other bits set does not matter
        assert_eq!(classify(2, !REALITY), Kind::Ir4);
    }

    #[test]
    fn the_probe_sends_irixs_two_selectors_in_order_under_every_lane_rule() {
        for lane in [Lane::Through, Lane::Xor4, Lane::Reversed] {
            let mut p = Port::new(lane, 2, 0);
            assert_eq!(probe(&mut p, &pipe(lane)), Kind::Ir4, "{lane:?}");
            assert_eq!(p.selects, [0x8800, 0x0b00], "{lane:?}");
            assert_eq!(probe(&mut Port::new(lane, 1, 0), &pipe(lane)), Kind::Ir3, "{lane:?}");
            assert_eq!(probe(&mut Port::new(lane, 1, REALITY), &pipe(lane)), Kind::Reality, "{lane:?}");
        }
    }

    #[test]
    fn a_node_that_names_a_kind_must_match_the_probe() {
        assert!(node_agrees(Kind::Ir4, Kind::Ir4));
        assert!(!node_agrees(Kind::Ir4, Kind::Ir3));
        assert!(!node_agrees(Kind::Ir3, Kind::Unspecified));
        assert!(node_agrees(Kind::Unspecified, Kind::Ir3));
        assert!(node_agrees(Kind::Unspecified, Kind::Unspecified));
    }

    #[test]
    fn the_node_codes_are_the_board_set_numbers() {
        assert_eq!((Kind::Reality.code(), Kind::Ir3.code(), Kind::Ir4.code(), Kind::Unspecified.code()), (2, 5, 6, 0));
        for k in [Kind::Unspecified, Kind::Reality, Kind::Ir3, Kind::Ir4] {
            assert_eq!(Kind::from_code(k.code()), Some(k));
        }
        for c in [1, 3, 4, 7, 0xffff_ffff] {
            assert_eq!(Kind::from_code(c), None, "{c}");
        }
    }

    #[test]
    fn ir3_has_256_mb_of_texture_per_rm_and_ir4_1024() {
        assert_eq!(Kind::Ir3.texture_code().and_then(texture_mb), Some(256));
        assert_eq!(Kind::Ir4.texture_code().and_then(texture_mb), Some(1024));
        assert_eq!(Kind::Unspecified.texture_code(), None);
        assert_eq!(texture_mb(5), Some(512));
        assert_eq!(texture_mb(7), None);
    }
}
