//! The System Maintenance Menu: the six-item definition, the loop that runs it and falls back to
//! the command monitor, and the text and graphical menu runner behind it.

#![allow(unused_unsafe)]
#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::rt::Global;

// 0x8104b620, 0x8104b638, 0x8104b644 .. 0x8104b6a4
const MENU_TITLE: &[u8] = b"System Maintenance Menu\0";
const MENU_PROMPT: &[u8] = b"Option?\0";
const EMPTY: &[u8] = b"\0";
const ITEM_START_SYSTEM: &[u8] = b"Start System\0";
const ITEM_INSTALL: &[u8] = b"Install System Software\0";
const ITEM_DIAGNOSTICS: &[u8] = b"Run Diagnostics\0";
const ITEM_RECOVER: &[u8] = b"Recover System\0";
const ITEM_MONITOR: &[u8] = b"Enter Command Monitor\0";
const ITEM_KEYBOARD: &[u8] = b"Select Keyboard Layout\0";

// 0x81049234, 0x8104923c, 0x81049250, 0x81049254, 0x81053560 .. 0x8105359c, 0x81053940, 0x81053948
const VERBOSE_VAR: &[u8] = b"VERBOSE\0";
const DISKLESS_VAR: &[u8] = b"diskless\0";
const NOGUI_VAR: &[u8] = b"nogui\0";
const MONITOR_PROMPT: &[u8] = b"> \0";
const NEWLINE_FORMAT: &[u8] = b"\n\0";
/// The boot-art build's line above the text menu's title.
#[cfg(feature = "boot-art")]
const BOOT_ART_LINE: &[u8] = b"SHOJI powered\0";
const TITLE_FORMAT: &[u8] = b"\n\n%s\n\n\0";
const ITEM_FORMAT: &[u8] = b"%d) %s\n\0";
const PROMPT_FORMAT: &[u8] = b"\n%s \0";
const NOT_ON_MENU: &[u8] = b"Item %d is not on the menu.\n\0";
const ENTER_NUMBER: &[u8] = b"Please enter a number between 1 and %d.\n\0";
const GRAPHICAL_MODE_ON: &[u8] = b"\x1b[35h\0";

/// `MenuItem::flags`: the item is shown but cannot be chosen (Install and Recover without a disk).
pub const ITEM_DISABLED: u32 = 1;
/// Asks for the PROM password before running.
pub const ITEM_PASSWORD: u32 = 2;
/// Left out of the text menu and refused there; the graphical menu shows it.
pub const ITEM_GRAPHICAL_ONLY: u32 = 4;
/// The number of items.
const ITEM_COUNT: usize = 6;
/// Items the diskless variable disables: Install System Software and Recover System.
const INSTALL_ITEM: usize = 1;
const RECOVER_ITEM: usize = 3;
/// Restart flag the loop sets on entry.
const RESTART_FLAG_MENU: u32 = 0x40;
/// Signal numbers: the interrupt (^C and the Esc key) and the timeout.
const SIGNAL_INTERRUPT: i32 = 2;
const SIGNAL_TIMEOUT: i32 = 14;
const SIGNAL_IGNORE: u32 = 1;
/// Lamp bit the loop clears for the maintenance state.
const LAMP_MENU: u32 = 0x20;
/// The mode word keeps these bits when `set_console_menu_mode` stores new flags.
const MODE_KEEP: u32 = 0x7fff << 16;

/// Graphical button layout: the item's picture, size and the label offset.
const BUTTON_SIZE: u32 = 50;
const BUTTON_STEP: i32 = 75;
const LABEL_DX: u32 = 60;
const LABEL_DY: u32 = 15;
const LABEL_STYLE: u32 = 2;
/// Screen widths above this get the larger left margin.
const WIDE_SCREEN: i32 = 1050;
const MARGIN_NARROW: u32 = 65;
const MARGIN_WIDE: u32 = 150;

/// One menu entry: its text, the routine that runs it (returning non-zero to leave the menu),
/// flag bits and the button picture.
#[repr(C)]
pub struct MenuItem {
    pub name: *const u8,
    pub handler: Option<fn() -> u32>,
    pub flags: u32,
    pub image: u32,
}

