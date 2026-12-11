//! Newport as a display driver DLL's head: the one hook set `gdi-core` calls, in REX3's own operations. A call the head
//! takes on itself draws by the engine (a block fill, a screen-to-screen copy, a stipple row per glyph line); a call it
//! declines is written from the mirror through the host port, four pixels a word where the rectangle allows. REX3
//! specification 3.1 and 3.13; the byte lanes of the pixel word are the probe's ([`crate::xmap9::probe_lanes`]).
//! The pointer is VC2's hardware cursor for a black, white and transparent image up to 32 by 32.
pub use gdi_core::IOCTL_SAY;
use gdi_core::{Chip, Counting, Glyph, Mirror, Point, Pointer, Rect};
use mmio::Block;

use crate::rex3::{drawmode0 as dm0, drawmode1 as dm1, reg, Lanes, Rex3, Timeout};
use crate::vc2::{self, GLYPH_WORDS};
use crate::{cmap, xmap9, Depth, HOST_DRAWMODE1};

/// The miniport's private request for the display driver: the register window's kernel address and the lane rule
/// the mode set found. A video miniport passes a code of its own through as the display driver sends it.
pub const IOCTL_REGS: u32 = 0x0023_2000;

/// What `IOCTL_REGS` returns, as three words.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RegsReply {
    pub base: u32,
    /// 1 for [`Lanes::Numeric`], else 0.
    pub lanes: u32,
    /// Bits per pixel of the mode the miniport set ([`Depth::bits_per_pixel`]).
    pub bits: u32,
}

/// A solid rectangle, a block copy: both the engine's block mode, set up by the end point.
const BLOCK: u32 = dm0::BLOCK | dm0::DOSETUP | dm0::STOP_X | dm0::STOP_Y;
/// The widest glyph one stipple word draws.
const STIPPLE_WIDTH: u32 = 32;

/// What the head does itself. With none of it, every call is written from the mirror, which is correct and slow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accel {
    pub fill: bool,
    pub copy: bool,
    pub text: bool,
    /// The hardware cursor.
    pub pointer: bool,
    /// Four pixels a HOSTRW0 store in a push.
    pub packed: bool,
}

impl Accel {
    pub const NONE: Accel = Accel { fill: false, copy: false, text: false, pointer: false, packed: false };
    pub const ALL: Accel = Accel { fill: true, copy: true, text: true, pointer: true, packed: true };
}

/// The cursor as last set, kept to put it back after a mode set.
struct Cursor {
    glyph: [u16; GLYPH_WORDS],
    hot: Point,
    at: Option<Point>,
    loaded: bool,
    /// VC2's cursor display bit is on.
    shown: bool,
}

pub struct Gdi<B: Block + Counting> {
    rex: Rex3<B>,
    accel: Accel,
    cursor: Cursor,
    /// Images taken, moves made and images turned down so far, for the test program's report.
    pub shapes: u32,
    pub moves: u32,
    pub declined: u32,
    /// Colour map 0's revision register, once read.
    cmap_rev: Option<u8>,
    depth: Depth,
}

impl<B: Block + Counting> Gdi<B> {
    /// `b` is REX3's register window with the mode already set, and `lanes` what the mode set found.
    pub fn new(b: B, lanes: Lanes, accel: Accel) -> Self {
        let mut rex = Rex3::new(b);
        rex.lanes = lanes;
        let cursor = Cursor { glyph: [0; GLYPH_WORDS], hot: Point::default(), at: None, loaded: false, shown: false };
        Gdi { rex, accel, cursor, shapes: 0, moves: 0, declined: 0, cmap_rev: None, depth: Depth::Ci8 }
    }

    /// The mode set's depth. At 24 bits the engine draws with the shipped X server's sequences (newport `devices/rex3/colour-and-patterns.md`).
    pub fn with_depth(mut self, depth: Depth) -> Self {
        self.depth = depth;
        self
    }

    pub fn lanes(&self) -> Lanes {
        self.rex.lanes
    }

    /// Reads colour map 0's revision register. The cursor's X origin is the same on every board here, though it is unknown on
    /// revision 3 ([`vc2::ORIGIN_X`]), so the revision and the plane count only report.
    pub fn read_board_revision(&mut self) -> Option<u8> {
        self.cmap_rev = cmap::revision(&mut self.rex).ok();
        self.board_revision()
    }

