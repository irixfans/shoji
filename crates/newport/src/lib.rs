//! Newport graphics in 8-bit colour-index mode: bring the display up, load the
//! palette, and push shadow-buffer pixels to the screen through REX3. The display chips behind it
//! are [`rex3`] (the host interface), [`vc2`], [`xmap9`] and [`cmap`]; [`config`] reads the
//! display node's configuration data.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod cmap;
pub mod config;
pub mod display;
pub mod rex3;
pub mod vc2;
pub mod xmap9;

use mmio::Block;
use crate::rex3::{dcb, drawmode0 as dm0, drawmode1 as dm1, reg, Rex3, Timeout};

pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 1024;
/// The window offset REX3 wants so that (0, 0) is the screen's upper left.
pub const XYWIN_BIAS: u32 = 4096 << 16 | 4096;
/// With this TOPSCAN, frame-buffer row 0 is the top scan line.
pub const TOPSCAN_ROW0: u32 = 0x3ff;

/// Host pixel writes: colour index, 8 bits drawn, 8 bits per host pixel and one
/// pixel per word (RWPACKED stays off), copy replaces.
pub const HOST_DRAWMODE1: u32 =
    dm1::PLANES_RGB_CI | dm1::DRAW_DEPTH_8 | dm1::HOST_DEPTH_8 | dm1::COMPARE_ALL | dm1::LOGICOP_SRC;

pub struct Newport<B: Block> {
    pub rex: Rex3<B>,
}

impl<B: Block> Newport<B> {
    pub fn new(b: B) -> Self {
        Newport { rex: Rex3::new(b) }
    }

    /// 1280x1024, 8-bit colour index. The timing tables stay the firmware's.
    pub fn set_mode(&mut self) -> Result<(), Timeout> {
        let r = &mut self.rex;
        r.wait_graphics_idle()?;
        r.wait_backend_idle()?;
        vc2::enable_video(r);
        r.set(reg::CLIPMODE, rex3::CLIPMODE_OFF);
        xmap9::write_reg(r, dcb::XMAP_ALL, xmap9::crs::CURSOR_CMAP_MSB, 0);
        for entry in 0..xmap9::ENTRIES {
            xmap9::write_mode(r, entry, xmap9::MODE_CI8)?;
        }
        xmap9::write_reg(r, dcb::XMAP_ALL, xmap9::crs::MODE_ADDR, 0);
        r.set(reg::XYWIN, XYWIN_BIAS);
        r.set(reg::TOPSCAN, TOPSCAN_ROW0);
        r.set(reg::WRMASK, 0xffff_ffff);
        r.set(reg::DRAWMODE1, HOST_DRAWMODE1);
        r.wait_backend_idle()
    }

    /// Load `rgb` into colour-map entries starting at `first`.
    pub fn load_palette<I: IntoIterator<Item = [u8; 3]>>(&mut self, first: u16, rgb: I) -> Result<(), Timeout> {
        for (i, c) in rgb.into_iter().enumerate() {
            cmap::set_entry(&mut self.rex, first + i as u16, c)?;
        }
        Ok(())
    }

    /// Back to the 16 text colours the boot console draws with.
    pub fn restore_console_palette(&mut self) -> Result<(), Timeout> {
        self.load_palette(0, CONSOLE_PALETTE)
    }
}

/// The standard 16-colour text palette.
pub const CONSOLE_PALETTE: [[u8; 3]; 16] = [
    [0x00, 0x00, 0x00], [0xaa, 0x00, 0x00], [0x00, 0xaa, 0x00], [0xaa, 0xaa, 0x00],
    [0x00, 0x00, 0xaa], [0xaa, 0x00, 0xaa], [0x00, 0xaa, 0xaa], [0xaa, 0xaa, 0xaa],
    [0x55, 0x55, 0x55], [0xff, 0x55, 0x55], [0x55, 0xff, 0x55], [0xff, 0xff, 0x55],
    [0x55, 0x55, 0xff], [0xff, 0x55, 0xff], [0x55, 0xff, 0xff], [0xff, 0xff, 0xff],
];

/// Scan lines per dirty band.
pub const BAND_ROWS: u32 = 16;
/// A `u64` marks every band of a 1024-line screen.
pub const MAX_BANDS: u32 = 64;

