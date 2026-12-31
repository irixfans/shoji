use crate::dirty::Dirty;
use crate::geom::{Point, Rect};
use crate::stopblock::StopBlock;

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

/// Who has the board: the desktop's own 2D work, or one OpenGL context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Desktop,
    Context(u32),
}

/// One OpenGL triangle for a chip that draws them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlTri {
    /// Per vertex: x, y in screen pixels as the engine samples them, then window depth 0.0 to 1.0.
    pub xyz: [[f32; 3]; 3],
    /// Per vertex: red, green, blue, alpha, 0.0 to 255.0.
    pub rgba: [[f32; 4]; 3],
    pub smooth: bool,
    pub depth: bool,
    /// The depth comparison when `depth`: 0 NEVER, 1 LESS, 2 EQUAL, 3 LEQUAL, 4 GREATER, 5 NOTEQUAL, 6 GEQUAL, 7 ALWAYS (GL's enum less `GL_NEVER`).
    pub depth_func: u32,
    /// Whether a fragment that passes writes its depth (`glDepthMask`); only meaningful when `depth`.
    pub depth_write: bool,
    /// The texture coordinates s, t and the reciprocal clip w per vertex, when the triangle is drawn with the texture last bound.
    pub tex: Option<[[f32; 3]; 3]>,
}

/// How the environment combines a texel with the fragment's colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlTexFunc {
    Modulate,
    Decal,
    /// With the colour of the last [`Chip::gl_tex_env`].
    Blend,
    Replace,
}

/// How a bound texture is sampled and applied. Wrapping is repeat or clamp to the edge, and the filters are nearest or linear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlTexParams {
    pub min_linear: bool,
    pub mag_linear: bool,
    pub repeat_s: bool,
    pub repeat_t: bool,
    pub func: GlTexFunc,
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
    /// Writes every rectangle of one call's dirty list at once, for a head whose push is a queued transfer.
    fn push_many(&mut self, m: &Mirror, rects: &[Rect]) {
        for r in rects {
            self.push(m, *r);
        }
    }
    /// Waits for the work the chip has queued: before the screen is read back, the mode is lost or an escape reads the board.
    fn fence(&mut self) {}
    /// Around every sequence of writes to the board; a head with a STOP block keeps its own state there.
    fn begin_board(&mut self) {}
    fn end_board(&mut self) {}
    /// The board passed from `from` to `to`: a head whose OpenGL state disturbs its 2D state puts it right here.
    fn owner_changed(&mut self, _from: Owner, _to: Owner) {}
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
    /// Whether the chip draws OpenGL triangles itself ([`Chip::gl_triangle`]): the ICD asks once, and sends a frame as engine
    /// ops only when it is true and every primitive in the frame is one the chip takes.
    fn gl_ready(&mut self) -> bool {
        false
    }
    /// Names the screen position of the window the following GL ops draw in.
    fn gl_window(&mut self, _origin: Point) {}
    /// Clears the depth buffer under `r` (screen coordinates) to the 24-bit `value`.
    fn gl_clear_depth(&mut self, _r: Rect, _value: u32) {}
    /// Draws one triangle, vertices in screen coordinates as the engine samples them (y down, a pixel's centre at its integer corner), colours 0 to 255.
    /// False: not drawn.
    fn gl_triangle(&mut self, _t: &GlTri) -> bool {
        false
    }
    /// Whether the head draws textured triangles: it holds textures the ops below define and draws [`GlTri`]s with `tex` set.
    fn gl_textures(&self) -> bool {
        false
    }
    /// Frees every texture the head holds; the first texture op of an OpenGL frame.
    fn gl_tex_reset(&mut self) {}
    /// Makes room for texture `id`, `w` by `h` texels, replacing one of the same id. False: no room or a size it cannot hold.
    fn gl_tex_define(&mut self, _id: u32, _w: u32, _h: u32) -> bool {
        false
    }
    /// Stores one row of texture `id`, row 0 on top, a texel a word with red in the low byte. False: no such texture or row.
    fn gl_tex_row(&mut self, _id: u32, _row: u32, _texels: &[u32]) -> bool {
        false
    }
    /// Makes `id` the texture [`GlTri::tex`] triangles draw with, sampled as `p` says. False: no such texture or a state the
    /// head cannot draw.
    fn gl_tex_bind(&mut self, _id: u32, _p: &GlTexParams) -> bool {
        false
    }
    /// Sets the environment colour (red in bits 31:24) that a [`GlTexFunc::Blend`] bind uses. False: the head has no such colour.
    fn gl_tex_env(&mut self, _rgba: u32) -> bool {
        false
    }
    /// Turns blending on, with GL's source and destination factors, or off for the triangles after it. False: the head cannot
    /// draw that pair (a factor it has no code for, or one that needs a constant colour it was not given).
    fn gl_blend(&mut self, _on: bool, _src: u32, _dst: u32) -> bool {
        false
    }
    /// Whole GL commands for a board that runs the stream itself (the `TOKENS` escape). False: the board refused or stopped taking them.
    fn gl_tokens(&mut self, _words: &[u32]) -> bool {
        false
    }
    /// A head's own OpenGL sub-escape, numbered `HEAD_FIRST` to `HEAD_LAST`: `body` follows the header. None: not one of the head's.
    fn gl_escape(&mut self, _sub: u32, _body: &[u8]) -> Option<i32> {
        None
    }
    /// The window system swapped the double-buffered window whose visible part is `r` (`obscured`: other windows cover part of it), for a
    /// board that flips its own buffers. True: the board did it.
    fn gl_swap(&mut self, _r: Rect, _obscured: bool) -> bool {
        false
    }
    /// Triangles [`Chip::gl_triangle`] has drawn.
    fn gl_triangles(&self) -> u32 {
        0
    }
    /// Whether consecutive one-row pixel runs of one extent of an OpenGL span stream should reach `push` as one rectangle:
    /// for a head whose push costs a fixed set-up per call.
    fn merge_rows(&self) -> bool {
        false
    }
    /// Stores the first words of a command and stops, as a bug check would; false when the head cannot. Test escape only.
    fn cut_command(&mut self) -> bool {
        false
    }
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

