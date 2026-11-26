//! Start System, boot, single and go: load and run the operating system named by the boot
//! variables, trying each "partition/file" candidate in turn, and say why a load failed.

#![allow(unused_unsafe)]
#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::boot_start_system_parse::{
    go_arguments, list_variables, load_failure, load_top, loader_call, next_candidate, partition_text, scan_boot_args, start_failure, BootOptions, Candidates,
    LoadFailure, LoaderCall, ScanEnd, INVALID_BOOTFILE, LIST_SIZE, NOT_A_VALID_FILE, UNABLE_TO_LOAD_BOOTFILE, UNKNOWN_OPTION,
};
use crate::rt::Global;

// 0x81053820, 0x81053e20, 0x81053844, 0x8105385c, 0x81053860, 0x81053864, 0x81053874, 0x81053884, 0x81053898
const START_MESSAGE: &[u8] = b"\n\nStarting up the system...\n\n\0";
const SINGLE_USER_MESSAGE: &[u8] = b"\n\nStarting up the system in single user mode...\n\n\0";
const STOP_BUTTON: &[u8] = b"Stop for Maintenance\0";
const ENTER_KEYS: &[u8] = b"\r\n\0";
const ESCAPE_KEY: &[u8] = b"\x1b\0";
const LOADING: &[u8] = b"Loading %s: \0";
const OS_LOAD_OPTIONS: &[u8] = b"OSLoadOptions\0";
const OS_LOAD_OPTIONS_AUTO: &[u8] = b"OSLoadOptions=auto\0";
const KERNNAME: &[u8] = b"kernname\0";
// 0x81053930, 0x81053e54, 0x81053e60, 0x81053e64
const PERCENT_S: &[u8] = b"%s\0";
const INITSTATE: &[u8] = b"initstate\0";
const SINGLE_USER: &[u8] = b"s\0";
const PRESS_ANY_KEY: &[u8] = b"Unable to boot; press any key to continue: \0";
// 0x81053ed0
const EMPTY: &[u8] = b"\0";
// 0x81053ef0, 0x81053f14, 0x81053f2c
const PRECEDE_OPTION: &[u8] = b"precede option with extra '-' to\n\0";
const PASS_TO_PROGRAM: &[u8] = b"pass to booted program\n\0";
const NO_BOOT_INFORMATION: &[u8] = b"No valid boot information found in environment.\n\0";
// 0x81053f6c
const UNABLE_TO_LOAD: &[u8] = b"Unable to load %s: \0";

/// The device control request that sets the console's break characters, and the one that sets the
/// no-wait flag; the break characters are ^C and Esc.
const IOCTL_BREAK_CHARACTERS: u32 = 0x740a;
const IOCTL_740B: u32 = 0x740b;
static BREAK_CHARACTERS: [u8; 4] = [0x03, 0x1b, 0, 0];
/// The signal ^C and Esc raise.
const SIGNAL_INTERRUPT: i32 = 2;
/// `start_system`'s answers: 0 for started or interrupted, else why not.
const START_NO_MEMORY: u32 = 0x10;
const START_TRIED: u32 = 7;
const START_NOTHING_TO_TRY: u32 = 8;
/// The no-memory answer of `boot -n` when the memory table has no entry.
const NO_MEMORY: u32 = 0x10;

/// A string table: 47 entry slots, a pool, its next free byte and the entry count (word 0x11b).
pub const STRTAB_WORDS: usize = 0x11c;
pub const STRTAB_COUNT_WORD: usize = 0x11b;
/// A GUI dialog's button kind and the dialog's own kind and flags used by the start message.
const DIALOG_KIND: u32 = 1;
const DIALOG_FLAGS: u32 = 2;
const BUTTON_KIND_STOP: u32 = 2;
const BUTTON_ARGUMENT: u32 = 1;
const MEMORY_RECORD_BASE: u32 = 4;
const MEMORY_RECORD_PAGES: u32 = 8;

