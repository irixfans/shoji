//! Executes an ICD's span stream (`gl-core`'s `span` module) on the screen: each op is written to the mirror in the
//! screen's format and then drawn by the chip, a fill by its block fill and a pixel run by its host-pixel push (rows of one
//! extent one under another go as one push when the chip asks, [`Chip::merge_rows`]). Every op
//! is clipped to the window the ICD sized the surface to, so a stream that lies draws nowhere else.
//!
//! Sources: the format is ours, defined by `gl-core`'s `span` module; the drawing is the chip's ([`Chip`]).
use crate::glesc::{convert_row, wire, Format};
use crate::{Chip, GlTri, Platform, Point, Rect};

/// A pixel run is converted this many pixels at a time.
const PART: usize = 64;

/// Why a stream stopped: the number of whole ops done before the bad one.
#[derive(Debug, PartialEq, Eq)]
pub struct Bad(pub u32);

/// How the stream's colours become screen bytes: the format, and for a palette screen the cube map onto the palette.
pub struct Target<'a> {
    pub fmt: &'a Format<'a>,
    pub lut: Option<&'a [u8; 256]>,
}

/// Runs the ops in `p` (little-endian words, as the escape carries them) for the window `win` in screen coordinates.
/// Returns the number of ops done.
pub fn run<C: Chip>(plat: &mut Platform<C>, win: Rect, t: &Target, p: &[u8]) -> Result<u32, Bad> {
    let Some(clip) = win.intersect(&plat.screen()) else { return Ok(0) };
    plat.begin_board();
    plat.chip.batch(true);
    let merge = plat.chip.merge_rows();
    plat.chip.gl_window(Point { x: win.left, y: win.top });
    let mut held = None;
    let mut done = 0u32;
    let mut i = 0;
    let end = loop {
        let Some(head) = wire::word(p, i) else { break Ok(()) };
        let ok = match head & 0xff {
            wire::SPAN_FILL => {
                // a fill drawn after a run must land after it
                release(plat, &mut held);
                fill(plat, win, clip, t, p, i)
            }
            wire::SPAN_RUN => run_pixels(plat, win, clip, t, p, i, (head >> 8) as usize).map(|(words, row)| {
                if let Some(r) = row {
                    push_row(plat, &mut held, merge, r);
                }
                words
            }),
            wire::ENG_CLEAR => {
                release(plat, &mut held);
                eng_clear(plat, win, clip, t, p, i)
            }
            wire::ENG_TRI => {
                release(plat, &mut held);
                eng_tri(plat, win, p, i)
            }
            _ => None,
        };
        match ok {
            Some(w) => {
                i += w;
                done += 1;
            }
            None => break Err(Bad(done)),
        }
    };
    release(plat, &mut held);
    // a fill the chip refused was only marked dirty: put it on the screen before the stream returns
    plat.flush();
    plat.chip.batch(false);
    plat.end_board();
    end.map(|_| done)
}

fn origin(win: Rect, xy: u32) -> (i32, i32) {
    ((xy & 0xffff) as i32 + win.left, (xy >> 16) as i32 + win.top)
}

fn fill<C: Chip>(plat: &mut Platform<C>, win: Rect, clip: Rect, t: &Target, p: &[u8], i: usize) -> Option<usize> {
    let (xy, wh, rgba) = (wire::word(p, i + 1)?, wire::word(p, i + 2)?, wire::word(p, i + 3)?);
    let (x, y) = origin(win, xy);
    let r = Rect::new(x, y, x + (wh & 0xffff) as i32, y + (wh >> 16) as i32);
    if let Some(r) = r.intersect(&clip) {
        let bytes = plat.mirror.bytes_per_pixel() as usize;
        let mut one = [0u8; 4];
        convert_row(&[rgba], t.fmt, t.lut, &mut one[..bytes]);
        for row in r.top..r.bottom {
            for px in plat.mirror.row_mut(row, r.left, r.right).chunks_exact_mut(bytes) {
                px.copy_from_slice(&one[..bytes]);
            }
        }
        plat.fill(r, u32::from_le_bytes(one));
    }
    Some(4)
}

