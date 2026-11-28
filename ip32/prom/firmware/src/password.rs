//! The PROM password: the `passwd` and `resetpw` commands, the prompt that checks it, and the null
//! device keyword that sits among them in the image.

use crate::arcs_io::{E_COUNT, E_OP, OP_CLOSE, OP_READ};
use crate::console_open::console_is_display;
use crate::env_core::{getenv, setenv_force};
use crate::gui_toolkit::mem::{ld, st};
use crate::libc_stdio::{getchar_console, printf_console, putchar_console, puts_console};
use crate::libc_string_mem::{memset_zero, strcmp, strcpy, strncpy};
use crate::password_regs::*;
use crate::password_scramble::{scramble, STORED_SIZE};
use crate::rt::Global;

// 0x8104ff90 .. 0x81050084 and 0x810500c8, 0x810500cc
const BYPASS_NO_SET: &[u8] = b"Warning: Password bypass jumper on. Cannot set PROM password.\n\0";
const ENTER_NEW: &[u8] = b"Enter new password: \0";
const CONFIRM_NEW: &[u8] = b"Confirm new password: \0";
const KEY_NAME: &[u8] = b"passwd_key\0";
const FAILED_TO_SET: &[u8] = b"Failed to set password.\n\0";
const UNABLE_TO_CLEAR: &[u8] = b"Unable to clear password.\n\0";
const CLEARED: &[u8] = b"Password cleared.\n\0";
const ENTER_PASSWORD: &[u8] = b"Enter password:\0";
const BYPASS_NOT_ENFORCING: &[u8] = b"Warning: Password bypass jumper on.  Not enforcing PROM password.\0";
const BELL_NEWLINE: &[u8] = b"\x07\n\0";
const TWO_NEWLINES: &[u8] = b"\n\n\0";
const EMPTY: &[u8] = b"\0";
/// The password keyword of the null device (0x810500d0): the text after `null`.
const NULL_DEVICE_ARGS: &[u8] = b"()\0";
/// The buttons of the bypass notice: Continue, then the default marker (0x8105b560).
static CONTINUE_BUTTON: [i32; 3] = [0, 1000, -1];

/// The characters a typed password can hold, and the size `read_password` gives its line.
const PASSWORD_TYPED: u32 = 8;
const LINE_SIZE: usize = 0x4f;
const LINE_LIMIT: usize = 0x4e;
const FIELD_BUFFER: u32 = 0x50;
/// Backspace, line feed and carriage return as the console returns them; the field shows a space for each typed one.
const BACKSPACE: i32 = 8;
const LINE_FEED: i32 = 10;
const CARRIAGE_RETURN: i32 = 13;
const SHOWN_CHARACTER: u32 = 0x20;
/// The dialog's kind and flags, its buttons (Accept and Cancel as caption numbers) and the field's width and flags.
const DIALOG_KIND: u32 = 2;
const DIALOG_STYLE: u32 = 2;
const BUTTON_ACCEPT: u32 = 4;
const BUTTON_CANCEL: u32 = 3;
const FIELD_WIDTH: u32 = 0xa0;
const FIELD_FLAGS: u32 = 7;
const NOTICE_KIND: u32 = 3;
const NOTICE_FLAGS: u32 = 1;

/// The password the PROM holds, as scrambled text (empty for none): a copy of `passwd_key` made the
/// first time it is asked for.
pub static PASSWORD_KEY: Global<[u8; 20]> = Global::new([0; 20]);
static PASSWORD_LOADED: Global<u32> = Global::new(0);

/// The password bypass jumper is the bit that also selects the display console.
fn bypass_jumper_on() -> bool {
    crate::gbe_display::console_jumper_selects_display() != 0
}

fn field_key(field: u32, c: u32) {
    crate::gui_toolkit::gui_toolkit_fn_041568(field, c);
}