impl MenuItem {
    const fn empty() -> Self {
        Self { name: core::ptr::null(), handler: None, flags: 0, image: 0 }
    }
}

/// A menu: items, title, prompt and item count. The word after the item pointer is 1 and the word
/// after the prompt points at an empty string; nothing here reads them.
#[repr(C)]
pub struct Menu {
    pub items: *mut MenuItem,
    one: u32,
    pub title: *const u8,
    pub prompt: *const u8,
    empty: *const u8,
    pub count: u32,
}

pub static MENU_ITEMS: Global<[MenuItem; ITEM_COUNT]> = Global::new([
    MenuItem::empty(),
    MenuItem::empty(),
    MenuItem::empty(),
    MenuItem::empty(),
    MenuItem::empty(),
    MenuItem::empty(),
]);

pub static MAIN_MENU: Global<Menu> = Global::new(Menu {
    items: &raw const MENU_ITEMS as *mut MenuItem,
    one: 1,
    title: MENU_TITLE.as_ptr(),
    prompt: MENU_PROMPT.as_ptr(),
    empty: EMPTY.as_ptr(),
    count: ITEM_COUNT as u32,
});

/// Non-zero while the current menu is the graphical one.
pub static GRAPHICAL_MENU: Global<u32> = Global::new(0);
/// The number key a graphical button press leaves for `read_menu_selection`, as '0' + number.
static MENU_KEY: Global<u32> = Global::new(0);
/// The console menu-mode word: `set_console_menu_mode` keeps its low half (the mode flags).
pub static CONSOLE_MENU_MODE: Global<u32> = Global::new(0);
/// Words SGI's setjmp saves.
const JUMP_BUFFER_WORDS: usize = 13;
/// Where the signal handler returns to: the saved registers at the top of the menu loop.
pub static MENU_JUMP_BUFFER: Global<[u32; JUMP_BUFFER_WORDS]> =
    Global::new([0; JUMP_BUFFER_WORDS]);

/// Whether the menu is the graphical one: a display console and nogui does not start with y.
#[cfg(target_arch = "mips")]
pub fn graphical_menu_enabled() -> bool {
    let nogui = crate::env_core::getenv(NOGUI_VAR.as_ptr());
    if crate::spb_vectors::adapter_count_stub() == 0 {
        return false;
    }
    if !nogui.is_null() && unsafe { *nogui } == b'y' {
        return false;
    }
    crate::arcs_io::console_query_ioctl(1) != 0
}

/// Switch the console between the text (`mode` 0) and graphical (`mode` 1) menu drawing; `flags`
/// is kept in the mode word.
#[cfg(target_arch = "mips")]
pub fn set_console_menu_mode(mode: u32, flags: u32) {
    *CONSOLE_MENU_MODE.get() = (*CONSOLE_MENU_MODE.get() & MODE_KEEP) | flags;
    if mode == 0 {
        crate::gui_toolkit::gui_toolkit_fn_03cc80();
        if flags & 2 != 0 {
            let display = *crate::console_open::CONSOLE_DISPLAY.get();
            crate::hw::w8(display + 0x58, 1);
        }
    } else {
        crate::libc_stdio::puts_console(GRAPHICAL_MODE_ON.as_ptr());
        crate::gui_toolkit::gui_toolkit_fn_048a10();
    }
}

/// The key a graphical button hands to the menu: the number of the button pressed, as a digit.
pub extern "C" fn unlisted_code_0423d8(_button: u32, number: u32) {
    *MENU_KEY.get() = number + u32::from(b'0');
}

/// The item number a typed line names, or None when it has a character other than a digit
/// before its end or newline. An empty line (just a newline) is number 0.
pub fn selection_number(line: &[u8]) -> Option<i32> {
    let mut n: i32 = 0;
    let mut i = 0;
    let mut c = line[0];
    if c == b'\n' {
        return Some(0);
    }
    loop {
        if !c.is_ascii_digit() {
            return None;
        }
        n = n.wrapping_mul(10).wrapping_add(i32::from(c) - 48);
        i += 1;
        c = line.get(i).copied().unwrap_or(0);
        if c == 0 || c == b'\n' {
            return Some(n);
        }
    }
}

