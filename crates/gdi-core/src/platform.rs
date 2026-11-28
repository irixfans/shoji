use crate::dirty::Dirty;
use crate::geom::{Point, Rect};

/// The cached copy of the screen GDI draws into: rows of `bytes_per_pixel`-byte pixels `stride` bytes apart.
pub struct Mirror {
    base: *const u8,
    stride: isize,
    width: i32,
    height: i32,
    bytes_per_pixel: u32,
}

impl Mirror {
    /// # Safety
    /// `base` must stay valid for `height` rows of `stride` bytes (negative: the rows run upward from `base`).
    pub unsafe fn new(base: *const u8, stride: isize, width: i32, height: i32, bytes_per_pixel: u32) -> Mirror {
        Mirror { base, stride, width, height, bytes_per_pixel }
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    pub fn bytes_per_pixel(&self) -> u32 {
        self.bytes_per_pixel
    }

    /// Bytes from one row to the next.
    pub fn stride(&self) -> isize {
        self.stride
    }

    /// The same span, to be written: the mirror is the DLL's own bitmap, which GDI draws into through the engine.
    pub fn row_mut(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u8] {
        assert!(y >= 0 && y < self.height && x0 >= 0 && x0 <= x1 && x1 <= self.width);
        let bpp = self.bytes_per_pixel as usize;
        // SAFETY: as `row`, and `&mut self` makes this the only view
        unsafe { core::slice::from_raw_parts_mut(self.base.offset(y as isize * self.stride).add(x0 as usize * bpp) as *mut u8, (x1 - x0) as usize * bpp) }
    }

    /// The pixels of row `y` from column `x0` up to `x1`, which must lie inside [`Mirror::bounds`].
    pub fn row(&self, y: i32, x0: i32, x1: i32) -> &[u8] {
        assert!(y >= 0 && y < self.height && x0 >= 0 && x0 <= x1 && x1 <= self.width);
        let bpp = self.bytes_per_pixel as usize;
        // SAFETY: the assert keeps the span inside the rows `new` vouched for
        unsafe { core::slice::from_raw_parts(self.base.offset(y as isize * self.stride).add(x0 as usize * bpp), (x1 - x0) as usize * bpp) }
    }
}

/// One 1-bit glyph cell: `h` rows of `pitch` bytes, bit 7 of byte 0 leftmost, its top left at (`x`, `y`).
pub struct Glyph<'a> {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub pitch: usize,
    pub bits: &'a [u8],
}

/// A pointer image up to 32 by 32 as GDI's 1-bit masks give it, a `u32` a row, column 0 in bit 31: AND and XOR 0 is black,
/// AND 0 XOR 1 white, AND 1 XOR 0 the screen, both 1 the screen inverted.
pub struct Pointer {
    pub w: u32,
    pub h: u32,
    pub and: [u32; 32],
    pub xor: [u32; 32],
}

