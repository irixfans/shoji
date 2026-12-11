//! The two board tests the IRIX kernel runs at start-up and the Indigo2's board-revision read (newport repository
//! `platforms/newport/README.md`, "How software finds the depth"; `fbdepth` and `newportInitInfo` in the 6.5.22 IP22 driver).
//! They write and read pixels (0, 0) onward through REX3's host port, so they run before the display is set up.

use mmio::Block;
use crate::rex3::{dcb, drawmode0 as dm0, reg, Rex3, Timeout, CONFIG_FB_TYPE};

/// The Indigo2's board-revision device on the display bus: slave 0xA, register 0, one byte.
pub const BOARD_REV_SLAVE: u32 = 0xa;
/// The mode word the kernel uses for it: strobe setup 1, hold 1, width 2, one byte.
pub const BOARD_REV_MODE: u32 = dcb::mode(BOARD_REV_SLAVE, 0, dcb::cycles(1, 1, 2) | dcb::W1);

/// The 12-bit write-and-read test's draw state: planes 1, draw depth 12, packed host access at 12 bits, compare always,
/// colour index, logic op copy, prefetch (`0x34007291`).
const DEPTH_TEST_DRAWMODE1: u32 = 0x3400_7291;
/// Draw, block addressing, host colour; the same with the read opcode.
const DEPTH_TEST_WRITE: u32 = dm0::DRAW | dm0::BLOCK | dm0::COLOR_HOST;
const DEPTH_TEST_READ: u32 = dm0::READ | dm0::BLOCK | dm0::COLOR_HOST;
/// Two 12-bit pixels packed in one word, and what survives a 24-plane board's mask.
const PAIR: u32 = 0x0abc_0def;
const PAIR_MASK: u32 = 0x0fff_0fff;

/// The frame buffer's planes by writing the packed pair 0xabc, 0xdef to pixels (0, 0) and (1, 0) at 12-bit depth and reading
/// them back: both survive on 24 planes, anything else is 8. The kernel runs it when the colour map's board revision is
/// below 2 or the machine is an Indigo2; `forced_depth` there overrides it, and no shipped program sets that.
pub fn depth<B: Block>(r: &mut Rex3<B>) -> Result<u8, Timeout> {
    r.wait_graphics_idle()?;
    r.set(reg::WRMASK, 0xfff);
    r.set(reg::XYSTARTI, 0);
    r.set(reg::XYENDI, 0x0001_0000);
    r.set(reg::DRAWMODE1, DEPTH_TEST_DRAWMODE1);
    r.set(reg::DRAWMODE0, DEPTH_TEST_WRITE);
    // host pixels follow the lane rule the display bus does (the packed pair is a transfer, first byte on top)
    let word = r.lanes.word(PAIR);
    r.go(reg::HOSTRW0, word);
    r.wait_graphics_idle()?;
    r.set(reg::XYSTARTI, 0);
    r.set(reg::XYENDI, 0x0001_0000);
    r.set(reg::DRAWMODE0, DEPTH_TEST_READ);
    let w = r.get(reg::HOSTRW0 | crate::rex3::GO);
    let back = r.lanes.unword(w);
    r.wait_graphics_idle()?;
    r.set(reg::WRMASK, 0xffff_ffff);
    r.set(reg::DRAWMODE1, crate::HOST_DRAWMODE1);
    Ok(if back & PAIR_MASK == PAIR { 24 } else { 8 })
}

