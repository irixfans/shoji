//! Text: glyph blits from the font table, widths and line layout, and the label window.
//!
//! The device record's font table (+8) holds four 12-byte font records: the glyph bitmap base, the
//! entry table, the line height and the descent (halfwords). An entry is 8 bytes: bitmap offset in
//! halfwords, width, height, the pen offsets (signed bytes) and the advance (halfword).

use super::device::{Blit, Pen};

/// Font record fields, entry fields and the record size.
pub const FONT_RECORD: u32 = 12;
pub const FONT_BITMAPS: u32 = 0;
pub const FONT_ENTRIES: u32 = 4;
pub const FONT_HEIGHT: u32 = 8;
pub const ENTRY_SIZE: u32 = 8;
/// The device record: the font table pointer.
pub const DEVICE_FONTS: u32 = 8;

/// Codes below this draw from the box-drawing font, whatever style was asked for.
const CONTROL_CODES: u32 = 7;
/// The entry table starts at this character, and for characters with the top bit set at this one.
const FIRST_GLYPH: u32 = 0x20;
const FIRST_HIGH_GLYPH: u32 = 0x42;
const BOX_FONT: u32 = 1;

/// The first character the entry table covers for `c`.
pub fn glyph_base(c: u32) -> u32 {
    if c & 0x80 != 0 { FIRST_HIGH_GLYPH } else { FIRST_GLYPH }
}

/// The entry number for `c` and the font to draw it from, or None when `c` is below the table.
pub fn glyph_slot(c: u32, style: u32) -> Option<(u32, u32)> {
    let c = c & 0xff;
    if c < CONTROL_CODES {
        return Some((c, BOX_FONT));
    }
    let n = c.wrapping_sub(glyph_base(c));
    if (n as i32) < 0 { None } else { Some((n, style)) }
}

/// The blit for a glyph entry whose 8 bytes are `entry`, from a bitmap base of `bitmaps`.
pub fn glyph_blit(bitmaps: usize, entry: [u8; 8]) -> Blit {
    let offset = i32::from(i16::from_be_bytes([entry[0], entry[1]]));
    let width = u16::from(entry[2]);
    Blit {
        data: bitmaps.wrapping_add((offset * 2) as usize),
        width,
        height: u16::from(entry[3]),
        x: -i16::from(entry[4] as i8),
        y: -i16::from(entry[5] as i8),
        advance: u16::from_be_bytes([entry[6], entry[7]]),
        reserved: 0,
        stride: (width + 15) >> 4,
    }
}

/// A bitmap of `width` by `height` pixels drawn at the pen as it is.
pub fn plain_blit(p: &mut impl Pen, data: usize, width: i32, height: i32) {
    let mut b = Blit::plain(data, width, height);
    if width + 15 < 0 {
        b.stride = ((width + 0x1e) >> 4) as u16;
    }
    p.blit(&b);
}

#[cfg(target_arch = "mips")]
pub use target::*;

#[cfg(target_arch = "mips")]
mod target {
    use super::*;
    use crate::console_open::CONSOLE_DISPLAY;
    use crate::gui_toolkit::device::{OnDevice, Screen};
    use crate::gui_toolkit::mem::*;
    use crate::gui_toolkit::widgets::{error, free_window, link_window};
    use crate::rt::Global;

    /// Where the next label goes (set by `gui_toolkit_fn_03ed80`).
    pub static LABEL_X: Global<u32> = Global::new(0);
    pub static LABEL_Y: Global<u32> = Global::new(0);

    const LABEL_SIZE: u32 = 0x30;
    const KIND_LABEL: u16 = 1;
    const LABEL_COLOUR: u32 = 0x28;
    const LABEL_STYLE: u32 = 0x2a;
    const LABEL_TEXT: u32 = 0x2c;
    const NEWLINE: u8 = 10;
    const LINE_GAP: i32 = 2;

    fn font(style: u32) -> u32 {
        ld(*CONSOLE_DISPLAY.get() + DEVICE_FONTS) + style * FONT_RECORD
    }