/// What one head does. Everything but `push` is optional: a head that returns false for a call has drawn nothing
/// it can vouch for, and the platform pushes the mirror's pixels instead.
pub trait Chip {
    /// Memory for the mirror when the chip can read it by DMA: its address and the row pitch in bytes. None: the platform's own.
    fn mirror_bits(&mut self, _width: u32, _height: u32, _bytes_per_pixel: u32) -> Option<(*mut u8, usize)> {
        None
    }
    /// Writes the mirror's pixels of `r`, which lies inside the screen, to the screen. Always works.
    fn push(&mut self, m: &Mirror, r: Rect);
    /// Fills `r` with the pixel value `color`.
    fn fill(&mut self, _r: Rect, _color: u32) -> bool {
        false
    }
    /// Copies the screen's pixels at `src` to `dst`. The two rectangles do not overlap.
    fn copy(&mut self, _src: Point, _dst: Rect) -> bool {
        false
    }
    /// Sets the pixels of each glyph's 1 bits to `color` and leaves the rest.
    fn glyphs(&mut self, _color: u32, _glyphs: &mut dyn Iterator<Item = Glyph<'_>>) -> bool {
        false
    }
    /// Makes `p`, hot spot `hot`, the chip's own pointer, at `at` (None: hidden). `p` is None for an image the platform
    /// cannot convert (colour, over 32 by 32). False: the chip cannot show it, and its pointer is off until the next image.
    fn set_pointer(&mut self, _p: Option<&Pointer>, _hot: Point, _at: Option<Point>) -> bool {
        false
    }
    /// Moves the chip's pointer to `at`, hot spot first; None hides it.
    fn move_pointer(&mut self, _at: Option<Point>) {}
    /// Puts the chip's pointer back as it was, after the miniport's mode set cleared it.
    fn restore_pointer(&mut self) {}
    /// Whether `glyphs` can draw: a head that cannot has text pushed as one rectangle, and no opaque fill ahead of it.
    fn glyph_accel(&self) -> bool {
        false
    }
    /// Brackets a run of calls with nothing else touching the chip between them (an OpenGL span stream): a head may
    /// keep drawing state across them that it must not keep otherwise.
    fn batch(&mut self, _on: bool) {}
    /// Register stores and loads so far, for a head that counts them.
    fn bus(&self) -> (u32, u32) {
        (0, 0)
    }
    fn bus_reset(&mut self) {}
}

/// What the platform did, one counter per kind; `ESC_STATS` hands them to the test program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub hw_fills: u32,
    pub hw_copies: u32,
    pub hw_text_runs: u32,
    /// Rectangles written from the mirror, and their pixels.
    pub pushes: u32,
    pub pushed_pixels: u64,
}

pub struct Platform<C: Chip> {
    pub chip: C,
    pub mirror: Mirror,
    pub stats: Stats,
    dirty: Dirty<16>,
}

impl<C: Chip> Platform<C> {
    pub fn new(chip: C, mirror: Mirror) -> Self {
        Platform { chip, mirror, stats: Stats::default(), dirty: Dirty::new() }
    }

    pub fn screen(&self) -> Rect {
        self.mirror.bounds()
    }

    /// A call drew `r` on the mirror alone: the push at the end of the call puts it on the screen.
    pub fn touched(&mut self, r: Rect) {
        let Some(r) = r.intersect(&self.screen()) else { return };
        if !self.dirty.add(r) {
            self.flush();
            self.dirty.add(r);
        }
    }

    /// Writes every touched rectangle to the screen. Each hooked call ends with it, so the screen and the mirror
    /// agree whenever GDI is not inside a call.
    pub fn flush(&mut self) {
        let (chip, mirror, stats) = (&mut self.chip, &self.mirror, &mut self.stats);
        self.dirty.drain(|r| {
            stats.pushes += 1;
            stats.pushed_pixels += r.area();
            chip.push(mirror, r);
        });
    }

    /// `r` was filled with `color` on the mirror.
    pub fn fill(&mut self, r: Rect, color: u32) {
        let Some(r) = r.intersect(&self.screen()) else { return };
        if self.chip.fill(r, color) {
            self.stats.hw_fills += 1;
        } else {
            self.touched(r);
        }
    }

    /// `dst` was filled from the pixels at `src` on the mirror. A copy whose source overlaps its destination
    /// goes the long way: a chip's copy order is its own business.
    pub fn copy(&mut self, src: Point, dst: Rect) {
        let from = dst.offset(src.x - dst.left, src.y - dst.top);
        let inside = self.screen().intersect(&from) == Some(from);
        if inside && from.intersect(&dst).is_none() && self.chip.copy(src, dst) {
            self.stats.hw_copies += 1;
        } else {
            self.touched(dst);
        }
    }

