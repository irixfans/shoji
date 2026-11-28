//! The device record, the screen queries, the background and the welcome screen: the gradient
//! behind everything, the run-length logo, the yellow tagline and the "WELCOME TO" lettering.

use super::device::{OnDevice, Pen, Screen, HANDLE, OPS};
use super::mem::*;
use super::backdrop::*;
use super::text::{draw_text, LABEL_X, LABEL_Y};
use super::widgets::{gui_toolkit_fn_03d148, list_head};
use crate::console_open::CONSOLE_DISPLAY;
use crate::menu_loop::CONSOLE_MENU_MODE;

const SGILOGO_VAR: &[u8] = b"sgilogo\0";
/// "WELCOME TO", the letters set apart by runs of spaces.
const WELCOME: &[u8] = b"W   E   L   C   O   M   E     T   O\0";

/// Device record words: the operation table and handle, the pointer position, the pointer-event
/// hook, the logo (row length, rows and flags, data) and the screen size.
pub const DEVICE_OPS: u32 = 0;
pub const DEVICE_HANDLE: u32 = 4;
pub const DEVICE_POINTER_X: u32 = 0xc;
pub const DEVICE_POINTER_Y: u32 = 0x10;
pub const DEVICE_BUTTONS: u32 = 0x14;
pub const DEVICE_HOOK: u32 = 0x18;
pub const DEVICE_LOGO_WIDTH: u32 = 0x1c;
pub const DEVICE_LOGO_ROWS: u32 = 0x20;
pub const DEVICE_LOGO_DATA: u32 = 0x24;
pub const DEVICE_WIDTH: u32 = 0x28;
pub const DEVICE_HEIGHT: u32 = 0x2c;
pub const DEVICE_FLAGS: u32 = 0x70;

/// Bits of the console menu-mode word the toolkit owns: no logo and the user's request for none.
const NO_LOGO: u32 = 0x10000;
const LOGO_OFF_REQUEST: u32 = 0x20000;
/// Screens shorter than this get no logo.
const MIN_LOGO_HEIGHT: i32 = 700;

/// The private vector's entry that builds the display device record, at the table's +0x20.
use super::regs::SPB_PRIVATE_VECTOR;
const PRIVATE_NEW_DEVICE: u32 = 0x20;

/// Palette entries of the welcome screen.
const COLOUR_TAGLINE: u32 = 0x30;
const COLOUR_LOGO: u32 = 0x31;
const COLOUR_SHADOW: u32 = 0x32;
const WELCOME_STYLE: u32 = 2;

/// 0x8103caa0: use `device` (or the one the private vector builds when 0) as the display: take
/// its operation table and handle, empty the window list and decide whether the logo shows.
pub fn gui_toolkit_fn_03caa0(device: u32) -> u32 {
    if device == 0 {
        let vector = ld(ld(SPB_PRIVATE_VECTOR) + PRIVATE_NEW_DEVICE) as usize;
        let build: extern "C" fn() -> u32 = unsafe { core::mem::transmute(vector) };
        *CONSOLE_DISPLAY.get() = build();
        let d = *CONSOLE_DISPLAY.get();
        if d == 0 {
            return 0;
        }
        st(d + DEVICE_HOOK, crate::gui_toolkit::code_address(gui_toolkit_fn_03d148 as *const ()));
    } else {
        *CONSOLE_DISPLAY.get() = device;
        st(device + DEVICE_HOOK, 0);
    }
    let d = *CONSOLE_DISPLAY.get();
    *OPS.get() = ld(d + DEVICE_OPS);
    *HANDLE.get() = ld(d + DEVICE_HANDLE);
    super::widgets::set_list_next(list_head());
    super::widgets::set_list_prev(list_head());
    *LABEL_X.get() = 0;
    *LABEL_Y.get() = 0;
    let var = crate::env_core::getenv(SGILOGO_VAR.as_ptr());
    let mode = CONSOLE_MENU_MODE.get();
    if var.is_null() || unsafe { *var } == b'n' || *mode & LOGO_OFF_REQUEST != 0 || (gui_toolkit_fn_03d4e4() as i32) < MIN_LOGO_HEIGHT {
        *mode |= NO_LOGO;
    } else {
        *mode &= !NO_LOGO;
    }
    0
}

/// 0x8103cb9c: non-zero when the logo is off.
pub fn gui_toolkit_fn_03cb9c() -> u32 {
    *CONSOLE_MENU_MODE.get() & (NO_LOGO | 1)
}

/// 0x8103cbb4: the user asked for no logo.
pub fn suppress_logo() {
    *CONSOLE_MENU_MODE.get() |= LOGO_OFF_REQUEST;
}