/// The fast-clear column mask is assumed non-TI VRAM and falls back to TI mode when a fast clear does not read back: clear
/// pixels (0, 0) to (10, 0) plainly, set `CONFIG` bit 20, fast-clear them with 0xa5 and read pixel (0, 0). Returns whether
/// bit 20 stays set; the bit is left as the test decided. Which part the bit means is inferred from the specification's names.
pub fn fast_clear_keeps_non_ti<B: Block>(r: &mut Rex3<B>) -> Result<bool, Timeout> {
    const BLOCK_DRAW: u32 = dm0::DRAW | dm0::BLOCK | dm0::DOSETUP | dm0::STOP_X | dm0::STOP_Y;
    const FAST_CLEAR_DRAWMODE1: u32 = 0x3002_7109;
    const FAST_CLEAR_DRAWMODE0: u32 = 0x326;
    let end = 10u32 << 16;
    let config = r.get(reg::CONFIG);
    r.wait_graphics_idle()?;
    r.set(reg::WRMASK, 0xff);
    r.set(reg::DRAWMODE1, crate::HOST_DRAWMODE1);
    r.set(reg::DRAWMODE0, BLOCK_DRAW);
    r.set(reg::COLORI, 0);
    r.set(reg::XYSTARTI, 0);
    r.go(reg::XYENDI, end);
    r.wait_graphics_idle()?;
    r.set(reg::CONFIG, config | CONFIG_FB_TYPE);
    r.set(reg::DRAWMODE1, FAST_CLEAR_DRAWMODE1);
    r.set(reg::DRAWMODE0, FAST_CLEAR_DRAWMODE0);
    r.set(reg::COLORVRAM, 0xa5);
    r.set(reg::XYSTARTI, 0);
    r.go(reg::XYENDI, end);
    r.wait_graphics_idle()?;
    // pixel (0, 0) back at 8 bits, packed: the first byte is the top of the word
    r.set(reg::DRAWMODE1, crate::HOST_DRAWMODE1 | crate::rex3::drawmode1::RWPACKED);
    r.set(reg::DRAWMODE0, DEPTH_TEST_READ);
    r.set(reg::XYSTARTI, 0);
    r.set(reg::XYENDI, 0);
    let w = r.get(reg::HOSTRW0 | crate::rex3::GO);
    let first = (r.lanes.unword(w) >> 24) as u8;
    r.wait_graphics_idle()?;
    let keep = first == 0xa5;
    if !keep {
        r.set(reg::CONFIG, config & !CONFIG_FB_TYPE);
    }
    r.set(reg::WRMASK, 0xffff_ffff);
    r.set(reg::DRAWMODE1, crate::HOST_DRAWMODE1);
    Ok(keep)
}