/// The item the typed number `n` names: in range, not disabled, and not graphical-only on a text menu.
pub fn chosen_item(n: i32, items: &[MenuItem], graphical: bool) -> Option<usize> {
    if n <= 0 || n as usize > items.len() {
        return None;
    }
    let f = items[n as usize - 1].flags;
    if f & ITEM_DISABLED != 0 || (f & ITEM_GRAPHICAL_ONLY != 0 && !graphical) {
        return None;
    }
    Some(n as usize - 1)
}

/// The count shown in "between 1 and N": the items before the first graphical-only one.
pub fn visible_count(items: &[MenuItem]) -> i32 {
    items.iter().position(|i| i.flags & ITEM_GRAPHICAL_ONLY != 0).unwrap_or(items.len()) as i32
}

/// Print the title and the numbered items (text), or draw one button per item (graphical).
#[cfg(target_arch = "mips")]
pub fn draw_menu(menu: &Menu) {
    use crate::gui_toolkit as gui;
    use crate::libc_stdio::*;
    let graphical = *GRAPHICAL_MENU.get() != 0;
    let count = menu.count as i32;
    let mut y: i32 = 0;
    if !graphical {
        clear_text_screen();
    } else {
        let height = BUTTON_STEP * count - 25;
        let screen = gui::gui_toolkit_fn_03d4e4() as i32;
        let scaled = if gui::gui_toolkit_fn_03cb9c() != 0 { screen } else { screen * 2 / 3 };
        y = screen - ((scaled - height) >> 1) - 50;
    }
    if !menu.title.is_null() && !graphical {
        #[cfg(feature = "boot-art")]
        unsafe {
            printf_with_newline_handling(BOOT_ART_LINE.as_ptr())
        };
        unsafe { printf_with_newline_handling(TITLE_FORMAT.as_ptr(), menu.title) };
    }
    for i in 0..count {
        let item = unsafe { &*menu.items.add(i as usize) };
        if graphical {
            let x = if (gui::gui_toolkit_fn_03d4f4() as i32) < WIDE_SCREEN + 1 { MARGIN_NARROW } else { MARGIN_WIDE };
            let button = gui::gui_toolkit_fn_03d580(x, y as u32, BUTTON_SIZE, BUTTON_SIZE);
            if item.flags & ITEM_DISABLED != 0 {
                gui::gui_toolkit_fn_03d71c(button, 1);
            }
            if item.image != 0 {
                gui::gui_toolkit_fn_03d67c(button, item.image);
            }
            gui::gui_toolkit_fn_03d78c(button, unlisted_code_0423d8 as *const () as usize as u32, i as u32 + 1);
            gui::gui_toolkit_fn_03ed80(x + LABEL_DX, y as u32 + LABEL_DY);
            gui::gui_toolkit_fn_03edf0(item.name, LABEL_STYLE);
            y -= BUTTON_STEP;
        } else if item.flags & ITEM_GRAPHICAL_ONLY == 0 {
            if item.flags & ITEM_DISABLED == 0 {
                unsafe { printf_with_newline_handling(ITEM_FORMAT.as_ptr(), i + 1, item.name) };
            } else {
                unsafe { printf_with_newline_handling(NEWLINE_FORMAT.as_ptr()) };
            }
        }
    }
    if graphical {
        gui::gui_toolkit_fn_03d48c();
    }
    set_output_column(0);
}

