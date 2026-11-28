//! Executes an ICD's span stream (`gl-core`'s `span` module) on the screen: each op is written to the mirror in the
//! screen's format and then drawn by the chip, a fill by its block fill and a pixel run by its host-pixel push. Every op
//! is clipped to the window the ICD sized the surface to, so a stream that lies draws nowhere else.
//!
//! Sources: the format is ours, defined by `gl-core`'s `span` module; the drawing is the chip's ([`Chip`]).
use crate::glesc::{convert_row, wire, Format};
use crate::{Chip, Platform, Rect};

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
    plat.chip.batch(true);
    let mut done = 0u32;
    let mut i = 0;
    let end = loop {
        let Some(head) = wire::word(p, i) else { break Ok(()) };
        let ok = match head & 0xff {
            wire::SPAN_FILL => fill(plat, win, clip, t, p, i),
            wire::SPAN_RUN => run_pixels(plat, win, clip, t, p, i, (head >> 8) as usize),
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
    plat.chip.batch(false);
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

fn run_pixels<C: Chip>(plat: &mut Platform<C>, win: Rect, clip: Rect, t: &Target, p: &[u8], i: usize, n: usize) -> Option<usize> {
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
            let r = Rect::new(from, y, to, y + 1);
            plat.stats.pushes += 1;
            plat.stats.pushed_pixels += r.area();
            let (chip, mirror) = (&mut plat.chip, &plat.mirror);
            chip.push(mirror, r);
        }
    }
    Some(2 + n)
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

    struct Rec(Vec<Op>);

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
    }

    fn words(w: &[u32]) -> Vec<u8> {
        w.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    fn plat(pix: &mut [u8]) -> Platform<Rec> {
        let m = unsafe { Mirror::new(pix.as_ptr(), 16, 16, 8, 1) };
        Platform::new(Rec(Vec::new()), m)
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
        let mut p = Platform::new(Rec(Vec::new()), m);
        let f = Format::Masks { r: 0xff, g: 0xff00, b: 0xff0000, bytes: 4 };
        let t = Target { fmt: &f, lut: None };
        let s = words(&[wire::SPAN_FILL, 1, 2 | 1 << 16, 0xff30_2010]);
        assert_eq!(run(&mut p, Rect::new(0, 0, 4, 2), &t, &s), Ok(1));
        assert_eq!(p.chip.0[1], Op::Fill(Rect::new(1, 0, 3, 1), 0x0030_2010));
        assert_eq!(&pix[4..12], [0x10, 0x20, 0x30, 0, 0x10, 0x20, 0x30, 0]);
    }
}