/// An Indigo2's board revision: bits 7:5 of the byte at display-bus device 0xA. The driver maps raw 7 to 1 and raw 0 to 2 and
/// uses anything else as read. Unknown: what the device is, and what the 4 then 7 the kernel writes to it afterwards do.
pub fn indigo2_revision<B: Block>(r: &mut Rex3<B>) -> Result<u8, Timeout> {
    r.wait_backend_idle()?;
    let raw = (r.dcb_read(BOARD_REV_MODE) >> 24) as u8 >> 5 & 7;
    Ok(match raw {
        7 => 1,
        0 => 2,
        v => v,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rex3::{Lanes, GO};
    use std::vec::Vec;

    /// REX3 as far as the tests need it: the draw state the probes write, the display bus's board register and a frame buffer
    /// that keeps `kept` of a host word.
    struct Fake {
        writes: Vec<(u32, u32)>,
        mode: u32,
        board_byte: u8,
        /// Bits of a packed host word the planes keep.
        kept: u32,
        host: u32,
        config: u32,
        /// The VRAM type the fast clear works on: bit 20 set means non-TI.
        non_ti: bool,
        fast_cleared: bool,
        fast_clear_value: u32,
        /// The wire form of a host word is byte-reversed (a little-endian CPU's lane rule).
        swap: bool,
    }

    impl Fake {
        fn new(kept: u32) -> Fake {
            Fake { writes: Vec::new(), mode: 0, board_byte: 0, kept, host: 0, config: 0, non_ti: true, fast_cleared: false, fast_clear_value: 0, swap: false }
        }
        fn at(&self, reg: u32) -> Vec<u32> {
            self.writes.iter().filter(|w| w.0 == reg).map(|w| w.1).collect()
        }
    }

    impl Block for Fake {
        fn read8(&mut self, _: u32) -> u8 {
            0
        }
        fn write8(&mut self, _: u32, _: u8) {}
        fn read32(&mut self, off: u32) -> u32 {
            match off {
                reg::DCBDATA0 => (self.board_byte as u32) << 24,
                o if o == reg::HOSTRW0 | GO => {
                    if self.fast_cleared {
                        // first pixel in the top byte; a clear that the VRAM type ignores leaves 0
                        let ok = self.config & CONFIG_FB_TYPE != 0 && self.non_ti || self.config & CONFIG_FB_TYPE == 0 && !self.non_ti;
                        return if ok { self.fast_clear_value << 24 } else { 0 };
                    }
                    let w = if self.swap { self.host.swap_bytes() } else { self.host };
                    let kept = w & self.kept;
                    if self.swap { kept.swap_bytes() } else { kept }
                }
                reg::CONFIG => self.config,
                _ => 0,
            }
        }
        fn write32(&mut self, off: u32, v: u32) {
            self.writes.push((off, v));
            match off {
                reg::DCBMODE => self.mode = v,
                o if o == reg::HOSTRW0 | GO => self.host = v,
                reg::CONFIG => self.config = v,
                reg::COLORVRAM => {
                    self.fast_cleared = true;
                    self.fast_clear_value = v;
                }
                _ => {}
            }
        }
        fn sync(&mut self) {}
        fn stall_us(&mut self, _: u32) {}
    }

    #[test]
    fn the_board_revision_mode_word_is_the_one_the_kernel_writes() {
        assert_eq!(BOARD_REV_MODE, 0x0084_4501);
    }

    #[test]
    fn the_write_and_read_test_sends_the_kernels_state_and_the_packed_pair() {
        let mut r = Rex3::new(Fake::new(0x0fff_0fff));
        assert_eq!(depth(&mut r), Ok(24));
        let f = &r.b;
        assert_eq!(f.at(reg::WRMASK)[0], 0xfff);
        assert_eq!(f.at(reg::XYSTARTI), [0, 0]);
        assert_eq!(f.at(reg::XYENDI), [0x0001_0000, 0x0001_0000]);
        assert_eq!(f.at(reg::DRAWMODE1)[0], 0x3400_7291);
        assert_eq!(f.at(reg::DRAWMODE0), [0x46, 0x45]);
        assert_eq!(f.at(reg::HOSTRW0 | GO), [0x0abc_0def]);
    }

    #[test]
    fn an_8_plane_board_loses_the_upper_pixel_bits_and_reads_8() {
        for kept in [0x00ff_00ff, 0x0000_00ff, 0x0fff_0000, 0] {
            let mut r = Rex3::new(Fake::new(kept));
            assert_eq!(depth(&mut r), Ok(8), "{kept:#x}");
        }
    }

    #[test]
    fn the_packed_pair_goes_through_the_lane_rule_both_ways() {
        let mut f = Fake::new(0x0fff_0fff);
        f.swap = true;
        let mut r = Rex3::new(f);
        r.lanes = Lanes::Numeric;
        assert_eq!(depth(&mut r), Ok(24));
        assert_eq!(r.b.at(reg::HOSTRW0 | GO), [0x0abc_0def_u32.swap_bytes()]);
    }

    #[test]
    fn the_depth_test_leaves_the_draw_state_a_mode_set_expects() {
        let mut r = Rex3::new(Fake::new(0x0fff_0fff));
        depth(&mut r).unwrap();
        assert_eq!(*r.b.at(reg::WRMASK).last().unwrap(), 0xffff_ffff);
        assert_eq!(*r.b.at(reg::DRAWMODE1).last().unwrap(), crate::HOST_DRAWMODE1);
    }

    #[test]
    fn an_indigo2_revision_is_bits_7_to_5_with_7_as_1_and_0_as_2() {
        for (byte, want) in [(0xe0u8, 1u8), (0x00, 2), (0x20, 1), (0x40, 2), (0x60, 3), (0x9f, 4), (0xff, 1), (0x1f, 2)] {
            let mut f = Fake::new(0);
            f.board_byte = byte;
            let mut r = Rex3::new(f);
            assert_eq!(indigo2_revision(&mut r), Ok(want), "{byte:#x}");
            assert_eq!(r.b.mode, BOARD_REV_MODE);
        }
    }

    #[test]
    fn a_fast_clear_that_reads_back_keeps_the_non_ti_bit() {
        let mut r = Rex3::new(Fake::new(0));
        assert_eq!(fast_clear_keeps_non_ti(&mut r), Ok(true));
        assert_eq!(r.b.config & CONFIG_FB_TYPE, CONFIG_FB_TYPE);
        let f = &r.b;
        assert_eq!(f.at(reg::COLORVRAM), [0xa5]);
        assert_eq!(f.at(reg::DRAWMODE1)[1..2], [0x3002_7109]);
        assert!(f.at(reg::DRAWMODE0).contains(&0x326));
        assert_eq!(f.at(reg::XYENDI | GO)[..2], [10 << 16, 10 << 16]);
    }

    #[test]
    fn a_fast_clear_that_does_not_read_back_falls_back_to_ti_mode() {
        let mut f = Fake::new(0);
        f.non_ti = false;
        f.config = 0x0001_2345;
        let mut r = Rex3::new(f);
        assert_eq!(fast_clear_keeps_non_ti(&mut r), Ok(false));
        assert_eq!(r.b.config, 0x0001_2345, "the other CONFIG bits are as they were");
        assert_eq!(r.b.at(reg::CONFIG), [0x0001_2345 | CONFIG_FB_TYPE, 0x0001_2345]);
    }
}
