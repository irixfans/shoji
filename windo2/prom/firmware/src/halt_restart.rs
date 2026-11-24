//! The handlers for start reasons 3 to 6: the power-off and restart messages, the power-off, the
//! restart and the unable-to-boot prompt, and the way back into the first stage.

use crate::halt_restart_regs::*;

const POWER_OFF_TEXT: &[u8] = b"\n\nOkay to power off the system now.\n\nPress RESET button to restart.\0";
const RESTART_TEXT: &[u8] = b"\n\nOkay to power off the system now.\n\nPress any key to restart.\0";
const UNABLE_TO_BOOT: &[u8] = b"Unable to boot; press any key to continue: \0";
const ASSERT_EXPR: &[u8] = b"IMPOSSIBLE\0";
const ASSERT_FILE: &[u8] = b"finit.c\0";
const ASSERT_LINE: u32 = 593;
/// The restart dialog's button list: caption 1, then the -1 end marker.
static RESTART_BUTTONS: [i32; 2] = [1, -1];

/// Dialog flags: centred text in the small font.
const DIALOG_FLAGS: u32 = 3;
const NEWLINE: u32 = b'\n' as u32;

/// Reason 3: say it is safe to power off, wait for a key on a text console, then hard reset.
pub fn reason_power_off_message() {
    if !ext::console_is_display() {
        ext::printf_console(POWER_OFF_TEXT);
        ext::getchar_console();
        ext::putchar_console(NEWLINE);
    } else {
        if ext::graphical_menu_enabled() {
            ext::set_console_menu_mode(1, 1);
        }
        ext::dialog(POWER_OFF_TEXT, &[], 0, DIALOG_FLAGS);
    }
    ext::cpu_harreset();
}

/// Reason 4: power off, passing the first argument on unchanged.
pub fn reason_power_off(alarm: u32) {
    ext::power_off(alarm);
}

/// Reason 5: say the system can be powered off and wait for a key, then go on to the menu.
pub fn reason_restart_message() {
    if ext::graphical_menu_enabled() {
        ext::set_console_menu_mode(1, 1);
    }
    ext::dialog(RESTART_TEXT, &RESTART_BUTTONS, 0, DIALOG_FLAGS);
    if ext::graphical_menu_enabled() {
        ext::set_console_menu_mode(0, 2);
    }
    ext::autoboot_check();
    ext::maintenance_menu_loop();
}

/// Reason 6: the boot failed. With the graphical menu on and VERBOSE unset, switch it to text
/// mode; otherwise turn on the text attributes and hide the cursor. Try the start-system step
/// once more, and if it fails ask for a key; then enter the interactive monitor.
pub fn reason_unable_to_boot() {
    if ext::verbose() == 0 && ext::graphical_menu_enabled() {
        ext::set_console_menu_mode(1, 0);
    } else {
        ext::terminal_attribute_on();
        ext::terminal_hide_cursor();
    }
    if ext::start_system(0, 0, 0) != 0 {
        ext::putchar_console(NEWLINE);
        ext::console_mode_switch(1, 1);
        ext::terminal_show_cursor();
        ext::printf_with_newline(UNABLE_TO_BOOT);
        ext::getchar_console();
        ext::putchar_console(NEWLINE);
    }
    ext::enter_interactive();
}

/// Start the firmware again through the first stage, with the restart reason.
pub fn reason_restart_first_stage() {
    ext::first_stage(REASON_RESTART, 0);
}

/// The start-reason dispatch for reasons 3 to 6. The audio set-up runs before 3 to 5; a handler
/// that returns leaves the dispatch at an impossible state.
pub fn dispatch_halt_reason(reason: u32) {
    if reason != 6 {
        ext::av_volume_init(1);
    }
    match reason {
        3 => reason_power_off_message(),
        4 => reason_power_off(AV_INIT_LEFTOVER),
        5 => reason_restart_message(),
        _ => reason_unable_to_boot(),
    }
    ext::assert_fail(ASSERT_EXPR, ASSERT_FILE, ASSERT_LINE);
}

#[cfg(not(test))]
mod ext {
    use super::FIRST_STAGE_ENTRY;
    use crate::{arcs_entry_stubs, autoboot_check, assert_panic, boot_start_system, console_open, env_core,
        gui_toolkit, libc_stdio, menu_loop, power_off_reset, start};

    pub fn console_is_display() -> bool {
        console_open::console_is_display()
    }

    pub fn graphical_menu_enabled() -> bool {
        menu_loop::graphical_menu_enabled()
    }

    pub fn set_console_menu_mode(mode: u32, flags: u32) {
        menu_loop::set_console_menu_mode(mode, flags)
    }

    pub fn printf_console(text: &[u8]) {
        unsafe { libc_stdio::printf_console(text.as_ptr()) };
    }

    pub fn printf_with_newline(text: &[u8]) {
        unsafe { libc_stdio::printf_with_newline_handling(text.as_ptr()) };
    }

    pub fn getchar_console() {
        libc_stdio::getchar_console();
    }

    pub fn putchar_console(c: u32) {
        libc_stdio::putchar_console(c);
    }

