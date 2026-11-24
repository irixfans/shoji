//! The System Maintenance Menu's six items and the dialogs that ask where the installation tools
//! are (CD-ROM, local tape, remote tape or directory).

#![allow(unused_unsafe)]
#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::string_table::STRING_TABLE_SIZE;
use crate::menu_actions_choices::{
    default_source_key, describe_device as describe, failure_message, list_add, list_len, load_failure, Device, FailureFacts, LoadFailure,
    LIST_WORDS, TEXT_SIZE, TYPE_CD_ROM, TYPE_NETWORK, TYPE_TAPE,
};
use crate::menu_actions_regs::*;
use crate::rt::Global;

// Text, with the stock address of each string above it.
// 0x8104b6bc, 0x8104b6cc, 0x8104b6e4, 0x8104b6ec, 0x8104b710, 0x8104b724, 0x8104b738
const AUTOBOOT_FAILED: &[u8] = b"Autoboot failed\0";
const INSTALL_TITLE: &[u8] = b"Install System Software\0";
const INSTALL_LABEL: &[u8] = b"Install\0";
const INSTALLING: &[u8] = b"\n\nInstalling System Software...\n\n\0";
const INSTALLATION_TOOLS: &[u8] = b"installation tools\0";
const MINI_OPTION: &[u8] = b"OSLoadOptions=mini\0";
const INSTALLATION: &[u8] = b"Installation\0";
// 0x8104b74c, 0x8104b770, 0x8104b79c, 0x8104b7ac, 0x8104b7d4, 0x8104b7e8, 0x8104b824, 0x8104b834, 0x8104b84c
const STARTING_DIAGNOSTICS: &[u8] = b"\n\nStarting diagnostic program...\n\n\0";
const CHECKING_FOR_CD: &[u8] = b"Checking for Distribution CD-ROM on %s.\n\0";
const CD_LOADER: &[u8] = b"part(8)sashARCS\0";
const BOOTING_IDE_FROM_CD: &[u8] = b"Booting IDE from Distribution CD-ROM.\n\n\0";
const CD_IDE: &[u8] = b"part(7)/stand/ide.\0";
const CD_NOT_FOUND: &[u8] = b"\nDistribution CD-ROM not found.  Booting installed IDE.\n\0";
const SYSTEM_PARTITION: &[u8] = b"SystemPartition\0";
const NO_SYSTEM_PARTITION: &[u8] = b"No SystemPartition set\0";
const BAD_SYSTEM_PARTITION: &[u8] = b"SystemPartition is not set correctly\0";
// 0x8104b874, 0x8104b880, 0x8104b88c, 0x8104b890, 0x8104b898, 0x8104b8a4
const DISKLESS: &[u8] = b"diskless\0";
const STAND_IDE_FILE: &[u8] = b"stand/ide\0";
const IDE_FILE: &[u8] = b"ide\0";
const SASH: &[u8] = b"sash\0";
const STAND_IDE: &[u8] = b"stand/ide\0";
const DIAGNOSTICS: &[u8] = b"Diagnostics\0";
// 0x8104b8b0, 0x8104b8e8, 0x8104b8fc
const COMMAND_MONITOR: &[u8] = b"Command Monitor.  Type \"exit\" %sto return to the menu.\n\0";
const OR_CLICK_DONE: &[u8] = b"or click on \"done\" \0";
const EMPTY: &[u8] = b"\0";
// 0x8104b900, 0x8104b910, 0x8104b918, 0x8104b924, 0x8104b948, 0x8104b954
const RECOVERY_TITLE: &[u8] = b"System Recovery\0";
const ACCEPT_LABEL: &[u8] = b"Accept\0";
const TITLE_FORMAT: &[u8] = b"\n\n%s...\n\n\0";
const RECOVERY_TOOLS: &[u8] = b"recovery tools\0";
const INITSTATE_3: &[u8] = b"initstate=3\0";
const RECOVERY: &[u8] = b"Recovery\0";
// 0x8104b9ac, 0x8104b9bc, 0x8104b9c4, 0x8104b9c8, 0x8104b9d0
const KEYBOARD_TITLE: &[u8] = b"Keyboard Layout\0";
const KEYBD: &[u8] = b"keybd\0";
const DEFAULT_LAYOUT: &[u8] = b"US\0";
const APPLY: &[u8] = b"Apply\0";
const CANCEL: &[u8] = b"Cancel\0";
// 0x8104b9e0 to 0x8104ba94: the failure messages; their text is in menu_actions_choices.
const NETINSTHOST: &[u8] = b"netinsthost\0";
const NETINSTFILE: &[u8] = b"netinstfile\0";
// 0x8104ba94, 0x8104baa0, 0x8104baa4, 0x8104bae0
const TAPEDEVICE: &[u8] = b"tapedevice\0";
const UNABLE_TO_CONTINUE: &[u8] = b"\nUnable to continue; press <enter> to return to the menu: \0";
// 0x8104bb0c to 0x8104bbd0: the device descriptions, likewise.
const DEV_TAPE: &[u8] = b"/dev/tape\0";
// 0x8104bbd0 to 0x8104bc0c, 0x8104bc14 to 0x8104bca4
const REMOTE: &[u8] = b"Remote\0";
const TAPE_NAME: &[u8] = b"Tape\0";
const DIRECTORY: &[u8] = b"Directory\0";
const LOCAL: &[u8] = b"Local\0";
const CD_ROM_NAME: &[u8] = b"CD-ROM\0";
const ENTER_IP_ADDRESS: &[u8] = b"Enter your IP address:\0";
const ENTER_HOST: &[u8] = b"Enter the name of the remote host:\0";
const ENTER_TAPE_DEVICE: &[u8] = b"Enter the remote tape device:\0";
const ENTER_DIRECTORY: &[u8] = b"Enter the remote directory:\0";
const NETADDR: &[u8] = b"netaddr\0";
// 0x8104bcb0 to 0x8104bd10, 0x810558c0
const PROMPT_FORMAT: &[u8] = b"%s \0";
const DEFAULT_FORMAT: &[u8] = b"[%s] \0";
const INSERT_MEDIA: &[u8] = b"Insert the installation %s%s\0";
const TAPE_WORD: &[u8] = b"tape\0";
const NOW: &[u8] = b" now.\0";
const THEN_PRESS_ENTER: &[u8] = b", then press <enter>: \0";
const UNSET_ADDRESS: &[u8] = b"192.0.2.1\0";
// 0x8104bd3c, 0x8104bd4c, 0x8104bd58, 0x8104bd74 to 0x8104be90
const SLASH_SA: &[u8] = b"/sa\0";
const SASH_ARCS: &[u8] = b"sashARCS\0";
const SASH_ARCS_PARENS: &[u8] = b"(sashARCS)\0";
const NO_SOURCE: &[u8] = b"\nno source selected.\n\0";
const NOT_AVAILABLE: &[u8] = b"\n%s %s not available.\n\0";
const DEVICE_NOT_AVAILABLE: &[u8] = b"\ndevice '%c' not available\n\0";
const INVALID_INPUT: &[u8] = b"\ninvalid input: '%c'\n\0";
const BLANK_LINES: &[u8] = b"\n\n\0";
const MARK_UNAVAILABLE: &[u8] = b"X\0";
const NUMBER: &[u8] = b"%d\0";
const SELECTED_SOURCE: &[u8] = b")[%s %s]  \0";
const OTHER_SOURCE: &[u8] = b") %s %s  \0";
const NEWLINE: &[u8] = b"\n\0";
const DEVICE_LINE: &[u8] = b"      %c%c) \0";
const LINE: &[u8] = b"%s\n\0";
const ENTER_SOURCE_TYPE: &[u8] = b"\nEnter 1-%c to select source type, \0";
const ONE_DEVICE: &[u8] = b"a\0";
const DEVICE_RANGE: &[u8] = b"a-%c\0";
const TO_SELECT_SOURCE: &[u8] = b" to select the source, \0";
const ESC_OR_ENTER: &[u8] = b"<esc> to quit,\nor <enter> to start: \0";
// 0x8104beb8, 0x8104bed8, 0x8104bf08, 0x8104bf18, 0x8104bf40
const NO_MEMORY_FOR_ARGUMENT: &[u8] = b"No memory for argument %d (%s)\n\0";
const OBTAINING_FROM: &[u8] = b"Obtaining %s from %s:%s\0";
const OBTAINING: &[u8] = b"Obtaining %s\0";
const PRESS_ESC_KEYCAP: &[u8] = b"Press \x01 Esc \x06 to return to the menu.\n\n\0";
const PRESS_ESC: &[u8] = b"Press <Esc> to return to the menu.\n\n\0";