    /// Draw one glyph at the pen of `p`, from the font table `fonts`; returns its advance (0 when
    /// the code has no glyph).
    pub fn glyph_on(p: &mut impl Pen, fonts: u32, c: u32, style: u32) -> i32 {
        let Some((n, style)) = glyph_slot(c, style) else { return 0 };
        let f = fonts + style * FONT_RECORD;
        let entry = ld(f + FONT_ENTRIES) + n * ENTRY_SIZE;
        let mut bytes = [0u8; 8];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = ld8(entry + i as u32);
        }
        let blit = glyph_blit(ld(f + FONT_BITMAPS) as usize, bytes);
        p.blit(&blit);
        i32::from(blit.advance as i16)
    }

    /// Draw one glyph on the screen.
    pub fn draw_glyph(c: u32, style: u32) -> i32 {
        glyph_on(&mut Screen, ld(*CONSOLE_DISPLAY.get() + DEVICE_FONTS), c, style)
    }

    /// 0x8104629c: draw one glyph on the device record `device`; returns its advance.
    pub fn gui_toolkit_fn_04629c(device: u32, c: u32, style: u32) -> u32 {
        glyph_on(&mut OnDevice(device), ld(device + DEVICE_FONTS), c, style) as u32
    }

    /// The advance of `c` in `style`, read the way the stock code reads it.
    fn advance(c: u8, style: u32) -> i32 {
        let base = glyph_base(u32::from(c));
        let entry = ld(font(style) + FONT_ENTRIES).wrapping_add((u32::from(c).wrapping_sub(base)).wrapping_mul(ENTRY_SIZE));
        i32::from(ldh(entry + 6))
    }

    /// The width in pixels of the text up to its first newline or end.
    pub fn text_width(s: u32, style: u32) -> i32 {
        let mut total = 0;
        let mut p = s;
        let mut c = ld8(p);
        if c != 0 && c != NEWLINE {
            loop {
                total += advance(c, style);
                p += 1;
                c = ld8(p);
                if c == 0 || c == NEWLINE {
                    break;
                }
            }
        }
        total
    }

    /// 0x8103ef3c.
    pub fn gui_toolkit_fn_03ef3c(s: u32, style: u32) -> u32 {
        text_width(s, style) as u32
    }

    /// 0x8103efc4: the line height of a style.
    pub fn gui_toolkit_fn_03efc4(style: u32) -> u32 {
        ldh(font(style) + FONT_HEIGHT) as u32
    }

    /// The line height of a style.
    pub fn line_height(style: u32) -> i32 {
        i32::from(ldh(font(style) + FONT_HEIGHT))
    }

    /// Draw the string from the pen.
    pub fn draw_text(s: u32, style: u32) {
        let mut p = s;
        let mut c = ld8(p);
        while c != 0 {
            draw_glyph(u32::from(c), style);
            p += 1;
            c = ld8(p);
        }
    }

    /// 0x8103efe8.
    pub fn gui_toolkit_fn_03efe8(s: u32, style: u32) -> u32 {
        draw_text(s, style);
        0
    }

    /// 0x8103f054: draw characters until their advances reach `limit`.
    pub fn gui_toolkit_fn_03f054(s: u32, style: u32, limit: u32) -> u32 {
        let limit = limit as i32;
        let mut p = s;
        let mut c = ld8(p);
        let mut total = 0;
        if c != 0 && limit > 0 {
            loop {
                let adv = draw_glyph(u32::from(c), style);
                p += 1;
                c = ld8(p);
                total += adv;
                if c == 0 || total >= limit {
                    break;
                }
            }
        }
        0
    }

    /// The widest line and the total height of the text, lines split at newlines (blank lines skipped).
    pub fn measure_text(s: u32, style: u32) -> (i32, i32) {
        let mut p = s;
        let mut c = u32::from(ld8(p));
        let mut widest = 0;
        let mut lines = 0;
        while c != 0 {
            let mut width = 0;
            while c != u32::from(NEWLINE) && c != 0 {
                width += advance(c as u8, style);
                p += 1;
                c = u32::from(ld8(p));
            }
            if c == u32::from(NEWLINE) {
                loop {
                    p += 1;
                    c = u32::from(ld8(p));
                    if c != u32::from(NEWLINE) {
                        break;
                    }
                }
            }
            if widest < width {
                widest = width;
            }
            lines += 1;
        }
        (widest, line_height(style) * lines + lines * 2 - 2)
    }

    /// 0x8103f0e8: store the text's widest line and height at `width_out` and `height_out`.
    pub fn gui_toolkit_fn_03f0e8(s: u32, width_out: u32, height_out: u32, style: u32) -> u32 {
        let (w, h) = measure_text(s, style);
        st(width_out, w as u32);
        st(height_out, h as u32);
        0
    }

    /// 0x8103f1e8: draw lines of text from `(x, y)`, each centred in `centre_width` when that is
    /// not 0, the pen moving down a line height plus 2 for each newline.
    pub fn gui_toolkit_fn_03f1e8(s: u32, x: u32, y: u32, centre_width: u32, style: u32) -> u32 {
        draw_lines(s, x as i32, y as i32, centre_width as i32, style);
        0
    }

    pub fn draw_lines(s: u32, x: i32, mut y: i32, centre_width: i32, style: u32) {
        let mut p = s;
        let mut c = ld8(p);
        while c != 0 {
            if centre_width == 0 {
                Screen.move_to(x, y);
            } else {
                let w = text_width(p, style);
                Screen.move_to(((centre_width - w) >> 1) + x, y);
            }
            let mut c2 = ld8(p);
            while c2 != NEWLINE && c2 != 0 {
                draw_glyph(u32::from(c2), style);
                p += 1;
                c2 = ld8(p);
            }
            c = c2;
            if c == NEWLINE {
                p += 1;
                c = ld8(p);
                y = y - line_height(style) - LINE_GAP;
                while c == NEWLINE {
                    p += 1;
                    c = ld8(p);
                }
            }
        }
    }

    /// 0x8103dc90: blit a `width` by `height` bitmap at the pen.
    pub fn gui_toolkit_fn_03dc90(data: u32, width: u32, height: u32) -> u32 {
        plain_blit(&mut Screen, data as usize, width as i32, height as i32);
        0
    }

    /// 0x8103ed80: where the next label goes.
    pub fn gui_toolkit_fn_03ed80(x: u32, y: u32) -> u32 {
        *LABEL_X.get() = x;
        *LABEL_Y.get() = y;
        0
    }

    /// 0x8103edf0: a label window holding a copy of the text at the label position.
    pub fn gui_toolkit_fn_03edf0(text: *const u8, style: u32) -> u32 {
        let s = text as usize as u32;
        let w = error(LABEL_SIZE);
        st16(w + 0xc, KIND_LABEL);
        st16(w + 0xe, 0);
        st(w + 0x18, *LABEL_X.get());
        st(w + 0x10, *LABEL_X.get());
        st(w + 0x24, crate::gui_toolkit::code_address(label_handler as *const ()));
        st(w + 0x1c, *LABEL_Y.get());
        st(w + 0x14, *LABEL_Y.get());
        let (width, height) = measure_text(s, style);
        st(w + 0x18, ldi(w + 0x18).wrapping_add(width) as u32);
        st16(w + LABEL_COLOUR, 0);
        st(w + 0x1c, ldi(w + 0x1c).wrapping_add(height) as u32);
        st16(w + LABEL_STYLE, style as u16);
        let len = crate::libc_string_mem::strlen_046cc4(text);
        let copy = error(len + 1);
        st(w + LABEL_TEXT, copy);
        crate::libc_string_mem::strcpy(copy as usize as *mut u8, text);
        link_window(w);
        w
    }

    /// A label's handler: event 1 draws it, event 2 frees its text and itself.
    pub extern "C" fn label_handler(w: u32, event: u32) {
        if event == 1 {
            draw_label(w);
        } else if event == 2 {
            free_window(ld(w + LABEL_TEXT));
            free_window(w);
        }
    }

    fn draw_label(w: u32) {
        Screen.move_to(ldi(w + 0x10), ldi(w + 0x14));
        Screen.colour(u32::from(ld16(w + LABEL_COLOUR)));
        draw_text(ld(w + LABEL_TEXT), u32::from(ld16(w + LABEL_STYLE)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_toolkit::device::Recorder;

    #[test]
    fn glyph_slots_follow_the_stock_table_bases() {
        assert_eq!(glyph_slot(b'A' as u32, 0), Some((0x21, 0)));
        assert_eq!(glyph_slot(3, 0), Some((3, 1)));
        assert_eq!(glyph_slot(0x10, 0), None);
        assert_eq!(glyph_slot(0x80, 0), Some((0x3e, 0)));
    }

    #[test]
    fn glyph_entry_decodes_with_negated_offsets() {
        let b = glyph_blit(0x1000, [0x00, 0x10, 9, 17, 0xfe, 3, 0, 9]);
        assert_eq!((b.data, b.width, b.height, b.x, b.y, b.advance, b.stride), (0x1020, 9, 17, 2, -3, 9, 1));
    }

    #[test]
    fn plain_blit_rounds_the_stride_up() {
        let mut r = Recorder::default();
        plain_blit(&mut r, 0x2000, 14, 12);
        assert_eq!(r.0, ["b 0x2000 14 12 0 0 0 1"]);
    }
}
