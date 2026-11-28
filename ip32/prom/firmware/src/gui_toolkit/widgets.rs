//! Windows: the list they live in, buttons, panels and message dialogs, and the pointer events
//! that drive them. A window is a heap record that starts with its list links; its handler gets
//! event 1 to draw it, 2 to free it and (buttons) 4 for a click.

use super::device::{place_cursor, Pen, Screen};
use super::frames;
use super::icons::{draw_icon, icon_size};
use super::mem::*;
use super::screen::*;
use super::text::*;
use crate::assets;
use crate::console_open::CONSOLE_DISPLAY;
use crate::rt::Global;

/// The window list: a circular list through a head record that holds the first and last window.
#[repr(C)]
pub struct ListHead {
    pub next: u32,
    pub prev: u32,
}
pub static LIST: Global<ListHead> = Global::new(ListHead { next: 0, prev: 0 });

pub fn list_head() -> u32 {
    LIST.as_ptr() as usize as u32
}

// The head record is addressed like a window, through the memory accessors, so it holds big-endian words on a
// little-endian build.
#[cfg(target_arch = "mips")]
pub fn list_next() -> u32 {
    ld(list_head())
}
#[cfg(target_arch = "mips")]
pub fn list_prev() -> u32 {
    ld(list_head() + 4)
}
#[cfg(target_arch = "mips")]
pub fn set_list_next(v: u32) {
    st(list_head(), v)
}
#[cfg(target_arch = "mips")]
pub fn set_list_prev(v: u32) {
    st(list_head() + 4, v)
}
#[cfg(not(target_arch = "mips"))]
pub fn list_next() -> u32 {
    LIST.get().next
}
#[cfg(not(target_arch = "mips"))]
pub fn list_prev() -> u32 {
    LIST.get().prev
}
#[cfg(not(target_arch = "mips"))]
pub fn set_list_next(v: u32) {
    LIST.get().next = v
}
#[cfg(not(target_arch = "mips"))]
pub fn set_list_prev(v: u32) {
    LIST.get().prev = v
}

/// Non-zero once the firmware's start-up has finished; the pointer is ignored until then.
pub use crate::start::RUNNING;

/// Window record words: the list links, the parent, kind and flag halfwords, the rectangle
/// (`y0` is the bottom edge), the pointer state and the handler.
pub const W_NEXT: u32 = 0;
pub const W_PREV: u32 = 4;
pub const W_PARENT: u32 = 8;
pub const W_KIND: u32 = 0xc;
pub const W_FLAGS: u32 = 0xe;
pub const W_X0: u32 = 0x10;
pub const W_Y0: u32 = 0x14;
pub const W_X1: u32 = 0x18;
pub const W_Y1: u32 = 0x1c;
pub const W_STATE: u32 = 0x20;
pub const W_HANDLER: u32 = 0x24;

/// Window flag bits (the halfword at +0xe).
pub const F_OPAQUE: u16 = 1;
pub const F_DISABLED: u16 = 2;
pub const F_CLICKABLE: u16 = 4;
pub const F_HOVER_REDRAW: u16 = 8;
pub const F_MODAL: u16 = 0x10;
pub const F_DEFAULT: u16 = 0x20;
pub const F_FLAT: u16 = 0x40;
/// State bits: the pointer is inside, and a button went down inside.
pub const S_INSIDE: u32 = 1;
pub const S_PRESSED: u32 = 2;

pub const EVENT_DRAW: u32 = 1;
pub const EVENT_FREE: u32 = 2;
pub const EVENT_CLICK: u32 = 4;

const KIND_BUTTON: u16 = 0;
const KIND_DIALOG: u16 = 2;
const KIND_PANEL: u16 = 4;

/// Button record: the click callback and its argument, the picture, caption and caption colour.
pub const B_CALLBACK: u32 = 0x28;
pub const B_ARGUMENT: u32 = 0x2c;
pub const B_PICTURE: u32 = 0x30;
pub const B_CAPTION: u32 = 0x34;
pub const B_COLOUR: u32 = 0x38;
const BUTTON_SIZE: u32 = 0x3c;
const CAPTION_STYLE: u32 = 3;
const CAPTION_PAD: i32 = 0x14;
const DEFAULT_PAD: i32 = 0x27;

/// Dialog record: the text field, three buttons, the text, kind, flags, result, text centring and height.
pub const D_FIELD: u32 = 0x28;
pub const D_BUTTONS: u32 = 0x2c;
pub const D_TEXT: u32 = 0x44;
pub const D_KIND: u32 = 0x48;
pub const D_FLAGS: u32 = 0x4c;
pub const D_RESULT: u32 = 0x50;
pub const D_CENTRE: u32 = 0x54;
pub const D_TEXT_HEIGHT: u32 = 0x58;
const DIALOG_SIZE: u32 = 0x5c;
const DIALOG_BUTTON_SLOTS: u32 = 3;
const PANEL_SIZE: u32 = 0x28;

/// Dialog flag bits: centre the text, a plain-style dialog, a button row exists, a button was pressed.
pub const DF_CENTRE: u32 = 1;
pub const DF_SMALL_TEXT: u32 = 2;
pub const DF_TEXT_MODE_OK: u32 = 4;
pub use super::regs::{DF_HAS_BUTTONS, DF_PRESSED};

