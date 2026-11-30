//! The SGI tube cube, drawn from banded tubes: a wire cube in three-quarter view whose edges are
//! lit from the upper left. Original pixels from the mark's public appearance; no bitmap is stored.

use crate::{Canvas, raster};

pub const WIDTH: i32 = 77;
/// The badge's height, so the mark and the wordmark share a top and a bottom.
pub const HEIGHT: i32 = 79;
/// Outline, then the tube's bands from dark to highlight.
pub const PALETTE: [(u8, u8, u8, u8); 5] = [(15, 30, 20, 70), (16, 80, 80, 140), (17, 130, 135, 190), (18, 190, 195, 230), (19, 240, 240, 255)];
/// The tube bands the glint lifts toward white: everything but the outline.
pub const GLINT: [(u8, u8, u8, u8); 4] = [PALETTE[1], PALETTE[2], PALETTE[3], PALETTE[4]];

const OUTLINE: u8 = 15;
const EDGE: i32 = 9;
const FAR: i32 = 5;
/// Front square's corners (top left, top right, bottom right, bottom left), measured from the box's top left.
const FRONT: [(i32, i32); 4] = [(7, 30), (47, 30), (47, 70), (7, 70)];
/// The back square sits this far up and to the right.
const DEPTH: i32 = 22;
/// Edges as (back end?, corner, back end?, corner, hidden?), drawn in this order and always from the
/// lower or left end so the highlight stays on the upper left.
const EDGES: [(bool, usize, bool, usize, bool); 12] = [
    (true, 3, true, 0, true),
    (true, 3, true, 2, true),
    (false, 3, true, 3, true),
    (true, 0, true, 1, false),
    (true, 2, true, 1, false),
    (false, 0, true, 0, false),
    (false, 1, true, 1, false),
    (false, 2, true, 2, false),
    (false, 0, false, 1, false),
    (false, 3, false, 0, false),
    (false, 3, false, 2, false),
    (false, 2, false, 1, false),
];

/// Draw the cube in the `WIDTH` by `HEIGHT` box whose left edge is `x` and whose top row is `top - 1`.
pub fn draw<C: Canvas>(c: &mut C, x: i32, top: i32) {
    let at = |back: bool, i: usize| {
        let (cx, cy) = FRONT[i];
        let d = if back { DEPTH } else { 0 };
        (x + cx + d, top - cy + d)
    };
    for (b0, i0, b1, i1, hidden) in EDGES {
        let (p0, p1) = (at(b0, i0), at(b1, i1));
        c.colour(OUTLINE);
        raster::line(c, p0, p1, if hidden { FAR } else { EDGE } + 2);
        raster::tube(c, p0, p1, if hidden { FAR } else { EDGE }, if hidden { &[17, 16] } else { &[19, 18, 17, 16] });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marktest;

    #[test]
    fn the_cube_draws_the_pinned_picture() {
        let cv = marktest::checked(draw, WIDTH, HEIGHT, &PALETTE);
        assert_eq!(cv.hash(), 1826068551);
    }

    #[test]
    fn the_cube_and_the_wordmark_do_not_overlap() {
        marktest::apart(draw, WIDTH);
    }

    #[test]
    fn a_screen_too_small_for_the_cube_draws_nothing() {
        marktest::small_screen(WIDTH);
    }
}