/// Rectangles one call may leave dirty before a push.
const DIRTY: usize = 16;

pub struct Platform<C: Chip> {
    pub chip: C,
    pub mirror: Mirror,
    pub stats: Stats,
    dirty: Dirty<DIRTY>,
    owner: Owner,
    stop: *mut StopBlock,
    depth: u32,
}

impl<C: Chip> Platform<C> {
    pub fn new(chip: C, mirror: Mirror) -> Self {
        Platform { chip, mirror, stats: Stats::default(), dirty: Dirty::new(), owner: Owner::Desktop, stop: core::ptr::null_mut(), depth: 0 }
    }

    pub fn screen(&self) -> Rect {
        self.mirror.bounds()
    }

    /// Points the platform at the miniport's STOP block, which `begin_board` and `end_board` keep the "may be
    /// mid-command" word of.
    ///
    /// # Safety
    /// `stop` is null or stays valid and writable for the platform's life.
    pub unsafe fn attach_stop(&mut self, stop: *mut StopBlock) {
        self.stop = stop;
    }

    pub fn owner(&self) -> Owner {
        self.owner
    }

    /// The board passes to `to`; the chip hears of it only when that is a change.
    pub fn set_owner(&mut self, to: Owner) {
        if to != self.owner {
            let from = core::mem::replace(&mut self.owner, to);
            self.chip.owner_changed(from, to);
        }
    }