/// 0x8103cbd0: move the pointer to `(x, y)`.
pub fn gui_toolkit_fn_03cbd0(x: u32, y: u32) -> u32 {
    let d = *CONSOLE_DISPLAY.get();
    if d != 0 {
        st(d + DEVICE_POINTER_X, x);
        st(d + DEVICE_POINTER_Y, y);
        super::device::place_cursor(x, y);
    }
    0
}

/// 0x8103d4e4 and 0x8103d4f4: the screen's height and width.
pub fn gui_toolkit_fn_03d4e4() -> u32 {
    ld(*CONSOLE_DISPLAY.get() + DEVICE_HEIGHT)
}
pub fn gui_toolkit_fn_03d4f4() -> u32 {
    ld(*CONSOLE_DISPLAY.get() + DEVICE_WIDTH)
}

/// 0x810461a0: paint the background over a rectangle of the screen.
pub fn gui_toolkit_fn_0461a0(device: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> u32 {
    gradient(&mut OnDevice(device), ldi(device + DEVICE_HEIGHT), x0 as i32, y0 as i32, x1 as i32, y1 as i32);
    0
}

struct Raw(u32);
impl Iterator for Raw {
    type Item = u8;
    fn next(&mut self) -> Option<u8> {
        let b = ld8(self.0);
        self.0 += 1;
        Some(b)
    }
}

/// 0x81048780: draw the logo image at `(x, y)` in the current colour.
pub fn gui_toolkit_fn_048780(data: u32, x: u32, y: u32) -> u32 {
    let d = *CONSOLE_DISPLAY.get();
    rle_rows(&mut Screen, &mut Raw(data), x as i32, y as i32, ldi(d + DEVICE_LOGO_WIDTH), (ld(d + DEVICE_LOGO_ROWS) & LOGO_ROW_MASK) as i32);
    0
}

/// 0x8104887c: the data after the logo's rows (the second image that follows the first).
pub fn gui_toolkit_fn_04887c(data: u32) -> u32 {
    let d = *CONSOLE_DISPLAY.get();
    data + rle_skip(&mut Raw(data), ldi(d + DEVICE_LOGO_WIDTH), (ld(d + DEVICE_LOGO_ROWS) & LOGO_ROW_MASK) as i32)
}

/// 0x810488d8.
pub fn gui_toolkit_fn_0488d8() -> u32 {
    draw_tagline(&mut Screen);
    0
}

/// 0x81048a10: paint the whole screen background and, unless the logo is off, the welcome screen.
pub fn gui_toolkit_fn_048a10() -> u32 {
    let d = *CONSOLE_DISPLAY.get();
    let mut logo = ld(d + DEVICE_LOGO_DATA);
    let rows_word = ld(d + DEVICE_LOGO_ROWS);
    let layout = welcome_layout(ldi(d + DEVICE_LOGO_WIDTH), rows_word, gui_toolkit_fn_03d4f4() as i32);
    if layout.logo_data_skip {
        logo = gui_toolkit_fn_04887c(logo);
    }
    let width = gui_toolkit_fn_03d4f4() as i32;
    let height = gui_toolkit_fn_03d4e4() as i32;
    gradient(&mut Screen, ldi(d + DEVICE_HEIGHT), 0, 0, width - 1, height - 1);
    if *CONSOLE_MENU_MODE.get() & (NO_LOGO | 1) == 0 {
        let mut s = Screen;
        s.colour(COLOUR_SHADOW);
        gui_toolkit_fn_048780(logo, (layout.logo_x + layout.shadow_dy + 10) as u32, (layout.base + layout.base_dy + 0x42) as u32);
        s.move_to(layout.text_x + layout.tag_x, layout.tag_y + 0x32);
        s.colour(COLOUR_TAGLINE);
        draw_tagline(&mut s);
        s.colour(COLOUR_LOGO);
        gui_toolkit_fn_048780(ld(d + DEVICE_LOGO_DATA), layout.logo_x as u32, (layout.base + 0x50) as u32);
        s.move_to(layout.text_x + 5, layout.text_y - 6);
        s.colour(COLOUR_SHADOW);
        draw_text(WELCOME.as_ptr() as usize as u32, WELCOME_STYLE);
        s.move_to(layout.text_x, layout.text_y);
        s.colour(COLOUR_LOGO);
        draw_text(WELCOME.as_ptr() as usize as u32, WELCOME_STYLE);
        #[cfg(feature = "boot-art")]
        if let Some((x, top)) = crate::boot_art::place(layout.text_x, layout.text_y, width, height) {
            crate::boot_art::draw_badge(&mut s, x, top);
        }
    }
    0
}