    pub fn dialog(text: &[u8], buttons: &[i32], kind: u32, flags: u32) {
        let list = if buttons.is_empty() { 0 } else { buttons.as_ptr() as usize as u32 };
        gui_toolkit::gui_toolkit_fn_03bac8(text.as_ptr() as usize as u32, list, kind, flags);
    }

    pub fn cpu_harreset() {
        power_off_reset::cpu_harreset();
    }

    pub fn power_off(alarm: u32) {
        power_off_reset::power_off(alarm);
    }

    pub fn autoboot_check() {
        autoboot_check::autoboot_check();
    }

    pub fn maintenance_menu_loop() {
        menu_loop::maintenance_menu_loop();
    }

    pub fn verbose() -> u32 {
        *env_core::ENV_VERBOSE.get()
    }

    pub fn terminal_attribute_on() {
        libc_stdio::terminal_attribute_on();
    }

    pub fn terminal_hide_cursor() {
        libc_stdio::terminal_hide_cursor();
    }

    pub fn terminal_show_cursor() {
        libc_stdio::terminal_show_cursor();
    }

    pub fn console_mode_switch(mode: u32, quiet: u32) {
        let resume = arcs_entry_stubs::arcs_enter_interactive_stub as *const () as usize as u32;
        libc_stdio::console_mode_switch(resume, mode, quiet);
    }

    pub fn start_system(a: u32, b: u32, c: u32) -> u32 {
        boot_start_system::start_system(a, b, c as usize as *const u8)
    }

    pub fn enter_interactive() {
        arcs_entry_stubs::arcs_enter_interactive_stub();
    }

    pub fn assert_fail(expr: &[u8], file: &[u8], line: u32) {
        assert_panic::assert_fail(expr.as_ptr(), file.as_ptr(), line);
    }

    pub fn first_stage(reason: u32, arg: u32) {
        let entry: extern "C" fn(u32, u32) = unsafe { core::mem::transmute(FIRST_STAGE_ENTRY as usize) };
        entry(reason, arg);
    }

    pub fn av_volume_init(reason: u32) {
        crate::audio_chime::av_volume_init(reason);
    }
}

#[cfg(test)]
mod ext {
    use std::cell::RefCell;

    use super::{ASSERT_EXPR, ASSERT_FILE, POWER_OFF_TEXT, RESTART_TEXT, UNABLE_TO_BOOT};

    /// Raised by the routines that never return on the stock path; the test runner catches it.
    pub struct Stop;

    #[derive(Clone, Copy, Default)]
    pub struct Answers {
        pub display: bool,
        pub graphical: bool,
        pub start: u32,
        pub verbose: u32,
    }

    thread_local! {
        pub static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        pub static ANSWERS: RefCell<Answers> = RefCell::new(Answers::default());
    }

    fn log(line: String) {
        LOG.with(|l| l.borrow_mut().push(line));
    }

    fn answers() -> Answers {
        ANSWERS.with(|a| *a.borrow())
    }

    fn stop() -> ! {
        std::panic::resume_unwind(Box::new(Stop))
    }

    fn label(text: &[u8]) -> &'static str {
        let t = text.strip_suffix(&[0]).unwrap_or(text);
        let is = |s: &[u8]| t == &s[..s.len() - 1];
        if is(POWER_OFF_TEXT) {
            "power_off_text"
        } else if is(RESTART_TEXT) {
            "restart_text"
        } else if is(UNABLE_TO_BOOT) {
            "unable_to_boot"
        } else if is(ASSERT_EXPR) {
            "assert_expr"
        } else if is(ASSERT_FILE) {
            "assert_file"
        } else {
            "unknown"
        }
    }

    pub fn console_is_display() -> bool {
        log("console_is_display".into());
        answers().display
    }

    pub fn graphical_menu_enabled() -> bool {
        log("graphical_menu_enabled".into());
        answers().graphical
    }

    pub fn set_console_menu_mode(mode: u32, flags: u32) {
        log(format!("set_console_menu_mode {mode} {flags}"));
    }

    pub fn printf_console(text: &[u8]) {
        log(format!("printf_console {}", label(text)));
    }

    pub fn printf_with_newline(text: &[u8]) {
        log(format!("printf_with_newline {}", label(text)));
    }

    pub fn getchar_console() {
        log("getchar_console".into());
    }

    pub fn putchar_console(c: u32) {
        log(format!("putchar_console {c}"));
    }

    pub fn dialog(text: &[u8], buttons: &[i32], kind: u32, flags: u32) {
        let list = if buttons.is_empty() {
            "none".to_string()
        } else {
            format!("[{}]", buttons.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(","))
        };
        log(format!("dialog {} {list} {kind} {flags}", label(text)));
    }

    pub fn cpu_harreset() {
        log("cpu_harreset".into());
    }

    pub fn power_off(alarm: u32) {
        log(format!("power_off {alarm:08x}"));
    }

    pub fn autoboot_check() {
        log("autoboot_check".into());
    }

    pub fn maintenance_menu_loop() {
        log("maintenance_menu_loop".into());
        stop()
    }

    pub fn verbose() -> u32 {
        answers().verbose
    }

    pub fn terminal_attribute_on() {
        log("terminal_attribute_on".into());
    }

    pub fn terminal_hide_cursor() {
        log("terminal_hide_cursor".into());
    }

    pub fn terminal_show_cursor() {
        log("terminal_show_cursor".into());
    }

    pub fn console_mode_switch(mode: u32, quiet: u32) {
        log(format!("console_mode_switch {mode} {quiet}"));
    }

    pub fn start_system(a: u32, b: u32, c: u32) -> u32 {
        log(format!("start_system {a} {b} {c}"));
        answers().start
    }

    pub fn enter_interactive() {
        log("enter_interactive".into());
    }

    pub fn assert_fail(expr: &[u8], file: &[u8], line: u32) {
        log(format!("assert_fail {} {} {line}", label(expr), label(file)));
        stop()
    }

    pub fn first_stage(reason: u32, arg: u32) {
        log(format!("first_stage {reason} {arg}"));
        stop()
    }

    /// The audio set-up logs nothing on the stock side: it runs as stock code there.
    pub fn av_volume_init(_reason: u32) {}
}

