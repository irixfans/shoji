//! Pushing a linear shadow frame to a board that has no host-addressable pixels, for a client that draws into memory (Setup's
//! text mode). The stage reserves the frame in RAM, the miniport maps it when the client asks for the video memory, and a timer
//! copies each changed band aside and draws it through the head's [`Chip`], as the Express and Indy miniports do for 8 bits.
#![no_std]

#[cfg(test)]
extern crate std;

use gdi_core::{Chip, Mirror, Rect};

/// Scan lines per dirty band.
pub const BAND_ROWS: u32 = 16;
/// A `u64` marks every band of a 1024-line screen.
pub const MAX_BANDS: u32 = 64;
/// `MmMapVideoDisplay` maps a video range in 1 MiB TLB pages and rounds the physical base down to one (observed on the Indy: an
/// unaligned shadow was drawn 0xC0000 bytes early), so a frame starts on a 1 MiB boundary and its last page pair stays reserved.
const PAGE: u32 = 1 << 20;

/// The frame the stage kept out of NT's memory: its physical address and size, both 0 when the stage left none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shadow {
    pub base: u32,
    pub size: u32,
}

impl Shadow {
    pub const NONE: Shadow = Shadow { base: 0, size: 0 };

    pub const fn words(&self) -> [u32; 2] {
        [self.base, self.size]
    }

    pub const fn from_words(w: [u32; 2]) -> Shadow {
        Shadow { base: w[0], size: w[1] }
    }

    /// Whether a frame of `geo` fits: a word-aligned base and room for every pixel.
    pub const fn holds(&self, geo: Geometry) -> bool {
        self.base % 4 == 0 && self.size as u64 >= geo.bytes() as u64
    }

    /// The frame for `geo` and the bytes to reserve for it, placed to end at `top` (a 1 MiB multiple, the end of the RAM the stage
    /// describes). None when the geometry cannot be served or `top` leaves no room.
    pub const fn below(top: u32, geo: Geometry) -> Option<(Shadow, u32)> {
        if !geo.valid() || top % PAGE != 0 {
            return None;
        }
        // whole 1 MiB pages, and an even count so the last TLB page pair is ours
        let pages = (geo.bytes() as u32).div_ceil(PAGE);
        let reserve = (pages + pages % 2) * PAGE;
        if top < reserve {
            return None;
        }
        Some((Shadow { base: top - reserve, size: geo.bytes() as u32 }, reserve))
    }
}

/// The frames a stage keeps for its display nodes, placed one below another from the top of the RAM it describes.
#[derive(Clone, Copy, Debug)]
pub struct Reserve {
    top: u32,
    /// `(first page, end page)` of each frame with its spare pages, in 4 KiB pages.
    kept: [(u32, u32); 4],
    n: usize,
}

impl Reserve {
    /// `ram_end` is the end of the RAM the memory list describes, in bytes; the first frame ends at the megabyte below it.
    pub const fn new(ram_end: u32) -> Reserve {
        Reserve { top: ram_end & !(PAGE - 1), kept: [(0, 0); 4], n: 0 }
    }

    /// The next frame, for a board driven at `geo`; [`Shadow::NONE`] when there is no room or the geometry cannot be served.
    pub fn take(&mut self, geo: Geometry) -> Shadow {
        let Some((shadow, reserve)) = Shadow::below(self.top, geo).filter(|_| self.n < self.kept.len()) else { return Shadow::NONE };
        self.kept[self.n] = (shadow.base >> 12, (shadow.base + reserve) >> 12);
        self.n += 1;
        self.top = shadow.base;
        shadow
    }

    /// The pages the frames taken so far keep out of free memory, as `(first page, end page)`, highest first.
    pub fn regions(&self) -> &[(u32, u32)] {
        &self.kept[..self.n]
    }
}

/// A linear frame, `bytes_per_pixel` bytes a pixel and no row padding, in the pixel format of the mode set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub bytes_per_pixel: u32,
}

impl Geometry {
    pub const fn bands(&self) -> u32 {
        self.height / BAND_ROWS
    }

    pub const fn row_bytes(&self) -> u32 {
        self.width * self.bytes_per_pixel
    }

    pub const fn band_words(&self) -> usize {
        (self.row_bytes() / 4 * BAND_ROWS) as usize
    }

