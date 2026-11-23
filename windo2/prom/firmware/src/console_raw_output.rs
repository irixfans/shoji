//! Console output that bypasses the stdio buffer: the panic, assert and serial-error paths write
//! through it. Newline goes out as carriage return then newline.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

#[cfg(target_arch = "mips")]
use crate::print_lock::{PRINT_LOCK, PRINT_LOCK_SAVED, call_with_lock, empty_lock_release, unlock_stub};

const NEWLINE: u8 = b'\n';
const CARRIAGE_RETURN: u32 = 13;

/// Write the NUL-terminated string `s`, taking the print lock around it when there is one.
#[cfg(target_arch = "mips")]
pub fn puts_raw_console(s: *const u8) {
    let lock = *PRINT_LOCK.get();
    if lock != 0 {
        *PRINT_LOCK_SAVED.get() = call_with_lock(lock, empty_lock_release);
    }
    let mut p = s;
    while unsafe { *p } != 0 {
        let c = unsafe { *p };
        p = unsafe { p.add(1) };
        if c == NEWLINE {
            putc_raw_console(CARRIAGE_RETURN);
        }
        putc_raw_console(u32::from(c));
    }
    let lock = *PRINT_LOCK.get();
    if lock != 0 {
        unlock_stub(lock, *PRINT_LOCK_SAVED.get());
    }
}

/// Write one byte: to the display's write entry when the console is a display, else to the
/// serial transmit routine.
#[cfg(target_arch = "mips")]
pub fn putc_raw_console(c: u32) {
    let byte = c as u8;
    if crate::console_open::console_is_serial_query() {
        crate::gfx_crm_driver::gfx_crm_driver_fn_02fd64(&byte, 1);
    } else {
        crate::config_ip32::console_char_out_raw(u32::from(byte));
    }
}