/// Read a line of at most `size` characters into `out`; a dialog field shows a space per character.
/// A pressed first button in a dialog discards the text.
pub fn read_password(out: *mut u8, size: u32, window: u32, field: u32) {
    let mut field_buffer = [0u8; FIELD_BUFFER as usize];
    let mut line = [0u8; LINE_SIZE];
    if field != 0 {
        crate::gui_toolkit::gui_toolkit_fn_0411c4(field, field_buffer.as_mut_ptr() as usize as u32, FIELD_BUFFER);
    }
    let mut p = 0usize;
    loop {
        if crate::arcs_io::GetReadStatus(0) == 0 {
            let c = getchar_console();
            if c == BACKSPACE {
                if p != 0 {
                    p -= 1;
                    if field != 0 {
                        field_key(field, c as u32);
                    }
                }
                continue;
            }
            if c != LINE_FEED && c != CARRIAGE_RETURN && c != -1 {
                if p != LINE_LIMIT {
                    line[p] = c as u8;
                    p += 1;
                    if field != 0 {
                        field_key(field, SHOWN_CHARACTER);
                    }
                }
                continue;
            }
        } else {
            if window == 0 || ld(window + DIALOG_FLAGS) & DIALOG_PRESSED == 0 {
                continue;
            }
            if ld(window + DIALOG_RESULT) == RESULT_FIRST_BUTTON {
                p = 0;
            }
        }
        break;
    }
    line[p] = 0;
    strncpy(out, line.as_ptr(), size as i32);
    if window == 0 {
        putchar_console(10);
    }
    unsafe { *out.add(size as usize) = 0 };
}

/// `passwd`: ask twice for a new password and store its scrambled form in `passwd_key`.
pub fn passwd_command(_argc: u32, _argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    if bypass_jumper_on() {
        crate::console_raw_output::puts_raw_console(BYPASS_NO_SET.as_ptr());
        return 0;
    }
    let mut typed = [0u8; PASSWORD_TYPED as usize + 4];
    let mut first = [0u8; STORED_SIZE];
    let mut second = [0u8; STORED_SIZE];
    loop {
        unsafe { printf_console(ENTER_NEW.as_ptr()) };
        read_password(typed.as_mut_ptr(), PASSWORD_TYPED, 0, 0);
        if typed[0] == 0 {
            continue;
        }
        scramble(typed.as_ptr(), first.as_mut_ptr());
        unsafe { printf_console(CONFIRM_NEW.as_ptr()) };
        read_password(typed.as_mut_ptr(), PASSWORD_TYPED, 0, 0);
        scramble(typed.as_ptr(), second.as_mut_ptr());
        if strcmp(first.as_ptr(), second.as_ptr()) == 0 {
            break;
        }
    }
    if setenv_force(KEY_NAME.as_ptr(), first.as_ptr()) != 0 {
        crate::console_raw_output::puts_raw_console(FAILED_TO_SET.as_ptr());
    } else {
        strcpy(PASSWORD_KEY.as_ptr().cast(), first.as_ptr());
    }
    0
}

/// `resetpw`: clear the stored password.
pub fn resetpw_command(_argc: u32, _argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    if setenv_force(KEY_NAME.as_ptr(), EMPTY.as_ptr()) != 0 {
        crate::console_raw_output::puts_raw_console(UNABLE_TO_CLEAR.as_ptr());
    } else {
        if PASSWORD_KEY.get()[0] != 0 {
            unsafe { printf_console(CLEARED.as_ptr()) };
        }
        PASSWORD_KEY.get()[0] = 0;
    }
    0
}