const BUTTON_WIDTH: i32 = 0x4b;
const BUTTON_HEIGHT: i32 = 0x1c;
const BUTTON_GAP: i32 = 8;
const DIALOG_MIN_WIDTH: i32 = 0x15e;

/// Button list entries: the marker that makes the button just added the default, and the one
/// that names the button that Esc answers with; a negative entry ends the list.
const LIST_WIDE_DEFAULT: i32 = 1000;
const LIST_ESC_ANSWER: i32 = 0x3e9;

const ERROR_MALLOC: &[u8] = b"error: cannot malloc space for standalone gui\n\0";
const CAPTIONS: [&[u8]; 5] = [b"Continue\0", b"Restart\0", b"Stop\0", b"Cancel\0", b"Accept\0"];
/// The button list of the prompt dialog: Accept, then the default marker, Cancel, the answer marker.
static ACCEPT_CANCEL: [i32; 5] = [4, LIST_WIDE_DEFAULT, 3, LIST_ESC_ANSWER, -1];
/// Fill colours of the dialog kinds' icon boxes.
const KIND_COLOURS: [u32; 5] = [0x14, 0x16, 0x18, 0x1a, 0x1c];
/// The icon table of the dialog kinds: bitmap address (stock), width and height (halfwords).
use super::regs::{KIND_ICONS, RETURN_ARROW, RETURN_MARK};

const ESCAPE: i32 = 0x1b;
const NO_WAIT_IOCTL: u32 = 0x7402;

fn rect(w: u32) -> (i32, i32, i32, i32) {
    (ldi(w + W_X0), ldi(w + W_Y0), ldi(w + W_X1), ldi(w + W_Y1))
}

/// Run a window's handler.
pub fn call_handler(w: u32, event: u32) {
    let f: extern "C" fn(u32, u32) = unsafe { core::mem::transmute(ld(w + W_HANDLER) as usize) };
    f(w, event)
}

/// A callback address as the records store it.
fn address(f: extern "C" fn(u32, u32)) -> u32 {
    super::code_address(f as *const ())
}

/// 0x8103d108: heap memory for the toolkit; running out prints a panic message and returns 0.
pub fn error(size: u32) -> u32 {
    let p = crate::malloc_heap::malloc(size) as usize as u32;
    if p == 0 {
        crate::panic_libsc_misc::panic(ERROR_MALLOC.as_ptr(), &[]);
        return 0;
    }
    p
}

pub fn alloc_window(size: u32) -> u32 {
    error(size)
}

pub fn free_window(p: u32) {
    crate::malloc_heap::free(p as usize as *mut u8);
}

/// 0x8103cce0: put a window at the head of the list, with no parent.
pub fn link_window(w: u32) {
    let first = list_next();
    st(w + W_PREV, list_head());
    st(w + W_NEXT, first);
    st(first + W_PREV, w);
    set_list_next(w);
    st(w + W_PARENT, 0);
}

/// 0x8103cc24: free every window.
pub fn free_all_windows() {
    let mut w = list_next();
    if w != list_head() {
        loop {
            let next = ld(w + W_NEXT);
            call_handler(w, EVENT_FREE);
            w = next;
            if w == list_head() {
                break;
            }
        }
    }
}

/// 0x8103cc80: free every window and empty the list.
pub fn gui_toolkit_fn_03cc80() -> u32 {
    let d = *CONSOLE_DISPLAY.get();
    if d != 0 {
        if list_next() != 0 {
            free_all_windows();
        }
        set_list_prev(list_head());
        set_list_next(list_head());
        st16(d + DEVICE_FLAGS, ld16(d + DEVICE_FLAGS) & 0xfffd);
    }
    0
}

/// 0x8103d464: draw a window.
pub fn gui_toolkit_fn_03d464(w: u32) -> u32 {
    call_handler(w, EVENT_DRAW);
    0
}

/// 0x8103d48c: draw every window, the oldest first.
pub fn gui_toolkit_fn_03d48c() -> u32 {
    let mut w = list_prev();
    if w != list_head() {
        loop {
            call_handler(w, EVENT_DRAW);
            w = ld(w + W_PREV);
            if w == list_head() {
                break;
            }
        }
    }
    0
}

/// Whether the vertical or horizontal segment from `(xa, ya)` to `(xb, yb)` touches the window.
pub fn segment_hits(w: u32, xa: i32, ya: i32, xb: i32, yb: i32) -> bool {
    let (x0, y0, x1, y1) = rect(w);
    hits(x0, y0, x1, y1, xa, ya, xb, yb)
}

fn hits(x0: i32, y0: i32, x1: i32, y1: i32, xa: i32, ya: i32, xb: i32, yb: i32) -> bool {
    if ya == yb {
        if y0 <= ya && ya <= y1 {
            if x0 < xa {
                return xa <= x1;
            }
            return x0 <= xb;
        }
    } else if x0 <= xa && xa <= x1 {
        if ya <= y0 {
            return y1 <= yb;
        }
        return ya <= y1;
    }
    false
}