/// Print the prompt, read a line (or a key press on the graphical menu) and return the item it
/// names; null when the read gave nothing or the number is not on the menu.
#[cfg(target_arch = "mips")]
pub fn read_menu_selection(menu: &Menu) -> *mut MenuItem {
    use crate::libc_stdio::*;
    *MENU_KEY.get() = 0;
    let items = unsafe { core::slice::from_raw_parts(menu.items, menu.count as usize) };
    let mut line = [0u8; 128];
    loop {
        if *GRAPHICAL_MENU.get() == 0 {
            unsafe { printf_console(PROMPT_FORMAT.as_ptr(), menu.prompt) };
            if gets_console(line.as_mut_ptr()).is_null() {
                return core::ptr::null_mut();
            }
        } else {
            let mut key = 0i32;
            while key == 0 {
                if crate::arcs_io::GetReadStatus(0) == 0 {
                    key = getchar_console();
                } else if *MENU_KEY.get() != 0 {
                    key = *MENU_KEY.get() as i32;
                    *MENU_KEY.get() = 0;
                }
            }
            if key == -1 {
                continue;
            }
            line[0] = key as u8;
            line[1] = 0;
        }
        if line[0] == 0 {
            return core::ptr::null_mut();
        }
        let n = selection_number(&line);
        if let Some(n) = n {
            if let Some(i) = chosen_item(n, items, *GRAPHICAL_MENU.get() != 0) {
                return unsafe { menu.items.add(i) };
            }
            if *GRAPHICAL_MENU.get() == 0 {
                unsafe { printf_console(NOT_ON_MENU.as_ptr(), n) };
            }
        }
        if *GRAPHICAL_MENU.get() != 0 {
            crate::crash_hooks::crash_hook_noop();
            continue;
        }
        unsafe { printf_console(ENTER_NUMBER.as_ptr(), visible_count(items)) };
        return core::ptr::null_mut();
    }
}

/// Run `menu`: draw it, read a choice, check the password for a protected item, call its handler,
/// and draw it again after the handler returns, until a handler returns non-zero.
#[cfg(target_arch = "mips")]
pub fn run_menu(menu: &Menu) {
    let graphical = || *GRAPHICAL_MENU.get() != 0;
    *GRAPHICAL_MENU.get() = u32::from(graphical_menu_enabled());
    if graphical() {
        set_console_menu_mode(1, 0);
    }
    let mut redraw = true;
    loop {
        if redraw {
            draw_menu(menu);
        }
        let item = read_menu_selection(menu);
        // After a refused or empty choice the text menu is drawn again; the graphical one is not.
        redraw = !graphical();
        if item.is_null() {
            continue;
        }
        let item = unsafe { &*item };
        if item.flags & ITEM_PASSWORD != 0 && crate::password::check_prom_password() == 0 {
            continue;
        }
        if graphical() {
            set_console_menu_mode(0, 0);
        }
        let handler = item.handler.unwrap_or(no_handler);
        if handler() != 0 {
            return;
        }
        if graphical() {
            set_console_menu_mode(1, 0);
        }
        redraw = true;
    }
}

#[cfg(target_arch = "mips")]
fn no_handler() -> u32 {
    0
}

/// Fill in the six menu items: text, handler, flags and button picture.
#[cfg(target_arch = "mips")]
pub fn maintenance_menu_define() {
    use crate::menu_actions as act;
    let items = MENU_ITEMS.get();
    let define = |i: usize, name: &'static [u8], handler: fn() -> u32, add_flags: u32, items: &mut [MenuItem; ITEM_COUNT]| {
        items[i].name = name.as_ptr();
        items[i].handler = Some(handler);
        items[i].image = crate::gui_toolkit::button_image(i as u32);
        items[i].flags |= add_flags;
    };
    define(0, ITEM_START_SYSTEM, act::start_system_item, 0, items);
    define(1, ITEM_INSTALL, act::install_item, ITEM_PASSWORD, items);
    define(2, ITEM_DIAGNOSTICS, act::diagnostics_item, ITEM_PASSWORD, items);
    define(3, ITEM_RECOVER, act::recover_item, ITEM_PASSWORD, items);
    define(4, ITEM_MONITOR, act::monitor_item, ITEM_PASSWORD, items);
    define(5, ITEM_KEYBOARD, act::keyboard_item, ITEM_GRAPHICAL_ONLY, items);
}

/// The Ctrl-C and Esc handler: a new line, the timeout signal ignored from now on, and back to the
/// top of the menu loop.
#[cfg(target_arch = "mips")]
pub extern "C" fn menu_signal_handler() {
    if !crate::console_open::console_is_display() {
        unsafe { crate::libc_stdio::printf_console(NEWLINE_FORMAT.as_ptr()) };
    }
    crate::signals::signal_set_handler(SIGNAL_TIMEOUT, SIGNAL_IGNORE);
    crate::libc_setjmp::longjmp(MENU_JUMP_BUFFER.as_ptr().cast(), 1);
}

