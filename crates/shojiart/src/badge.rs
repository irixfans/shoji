//! Badge 7: "SHOJI" in chrome capitals with a swoosh and a "powered" tag, drawn from one-bit
//! run-length masks. The O2 PROM draws it through this module.

use crate::Canvas;
use crate::badge_data::*;

const BLACK: u8 = 0;
const YELLOW: u8 = 48;
const SHADOW: u8 = 49;
const SWOOSH: u8 = 13;
/// Room round the badge that must be on the screen: the outline, the shadow and a margin.
const MARGIN: i32 = 8;

/// The badge's own palette entries (11 to 13); the rest it uses are stock entries.
pub use crate::badge_data::{ANCHOR, HEIGHT, PALETTE, WIDTH};

pub fn install_palette<C: Canvas>(c: &mut C) {
    for (i, r, g, b) in PALETTE {
        c.set_palette(i, r, g, b);
    }
}

struct Mask {
    width: usize,
    rows: usize,
    shear: i32,
    left: i32,
    x: i32,
    y: i32,
    data: usize,
}

fn mask(at: usize) -> Mask {
    let a = &ART[at..];
    Mask { width: a[0] as usize, rows: a[1] as usize, shear: a[2] as i32, left: a[3] as i32, x: a[4] as i32, y: a[5] as i32, data: at + 8 }
}

#[derive(Clone, Copy)]
enum Face {
    Flat(u8),
    Bands,
}

fn band_colour(row: usize) -> u8 {
    let mut end = 0;
    for b in 0..ART[0] as usize {
        end += ART[1 + 2 * b] as usize;
        if row < end {
            return ART[2 + 2 * b];
        }
    }
    ART[2 * ART[0] as usize]
}

/// Draw `m` row by row: the italic is a shift per row (more at the top), `grow` widens every run
/// so that five shifted draws give a five-by-five outline, and `(dx, dy)` moves the whole mask.
fn pass<C: Canvas>(c: &mut C, m: &Mask, x: i32, top: i32, dx: i32, dy: i32, grow: i32, face: Face) {
    let mut at = m.data;
    let mut last = None;
    for i in 0..m.rows {
        let col = match face {
            Face::Flat(f) => f,
            Face::Bands => band_colour(i),
        };
        if last != Some(col) {
            c.colour(col);
            last = Some(col);
        }
        let shift = ((m.rows as i32 - 1 - i as i32) * m.shear + 128) >> 8;
        let y = top - m.y - i as i32 + dy;
        let x0 = x + m.x - m.left + shift + dx;
        let (mut pos, mut run) = (0usize, false);
        while pos < m.width {
            let len = ART[at] as usize;
            at += 1;
            if run && len != 0 {
                c.fill(x0 + pos as i32 - grow, y, len as i32 + 2 * grow, 1);
            }
            pos += len;
            run = !run;
        }
    }
}

/// Draw the badge with its top-left at `(x, top)`: the shadow, the black outline, the chrome face
/// in bands, the swoosh, then the tag with its own outline.
pub fn draw_wordmark<C: Canvas>(c: &mut C, x: i32, top: i32) {
    let (word, swoosh, tag) = (mask(MASK_WORD), mask(MASK_SWOOSH), mask(MASK_TAG));
    pass(c, &word, x, top, 4, -4, 0, Face::Flat(SHADOW));
    for dy in -2..=2 {
        pass(c, &word, x, top, 0, dy, 2, Face::Flat(BLACK));
    }
    pass(c, &word, x, top, 0, 0, 0, Face::Bands);
    pass(c, &swoosh, x, top, 0, 0, 0, Face::Flat(SWOOSH));
    for dy in -1..=1 {
        pass(c, &tag, x, top, 0, dy, 1, Face::Flat(BLACK));
    }
    pass(c, &tag, x, top, 0, 0, 0, Face::Flat(YELLOW));
}

/// Gap between a mark and the wordmark.
pub const GAP: i32 = 12;

/// Where the lockup sits: the box from `x` and `top` down `height` rows and right `width` columns,
/// with the mark (if any) at its left edge and the wordmark at `word_x`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lockup {
    pub x: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub word_x: i32,
}

/// The lockup's place under the "WELCOME TO" text at `(text_x, text_y)` on a `width` by `height`
/// screen, when it fits. `mark_width` is 0 for the wordmark alone.
pub fn place(text_x: i32, text_y: i32, width: i32, height: i32, mark_width: i32) -> Option<Lockup> {
    let lead = if mark_width > 0 { mark_width + GAP } else { 0 };
    let (x, top) = (text_x + ANCHOR.0, text_y + ANCHOR.1);
    let box_w = lead + WIDTH;
    let fits = x >= MARGIN && x + box_w + MARGIN <= width && top + MARGIN < height && top - HEIGHT - MARGIN >= 0;
    fits.then_some(Lockup { x, top, width: box_w, height: HEIGHT, word_x: x + lead })
}

/// Draw the lockup: `mark` at its left edge, then the wordmark.
pub fn draw_lockup<C: Canvas>(c: &mut C, l: &Lockup, mark: fn(&mut C, i32, i32)) {
    if l.word_x != l.x {
        mark(c, l.x, l.top);
    }
    draw_wordmark(c, l.word_x, l.top);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::MemCanvas;

    #[test]
    fn the_wordmark_draws_what_the_generator_drew() {
        let mut cv = MemCanvas::new(TEST_CANVAS.0, TEST_CANVAS.1);
        draw_wordmark(&mut cv, TEST_ORIGIN.0 + ANCHOR.0, TEST_ORIGIN.1 + ANCHOR.1);
        assert_eq!(cv.hash(), TEST_HASH);
    }

    #[test]
    fn the_wordmark_stays_off_screens_it_does_not_fit() {
        let l = Lockup { x: 150, top: 156, width: WIDTH, height: HEIGHT, word_x: 150 };
        assert_eq!(place(150, 200, 1280, 1024, 0), Some(l));
        assert_eq!(place(150, 200, 1280, 150, 0), None);
        assert_eq!(place(0x41, 200, 200, 768, 0), None);
    }
}
