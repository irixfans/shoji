//! REX3, the Newport graphics engine's host interface (REX3 specification
//! 3.1 and 3.13). Offsets are from the register window, `INDY_BASE` on an Indy.
//!
//! Every access is a 32-bit word: REX3 registers are 64-bit pairs and a
//! doubleword store to one is not defined, so [`Block`] has no 64-bit access.

use mmio::{Block, Lane};

/// REX3 on an Indy: GIO slot 0 at 0x1f000000, registers at `+0xf0000`.
pub const INDY_BASE: u32 = 0x1f0f_0000;
/// Length of the register window.
pub const WINDOW: u32 = 0x1_0000;
/// OR into a register offset to issue the primitive when the register is written.
pub const GO: u32 = 0x800;

pub mod reg {
    pub const DRAWMODE1: u32 = 0x0000;
    pub const DRAWMODE0: u32 = 0x0004;
    pub const COLORBACK: u32 = 0x0018;
    pub const COLORVRAM: u32 = 0x001c;
    pub const ZPATTERN: u32 = 0x0014;
    pub const SETUP: u32 = 0x0030;
    pub const XYMOVE: u32 = 0x0114;
    pub const XYSTARTI: u32 = 0x0150;
    pub const XYENDI: u32 = 0x0154;
    pub const COLORRED: u32 = 0x0200;
    pub const COLORALPHA: u32 = 0x0204;
    pub const COLORGRN: u32 = 0x0208;
    pub const COLORBLUE: u32 = 0x020c;
    pub const SLOPERED: u32 = 0x0210;
    pub const SLOPEALPHA: u32 = 0x0214;
    pub const SLOPEGRN: u32 = 0x0218;
    pub const SLOPEBLUE: u32 = 0x021c;
    pub const WRMASK: u32 = 0x0220;
    pub const COLORI: u32 = 0x0224;
    pub const HOSTRW0: u32 = 0x0230;
    pub const DCBMODE: u32 = 0x0238;
    pub const DCBDATA0: u32 = 0x0240;
    pub const TOPSCAN: u32 = 0x1320;
    pub const XYWIN: u32 = 0x1324;
    pub const CLIPMODE: u32 = 0x1328;
    /// Board configuration; bit 20 is the VRAM type (inferred: Linux and NetBSD name it, nothing reads it).
    pub const CONFIG: u32 = 0x1330;
    /// Reads do not clear the interrupt bits, unlike `STATUS` at 0x1338.
    pub const USER_STATUS: u32 = 0x133c;
}

pub mod status {
    pub const GFX_BUSY: u32 = 1 << 3;
    pub const BACK_BUSY: u32 = 1 << 4;
    pub const GFIFO_LEVEL: u32 = 0x3f << 7;
    pub const BFIFO_LEVEL: u32 = 0x1f << 13;
}

pub mod drawmode0 {
    /// Host reads of the frame buffer (`HOSTRW`).
    pub const READ: u32 = 1;
    pub const DRAW: u32 = 2;
    pub const SCR2SCR: u32 = 3;
    pub const BLOCK: u32 = 1 << 2;
    pub const DOSETUP: u32 = 1 << 5;
    /// Colour comes from HOSTRW, not the shade registers.
    pub const COLOR_HOST: u32 = 1 << 6;
    pub const STOP_X: u32 = 1 << 8;
    pub const STOP_Y: u32 = 1 << 9;
    /// Named in both the Linux and NetBSD headers; the shipped X server sets it on every stipple at draw depth 24.
    pub const LENGTH32: u32 = 1 << 15;
    /// Each write to ZPATTERN's GO address draws one row, 1 bits in the colour, 0 bits left alone.
    pub const EN_ZPATTERN: u32 = 1 << 12;
}

pub mod drawmode1 {
    /// RGB or colour-index planes.
    pub const PLANES_RGB_CI: u32 = 1;
    pub const DRAW_DEPTH_8: u32 = 1 << 3;
    pub const DRAW_DEPTH_24: u32 = 3 << 3;
    /// Several host pixels in one HOSTRW word: four at 8 bits, the first on top.
    pub const RWPACKED: u32 = 1 << 7;
    pub const HOST_DEPTH_8: u32 = 1 << 8;
    /// A 32-bit host pixel: red in bits 7:0, then green, blue, alpha (REX3 specification 3.10).
    pub const HOST_DEPTH_32: u32 = 3 << 8;
    /// Dithering of 1 to 4-bit RGB and of colour index; 24-bit RGB is never dithered (REX3 specification 3.8.2).
    pub const DITHER: u32 = 1 << 16;
    /// Colour is RGB, not a colour index.
    pub const RGBMODE: u32 = 1 << 15;
    pub const COMPARE_ALL: u32 = 7 << 12;
    pub const LOGICOP_SRC: u32 = 3 << 28;
}

/// `CONFIG` bit 20, `FB_TYPE`: the kernel assumes non-TI VRAM and clears it when a fast clear does not read back.
pub const CONFIG_FB_TYPE: u32 = 1 << 20;