fn contains(w: u32, x: i32, y: i32) -> bool {
    let (x0, y0, x1, y1) = rect(w);
    x0 <= x && x <= x1 && y0 <= y && y <= y1
}

/// 0x8103d040: whether the rectangle's edges or its corner touch the window.
fn overlaps(w: u32, x0: i32, y0: i32, x1: i32, y1: i32) -> bool {
    segment_hits(w, x0, y0, x1, y0)
        || segment_hits(w, x1, y0, x1, y1)
        || segment_hits(w, x0, y0, x0, y1)
        || segment_hits(w, x1, y1, x1, y1)
        || contains(w, x0, y0)
}

/// 0x8103cd04: take a window off the list and free it, repainting the background and the windows under it.
pub fn gui_toolkit_fn_03cd04(w: u32) -> u32 {
    st(ld(w + W_PREV) + W_NEXT, ld(w + W_NEXT));
    st(ld(w + W_NEXT) + W_PREV, ld(w + W_PREV));
    let flags = ld16(w + W_FLAGS);
    let (x0, y0, x1, y1) = rect(w);
    call_handler(w, EVENT_FREE);
    if flags & F_OPAQUE != 0 {
        let d = *CONSOLE_DISPLAY.get();
        gui_toolkit_fn_0461a0(d, x0 as u32, y0 as u32, x1 as u32, y1 as u32);
        let mut p = list_next();
        while p != list_head() {
            if overlaps(p, x0, y0, x1, y1) {
                call_handler(p, EVENT_DRAW);
            }
            p = ld(p + W_NEXT);
        }
    }
    handle_pointer(0, 0, ld(*CONSOLE_DISPLAY.get() + DEVICE_BUTTONS));
    0
}

/// 0x8103ce0c: move a window to `(x, y)` and its children after it.
pub fn gui_toolkit_fn_03ce0c(w: u32, x: u32, y: u32) -> u32 {
    let (x, y) = (x as i32, y as i32);
    let old_x = ldi(w + W_X0);
    let old_y = ldi(w + W_Y0);
    st(w + W_X0, x as u32);
    st(w + W_X1, (x + (ldi(w + W_X1) - old_x)) as u32);
    st(w + W_Y0, y as u32);
    st(w + W_Y1, (y + (ldi(w + W_Y1) - old_y)) as u32);
    let mut p = list_next();
    while p != list_head() {
        if ld(p + W_PARENT) == w {
            gui_toolkit_fn_03ce0c(p, (ldi(p + W_X0) + (old_x - x)) as u32, (ldi(p + W_Y0) + (y - old_y)) as u32);
        }
        p = ld(p + W_NEXT);
    }
    0
}

/// 0x8103cec4: centre a window over another.
pub fn gui_toolkit_fn_03cec4(w: u32, over: u32) -> u32 {
    let x = ldi(over + W_X0) + (((ldi(over + W_X1) - ldi(over + W_X0)) - ldi(w + W_X1) + ldi(w + W_X0)) >> 1);
    let y = ldi(over + W_Y0) + (((ldi(over + W_Y1) - ldi(over + W_Y0)) - ldi(w + W_Y1) + ldi(w + W_Y0)) >> 1);
    gui_toolkit_fn_03ce0c(w, x as u32, y as u32)
}

/// 0x8103cf2c: have the window repaint what is behind it when it goes.
pub fn gui_toolkit_fn_03cf2c(w: u32) -> u32 {
    st16(w + W_FLAGS, ld16(w + W_FLAGS) | F_OPAQUE);
    0
}