#[cfg(test)]
mod tests {
    use super::ext::{self, Answers, Stop};
    use super::*;

    const STOCK: &str = include_str!("../tests/halt_restart_stock.txt");

    /// Each scenario: its name in the stock recording, the stand-in answers and the call.
    const CASES: &[(&str, bool, bool, u32, u32, fn())] = &[
        ("power_off_message_text", false, false, 0, 0, reason_power_off_message),
        ("power_off_message_display", true, false, 0, 0, reason_power_off_message),
        ("power_off_message_graphical", true, true, 0, 0, reason_power_off_message),
        ("power_off", false, false, 0, 0, || reason_power_off(AV_INIT_LEFTOVER)),
        ("restart_message_text", false, false, 0, 0, reason_restart_message),
        ("restart_message_graphical", true, true, 0, 0, reason_restart_message),
        ("unable_to_boot_text_failed", false, false, 1, 0, reason_unable_to_boot),
        ("unable_to_boot_text_started", false, false, 0, 0, reason_unable_to_boot),
        ("unable_to_boot_graphical_failed", true, true, 1, 0, reason_unable_to_boot),
        ("unable_to_boot_verbose_failed", true, true, 1, 1, reason_unable_to_boot),
        ("restart_first_stage", false, false, 0, 0, reason_restart_first_stage),
        ("dispatch_power_off_message", false, false, 0, 0, || dispatch_halt_reason(3)),
        ("dispatch_power_off", false, false, 0, 0, || dispatch_halt_reason(4)),
        ("dispatch_restart_message", false, false, 0, 0, || dispatch_halt_reason(5)),
        ("dispatch_unable_to_boot", false, false, 0, 0, || dispatch_halt_reason(6)),
    ];

    /// The stock recording: the scenario sections, and the strings with their bytes.
    fn stock() -> (Vec<(&'static str, Vec<&'static str>)>, Vec<(&'static str, &'static str)>) {
        let mut sections = Vec::new();
        let mut strings = Vec::new();
        for line in STOCK.lines() {
            if let Some(name) = line.strip_prefix("== ") {
                sections.push((name, Vec::new()));
            } else if let Some(s) = line.strip_prefix("string ") {
                let (label, hex) = s.split_once(' ').unwrap();
                strings.push((label, hex));
            } else if let Some((_, body)) = sections.last_mut() {
                body.push(line);
            }
        }
        (sections, strings)
    }

    fn run(name: &str, answers: Answers, call: fn()) -> Vec<String> {
        ext::ANSWERS.with(|a| *a.borrow_mut() = answers);
        ext::LOG.with(|l| l.borrow_mut().clear());
        if let Err(e) = std::panic::catch_unwind(call) {
            assert!(e.is::<Stop>(), "{name} panicked");
        }
        ext::LOG.with(|l| l.borrow().clone())
    }

    #[test]
    fn every_scenario_matches_stock() {
        let (sections, _) = stock();
        assert_eq!(sections.len(), CASES.len());
        for &(name, display, graphical, start, verbose, call) in CASES {
            let stock_lines = sections.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name} missing")).1.clone();
            let answers = Answers { display, graphical, start, verbose };
            assert_eq!(run(name, answers, call), stock_lines, "{name}");
        }
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn strings_match_stock() {
        let (_, strings) = stock();
        let mine: [(&str, &[u8]); 5] = [
            ("power_off_text", POWER_OFF_TEXT),
            ("restart_text", RESTART_TEXT),
            ("unable_to_boot", UNABLE_TO_BOOT),
            ("assert_expr", ASSERT_EXPR),
            ("assert_file", ASSERT_FILE),
        ];
        for (label, bytes) in mine {
            let want = strings.iter().find(|(l, _)| *l == label).unwrap_or_else(|| panic!("{label} missing")).1;
            assert_eq!(hex(&bytes[..bytes.len() - 1]), want, "{label}");
        }
    }
}
