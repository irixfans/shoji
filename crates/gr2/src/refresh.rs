//! Pushing a linear 8-bit shadow frame to the screen for a client that draws into memory (Setup's text mode). The board has no
//! host-addressable pixels, so each changed band is copied aside and drawn as runs through the head ([`crate::gdi::Chip`]).
use gdi_core::{Chip, Mirror, Rect};

/// Scan lines per dirty band.
pub const BAND_ROWS: u32 = 16;
/// A `u64` marks every band of a 1024-line screen.
pub const MAX_BANDS: u32 = 64;

/// A linear 8-bit frame, one byte per pixel, width a multiple of four.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
}

impl Geometry {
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
        self.width % 4 == 0 && self.height % BAND_ROWS == 0 && self.height / BAND_ROWS <= MAX_BANDS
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

/// Take band `band` of the shadow into the copy, then draw the copy's band: what is drawn is exactly what the copy records,
/// even if the client writes the shadow meanwhile.
///
/// # Safety
/// As for [`band_differs`]; the copy must be writable.
pub unsafe fn push_band<C: Chip>(chip: &mut C, geo: Geometry, shadow: *const u32, copy: *mut u32, band: u32) {
    let first = band as usize * geo.band_words();
    for i in first..first + geo.band_words() {
        copy.add(i).write(shadow.add(i).read_volatile());
    }
    let m = Mirror::new(copy as *const u8, geo.width as isize, geo.width as i32, geo.height as i32, 1);
    let y0 = (band * BAND_ROWS) as i32;
    chip.push(&m, Rect::new(0, y0, geo.width as i32, y0 + BAND_ROWS as i32));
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

    /// Scan up to `scan` bands from the cursor and push the changed ones, at most `push` of them; a changed band past the
    /// push budget stays marked and the next pass starts there.
    ///
    /// # Safety
    /// As for [`push_band`].
    pub unsafe fn run<C: Chip>(&mut self, chip: &mut C, shadow: *const u32, copy: *mut u32, scan: u32, push: u32) -> Pass {
        let bands = self.geo.bands();
        let mut pass = Pass::default();
        while pass.scanned < scan.min(bands) {
            let b = self.cursor;
            if self.dirty >> b & 1 != 0 || band_differs(self.geo, shadow, copy, b) {
                if pass.pushed == push {
                    self.dirty |= 1 << b;
                    break;
                }
                push_band(chip, self.geo, shadow, copy, b);
                self.dirty &= !(1 << b);
                pass.pushed += 1;
            }
            pass.scanned += 1;
            self.cursor = (b + 1) % bands;
        }
        pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    const GEO: Geometry = Geometry { width: 32, height: 64 };

    /// Records the rectangles it was asked to push and the first pixel of each.
    #[derive(Default)]
    struct Rec(Vec<(Rect, u8)>);

    impl Chip for Rec {
        fn push(&mut self, m: &Mirror, r: Rect) {
            self.0.push((r, m.row(r.top, r.left, r.right)[0]));
        }
    }

    fn frames() -> (Vec<u32>, Vec<u32>) {
        (std::vec![0; GEO.bytes() / 4], std::vec![0; GEO.bytes() / 4])
    }

    #[test]
    fn an_unchanged_shadow_pushes_nothing_and_a_changed_band_is_pushed_once() {
        let (mut shadow, mut copy) = frames();
        let mut chip = Rec::default();
        let mut rf = Refresher::new(GEO);
        assert_eq!(unsafe { rf.run(&mut chip, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4) }, Pass { scanned: 4, pushed: 0 });
        shadow[GEO.band_words() + 3] ^= 0x100;
        shadow[3 * GEO.band_words()] ^= 1;
        assert_eq!(unsafe { rf.run(&mut chip, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4) }, Pass { scanned: 4, pushed: 2 });
        assert_eq!(chip.0.iter().map(|(r, _)| (r.top, r.bottom, r.right)).collect::<Vec<_>>(), [(16, 32, 32), (48, 64, 32)]);
        assert_eq!(shadow, copy);
        assert_eq!(unsafe { rf.run(&mut chip, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4) }.pushed, 0);
    }

    #[test]
    fn the_band_drawn_is_the_band_copied() {
        let (mut shadow, mut copy) = frames();
        shadow[0] = 0x0000_0007;
        let mut chip = Rec::default();
        unsafe { push_band(&mut chip, GEO, shadow.as_ptr(), copy.as_mut_ptr(), 0) };
        assert_eq!(chip.0, [(Rect::new(0, 0, 32, 16), 7)]);
    }

    #[test]
    fn bands_past_the_push_budget_stay_marked_for_the_next_pass() {
        let (mut shadow, mut copy) = frames();
        shadow.iter_mut().for_each(|w| *w = 0x0101_0101);
        let mut chip = Rec::default();
        let mut rf = Refresher::new(GEO);
        assert_eq!(unsafe { rf.run(&mut chip, shadow.as_ptr(), copy.as_mut_ptr(), 4, 2) }, Pass { scanned: 2, pushed: 2 });
        // the pass resumes at the band the budget stopped it on, then finds the first two already drawn
        assert_eq!(unsafe { rf.run(&mut chip, shadow.as_ptr(), copy.as_mut_ptr(), 4, 2) }, Pass { scanned: 4, pushed: 2 });
        assert_eq!(chip.0.iter().map(|(r, _)| r.top).collect::<Vec<_>>(), [0, 16, 32, 48]);
        rf.invalidate();
        assert_eq!(unsafe { rf.run(&mut chip, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4) }.pushed, 4);
    }

    #[test]
    fn the_geometry_the_miniport_uses_is_valid() {
        assert!(Geometry { width: 1280, height: 1024 }.valid());
        assert!(!Geometry { width: 1282, height: 1024 }.valid());
        assert!(!Geometry { width: 1280, height: 1030 }.valid());
    }
}