/// Ask for the PROM password: 1 to go on (none set, bypass jumper on, or the right one), 0 for a wrong one.
/// The first call copies `passwd_key` and drops a value that does not start with a lower-case letter.
pub fn check_prom_password() -> u32 {
    let mut window = 0u32;
    let mut field = 0u32;
    if *PASSWORD_LOADED.get() == 0 {
        *PASSWORD_LOADED.get() = 1;
        let stored = getenv(KEY_NAME.as_ptr());
        if !stored.is_null() {
            strcpy(PASSWORD_KEY.as_ptr().cast(), stored);
        }
        let first = PASSWORD_KEY.get()[0];
        if first < b'a' || first >= b'{' {
            PASSWORD_KEY.get()[0] = 0;
        }
    }
    if PASSWORD_KEY.get()[0] == 0 {
        return 1;
    }
    if bypass_jumper_on() {
        if console_is_display() {
            crate::crash_hooks::crash_hook_noop();
            let buttons = CONTINUE_BUTTON.as_ptr() as usize as u32;
            crate::gui_toolkit::gui_toolkit_fn_03bac8(BYPASS_NOT_ENFORCING.as_ptr() as usize as u32, buttons, NOTICE_KIND, NOTICE_FLAGS);
            return 1;
        }
        puts_console(BELL_NEWLINE.as_ptr());
        puts_console(BYPASS_NOT_ENFORCING.as_ptr());
        puts_console(TWO_NEWLINES.as_ptr());
        return 1;
    }
    if console_is_display() {
        use crate::gui_toolkit::*;
        window = gui_toolkit_fn_03bec8(ENTER_PASSWORD.as_ptr(), DIALOG_KIND, DIALOG_STYLE);
        let accept = gui_toolkit_fn_03bde0(window, BUTTON_ACCEPT);
        gui_toolkit_fn_03d68c(accept, 1);
        gui_toolkit_fn_03bde0(window, BUTTON_CANCEL);
        field = gui_toolkit_fn_03c5fc(window, FIELD_WIDTH, FIELD_FLAGS);
        gui_toolkit_fn_03d464(window);
        gui_toolkit_fn_03d464(field);
        gui_toolkit_fn_03cf2c(window);
    } else {
        unsafe { printf_console(ENTER_PASSWORD.as_ptr()) };
    }
    let mut typed = [0u8; PASSWORD_TYPED as usize + 4];
    let mut scrambled = [0u8; STORED_SIZE];
    read_password(typed.as_mut_ptr(), PASSWORD_TYPED, window, field);
    scramble(typed.as_ptr(), scrambled.as_mut_ptr());
    if console_is_display() {
        crate::gui_toolkit::gui_toolkit_fn_03cd04(field);
        crate::gui_toolkit::gui_toolkit_fn_03cd04(window);
    }
    u32::from(strcmp(scrambled.as_ptr(), PASSWORD_KEY.as_ptr().cast()) == 0)
}

/// Component class and type, flags and version words of the null device's component record.
const NULL_CLASS: u32 = 6;
const NULL_TYPE: u32 = 0x28;
const NULL_FLAGS: u32 = 0x60;
const NULL_VERSION: u16 = 1;
const NULL_REVISION: u16 = 0xa;
const NULL_COMPONENT_SIZE: u32 = 0x38;
const NULL_DRIVER_OFFSET: u32 = 0x30;
/// ARCS error codes: no such device, and out of memory.
const ENODEV: u32 = 7;
const ENOMEM: u32 = 0x10;

/// The `null(` keyword: `null()` makes a null device component; other text is error 7, no memory 0x10.
///
/// # Safety
/// `component` must point at a writable word and `rest` at a NUL-terminated string.
pub unsafe extern "C" fn null_device_keyword(component: *mut u32, _entry: u32, rest: u32) -> u32 {
    if strcmp(rest as usize as *const u8, NULL_DEVICE_ARGS.as_ptr()) != 0 {
        return ENODEV;
    }
    let node = crate::malloc_heap::malloc(NULL_COMPONENT_SIZE);
    if node.is_null() {
        return ENOMEM;
    }
    memset_zero(node, NULL_COMPONENT_SIZE as i32);
    let n = node as usize as u32;
    st(n + NULL_DRIVER_OFFSET, null_device_driver as *const () as usize as u32);
    st(n, NULL_CLASS);
    st(n + 4, NULL_TYPE);
    st(n + 8, NULL_FLAGS);
    crate::gui_toolkit::mem::st16(n + 0xc, NULL_VERSION);
    crate::gui_toolkit::mem::st16(n + 0xe, NULL_REVISION);
    unsafe { *component = n };
    0
}

/// The null device's driver: reads return no bytes, close frees the component, the rest succeed.
pub extern "C" fn null_device_driver(component: u32, entry: u32) -> u32 {
    match ld(entry + E_OP) {
        OP_READ => st(entry + E_COUNT, 0),
        OP_CLOSE => crate::malloc_heap::free(component as usize as *mut u8),
        _ => {}
    }
    0
}

/// The module map's names for the routines above.
pub use crate::password_scramble::not_a_stored_password as unlisted_code_025a4c;
pub use crate::password_scramble::scramble as password_fn_025cf8;
pub use null_device_driver as password_fn_026060;
pub use null_device_keyword as password_fn_0260a8;
pub use read_password as password_fn_025edc;
