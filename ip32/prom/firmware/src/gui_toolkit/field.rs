//! The one-line text field: a sunken well holding the typed text, scrolled to keep the caret in
//! view, with a caret drawn as a two-pixel bar.

use super::device::{Pen, Screen};
use super::frames;
use super::mem::*;
use super::text::*;
use super::widgets::*;
use crate::console_open::CONSOLE_DISPLAY;

const KIND_FIELD: u16 = 3;
const FIELD_SIZE: u32 = 0x40;
/// Field record: the style flags, the buffer and its size, the caret's x offset, the typed length
/// and the first character shown.
const F_STYLE: u32 = 0x30;
const F_BUFFER: u32 = 0x28;
const F_SIZE: u32 = 0x2c;
const F_CARET_X: u32 = 0x34;
const F_LENGTH: u32 = 0x38;
const F_SCROLL: u32 = 0x3c;
/// The field's text starts this far in from the left edge.
const TEXT_INSET: i32 = 9;
/// Style bits: the large font, and the text centred vertically.
const STYLE_LARGE: u32 = 1;
const STYLE_CENTRED: u32 = 2;
const CARET_ON: u32 = 4;
const WELL_COLOUR: u32 = 0x1e;
const INK: u32 = 0;
const KEY_ERASE: i32 = 8;
const KEY_DELETE: u32 = 0x7f;
const KEY_KILL: u32 = 0x15;
/// Character classes that may be typed: those with any of these ctype bits.
const TYPEABLE: u32 = 0x57;

fn font_style(f: u32) -> u32 {
    if ld(f + F_STYLE) & STYLE_LARGE != 0 { 2 } else { 0 }
}

fn font(style: u32) -> u32 {
    ld(*CONSOLE_DISPLAY.get() + DEVICE_FONTS) + style * FONT_RECORD
}

/// The advance of `c` in the font record `font`, read the way the stock code reads it.
fn advance_in(font: u32, c: u32) -> i32 {
    let base = glyph_base(c);
    i32::from(ldh(ld(font + FONT_ENTRIES).wrapping_add(c.wrapping_sub(base).wrapping_mul(ENTRY_SIZE)) + 6))
}

/// 0x810410c8: the field's height: the font's line height plus 18.
pub fn field_height(f: u32) -> i32 {
    i32::from(ldh(font(font_style(f)) + FONT_HEIGHT)) + 0x12
}

/// 0x8104110c: a field of `width` pixels with its lower left corner at `(x, y)`; `style` is
/// bit 0 for the large font, bit 1 for vertical centring.
pub fn gui_toolkit_fn_04110c(x: u32, y: u32, width: u32, style: u32) -> u32 {
    let f = error(FIELD_SIZE);
    st16(f + W_KIND, KIND_FIELD);
    st16(f + W_FLAGS, 0);
    st(f + W_STATE, 0);
    st(f + W_X0, x);
    st(f + W_Y0, y);
    st(f + W_HANDLER, crate::gui_toolkit::code_address(field_handler as *const ()));
    st(f + W_X1, x.wrapping_add(width).wrapping_sub(1));
    st(f + F_BUFFER, 0);
    st(f + F_SIZE, 0);
    st(f + F_STYLE, style);
    gui_toolkit_fn_0411c4(f, 0, 0);
    st(f + W_Y1, (field_height(f) as u32).wrapping_add(y).wrapping_sub(1));
    link_window(f);
    f
}

extern "C" fn field_handler(f: u32, event: u32) {
    if event == EVENT_DRAW {
        draw_field(f);
    } else if event == EVENT_FREE {
        if ld(f + F_BUFFER) != 0 {
            free_window(ld(f + F_BUFFER));
        }
        free_window(f);
    }
}