/// `boot`'s entry point word (`go` with no address starts here) and the boot file name `boot -f` sets.
pub static BOOT_ENTRY: Global<u32> = Global::new(0);
pub static BOOT_FILE: Global<u32> = Global::new(0);
#[unsafe(link_section = ".bss.late")]
static CANDIDATES: Global<Candidates> = Global::new(Candidates::new());
#[unsafe(link_section = ".bss.late")]
static PARTITION_LIST: Global<[u8; LIST_SIZE]> = Global::new([0; LIST_SIZE]);

/// The five loader entries `boot`, `go` and Start System use, as the ARCS loader gives them.
#[cfg(target_arch = "mips")]
mod loader {
    use crate::arcs_loader as stock;
    pub fn load(path: u32, top: u32, entry: u32, low: u32) -> u32 {
        stock::arcs_loader_fn_014858(path, top, entry, low)
    }
    pub fn load_to_top(path: u32, entry: u32) -> u32 {
        stock::arcs_loader_fn_014928(path, entry)
    }
    pub fn invoke(entry: u32, stack: u32, argc: u32, argv: u32, envp: u32) -> u32 {
        stock::arcs_loader_fn_01499c(entry, stack, argc, argv, envp)
    }
    pub fn execute(path: u32, argc: u32, argv: u32, envp: u32) -> u32 {
        stock::warning(path, argc, argv, envp)
    }
    pub fn execute_at_own_address(path: u32, argc: u32, argv: u32, envp: u32) -> u32 {
        stock::arcs_loader_fn_014db8(path, argc, argv, envp)
    }
}

#[cfg(target_arch = "mips")]
fn new_strtab() -> [u32; STRTAB_WORDS] {
    [0; STRTAB_WORDS]
}

/// Print `fmt` with `args` through the console, or when `level` is 0 panic with the text: the
/// error report the drivers call. `a` is the first argument and the rest read as zero.
#[cfg(target_arch = "mips")]
pub fn boot_start_system_fn_045d80(level: u32, fmt: *const u8, a: u32) -> u32 {
    let args = [a, 0, 0, 0];
    if level == 0 {
        let mut text = [0u8; 0x108];
        crate::libc_stdio::vsprintf_like(text.as_mut_ptr(), fmt, args.as_ptr());
        crate::panic_libsc_misc::panic(PERCENT_S.as_ptr(), &[text.as_ptr() as usize as u32]);
    }
    crate::libc_stdio::printf_console_buffered(fmt, args.as_ptr()) as u32
}

