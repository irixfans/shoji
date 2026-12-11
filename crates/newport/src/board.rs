//! What the board is: its revision and plane count. An XL24 has 24 colour planes where an XL8 has 8, and only it can show a
//! 24-bit RGB pixel. The rule is the newport repository's `platforms/newport/README.md` (the PROM's `Ng1InitInfo` and the kernel's `fbdepth`).

use mmio::Block;
use crate::rex3::{Rex3, Timeout};
use crate::{cmap, probe, xmap9};

/// Two registers the firmware set, and what the kernel's two further board tests found when they ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pub cmap_revision: u8,
    pub xmap_config: u8,
    /// The planes the 12-bit write-and-read test found, when it ran ([`probe::depth`]).
    pub probed_planes: Option<u8>,
    /// An Indigo2's board revision, from display-bus device 0xA ([`probe::indigo2_revision`]).
    pub indigo2_revision: Option<u8>,
}

impl Board {
    pub const fn new(cmap_revision: u8, xmap_config: u8) -> Board {
        Board { cmap_revision, xmap_config, probed_planes: None, indigo2_revision: None }
    }

    pub fn board_revision(&self) -> u8 {
        self.indigo2_revision.unwrap_or(cmap::board_revision(self.cmap_revision))
    }

    /// 8 or 24: the write-and-read test's answer when it ran, else the colour map's depth bit; None on board revisions 0 and
    /// 1, whose register carries no bit, until the test has run.
    pub fn planes(&self) -> Option<u8> {
        self.probed_planes.or_else(|| cmap::planes(self.cmap_revision))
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

/// Reads the board's registers, with no test of the planes. The byte lanes must be settled first ([`xmap9::probe_lanes`]).
pub fn probe<B: Block>(r: &mut Rex3<B>) -> Result<Board, Timeout> {
    let cmap_revision = cmap::revision(r)?;
    r.wait_backend_idle()?;
    Ok(Board::new(cmap_revision, xmap9::read_config(r)))
}

/// The same, then the planes the way the kernel's `fbdepth` finds them: an Indigo2 always runs the write-and-read test (and
/// takes its board revision from device 0xA), an Indy only when the colour map's board revision is below 2.
pub fn detect<B: Block>(r: &mut Rex3<B>, indigo2: bool) -> Result<Board, Timeout> {
    let mut b = probe(r)?;
    if indigo2 {
        b.indigo2_revision = Some(probe::indigo2_revision(r)?);
    }
    if indigo2 || b.planes().is_none() {
        b.probed_planes = Some(probe::depth(r)?);
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rex3::{self, dcb, reg, Lanes};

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
            assert_eq!(b, Board::new(0x32, 0x01));
            assert!(b.xl24());
        }
    }

    const fn board(cmap_revision: u8, xmap_config: u8) -> Board {
        Board::new(cmap_revision, xmap_config)
    }

    #[test]
    fn a_24_plane_board_needs_the_colour_map_and_the_xmap_to_agree() {
        assert!(board(0x32, 0x01).xl24());
        assert!(board(0x22, 0x03).xl24());
        assert!(!board(0x32, 0x05).xl24(), "the firmware configured an 8-bit system");
        assert!(!board(0xb2, 0x01).xl24(), "the colour map says 8 planes");
        assert_eq!(board(0xb2, 0x05).planes(), Some(8));
    }

    /// A Fake with the colour map and XMAP9 registers and the host port of the write-and-read test.
    struct Probed {
        inner: Fake,
        kept: u32,
        host: u32,
        indigo2_byte: u8,
    }

    impl Block for Probed {
        fn read8(&mut self, _: u32) -> u8 {
            0
        }
        fn write8(&mut self, _: u32, _: u8) {}
        fn read32(&mut self, off: u32) -> u32 {
            if off == reg::DCBDATA0 && self.inner.mode >> 7 & 0xf == 0xa {
                return (self.indigo2_byte as u32) << 24;
            }
            if off == reg::HOSTRW0 | rex3::GO {
                return self.host & self.kept;
            }
            self.inner.read32(off)
        }
        fn write32(&mut self, off: u32, v: u32) {
            if off == reg::HOSTRW0 | rex3::GO {
                self.host = v;
            }
            self.inner.write32(off, v);
        }
        fn sync(&mut self) {}
        fn stall_us(&mut self, _: u32) {}
    }

    fn probed(cmap_rev: u8, kept: u32, indigo2_byte: u8) -> Rex3<Probed> {
        Rex3::new(Probed { inner: Fake { lanes: Lanes::Fixed, cmap_rev, xmap_cfg: 0x01, mode: 0 }, kept, host: 0, indigo2_byte })
    }

    #[test]
    fn a_board_of_revision_0_or_1_is_told_apart_by_the_write_and_read_test() {
        for rev in [0x02u8, 0x92] {
            let b = detect(&mut probed(rev, 0x0fff_0fff, 0), false).unwrap();
            assert_eq!((b.planes(), b.xl24()), (Some(24), true), "{rev:#x}");
            let b = detect(&mut probed(rev, 0x00ff_00ff, 0), false).unwrap();
            assert_eq!((b.planes(), b.xl24()), (Some(8), false), "{rev:#x}");
        }
    }

    #[test]
    fn an_indy_board_with_a_depth_bit_runs_no_test() {
        // revision 3 says 24 and the host port would say 8: the register wins, as in the kernel
        let b = detect(&mut probed(0x32, 0, 0), false).unwrap();
        assert_eq!((b.planes(), b.probed_planes, b.indigo2_revision), (Some(24), None, None));
    }

    #[test]
    fn an_indigo2_always_runs_the_test_and_takes_its_revision_from_device_a() {
        // the colour map says 8 planes (0xb2) but the test sees 24: the test is the Indigo2's answer
        let b = detect(&mut probed(0xb2, 0x0fff_0fff, 0xe0), true).unwrap();
        assert_eq!((b.planes(), b.board_revision(), b.indigo2_revision), (Some(24), 1, Some(1)));
        let b = detect(&mut probed(0x32, 0x00ff_00ff, 0x00), true).unwrap();
        assert_eq!((b.planes(), b.board_revision()), (Some(8), 2));
    }

    #[test]
    fn a_board_that_was_never_tested_keeps_its_unknown_planes() {
        assert_eq!(board(0x92, 0).planes(), None);
        assert_eq!(Board { probed_planes: Some(24), ..board(0x92, 0) }.planes(), Some(24));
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