    /// Glyphs of one text call were drawn on the mirror inside `bounds` in `color`.
    pub fn text(&mut self, color: u32, bounds: Rect, glyphs: &mut dyn Iterator<Item = Glyph<'_>>) {
        if self.chip.glyphs(color, glyphs) {
            self.stats.hw_text_runs += 1;
        } else {
            self.touched(bounds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[derive(Debug, PartialEq)]
    enum Op {
        Push(Rect),
        Fill(Rect, u32),
        Copy(Point, Rect),
        Glyphs(u32, usize),
    }

    struct Rec {
        ops: Vec<Op>,
        fill: bool,
        copy: bool,
        text: bool,
    }

    impl Chip for Rec {
        fn push(&mut self, _: &Mirror, r: Rect) {
            self.ops.push(Op::Push(r));
        }
        fn fill(&mut self, r: Rect, c: u32) -> bool {
            self.ops.push(Op::Fill(r, c));
            self.fill
        }
        fn copy(&mut self, s: Point, d: Rect) -> bool {
            self.ops.push(Op::Copy(s, d));
            self.copy
        }
        fn glyphs(&mut self, c: u32, g: &mut dyn Iterator<Item = Glyph<'_>>) -> bool {
            self.ops.push(Op::Glyphs(c, g.count()));
            self.text
        }
    }

    fn plat(fill: bool, copy: bool, text: bool) -> Platform<Rec> {
        static PIXELS: [u8; 64 * 32] = [7; 64 * 32];
        let m = unsafe { Mirror::new(PIXELS.as_ptr(), 64, 64, 32, 1) };
        Platform::new(Rec { ops: Vec::new(), fill, copy, text }, m)
    }

    #[test]
    fn a_fill_the_chip_declines_is_pushed_once_and_clipped_to_the_screen() {
        let mut p = plat(false, false, false);
        p.fill(Rect::new(60, 28, 70, 40), 3);
        p.flush();
        assert_eq!(p.chip.ops, [Op::Fill(Rect::new(60, 28, 64, 32), 3), Op::Push(Rect::new(60, 28, 64, 32))]);
        assert_eq!((p.stats.hw_fills, p.stats.pushes, p.stats.pushed_pixels), (0, 1, 16));
    }

    #[test]
    fn a_fill_the_chip_does_pushes_nothing() {
        let mut p = plat(true, false, false);
        p.fill(Rect::new(0, 0, 8, 8), 3);
        p.flush();
        assert_eq!(p.chip.ops, [Op::Fill(Rect::new(0, 0, 8, 8), 3)]);
        assert_eq!((p.stats.hw_fills, p.stats.pushes), (1, 0));
    }

    #[test]
    fn overlapping_copies_never_reach_the_chip() {
        let mut p = plat(true, true, true);
        p.copy(Point { x: 4, y: 0 }, Rect::new(0, 0, 8, 8));
        p.copy(Point { x: 0, y: 0 }, Rect::new(16, 0, 24, 8));
        p.flush();
        assert_eq!(p.chip.ops, [Op::Copy(Point { x: 0, y: 0 }, Rect::new(16, 0, 24, 8)), Op::Push(Rect::new(0, 0, 8, 8))]);
        assert_eq!(p.stats.hw_copies, 1);
    }

    #[test]
    fn a_failed_text_run_pushes_the_whole_call() {
        let mut p = plat(true, true, false);
        let bits = [0u8; 4];
        let mut g = (0..2).map(|i| Glyph { x: i * 8, y: 0, w: 8, h: 4, pitch: 1, bits: &bits });
        p.text(15, Rect::new(0, 0, 16, 4), &mut g);
        p.flush();
        assert_eq!(p.chip.ops, [Op::Glyphs(15, 2), Op::Push(Rect::new(0, 0, 16, 4))]);
    }

    #[test]
    fn rows_of_the_mirror_are_what_a_push_reads() {
        let p = plat(false, false, false);
        assert_eq!(p.mirror.row(1, 2, 6), [7; 4]);
    }
}
