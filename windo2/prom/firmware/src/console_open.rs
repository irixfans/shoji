//! Choosing and opening the console: ConsoleIn and ConsoleOut from the console variable, the
//! open with one retry on the default console and one on the serial port, and the walk that starts
//! each component's driver.

#![allow(unused_unsafe)]
#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::rt::Global;

/// Bumped by `start_all_drivers` and copied into each request it builds.
static START_GENERATION: Global<u32> = Global::new(0);
/// Non-zero once a display driver is installed (written by the display driver's open).
pub static DISPLAY_DRIVER_PRESENT: Global<u32> = Global::new(0);
/// The toolkit's current display record, or null (written by the toolkit's set-display routine).
pub static CONSOLE_DISPLAY: Global<u32> = Global::new(0);

/// The component type byte's offset in the display record, and the value of a display console.
const DISPLAY_TYPE_OFFSET: u32 = 0x58;
const DISPLAY_TYPE_CONSOLE: u8 = 3;

/// The component's driver entry (+0x30), its flags (+8, bit 0 = failed) and the request's fields.
const COMPONENT_FLAGS_OFFSET: u32 = 8;
const COMPONENT_DRIVER_OFFSET: u32 = 0x30;
const COMPONENT_FAILED: u32 = 1;
const REQUEST_OP_OFFSET: u32 = 0;
const REQUEST_GENERATION_OFFSET: u32 = 0x10;

// 0x8104c794 .. 0x8104c850
const CONSOLE_IN_VAR: &[u8] = b"ConsoleIn\0";
const CONSOLE_OUT_VAR: &[u8] = b"ConsoleOut\0";
const CONSOLE_VAR: &[u8] = b"console\0";
const NO_AUTOLOAD_VAR: &[u8] = b"NoAutoLoad\0";
const INPUT_WORD: &[u8] = b"input\0";
const OUTPUT_WORD: &[u8] = b"output\0";
const CANNOT_OPEN: &[u8] = b"Cannot open %s for %s\n\0";
const CABLE_CHECK: &[u8] = b"Cannot connect to keyboard -- check the cable.\n\0";
const OPEN_FAILED: &[u8] = b"CONSOLE OPEN FAILED.\0";
const SERIAL_CHOICE: &[u8] = b"d\0";
const NO_CONSOLE: &[u8] = b"Cannot open any console!\0";
const DEFAULT_CONSOLE: &[u8] = b"g\0";

/// The error `Open` returns for a keyboard that is not connected.
const OPEN_ERROR_NO_KEYBOARD: u32 = 13;
const MODE_READ: u32 = 0;
const MODE_WRITE: u32 = 1;
const FD_CONSOLE_IN: u32 = 0;
const FD_CONSOLE_OUT: u32 = 1;

/// Whether the display console is the current one: its component record says type 3.
pub fn console_is_display() -> bool {
    let display = *CONSOLE_DISPLAY.get();
    display != 0 && unsafe { *((display + DISPLAY_TYPE_OFFSET) as usize as *const u8) } == DISPLAY_TYPE_CONSOLE
}

/// Whether the console is the display: descriptor 1 says so once open, before that the console
/// variable starts with g and a display driver exists.
#[cfg(target_arch = "mips")]
pub fn console_is_serial_query() -> bool {
    if *crate::libc_stdio::STDIO_DESCRIPTORS_OPEN.get() != 0 {
        return crate::arcs_io::console_query_ioctl(FD_CONSOLE_OUT) != 0;
    }
    let console = crate::env_core::getenv(CONSOLE_VAR.as_ptr());
    if *DISPLAY_DRIVER_PRESENT.get() == 0 || console.is_null() {
        return false;
    }
    let c = unsafe { *console };
    c == b'g' || c == b'G'
}

/// Set ConsoleOut and ConsoleIn in the environment's string table (not saved): video() and
/// keyboard() when a display driver exists and the console is not d, otherwise serial(0).
#[cfg(target_arch = "mips")]
pub fn select_console(name: u32) {
    use crate::config_ip32::{console_name_keyboard, console_name_serial0, console_name_video};
    let table = crate::env_core::ENV_TABLE.as_ptr().cast::<u8>();
    let mut console = name as usize as *const u8;
    if console.is_null() {
        console = crate::env_core::getenv(CONSOLE_VAR.as_ptr());
    }
    if console.is_null() {
        crate::string_table::strtab_set(CONSOLE_VAR.as_ptr(), DEFAULT_CONSOLE.as_ptr(), table);
        console = core::ptr::null();
    }
    let (out, input) = if !display_install_present() || (!console.is_null() && unsafe { *console } == b'd') {
        let serial = console_name_serial0();
        (serial, serial)
    } else {
        (console_name_video(), console_name_keyboard())
    };
    crate::string_table::strtab_set(CONSOLE_OUT_VAR.as_ptr(), out, table);
    crate::string_table::strtab_set(CONSOLE_IN_VAR.as_ptr(), input, table);
}