/// The console's break characters (^C and Esc), and the button lists of the dialogs: Continue as
/// the default, and Continue as the default with Cancel answering Esc.
static BREAK_CHARACTERS: [u8; 4] = [0x03, 0x1b, 0, 0];
static CONTINUE_BUTTON: [i32; 3] = [0, 1000, -1];
static CONTINUE_CANCEL_BUTTONS: [i32; 5] = [0, 1000, 3, 0x3e9, -1];
/// The layouts of the keyboard dialog; the last, Custom, cannot be chosen.
static KEYBOARD_LAYOUTS: [&[u8]; 16] = [
    b"BE\0", b"DE\0", b"de_CH\0", b"DK\0", b"ES\0", b"FI\0", b"FR\0", b"fr_CH\0", b"GB\0", b"IT\0", b"JP\0", b"NO\0",
    b"PT\0", b"SE\0", b"US\0", b"Custom\0",
];
const CUSTOM_LAYOUT: u32 = 0xf;

const IOCTL_BREAK_CHARACTERS: u32 = 0x740a;
const SIGNAL_INTERRUPT: i32 = 2;
const SIGNAL_DEFAULT: u32 = 0;
const NODE_TYPE: u32 = 4;
const NODE_KEY: u32 = 0x10;
/// The install sources, numbered 1 to 4 on the dialog: remote tape, remote directory, local CD-ROM, local tape.
const SOURCE_COUNT: usize = 4;
const SOURCE_REMOTE_DIRECTORY: u32 = 1;
const SOURCE_LOCAL_CD_ROM: usize = 2;
const SOURCE_LOCAL_TAPE: usize = 3;
/// What the dialogs leave in `DIALOG_RESULT`: a source's number (1 to 4), the Install or Accept
/// button, the Cancel button; the keyboard dialog's Apply and Cancel.
const RESULT_START: u32 = 0x14;
const RESULT_CANCEL: u32 = 0x15;
const RESULT_APPLY: u32 = 0x32;
const RESULT_KEYBOARD_CANCEL: u32 = 0x33;
/// `text_dialog`'s and the dialog's answer when the user gave up.
const GAVE_UP: u32 = 3;
const NO_MEMORY: u32 = 0x10;
/// The string table of the arguments to the loader: its size in words and the word that holds its entry count.
const STRTAB_WORDS: usize = STRING_TABLE_SIZE / 4;
const STRTAB_COUNT_WORD: usize = STRTAB_WORDS - 1;
const ESCAPE: u32 = 0x1b;
/// The list box (text prompts group): the state word and the child that is drawn with it; an item: its text and its value.
const LIST_STATE: u32 = 0x34;
const LIST_CHILD: u32 = 0x28;
const ITEM_TEXT: u32 = 0x2c;
const ITEM_VALUE: u32 = 0x30;
/// The size of a line typed at a prompt.
const LINE_SIZE: usize = 0x80;
const LIST_BYTES: i32 = 0x6c;
/// The picture of a button in the install dialog is `0x50` square; the dialog's other buttons `0x4b` by `0x1c`.
const PICTURE_SIZE: u32 = 0x50;
const BUTTON_WIDTH: u32 = 0x4b;
const BUTTON_HEIGHT: u32 = 0x1c;

use crate::config_tree_core::{find_component_by_key, find_component_by_type, GetChild, GetParent};
use crate::gui_toolkit::mem::{ld, ld16, st};

/// The source chosen last (0 to 3), the number of devices of the kind each source needs, and what
/// the dialogs leave behind: whether the answer came from a remote source's own text.
static DIALOG_RESULT: Global<u32> = Global::new(0);
static SOURCE_NUMBER: Global<u32> = Global::new(0);
static DEVICE_COUNT: Global<u32> = Global::new(0);
static DEVICE_COUNTS: Global<[u32; SOURCE_COUNT]> = Global::new([0; SOURCE_COUNT]);
static LAST_REMOTE_SOURCE: Global<u32> = Global::new(0);
static NEEDS_SA_SUFFIX: Global<u32> = Global::new(0);
static TAPEDEVICE_ONLY: Global<u32> = Global::new(0);
static DIAGNOSTIC_OPTION: Global<u32> = Global::new(0);
static SAVED_SIGNAL_HANDLER: Global<u32> = Global::new(0);
static SAVED_BREAK_CHARACTERS: Global<u32> = Global::new(0);
static DIALOG_JUMP_BUFFER: Global<[u32; 13]> = Global::new([0; 13]);

/// An install source: its two name words, the node type it needs, the optional routines that ask for
/// the remote address and the media, and its picture.
struct Source {
    name: &'static [u8],
    medium: &'static [u8],
    node_type: u32,
    ask_address: Option<fn(u32, u32) -> u32>,
    ask_media: Option<fn(*const u8, u32, u32) -> u32>,
    picture: u32,
}

static SOURCES: [Source; SOURCE_COUNT] = [
    Source { name: REMOTE, medium: TAPE_NAME, node_type: TYPE_NETWORK, ask_address: Some(ask_remote_source), ask_media: Some(ask_for_media), picture: ICON_REMOTE_TAPE },
    Source { name: REMOTE, medium: DIRECTORY, node_type: TYPE_NETWORK, ask_address: Some(ask_remote_source), ask_media: None, picture: ICON_REMOTE_DIRECTORY },
    Source { name: LOCAL, medium: CD_ROM_NAME, node_type: TYPE_CD_ROM, ask_address: None, ask_media: Some(ask_for_media), picture: ICON_LOCAL_CD_ROM },
    Source { name: LOCAL, medium: TAPE_NAME, node_type: TYPE_TAPE, ask_address: None, ask_media: Some(ask_for_media), picture: ICON_LOCAL_TAPE },
];

fn text(s: &'static [u8]) -> *const u8 {
    s.as_ptr()
}

fn word(p: *const u8) -> u32 {
    p as usize as u32
}