/// 0x8103d148: the pointer moved by `(dx, dy)` and the button bits are `buttons`: move and clamp
/// the pointer, then update every window's pointer state and send the draw and click events.
pub fn handle_pointer(dx: i32, dy: i32, buttons: u32) {
    let d = *CONSOLE_DISPLAY.get();
    if d == 0 {
        return;
    }
    let previous = ld(d + DEVICE_BUTTONS);
    if *RUNNING.get() != 0 {
        if dx != 0 || dy != 0 {
            st(d + DEVICE_POINTER_X, (ldi(d + DEVICE_POINTER_X) + dx) as u32);
            st(d + DEVICE_POINTER_Y, (ldi(d + DEVICE_POINTER_Y) + dy) as u32);
            if ldi(d + DEVICE_POINTER_X) < 0 {
                st(d + DEVICE_POINTER_X, 0);
            }
            if ldi(d + DEVICE_POINTER_Y) < 0 {
                st(d + DEVICE_POINTER_Y, 0);
            }
            if ldi(d + DEVICE_POINTER_X) >= ldi(d + DEVICE_WIDTH) {
                st(d + DEVICE_POINTER_X, ld(d + DEVICE_WIDTH).wrapping_sub(1));
            }
            if ldi(d + DEVICE_POINTER_Y) >= ldi(d + DEVICE_HEIGHT) {
                st(d + DEVICE_POINTER_Y, ld(d + DEVICE_HEIGHT).wrapping_sub(1));
            }
            place_cursor(ld(d + DEVICE_POINTER_X), ld(d + DEVICE_POINTER_Y));
        }
        let hook = ld(d + DEVICE_HOOK);
        if hook != 0 {
            let f: extern "C" fn(u32, u32, u32) = unsafe { core::mem::transmute(hook as usize) };
            f(dx as u32, dy as u32, buttons);
        }
        st(d + DEVICE_BUTTONS, buttons);
    }
    let height = gui_toolkit_fn_03d4e4() as i32;
    let released = buttons & 7 == 7;
    let mut mode: i32 = i32::from(!released);
    let x = ldi(d + DEVICE_POINTER_X);
    let y = height - ldi(d + DEVICE_POINTER_Y);
    if mode != 0 && previous & 7 != 7 {
        mode = -1;
    }
    let mut w = list_next();
    if w == list_head() {
        return;
    }
    loop {
        let before = ld(w + W_STATE);
        let (x0, y0, x1, y1) = rect(w);
        if x < x0 || x1 < x || y < y0 || y1 < y {
            st(w + W_STATE, before & !S_INSIDE);
        } else if mode == 1 {
            st(w + W_STATE, before | (S_INSIDE | S_PRESSED));
        } else if released || before & S_PRESSED != 0 {
            st(w + W_STATE, before | S_INSIDE);
        }
        if mode == 0 {
            let s = ld(w + W_STATE);
            st(w + W_STATE, s & !S_PRESSED);
            if s & (S_INSIDE | S_PRESSED) == (S_INSIDE | S_PRESSED) && ld16(w + W_FLAGS) & F_CLICKABLE != 0 {
                call_handler(w, EVENT_DRAW);
                call_handler(w, EVENT_CLICK);
            }
        }
        let after = ld(w + W_STATE);
        let mut flags = ld16(w + W_FLAGS);
        if before != after && flags & F_HOVER_REDRAW != 0 {
            call_handler(w, EVENT_DRAW);
            flags = ld16(w + W_FLAGS);
        }
        if flags & F_MODAL != 0 {
            w = ld(w + W_NEXT);
            while w != list_head() {
                let s = ld(w + W_STATE);
                if s & S_INSIDE != 0 && ld16(w + W_FLAGS) & F_HOVER_REDRAW != 0 {
                    st(w + W_STATE, s & !S_INSIDE);
                    call_handler(w, EVENT_DRAW);
                }
                w = ld(w + W_NEXT);
            }
            return;
        }
        w = ld(w + W_NEXT);
        if w == list_head() {
            return;
        }
    }
}

/// 0x8103d148 as the display driver calls it.
pub extern "C" fn gui_toolkit_fn_03d148(dx: u32, dy: u32, buttons: u32) {
    handle_pointer(dx as i32, dy as i32, buttons)
}

/// 0x8103d580: a button of `w` by `h` pixels with its lower left corner at `(x, y)`.
pub fn gui_toolkit_fn_03d580(x: u32, y: u32, w: u32, h: u32) -> u32 {
    let b = error(BUTTON_SIZE);
    st16(b + W_KIND, KIND_BUTTON);
    st16(b + W_FLAGS, u16::from(F_CLICKABLE | F_HOVER_REDRAW));
    st(b + W_STATE, 0);
    st(b + W_X0, x);
    st(b + W_Y0, y);
    st(b + W_X1, x.wrapping_add(w).wrapping_sub(1));
    st(b + W_HANDLER, address(button_handler));
    st(b + B_COLOUR, 0);
    st(b + W_Y1, y.wrapping_add(h).wrapping_sub(1));
    st(b + B_CALLBACK, 0);
    st(b + B_CAPTION, 0);
    st(b + B_PICTURE, 0);
    link_window(b);
    b
}

extern "C" fn button_handler(b: u32, event: u32) {
    if event == EVENT_DRAW {
        draw_button(b);
    } else if event == EVENT_FREE {
        free_window(b);
    } else if event == EVENT_CLICK && ld(b + B_CALLBACK) != 0 {
        let f: extern "C" fn(u32, u32) = unsafe { core::mem::transmute(ld(b + B_CALLBACK) as usize) };
        f(b, ld(b + B_ARGUMENT));
    }
}

/// 0x8103d61c: the button's caption; the button widens to the left to hold it.
pub fn gui_toolkit_fn_03d61c(b: u32, text: u32) -> u32 {
    let width = text_width(text, CAPTION_STYLE);
    st(b + B_CAPTION, text);
    let have = ldi(b + W_X1) - ldi(b + W_X0);
    if have < width + CAPTION_PAD {
        st(b + W_X0, (ldi(b + W_X0) - (width + CAPTION_PAD) + have) as u32);
    }
    0
}

/// 0x8103d67c: the button's picture (an icon's stock address).
pub fn gui_toolkit_fn_03d67c(b: u32, icon: u32) -> u32 {
    st(b + B_PICTURE, icon);
    0
}

/// 0x8103d684: the colour of the button's caption.
pub fn set_button_colour(b: u32, colour: u32) {
    st(b + B_COLOUR, colour);
}

