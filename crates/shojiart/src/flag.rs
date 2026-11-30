//! The four-pane waving flag of Windows NT 4.0's era: red, green, blue and yellow panes cut into
//! strips that follow one wave, shaded by which way each strip faces. Original pixels; nothing stored.

use crate::{Canvas, raster};

pub const WIDTH: i32 = 87;
/// The badge's height, so the mark and the wordmark share a top and a bottom.
pub const HEIGHT: i32 = 79;
/// Per pane, dark / base / light: red 59-61, green 62-64, blue 65-67, yellow 68-70; 71 is the shadow.
pub const PALETTE: [(u8, u8, u8, u8); 13] = [
    (59, 140, 10, 10), (60, 230, 40, 30), (61, 255, 110, 90),
    (62, 20, 110, 30), (63, 60, 190, 50), (64, 130, 235, 110),
    (65, 10, 30, 130), (66, 30, 80, 220), (67, 100, 150, 255),
    (68, 170, 125, 0), (69, 250, 200, 20), (70, 255, 235, 110),
    (71, 20, 20, 30),
];
/// Each pane's light shade, the one the glint lifts toward white.
pub const GLINT: [(u8, u8, u8, u8); 4] = [PALETTE[2], PALETTE[5], PALETTE[8], PALETTE[11]];

const SHADOW: u8 = 71;
const PANE_W: i32 = 40;
const PANE_H: i32 = 29;
const GAP: i32 = 4;
const STRIP: i32 = 4;
const AMP: i32 = 7;
const SPAN: i32 = 2 * PANE_W + GAP;
/// Shadow offset right and down.
const DROP: i32 = 3;

/// Height of the cloth at column `x` of the flag, up positive, one cycle across the flag. Two
/// parabolas stand in for the sine.
fn wave(x: i32) -> i32 {
    let ph = x * 256 / SPAN;
    let q = (ph * 2) & 255;
    let s = (AMP * (4 * q * (256 - q) / 256) + 128) >> 8;
    if ph & 128 == 0 { s } else { -s }
}

fn panes<C: Canvas>(c: &mut C, x: i32, top: i32, dx: i32, dy: i32, shade: Option<u8>) {
    for pane in 0..4 {
        let (col, row) = (pane & 1, pane >> 1);
        let (px, py) = (col * (PANE_W + GAP), AMP + row * (PANE_H + GAP));
        for sx in (px..px + PANE_W).step_by(STRIP as usize) {
            let (w0, w1) = (wave(sx), wave(sx + STRIP));
            c.colour(shade.unwrap_or_else(|| (60 + 3 * pane + (w1 - w0).signum()) as u8));
            let (l, r) = (x + sx + dx, x + sx + STRIP + dx);
            let (t0, t1) = (top - py + w0 - dy, top - py + w1 - dy);
            raster::polygon(c, &[(l, t0), (r, t1), (r, t1 - PANE_H), (l, t0 - PANE_H)]);
        }
    }
}

/// Draw the flag in the `WIDTH` by `HEIGHT` box whose left edge is `x` and whose top row is `top - 1`.
pub fn draw<C: Canvas>(c: &mut C, x: i32, top: i32) {
    panes(c, x, top, DROP, DROP, Some(SHADOW));
    panes(c, x, top, 0, 0, None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marktest;

    #[test]
    fn the_flag_draws_the_pinned_picture() {
        let cv = marktest::checked(draw, WIDTH, HEIGHT, &PALETTE);
        assert_eq!(cv.hash(), 3871259026);
    }

    #[test]
    fn the_flag_and_the_wordmark_do_not_overlap() {
        marktest::apart(draw, WIDTH);
    }

    #[test]
    fn a_screen_too_small_for_the_flag_draws_nothing() {
        marktest::small_screen(WIDTH);
    }
}