fn pointer(address: u32) -> *const u8 {
    address as usize as *const u8
}

/// The text a C string pointer names; none for a null pointer.
fn c_str<'a>(p: *const u8) -> Option<&'a [u8]> {
    if p.is_null() {
        return None;
    }
    let mut n = 0;
    while unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    Some(unsafe { core::slice::from_raw_parts(p, n) })
}

fn code(f: *const ()) -> u32 {
    f as usize as u32
}

use crate::libc_stdio::*;

// ---- The six menu items ----

/// Start System.
pub fn start_system_item() -> u32 {
    if *crate::env_core::ENV_VERBOSE.get() == 0 && crate::menu_loop::graphical_menu_enabled() {
        crate::menu_loop::set_console_menu_mode(1, 0);
    } else {
        terminal_attribute_on();
        clear_text_screen();
    }
    if crate::boot_start_system::start_system(0, 0, core::ptr::null()) != 0 {
        show_message_and_wait(text(AUTOBOOT_FAILED), 0);
    }
    0
}

/// Install System Software.
pub fn install_item() -> u32 {
    let mut tools = [0u8; TEXT_SIZE];
    if crate::menu_loop::graphical_menu_enabled() {
        if install_dialog(tools.as_mut_ptr(), text(INSTALL_TITLE), text(INSTALL_LABEL)) != 0 {
            return 0;
        }
    } else {
        terminal_attribute_on();
        clear_text_screen();
        set_center_mode_on();
        unsafe { printf_with_newline_handling(text(INSTALLING)) };
        print_escape_hint();
        if text_dialog(tools.as_mut_ptr()) != 0 {
            return 0;
        }
    }
    crate::signals::signal_set_handler(SIGNAL_INTERRUPT, SIGNAL_DEFAULT);
    let rc = load_and_run_tools(tools.as_ptr(), text(INSTALLATION_TOOLS), text(MINI_OPTION), core::ptr::null());
    report_load_failure(rc, tools.as_ptr(), text(INSTALLATION));
    0
}

/// Run Diagnostics.
pub fn diagnostics_item() -> u32 {
    *DIAGNOSTIC_OPTION.get() = 0;
    run_diagnostics()
}

/// Enter Command Monitor: the answer 1 leaves the menu for the monitor.
pub fn monitor_item() -> u32 {
    console_mode_switch(code(crate::arcs_entry_stubs::arcs_enter_interactive_stub as *const ()), 0, 0);
    terminal_attribute_off();
    clear_text_screen();
    let tail = if crate::arcs_io::console_query_ioctl(1) != 0 { OR_CLICK_DONE } else { EMPTY };
    unsafe { printf_console(text(COMMAND_MONITOR), tail.as_ptr()) };
    1
}

/// Recover System.
pub fn recover_item() -> u32 {
    let mut tools = [0u8; TEXT_SIZE];
    if crate::menu_loop::graphical_menu_enabled() {
        if install_dialog(tools.as_mut_ptr(), text(RECOVERY_TITLE), text(ACCEPT_LABEL)) != 0 {
            return 0;
        }
    } else {
        terminal_attribute_on();
        clear_text_screen();
        set_center_mode_on();
        unsafe { printf_with_newline_handling(text(TITLE_FORMAT), RECOVERY_TITLE.as_ptr()) };
        print_escape_hint();
        if text_dialog(tools.as_mut_ptr()) != 0 {
            return 0;
        }
    }
    let rc = load_and_run_tools(tools.as_ptr(), text(RECOVERY_TOOLS), text(MINI_OPTION), text(INITSTATE_3));
    report_load_failure(rc, tools.as_ptr(), text(RECOVERY));
    0
}

/// Select Keyboard Layout (graphical menu only): the layouts in a list, Apply and Cancel.
pub fn keyboard_item() -> u32 {
    use crate::gui_toolkit::*;
    *DIALOG_RESULT.get() = 0;
    let current = crate::env_core::getenv(KEYBD.as_ptr());
    let current = if current.is_null() { DEFAULT_LAYOUT.as_ptr() } else { current };
    crate::menu_loop::set_console_menu_mode(1, 1);
    let window = gui_toolkit_fn_03c70c(0x253, 0x104);
    let drop = ((gui_toolkit_fn_03d4e4() as i32).wrapping_sub(0x104) / 3).wrapping_mul(2);
    gui_toolkit_fn_03ce0c(window, ld(window + W_X0), drop as u32);
    let (mut title_width, mut title_height) = (0u32, 0u32);
    gui_toolkit_fn_03f0e8(word(KEYBOARD_TITLE.as_ptr()), word((&raw mut title_width).cast()), word((&raw mut title_height).cast()), 2);
    let x = (gui_toolkit_fn_03d4f4() as i32).wrapping_sub(title_width as i32) >> 1;
    let y = (ld(window + W_Y1) as i32).wrapping_sub(title_height as i32).wrapping_sub(0xc);
    gui_toolkit_fn_03ed80(x as u32, y as u32);
    gui_toolkit_fn_03edf0(KEYBOARD_TITLE.as_ptr(), 2);
    let list = crate::text_prompts_target::pane_new(ld(window + W_X0) + 0x34, ld(window + W_Y0) + 0x4e, 0x1eb, 0x1f4);
    st(list + W_Y1, y.wrapping_sub(0x1c) as u32);
    st(list + W_PARENT, window);
    let (mut chosen, mut item, mut left, mut at_x, mut at_y) = (0u32, 0u32, 0u32, 0u32, 0u32);
    for (i, layout) in KEYBOARD_LAYOUTS.iter().enumerate() {
        let mut selected = 0;
        if chosen == 0 && (crate::libc_string_mem::strcmp(current, layout.as_ptr()) == 0 || i + 1 == KEYBOARD_LAYOUTS.len()) {
            chosen = i as u32 + 1;
            selected = 1;
        }
        item = crate::text_prompts_target::pane_add_tab(list, word(layout.as_ptr()), selected);
        if item != 0 {
            st(item + ITEM_VALUE, i as u32);
        }
        if i == 0 {
            left = ld(item + W_X0);
            at_x = left;
            at_y = ld(item + W_Y0);
        } else if i & 3 != 0 {
            at_x = at_x.wrapping_add(0x8c);
            gui_toolkit_fn_03ce0c(item, at_x, at_y);
        } else {
            at_y = at_y.wrapping_sub(0x1e);
            at_x = left;
            gui_toolkit_fn_03ce0c(item, left, at_y);
        }
    }
    if chosen != 0x10 {
        gui_toolkit_fn_03d71c(item, 1);
    }
    let apply = gui_toolkit_fn_03d580(ld(window + W_X1) - 0x57, ld(window + W_Y0) + 0xc, BUTTON_WIDTH, BUTTON_HEIGHT);
    gui_toolkit_fn_03d61c(apply, word(APPLY.as_ptr()));
    gui_toolkit_fn_03d78c(apply, code(dialog_button as *const ()), RESULT_APPLY);
    gui_toolkit_fn_03d68c(apply, 1);
    let cancel = gui_toolkit_fn_03d580(ld(apply + W_X0) - 0x53, ld(window + W_Y0) + 0xc, BUTTON_WIDTH, BUTTON_HEIGHT);
    gui_toolkit_fn_03d61c(cancel, word(CANCEL.as_ptr()));
    gui_toolkit_fn_03d78c(cancel, code(dialog_button as *const ()), RESULT_KEYBOARD_CANCEL);
    gui_toolkit_fn_03d48c();
    loop {
        if crate::arcs_io::GetReadStatus(0) == 0 {
            let key = (getchar_console() & 0xff) as u32;
            if key == ESCAPE {
                *DIALOG_RESULT.get() = RESULT_KEYBOARD_CANCEL;
            } else if key == 0xa || key == 0xd {
                *DIALOG_RESULT.get() = RESULT_APPLY;
            } else if (0x61..0x7b).contains(&key) {
                let found = crate::text_prompts_target::pane_select_tab(list, (key - 0x61) as i32);
                if found != 0 {
                    gui_toolkit_fn_03d464(found);
                    gui_toolkit_fn_03d464(ld(list + LIST_CHILD));
                }
            }
        }
        let result = *DIALOG_RESULT.get();
        if result == 0 {
            continue;
        }
        if result == RESULT_APPLY {
            let picked = crate::text_prompts_target::pane_current_tab(list);
            if picked != 0 {
                let layout = ld(picked + ITEM_VALUE);
                if layout != CUSTOM_LAYOUT {
                    crate::env_core::setenv_normal(KEYBD.as_ptr(), KEYBOARD_LAYOUTS[layout as usize].as_ptr());
                    crate::keyboard_ps2::keyboard_layout_lookup();
                }
            }
            return 0;
        }
        if result == RESULT_KEYBOARD_CANCEL {
            return 0;
        }
        *DIALOG_RESULT.get() = 0;
    }
}