/// Start the system. `wait` seconds are given for Esc (0: no wait); `message` is the text shown
/// (the default start message when null) and `notice` an extra line for the text console. Returns 0
/// when the system started (or Esc was pressed), else the reason it did not.
#[cfg(target_arch = "mips")]
pub fn start_system(wait: u32, message: u32, notice: *const u8) -> u32 {
    use crate::gui_toolkit as gui;
    use crate::libc_stdio::*;
    let mut window: u32 = 0;
    let window_cell = &mut window as *mut u32;
    let graphical = crate::console_open::console_is_display();
    let mut tried = 0u32;
    let text = if message != 0 { message as usize as *const u8 } else { START_MESSAGE.as_ptr() };
    crate::arcs_io::device_ioctl(0, IOCTL_740B, 0);
    let saved_break = crate::arcs_io::device_ioctl(0, IOCTL_BREAK_CHARACTERS, BREAK_CHARACTERS.as_ptr() as usize as u32);
    let handler = jump_to_saved_context as *const () as usize as u32;
    let saved_handler = crate::signals::signal_set_handler(SIGNAL_INTERRUPT, handler);
    let result = 'start: {
        if crate::libc_setjmp::setjmp(SAVED_CONTEXT.as_ptr().cast()) != 0 {
            break 'start 0;
        }
        if graphical {
            let w = gui::gui_toolkit_fn_03bec8(text, DIALOG_KIND, DIALOG_FLAGS);
            unsafe { window_cell.write_volatile(w) };
            let below = (gui::gui_toolkit_fn_03d4e4() as i32).wrapping_mul(3) >> 2;
            let half = ((crate::gui_toolkit::mem::ld(w + gui::W_Y1) as i32).wrapping_sub(crate::gui_toolkit::mem::ld(w + gui::W_Y0) as i32)) >> 1;
            gui::gui_toolkit_fn_03ce0c(w, crate::gui_toolkit::mem::ld(w + gui::W_X0), below.wrapping_sub(half) as u32);
            if wait != 0 {
                let button = gui::gui_toolkit_fn_03bde0(w, BUTTON_KIND_STOP);
                gui::gui_toolkit_fn_03d61c(button, STOP_BUTTON.as_ptr() as usize as u32);
                gui::gui_toolkit_fn_03d78c(button, handler, BUTTON_ARGUMENT);
            }
            gui::gui_toolkit_fn_03d464(w);
        } else {
            set_center_mode_on();
            unsafe { printf_with_newline_handling(text) };
        }
        if !notice.is_null() && !graphical {
            unsafe { printf_with_newline_handling(notice) };
        }
        if wait != 0
            && crate::text_prompts_target::wait_for_key(wait, ENTER_KEYS.as_ptr(), ESCAPE_KEY.as_ptr()) == 0
        {
            break 'start 0;
        }
        set_center_mode_off();
        #[cfg(feature = "nt-arc")]
        crate::nt_arc::start();
        let mut candidate = boot_start_system_fn_047570(1);
        let mut table = new_strtab();
        while !candidate.is_null() {
            tried += 1;
            if *crate::env_core::ENV_VERBOSE.get() != 0 {
                unsafe { printf_console(LOADING.as_ptr(), candidate) };
            }
            let strtab = table.as_mut_ptr().cast::<u8>();
            crate::string_table::strtab_init(strtab);
            if crate::string_table::strtab_delete(candidate, strtab) != 0 {
                break 'start START_NO_MEMORY;
            }
            if crate::env_core::getenv(OS_LOAD_OPTIONS.as_ptr()).is_null()
                && crate::string_table::strtab_delete(OS_LOAD_OPTIONS_AUTO.as_ptr(), strtab) != 0
            {
                break 'start START_NO_MEMORY;
            }
            crate::env_core::setenv_normal(KERNNAME.as_ptr(), candidate);
            let env = *crate::env_core::ENV_TABLE_PTR.get() as usize as u32;
            let rc = loader::execute(candidate as usize as u32, table[STRTAB_COUNT_WORD], strtab as usize as u32, env);
            if rc == 0 {
                break 'start 0;
            }
            match start_failure(rc) {
                Some(line) => unsafe {
                    printf_console(line.as_ptr(), candidate);
                },
                None => {
                    crate::libc_errno_strings::libc_errno_strings_fn_0465b0(rc as i32, UNABLE_TO_LOAD_BOOTFILE.as_ptr());
                }
            }
            candidate = boot_start_system_fn_047570(0);
        }
        if tried != 0 { START_TRIED } else { START_NOTHING_TO_TRY }
    };
    crate::arcs_io::device_ioctl(0, IOCTL_BREAK_CHARACTERS, saved_break);
    crate::signals::signal_set_handler(SIGNAL_INTERRUPT, saved_handler);
    let window = unsafe { window_cell.read_volatile() };
    if window != 0 && crate::console_open::console_is_display() {
        gui::gui_toolkit_fn_03cd04(window);
    }
    result
}