/// CLIPMODE with no screen masks and CID checking off (CIDMATCH = 0xf).
pub const CLIPMODE_OFF: u32 = 0xf << 9;

/// Display control bus: the DCBMODE fields (3.1.1.7) and slave addresses (3.13).
pub mod dcb {
    pub const VC2: u32 = 0;
    /// Both colour maps; write only.
    pub const CMAP_ALL: u32 = 1;
    /// The first colour map, which alone answers reads.
    pub const CMAP0: u32 = 2;
    /// Both XMAP9s; write only.
    pub const XMAP_ALL: u32 = 4;
    pub const XMAP0: u32 = 5;
    pub const XMAP1: u32 = 6;

    /// Bytes taken from each DCBDATA word: the most significant ones.
    pub const W4: u32 = 0;
    pub const W1: u32 = 1;
    pub const W2: u32 = 2;
    pub const W3: u32 = 3;
    pub const CRS_INC: u32 = 1 << 3;
    pub const ASYNC_ACK: u32 = 1 << 12;
    pub const SWAP_ENDIAN: u32 = 1 << 28;

    /// Strobe timing in GIO clocks, for slaves that do not acknowledge.
    pub const fn cycles(setup: u32, hold: u32, width: u32) -> u32 {
        setup << 23 | hold << 18 | width << 13
    }

    pub const fn mode(slave: u32, crs: u32, flags: u32) -> u32 {
        flags | crs << 4 | slave << 7
    }
}

/// Which lanes of a word REX3 takes the bytes of a display-bus transfer or a host pixel from, on this CPU.
/// A little-endian CPU's rule is not known (the newport repository's `devices/rex3/byte-lanes.md`); the
/// driver finds it with [`crate::xmap9::probe_lanes`]. Registers are numeric words under both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lanes {
    /// The big-endian constants stand: the first byte of the transfer is bits 31:24.
    Fixed,
    /// Bytes in address order: the first byte of the transfer is bits 7:0.
    Numeric,
}

impl Lanes {
    /// The bus rule in `mmio`'s terms.
    pub const fn lane(self) -> Lane {
        match self {
            Lanes::Fixed => Lane::Through,
            Lanes::Numeric => Lane::Reversed,
        }
    }

    /// The word to store for the transfer whose bytes, first byte on top, are `v`.
    pub const fn word(self, v: u32) -> u32 {
        self.lane().wire32(v)
    }

    /// The transfer's bytes, first byte on top, from a loaded word.
    pub const fn unword(self, w: u32) -> u32 {
        self.word(w)
    }

    /// The word of an unpacked 8-bit host pixel.
    pub const fn pixel(self, p: u8) -> u32 {
        self.word((p as u32) << 24)
    }
}

/// A status poll ran out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeout;

/// Polls of `USER_STATUS` before a wait starts to stall between them.
pub const POLL_LIMIT: u32 = 100_000;
/// The stalled polls after those, `STALL_US` apart: a second in all, which only a board that never answers takes.
const SLOW_POLLS: u32 = 100_000;
pub const STALL_US: u32 = 10;

pub struct Rex3<B: Block> {
    pub b: B,
    pub lanes: Lanes,
    /// Inside a batch: the last `DRAWMODE1`, `DRAWMODE0` and `COLORI` stored, so a repeat is not stored again.
    cache: Option<[Option<u32>; 3]>,
}

impl<B: Block> Rex3<B> {
    pub fn new(b: B) -> Self {
        Rex3 { b, lanes: Lanes::Fixed, cache: None }
    }

    /// Between `batch(true)` and `batch(false)` nothing else may write the engine's draw state (the GL span stream is
    /// one display driver call, which nothing interrupts); outside one every store is made.
    pub fn batch(&mut self, on: bool) {
        self.cache = on.then_some([None; 3]);
    }

    /// A draw-state register (`DRAWMODE1`, `DRAWMODE0`, `COLORI`): inside a batch a store of the value it already holds is skipped.
    #[inline]
    pub fn state(&mut self, r: u32, v: u32) {
        if let Some(c) = &mut self.cache {
            let slot = match r {
                reg::DRAWMODE1 => 0,
                reg::DRAWMODE0 => 1,
                _ => 2,
            };
            if c[slot] == Some(v) {
                return;
            }
            c[slot] = Some(v);
        }
        self.b.write32(r, v);
    }

    #[inline]
    pub fn set(&mut self, r: u32, v: u32) {
        self.b.write32(r, v);
    }

    /// Write a register at its GO address.
    #[inline]
    pub fn go(&mut self, r: u32, v: u32) {
        self.b.write32(r | GO, v);
    }

    #[inline]
    pub fn get(&mut self, r: u32) -> u32 {
        self.b.read32(r)
    }

    fn wait(&mut self, mask: u32) -> Result<(), Timeout> {
        self.poll(POLL_LIMIT, |r| r.get(reg::USER_STATUS) & mask == 0)
    }