    pub fn board_revision(&self) -> Option<u8> {
        self.cmap_rev.map(cmap::board_revision)
    }

    /// 8 or 24 where the register says, else None.
    pub fn planes(&self) -> Option<u8> {
        self.cmap_rev.and_then(cmap::planes)
    }

    /// Writes the cursor from the saved image: colours, glyph, then position and display.
    fn apply_cursor(&mut self) -> Result<(), Timeout> {
        let rex = &mut self.rex;
        self.cursor.shown = false;
        vc2::set_cursor(rex, false)?;
        xmap9::write_reg(rex, crate::rex3::dcb::XMAP_ALL, xmap9::crs::CURSOR_CMAP_MSB, xmap9::CURSOR_CMAP_MSB);
        cmap::set_entry(rex, cmap::CURSOR_BASE + 1, [0, 0, 0])?;
        cmap::set_entry(rex, cmap::CURSOR_BASE + 2, [255, 255, 255])?;
        vc2::load_glyph(rex, &self.cursor.glyph)?;
        self.place_cursor()
    }

    /// Moves the glyph to the saved position, or switches it off where VC2 cannot put it.
    fn place_cursor(&mut self) -> Result<(), Timeout> {
        let c = &mut self.cursor;
        // a position register is unsigned: a glyph pushed further off the top or left than the origin allows stays off
        let reg = c.at.map(|a| (a.x - c.hot.x + vc2::ORIGIN_X, a.y - c.hot.y + vc2::ORIGIN_Y)).filter(|&(x, y)| x >= 0 && y >= 0);
        match reg {
            Some((x, y)) => {
                vc2::set_position(&mut self.rex, x as u16, y as u16);
                if !c.shown {
                    vc2::set_cursor(&mut self.rex, true)?;
                    c.shown = true;
                }
            }
            None if c.shown => {
                vc2::set_cursor(&mut self.rex, false)?;
                c.shown = false;
            }
            None => {}
        }
        Ok(())
    }
}

/// The two planes of VC2's 32 by 32 glyph for `p`, black as code 1 and white as code 2; None if a pixel inverts the screen,
/// which the cursor cannot do.
fn glyph_words(p: &Pointer) -> Option<[u16; GLYPH_WORDS]> {
    if p.w == 0 || p.w > 32 || p.h > 32 {
        return None;
    }
    let live = !0u32 << (32 - p.w);
    let mut g = [0u16; GLYPH_WORDS];
    for r in 0..p.h as usize {
        let (and, xor) = (p.and[r], p.xor[r]);
        if and & xor & live != 0 {
            return None;
        }
        for (plane, bits) in [!and & !xor & live, !and & xor & live].into_iter().enumerate() {
            g[plane * 64 + 2 * r] = (bits >> 16) as u16;
            g[plane * 64 + 2 * r + 1] = bits as u16;
        }
    }
    Some(g)
}

impl<B: Block + Counting> Gdi<B> {
    /// The mirror's pixels of `r` through HOSTRW0, one pixel a word or, `packed`, four, the last word of a row padded with
    /// zero pixels: a segment never covers two block rows, so the chip drops what runs past the row (REX3 specification 3.5.4.1).
    fn host_rect(&mut self, m: &Mirror, r: Rect, packed: bool) {
        let rgb = self.depth == Depth::Rgb24;
        let rex = &mut self.rex;
        let mode1 = if rgb {
            self.depth.host_drawmode1()
        } else if packed {
            HOST_DRAWMODE1 | dm1::RWPACKED
        } else {
            HOST_DRAWMODE1
        };
        rex.state(reg::DRAWMODE1, mode1);
        rex.state(reg::DRAWMODE0, dm0::DRAW | dm0::BLOCK | dm0::COLOR_HOST);
        rex.set(reg::XYSTARTI, xy(r.left, r.top));
        rex.set(reg::XYENDI, xy(r.right - 1, r.bottom - 1));
        rex.set(reg::SETUP, 0);
        for y in r.top..r.bottom {
            let row = m.row(y, r.left, r.right);
            if rgb {
                // a 32-bit host pixel is numeric under every lane rule, red in the low byte as in the mirror
                for p in row.chunks_exact(4) {
                    rex.go(reg::HOSTRW0, u32::from_le_bytes([p[0], p[1], p[2], p[3]]));
                }
            } else if packed {
                for q in row.chunks(4) {
                    let mut w = [0u8; 4];
                    w[..q.len()].copy_from_slice(q);
                    rex.go(reg::HOSTRW0, rex.lanes.word(u32::from_be_bytes(w)));
                }
            } else {
                for &p in row {
                    rex.go(reg::HOSTRW0, rex.lanes.pixel(p));
                }
            }
        }
    }
}