/// Whether any install record carries a display driver: the first record with a probe.
#[cfg(target_arch = "mips")]
fn display_install_present() -> bool {
    crate::config_tree_core::install_records().iter().any(|r| r.probe.is_some())
}

/// Close descriptors 0 and 1 and open ConsoleIn then ConsoleOut, one retry with the console variable
/// reselected, one retry on the serial port, then give up.
#[cfg(target_arch = "mips")]
pub fn open_console() {
    use crate::arcs_io::{Close, Open};
    use crate::env_core::getenv;
    let mut stage = 0u32;
    loop {
        Close(FD_CONSOLE_IN);
        Close(FD_CONSOLE_OUT);
        let input = getenv(CONSOLE_IN_VAR.as_ptr());
        let output = getenv(CONSOLE_OUT_VAR.as_ptr());
        if !input.is_null() && !output.is_null() {
            let mut fd = 0u32;
            let err = Open(input, MODE_READ, &mut fd);
            if err == 0 && fd == FD_CONSOLE_IN {
                let err = Open(output, MODE_WRITE, &mut fd);
                if err == 0 && fd == FD_CONSOLE_OUT {
                    *crate::libc_stdio::STDIO_DESCRIPTORS_OPEN.get() = 1;
                    return;
                }
                unsafe { crate::libc_stdio::printf_console(CANNOT_OPEN.as_ptr(), output, OUTPUT_WORD.as_ptr()) };
            } else {
                if err == OPEN_ERROR_NO_KEYBOARD {
                    unsafe { crate::libc_stdio::printf_console(CABLE_CHECK.as_ptr()) };
                }
                unsafe { crate::libc_stdio::printf_console(CANNOT_OPEN.as_ptr(), input, INPUT_WORD.as_ptr()) };
            }
        }
        if stage == 0 {
            stage = 1;
            select_console(0);
            continue;
        }
        let console = getenv(CONSOLE_VAR.as_ptr());
        if console.is_null() || unsafe { *console } == b'd' || stage == 2 {
            break;
        }
        stage = 2;
        crate::env_core::setenv_normal(NO_AUTOLOAD_VAR.as_ptr(), OPEN_FAILED.as_ptr());
        select_console(SERIAL_CHOICE.as_ptr() as usize as u32);
    }
    crate::panic_libsc_misc::panic(NO_CONSOLE.as_ptr(), &[]);
}

/// Call each component's driver start (+0x30) with a fresh request, children before the next
/// sibling; a start that fails marks the component failed.
#[cfg(target_arch = "mips")]
pub fn start_component_drivers(first: u32) {
    use crate::arcs_io::{alloc_file_entry, free_file_entry};
    use crate::config_tree_core::{GetChild, GetPeer};
    let mut component = first;
    while component != 0 {
        let start = crate::hw::r32(component + COMPONENT_DRIVER_OFFSET);
        if start != 0 {
            let request = alloc_file_entry();
            if request == 0 {
                return;
            }
            crate::hw::w32(request + REQUEST_OP_OFFSET, 0);
            crate::hw::w32(request + REQUEST_GENERATION_OFFSET, *START_GENERATION.get());
            let start: extern "C" fn(u32, u32) -> u32 = unsafe { core::mem::transmute(start as usize) };
            if start(component, request) != 0 {
                let flags = crate::hw::r32(component + COMPONENT_FLAGS_OFFSET);
                crate::hw::w32(component + COMPONENT_FLAGS_OFFSET, flags | COMPONENT_FAILED);
            }
            free_file_entry(request);
        }
        start_component_drivers(GetChild(component));
        component = GetPeer(component);
    }
}

/// Start every driver in the tree, under a new generation number.
#[cfg(target_arch = "mips")]
pub fn start_all_drivers() {
    *START_GENERATION.get() += 1;
    start_component_drivers(crate::config_tree_core::GetChild(0));
}