/// 0x8103d68c: make the button a default button, with room for the return mark; it grows right,
/// or left when `left` is set.
pub fn gui_toolkit_fn_03d68c(b: u32, left: u32) -> u32 {
    let mut room = 0;
    if ld(b + B_CAPTION) != 0 {
        room = text_width(ld(b + B_CAPTION), CAPTION_STYLE);
    }
    room += DEFAULT_PAD;
    let have = ldi(b + W_X1) - ldi(b + W_X0);
    st16(b + W_FLAGS, ld16(b + W_FLAGS) | F_DEFAULT);
    if have < room {
        if left == 0 {
            st(b + W_X1, (ldi(b + W_X1) + (room - have)) as u32);
        } else {
            st(b + W_X0, (ldi(b + W_X0) - (room - have)) as u32);
        }
    }
    0
}

/// 0x8103d71c: grey the button out (`off` set) or make it live.
pub fn gui_toolkit_fn_03d71c(b: u32, off: u32) -> u32 {
    let f = ld16(b + W_FLAGS);
    if off == 0 {
        st16(b + W_FLAGS, (f & !F_DISABLED) | (F_CLICKABLE | F_HOVER_REDRAW));
    } else {
        st16(b + W_FLAGS, (f | F_DISABLED) & !(F_CLICKABLE | F_HOVER_REDRAW));
    }
    0
}

/// 0x8103d760: flat look on or off.
pub fn gui_toolkit_fn_03d760(b: u32, on: u32) -> u32 {
    let f = ld16(b + W_FLAGS);
    st16(b + W_FLAGS, if on == 0 { f & !F_FLAT } else { f | F_FLAT });
    0
}

/// 0x8103d78c: what a click on the button calls: `callback(button, argument)`.
pub fn gui_toolkit_fn_03d78c(b: u32, callback: u32, argument: u32) -> u32 {
    st(b + B_CALLBACK, callback);
    st(b + B_ARGUMENT, argument);
    0
}

/// 0x8103d798: draw a button: face and bevels by state, its picture and its caption.
fn draw_button(b: u32) {
    let (x0, y0, x1, y1) = rect(b);
    let flags = ld16(b + W_FLAGS);
    let mut s = Screen;
    let look = frames::button_look(flags, ld(b + W_STATE));
    let caption_colour = if look.greyed { 0x24 } else { ld(b + B_COLOUR) };
    frames::button_frame(&mut s, x0, y0, x1, y1, &look.top_left, &look.bottom_right, look.face);
    let icon = ld(b + B_PICTURE);
    if icon != 0 {
        let (iw, ih) = icon_size(icon);
        draw_icon(&mut s, icon, x0 + (((x1 - x0) - iw + 1) / 2), y0 + (((y1 - y0) - ih + 1) / 2));
    }
    let caption = ld(b + B_CAPTION);
    if caption != 0 {
        let width = text_width(caption, CAPTION_STYLE);
        let mut x = x0 + (((x1 - x0) - width + 1) / 2);
        if flags & F_DEFAULT != 0 {
            x -= 9;
            s.colour(caption_colour);
            let mark = x + width + 5;
            s.move_to(mark, y0 + 9);
            plain_blit(&mut s, assets::at(RETURN_ARROW) as usize, 14, 12);
            s.colour(3);
            s.move_to(mark, y0 + 8);
            plain_blit(&mut s, assets::at(RETURN_MARK) as usize, 6, 6);
            s.colour(0x24);
            s.fill(mark + 6, y0 + 13, mark + 13, y0 + 13);
        }
        s.move_to(x, y0 + 9);
        s.colour(caption_colour);
        draw_text(caption, CAPTION_STYLE);
    }
}

/// 0x8103c70c: a panel of `w` by `h` pixels centred on the screen.
pub fn gui_toolkit_fn_03c70c(w: u32, h: u32) -> u32 {
    let p = error(PANEL_SIZE);
    st16(p + W_KIND, KIND_PANEL);
    st16(p + W_FLAGS, 0);
    st(p + W_HANDLER, address(panel_handler));
    let x0 = (gui_toolkit_fn_03d4f4() as i32 - w as i32) >> 1;
    st(p + W_X0, x0 as u32);
    let y0 = (gui_toolkit_fn_03d4e4() as i32 - h as i32) >> 1;
    st(p + W_Y0, y0 as u32);
    st(p + W_X1, (x0 + w as i32 - 1) as u32);
    st(p + W_Y1, (y0 + h as i32 - 1) as u32);
    link_window(p);
    p
}

extern "C" fn panel_handler(p: u32, event: u32) {
    if event == EVENT_DRAW {
        gui_toolkit_fn_03c818(p);
    } else if event == EVENT_FREE {
        free_window(p);
    }
}

/// 0x8103c7a8: paint a window's rectangle grey.
pub fn gui_toolkit_fn_03c7a8(w: u32) -> u32 {
    let (x0, y0, x1, y1) = rect(w);
    frames::grey_panel(&mut Screen, x0, y0, x1, y1);
    0
}

/// 0x8103c818: draw a window's rectangle as a bordered dialog.
pub fn gui_toolkit_fn_03c818(w: u32) -> u32 {
    let (x0, y0, x1, y1) = rect(w);
    frames::dialog_frame(&mut Screen, x0, y0, x1, y1);
    0
}