// ---- Diagnostics ----

/// Start the diagnostic program: the stand/ide of the distribution CD-ROM when it is there, else
/// the installed one. Returns 0 (the program, or the report of why not, ends the item).
pub fn run_diagnostics() -> u32 {
    let mut command = [0u8; TEXT_SIZE];
    crate::signals::signal_set_handler(SIGNAL_INTERRUPT, SIGNAL_DEFAULT);
    crate::arcs_io::device_ioctl(0, IOCTL_BREAK_CHARACTERS, word(BREAK_CHARACTERS.as_ptr()));
    terminal_attribute_on();
    clear_text_screen();
    set_center_mode_on();
    unsafe { printf_with_newline_handling(text(STARTING_DIAGNOSTICS)) };
    print_escape_hint();
    let cd = find_component_by_type(GetChild(0), TYPE_CD_ROM);
    let mut rc = 0;
    let mut reached_cd = false;
    if cd != 0 {
        let path = crate::hinv::hinv_fn_0456e4(cd, 0, 0, 0) as usize as *mut u8;
        set_center_mode_on();
        unsafe { printf_with_newline_handling(text(CHECKING_FOR_CD), path) };
        crate::libc_string_mem::strcpy(command.as_mut_ptr(), path);
        crate::libc_string_mem::strcat(path, text(CD_LOADER));
        let mut fd = 0u32;
        if crate::arcs_io::Open(path, 0, &mut fd) == 0 {
            crate::arcs_io::Close(fd);
            set_center_mode_on();
            unsafe { printf_with_newline_handling(text(BOOTING_IDE_FROM_CD)) };
            crate::libc_string_mem::strcat(command.as_mut_ptr(), text(CD_IDE));
            let suffix = crate::libc_errno_strings::libc_errno_strings_fn_046600() as usize as *const u8;
            crate::libc_string_mem::strcat(command.as_mut_ptr(), suffix);
            rc = load_and_run_tools(path, core::ptr::null(), command.as_ptr(), pointer(*DIAGNOSTIC_OPTION.get()));
            reached_cd = true;
        } else {
            set_center_mode_on();
            unsafe { printf_with_newline_handling(text(CD_NOT_FOUND)) };
        }
    }
    if !reached_cd {
        let partition = crate::env_core::getenv(SYSTEM_PARTITION.as_ptr());
        if partition.is_null() || unsafe { *partition } == 0 {
            show_message_and_wait(text(NO_SYSTEM_PARTITION), 0);
            return 0;
        }
        crate::libc_string_mem::strcpy(command.as_mut_ptr(), partition);
        let close = crate::libc_string_mem::libc_string_mem_fn_04747c(command.as_ptr(), i32::from(b')')) as *mut u8;
        if close.is_null() {
            show_message_and_wait(text(BAD_SYSTEM_PARTITION), 0);
            return 0;
        }
        let diskless = crate::env_core::getenv(DISKLESS.as_ptr());
        let mut diskless_boot = !diskless.is_null() && unsafe { *diskless } == b'1';
        let mut at = close;
        if diskless_boot {
            let colon = crate::libc_string_mem::strchr(at, i32::from(b':')) as *mut u8;
            if !colon.is_null() {
                at = colon;
            }
            let slash = crate::libc_string_mem::libc_string_mem_fn_04747c(at, i32::from(b'/')) as *mut u8;
            if !slash.is_null() {
                at = slash;
            }
            unsafe { core::ptr::copy_nonoverlapping(STAND_IDE_FILE.as_ptr(), at.add(1), STAND_IDE_FILE.len()) };
        } else {
            unsafe { core::ptr::copy_nonoverlapping(IDE_FILE.as_ptr(), at.add(1), IDE_FILE.len()) };
            diskless_boot = false;
        }
        rc = load_and_run_tools(command.as_ptr(), core::ptr::null(), core::ptr::null(), pointer(*DIAGNOSTIC_OPTION.get()));
        if rc != 0 && !diskless_boot {
            crate::libc_string_mem::strcpy(command.as_mut_ptr(), partition);
            crate::libc_string_mem::strcat(command.as_mut_ptr(), text(SASH));
            rc = load_and_run_tools(command.as_ptr(), core::ptr::null(), text(STAND_IDE), pointer(*DIAGNOSTIC_OPTION.get()));
        }
    }
    *SOURCE_NUMBER.get() = 4;
    report_load_failure(rc, command.as_ptr(), text(DIAGNOSTICS));
    0
}

// ---- Reports ----

/// Say why the tools could not be loaded (the loader's answer `code` for `name`, the tools being
/// `tool`) and wait for the user to go back to the menu.
pub fn report_load_failure(code: u32, name: *const u8, tool: *const u8) {
    let source = *SOURCE_NUMBER.get();
    let failure = load_failure(code, source);
    let remote_tools = failure == LoadFailure::NotFound && source <= 1;
    let host = if remote_tools || failure == LoadFailure::NoServer { c_str(crate::env_core::getenv(NETINSTHOST.as_ptr())) } else { None };
    let file = if remote_tools { c_str(crate::env_core::getenv(NETINSTFILE.as_ptr())) } else { None };
    let reason = if failure == LoadFailure::Other {
        c_str(crate::libc_errno_strings::libc_errno_strings_fn_046550(code as i32) as usize as *const u8)
    } else {
        None
    };
    let facts = FailureFacts { name: c_str(name), tool: c_str(tool), host, file, reason };
    let mut message = [0u8; TEXT_SIZE];
    failure_message(failure, source, &facts).copy_to(&mut message);
    show_message_and_wait(message.as_ptr(), 0);
}