    pub const fn bytes(&self) -> usize {
        (self.row_bytes() * self.height) as usize
    }

    /// Whole words a row, whole bands a frame, and no more bands than the dirty mask holds.
    pub const fn valid(&self) -> bool {
        matches!(self.bytes_per_pixel, 1 | 2 | 4)
            && self.width != 0
            && self.row_bytes() % 4 == 0
            && self.height % BAND_ROWS == 0
            && self.height != 0
            && self.height / BAND_ROWS <= MAX_BANDS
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
    let m = Mirror::new(copy as *const u8, geo.row_bytes() as isize, geo.width as i32, geo.height as i32, geo.bytes_per_pixel);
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
    pub const fn new(geo: Geometry) -> Self {
        Refresher { geo, cursor: 0, dirty: 0 }
    }

    /// Serve another frame (a mode set that changed the size), every band drawn again.
    pub fn set_geometry(&mut self, geo: Geometry) {
        self.geo = geo;
        self.cursor = 0;
        self.dirty = u64::MAX;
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

    const GEO: Geometry = Geometry { width: 32, height: 64, bytes_per_pixel: 1 };
    const GEO32: Geometry = Geometry { width: 8, height: 32, bytes_per_pixel: 4 };

    /// Records the rectangles it was asked to push and the first pixel word of each.
    #[derive(Default)]
    struct Rec(Vec<(Rect, u32)>);

    impl Chip for Rec {
        fn push(&mut self, m: &Mirror, r: Rect) {
            let row = m.row(r.top, r.left, r.right);
            let mut w = [0u8; 4];
            let n = (m.bytes_per_pixel() as usize).min(4);
            w[..n].copy_from_slice(&row[..n]);
            self.0.push((r, u32::from_le_bytes(w)));
        }
    }

    fn frames(geo: Geometry) -> (Vec<u32>, Vec<u32>) {
        (std::vec![0; geo.bytes() / 4], std::vec![0; geo.bytes() / 4])
    }

    #[test]
    fn an_unchanged_shadow_pushes_nothing_and_a_changed_band_is_pushed_once() {
        let (mut shadow, mut copy) = frames(GEO);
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
        let (mut shadow, mut copy) = frames(GEO);
        shadow[0] = 0x0000_0007;
        let mut chip = Rec::default();
        unsafe { push_band(&mut chip, GEO, shadow.as_ptr(), copy.as_mut_ptr(), 0) };
        assert_eq!(chip.0, [(Rect::new(0, 0, 32, 16), 7)]);
    }

    #[test]
    fn a_32_bit_frame_hands_the_head_whole_pixels_at_the_right_rows() {
        let (mut shadow, mut copy) = frames(GEO32);
        // band 1 is rows 16 to 31: a row is 8 words, so its first word is word 16 * 8
        shadow[16 * 8] = 0x00c0_ffee;
        let mut chip = Rec::default();
        let mut rf = Refresher::new(GEO32);
        assert_eq!(unsafe { rf.run(&mut chip, shadow.as_ptr(), copy.as_mut_ptr(), 2, 2) }, Pass { scanned: 2, pushed: 1 });
        assert_eq!(chip.0, [(Rect::new(0, 16, 8, 32), 0x00c0_ffee)]);
        assert_eq!(shadow, copy);
    }

    #[test]
    fn a_change_in_the_last_pixel_of_a_band_is_seen() {
        let (mut shadow, mut copy) = frames(GEO32);
        let last = GEO32.band_words() - 1;
        shadow[last] = 1;
        let mut chip = Rec::default();
        let mut rf = Refresher::new(GEO32);
        assert_eq!(unsafe { rf.run(&mut chip, shadow.as_ptr(), copy.as_mut_ptr(), 2, 2) }.pushed, 1);
        assert_eq!(chip.0[0].0.top, 0);
        assert_eq!(copy[last], 1);
    }

    #[test]
    fn bands_past_the_push_budget_stay_marked_for_the_next_pass() {
        let (mut shadow, mut copy) = frames(GEO);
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
    fn a_new_geometry_draws_every_band_again() {
        let (shadow, mut copy) = frames(GEO32);
        let mut chip = Rec::default();
        let mut rf = Refresher::new(GEO);
        rf.set_geometry(GEO32);
        assert_eq!(unsafe { rf.run(&mut chip, shadow.as_ptr(), copy.as_mut_ptr(), 8, 8) }.pushed, 2);
    }

    #[test]
    fn the_geometries_the_miniports_use_are_valid_and_odd_ones_are_not() {
        assert!(Geometry { width: 1280, height: 1024, bytes_per_pixel: 4 }.valid());
        assert!(Geometry { width: 1280, height: 1024, bytes_per_pixel: 1 }.valid());
        assert!(!Geometry { width: 1282, height: 1024, bytes_per_pixel: 1 }.valid());
        assert!(!Geometry { width: 1280, height: 1030, bytes_per_pixel: 4 }.valid());
        // 1200 lines are 75 bands, more than the mask holds
        assert!(!Geometry { width: 1600, height: 1200, bytes_per_pixel: 4 }.valid());
        assert!(!Geometry { width: 1280, height: 1024, bytes_per_pixel: 3 }.valid());
        assert!(!Geometry { width: 0, height: 1024, bytes_per_pixel: 4 }.valid());
    }

    #[test]
    fn a_frame_is_placed_on_a_megabyte_with_its_last_page_pair_reserved() {
        // the Indy's 1.25 MiB frame keeps its 2 MiB
        let g8 = Geometry { width: 1280, height: 1024, bytes_per_pixel: 1 };
        assert_eq!(Shadow::below(0x1000_0000, g8), Some((Shadow { base: 0x0fe0_0000, size: 0x14_0000 }, 2 << 20)));
        // 5 MiB is five pages, so six are kept
        let g32 = Geometry { width: 1280, height: 1024, bytes_per_pixel: 4 };
        let (s, reserve) = Shadow::below(0x0ff0_0000, g32).unwrap();
        assert_eq!((s.base, s.size, reserve), (0x0ff0_0000 - (6 << 20), 5 << 20, 6 << 20));
        assert_eq!(s.base % (1 << 20), 0);
        assert!(s.holds(g32) && !s.holds(Geometry { width: 1600, height: 1024, bytes_per_pixel: 4 }));
    }

    #[test]
    fn no_frame_is_placed_for_a_bad_geometry_an_unaligned_top_or_too_little_ram() {
        let g32 = Geometry { width: 1280, height: 1024, bytes_per_pixel: 4 };
        assert_eq!(Shadow::below(0x1000_0000 + 4096, g32), None);
        assert_eq!(Shadow::below(4 << 20, g32), None);
        assert_eq!(Shadow::below(0x1000_0000, Geometry { width: 1280, height: 1030, bytes_per_pixel: 4 }), None);
    }

    #[test]
    fn frames_are_placed_one_below_another_from_the_top_of_the_ram() {
        let g = Geometry { width: 1280, height: 1024, bytes_per_pixel: 4 };
        // 256 MiB and a partial megabyte: the top is the megabyte below
        let mut r = Reserve::new((256 << 20) + 0x1234);
        let a = r.take(g);
        let b = r.take(g);
        assert_eq!((a.base, b.base), ((256 << 20) - (6 << 20), (256 << 20) - (12 << 20)));
        assert_eq!(r.regions(), [(a.base >> 12, 256 << 8), (b.base >> 12, a.base >> 12)]);
        assert!(a.holds(g) && b.holds(g));
    }

    #[test]
    fn a_reserve_with_no_room_or_a_bad_geometry_gives_no_frame() {
        let g = Geometry { width: 1280, height: 1024, bytes_per_pixel: 4 };
        let mut small = Reserve::new(4 << 20);
        assert_eq!(small.take(g), Shadow::NONE);
        assert!(small.regions().is_empty());
        let mut r = Reserve::new(64 << 20);
        assert_eq!(r.take(Geometry { width: 1280, height: 1030, bytes_per_pixel: 4 }), Shadow::NONE);
        // the table holds four frames
        let mut many = Reserve::new(128 << 20);
        let got = (0..5).map(|_| many.take(g)).filter(|s| *s != Shadow::NONE).count();
        assert_eq!((got, many.regions().len()), (4, 4));
    }

    #[test]
    fn the_words_round_trip() {
        let s = Shadow { base: 0x0fa0_0000, size: 5 << 20 };
        assert_eq!(Shadow::from_words(s.words()), s);
        assert_eq!(Shadow::from_words([0, 0]), Shadow::NONE);
    }
}