/// A whole-window clear: the colour as a fill, the depth by the chip.
fn eng_clear<C: Chip>(plat: &mut Platform<C>, win: Rect, clip: Rect, t: &Target, p: &[u8], i: usize) -> Option<usize> {
    let (rgba, depth) = (wire::word(p, i + 1)?, wire::word(p, i + 2)?);
    release_clear(plat, win, clip, t, rgba);
    if depth != wire::NO_DEPTH {
        if let Some(r) = win.intersect(&clip) {
            plat.chip.gl_clear_depth(r, depth & 0xff_ffff);
        }
    }
    Some(wire::ENG_CLEAR_LEN)
}

fn release_clear<C: Chip>(plat: &mut Platform<C>, win: Rect, clip: Rect, t: &Target, rgba: u32) {
    let (w, h) = (win.right - win.left, win.bottom - win.top);
    let body = [wire::SPAN_FILL, 0, (w as u32) | (h as u32) << 16, rgba];
    let mut bytes = [0u8; 16];
    for (k, v) in body.iter().enumerate() {
        bytes[4 * k..4 * k + 4].copy_from_slice(&v.to_le_bytes());
    }
    fill(plat, win, clip, t, &bytes, 0);
}

/// IRIX takes 0.5 off both window biases in GL_RENDER mode, so a pixel centre at i + 0.5 reaches the engine as the integer i
/// (crime `opengl.md`, "Coordinates"); the row is counted from the top.
fn window_bias(win: Rect) -> (f32, f32) {
    (win.left as f32 - 0.5, win.bottom as f32 - 0.5)
}

/// One triangle, its vertices from window coordinates (row 0 at the bottom) to the screen's through [`window_bias`].
fn eng_tri<C: Chip>(plat: &mut Platform<C>, win: Rect, p: &[u8], i: usize) -> Option<usize> {
    let flags = wire::word(p, i + 1)?;
    let (bx, by) = window_bias(win);
    let mut t = GlTri { xyz: [[0.0; 3]; 3], rgba: [[0.0; 4]; 3], smooth: flags & wire::ENG_SMOOTH != 0, depth: flags & wire::ENG_DEPTH != 0 };
    for v in 0..3 {
        let at = i + 2 + 7 * v;
        let f = |k: usize| wire::word(p, at + k).map(f32::from_bits);
        t.xyz[v] = [bx + f(0)?, by - f(1)?, f(2)?];
        t.rgba[v] = [f(3)? * 255.0, f(4)? * 255.0, f(5)? * 255.0, f(6)? * 255.0];
    }
    plat.chip.gl_triangle(&t).then_some(wire::ENG_TRI_LEN)
}

/// Converts a run into the mirror. Returns its words and the row it covers on the screen, if any of it is visible.
fn run_pixels<C: Chip>(plat: &mut Platform<C>, win: Rect, clip: Rect, t: &Target, p: &[u8], i: usize, n: usize) -> Option<(usize, Option<Rect>)> {
    let xy = wire::word(p, i + 1)?;
    if p.len() < (i + 2 + n) * 4 {
        return None;
    }
    let (x, y) = origin(win, xy);
    if y >= clip.top && y < clip.bottom {
        let (from, to) = (x.max(clip.left), (x + n as i32).min(clip.right));
        let mut at = from;
        while at < to {
            let k = ((to - at) as usize).min(PART);
            let mut buf = [0u32; PART];
            for (j, b) in buf[..k].iter_mut().enumerate() {
                *b = wire::word(p, i + 2 + (at - x) as usize + j)?;
            }
            convert_row(&buf[..k], t.fmt, t.lut, plat.mirror.row_mut(y, at, at + k as i32));
            at += k as i32;
        }
        if from < to {
            return Some((2 + n, Some(Rect::new(from, y, to, y + 1))));
        }
    }
    Some((2 + n, None))
}

