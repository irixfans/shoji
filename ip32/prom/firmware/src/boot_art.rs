//! The boot-art badge on the graphical menu: "SHOJI" in chrome capitals with a swoosh and a
//! "powered" tag, drawn from one-bit run-length masks. Behind the `boot-art` feature.

use crate::boot_art_data::*;
use crate::gui_toolkit::device::Pen;

const BLACK: u32 = 0;
const YELLOW: u32 = 48;
const SHADOW: u32 = 49;
const SWOOSH: u32 = 13;
/// Room round the badge that must be on the screen: the outline, the shadow and a margin.
const MARGIN: i32 = 8;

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
    Flat(u32),
    Bands,
}

fn band_colour(row: usize) -> u32 {
    let mut end = 0;
    for b in 0..ART[0] as usize {
        end += ART[1 + 2 * b] as usize;
        if row < end {
            return ART[2 + 2 * b] as u32;
        }
    }
    ART[2 * ART[0] as usize] as u32
}

/// Draw `m` row by row: the italic is a shift per row (more at the top), `grow` widens every run
/// so that five shifted draws give a five-by-five outline, and `(dx, dy)` moves the whole mask.
fn pass(p: &mut impl Pen, m: &Mask, x: i32, top: i32, dx: i32, dy: i32, grow: i32, face: Face) {
    let mut at = m.data;
    let mut last = u32::MAX;
    for i in 0..m.rows {
        let c = match face {
            Face::Flat(c) => c,
            Face::Bands => band_colour(i),
        };
        if c != last {
            p.colour(c);
            last = c;
        }
        let shift = ((m.rows as i32 - 1 - i as i32) * m.shear + 128) >> 8;
        let y = top - m.y - i as i32 + dy;
        let x0 = x + m.x - m.left + shift + dx;
        let (mut pos, mut run) = (0usize, false);
        while pos < m.width {
            let len = ART[at] as usize;
            at += 1;
            if run && len != 0 {
                p.fill(x0 + pos as i32 - grow, y, x0 + (pos + len) as i32 - 1 + grow, y);
            }
            pos += len;
            run = !run;
        }
    }
}

/// Draw the badge with its top-left at `(x, top)`: the shadow, the black outline, the chrome face
/// in bands, the swoosh, then the tag with its own outline.
pub fn draw_badge(p: &mut impl Pen, x: i32, top: i32) {
    let (word, swoosh, tag) = (mask(MASK_WORD), mask(MASK_SWOOSH), mask(MASK_TAG));
    pass(p, &word, x, top, 4, -4, 0, Face::Flat(SHADOW));
    for dy in -2..=2 {
        pass(p, &word, x, top, 0, dy, 2, Face::Flat(BLACK));
    }
    pass(p, &word, x, top, 0, 0, 0, Face::Bands);
    pass(p, &swoosh, x, top, 0, 0, 0, Face::Flat(SWOOSH));
    for dy in -1..=1 {
        pass(p, &tag, x, top, 0, dy, 1, Face::Flat(BLACK));
    }
    pass(p, &tag, x, top, 0, 0, 0, Face::Flat(YELLOW));
}

/// The badge's place under the "WELCOME TO" text at `(text_x, text_y)`, when it fits the screen.
pub fn place(text_x: i32, text_y: i32, width: i32, height: i32) -> Option<(i32, i32)> {
    let (x, top) = (text_x + ANCHOR.0, text_y + ANCHOR.1);
    let fits = x >= MARGIN && x + WIDTH + MARGIN <= width && top + MARGIN < height && top - HEIGHT - MARGIN >= 0;
    fits.then_some((x, top))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_toolkit::device::Pen;

    struct Canvas {
        rows: std::vec::Vec<std::vec::Vec<u8>>,
        c: u8,
    }
    impl Pen for Canvas {
        fn colour(&mut self, i: u32) {
            self.c = i as u8;
        }
        fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    self.rows[y as usize][x as usize] = self.c;
                }
            }
        }
        fn move_to(&mut self, _: i32, _: i32) {}
        fn blit(&mut self, _: &crate::gui_toolkit::device::Blit) {}
    }

    #[test]
    fn the_badge_draws_what_the_generator_drew() {
        let mut cv = Canvas { rows: std::vec![std::vec![0u8; TEST_CANVAS.0]; TEST_CANVAS.1], c: 0 };
        draw_badge(&mut cv, TEST_ORIGIN.0 + ANCHOR.0, TEST_ORIGIN.1 + ANCHOR.1);
        let mut h = 0x811c_9dc5u32;
        for b in cv.rows.iter().flatten() {
            h = (h ^ u32::from(*b)).wrapping_mul(0x0100_0193);
        }
        assert_eq!(h, TEST_HASH);
    }

    #[test]
    fn the_badge_stays_off_screens_it_does_not_fit() {
        assert_eq!(place(150, 200, 1280, 1024), Some((150, 156)));
        assert_eq!(place(150, 200, 1280, 150), None);
        assert_eq!(place(0x41, 200, 200, 768), None);
    }
}