    /// The `TOKENS` escape: `body` is little-endian words, which go to the chip as a context's run. A body that is not whole words or is over
    /// `MAX_TOKEN_WORDS` is refused untouched, so a bad length stores nothing. Whether a run holds whole commands is the chip's check.
    pub fn gl_tokens(&mut self, ctx: u32, body: &[u8]) -> i32 {
        use crate::glesc::wire;
        let n = body.len() / 4;
        if body.len() % 4 != 0 || n > wire::MAX_TOKEN_WORDS {
            return wire::BAD;
        }
        let mut words = [0u32; wire::MAX_TOKEN_WORDS];
        for (w, b) in words.iter_mut().zip(body.chunks_exact(4)) {
            *w = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        }
        self.set_owner(Owner::Context(ctx));
        if self.board(|c| c.gl_tokens(&words[..n])) {
            wire::DONE
        } else {
            wire::BAD
        }
    }

    /// A swap the window system asks for, handed to a board that swaps itself; the context that swaps takes the board.
    pub fn gl_swap(&mut self, ctx: u32, r: Rect, obscured: bool) -> bool {
        self.set_owner(Owner::Context(ctx));
        self.board(|c| c.gl_swap(r, obscured))
    }

    /// A sub-escape in the head's own range goes to its chip, with the board bracketed as for any other write; None for one outside the
    /// range or one the chip does not answer.
    pub fn gl_head(&mut self, ctx: u32, sub: u32, body: &[u8]) -> Option<i32> {
        use crate::glesc::wire;
        if !(wire::HEAD_FIRST..=wire::HEAD_LAST).contains(&sub) {
            return None;
        }
        self.set_owner(Owner::Context(ctx));
        self.board(|c| c.gl_escape(sub, body))
    }

    /// Waits for the chip's queued work.
    pub fn fence(&mut self) {
        self.chip.fence();
    }

    /// Opens a write sequence: the STOP block says "may be mid-command" until the matching [`Platform::end_board`].
    /// Sequences nest (a span stream draws fills); the chip and the block hear of the outermost only.
    pub fn begin_board(&mut self) {
        self.depth += 1;
        if self.depth == 1 {
            self.mid_command(1);
            self.chip.begin_board();
        }
    }

    pub fn end_board(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        if self.depth == 0 {
            self.chip.end_board();
            self.mid_command(0);
        }
    }

    fn board<R>(&mut self, f: impl FnOnce(&mut C) -> R) -> R {
        self.begin_board();
        let r = f(&mut self.chip);
        self.end_board();
        r
    }

    fn mid_command(&mut self, v: u32) {
        if !self.stop.is_null() {
            // SAFETY: `attach_stop` vouched for the pointer
            unsafe { core::ptr::addr_of_mut!((*self.stop).mid_command).write_volatile(v) }
        }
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
        let mut rects = [Rect::new(0, 0, 0, 0); DIRTY];
        let mut n = 0;
        let stats = &mut self.stats;
        self.dirty.drain(|r| {
            stats.pushes += 1;
            stats.pushed_pixels += r.area();
            rects[n] = r;
            n += 1;
        });
        if n != 0 {
            self.begin_board();
            self.chip.push_many(&self.mirror, &rects[..n]);
            self.end_board();
        }
    }