/// 0x8103c2d0: a three-ring box.
pub fn gui_toolkit_fn_03c2d0(x0: u32, y0: u32, x1: u32, y1: u32, inner: u32) -> u32 {
    frames::ring_box(&mut Screen, x0 as i32, y0 as i32, x1 as i32, y1 as i32, inner);
    0
}

/// 0x8103bec8: a dialog window for `text` of kind `kind` (its icon and colour) and `flags`,
/// sized to the text and placed in the upper middle of the screen.
pub fn gui_toolkit_fn_03bec8(text: *const u8, kind: u32, flags: u32) -> u32 {
    let mut text = text as usize as u32;
    let d = error(DIALOG_SIZE);
    st16(d + W_KIND, KIND_DIALOG);
    st16(d + W_FLAGS, u16::from(F_MODAL));
    st(d + W_HANDLER, address(dialog_handler));
    while ld8(text) == b'\n' {
        text += 1;
    }
    st(d + D_FLAGS, flags);
    let style = if flags & DF_SMALL_TEXT == 0 { 3 } else { 2 };
    let (mut width, mut height) = measure_text(text, style);
    st(d + D_CENTRE, if flags & DF_CENTRE == 0 { 0 } else { width as u32 });
    st(d + D_TEXT_HEIGHT, height as u32);
    width += 0x65;
    height += 0x3b;
    if width < DIALOG_MIN_WIDTH {
        if ld(d + D_CENTRE) != 0 {
            st(d + D_CENTRE, (ldi(d + D_CENTRE) - width + DIALOG_MIN_WIDTH) as u32);
        }
        width = DIALOG_MIN_WIDTH;
    }
    let x0 = (gui_toolkit_fn_03d4f4() as i32 - width) >> 1;
    st(d + W_X0, x0 as u32);
    let y0 = ((gui_toolkit_fn_03d4e4() as i32 - height) / 3) * 2;
    st(d + W_Y0, y0 as u32);
    st(d + W_X1, (x0 + width) as u32);
    st(d + D_FIELD, 0);
    st(d + D_TEXT, text);
    st(d + W_Y1, (y0 + height) as u32);
    st(d + D_RESULT, 0);
    st(d + D_KIND, kind);
    for off in (0..0xc).step_by(4) {
        st(d + 0x38 + off, 0);
        st(d + D_BUTTONS + off, 0);
    }
    link_window(d);
    d
}

extern "C" fn dialog_handler(d: u32, event: u32) {
    if event == EVENT_DRAW {
        draw_dialog(d);
    } else if event == EVENT_FREE {
        if ld(d + D_FIELD) != 0 {
            gui_toolkit_fn_03cd04(ld(d + D_FIELD));
        }
        for i in 0..DIALOG_BUTTON_SLOTS {
            if ld(d + D_BUTTONS + 4 * i) != 0 {
                gui_toolkit_fn_03cd04(ld(d + D_BUTTONS + 4 * i));
            }
        }
        free_window(d);
    }
}

fn dialog_style(d: u32) -> u32 {
    if ld(d + D_FLAGS) & DF_SMALL_TEXT != 0 { 2 } else { 3 }
}

/// The font record of `style`.
fn font_record(style: u32) -> u32 {
    ld(*CONSOLE_DISPLAY.get() + DEVICE_FONTS) + style * FONT_RECORD
}

fn draw_dialog(d: u32) {
    let (x0, y0, x1, y1) = rect(d);
    let _ = y0;
    let mut s = Screen;
    gui_toolkit_fn_03c818(d);
    let kind = ld(d + D_KIND);
    let colour = KIND_COLOURS[kind as usize];
    s.colour(colour);
    s.fill(x0 + 0xf, y1 - 0xf, x0 + 0x2e, y1 - 0x2e);
    frames::ring_box(&mut s, x0 + 0xc, y1 - 0x31, x0 + 0x31, y1 - 0xc, colour + 1);
    let icon = KIND_ICONS + kind * 8;
    let size = assets::word(icon + 4);
    let (w, h) = ((size >> 16) as i16 as i32, size as i16 as i32);
    s.colour(0);
    s.move_to(((0x20 - w) >> 1) + x0 + 0xf, ((0x20 - h) >> 1) + y1 - 0x2e);
    plain_blit(&mut s, assets::at(assets::word(icon)) as usize, w, h);
    if ld(d + D_FIELD) != 0 {
        gui_toolkit_fn_03d464(ld(d + D_FIELD));
    }
    for i in 0..DIALOG_BUTTON_SLOTS {
        if ld(d + D_BUTTONS + 4 * i) != 0 {
            gui_toolkit_fn_03d464(ld(d + D_BUTTONS + 4 * i));
        }
    }
    let style = dialog_style(d);
    let record = font_record(style);
    frames::ring_box(&mut s, x0 + 0x36, (y1 - ldi(d + D_TEXT_HEIGHT)) - 0x2f, x1 - 0xc, y1 - 0xc, 0);
    s.colour(0);
    let y = (y1 - i32::from(ldh(record + 8))) + i32::from(ldh(record + 10)) - 0x1d;
    draw_lines(ld(d + D_TEXT), x0 + 0x48, y, ldi(d + D_CENTRE), style);
}