/// Draw the menu and run it; when it returns, run the command monitor, then draw it again. Never returns.
#[cfg(target_arch = "mips")]
pub fn maintenance_menu_loop() -> ! {
    use crate::env_core::getenv;
    crate::arcs_restart_block::set_restart_flags(RESTART_FLAG_MENU);
    maintenance_menu_define();
    crate::signals::signal_set_handler(SIGNAL_INTERRUPT, menu_signal_handler as *const () as usize as u32);
    crate::hw_primitives::set_leds(LAMP_MENU);
    loop {
        crate::libc_setjmp::setjmp(MENU_JUMP_BUFFER.as_ptr().cast());
        crate::arcs_io::close_stale_descriptors();
        if getenv(VERBOSE_VAR.as_ptr()).is_null() {
            *crate::env_core::ENV_VERBOSE.get() = 0;
        }
        let diskless = getenv(DISKLESS_VAR.as_ptr());
        let items = MENU_ITEMS.get();
        for item in items.iter_mut() {
            item.flags &= !ITEM_DISABLED;
        }
        if !diskless.is_null() && unsafe { *diskless } == b'1' {
            items[INSTALL_ITEM].flags |= ITEM_DISABLED;
            items[RECOVER_ITEM].flags |= ITEM_DISABLED;
        }
        run_menu(MAIN_MENU.get());
        crate::libc_setjmp::setjmp(MENU_JUMP_BUFFER.as_ptr().cast());
        crate::arcs_io::close_stale_descriptors();
        crate::arcs_io::idle_poll();
        if getenv(VERBOSE_VAR.as_ptr()).is_null() {
            *crate::env_core::ENV_VERBOSE.get() = 1;
        }
        crate::monitor_commands::monitor_command_loop(crate::monitor_commands::command_table(), MONITOR_PROMPT.as_ptr(), 1, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_number_reads_digits_up_to_the_end_or_newline() {
        assert_eq!(selection_number(b"3\0"), Some(3));
        assert_eq!(selection_number(b"12\n\0"), Some(12));
        assert_eq!(selection_number(b"007\0"), Some(7));
        assert_eq!(selection_number(b"\n\0"), Some(0));
        assert_eq!(selection_number(b"a\0"), None);
        assert_eq!(selection_number(b"3a\0"), None);
        assert_eq!(selection_number(b"3 \0"), None);
        assert_eq!(selection_number(b"-1\0"), None);
        // A long digit string wraps the way SGI's multiply does.
        assert_eq!(selection_number(b"4294967297\0"), Some(1));
    }

    fn items(flags: &[u32]) -> Vec<MenuItem> {
        flags.iter().map(|&flags| MenuItem { flags, ..MenuItem::empty() }).collect()
    }

    #[test]
    fn a_choice_must_be_in_range_enabled_and_shown() {
        let it = items(&[0, ITEM_PASSWORD, ITEM_DISABLED, ITEM_PASSWORD | ITEM_DISABLED, ITEM_PASSWORD, ITEM_GRAPHICAL_ONLY]);
        assert_eq!(chosen_item(1, &it, false), Some(0));
        assert_eq!(chosen_item(2, &it, false), Some(1));
        assert_eq!(chosen_item(3, &it, false), None);
        assert_eq!(chosen_item(4, &it, false), None);
        assert_eq!(chosen_item(5, &it, false), Some(4));
        assert_eq!(chosen_item(6, &it, false), None);
        assert_eq!(chosen_item(6, &it, true), Some(5));
        assert_eq!(chosen_item(0, &it, false), None);
        assert_eq!(chosen_item(7, &it, false), None);
        assert_eq!(chosen_item(-1, &it, true), None);
    }

    #[test]
    fn the_range_message_counts_items_before_the_first_graphical_only() {
        assert_eq!(visible_count(&items(&[0, 2, 2, 2, 2, ITEM_GRAPHICAL_ONLY])), 5);
        assert_eq!(visible_count(&items(&[0, 0])), 2);
        assert_eq!(visible_count(&items(&[ITEM_GRAPHICAL_ONLY, 0])), 0);
    }

    #[test]
    fn button_press_leaves_its_digit() {
        unlisted_code_0423d8(0, 3);
        assert_eq!(*MENU_KEY.get(), u32::from(b'3'));
    }
}