/// A linear 8-bit frame buffer, one byte per pixel, width a multiple of four.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
}

impl Geometry {
    pub const INDY: Geometry = Geometry { width: WIDTH, height: HEIGHT };

    pub const fn bands(&self) -> u32 {
        self.height / BAND_ROWS
    }

    pub const fn band_words(&self) -> usize {
        (self.width / 4 * BAND_ROWS) as usize
    }

    pub const fn bytes(&self) -> usize {
        (self.width * self.height) as usize
    }

    pub const fn valid(&self) -> bool {
        self.width % 4 == 0 && self.height % BAND_ROWS == 0 && self.height / BAND_ROWS <= MAX_BANDS && self.width <= 4096
    }
}

/// Does band `band` of the shadow differ from the copy of what was last pushed?
///
/// # Safety
/// Both pointers must be valid for reads of `geo.bytes()` bytes and word aligned.
pub unsafe fn band_differs(geo: Geometry, shadow: *const u32, copy: *const u32, band: u32) -> bool {
    let first = band as usize * geo.band_words();
    (first..first + geo.band_words()).any(|i| shadow.add(i).read_volatile() != copy.add(i).read())
}

/// Draw band `band` of the shadow on the screen and record it in the copy.
///
/// Block draw over the band with pixels from the host: each pixel is one word
/// write to HOSTRW0's GO address with the colour index in the top byte.
///
/// # Safety
/// Both pointers must be valid for `geo.bytes()` bytes, word aligned; the copy
/// must be writable.
pub unsafe fn push_band<B: Block>(
    rex: &mut Rex3<B>,
    geo: Geometry,
    shadow: *const u32,
    copy: *mut u32,
    band: u32,
) -> Result<(), Timeout> {
    let y0 = band * BAND_ROWS;
    rex.wait_graphics_idle()?;
    rex.set(reg::DRAWMODE1, HOST_DRAWMODE1);
    rex.set(reg::DRAWMODE0, dm0::DRAW | dm0::BLOCK | dm0::COLOR_HOST);
    rex.set(reg::XYSTARTI, y0);
    rex.set(reg::XYENDI, (geo.width - 1) << 16 | (y0 + BAND_ROWS - 1));
    rex.set(reg::SETUP, 0);
    let first = band as usize * geo.band_words();
    for i in first..first + geo.band_words() {
        let w = shadow.add(i).read_volatile();
        copy.add(i).write(w);
        // little-endian word: the first pixel is the low byte
        for px in w.to_le_bytes() {
            rex.go(reg::HOSTRW0, (px as u32) << 24);
        }
    }
    Ok(())
}

/// What one refresher pass did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pass {
    pub scanned: u32,
    pub pushed: u32,
}

/// Walks the bands round-robin, a few at a time, so each pass is short.
pub struct Refresher {
    geo: Geometry,
    cursor: u32,
    dirty: u64,
}

impl Refresher {
    pub fn new(geo: Geometry) -> Self {
        Refresher { geo, cursor: 0, dirty: 0 }
    }

    /// Push every band again (after a mode set or a hand-back).
    pub fn invalidate(&mut self) {
        self.dirty = u64::MAX;
    }

    /// Scan up to `scan` bands from the cursor and push the changed ones, at
    /// most `push` of them; a changed band past the push budget stays marked
    /// and the next pass starts there. A pass that times out leaves its band marked.
    ///
    /// # Safety
    /// As for [`push_band`].
    pub unsafe fn run<B: Block>(
        &mut self,
        rex: &mut Rex3<B>,
        shadow: *const u32,
        copy: *mut u32,
        scan: u32,
        push: u32,
    ) -> Result<Pass, Timeout> {
        let bands = self.geo.bands();
        let mut pass = Pass::default();
        while pass.scanned < scan.min(bands) {
            let b = self.cursor;
            let marked = self.dirty >> b & 1 != 0;
            if marked || band_differs(self.geo, shadow, copy, b) {
                if pass.pushed == push {
                    self.dirty |= 1 << b;
                    break;
                }
                self.dirty |= 1 << b;
                push_band(rex, self.geo, shadow, copy, b)?;
                self.dirty &= !(1 << b);
                pass.pushed += 1;
            }
            pass.scanned += 1;
            self.cursor = (b + 1) % bands;
        }
        Ok(pass)
    }
}