/// Show `message` (a format taking `extra`) and wait for the user to go back to the menu. The
/// tapedevice variable is emptied first unless the tape device was typed in.
pub fn show_message_and_wait(message: *const u8, extra: u32) {
    let mut line = [0u8; TEXT_SIZE];
    if *TAPEDEVICE_ONLY.get() == 0 {
        crate::env_core::setenv_normal(TAPEDEVICE.as_ptr(), EMPTY.as_ptr());
    }
    if crate::console_open::console_is_display() {
        crate::menu_loop::set_console_menu_mode(1, 1);
        unsafe { sprintf(line.as_mut_ptr(), message, extra) };
        crate::gui_toolkit::gui_toolkit_fn_03bac8(word(line.as_ptr()), word(CONTINUE_BUTTON.as_ptr().cast()), 3, 1);
        return;
    }
    terminal_show_cursor();
    unsafe { printf_console(message, extra) };
    console_mode_switch(code(crate::arcs_entry_stubs::arcs_enter_interactive_stub as *const ()), 2, 1);
    unsafe { printf_console(text(UNABLE_TO_CONTINUE)) };
    gets_console(line.as_mut_ptr());
    crate::arcs_entry_stubs::arcs_enter_interactive_stub();
}

/// The line `Press <Esc> to return to the menu.`, with the key drawn as a cap on a graphical menu.
pub fn print_escape_hint() {
    let message = if *crate::menu_loop::GRAPHICAL_MENU.get() != 0 { PRESS_ESC_KEYCAP } else { PRESS_ESC };
    unsafe { printf_with_newline_handling(text(message)) };
}

// ---- The install sources ----

/// Put a one-line description of the device `node` into `out` (see `describe_device`); other
/// types of node leave `out` as it was.
pub fn describe_device(node: u32, out: *mut u8) {
    let host = c_str(crate::env_core::getenv(NETINSTHOST.as_ptr()));
    let file = c_str(crate::env_core::getenv(NETINSTFILE.as_ptr()));
    let kind = ld(node + NODE_TYPE);
    let drive = kind == TYPE_CD_ROM || kind == TYPE_TAPE;
    let parent = GetParent(node);
    let device = Device {
        kind,
        key: ld(node + NODE_KEY),
        parent_kind: if drive { ld(parent + NODE_TYPE) } else { 0 },
        parent_key: if drive { ld(parent + NODE_KEY) } else { 0 },
        source: *SOURCE_NUMBER.get(),
        count: *DEVICE_COUNT.get(),
        host,
        file,
    };
    if let Some(line) = describe(&device) {
        line.copy_to(unsafe { core::slice::from_raw_parts_mut(out, TEXT_SIZE) });
    }
}

/// Ask for a remote source's address, host and file or device, in a text prompt or in the dialog
/// `parent`'s fields (`source` 0 tape, 1 directory). Returns 0 when the dialog was cancelled.
pub fn ask_remote_source(parent: u32, source: u32) -> u32 {
    use crate::gui_toolkit::gui_toolkit_fn_03bb04 as prompt;
    let mut line = [0u8; LINE_SIZE];
    let mut word48 = [0u8; LINE_SIZE];
    let (line_p, word_p) = (line.as_mut_ptr(), word48.as_mut_ptr());
    if source != *LAST_REMOTE_SOURCE.get() {
        crate::env_core::setenv_normal(NETINSTFILE.as_ptr(), EMPTY.as_ptr());
    }
    *LAST_REMOTE_SOURCE.get() = source;
    let ask = |label: &'static [u8], initial: *const u8, line: *mut u8| -> bool {
        if parent != 0 {
            return prompt(word(label.as_ptr()), parent, word(initial), word(line), LINE_SIZE as u32) != 1;
        }
        unsafe { printf_console(PROMPT_FORMAT.as_ptr(), label.as_ptr()) };
        if !initial.is_null() {
            unsafe { printf_console(DEFAULT_FORMAT.as_ptr(), initial) };
        }
        gets_console(line);
        if !initial.is_null() && unsafe { *line } == 0 {
            crate::libc_string_mem::strcpy(line, initial);
        }
        true
    };
    // The address: asked until the variable holds something other than the placeholder.
    loop {
        let address = crate::env_core::getenv(NETADDR.as_ptr());
        if !address.is_null() && crate::libc_string_mem::strcmp(address, UNSET_ADDRESS.as_ptr()) != 0 {
            break;
        }
        if parent != 0 {
            if prompt(word(ENTER_IP_ADDRESS.as_ptr()), parent, 0, word(line_p), LINE_SIZE as u32) == 1 {
                return 0;
            }
        } else {
            unsafe { printf_console(PROMPT_FORMAT.as_ptr(), ENTER_IP_ADDRESS.as_ptr()) };
            gets_console(line_p);
        }
        if crate::text_prompts::count_words(word(line_p) as usize as *const u8, word(word_p) as usize as *mut u8) == 1 {
            let mut parsed: i32 = 0;
            crate::text_prompts::parse_dotted_address((&raw mut parsed).cast(), word_p as *const u8);
            if parsed != -1 {
                crate::env_core::setenv_normal(NETADDR.as_ptr(), word_p);
            }
        }
    }
    // The host, which may be given as host:file.
    loop {
        let host = crate::env_core::getenv(NETINSTHOST.as_ptr());
        if !ask(ENTER_HOST, host, line_p) {
            return 0;
        }
        if crate::text_prompts::count_words(word(line_p) as usize as *const u8, word(word_p) as usize as *mut u8) != 1 {
            continue;
        }
        let colon = crate::libc_string_mem::strchr(word_p, i32::from(b':')) as *mut u8;
        if !colon.is_null() {
            unsafe { *colon = 0 };
            crate::env_core::setenv_normal(NETINSTHOST.as_ptr(), word_p);
            crate::env_core::setenv_normal(NETINSTFILE.as_ptr(), unsafe { colon.add(1) });
            break;
        }
        crate::env_core::setenv_normal(NETINSTHOST.as_ptr(), line_p);
        // The tape device or the directory.
        loop {
            let mut file = crate::env_core::getenv(NETINSTFILE.as_ptr());
            if source == 0 && file.is_null() {
                file = DEV_TAPE.as_ptr();
            }
            let label = if source == 0 { ENTER_TAPE_DEVICE } else { ENTER_DIRECTORY };
            if !ask(label, file, line_p) {
                return 0;
            }
            if crate::text_prompts::count_words(word(line_p) as usize as *const u8, word(word_p) as usize as *mut u8) == 1 {
                crate::env_core::setenv_normal(NETINSTFILE.as_ptr(), word_p);
                break;
            }
        }
        break;
    }
    *NEEDS_SA_SUFFIX.get() = u32::from(source != 0);
    1
}

/// Ask for the media of `node`, in a dialog over `parent` or on the text console. Returns 0 when the
/// user cancelled.
pub fn ask_for_media(_unused: *const u8, node: u32, parent: u32) -> u32 {
    let mut message = [0u8; 0x50];
    let medium = if ld(node + NODE_TYPE) == TYPE_CD_ROM { CD_ROM_NAME } else { TAPE_WORD };
    let tail = if parent != 0 { NOW } else { THEN_PRESS_ENTER };
    unsafe { sprintf(message.as_mut_ptr(), text(INSERT_MEDIA), medium.as_ptr(), tail.as_ptr()) };
    let answer = crate::gui_toolkit::gui_toolkit_fn_03ba24(word(message.as_ptr()), parent, word(CONTINUE_CANCEL_BUTTONS.as_ptr().cast()), 2, 0);
    u32::from(answer != 1)
}