    /// Polls `ready` up to `fast` times back to back, then stalls between polls: a count alone is no measure of time, and an
    /// engine can be held off for longer than any count takes.
    pub(crate) fn poll(&mut self, fast: u32, mut ready: impl FnMut(&mut Self) -> bool) -> Result<(), Timeout> {
        for i in 0..fast + SLOW_POLLS {
            if ready(self) {
                return Ok(());
            }
            if i >= fast {
                self.b.stall_us(STALL_US);
            }
        }
        Err(Timeout)
    }

    /// The drawing pipeline and its FIFO are empty.
    pub fn wait_graphics_idle(&mut self) -> Result<(), Timeout> {
        self.wait(status::GFX_BUSY | status::GFIFO_LEVEL)
    }

    /// The display control bus FIFO is empty and the bus idle.
    pub fn wait_backend_idle(&mut self) -> Result<(), Timeout> {
        self.wait(status::BACK_BUSY | status::BFIFO_LEVEL)
    }

    /// `data` holds the transfer's bytes first byte on top, as the big-endian drivers write it.
    pub fn dcb_write(&mut self, mode: u32, data: u32) {
        self.set(reg::DCBMODE, mode);
        self.set(reg::DCBDATA0, self.lanes.word(data));
    }

    /// The slave's data comes back first byte on top.
    pub fn dcb_read(&mut self, mode: u32) -> u32 {
        self.set(reg::DCBMODE, mode);
        let w = self.get(reg::DCBDATA0);
        self.lanes.unword(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// The word rule as it was before it moved to `mmio`.
    fn old_word(l: Lanes, v: u32) -> u32 {
        match l {
            Lanes::Fixed => v,
            Lanes::Numeric => v.swap_bytes(),
        }
    }

    #[derive(Default)]
    struct Fake {
        stores: Vec<(u32, u32)>,
        loads: Vec<u32>,
        word: u32,
    }

    impl Block for Fake {
        fn read8(&mut self, _: u32) -> u8 {
            0
        }
        fn write8(&mut self, _: u32, _: u8) {}
        fn read32(&mut self, off: u32) -> u32 {
            self.loads.push(off);
            self.word
        }
        fn write32(&mut self, off: u32, v: u32) {
            self.stores.push((off, v));
        }
        fn sync(&mut self) {}
        fn stall_us(&mut self, _: u32) {}
    }

    const WORDS: [u32; 5] = [0, 0x1122_3344, 0x8000_0001, 0xff00_00ff, u32::MAX];

    #[test]
    fn the_moved_rule_gives_the_old_words() {
        for l in [Lanes::Fixed, Lanes::Numeric] {
            for v in WORDS {
                assert_eq!(l.word(v), old_word(l, v), "{l:?}");
                assert_eq!(l.unword(v), old_word(l, v), "{l:?}");
                assert_eq!(l.pixel(v as u8), old_word(l, (v as u8 as u32) << 24), "{l:?}");
            }
        }
    }

    #[test]
    fn display_bus_accesses_store_the_old_addresses_and_words() {
        for l in [Lanes::Fixed, Lanes::Numeric] {
            let mut r = Rex3::new(Fake::default());
            r.lanes = l;
            let mut want = Vec::new();
            for (i, v) in WORDS.into_iter().enumerate() {
                let mode = dcb::mode(dcb::XMAP0, i as u32, dcb::W1);
                r.dcb_write(mode, v);
                want.extend([(reg::DCBMODE, mode), (reg::DCBDATA0, old_word(l, v))]);
                r.b.word = v;
                assert_eq!(r.dcb_read(mode), old_word(l, v), "{l:?}");
                want.push((reg::DCBMODE, mode));
            }
            assert_eq!(r.b.stores, want, "{l:?}");
            assert_eq!(r.b.loads, [reg::DCBDATA0; 5]);
        }
    }

    #[test]
    fn the_rules_map_onto_the_mmio_rule() {
        assert_eq!(Lanes::Fixed.lane(), Lane::Through);
        assert_eq!(Lanes::Numeric.lane(), Lane::Reversed);
    }

    /// A board that stays busy until `busy_us` of stalls have passed: an engine held off for a while, however fast it is polled.
    struct HeldOff {
        busy_us: u64,
        stalled: u64,
    }

    impl Block for HeldOff {
        fn read8(&mut self, _: u32) -> u8 {
            0
        }
        fn write8(&mut self, _: u32, _: u8) {}
        fn read32(&mut self, _: u32) -> u32 {
            if self.stalled < self.busy_us { u32::MAX } else { 0 }
        }
        fn write32(&mut self, _: u32, _: u32) {}
        fn sync(&mut self) {}
        fn stall_us(&mut self, us: u32) {
            self.stalled += u64::from(us);
        }
    }

    #[test]
    fn a_wait_outlasts_a_held_off_engine_and_gives_up_on_a_dead_one_after_a_second() {
        let mut r = Rex3::new(HeldOff { busy_us: 100_000, stalled: 0 });
        assert_eq!(r.wait_graphics_idle(), Ok(()));
        let mut dead = Rex3::new(HeldOff { busy_us: u64::MAX, stalled: 0 });
        assert_eq!(dead.wait_backend_idle(), Err(Timeout));
        assert_eq!(dead.b.stalled, 1_000_000);
    }
}
