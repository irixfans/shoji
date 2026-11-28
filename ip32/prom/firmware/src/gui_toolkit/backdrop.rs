//! The welcome screen's drawing: the background gradient, run-length logo rows, the yellow
//! tagline and where the parts of the screen go.

use super::device::{Blit, Pen};
use super::text::glyph_blit;
use super::regs::{TAGLINE_BITMAPS, TAGLINE_ENTRIES, TAGLINE_INDEX};
use crate::assets;

/// The tagline's glyphs: the index list ends at 0xff; entries are 8 bytes; bitmaps are halfwords.
const TAGLINE_END: u8 = 0xff;

/// Logo rows word: the number of rows, and the flag bits that pick the large layouts.
pub const LOGO_ROW_MASK: u32 = 0xfffff;
const LOGO_TALL: u32 = 1 << 30;
const LOGO_TALLER: u32 = 1 << 29;

/// The background palette index of row `y`: a ramp that runs from index 0x60 at the bottom to the
/// top, `height` rows high.
pub fn gradient_start(height: i32, y0: i32) -> (i32, i32) {
    let step = 0xa0_0000 / (height - 1);
    (step, y0 * step + 0x60_0000)
}

/// Fill the rectangle's rows `y0` to `y1`, one palette index per row.
pub fn gradient(p: &mut impl Pen, height: i32, x0: i32, y0: i32, x1: i32, y1: i32) {
    let (step, mut acc) = gradient_start(height, y0);
    let mut y = y0;
    while y <= y1 {
        p.colour((acc >> 16) as u32);
        p.fill(x0, y, x1, y);
        y += 1;
        acc += step;
    }
}

/// Draw run-length rows from `bytes`: each row alternates gaps and runs, summing to `width`; the
/// runs are filled from `x` at rows `y` up.
pub fn rle_rows(p: &mut impl Pen, bytes: &mut impl Iterator<Item = u8>, x: i32, y: i32, width: i32, rows: i32) {
    let mut row = y;
    while row < y + rows {
        let mut run = false;
        let mut at = 0;
        while at < width {
            let len = i32::from(bytes.next().unwrap_or(0));
            if run && len != 0 {
                p.fill(at + x, row, len + at + x - 1, row);
            }
            run = !run;
            at += len;
        }
        row += 1;
    }
}

/// How many bytes `rows` rows of run-length data take.
pub fn rle_skip(bytes: &mut impl Iterator<Item = u8>, width: i32, rows: i32) -> u32 {
    let mut used = 0;
    for _ in 0..rows {
        let mut at = 0;
        while at < width {
            at += i32::from(bytes.next().unwrap_or(0));
            used += 1;
        }
    }
    used
}

/// 0x810488d8: draw the tagline from its glyph list, each glyph at the pen.
pub fn draw_tagline(p: &mut impl Pen) {
    let mut at = TAGLINE_INDEX;
    let mut index = assets::byte(at);
    while index != TAGLINE_END {
        let mut entry = [0u8; 8];
        for (i, b) in entry.iter_mut().enumerate() {
            *b = assets::byte(TAGLINE_ENTRIES + u32::from(index) * 8 + i as u32);
        }
        let mut blit: Blit = glyph_blit(0, entry);
        blit.data = assets::at(TAGLINE_BITMAPS + ((i32::from(i16::from_be_bytes([entry[0], entry[1]])) * 2) as u32)) as usize;
        p.blit(&blit);
        at += 1;
        index = assets::byte(at);
    }
}
/// Where the welcome screen puts its parts, by logo size and screen width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WelcomeLayout {
    pub logo_data_skip: bool,
    pub shadow_dy: i32,
    pub base_dy: i32,
    pub base: i32,
    pub logo_x: i32,
    pub text_y: i32,
    pub tag_x: i32,
    pub tag_y: i32,
    pub text_x: i32,
}

/// The welcome screen's layout from the logo size (`logo_width`, `rows_word`) and the screen width.
pub fn welcome_layout(logo_width: i32, rows_word: u32, screen_width: i32) -> WelcomeLayout {
    let mut l = WelcomeLayout { logo_data_skip: false, shadow_dy: 0, base_dy: 0, base: 0, logo_x: 0, text_y: 0, tag_x: 0, tag_y: 0, text_x: 0 };
    if logo_width < 0x259 {
        if screen_width < 0x41b {
            (l.text_x, l.text_y, l.logo_x, l.tag_x, l.tag_y) = (0x41, 200, 0x1bd, 0x208, 0);
        } else {
            (l.text_x, l.text_y, l.logo_x, l.tag_x, l.tag_y) = (0x96, 200, 0x212, 0x208, 0);
        }
        return l;
    }
    let mut rows = rows_word;
    if rows & LOGO_TALL != 0 {
        rows &= LOGO_ROW_MASK;
        l.logo_data_skip = true;
        l.shadow_dy = -10;
        l.base_dy = 0xe;
    } else if rows & LOGO_TALLER != 0 {
        rows &= LOGO_ROW_MASK;
        l.shadow_dy = -7;
        l.base_dy = 0xb;
    }
    let rows = rows as i32;
    l.base = (0x100 - rows) / 2;
    let free = screen_width - logo_width;
    l.logo_x = free / 2 + 0x32;
    l.text_y = l.base + rows + 100;
    l.tag_y = l.base - 0x14;
    l.text_x = 0x96;
    l.tag_x = 0x244;
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_toolkit::device::Recorder;

    #[test]
    fn gradient_steps_one_row_at_a_time() {
        let mut r = Recorder::default();
        gradient(&mut r, 1024, 0, 0, 1279, 2);
        let step = 0xa0_0000 / 1023;
        assert_eq!(r.0[0], format!("c {}", (0x60_0000 >> 16)));
        assert_eq!(r.0[1], "f 0 0 1279 0");
        assert_eq!(r.0[2], format!("c {}", (step + 0x60_0000) >> 16));
        assert_eq!(r.0.len(), 6);
    }

    #[test]
    fn welcome_layout_for_a_wide_screen_with_the_small_logo() {
        let l = welcome_layout(494, 237, 1280);
        assert_eq!((l.logo_x, l.text_x, l.text_y, l.tag_x, l.tag_y), (0x212, 0x96, 200, 0x208, 0));
    }

    #[test]
    fn run_length_rows_fill_the_second_of_each_pair() {
        let mut r = Recorder::default();
        let mut data = [2u8, 3, 1, 4, 0, 6].into_iter();
        rle_rows(&mut r, &mut data, 10, 5, 6, 1);
        assert_eq!(r.0, ["f 12 5 14 5"]);
        let mut again = [2u8, 3, 1, 4, 0, 6].into_iter();
        assert_eq!(rle_skip(&mut again, 6, 2), 6);
    }
}