/// Pushes `r`, or with `merge` holds it so a row of the same extent directly below joins it.
fn push_row<C: Chip>(plat: &mut Platform<C>, held: &mut Option<Rect>, merge: bool, r: Rect) {
    if let Some(h) = held.as_mut().filter(|h| h.left == r.left && h.right == r.right && h.bottom == r.top) {
        h.bottom = r.bottom;
        return;
    }
    release(plat, held);
    if merge {
        *held = Some(r);
    } else {
        push(plat, r);
    }
}

fn release<C: Chip>(plat: &mut Platform<C>, held: &mut Option<Rect>) {
    if let Some(r) = held.take() {
        push(plat, r);
    }
}

fn push<C: Chip>(plat: &mut Platform<C>, r: Rect) {
    plat.stats.pushes += 1;
    plat.stats.pushed_pixels += r.area();
    let (chip, mirror) = (&mut plat.chip, &plat.mirror);
    chip.push(mirror, r);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mirror, Point};
    use std::vec;
    use std::vec::Vec;

    #[derive(Debug, PartialEq)]
    enum Op {
        Fill(Rect, u32),
        Push(Rect, Vec<u8>),
        Batch(bool),
    }

    struct Rec(Vec<Op>, bool);

    impl Chip for Rec {
        fn push(&mut self, m: &Mirror, r: Rect) {
            let mut px = Vec::new();
            for y in r.top..r.bottom {
                px.extend_from_slice(m.row(y, r.left, r.right));
            }
            self.0.push(Op::Push(r, px));
        }
        fn fill(&mut self, r: Rect, c: u32) -> bool {
            self.0.push(Op::Fill(r, c));
            true
        }
        fn copy(&mut self, _: Point, _: Rect) -> bool {
            false
        }
        fn batch(&mut self, on: bool) {
            self.0.push(Op::Batch(on));
        }
        fn merge_rows(&self) -> bool {
            self.1
        }
    }

    fn words(w: &[u32]) -> Vec<u8> {
        w.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    fn plat(pix: &mut [u8]) -> Platform<Rec> {
        let m = unsafe { Mirror::new(pix.as_ptr(), 16, 16, 8, 1) };
        Platform::new(Rec(Vec::new(), false), m)
    }

    fn pal() -> [[u8; 3]; 256] {
        let mut p = [[0u8; 3]; 256];
        p[9] = [255, 0, 0];
        p[200] = [0, 0, 255];
        p
    }

    #[test]
    fn a_fill_is_clipped_to_the_window_written_to_the_mirror_and_given_to_the_chip_once() {
        let mut pix = [0u8; 16 * 8];
        let mut p = plat(&mut pix);
        let pal = pal();
        let lut = crate::glesc::cube_lut(&pal);
        let t = Target { fmt: &Format::Palette(&pal), lut: Some(&lut) };
        let win = Rect::new(4, 2, 10, 6);
        // 5 by 6 at (3, 1) in the window: columns 7..10 and rows 3..6 of the screen are inside it
        let s = words(&[wire::SPAN_FILL, 3 | 1 << 16, 5 | 6 << 16, 0xff00_00ff]);
        assert_eq!(run(&mut p, win, &t, &s), Ok(1));
        assert_eq!(p.chip.0, [Op::Batch(true), Op::Fill(Rect::new(7, 3, 10, 6), 9), Op::Batch(false)]);
        for y in 0..8 {
            for x in 0..16 {
                let inside = (7..10).contains(&x) && (3..6).contains(&y);
                assert_eq!(pix[y * 16 + x], if inside { 9 } else { 0 }, "({x}, {y})");
            }
        }
    }

    #[test]
    fn a_pixel_run_is_converted_into_the_mirror_and_pushed_as_its_visible_part() {
        let mut pix = [0u8; 16 * 8];
        let mut p = plat(&mut pix);
        let pal = pal();
        let lut = crate::glesc::cube_lut(&pal);
        let t = Target { fmt: &Format::Palette(&pal), lut: Some(&lut) };
        // a run of 8 at x = 2 in a window 6 wide: only columns 2..6 are inside it
        let mut w = vec![wire::SPAN_RUN | 8 << 8, 2 | 1 << 16];
        w.extend([0xff00_00ffu32, 0xffff_0000, 0xff00_00ff, 0xffff_0000, 1, 2, 3, 4]);
        assert_eq!(run(&mut p, Rect::new(0, 0, 6, 8), &t, &words(&w)), Ok(1));
        assert_eq!(p.chip.0[1], Op::Push(Rect::new(2, 1, 6, 2), vec![9, 200, 9, 200]));
        assert_eq!(p.stats.pushed_pixels, 4);
        assert_eq!(&pix[16 + 2..16 + 6], [9, 200, 9, 200]);
        assert_eq!(pix[16 + 6], 0, "outside the window");
    }

    #[test]
    fn a_short_or_unknown_op_stops_the_stream_after_the_whole_ops_before_it() {
        let mut pix = [0u8; 16 * 8];
        let mut p = plat(&mut pix);
        let pal = pal();
        let t = Target { fmt: &Format::Palette(&pal), lut: None };
        let win = Rect::new(0, 0, 16, 8);
        let mut w = vec![wire::SPAN_FILL, 0, 1 | 1 << 16, 0xff00_00ff];
        assert_eq!(run(&mut p, win, &t, &words(&w)), Ok(1));
        w.extend([wire::SPAN_RUN | 4 << 8, 0, 1, 2]);
        assert_eq!(run(&mut p, win, &t, &words(&w)), Err(Bad(1)));
        w.truncate(4);
        w.push(77);
        assert_eq!(run(&mut p, win, &t, &words(&w)), Err(Bad(1)));
        assert_eq!(p.chip.0.last(), Some(&Op::Batch(false)), "the chip is let go on every path");
    }

    #[test]
    fn at_32_bits_a_fill_stores_the_masked_value_in_every_mirror_pixel() {
        let pix = [0u8; 4 * 4 * 2];
        let m = unsafe { Mirror::new(pix.as_ptr(), 16, 4, 2, 4) };
        let mut p = Platform::new(Rec(Vec::new(), false), m);
        let f = Format::Masks { r: 0xff, g: 0xff00, b: 0xff0000, bytes: 4 };
        let t = Target { fmt: &f, lut: None };
        let s = words(&[wire::SPAN_FILL, 1, 2 | 1 << 16, 0xff30_2010]);
        assert_eq!(run(&mut p, Rect::new(0, 0, 4, 2), &t, &s), Ok(1));
        assert_eq!(p.chip.0[1], Op::Fill(Rect::new(1, 0, 3, 1), 0x0030_2010));
        assert_eq!(&pix[4..12], [0x10, 0x20, 0x30, 0, 0x10, 0x20, 0x30, 0]);
    }

    /// A chip that draws triangles and keeps what it was given.
    struct Eng {
        fills: Vec<(Rect, u32)>,
        depth: Vec<(Rect, u32)>,
        tris: Vec<GlTri>,
        windows: Vec<Point>,
    }

    impl Chip for Eng {
        fn push(&mut self, _: &Mirror, _: Rect) {}
        fn fill(&mut self, r: Rect, c: u32) -> bool {
            self.fills.push((r, c));
            true
        }
        fn gl_window(&mut self, origin: Point) {
            self.windows.push(origin);
        }
        fn gl_clear_depth(&mut self, r: Rect, v: u32) {
            self.depth.push((r, v));
        }
        fn gl_triangle(&mut self, t: &GlTri) -> bool {
            self.tris.push(*t);
            true
        }
    }

    #[test]
    fn engine_ops_clear_the_window_and_draw_triangles_in_screen_pixels_with_the_row_flipped_and_the_window_bias_half_pixel_off() {
        let pix = [0u8; 4 * 16 * 16];
        let m = unsafe { Mirror::new(pix.as_ptr(), 16, 16, 64, 4) };
        let mut p = Platform::new(Eng { fills: Vec::new(), depth: Vec::new(), tris: Vec::new(), windows: Vec::new() }, m);
        let f = Format::Masks { r: 0xff, g: 0xff00, b: 0xff0000, bytes: 4 };
        let t = Target { fmt: &f, lut: None };
        // a window of 8 by 6 with its corner at (4, 2): row 0 of the window is screen row 7
        let win = Rect::new(4, 2, 12, 8);
        let mut w = vec![wire::ENG_CLEAR, 0xff30_2010, 0x00ab_cdef, wire::ENG_TRI, wire::ENG_SMOOTH | wire::ENG_DEPTH];
        for (x, y, z, c) in [(1.5f32, 0.5f32, 0.25f32, [1.0f32, 0.0, 0.0, 1.0]), (6.5, 0.5, 0.5, [0.0, 1.0, 0.0, 1.0]), (3.5, 4.5, 0.75, [0.0, 0.0, 1.0, 0.5])] {
            w.extend([x, y, z, c[0], c[1], c[2], c[3]].map(f32::to_bits));
        }
        assert_eq!(run(&mut p, win, &t, &words(&w)), Ok(2));
        assert_eq!(p.chip.fills, [(win, 0x0030_2010)]);
        assert_eq!(p.chip.depth, [(win, 0xab_cdef)]);
        let tri = p.chip.tris[0];
        // window (1.5, 0.5) is the centre of pixel (1, 0), screen (5, 7), which is the integer the engine samples
        assert_eq!(tri.xyz, [[5.0, 7.0, 0.25], [10.0, 7.0, 0.5], [7.0, 3.0, 0.75]]);
        // the chip is told where the window sits, for the offset that places its window-relative coordinates
        assert_eq!(p.chip.windows, [Point { x: 4, y: 2 }]);
        assert_eq!(tri.rgba[2], [0.0, 0.0, 255.0, 127.5]);
        assert!(tri.smooth && tri.depth);
    }

    #[test]
    fn a_chip_that_refuses_a_triangle_stops_the_stream_there() {
        let pix = [0u8; 4 * 16 * 16];
        let m = unsafe { Mirror::new(pix.as_ptr(), 16, 16, 64, 4) };
        let mut p = Platform::new(Rec(Vec::new(), false), m);
        let f = Format::Masks { r: 0xff, g: 0xff00, b: 0xff0000, bytes: 4 };
        let t = Target { fmt: &f, lut: None };
        let mut w = vec![wire::ENG_TRI, 0];
        w.extend([0f32; 21].map(f32::to_bits));
        assert_eq!(run(&mut p, Rect::new(0, 0, 8, 8), &t, &words(&w)), Err(Bad(0)));
        // an op cut short is bad too
        assert_eq!(run(&mut p, Rect::new(0, 0, 8, 8), &t, &words(&w[..10])), Err(Bad(0)));
    }

    /// Three rows of 4 pixels at x = 2 (rows 1 to 3), then one at x = 3, a fill, and one more row under the fill.
    fn rows() -> Vec<u32> {
        let row = |x: u32, y: u32, v: u32| vec![wire::SPAN_RUN | 4 << 8, x | y << 16, v, v, v, v];
        let mut w = Vec::new();
        for y in 1..4 {
            w.extend(row(2, y, 0xff00_00ff));
        }
        w.extend(row(3, 4, 0xffff_0000));
        w.extend([wire::SPAN_FILL, 0, 1 | 1 << 16, 0xff00_00ff]);
        w.extend(row(3, 5, 0xffff_0000));
        w
    }

    #[test]
    fn rows_of_one_extent_one_under_another_are_one_push_when_the_chip_asks_and_a_fill_ends_the_rectangle() {
        let mut pix = [0u8; 16 * 8];
        let mut p = plat(&mut pix);
        p.chip.1 = true;
        let pal = pal();
        let lut = crate::glesc::cube_lut(&pal);
        let t = Target { fmt: &Format::Palette(&pal), lut: Some(&lut) };
        assert_eq!(run(&mut p, Rect::new(0, 0, 16, 8), &t, &words(&rows())), Ok(6));
        assert_eq!(
            p.chip.0,
            [
                Op::Batch(true),
                Op::Push(Rect::new(2, 1, 6, 4), vec![9; 12]),
                Op::Push(Rect::new(3, 4, 7, 5), vec![200; 4]),
                Op::Fill(Rect::new(0, 0, 1, 1), 9),
                Op::Push(Rect::new(3, 5, 7, 6), vec![200; 4]),
                Op::Batch(false)
            ]
        );
        assert_eq!((p.stats.pushes, p.stats.pushed_pixels), (3, 20));
    }

    #[test]
    fn without_the_chips_ask_every_row_is_its_own_push_as_before() {
        let mut pix = [0u8; 16 * 8];
        let mut p = plat(&mut pix);
        let pal = pal();
        let lut = crate::glesc::cube_lut(&pal);
        let t = Target { fmt: &Format::Palette(&pal), lut: Some(&lut) };
        assert_eq!(run(&mut p, Rect::new(0, 0, 16, 8), &t, &words(&rows())), Ok(6));
        let pushes: Vec<_> = p.chip.0.iter().filter_map(|o| if let Op::Push(r, _) = o { Some(*r) } else { None }).collect();
        assert_eq!(pushes, [Rect::new(2, 1, 6, 2), Rect::new(2, 2, 6, 3), Rect::new(2, 3, 6, 4), Rect::new(3, 4, 7, 5), Rect::new(3, 5, 7, 6)]);
        assert_eq!(p.stats.pushes, 5);
    }

    #[test]
    fn a_fill_the_chip_refuses_is_on_the_screen_when_the_stream_returns() {
        struct NoFill(Vec<Op>);
        impl Chip for NoFill {
            fn push(&mut self, m: &Mirror, r: Rect) {
                self.0.push(Op::Push(r, m.row(r.top, r.left, r.right).to_vec()));
            }
            fn fill(&mut self, _: Rect, _: u32) -> bool {
                false
            }
            fn copy(&mut self, _: Point, _: Rect) -> bool {
                false
            }
        }
        let mut pix = [0u8; 16 * 8];
        let m = unsafe { Mirror::new(pix.as_ptr(), 16, 16, 8, 1) };
        let mut p = Platform::new(NoFill(Vec::new()), m);
        let pal = pal();
        let lut = crate::glesc::cube_lut(&pal);
        let t = Target { fmt: &Format::Palette(&pal), lut: Some(&lut) };
        assert_eq!(run(&mut p, Rect::new(0, 0, 16, 8), &t, &words(&[wire::SPAN_FILL, 2 | 3 << 16, 4 | 1 << 16, 0xff00_00ff])), Ok(1));
        assert_eq!(p.chip.0, [Op::Push(Rect::new(2, 3, 6, 4), vec![9; 4])]);
    }

    #[test]
    fn a_bad_op_still_delivers_the_rectangle_held_before_it() {
        let mut pix = [0u8; 16 * 8];
        let mut p = plat(&mut pix);
        p.chip.1 = true;
        let pal = pal();
        let lut = crate::glesc::cube_lut(&pal);
        let t = Target { fmt: &Format::Palette(&pal), lut: Some(&lut) };
        let mut w = rows();
        w.truncate(12);
        w.push(77);
        assert_eq!(run(&mut p, Rect::new(0, 0, 16, 8), &t, &words(&w)), Err(Bad(2)));
        assert_eq!(p.chip.0[1], Op::Push(Rect::new(2, 1, 6, 3), vec![9; 8]));
        assert_eq!(p.chip.0.last(), Some(&Op::Batch(false)));
    }
}