/// The button callback of the dialogs: leave the number the button stands for.
pub extern "C" fn dialog_button(_button: u32, value: u32) {
    *DIALOG_RESULT.get() = value;
}

/// Append `node` to the drive list: the first empty of its 26 slots.
pub fn add_to_drive_list(list: *mut u32, node: u32) {
    for i in 0..crate::menu_actions_choices::LIST_SLOTS {
        let slot = unsafe { list.add(i) };
        if unsafe { *slot } == 0 {
            unsafe { *slot = node };
            return;
        }
    }
}

/// Walk the tree from `node` and add each node of type `kind` to `list`: a described list-box item
/// (its value the node) when `described` is set, else a bare drive-list entry.
pub fn collect_devices(node: u32, kind: u32, list: u32, described: u32) {
    if node == 0 {
        return;
    }
    if kind == ld(node + NODE_TYPE) {
        if described != 0 {
            let mut description = [0u8; TEXT_SIZE];
            describe_device(node, description.as_mut_ptr());
            let item = crate::text_prompts_target::pane_add_tab(list, word(description.as_ptr()), 0);
            if item != 0 {
                st(item + ITEM_VALUE, node);
            }
        } else {
            add_to_drive_list(list as usize as *mut u32, node);
        }
    }
    collect_devices(GetChild(node), kind, list, described);
    collect_devices(crate::config_tree_core::GetPeer(node), kind, list, described);
}

/// Load and run `tools` with the options `first` and `second` (either may be null) as arguments.
/// `what` names the tools for the message shown while they load (null for none). Returns the loader's answer.
pub fn load_and_run_tools(tools: *const u8, what: *const u8, first: *const u8, second: *const u8) -> u32 {
    let mut table = [0u32; STRTAB_WORDS];
    let strtab = table.as_mut_ptr().cast::<u8>();
    crate::string_table::strtab_init(strtab);
    for (number, argument) in [(0, tools), (1, first), (2, second)] {
        if !argument.is_null() && crate::string_table::strtab_delete(argument, strtab) != 0 {
            unsafe { printf_console(text(NO_MEMORY_FOR_ARGUMENT), number as u32, argument) };
            return NO_MEMORY;
        }
    }
    if !what.is_null() && crate::console_open::console_is_display() {
        let mut message = [0u8; TEXT_SIZE];
        if *SOURCE_NUMBER.get() <= SOURCE_REMOTE_DIRECTORY {
            let host = crate::env_core::getenv(NETINSTHOST.as_ptr());
            let file = crate::env_core::getenv(NETINSTFILE.as_ptr());
            unsafe { sprintf(message.as_mut_ptr(), text(OBTAINING_FROM), what, host, file) };
        } else {
            unsafe { sprintf(message.as_mut_ptr(), text(OBTAINING), what) };
        }
        let dialog = crate::gui_toolkit::gui_toolkit_fn_03b780(word(message.as_ptr()), 0, 1, 1);
        crate::gui_toolkit::gui_toolkit_fn_03d464(dialog);
    }
    let environment = *crate::env_core::ENV_TABLE_PTR.get() as usize as u32;
    crate::arcs_loader::warning(word(tools), table[STRTAB_COUNT_WORD], word(strtab), environment)
}

// ---- The text dialog ----

/// The interrupt handler of the text dialog: back to where it started.
pub extern "C" fn text_dialog_interrupt() {
    crate::libc_setjmp::longjmp(DIALOG_JUMP_BUFFER.as_ptr().cast(), 1);
}