/// 0x810411c4: the buffer the field edits (emptied) and its size.
pub fn gui_toolkit_fn_0411c4(f: u32, buffer: u32, size: u32) -> u32 {
    if buffer != 0 {
        st8(buffer, 0);
    }
    st(f + F_BUFFER, buffer);
    st(f + F_SIZE, size);
    st(f + F_CARET_X, TEXT_INSET as u32);
    st(f + F_LENGTH, 0);
    st(f + F_SCROLL, 0);
    0
}

/// 0x810411e8: put `text` in the field's buffer, as much as fits, with the caret after it.
pub fn gui_toolkit_fn_0411e8(f: u32, text: u32) -> u32 {
    let buf = ld(f + F_BUFFER);
    if buf == 0 {
        return 0;
    }
    let mut n = 0i32;
    if ld8(text) != 0 {
        if ldi(f + F_SIZE) >= 1 {
            st8(buf, ld8(text));
            let mut s = text;
            loop {
                let c = ld8(s + 1);
                n += 1;
                s += 1;
                if c == 0 || ldi(f + F_SIZE) <= n {
                    break;
                }
                st8(buf + n as u32, c);
            }
        }
    }
    st(f + F_LENGTH, n as u32);
    st(f + F_CARET_X, u32::MAX);
    st(f + F_SCROLL, u32::MAX);
    st8(ld(f + F_BUFFER) + n as u32, 0);
    0
}

/// 0x81041750: draw the caret in ink, or erase it.
pub fn gui_toolkit_fn_041750(f: u32, on: u32) -> u32 {
    let x = ldi(f + W_X0) + ldi(f + F_CARET_X) + 1;
    let colour = if on == 0 { WELL_COLOUR } else { CARET_ON };
    let mut s = Screen;
    s.colour(colour);
    let (y0, y1);
    if ld(f + F_STYLE) & STYLE_CENTRED == 0 {
        y0 = ldi(f + W_Y0) + 8;
        y1 = ldi(f + W_Y1) - 7;
    } else {
        let half = (ldi(f + W_Y1) - ldi(f + W_Y0)) / 2;
        y1 = ldi(f + W_Y0) + half;
        y0 = y1 - 1;
    }
    s.fill(x, y0, x + 1, y1);
    0
}

/// 0x81041260: redraw the text. With `typed_x` (the caret's old x offset) only the last typed
/// character is drawn, unless the text had to scroll, when it is all redrawn.
pub fn gui_toolkit_fn_041260(f: u32, record: u32, typed_x: u32) -> u32 {
    let style = font_style(f);
    let mut scrolled = false;
    let baseline = ldi(f + W_Y0) + i32::from(ldh(record + 10)) + 10;
    let mut s = Screen;
    loop {
        let mut caret = ldi(f + F_CARET_X);
        loop {
            if caret > (ldi(f + W_X1) - ldi(f + W_X0)) - 9 {
                break;
            }
            if caret > 9 {
                if typed_x == 0 || scrolled {
                    redraw_all(f, record, style, baseline);
                } else {
                    s.colour(INK);
                    s.move_to(ldi(f + W_X0) + typed_x as i32, baseline);
                    let last = ld8(ld(f + F_BUFFER) + ld(f + F_LENGTH) - 1);
                    draw_glyph(u32::from(last), style);
                }
                return 0;
            }
            if ld(f + F_SCROLL) == 0 {
                redraw_all(f, record, style, baseline);
                return 0;
            }
            scrolled = true;
            st(f + F_SCROLL, 0);
            st(f + F_CARET_X, TEXT_INSET as u32);
            if ldi(f + F_LENGTH) < 1 {
                caret = ldi(f + F_CARET_X);
                continue;
            }
            let mut i = 0;
            let mut p = ld(f + F_BUFFER);
            loop {
                let b = u32::from(ld8(p));
                i += 1;
                p += 1;
                st(f + F_CARET_X, (ldi(f + F_CARET_X) + advance_in(record, b)) as u32);
                if i >= ldi(f + F_LENGTH) {
                    break;
                }
            }
            caret = ldi(f + F_CARET_X);
        }
        scrolled = true;
        let b = u32::from(ld8(ld(f + F_BUFFER) + ld(f + F_SCROLL)));
        let adv = advance_in(record, b);
        st(f + F_SCROLL, ld(f + F_SCROLL) + 1);
        st(f + F_CARET_X, (caret - adv) as u32);
    }
}