    /// `r` was filled with `color` on the mirror.
    pub fn fill(&mut self, r: Rect, color: u32) {
        let Some(r) = r.intersect(&self.screen()) else { return };
        if self.board(|c| c.fill(r, color)) {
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
        if inside && from.intersect(&dst).is_none() && self.board(|c| c.copy(src, dst)) {
            self.stats.hw_copies += 1;
        } else {
            self.touched(dst);
        }
    }

    /// Glyphs of one text call were drawn on the mirror inside `bounds` in `color`.
    pub fn text(&mut self, color: u32, bounds: Rect, glyphs: &mut dyn Iterator<Item = Glyph<'_>>) {
        if self.board(|c| c.glyphs(color, glyphs)) {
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

    #[derive(Default)]
    struct Hooks {
        log: Vec<std::string::String>,
        many: bool,
    }

    impl Chip for Hooks {
        fn push(&mut self, _: &Mirror, r: Rect) {
            self.log.push(std::format!("push {},{}", r.left, r.top));
        }
        fn push_many(&mut self, m: &Mirror, rects: &[Rect]) {
            if self.many {
                self.log.push(std::format!("many {}", rects.len()));
            } else {
                for r in rects {
                    self.push(m, *r);
                }
            }
        }
        fn fence(&mut self) {
            self.log.push("fence".into());
        }
        fn begin_board(&mut self) {
            self.log.push("begin".into());
        }
        fn end_board(&mut self) {
            self.log.push("end".into());
        }
        fn owner_changed(&mut self, from: Owner, to: Owner) {
            self.log.push(std::format!("owner {:?}>{:?}", from, to));
        }
        fn fill(&mut self, _: Rect, _: u32) -> bool {
            self.log.push("fill".into());
            true
        }
    }

    fn hooked(many: bool) -> Platform<Hooks> {
        static PIXELS: [u8; 64 * 32] = [0; 64 * 32];
        let m = unsafe { Mirror::new(PIXELS.as_ptr(), 64, 64, 32, 1) };
        Platform::new(Hooks { many, ..Default::default() }, m)
    }

    #[test]
    fn the_defaults_push_each_rectangle_in_order_and_the_other_hooks_do_nothing() {
        let mut p = plat(false, false, false);
        p.touched(Rect::new(0, 0, 4, 4));
        p.touched(Rect::new(40, 20, 44, 24));
        p.fence();
        p.set_owner(Owner::Context(2));
        p.flush();
        assert_eq!(p.chip.ops, [Op::Push(Rect::new(0, 0, 4, 4)), Op::Push(Rect::new(40, 20, 44, 24))]);
        assert_eq!((p.stats.pushes, p.stats.pushed_pixels), (2, 32));
    }

    #[test]
    fn a_head_that_queues_takes_every_rectangle_in_one_call_inside_one_board_sequence() {
        let mut p = hooked(true);
        p.touched(Rect::new(0, 0, 4, 4));
        p.touched(Rect::new(40, 20, 44, 24));
        p.flush();
        assert_eq!(p.chip.log, ["begin", "many 2", "end"]);
        p.flush();
        assert_eq!(p.chip.log.len(), 3, "nothing dirty, nothing written");
        assert_eq!(p.stats.pushes, 2);
    }

    #[test]
    fn board_sequences_nest_and_the_chip_hears_of_the_outermost() {
        let mut p = hooked(false);
        p.begin_board();
        p.fill(Rect::new(0, 0, 2, 2), 1);
        p.end_board();
        assert_eq!(p.chip.log, ["begin", "fill", "end"]);
        p.fence();
        assert_eq!(p.chip.log.last().map(|s| s.as_str()), Some("fence"));
    }

    #[test]
    fn the_chip_hears_of_an_owner_change_once_and_not_of_a_repeat() {
        let mut p = hooked(false);
        p.set_owner(Owner::Desktop);
        p.set_owner(Owner::Context(1));
        p.set_owner(Owner::Context(1));
        p.set_owner(Owner::Desktop);
        assert_eq!(p.chip.log, ["owner Desktop>Context(1)", "owner Context(1)>Desktop"]);
        assert_eq!(p.owner(), Owner::Desktop);
    }

    #[test]
    fn the_stop_block_says_mid_command_only_while_a_sequence_is_open() {
        let mut b = crate::StopBlock::new(1);
        let mut p = hooked(false);
        unsafe { p.attach_stop(&mut b) };
        p.begin_board();
        p.begin_board();
        p.end_board();
        assert_eq!(unsafe { core::ptr::addr_of!(b.mid_command).read_volatile() }, 1, "still inside the outer one");
        p.end_board();
        assert_eq!(unsafe { core::ptr::addr_of!(b.mid_command).read_volatile() }, 0);
    }

    /// A chip that takes tokens and one head sub-escape, and notes what it was given.
    struct Head {
        words: Vec<u32>,
        take: bool,
        subs: Vec<(u32, usize)>,
        owners: Vec<(Owner, Owner)>,
        swaps: Vec<(Rect, bool)>,
    }

    impl Chip for Head {
        fn push(&mut self, _: &Mirror, _: Rect) {}
        fn owner_changed(&mut self, from: Owner, to: Owner) {
            self.owners.push((from, to));
        }
        fn gl_tokens(&mut self, words: &[u32]) -> bool {
            self.words.extend_from_slice(words);
            self.take
        }
        fn gl_escape(&mut self, sub: u32, body: &[u8]) -> Option<i32> {
            self.subs.push((sub, body.len()));
            (sub == 0x61).then_some(7)
        }
        fn gl_swap(&mut self, r: Rect, obscured: bool) -> bool {
            self.swaps.push((r, obscured));
            self.take
        }
    }

    fn head(take: bool) -> Platform<Head> {
        static PIXELS: [u8; 16] = [0; 16];
        let m = unsafe { Mirror::new(PIXELS.as_ptr(), 4, 4, 4, 1) };
        Platform::new(Head { words: Vec::new(), take, subs: Vec::new(), owners: Vec::new(), swaps: Vec::new() }, m)
    }

    fn le(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn a_swap_reaches_the_board_with_its_window_and_the_context_takes_the_board() {
        let mut p = head(true);
        assert!(p.gl_swap(1, Rect::new(10, 20, 110, 220), true));
        assert_eq!(p.chip.swaps, [(Rect::new(10, 20, 110, 220), true)]);
        assert_eq!(p.chip.owners, [(Owner::Desktop, Owner::Context(1))]);
        assert!(!head(false).gl_swap(1, Rect::new(0, 0, 1, 1), false), "a board that cannot swap says so");
    }

    #[test]
    fn token_words_reach_the_chip_whole_and_in_order_and_the_context_takes_the_board() {
        let mut p = head(true);
        assert_eq!(p.gl_tokens(1, &le(&[0x600, 0x8204, 0xdead_beef])), 1);
        assert_eq!(p.chip.words, [0x600, 0x8204, 0xdead_beef]);
        assert_eq!(p.chip.owners, [(Owner::Desktop, Owner::Context(1))]);
        assert_eq!(p.gl_tokens(1, &le(&[1])), 1);
        assert_eq!(p.chip.owners.len(), 1, "the same owner twice is one change");
    }

    #[test]
    fn a_body_that_is_not_whole_words_or_is_too_long_never_reaches_the_chip() {
        let mut p = head(true);
        assert_eq!(p.gl_tokens(1, &[1, 2, 3]), -1);
        let long = le(&[0; 1025]);
        assert_eq!(p.gl_tokens(1, &long), -1);
        assert!(p.chip.words.is_empty() && p.chip.owners.is_empty());
        assert_eq!(p.gl_tokens(1, &le(&[0; 1024])), 1, "the limit itself is allowed");
    }

    #[test]
    fn a_chip_that_refuses_the_words_answers_bad() {
        let mut p = head(false);
        assert_eq!(p.gl_tokens(1, &le(&[5])), -1);
    }

    #[test]
    fn only_the_heads_own_range_reaches_its_chip() {
        let mut p = head(true);
        assert_eq!(p.gl_head(1, 0x61, &[0; 12]), Some(7));
        assert_eq!(p.gl_head(1, 0x62, &[]), None, "in the range, not the chip's");
        assert_eq!(p.gl_head(1, 0x45, &[]), None);
        assert_eq!(p.gl_head(1, 0x100, &[]), None);
        assert_eq!(p.chip.subs, [(0x61, 12), (0x62, 0)]);
    }

    #[test]
    fn rows_of_the_mirror_are_what_a_push_reads() {
        let p = plat(false, false, false);
        assert_eq!(p.mirror.row(1, 2, 6), [7; 4]);
    }
}
