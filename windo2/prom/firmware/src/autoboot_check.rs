//! The autoboot step before the menu: with AutoLoad set it tells the user how to reach
//! maintenance, waits briefly for Esc and otherwise starts the system.

#![allow(unused_unsafe)]
#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

// 0x81052a20, 0x81052a2c, 0x81052a38, 0x81052a6c
const AUTOLOAD_VAR: &[u8] = b"AutoLoad\0";
const NO_AUTOLOAD_VAR: &[u8] = b"NoAutoLoad\0";
const ESC_NOTICE: &[u8] = b"To perform system maintenance instead, press <Esc>\n\0";
const BOOT_FAILED: &[u8] = b"Unable to boot; press any key to continue:\0";

/// Seconds the start-up prompt waits for Esc.
const ESC_WAIT_SECONDS: u32 = 5;
const NEWLINE: u32 = 10;

/// Whether AutoLoad asks for an automatic start: its value begins with y or Y.
pub const fn autoload_requested(first_char: u8) -> bool {
    matches!(first_char, b'y' | b'Y')
}

/// When AutoLoad is yes and NoAutoLoad unset: show the Esc notice, give the user a few seconds, and
/// start the system unless Esc was pressed. Returns at once otherwise.
#[cfg(target_arch = "mips")]
pub fn autoboot_check() {
    use crate::env_core::getenv;
    use crate::libc_stdio::*;
    let autoload = getenv(AUTOLOAD_VAR.as_ptr());
    let first = if autoload.is_null() { 0 } else { unsafe { *autoload } };
    if !getenv(NO_AUTOLOAD_VAR.as_ptr()).is_null() || !autoload_requested(first) {
        return;
    }
    let notice = if !crate::menu_loop::graphical_menu_enabled() {
        terminal_attribute_on();
        set_center_mode_on();
        terminal_hide_cursor();
        ESC_NOTICE.as_ptr()
    } else {
        if !crate::console_open::console_is_display() {
            crate::menu_loop::set_console_menu_mode(1, 0);
        }
        core::ptr::null()
    };
    if crate::boot_start_system::start_system(ESC_WAIT_SECONDS, 0, notice) == 0 {
        return;
    }
    putchar_console(NEWLINE);
    console_mode_switch(crate::arcs_entry_stubs::arcs_enter_interactive_stub as *const () as usize as u32, 1, 1);
    terminal_show_cursor();
    unsafe { printf_with_newline_handling(BOOT_FAILED.as_ptr()) };
    getchar_console();
    putchar_console(NEWLINE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_y_or_capital_y_asks_for_autoboot() {
        assert!(autoload_requested(b'y') && autoload_requested(b'Y'));
        assert!(!autoload_requested(b'n') && !autoload_requested(b'N') && !autoload_requested(0));
    }
}