/// Clear the well and draw the visible text from the first shown character.
fn redraw_all(f: u32, record: u32, style: u32, baseline: i32) {
    let mut s = Screen;
    s.colour(WELL_COLOUR);
    s.fill(ldi(f + W_X0) + 4, ldi(f + W_Y0) + 4, ldi(f + W_X1) - 4, ldi(f + W_Y1) - 4);
    s.colour(INK);
    let mut i = ldi(f + F_SCROLL);
    let mut x = TEXT_INSET;
    while i < ldi(f + F_LENGTH) {
        s.move_to(ldi(f + W_X0) + x, baseline);
        let c = u32::from(ld8(ld(f + F_BUFFER) + i as u32));
        draw_glyph(c, style);
        i += 1;
        x += advance_in(record, c);
    }
}

/// 0x81041568: a key for the field: Enter (or end of input) returns 1; Backspace and Delete take
/// the last character, Ctrl-U empties the field, typeable characters are added; then the text
/// and caret are redrawn.
pub fn gui_toolkit_fn_041568(f: u32, c: u32) -> u32 {
    let mut done = 0;
    let mut typed_x = 0u32;
    let record = font(font_style(f));
    gui_toolkit_fn_041750(f, 0);
    let ci = c as i32;
    let mut action = 0; // 0 insert, 1 delete, 2 nothing
    if ci < 0x16 {
        match ci {
            KEY_ERASE => action = 1,
            x if x == KEY_KILL as i32 => {
                gui_toolkit_fn_0411c4(f, ld(f + F_BUFFER), ld(f + F_SIZE));
                action = 2;
            }
            -1 | 10 | 13 => {
                done = 1;
                action = 2;
            }
            _ => {}
        }
    } else if c == KEY_DELETE {
        action = 1;
    }
    match action {
        1 => {
            let n = ldi(f + F_LENGTH);
            if n > 0 {
                st(f + F_LENGTH, (n - 1) as u32);
                let p = ld(f + F_BUFFER) + n as u32 - 1;
                let b = u32::from(ld8(p));
                let adv = advance_in(record, b);
                st8(p, 0);
                st(f + F_CARET_X, (ldi(f + F_CARET_X) - adv) as u32);
            }
        }
        0 => {
            if ldi(f + F_LENGTH) < ldi(f + F_SIZE) - 2 && crate::libc_string_mem::ctype_flags(ci) & TYPEABLE != 0 {
                let base = glyph_base(c);
                st8(ld(f + F_BUFFER) + ld(f + F_LENGTH), c as u8);
                let n = ld(f + F_LENGTH) + 1;
                st(f + F_LENGTH, n);
                st8(ld(f + F_BUFFER) + n, 0);
                typed_x = ld(f + F_CARET_X);
                let adv = i32::from(ldh(ld(record + FONT_ENTRIES).wrapping_add(c.wrapping_sub(base).wrapping_mul(ENTRY_SIZE)) + 6));
                st(f + F_CARET_X, (typed_x as i32 + adv) as u32);
            }
        }
        _ => {}
    }
    gui_toolkit_fn_041260(f, record, typed_x);
    gui_toolkit_fn_041750(f, 1);
    done
}

/// 0x81041830: draw the field: the well, then its text and caret.
fn draw_field(f: u32) {
    let (x0, y0, x1, y1) = (ldi(f + W_X0), ldi(f + W_Y0), ldi(f + W_X1), ldi(f + W_Y1));
    frames::field_well(&mut Screen, x0, y0, x1, y1);
    gui_toolkit_fn_041260(f, font(font_style(f)), 0);
    gui_toolkit_fn_041750(f, 1);
}