/// Ask on the text console where to install from; `dest` gets the device path plus the loader's
/// name. Returns 0, or 3 when the user gave up (^C or Esc).
pub fn text_dialog(dest: *mut u8) -> u32 {
    let tapedevice = crate::env_core::getenv(TAPEDEVICE.as_ptr());
    let saved_handler = crate::signals::signal_set_handler(SIGNAL_INTERRUPT, code(text_dialog_interrupt as *const ()));
    *SAVED_SIGNAL_HANDLER.get() = saved_handler;
    *SAVED_BREAK_CHARACTERS.get() = crate::arcs_io::device_ioctl(0, IOCTL_BREAK_CHARACTERS, word(BREAK_CHARACTERS.as_ptr()));
    if crate::libc_setjmp::setjmp(DIALOG_JUMP_BUFFER.as_ptr().cast()) != 0 {
        crate::arcs_io::device_ioctl(0, IOCTL_BREAK_CHARACTERS, *SAVED_BREAK_CHARACTERS.get());
        crate::signals::signal_set_handler(SIGNAL_INTERRUPT, *SAVED_SIGNAL_HANDLER.get());
        return GAVE_UP;
    }
    let mut list = [0u32; LIST_WORDS];
    // Kept across rounds: a line that does not parse leaves the last word in `parsed`, which the next choice reads.
    let mut line = [0u8; LINE_SIZE];
    let mut parsed = [0u8; LINE_SIZE];
    let list_address = word(list.as_mut_ptr().cast());
    let mut unavailable = [false; SOURCE_COUNT];
    let mut found = [false; SOURCE_COUNT];
    for (i, source) in SOURCES.iter().enumerate() {
        found[i] = find_component_by_type(GetChild(0), source.node_type) != 0;
        unavailable[i] = !found[i];
    }
    let mut key = u32::from(default_source_key(found, !tapedevice.is_null()));
    let mut entries = 0u32;
    let mut letter = 0u32;
    let mut source: i32 = -1;
    if !tapedevice.is_null() {
        list_add(&mut list, 1);
        entries = 1;
    }
    loop {
        if key == 0xa || key == 0xd {
            let chosen = list[letter as usize];
            if chosen == 0 {
                unsafe { printf_console(text(NO_SOURCE)) };
            } else {
                let mut is_cd = false;
                let mut go = true;
                if chosen == 1 {
                    crate::libc_string_mem::strcpy(dest, tapedevice);
                    *NEEDS_SA_SUFFIX.get() = 0;
                    *TAPEDEVICE_ONLY.get() = 1;
                } else {
                    let path = crate::boot_device_select::drive_path(chosen) as *const u8;
                    crate::libc_string_mem::strcpy(dest, path);
                    is_cd = ld(chosen + NODE_TYPE) == TYPE_CD_ROM;
                    *TAPEDEVICE_ONLY.get() = 0;
                    if let Some(ask_media) = SOURCES[source as usize].ask_media {
                        unsafe { printf_console(text(BLANK_LINES)) };
                        if ask_media(dest, chosen, 0) == 0 {
                            go = false;
                        }
                    }
                }
                if go {
                    crate::libc_string_mem::memset_zero(list.as_mut_ptr().cast(), LIST_BYTES);
                    if *NEEDS_SA_SUFFIX.get() != 0 {
                        crate::libc_string_mem::strcat(dest, text(SLASH_SA));
                    }
                    crate::env_core::setenv_normal(TAPEDEVICE.as_ptr(), dest);
                    crate::libc_string_mem::strcat(dest, text(if is_cd { SASH_ARCS } else { SASH_ARCS_PARENS }));
                    unsafe { printf_console(text(BLANK_LINES)) };
                    crate::arcs_io::device_ioctl(0, IOCTL_BREAK_CHARACTERS, *SAVED_BREAK_CHARACTERS.get());
                    crate::signals::signal_set_handler(SIGNAL_INTERRUPT, *SAVED_SIGNAL_HANDLER.get());
                    return 0;
                }
            }
        } else if (0x31..=0x34).contains(&key) {
            let index = (key - 0x31) as usize;
            if unavailable[index] {
                unsafe { printf_console(text(NOT_AVAILABLE), SOURCES[index].name.as_ptr(), SOURCES[index].medium.as_ptr()) };
            } else {
                crate::libc_string_mem::memset_zero(list.as_mut_ptr().cast(), LIST_BYTES);
                source = index as i32;
                *NEEDS_SA_SUFFIX.get() = 0;
                let mut answered = true;
                if let Some(ask_address) = SOURCES[index].ask_address {
                    unsafe { printf_console(text(BLANK_LINES)) };
                    answered = ask_address(0, index as u32) != 0;
                    crate::libc_string_mem::memset_zero(list.as_mut_ptr().cast(), LIST_BYTES);
                }
                if !answered {
                    source = -1;
                } else {
                    *DEVICE_COUNT.get() = DEVICE_COUNTS.get()[index];
                    *SOURCE_NUMBER.get() = index as u32;
                    letter = 0;
                    collect_devices(GetChild(0), SOURCES[index].node_type, list_address, 0);
                    if !tapedevice.is_null() {
                        add_to_drive_list(list.as_mut_ptr(), 1);
                    }
                    entries = list_len(&list);
                }
            }
        } else if (0x61..0x7b).contains(&key) {
            let wanted = key - 0x61;
            if (wanted as i32) < entries as i32 && entries != 0 {
                letter = wanted;
            } else {
                unsafe { printf_console(text(DEVICE_NOT_AVAILABLE), key) };
            }
        } else if key != 0 {
            unsafe { printf_console(text(INVALID_INPUT), key) };
        }
        // Show the sources and the devices, and ask again.
        unsafe { printf_console(text(BLANK_LINES)) };
        for (i, source_entry) in SOURCES.iter().enumerate() {
            if unavailable[i] {
                unsafe { printf_console(text(MARK_UNAVAILABLE)) };
            } else {
                unsafe { printf_console(text(NUMBER), i as u32 + 1) };
            }
            let format = if i as i32 == source { SELECTED_SOURCE } else { OTHER_SOURCE };
            unsafe { printf_console(text(format), source_entry.name.as_ptr(), source_entry.medium.as_ptr()) };
        }
        unsafe { printf_console(text(NEWLINE)) };
        let mut shown = 0u32;
        if list[0] != 0 {
            let mut description = [0u8; TEXT_SIZE];
            loop {
                let mark = if shown == letter { u32::from(b'*') } else { u32::from(b' ') };
                unsafe { printf_console(text(DEVICE_LINE), mark, shown + 0x61) };
                let node = list[shown as usize];
                let shown_text = if node == 1 {
                    tapedevice
                } else {
                    describe_device(node, description.as_mut_ptr());
                    description.as_ptr()
                };
                unsafe { printf_console(text(LINE), shown_text) };
                shown += 1;
                if list[shown as usize] == 0 {
                    break;
                }
            }
        }
        unsafe { printf_console(text(ENTER_SOURCE_TYPE), 0x34u32) };
        if shown != 0 {
            let format = if shown == 1 { ONE_DEVICE } else { DEVICE_RANGE };
            unsafe { printf_console(text(format), shown + 0x60) };
            unsafe { printf_console(text(TO_SELECT_SOURCE)) };
        }
        unsafe { printf_console(text(ESC_OR_ENTER)) };
        gets_console(line.as_mut_ptr());
        if line[0] == 0 {
            key = 0xa;
        } else {
            crate::text_prompts::count_words(word(line.as_ptr()) as usize as *const u8, word(parsed.as_mut_ptr()) as usize as *mut u8);
            key = u32::from(unsafe { core::ptr::read_volatile(parsed.as_ptr()) });
        }
    }
}

// ---- The graphical dialog ----