/// The single command: boot in single-user mode (initstate=s).
#[cfg(target_arch = "mips")]
pub fn single_command(_argc: u32, _argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    use crate::libc_stdio::*;
    crate::env_core::setenv_normal(INITSTATE.as_ptr(), SINGLE_USER.as_ptr());
    if *crate::env_core::ENV_VERBOSE.get() == 0 && crate::menu_loop::graphical_menu_enabled() {
        crate::menu_loop::set_console_menu_mode(1, 0);
    } else {
        terminal_attribute_on();
        terminal_hide_cursor();
    }
    start_system(0, SINGLE_USER_MESSAGE.as_ptr() as usize as u32, core::ptr::null());
    putchar_console(u32::from(b'\n'));
    console_mode_switch(crate::arcs_entry_stubs::arcs_enter_interactive_stub as *const () as usize as u32, 1, 1);
    terminal_show_cursor();
    unsafe { printf_console(PRESS_ANY_KEY.as_ptr()) };
    getchar_console();
    putchar_console(u32::from(b'\n'));
    crate::arcs_entry_stubs::arcs_enter_interactive_stub();
    0
}

/// The next "partition/file" to try in a static buffer, or null when used up. `first` restarts from
/// SystemPartition and OSLoader on the first start, else OSLoadPartition and OSLoadFileName.
#[cfg(target_arch = "mips")]
pub fn boot_start_system_fn_047570(first: u32) -> *const u8 {
    let first_start = *crate::start::FIRST_START.get() != 0;
    let getenv = |name: &[u8]| crate::env_core::getenv(name.as_ptr());
    match unsafe { next_candidate(CANDIDATES.get(), first != 0, first_start, getenv) } {
        Some(path) => path.as_ptr(),
        None => core::ptr::null(),
    }
}

/// The word splitter behind the candidates: the next word at `*cursor` into `out`, or null.
#[cfg(target_arch = "mips")]
pub fn boot_start_system_fn_047740(cursor: *mut *const u8, out: *mut u8) -> *mut u8 {
    if unsafe { crate::boot_start_system_parse::next_word(&mut *cursor, out) } { out } else { core::ptr::null_mut() }
}

/// The go command: run the program at an address (the last loaded entry when none is given) with
/// the rest of the arguments.
#[cfg(target_arch = "mips")]
pub fn go_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    let mut table = new_strtab();
    let strtab = table.as_mut_ptr().cast::<u8>();
    let parse = |text: *const u8| {
        let mut parsed = 0u32;
        let end = crate::monitor_commands::monitor_commands_fn_046e98(text, &mut parsed);
        if unsafe { *end } == 0 { Some(parsed) } else { None }
    };
    let entry = unsafe {
        go_arguments(
            argc,
            argv.cast(),
            *BOOT_ENTRY.get(),
            *BOOT_FILE.get() as usize as *const u8,
            parse,
            || crate::string_table::strtab_init(strtab),
            |word| crate::string_table::strtab_delete(word, strtab) != 0,
        )
    };
    let entry = match entry {
        Ok(entry) => entry,
        Err(result) => return result,
    };
    crate::arcs_restart_block::build_restart_block();
    let env = *crate::env_core::ENV_TABLE_PTR.get() as usize as u32;
    loader::invoke(entry, 0, table[STRTAB_COUNT_WORD], strtab as usize as u32, env)
}