fn xy(x: i32, y: i32) -> u32 {
    (x as u32) << 16 | y as u32 & 0xffff
}

impl<B: Block + Counting> Chip for Gdi<B> {
    fn push(&mut self, m: &Mirror, r: Rect) {
        self.host_rect(m, r, self.accel.packed);
    }

    fn fill(&mut self, r: Rect, color: u32) -> bool {
        if !self.accel.fill {
            return false;
        }
        let rex = &mut self.rex;
        rex.state(reg::DRAWMODE1, self.depth.host_drawmode1());
        rex.state(reg::DRAWMODE0, dm0::DRAW | BLOCK);
        rex.state(reg::COLORI, self.depth.fill_color(color));
        rex.set(reg::XYSTARTI, xy(r.left, r.top));
        rex.go(reg::XYENDI, xy(r.right - 1, r.bottom - 1));
        true
    }

    fn copy(&mut self, src: Point, dst: Rect) -> bool {
        if !self.accel.copy {
            return false;
        }
        let rex = &mut self.rex;
        rex.state(reg::DRAWMODE1, self.depth.host_drawmode1());
        rex.state(reg::DRAWMODE0, dm0::SCR2SCR | BLOCK);
        rex.set(reg::XYSTARTI, xy(src.x, src.y));
        rex.set(reg::XYENDI, xy(src.x + dst.width() as i32 - 1, src.y + dst.height() as i32 - 1));
        rex.go(reg::XYMOVE, xy(dst.left - src.x, dst.top - src.y));
        true
    }

    fn glyphs(&mut self, color: u32, glyphs: &mut dyn Iterator<Item = Glyph<'_>>) -> bool {
        if !self.accel.text {
            return false;
        }
        let rex = &mut self.rex;
        rex.state(reg::DRAWMODE1, self.depth.host_drawmode1());
        rex.state(reg::COLORI, self.depth.fill_color(color));
        rex.state(reg::DRAWMODE0, self.depth.stipple_drawmode0());
        for g in glyphs {
            if g.w == 0 {
                return false;
            }
            // a glyph wider than one stipple word is drawn in strips of 32 columns
            for s in (0..g.w).step_by(STIPPLE_WIDTH as usize) {
                let w = (g.w - s).min(STIPPLE_WIDTH);
                rex.set(reg::XYSTARTI, xy(g.x + s as i32, g.y));
                rex.set(reg::XYENDI, xy(g.x + (s + w) as i32 - 1, 0));
                for row in g.bits.chunks(g.pitch).take(g.h as usize) {
                    // bit 31 is the leftmost pixel, as the glyph rows are
                    let part = row.get(s as usize / 8..).unwrap_or(&[]);
                    let word = part.iter().take(4).fold(0u32, |w, &b| w << 8 | b as u32) << (8 * (4 - part.len().min(4)));
                    rex.go(reg::ZPATTERN, word);
                }
            }
        }
        true
    }

    fn set_pointer(&mut self, p: Option<&Pointer>, hot: Point, at: Option<Point>) -> bool {
        let c = &mut self.cursor;
        let glyph = if self.accel.pointer { p.and_then(glyph_words) } else { None };
        let Some(glyph) = glyph else {
            self.declined += 1;
            if c.shown {
                c.shown = false;
                let _ = vc2::set_cursor(&mut self.rex, false);
            }
            c.loaded = false;
            return false;
        };
        (c.glyph, c.hot, c.at, c.loaded) = (glyph, hot, at, true);
        if self.apply_cursor().is_err() {
            self.declined += 1;
            self.cursor.loaded = false;
            return false;
        }
        self.shapes += 1;
        true
    }

