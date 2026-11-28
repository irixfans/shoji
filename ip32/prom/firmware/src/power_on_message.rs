//! The "Running power-on diagnostics..." notice: printed centred in the text console, or drawn in a
//! window when the console is a display.

#![allow(unused_unsafe)]
#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::rt::Global;

// 0x8104ae88, 0x8104aea8, 0x8104eeb0, 0x8104eebc, 0x8104eec8
pub const POWERON_TEXT: &[u8] = b"Running power-on diagnostics...\0";
const CONSOLE_VAR: &[u8] = b"console\0";
const DIAGMODE_VAR: &[u8] = b"diagmode\0";
/// Three blank lines, then the text after a 25-character field holding one space: 24 spaces of
/// indent and the space.
const TEXT_FORMAT: &[u8] = b"\n\n\n%25s%s\n\n\0";
const ONE_SPACE: &[u8] = b" \0";

/// The graphical window's handle, 0 until it is drawn.
static WINDOW: Global<u32> = Global::new(0);

/// The window record's words the placement reads: left edge, top and bottom (+0x10, +0x14, +0x1c).
const WINDOW_LEFT: u32 = 0x10;
const WINDOW_TOP: u32 = 0x14;
const WINDOW_BOTTOM: u32 = 0x1c;

/// The window's vertical placement: three quarters of the screen height up, less half the window's height.
pub const fn window_y(screen_height: i32, top: i32, bottom: i32) -> i32 {
    ((screen_height * 3) >> 2) - ((bottom - top) >> 1)
}

/// Print the notice in the text or the graphical form the console variable asks for.
#[cfg(target_arch = "mips")]
pub fn print_poweron_message_by_console() {
    let console = crate::env_core::getenv(CONSOLE_VAR.as_ptr());
    let graphical = !console.is_null() && matches!(unsafe { *console }, b'g' | b'G');
    print_poweron_message(POWERON_TEXT.as_ptr(), u32::from(graphical));
}

/// False when diagmode starts with v; otherwise whether the console is a display.
#[cfg(target_arch = "mips")]
pub fn diag_message_enabled() -> bool {
    let mode = crate::env_core::getenv(DIAGMODE_VAR.as_ptr());
    if mode.is_null() || unsafe { *mode } != b'v' {
        return crate::console_open::console_is_serial_query();
    }
    false
}

/// Print `message` centred in the text console, or when `graphical` is set and diagnostics
/// messages are enabled, draw it in a window.
#[cfg(target_arch = "mips")]
pub fn print_poweron_message(message: *const u8, graphical: u32) {
    use crate::{gfx_console_glue as glue, gui_toolkit as gui};
    if graphical == 0 || !diag_message_enabled() {
        unsafe { crate::libc_stdio::printf_console(TEXT_FORMAT.as_ptr(), ONE_SPACE.as_ptr(), message) };
        return;
    }
    glue::gfx_console_glue_fn_020290();
    let window = gui::gui_toolkit_fn_03bec8(message, 1, 2);
    *WINDOW.get() = window;
    let screen = gui::gui_toolkit_fn_03d4e4() as i32;
    let word = |offset: u32| crate::hw::r32(window + offset);
    let y = window_y(screen, word(WINDOW_TOP) as i32, word(WINDOW_BOTTOM) as i32);
    gui::gui_toolkit_fn_03ce0c(window, word(WINDOW_LEFT), y as u32);
    gui::gui_toolkit_fn_03d464(window);
    gui::gui_toolkit_fn_03cf2c(window);
}

/// Redraw the graphical window when the console is a display and one was drawn.
#[cfg(target_arch = "mips")]
pub fn redraw_poweron_window() {
    if crate::console_open::console_is_display() && *WINDOW.get() != 0 {
        crate::gui_toolkit::gui_toolkit_fn_03cd04(*WINDOW.get());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_sits_three_quarters_down_less_half_its_height() {
        assert_eq!(window_y(1024, 100, 150), 768 - 25);
        assert_eq!(window_y(768, 0, 0), 576);
    }
}