/// The boot command: boot [-f FILE] [-a] [-n] [ARGS]. `-f` names the file, `-n` loads without
/// starting, `-a` runs what is loaded, an argument starting `--` is passed on without one dash.
#[cfg(target_arch = "mips")]
pub fn boot_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    use crate::libc_stdio::printf_console;
    let argv = argv.cast::<*const u8>();
    let mut opts = BootOptions::default();
    let mut file = boot_start_system_fn_047570(1);
    let mut table = new_strtab();
    let strtab = table.as_mut_ptr().cast::<u8>();
    crate::string_table::strtab_init(strtab);
    let end = if crate::string_table::strtab_delete(EMPTY.as_ptr(), strtab) != 0 {
        ScanEnd::Return(0)
    } else {
        unsafe { scan_boot_args(argc, argv, &mut file, &mut opts, |word| crate::string_table::strtab_delete(word, strtab) != 0) }
    };
    *BOOT_FILE.get() = file as usize as u32;
    match end {
        ScanEnd::Done => {}
        ScanEnd::Return(v) => return v,
        ScanEnd::Unknown(arg) => {
            unsafe {
                printf_console(UNKNOWN_OPTION.as_ptr(), arg);
                printf_console(PRECEDE_OPTION.as_ptr());
                printf_console(PASS_TO_PROGRAM.as_ptr());
            }
            return 1;
        }
    }
    let (run_loaded, no_start, file_given) = (opts.run_loaded, opts.no_start, opts.file_named);
    let file = *BOOT_FILE.get();
    if file == 0 {
        unsafe { printf_console(NO_BOOT_INFORMATION.as_ptr()) };
        return 0;
    }
    if crate::string_table::strtab_delete_by_name(file as usize as *const u8, 0, strtab) != 0 {
        return 0;
    }
    crate::arcs_restart_block::set_restart_flags(1);
    let program = table[0];
    let count = table[STRTAB_COUNT_WORD];
    let strtab_address = strtab as usize as u32;
    let env = *crate::env_core::ENV_TABLE_PTR.get() as usize as u32;
    let rc = match loader_call(run_loaded, no_start) {
        LoaderCall::Entry => loader::load_to_top(program, BOOT_ENTRY.as_ptr() as usize as u32),
        LoaderCall::RunLoaded => loader::execute_at_own_address(program, count, strtab_address, env),
        LoaderCall::LoadOnly => {
            let memory = crate::hinv::hinv_fn_03f830();
            if memory == 0 {
                return NO_MEMORY;
            }
            let base = crate::be::Be::be(unsafe { ((memory as usize + MEMORY_RECORD_BASE as usize) as *const u32).read() });
            let pages = crate::be::Be::be(unsafe { ((memory as usize + MEMORY_RECORD_PAGES as usize) as *const u32).read() });
            // The loader stores a word through the last argument, so it needs a place to put it.
            let mut scratch = 0u32;
            loader::load(program, load_top(base, pages), BOOT_ENTRY.as_ptr() as usize as u32, &mut scratch as *mut u32 as usize as u32)
        }
        LoaderCall::Load => {
            crate::env_core::setenv_normal(KERNNAME.as_ptr(), program as usize as *const u8);
            loader::execute(program, count, strtab_address, env)
        }
    };
    if rc != 0 {
        boot_start_system_fn_047cc0(rc, strtab, *BOOT_FILE.get() as usize as *const u8, u32::from(file_given));
    }
    0
}

/// Say why the load failed: the file's name and the loader's answer. `file` is the boot file
/// word, used when `named` is not set and the answer is "invalid bootfile".
#[cfg(target_arch = "mips")]
pub fn boot_start_system_fn_047cc0(rc: u32, strtab: *const u8, file: *const u8, named: u32) {
    use crate::libc_stdio::printf_console;
    crate::arcs_restart_block::restart_block_helper_c(1);
    let program = unsafe { (strtab as *const *const u8).read() };
    unsafe { printf_console(UNABLE_TO_LOAD.as_ptr(), program) };
    match load_failure(rc, named != 0) {
        LoadFailure::InvalidNamed => unsafe {
            printf_console(NOT_A_VALID_FILE.as_ptr(), program);
        },
        LoadFailure::InvalidBootfile => unsafe {
            printf_console(INVALID_BOOTFILE.as_ptr(), file);
        },
        LoadFailure::Text(line) => unsafe {
            printf_console(line.as_ptr());
        },
        LoadFailure::ErrorNumber => {
            crate::libc_errno_strings::libc_errno_strings_fn_0465b0(rc as i32, core::ptr::null());
        }
    }
}

/// The partition list `ls` shows, or 0 when SystemPartition and OSLoadPartition give nothing.
#[cfg(target_arch = "mips")]
pub fn boot_start_system_fn_048d30() -> u32 {
    let list = PARTITION_LIST.get();
    let system = crate::env_core::getenv(list_variables(true).0.as_ptr());
    let load = crate::env_core::getenv(list_variables(false).0.as_ptr());
    if unsafe { partition_text(list, system, load) } { list.as_ptr() as usize as u32 } else { 0 }
}