/// 0x8103bc94: the left edge of button slot `n`: from the right edge, less each slot up to `n`
/// (a free slot counts as a standard button) and the gaps.
pub fn gui_toolkit_fn_03bc94(d: u32, n: u32) -> u32 {
    let n = n as i32;
    let mut x = ldi(d + W_X1) - 0xc;
    for j in 0..=n {
        let slot = ld(d + D_BUTTONS + 4 * j as u32);
        let width = if slot != 0 { ldi(slot + W_X1) - ldi(slot + W_X0) } else { BUTTON_WIDTH };
        x -= width;
    }
    (x - n * BUTTON_GAP) as u32
}

/// 0x8103bd9c: a dialog button's callback: note the press and which button it was.
pub extern "C" fn dialog_button_pressed(b: u32, d: u32) {
    st(d + D_FLAGS, ld(d + D_FLAGS) | DF_PRESSED);
    for i in 0..DIALOG_BUTTON_SLOTS {
        if b == ld(d + D_BUTTONS + 4 * i) {
            st(d + D_RESULT, i);
            return;
        }
    }
}

/// 0x8103bde0: add a button with caption number `kind` to the dialog's first free slot; the
/// first one makes room for the button row. 0 when all three slots are taken.
pub fn gui_toolkit_fn_03bde0(d: u32, kind: u32) -> u32 {
    for i in 0..DIALOG_BUTTON_SLOTS {
        if ld(d + D_BUTTONS + 4 * i) == 0 {
            if ld(d + D_FLAGS) & DF_HAS_BUTTONS == 0 {
                st(d + D_FLAGS, ld(d + D_FLAGS) | DF_HAS_BUTTONS);
                st(d + W_Y0, (ldi(d + W_Y0) - 0x14) as u32);
                st(d + W_Y1, (ldi(d + W_Y1) + 0x14) as u32);
            }
            let x = gui_toolkit_fn_03bc94(d, i);
            let b = gui_toolkit_fn_03d580(x, (ldi(d + W_Y0) + 0xc) as u32, BUTTON_WIDTH as u32, BUTTON_HEIGHT as u32);
            st(d + D_BUTTONS + 4 * i, b);
            st(b + W_PARENT, d);
            gui_toolkit_fn_03d61c(b, CAPTIONS[kind as usize].as_ptr() as usize as u32);
            gui_toolkit_fn_03d78c(b, address(dialog_button_pressed), d);
            return b;
        }
    }
    0
}

/// 0x8103c500: grow the dialog by `dx` and `dy`, half each way, and put its buttons back.
pub fn gui_toolkit_fn_03c500(d: u32, dx: u32, dy: u32) -> u32 {
    let (dx, dy) = (dx as i32, dy as i32);
    st(d + W_X0, (ldi(d + W_X0) - dx / 2) as u32);
    st(d + W_X1, (ldi(d + W_X1) + dx / 2 + dx % 2) as u32);
    st(d + W_Y0, (ldi(d + W_Y0) - dy / 2) as u32);
    st(d + W_Y1, (ldi(d + W_Y1) + dy / 2 + dy % 2) as u32);
    for i in 0..DIALOG_BUTTON_SLOTS {
        let b = ld(d + D_BUTTONS + 4 * i);
        if b != 0 {
            let x = gui_toolkit_fn_03bc94(d, i);
            gui_toolkit_fn_03ce0c(b, x, (ldi(d + W_Y0) + 0xc) as u32);
        }
    }
    0
}

/// 0x8103c5fc: give the dialog a one-line text field, `dx` wider.
pub fn gui_toolkit_fn_03c5fc(d: u32, dx: u32, flags: u32) -> u32 {
    gui_toolkit_fn_03c500(d, dx.wrapping_add(0xf), 0);
    let small = ld(d + D_FLAGS) & DF_SMALL_TEXT != 0;
    let (style, adjust) = if small { (2, 1) } else { (3, -1) };
    let height = i32::from(ldh(font_record(style) + 8));
    let field = super::field::gui_toolkit_fn_04110c(
        ((ldi(d + W_X1) - dx as i32) - 0x1d) as u32,
        ((ldi(d + W_Y1) - height) - 0x27 + adjust) as u32,
        dx,
        flags,
    );
    st(d + D_FIELD, field);
    st(field + W_PARENT, d);
    ld(d + D_FIELD)
}

