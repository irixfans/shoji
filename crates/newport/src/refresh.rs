//! Pushing a linear 8-bit shadow frame buffer to the screen through REX3, for a client (Setup's text mode, the stock
//! `framebuf.dll`) that draws into memory. Newport has no host-addressable pixels, so changed bands are rewritten a pixel a word.

use mmio::Block;
use crate::rex3::{drawmode0 as dm0, reg, Rex3, Timeout};
use crate::HOST_DRAWMODE1;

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
    pub const INDY: Geometry = Geometry { width: crate::WIDTH, height: crate::HEIGHT };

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

/// Draw band `band` of the shadow on the screen and record it in the copy: a block draw with pixels from the host,
/// one word write to HOSTRW0's GO address a pixel, in the byte lane `rex.lanes` names.
///
/// # Safety
/// Both pointers must be valid for `geo.bytes()` bytes, word aligned; the copy must be writable.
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
            let word = rex.lanes.pixel(px);
            rex.go(reg::HOSTRW0, word);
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