    fn move_pointer(&mut self, at: Option<Point>) {
        if self.cursor.loaded {
            self.cursor.at = at;
            self.moves += 1;
            let _ = self.place_cursor();
        }
    }

    fn restore_pointer(&mut self) {
        if self.cursor.loaded {
            let _ = self.apply_cursor();
        }
    }

    fn glyph_accel(&self) -> bool {
        self.accel.text
    }

    fn batch(&mut self, on: bool) {
        self.rex.batch(on);
    }

    fn bus(&self) -> (u32, u32) {
        self.rex.b.counts()
    }

    fn bus_reset(&mut self) {
        self.rex.b.reset_counts();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdi_core::{Counted, Platform};
    use std::vec::Vec;

    /// REX3 that is always idle, remembers each store and, for each load, how many stores came before it.
    #[derive(Default)]
    struct Fake(Vec<(u32, u32)>, Vec<usize>);

    impl Block for Fake {
        fn read8(&mut self, _: u32) -> u8 {
            0
        }
        fn write8(&mut self, _: u32, _: u8) {}
        fn read32(&mut self, _: u32) -> u32 {
            self.1.push(self.0.len());
            0
        }
        fn write32(&mut self, off: u32, v: u32) {
            self.0.push((off, v));
        }
        fn sync(&mut self) {}
        fn stall_us(&mut self, _: u32) {}
    }

    fn head(lanes: Lanes, accel: Accel) -> Gdi<Counted<Fake>> {
        Gdi::new(Counted::new(Fake::default()), lanes, accel)
    }

    fn mirror(w: i32, h: i32, pix: &[u8]) -> Mirror {
        unsafe { Mirror::new(pix.as_ptr(), w as isize, w, h, 1) }
    }

    fn writes(g: &Gdi<Counted<Fake>>) -> &[(u32, u32)] {
        &g.rex.b.inner.0
    }

    #[test]
    fn a_fill_is_a_handful_of_register_writes_whatever_its_size() {
        let mut g = head(Lanes::Fixed, Accel::ALL);
        assert!(g.fill(Rect::new(100, 200, 164, 264), 9));
        let w = writes(&g);
        assert!(w.len() <= 6);
        assert!(w.contains(&(reg::COLORI, 9)));
        assert_eq!(w.last(), Some(&(reg::XYENDI | 0x800, 163 << 16 | 263)));
        assert_eq!(g.bus().0, w.len() as u32);
    }

    #[test]
    fn inside_a_batch_a_fill_in_the_same_colour_stores_only_its_corners_and_a_new_colour_one_more() {
        let mut g = head(Lanes::Fixed, Accel::ALL);
        g.batch(true);
        g.fill(Rect::new(0, 0, 8, 8), 5);
        let first = writes(&g).len();
        g.fill(Rect::new(10, 0, 18, 8), 5);
        assert_eq!(writes(&g).len() - first, 2);
        g.fill(Rect::new(20, 0, 28, 8), 6);
        assert_eq!(writes(&g).len() - first, 5);
        g.batch(false);
        let n = writes(&g).len();
        g.fill(Rect::new(0, 0, 8, 8), 6);
        assert_eq!(writes(&g).len() - n, first, "outside a batch every store is made again");
    }

    #[test]
    fn a_copy_moves_by_the_difference_and_a_negative_one_wraps_in_16_bits() {
        let mut g = head(Lanes::Fixed, Accel::ALL);
        assert!(g.copy(Point { x: 300, y: 400 }, Rect::new(10, 20, 74, 84)));
        let w = writes(&g);
        assert!(w.contains(&(reg::XYSTARTI, 300 << 16 | 400)));
        assert!(w.contains(&(reg::XYENDI, 363 << 16 | 463)));
        assert_eq!(w.last(), Some(&(reg::XYMOVE | 0x800, 0xfede_fe84)));
    }

    #[test]
    fn a_glyph_is_one_stipple_word_a_row_with_the_leftmost_pixel_on_top() {
        let mut g = head(Lanes::Fixed, Accel::ALL);
        let bits = [0x80u8, 0x00, 0x01, 0x80, 0xff, 0xf0];
        let mut it = [Glyph { x: 5, y: 7, w: 9, h: 3, pitch: 2, bits: &bits }].into_iter();
        assert!(g.glyphs(15, &mut it));
        let rows: Vec<u32> = writes(&g).iter().filter(|w| w.0 == reg::ZPATTERN | 0x800).map(|w| w.1).collect();
        assert_eq!(rows, [0x8000_0000, 0x0180_0000, 0xfff0_0000]);
    }

    #[test]
    fn a_glyph_wider_than_a_stipple_word_is_drawn_in_strips_of_32_columns() {
        let mut g = head(Lanes::Fixed, Accel::ALL);
        // 40 wide, two rows of five bytes: the second strip starts at byte 4
        let bits = [0xffu8, 0, 0, 0, 0x80, 0, 0, 0, 0xff, 0x40];
        let mut it = [Glyph { x: 3, y: 9, w: 40, h: 2, pitch: 5, bits: &bits }].into_iter();
        assert!(g.glyphs(1, &mut it));
        let w = writes(&g);
        assert_eq!(w.iter().filter(|w| w.0 == reg::XYSTARTI).map(|w| w.1).collect::<Vec<_>>(), [3 << 16 | 9, 35 << 16 | 9]);
        assert_eq!(w.iter().filter(|w| w.0 == reg::XYENDI).map(|w| w.1).collect::<Vec<_>>(), [34 << 16, 42 << 16]);
        let rows: Vec<u32> = w.iter().filter(|w| w.0 == reg::ZPATTERN | 0x800).map(|w| w.1).collect();
        assert_eq!(rows, [0xff00_0000, 0x0000_00ff, 0x8000_0000, 0x4000_0000]);
    }

    #[test]
    fn with_no_acceleration_every_call_is_a_push_of_its_pixels_in_the_lanes_found() {
        let pix: Vec<u8> = (0..64).collect();
        for (lanes, first) in [(Lanes::Fixed, 3 << 24), (Lanes::Numeric, 3)] {
            let mut p = Platform::new(head(lanes, Accel::NONE), mirror(8, 8, &pix));
            p.fill(Rect::new(3, 1, 5, 3), 0);
            p.flush();
            let w = writes(&p.chip);
            let px: Vec<u32> = w.iter().filter(|w| w.0 == reg::HOSTRW0 | 0x800).map(|w| w.1).collect();
            // rows 1 and 2, columns 3 and 4 of the mirror
            let want: Vec<u32> = [11u8, 12, 19, 20].iter().map(|&p| lanes.pixel(p)).collect();
            assert_eq!(px, want);
            assert_eq!(lanes.pixel(3), first);
            assert!(w.contains(&(reg::XYENDI, 4 << 16 | 2)));
            assert_eq!(p.stats.pushed_pixels, 4);
        }
    }

    #[test]
    fn a_push_sends_four_pixels_a_word_and_pads_the_last_word_of_a_row_with_zero_pixels() {
        let pix: Vec<u8> = (0..64).collect();
        let accel = Accel { packed: true, ..Accel::NONE };
        let mut p = Platform::new(head(Lanes::Fixed, accel), mirror(16, 4, &pix));
        p.fill(Rect::new(2, 1, 11, 3), 0);
        p.flush();
        let w = writes(&p.chip);
        let hostrw = reg::HOSTRW0 | 0x800;
        let words: Vec<u32> = w.iter().filter(|w| w.0 == hostrw).map(|w| w.1).collect();
        // rows 1 and 2, columns 2..11: two whole words and the ninth pixel alone in a third, per row
        let word = |a: u32| u32::from_be_bytes([a as u8, a as u8 + 1, a as u8 + 2, a as u8 + 3]);
        assert_eq!(words, [word(18), word(22), 26 << 24, word(34), word(38), 42 << 24]);
        let packed = HOST_DRAWMODE1 | dm1::RWPACKED;
        assert_eq!(w.iter().filter(|w| w.0 == reg::DRAWMODE1).map(|w| w.1).collect::<Vec<_>>(), [packed]);
        assert!(w.contains(&(reg::XYENDI, 10 << 16 | 2)) && w.contains(&(reg::XYSTARTI, 2 << 16 | 1)));
    }

    #[test]
    fn a_packed_word_follows_the_lane_rule_like_a_single_pixel() {
        let pix = [1u8, 2, 3, 4];
        let mut p = Platform::new(head(Lanes::Numeric, Accel { packed: true, ..Accel::NONE }), mirror(4, 1, &pix));
        p.fill(Rect::new(0, 0, 4, 1), 0);
        p.flush();
        let words: Vec<u32> = writes(&p.chip).iter().filter(|w| w.0 == reg::HOSTRW0 | 0x800).map(|w| w.1).collect();
        assert_eq!(words, [0x0403_0201]);
    }

    fn mirror32(w: i32, h: i32, pix: &[u32]) -> (Vec<u8>, Mirror) {
        let bytes: Vec<u8> = pix.iter().flat_map(|p| p.to_le_bytes()).collect();
        let m = unsafe { Mirror::new(bytes.as_ptr(), 4 * w as isize, w, h, 4) };
        (bytes, m)
    }

    #[test]
    fn in_24_bit_rgb_a_push_sends_each_mirror_pixel_as_one_host_word_in_either_lane_rule() {
        let pix: Vec<u32> = (0..16).map(|i| 0x0010_2030 + i * 0x0001_0101).collect();
        for lanes in [Lanes::Fixed, Lanes::Numeric] {
            let (_keep, m) = mirror32(4, 4, &pix);
            let mut p = Platform::new(head(lanes, Accel { fill: false, ..Accel::ALL }).with_depth(Depth::Rgb24), m);
            p.fill(Rect::new(1, 1, 3, 3), 0);
            p.flush();
            let w = writes(&p.chip);
            let words: Vec<u32> = w.iter().filter(|w| w.0 == reg::HOSTRW0 | 0x800).map(|w| w.1).collect();
            assert_eq!(words, [pix[5], pix[6], pix[9], pix[10]], "{lanes:?}");
            assert_eq!(w.iter().filter(|w| w.0 == reg::DRAWMODE1).map(|w| w.1).collect::<Vec<_>>(), [0x3000_f319]);
            assert!(w.contains(&(reg::DRAWMODE0, dm0::DRAW | dm0::BLOCK | dm0::COLOR_HOST)));
            assert!(w.contains(&(reg::XYSTARTI, 1 << 16 | 1)) && w.contains(&(reg::XYENDI, 2 << 16 | 2)));
        }
    }

    #[test]
    fn in_24_bit_rgb_a_fill_is_a_block_draw_of_the_packed_bgr_colour_in_rgb_mode_with_no_dither() {
        let mut g = head(Lanes::Fixed, Accel::ALL).with_depth(Depth::Rgb24);
        assert!(g.fill(Rect::new(10, 20, 74, 84), 0xff30_2010));
        let w = writes(&g);
        // RGBMODE is stored before the colour, which REX3 needs to take COLORI as RGB
        let at = |r| w.iter().position(|x| x.0 == r).unwrap();
        assert!(at(reg::DRAWMODE1) < at(reg::COLORI));
        assert!(w.contains(&(reg::DRAWMODE1, 0x3000_f319)));
        assert_eq!(w[at(reg::DRAWMODE1)].1 & dm1::DITHER, 0);
        assert!(w.contains(&(reg::DRAWMODE0, BLOCK | dm0::DRAW)));
        assert!(w.contains(&(reg::COLORI, 0x30_2010)));
        assert!(w.contains(&(reg::XYSTARTI, 10 << 16 | 20)));
        assert_eq!(w.last(), Some(&(reg::XYENDI | 0x800, 73 << 16 | 83)));
        assert!(!w.iter().any(|x| x.0 == reg::HOSTRW0 || x.0 == reg::HOSTRW0 | 0x800));
    }

    #[test]
    fn in_24_bit_rgb_a_fill_the_head_is_told_not_to_take_is_left_to_the_push() {
        let mut g = head(Lanes::Fixed, Accel { fill: false, ..Accel::ALL }).with_depth(Depth::Rgb24);
        assert!(!g.fill(Rect::new(0, 0, 8, 8), 1));
        assert!(writes(&g).is_empty());
    }

    #[test]
    fn in_24_bit_rgb_a_copy_is_the_x_servers_screen_to_screen_block_with_the_destination_offset() {
        let mut g = head(Lanes::Fixed, Accel::ALL).with_depth(Depth::Rgb24);
        assert!(g.copy(Point { x: 300, y: 400 }, Rect::new(10, 20, 74, 84)));
        let w = writes(&g);
        assert!(w.contains(&(reg::DRAWMODE1, 0x3000_f319)));
        assert!(w.contains(&(reg::DRAWMODE0, 0x327)));
        assert!(w.contains(&(reg::XYSTARTI, 300 << 16 | 400)) && w.contains(&(reg::XYENDI, 363 << 16 | 463)));
        assert_eq!(w.last(), Some(&(reg::XYMOVE | 0x800, 0xfede_fe84)));
        assert!(!w.iter().any(|x| x.0 == reg::COLORI || x.0 == reg::COLORBACK), "a copy takes no colour register");
    }

    #[test]
    fn in_24_bit_rgb_a_glyph_is_a_transparent_stipple_of_the_packed_colour_with_red_in_the_low_byte() {
        let mut g = head(Lanes::Fixed, Accel::ALL).with_depth(Depth::Rgb24);
        let bits = [0x80u8, 0x00, 0x01, 0x80];
        let mut it = [Glyph { x: 5, y: 7, w: 9, h: 2, pitch: 2, bits: &bits }].into_iter();
        // a mirror pixel is 0x00BBGGRR: alpha dropped, red still bits 7:0
        assert!(g.glyphs(0xff30_2010, &mut it));
        let w = writes(&g);
        assert!(w.contains(&(reg::DRAWMODE1, 0x3000_f319)));
        assert!(w.contains(&(reg::DRAWMODE0, 0x9106)));
        assert!(w.contains(&(reg::COLORI, 0x30_2010)));
        assert!(!w.iter().any(|x| x.0 == reg::COLORBACK), "COLORBACK is the opaque stipple's");
        let rows: Vec<u32> = w.iter().filter(|w| w.0 == reg::ZPATTERN | 0x800).map(|w| w.1).collect();
        assert_eq!(rows, [0x8000_0000, 0x0180_0000]);
        assert!(g.glyph_accel());
    }

    #[test]
    fn the_8_bit_glyph_keeps_its_draw_mode() {
        let mut g = head(Lanes::Fixed, Accel::ALL);
        let bits = [0x80u8];
        assert!(g.glyphs(7, &mut [Glyph { x: 0, y: 0, w: 1, h: 1, pitch: 1, bits: &bits }].into_iter()));
        assert!(writes(&g).contains(&(reg::DRAWMODE0, 0x1106)));
        assert!(writes(&g).contains(&(reg::COLORI, 7)));
    }

    #[test]
    fn in_24_bit_rgb_the_pointer_is_the_same_cursor_glyph_and_colour_map_entries() {
        let mut g = head(Lanes::Fixed, Accel::ALL).with_depth(Depth::Rgb24);
        assert!(g.set_pointer(Some(&arrow()), Point { x: 1, y: 2 }, Some(Point { x: 100, y: 50 })));
        let w = writes(&g);
        // the cursor entries sit at 0x1ce1 and 0x1ce2 at any depth (newport devices/rex3/colour-and-patterns.md)
        assert_eq!(cmap::CURSOR_BASE, 0x1ce0);
        assert!(w.contains(&(reg::DCBDATA0, 2 << 24 | (100 - 1 + 29) << 8)));
        assert_eq!((g.shapes, g.declined), (1, 0));
    }

    /// 3 by 2: black, white, clear on the first row.
    fn arrow() -> Pointer {
        let mut p = Pointer { w: 3, h: 2, and: [!0; 32], xor: [0; 32] };
        p.and[0] = 0x3fff_ffff;
        p.xor[0] = 0x4000_0000;
        p
    }

    fn ram_words(g: &Gdi<Counted<Fake>>) -> Vec<u32> {
        let w = writes(g);
        let at = w.iter().position(|&x| x == (reg::DCBMODE, 0x0084_1032)).unwrap();
        w[at + 1..].iter().take_while(|x| x.0 == reg::DCBDATA0).map(|x| x.1).collect()
    }

    #[test]
    fn a_pointer_is_a_glyph_in_two_planes_loaded_then_placed_by_its_hot_spot_and_switched_on() {
        let mut g = head(Lanes::Fixed, Accel::ALL);
        assert!(g.set_pointer(Some(&arrow()), Point { x: 1, y: 2 }, Some(Point { x: 100, y: 50 })));
        let ram = ram_words(&g);
        assert_eq!(ram.len(), 128);
        // black is plane 0's top left pixel, white plane 1's second
        assert_eq!((ram[0], ram[64]), (0x8000 << 16, 0x4000 << 16));
        assert_eq!(ram.iter().filter(|&&w| w != 0).count(), 2);
        let w = writes(&g);
        assert!(w.contains(&(reg::DCBDATA0, 2 << 24 | (100 - 1 + 29) << 8)));
        assert!(w.contains(&(reg::DCBDATA0, 3 << 24 | (50 - 2 + 31) << 8)));
        assert!(w.contains(&(reg::DCBDATA0, 1 << 24 | 0x500 << 8)), "the cursor entry points at the glyph");
        assert_eq!(w.last(), Some(&(reg::DCBDATA0, 0x10 << 24 | 0x90 << 8)));
        assert_eq!(g.shapes, 1);
    }

    #[test]
    fn the_glyph_loads_after_the_cursor_goes_off_and_the_bus_is_checked_before_it_and_every_16_words() {
        let mut g = head(Lanes::Fixed, Accel::ALL);
        g.set_pointer(Some(&arrow()), Point::default(), Some(Point { x: 5, y: 5 }));
        let w = writes(&g);
        let off = w.iter().position(|&x| x == (reg::DCBDATA0, 0x10 << 24 | 0x00 << 8)).unwrap();
        let mode = w.iter().position(|&x| x == (reg::DCBMODE, 0x0084_1032)).unwrap();
        assert!(off < mode);
        // status loads from just before the RAM-mode store to the last data store, as stores since the first data word
        let first = mode as i64 + 1;
        let polls: Vec<i64> = g.rex.b.inner.1.iter().map(|&n| n as i64 - first).filter(|&n| (-1..128).contains(&n)).collect();
        assert_eq!(polls, [-1, 16, 32, 48, 64, 80, 96, 112]);
    }

    #[test]
    fn a_move_is_two_position_writes_and_a_move_off_the_screen_edge_hides_the_glyph() {
        let mut g = head(Lanes::Fixed, Accel::ALL);
        g.set_pointer(Some(&arrow()), Point { x: 40, y: 0 }, Some(Point { x: 80, y: 10 }));
        let n = writes(&g).len();
        g.move_pointer(Some(Point { x: 90, y: 11 }));
        let w = &writes(&g)[n..];
        assert_eq!(w.iter().filter(|x| x.0 == reg::DCBDATA0).count(), 2);
        assert!(w.contains(&(reg::DCBDATA0, 2 << 24 | (90 - 40 + 29) << 8)));
        // x - hot + 29 would be negative: nothing the register can hold, so the glyph goes off
        g.move_pointer(Some(Point { x: 5, y: 11 }));
        assert_eq!(writes(&g).last(), Some(&(reg::DCBDATA0, 0x10 << 24)));
        let n = writes(&g).len();
        g.move_pointer(None);
        assert_eq!(writes(&g).len(), n, "already off");
        assert_eq!(g.moves, 3);
    }

    #[test]
    fn an_image_that_inverts_the_screen_or_is_not_ours_is_turned_down_and_the_cursor_stays_off() {
        let mut g = head(Lanes::Fixed, Accel::ALL);
        let mut inv = arrow();
        inv.xor[1] = 0x8000_0000;
        assert!(!g.set_pointer(Some(&inv), Point::default(), None));
        assert!(!g.set_pointer(None, Point::default(), None));
        assert!(!head(Lanes::Fixed, Accel::NONE).set_pointer(Some(&arrow()), Point::default(), None));
        assert!(writes(&g).is_empty(), "never shown, so nothing to switch off");
        g.move_pointer(Some(Point { x: 1, y: 1 }));
        assert!(writes(&g).is_empty(), "no pointer loaded");
        assert_eq!((g.shapes, g.declined), (0, 2));
    }
}