/// 0x8103b954: run a dialog until a button is pressed or Esc is typed, then take it down and
/// return the number of the button (0 for a key that is not Esc).
pub fn gui_toolkit_fn_03b954(d: u32) -> u32 {
    gui_toolkit_fn_03d464(d);
    if ld(d + D_FLAGS) & DF_HAS_BUTTONS == 0 {
        loop {
            crate::arcs_io::GetReadStatus(0);
        }
    }
    let result;
    if ld(d + D_FLAGS) & DF_PRESSED != 0 {
        result = ld(d + D_RESULT);
    } else {
        loop {
            if crate::arcs_io::GetReadStatus(0) == 0 {
                let c = crate::libc_stdio::getchar_console();
                if c == ESCAPE {
                    result = ld(d + D_RESULT);
                    break;
                }
                if ld(d + D_FIELD) == 0 || super::field::gui_toolkit_fn_041568(ld(d + D_FIELD), c as u32) != 0 {
                    st(d + D_RESULT, 0);
                    result = ld(d + D_RESULT);
                    break;
                }
            }
            if ld(d + D_FLAGS) & DF_PRESSED != 0 {
                result = ld(d + D_RESULT);
                break;
            }
        }
    }
    gui_toolkit_fn_03cd04(d);
    result
}

/// 0x8103b780: put a message up and return the dialog (graphical console), or print it and
/// answer at once from a key (text console). `buttons` lists button captions (below 1000), 1000
/// to make the last one the default and 0x3e9 to name Esc's answer, ended by a negative entry.
pub fn gui_toolkit_fn_03b780(text: u32, buttons: u32, kind: u32, flags: u32) -> u32 {
    crate::arcs_io::device_ioctl(0, NO_WAIT_IOCTL, 0);
    let graphical = (flags & DF_TEXT_MODE_OK != 0 && crate::menu_loop::graphical_menu_enabled()) || crate::console_open::console_is_display();
    if !graphical {
        let mut esc_answer = 0u32;
        if flags & 1 == 0 {
            crate::libc_stdio::set_center_mode_off();
        } else {
            crate::libc_stdio::set_center_mode_on();
        }
        let mut count = 0u32;
        if buttons != 0 {
            let mut p = buttons;
            let mut entry = ldi(p);
            while entry >= 0 {
                p += 4;
                if entry == LIST_ESC_ANSWER {
                    esc_answer = count.wrapping_sub(1);
                } else if entry < LIST_WIDE_DEFAULT {
                    count += 1;
                }
                entry = ldi(p);
            }
        }
        unsafe { crate::libc_stdio::printf_with_newline_handling(text as usize as *const u8) };
        if buttons == 0 {
            loop {}
        }
        let c = crate::libc_stdio::getchar_console();
        return if c == ESCAPE { esc_answer } else { 0 };
    }
    let d = gui_toolkit_fn_03bec8(text as usize as *const u8, kind, flags);
    let mut last = 0;
    let mut made = 0u32;
    if buttons != 0 {
        let mut p = buttons;
        let mut entry = ldi(p);
        while entry >= 0 {
            if entry == LIST_WIDE_DEFAULT {
                gui_toolkit_fn_03d68c(last, 1);
            } else if entry == LIST_ESC_ANSWER {
                st(d + D_RESULT, made.wrapping_sub(1));
            } else {
                last = gui_toolkit_fn_03bde0(d, entry as u32);
                made += 1;
            }
            p += 4;
            entry = ldi(p);
        }
    }
    d
}

/// 0x8103ba24: a message over `parent`, then wait for the answer.
pub fn gui_toolkit_fn_03ba24(text: u32, parent: u32, buttons: u32, kind: u32, flags: u32) -> u32 {
    let d = gui_toolkit_fn_03b780(text, buttons, kind, flags);
    if (d as i32) < 0 || d > 5 {
        if parent != 0 {
            gui_toolkit_fn_03cec4(d, parent);
            gui_toolkit_fn_03ce0c(d, ld(d + W_X0), (ldi(parent + W_Y1) - ldi(d + W_Y1) + ldi(d + W_Y0)) as u32);
        }
        return if d != 0 { gui_toolkit_fn_03b954(d) } else { 0 };
    }
    d
}

/// 0x8103bac8: a message with no parent.
pub fn gui_toolkit_fn_03bac8(text: u32, buttons: u32, kind: u32, flags: u32) -> u32 {
    gui_toolkit_fn_03ba24(text, 0, buttons, kind, flags)
}

/// 0x8103bb04: a prompt with a text field over `parent`: `initial` is put in the field, which
/// edits `buffer` of `size` bytes. Returns the answer (0 for Accept).
pub fn gui_toolkit_fn_03bb04(text: u32, parent: u32, initial: u32, buffer: u32, size: u32) -> u32 {
    let d = gui_toolkit_fn_03b780(text, ACCEPT_CANCEL.as_ptr() as usize as u32, 2, 0);
    if parent != 0 {
        gui_toolkit_fn_03cec4(d, parent);
        gui_toolkit_fn_03ce0c(d, ld(d + W_X0), (ldi(parent + W_Y1) - ldi(d + W_Y1) + ldi(d + W_Y0)) as u32);
    }
    let extra = ((ldi(parent + W_X1) - ldi(parent + W_X0)) - ldi(d + W_X1)) + ldi(d + W_X0) - 0xf;
    let field = gui_toolkit_fn_03c5fc(d, extra as u32, 0);
    super::field::gui_toolkit_fn_0411c4(field, buffer, size & 0xff);
    if initial != 0 {
        super::field::gui_toolkit_fn_0411e8(field, initial);
    }
    let answer = gui_toolkit_fn_03b954(d);
    gui_toolkit_fn_03cd04(d);
    answer
}
