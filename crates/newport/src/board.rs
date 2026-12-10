//! What the board is: its revision and plane count. An XL24 has 24 colour planes where an XL8 has 8, and only it can show a
//! 24-bit RGB pixel. The rule is the newport repository's `platforms/newport/README.md` (the PROM's `Ng1InitInfo` and the kernel's `fbdepth`).

use mmio::Block;
use crate::rex3::{Rex3, Timeout};
use crate::{cmap, xmap9};

/// Two registers the firmware set: colour map 0's revision and XMAP9 chip 0's configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pub cmap_revision: u8,
    pub xmap_config: u8,
}

impl Board {
    pub fn board_revision(&self) -> u8 {
        cmap::board_revision(self.cmap_revision)
    }

    /// 8 or 24 where the colour map revision says; None on board revisions 0 and 1, which the PROM tells apart by a
    /// 12-bit write-and-read test that is not built.
    pub fn planes(&self) -> Option<u8> {
        cmap::planes(self.cmap_revision)
    }

    /// XMAP9 was configured as an 8-bit system.
    pub fn eight_bit_system(&self) -> bool {
        self.xmap_config & xmap9::CONFIG_8BIT_SYSTEM != 0
    }

    /// Both registers say 24 planes. The XMAP9 reads 0 after reset, so on its own a clear bit proves nothing (an emulator
    /// that never ran the firmware's init would look 24-bit); the colour map must say 24 as well.
    pub fn xl24(&self) -> bool {
        self.planes() == Some(24) && !self.eight_bit_system()
    }
}

/// Reads the board's registers. The byte lanes must be settled first ([`xmap9::probe_lanes`]).
pub fn probe<B: Block>(r: &mut Rex3<B>) -> Result<Board, Timeout> {
    let cmap_revision = cmap::revision(r)?;
    r.wait_backend_idle()?;
    Ok(Board { cmap_revision, xmap_config: xmap9::read_config(r) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rex3::{dcb, reg, Lanes};

    /// REX3 with the two registers behind its display bus, in the lanes it models.
    struct Fake {
        lanes: Lanes,
        cmap_rev: u8,
        xmap_cfg: u8,
        mode: u32,
    }

    impl Block for Fake {
        fn read8(&mut self, _: u32) -> u8 {
            0
        }
        fn write8(&mut self, _: u32, _: u8) {}
        fn read32(&mut self, off: u32) -> u32 {
            if off != reg::DCBDATA0 {
                return 0;
            }
            let (slave, crs) = (self.mode >> 7 & 0xf, self.mode >> 4 & 7);
            let byte = match (slave, crs) {
                (dcb::CMAP0, 6) => self.cmap_rev,
                (dcb::XMAP0, 0) => self.xmap_cfg,
                other => panic!("read {other:?}"),
            };
            self.lanes.word((byte as u32) << 24)
        }
        fn write32(&mut self, off: u32, v: u32) {
            if off == reg::DCBMODE {
                self.mode = v;
            }
        }
        fn sync(&mut self) {}
        fn stall_us(&mut self, _: u32) {}
    }

    #[test]
    fn probing_reads_colour_map_0_and_xmap_0_in_either_lane_rule() {
        for lanes in [Lanes::Fixed, Lanes::Numeric] {
            let mut r = Rex3::new(Fake { lanes, cmap_rev: 0x32, xmap_cfg: 0x01, mode: 0 });
            r.lanes = lanes;
            let b = probe(&mut r).unwrap();
            assert_eq!(b, Board { cmap_revision: 0x32, xmap_config: 0x01 });
            assert!(b.xl24());
        }
    }

    const fn board(cmap_revision: u8, xmap_config: u8) -> Board {
        Board { cmap_revision, xmap_config }
    }

    #[test]
    fn a_24_plane_board_needs_the_colour_map_and_the_xmap_to_agree() {
        // board revision 3, bit 7 clear: 24 planes; configuration with bit 2 clear
        assert!(board(0x32, 0x01).xl24());
        assert!(board(0x22, 0x03).xl24());
        assert!(!board(0x32, 0x05).xl24(), "the firmware configured an 8-bit system");
        assert!(!board(0xb2, 0x01).xl24(), "the colour map says 8 planes");
        assert_eq!(board(0xb2, 0x05).planes(), Some(8));
    }

    #[test]
    fn board_revisions_0_and_1_are_never_taken_for_24_planes() {
        for rev in [0x02, 0x12, 0x82, 0x92] {
            assert_eq!(board(rev, 0).planes(), None);
            assert!(!board(rev, 0).xl24(), "an XMAP9 that is still zero from reset proves nothing");
        }
        assert_eq!(board(0x92, 0).board_revision(), 1);
    }
}