/// The graphical form of the same question: a button per source, a list box of its devices, and
/// `ok_label` and Cancel. Returns 0, or 3 when the user cancelled.
pub fn install_dialog(dest: *mut u8, title: *const u8, ok_label: *const u8) -> u32 {
    use crate::gui_toolkit::*;
    let tapedevice = crate::env_core::getenv(TAPEDEVICE.as_ptr());
    let mut limit = 0x2bcu32;
    *DIALOG_RESULT.get() = 0;
    let mut seen = 0u32;
    let mut last_state = 0u32;
    let mut source = 0u32;
    crate::menu_loop::set_console_menu_mode(1, 1);
    for (i, entry) in SOURCES.iter().enumerate() {
        let count = find_component_by_key(GetChild(0), entry.node_type);
        DEVICE_COUNTS.get()[i] = count;
        if (seen as i32) < count as i32 {
            seen = count;
        }
    }
    let mut height = if (seen as i32) < 6 { 0x17c } else { 0x258 };
    let width = gui_toolkit_fn_03d4f4();
    if (width as i32) < 0x2bc {
        limit = width;
    }
    let screen_height = gui_toolkit_fn_03d4e4();
    if (screen_height as i32) < height as i32 {
        height = screen_height;
    }
    let window = gui_toolkit_fn_03c70c(limit, height);
    if height == 0x17c && limit == 0x2bc {
        let drop = ((gui_toolkit_fn_03d4e4() as i32).wrapping_sub(height as i32) / 3).wrapping_mul(2);
        gui_toolkit_fn_03ce0c(window, ld(window + W_X0), drop as u32);
    }
    let (mut title_width, mut title_height) = (0u32, 0u32);
    gui_toolkit_fn_03f0e8(word(title), word((&raw mut title_width).cast()), word((&raw mut title_height).cast()), 2);
    let title_x = (gui_toolkit_fn_03d4f4() as i32).wrapping_sub(title_width as i32) >> 1;
    let title_y = (ld(window + W_Y1) as i32).wrapping_sub(title_height as i32).wrapping_sub(0xc);
    gui_toolkit_fn_03ed80(title_x as u32, title_y as u32);
    gui_toolkit_fn_03edf0(title, 2);
    let callback = code(dialog_button as *const ());
    let mut x = ld(window + W_X0).wrapping_add(((limit as i32).wrapping_sub(0x170) >> 1) as u32);
    let y = (title_y - 0x62) as u32;
    let mut buttons = [0u32; SOURCE_COUNT];
    for (i, entry) in SOURCES.iter().enumerate() {
        let number = i as u32 + 1;
        let button = gui_toolkit_fn_03d580(x, y, PICTURE_SIZE, PICTURE_SIZE);
        gui_toolkit_fn_03d78c(button, callback, number);
        gui_toolkit_fn_03d67c(button, entry.picture);
        if DEVICE_COUNTS.get()[i] == 0 {
            gui_toolkit_fn_03d71c(button, 1);
        } else if i == SOURCE_LOCAL_CD_ROM || (i == SOURCE_LOCAL_TAPE && *DIALOG_RESULT.get() == 0) {
            *DIALOG_RESULT.get() = number;
        }
        buttons[i] = button;
        let name = gui_toolkit_fn_03edf0(entry.name.as_ptr(), 3);
        gui_toolkit_fn_03cec4(name, button);
        gui_toolkit_fn_03ce0c(name, ld(name + W_X0), y.wrapping_sub(0xf));
        let medium = gui_toolkit_fn_03edf0(entry.medium.as_ptr(), 3);
        gui_toolkit_fn_03cec4(medium, button);
        let line = gui_toolkit_fn_03efc4(3);
        gui_toolkit_fn_03ce0c(medium, ld(medium + W_X0), y.wrapping_sub(line).wrapping_sub(0x10));
        x = x.wrapping_add(0x60);
    }
    let line = gui_toolkit_fn_03efc4(3);
    let below = y.wrapping_sub(line).wrapping_sub(0xe).wrapping_sub(0x12);
    let list_x = ld(window + W_X0) + 0x2a;
    let list_height = below.wrapping_sub(ld(window + W_Y0)).wrapping_sub(0x3a);
    let list = crate::text_prompts_target::pane_new(list_x, below.wrapping_sub(list_height), limit.wrapping_sub(0x54), list_height);
    st(list + W_PARENT, window);
    let button_y = ld(window + W_Y0) + 0xc;
    let ok = gui_toolkit_fn_03d580(ld(window + W_X1) - 0x57, button_y, BUTTON_WIDTH, BUTTON_HEIGHT);
    gui_toolkit_fn_03d61c(ok, word(ok_label));
    gui_toolkit_fn_03d78c(ok, callback, RESULT_START);
    gui_toolkit_fn_03d68c(ok, 1);
    gui_toolkit_fn_03d71c(ok, 1);
    let cancel = gui_toolkit_fn_03d580(ld(ok + W_X0) - 0x53, button_y, BUTTON_WIDTH, BUTTON_HEIGHT);
    gui_toolkit_fn_03d61c(cancel, word(CANCEL.as_ptr()));
    gui_toolkit_fn_03d78c(cancel, callback, RESULT_CANCEL);
    if !tapedevice.is_null() {
        crate::text_prompts_target::pane_add_tab(list, word(tapedevice), 1);
        gui_toolkit_fn_03d71c(ok, 0);
        *DIALOG_RESULT.get() = 0;
    }
    gui_toolkit_fn_03d48c();
    loop {
        if crate::arcs_io::GetReadStatus(0) == 0 {
            let key = (getchar_console() & 0xff) as u32;
            if key == 0xa || key == 0xd {
                *DIALOG_RESULT.get() = RESULT_START;
            } else if key > 0x30 && key < 0x35 {
                *DIALOG_RESULT.get() = key - 0x30;
            } else if (0x61..0x7b).contains(&key) {
                let found = crate::text_prompts_target::pane_select_tab(list, (key - 0x61) as i32);
                if found != 0 {
                    gui_toolkit_fn_03d464(found);
                    gui_toolkit_fn_03d464(ld(list + LIST_CHILD));
                }
            } else if key == ESCAPE {
                *DIALOG_RESULT.get() = RESULT_CANCEL;
            }
        }
        let mut result = *DIALOG_RESULT.get();
        if result == 0 {
            continue;
        }
        let state;
        if result < 5 {
            source = result - 1;
            for (i, &button) in buttons.iter().enumerate() {
                gui_toolkit_fn_03d760(button, u32::from(i as u32 == source));
                gui_toolkit_fn_03d464(button);
            }
            crate::text_prompts_target::pane_clear_tabs(list);
            let entry = &SOURCES[source as usize];
            *NEEDS_SA_SUFFIX.get() = 0;
            if let Some(ask_address) = entry.ask_address {
                let answered = ask_address(list, *DIALOG_RESULT.get() - 1) != 0;
                crate::text_prompts_target::pane_clear_tabs(list);
                if !answered {
                    gui_toolkit_fn_03d760(buttons[source as usize], 0);
                    gui_toolkit_fn_03d464(buttons[source as usize]);
                    state = ld(list + LIST_STATE);
                    result = 0;
                    let _ = result;
                    if last_state != state {
                        gui_toolkit_fn_03d71c(ok, u32::from(state == 0));
                        gui_toolkit_fn_03d464(ok);
                        last_state = ld(list + LIST_STATE);
                    }
                    *DIALOG_RESULT.get() = 0;
                    continue;
                }
            }
            *SOURCE_NUMBER.get() = source;
            *DEVICE_COUNT.get() = DEVICE_COUNTS.get()[source as usize];
            collect_devices(GetChild(0), entry.node_type, list, 1);
            if !tapedevice.is_null() {
                crate::text_prompts_target::pane_add_tab(list, word(tapedevice), 0);
            }
            gui_toolkit_fn_03d464(list);
            state = ld(list + LIST_STATE);
        } else if result == RESULT_START {
            if ld16(ok + W_FLAGS) & F_DISABLED != 0 {
                state = ld(list + LIST_STATE);
            } else {
                let item = crate::text_prompts_target::pane_current_tab(list);
                if item == 0 {
                    crate::menu_loop::set_console_menu_mode(1, 1);
                    return GAVE_UP;
                }
                let node = ld(item + ITEM_VALUE);
                let is_cd;
                if node != 0 {
                    is_cd = ld(node + NODE_TYPE) == TYPE_CD_ROM;
                    *TAPEDEVICE_ONLY.get() = 0;
                    let path = crate::boot_device_select::drive_path(node) as *const u8;
                    crate::libc_string_mem::strcpy(dest, path);
                } else {
                    is_cd = false;
                    *TAPEDEVICE_ONLY.get() = 1;
                    *NEEDS_SA_SUFFIX.get() = 0;
                    crate::libc_string_mem::strcpy(dest, pointer(ld(item + ITEM_TEXT)));
                }
                crate::text_prompts_target::pane_clear_tabs(list);
                let mut cancelled = false;
                if node != 0 {
                    if let Some(ask_media) = SOURCES[source as usize].ask_media {
                        if ask_media(dest, node, list) == 0 {
                            crate::gui_toolkit::gui_toolkit_fn_03d464(list);
                            gui_toolkit_fn_03d760(buttons[source as usize], 0);
                            gui_toolkit_fn_03d464(buttons[source as usize]);
                            cancelled = true;
                        }
                    }
                }
                if !cancelled {
                    if *NEEDS_SA_SUFFIX.get() != 0 {
                        crate::libc_string_mem::strcat(dest, text(SLASH_SA));
                    }
                    crate::env_core::setenv_normal(TAPEDEVICE.as_ptr(), dest);
                    crate::libc_string_mem::strcat(dest, text(if is_cd { SASH_ARCS } else { SASH_ARCS_PARENS }));
                    crate::menu_loop::set_console_menu_mode(1, 1);
                    return 0;
                }
                state = ld(list + LIST_STATE);
            }
        } else if result == RESULT_CANCEL {
            crate::menu_loop::set_console_menu_mode(1, 1);
            return GAVE_UP;
        } else {
            state = ld(list + LIST_STATE);
        }
        if last_state != state {
            gui_toolkit_fn_03d71c(ok, u32::from(state == 0));
            gui_toolkit_fn_03d464(ok);
            last_state = ld(list + LIST_STATE);
        }
        *DIALOG_RESULT.get() = 0;
    }
}
