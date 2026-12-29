//! The command monitor: prompt loop, line expander and tokenizer, command table, and the built-in
//! commands help, version, exit, init, auto, reboot and ls. Other commands are called by module name.

#![allow(unused_unsafe)]
#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::libc_string_mem::ctype_flags;
use crate::libc_string_mem::ram::{lbu, lw, sw};
use crate::monitor_commands_regs::*;
use crate::rt::Global;

/// A failure the line parser reports: the text, then back to the prompt.
pub type Failure = &'static [u8];

// 0x81052d40, 0x81052d58 (the tokenizer's own copy of the second is 0x81052c8c), 0x81052d68
const UNDEFINED_VARIABLE: Failure = b"$variable not defined\0";
const LINE_TOO_LONG: Failure = b"Line too long\0";
const QUOTE_SYNTAX: Failure = b"quote syntax\0";

/// `ctype_flags` bits: white space, and letters or digits.
const CLASS_SPACE: u32 = 8;
const CLASS_WORD: u32 = 7;

/// Buffers and sizes. The expanded line holds at most 127 characters and the token at most 127;
/// the quote buffer is the 152 bytes between it and the next variable.
const BUFFER: usize = 128;
const QUOTE_BUFFER: usize = 152;
const LAST: usize = BUFFER - 1;
/// A quoted token stops growing here; plain text goes one past it.
const QUOTED_LIMIT: usize = LAST - 1;

/// The expanded line, token, variable name, quoted text and last line (for `!!`). They sit in the
/// late section because the early RAM statics have no room left.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
static EXPANDED: Global<[u8; BUFFER]> = Global::new([0; BUFFER]);
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
static TOKEN: Global<[u8; BUFFER]> = Global::new([0; BUFFER]);
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
static NAME: Global<[u8; BUFFER]> = Global::new([0; BUFFER]);
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
static QUOTED: Global<[u8; QUOTE_BUFFER]> = Global::new([0; QUOTE_BUFFER]);
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
static LAST_LINE: Global<[u8; BUFFER]> = Global::new([0; BUFFER]);
/// Where a parse failure returns to: the top of the prompt loop.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
static PROMPT_JUMP: Global<[u32; crate::libc_setjmp::JMP_BUF_WORDS]> = Global::new([0; crate::libc_setjmp::JMP_BUF_WORDS]);

fn is_space(c: u8) -> bool {
    ctype_flags(i32::from(c)) & CLASS_SPACE != 0
}

fn is_word(c: u8) -> bool {
    ctype_flags(i32::from(c)) & CLASS_WORD != 0
}

fn str_len(s: *const u8) -> usize {
    let mut n = 0;
    while unsafe { *s.add(n) } != 0 {
        n += 1;
    }
    n
}

/// Copies the text at `src`, with its end, to `dst`.
fn str_copy(dst: *mut u8, src: *const u8) {
    let mut i = 0;
    loop {
        let c = unsafe { *src.add(i) };
        unsafe { *dst.add(i) = c };
        if c == 0 {
            return;
        }
        i += 1;
    }
}

/// Appends the text at `src` to the bytes at `*out` while `*out` is below `limit`, moving `*out` on.
fn append_text(out: &mut *mut u8, limit: *mut u8, src: *const u8) {
    let mut i = 0;
    loop {
        let c = unsafe { *src.add(i) };
        if c == 0 || *out >= limit {
            return;
        }
        unsafe { **out = c };
        *out = unsafe { out.add(1) };
        i += 1;
    }
}

/// Appends `c` while `*out` is below `limit`.
fn append_byte(out: &mut *mut u8, limit: *mut u8, c: u8) {
    if *out < limit {
        unsafe { **out = c };
        *out = unsafe { out.add(1) };
    }
}

/// The text between the quote at `**pp` and the next `delim`, in the quote buffer; a backslash keeps
/// itself and the next character. Stock reads past the end after a final backslash (0x8103f734); we stop.
pub fn quote_text(pp: &mut *const u8, delim: u8) -> Result<*const u8, Failure> {
    let buf = QUOTED.as_ptr().cast::<u8>();
    let mut out = buf;
    let mut p = unsafe { (*pp).add(1) };
    let mut c = unsafe { *p };
    if c != 0 && c != delim {
        loop {
            unsafe { *out = c };
            if c == b'\\' {
                out = unsafe { out.add(1) };
                p = unsafe { p.add(1) };
                c = unsafe { *p };
                unsafe { *out = c };
            }
            p = unsafe { p.add(1) };
            c = unsafe { *p };
            out = unsafe { out.add(1) };
            if c == 0 || c == delim {
                break;
            }
        }
    }
    if c != delim {
        return Err(QUOTE_SYNTAX);
    }
    unsafe { *out = 0 };
    *pp = unsafe { p.add(1) };
    Ok(buf)
}

/// The variable name after the `$` at `**pp`: the `{...}` text, else the letters and digits that
/// follow (0x8103f644).
pub fn variable_name(pp: &mut *const u8) -> Result<*const u8, Failure> {
    let name = NAME.as_ptr().cast::<u8>();
    let mut p = unsafe { (*pp).add(1) };
    let c = unsafe { *p };
    if c == b'{' {
        let body = quote_text(&mut p, b'}')?;
        str_copy(name, body);
    } else if c != 0 && is_word(c) {
        let mut out = name;
        unsafe { *out = c };
        loop {
            p = unsafe { p.add(1) };
            out = unsafe { out.add(1) };
            let c = unsafe { *p };
            if c == 0 || !is_word(c) {
                break;
            }
            unsafe { *out = c };
        }
        unsafe { *out = 0 };
    } else {
        unsafe { *name = 0 };
    }
    *pp = p;
    Ok(name)
}

/// The line with `$name` and `${name}` replaced by their values (0x8103f350). `nested` is set inside
/// double quotes, where a `$` after a backslash still expands. `lookup` gives null for no value.
pub fn expand_variables(
    line: *const u8,
    nested: bool,
    lookup: &dyn Fn(*const u8) -> *const u8,
) -> Result<*const u8, Failure> {
    let base = EXPANDED.as_ptr().cast::<u8>();
    let limit = unsafe { base.add(LAST) };
    let mut p = line;
    let mut out = base;
    while unsafe { *p } != 0 {
        let c = unsafe { *p };
        match c {
            b'"' => {
                let mut joined = [0u8; BUFFER];
                let joined_limit = unsafe { joined.as_mut_ptr().add(LAST) };
                unsafe { *out = 0 };
                str_copy(joined.as_mut_ptr(), base);
                let mut at = unsafe { joined.as_mut_ptr().add(str_len(joined.as_ptr())) };
                let body = quote_text(&mut p, b'"')?;
                let inner = expand_variables(body, true, lookup)?;
                append_byte(&mut at, joined_limit, b'"');
                append_text(&mut at, joined_limit, inner);
                append_byte(&mut at, joined_limit, b'"');
                unsafe { *at = 0 };
                str_copy(base, joined.as_ptr());
                out = unsafe { base.add(str_len(base)) };
            }
            b'$' => {
                let name = variable_name(&mut p)?;
                let value = lookup(name);
                if value.is_null() {
                    return Err(UNDEFINED_VARIABLE);
                }
                append_text(&mut out, limit, value);
            }
            b'\'' => {
                let body = quote_text(&mut p, b'\'')?;
                append_byte(&mut out, limit, b'\'');
                append_text(&mut out, limit, body);
                append_byte(&mut out, limit, b'\'');
            }
            b'\\' => {
                // With no room the backslash is not stored and the next character is not taken.
                let mut c = c;
                if out < limit {
                    unsafe { *out = c };
                    out = unsafe { out.add(1) };
                    p = unsafe { p.add(1) };
                    c = unsafe { *p };
                }
                // A trailing backslash ends the line; never step past the terminator.
                if c == 0 {
                    break;
                }
                if nested && c == b'$' {
                    continue;
                }
                append_byte(&mut out, limit, c);
                p = unsafe { p.add(1) };
            }
            _ => {
                append_byte(&mut out, limit, c);
                p = unsafe { p.add(1) };
            }
        }
    }
    if out >= limit {
        return Err(LINE_TOO_LONG);
    }
    unsafe { *out = 0 };
    Ok(base)
}

/// The next word at `**pp` in the token buffer, null when empty; quoted parts join it without their
/// quotes, and a word that fills the buffer fails (0x8103e160).
pub fn next_word(pp: &mut *const u8) -> Result<*const u8, Failure> {
    let buf = TOKEN.as_ptr().cast::<u8>();
    let quoted_limit = unsafe { buf.add(QUOTED_LIMIT) };
    let plain_limit = unsafe { buf.add(LAST) };
    let mut out = buf;
    let mut p = *pp;
    let mut c = unsafe { *p };
    if is_space(c) {
        loop {
            p = unsafe { p.add(1) };
            c = unsafe { *p };
            if !is_space(c) {
                break;
            }
        }
    }
    if c != 0 && !is_space(c) {
        loop {
            if c == b'"' || c == b'\'' {
                let quote = c;
                p = unsafe { p.add(1) };
                c = unsafe { *p };
                if c != 0 && c != quote && out < quoted_limit {
                    unsafe { *out = c };
                    loop {
                        p = unsafe { p.add(1) };
                        c = unsafe { *p };
                        out = unsafe { out.add(1) };
                        if c == 0 || c == quote || out >= quoted_limit {
                            break;
                        }
                        unsafe { *out = c };
                    }
                }
                if c == quote {
                    p = unsafe { p.add(1) };
                    c = unsafe { *p };
                }
            } else {
                unsafe { *out = c };
                out = unsafe { out.add(1) };
                p = unsafe { p.add(1) };
                c = unsafe { *p };
            }
            if c == 0 || is_space(c) || out >= plain_limit {
                break;
            }
        }
    }
    if is_space(c) {
        loop {
            p = unsafe { p.add(1) };
            if !is_space(unsafe { *p }) {
                break;
            }
        }
    }
    *pp = p;
    unsafe { *out = 0 };
    if out == plain_limit {
        return Err(LINE_TOO_LONG);
    }
    Ok(if out == buf { core::ptr::null() } else { buf })
}

/// Splits `line` into words and appends each to the string table `table`; returns the count, or
/// 0 when a word is empty (0x8103e0d4). A table that is full prints its message and goes on.
#[cfg(target_arch = "mips")]
pub fn split_words(line: *const u8, table: *mut u8) -> Result<u32, Failure> {
    crate::string_table::strtab_init(table);
    let mut p = line;
    let mut count = 0;
    while unsafe { *p } != 0 {
        let word = next_word(&mut p)?;
        if word.is_null() {
            return Ok(0);
        }
        crate::string_table::strtab_delete(word, table);
        count += 1;
    }
    Ok(count)
}

// The module map's names for the three routines that only this module calls.
pub use {next_word as monitor_commands_fn_03e160, quote_text as monitor_commands_fn_03f734, variable_name as monitor_commands_fn_03f644};

/// A command's entry in the table: name (a leading dot hides it from `help`), handler, and the
/// usage text `help` and `print_usage` show. A null name ends the table.
#[repr(C)]
pub struct Command {
    pub name: *const u8,
    pub handler: Option<Handler>,
    pub usage: *const u8,
}

unsafe impl Sync for Command {}

/// What the loop calls: the word count, the words, the environment table and the command table.
pub type Handler = fn(u32, *mut *mut u8, u32, u32) -> u32;

/// Compares two texts byte by byte, like `strcmp`.
fn text_compare(a: *const u8, b: *const u8) -> i32 {
    let mut i = 0;
    loop {
        let (x, y) = unsafe { (*a.add(i), *b.add(i)) };
        if x != y {
            return i32::from(x) - i32::from(y);
        }
        if x == 0 {
            return 0;
        }
        i += 1;
    }
}

/// The entry of `table` named `name`, or null; a dot at the start of a table name is not part of
/// the name (0x8103e30c). The table must be null-terminated.
pub fn monitor_commands_fn_03e30c(table: *const Command, name: *const u8) -> *const Command {
    let mut entry = table;
    while !unsafe { (*entry).name }.is_null() {
        let mut listed = unsafe { (*entry).name };
        if unsafe { *listed } == b'.' {
            listed = unsafe { listed.add(1) };
        }
        if text_compare(listed, name) == 0 {
            return entry;
        }
        entry = unsafe { entry.add(1) };
    }
    core::ptr::null()
}

// 0x81052c8c is `Line too long` as `next_word` reports it; 0x81052c9c, 0x81052ca8, 0x81052cac,
// 0x81052cc0, 0x81052ccc, 0x81049258, 0x810529f0, 0x810537a0
#[cfg(target_arch = "mips")]
mod text {
    pub const USAGE: &[u8] = b"Usage: %s\n\0";
    pub const LINE: &[u8] = b"%s\n\0";
    pub const NOT_A_COMMAND: &[u8] = b"Not a command: %s\n\0";
    pub const COMMANDS: &[u8] = b"Commands:\n\0";
    pub const COMMAND_ITEM: &[u8] = b"\t%s\n\0";
    pub const VERSION: &[u8] = b"\n\nPROM Monitor (BE)\n%s\n\0";
    pub const NO_SOFT_RESET: &[u8] = b"Software reset not available on this CPU.\n\0";
    pub const PRESS_ANY_KEY: &[u8] = b"Unable to boot; press any key to continue: \0";
    // 0x81052c40, 0x81052c44, 0x81052c4c, 0x81052c58, 0x81052c74
    pub const STRING_FORMAT: &[u8] = b"%s\0";
    pub const REPEAT: &[u8] = b"!!\0";
    pub const KERNNAME: &[u8] = b"kernname\0";
    pub const UNABLE_TO_EXECUTE: &[u8] = b"Unable to execute %s: %s\n\0";
    pub const NOT_FOUND: &[u8] = b"%s: Command not found.\n\0";
    // 0x81054030, 0x81054058, 0x81054084, 0x81054088, 0x81054090, 0x81054094, 0x8105409c, 0x810540a0,
    // 0x810540a4
    pub const NO_PATH: &[u8] = b"No path information in environment.\n\0";
    pub const BAD_PATH: &[u8] = b"Invalid path information in environment.\n\0";
    pub const SLASH: &[u8] = b"/\0";
    pub const DIRECTORY_HEADER: &[u8] = b"%s:\n\0";
    pub const NEWLINE: &[u8] = b"\n\0";
    pub const TWO_STRINGS: &[u8] = b"%s%s\0";
    pub const TWO_SPACES: &[u8] = b"  \0";
    pub const NOTHING: &[u8] = b"\0";
}

/// The string table's word count, at the end of its 1136 bytes.
#[cfg(target_arch = "mips")]
const STRTAB_COUNT: usize = 1132;

#[cfg(target_arch = "mips")]
#[repr(C, align(4))]
struct WordTable([u8; crate::string_table::STRING_TABLE_SIZE]);

#[cfg(target_arch = "mips")]
fn env_table() -> u32 {
    *crate::env_core::ENV_TABLE_PTR.get() as usize as u32
}

#[cfg(target_arch = "mips")]
fn expect<T>(result: Result<T, Failure>) -> T {
    match result {
        Ok(v) => v,
        Err(message) => monitor_commands_fn_03f7f8(message.as_ptr()),
    }
}

/// Prints `message` and returns to the prompt loop; a line that does not parse ends here
/// (0x8103f7f8).
#[cfg(target_arch = "mips")]
pub fn monitor_commands_fn_03f7f8(message: *const u8) -> ! {
    unsafe { crate::libc_stdio::printf_console(text::LINE.as_ptr(), message) };
    crate::libc_setjmp::longjmp(PROMPT_JUMP.as_ptr().cast(), 1)
}

/// `expand_variables` over the environment, for the callers that parse a line (0x8103f350).
#[cfg(target_arch = "mips")]
pub fn monitor_commands_fn_03f350(line: *const u8, nested: u32) -> *const u8 {
    expect(expand_variables(line, nested != 0, &crate::env_core::getenv))
}

/// `split_words`, ending at the prompt when the line does not parse (0x8103e0d4).
#[cfg(target_arch = "mips")]
pub fn monitor_commands_fn_03e0d4(line: *const u8, table: *mut u8) -> u32 {
    expect(split_words(line, table))
}

/// Prints the usage line of `entry` (0x8103e390).
#[cfg(target_arch = "mips")]
pub fn print_usage(entry: *const Command) {
    unsafe { crate::libc_stdio::printf_console(text::USAGE.as_ptr(), (*entry).usage) };
}

/// `help`: with no words the usage of every command whose name has no leading dot; with words
/// the usage of each one, or that it is not a command (0x8103e3bc).
#[cfg(target_arch = "mips")]
pub fn help_command(argc: u32, argv: *mut *mut u8, _env: u32, table: u32) -> u32 {
    use crate::libc_stdio::printf_console;
    let table = table as *const Command;
    if (argc as i32) < 2 {
        unsafe { printf_console(text::COMMANDS.as_ptr()) };
        let mut entry = table;
        while !unsafe { (*entry).name }.is_null() {
            if unsafe { *(*entry).name } != b'.' {
                unsafe { printf_console(text::COMMAND_ITEM.as_ptr(), (*entry).usage) };
            }
            entry = unsafe { entry.add(1) };
        }
        return 0;
    }
    for i in 1..argc as usize {
        let name = unsafe { *argv.add(i) };
        let found = monitor_commands_fn_03e30c(table, name);
        if found.is_null() {
            unsafe { printf_console(text::NOT_A_COMMAND.as_ptr(), name) };
        } else {
            unsafe { printf_console(text::LINE.as_ptr(), (*found).usage) };
        }
    }
    0
}

/// `version`: the monitor line and the firmware's version text (0x810002fc).
#[cfg(target_arch = "mips")]
pub fn version_command(_argc: u32, _argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    let version = crate::fw_version_segment::fw_version_segment_fn_003fa4();
    unsafe { crate::libc_stdio::printf_console(text::VERSION.as_ptr(), version as usize as *const u8) };
    0
}

/// `init`: starts again through the first stage with reason 7 (0x8100033c).
#[cfg(target_arch = "mips")]
pub fn init_command(_argc: u32, _argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    let first_stage: extern "C" fn(u32, u32) -> u32 = unsafe { core::mem::transmute(FIRST_STAGE_ENTRY as usize) };
    first_stage(FIRST_STAGE_REASON_INIT, 0)
}

/// `exit`: leaves the monitor for the menu through the ARCS vector (0x81045dd0).
#[cfg(target_arch = "mips")]
pub fn exit_command(_argc: u32, _argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    crate::arcs_entry_stubs::arcs_enter_interactive_stub();
    0
}

/// `reboot`: a software reset, which this firmware cannot do on the CPUs it runs on (0x81039a80).
#[cfg(target_arch = "mips")]
pub fn reboot_command(_argc: u32, _argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    crate::power_off_reset::cpu_harreset();
    unsafe { crate::libc_stdio::printf_console(text::NO_SOFT_RESET.as_ptr()) };
    0
}

/// `auto`: starts the system the way the menu's first item does, and on a return waits for a key
/// before going back to the menu (0x81045510).
#[cfg(target_arch = "mips")]
pub fn auto_command(_argc: u32, _argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    use crate::libc_stdio::*;
    if *crate::env_core::ENV_VERBOSE.get() == 0 && crate::menu_loop::graphical_menu_enabled() {
        crate::menu_loop::set_console_menu_mode(1, 0);
    } else {
        terminal_attribute_on();
        terminal_hide_cursor();
    }
    crate::boot_start_system::start_system(0, 0, core::ptr::null());
    putchar_console(u32::from(b'\n'));
    console_mode_switch(crate::arcs_entry_stubs::arcs_enter_interactive_stub as *const () as usize as u32, 1, 1);
    terminal_show_cursor();
    unsafe { printf_console(text::PRESS_ANY_KEY.as_ptr()) };
    getchar_console();
    putchar_console(u32::from(b'\n'));
    crate::arcs_entry_stubs::arcs_enter_interactive_stub();
    0
}

/// 1 when a descriptor of a type other than 3 holds the range, 0 when it is outside the two
/// direct-mapped windows or in a type-3 descriptor, all ones when no descriptor holds it. `next` is
/// GetMemoryDescriptor (0x81039980).
pub fn range_status(addr: u32, len: u32, next: &dyn Fn(u32) -> u32) -> u32 {
    if !(KSEG0_BASE..KSEG2_BASE).contains(&addr) {
        return 0;
    }
    let physical = addr & PHYSICAL_MASK;
    let mut desc = next(0);
    while desc != 0 {
        let first = lw(desc + DESC_BASE_PAGE);
        let end = first.wrapping_add(lw(desc + DESC_PAGE_COUNT)) << PAGE_SHIFT;
        if physical >= first << PAGE_SHIFT && end >= physical.wrapping_add(len) {
            break;
        }
        desc = next(desc);
    }
    if desc == 0 {
        return u32::MAX;
    }
    u32::from(lw(desc + DESC_TYPE) != DESC_TYPE_REPORTED_ZERO)
}

#[cfg(target_arch = "mips")]
pub fn monitor_command_helper_39980(addr: u32, len: u32) -> u32 {
    range_status(addr, len, &|prev| crate::memory_descriptors::GetMemoryDescriptor(prev))
}

/// A number with an optional size suffix: K or k times 1024, M or m times 2^20, P or p times 4096.
/// Stores the value to `*out` and returns where the number and suffix end (0x81046e00).
pub fn monitor_commands_fn_046e00(text: *const u8, out: *mut u32) -> *const u8 {
    let end = crate::libc_strtol::strtoul_base(text, out);
    let shift = match lbu(end as usize as u32) as u8 {
        b'K' | b'k' => 10,
        b'M' | b'm' => 20,
        b'P' | b'p' => 12,
        _ => return end,
    };
    sw(out as usize as u32, lw(out as usize as u32) << shift);
    (end as usize as u32 + 1) as usize as *const u8
}

/// The same as `monitor_commands_fn_046e00` (0x81046e98).
pub fn monitor_commands_fn_046e98(text: *const u8, out: *mut u32) -> *const u8 {
    monitor_commands_fn_046e00(text, out)
}

/// `monitor_commands_fn_046e00` for a 64-bit value: `out` is two words, high word first
/// (0x81046eb8).
pub fn monitor_commands_fn_046eb8(text: *const u8, out: *mut u32) -> *const u8 {
    let end = crate::libc_strtol::strtoull_base(text, out);
    let factor: u64 = match lbu(end as usize as u32) as u8 {
        b'K' | b'k' => 0x400,
        b'M' | b'm' => 0x10_0000,
        b'P' | b'p' => 0x1000,
        _ => return end,
    };
    let at = out as usize as u32;
    let value = (u64::from(lw(at)) << 32) | u64::from(lw(at + 4));
    let value = crate::libgcc_helpers::mul_64(value, factor);
    sw(at, (value >> 32) as u32);
    sw(at + 4, value as u32);
    (end as usize as u32 + 1) as usize as *const u8
}

/// The CPU's trapping divide stops the machine on a zero or overflowing divisor.
fn divide_trap() -> ! {
    #[cfg(target_arch = "mips")]
    crate::unreached("monitor range divide");
    #[cfg(not(target_arch = "mips"))]
    panic!("divide trap");
}

/// A range `START`, `START#COUNT` or `START:END` in units of `size`: writes start (rounded down),
/// count (at least 1) and size to `out`; returns 0 when the text is not a range (0x8103e4c8).
pub fn monitor_commands_fn_03e4c8(text: *const u8, size: u32, out: *mut u32) -> u32 {
    let at = out as usize as u32;
    let end = crate::libc_strtol::libc_strtol_fn_03e948(text, out);
    let mask = !size.wrapping_sub(1);
    sw(at, lw(at) & mask);
    match lbu(end as usize as u32) as u8 {
        0 => sw(at + 4, 1),
        marker @ (b'#' | b':') => {
            let tail = monitor_commands_fn_046e00((end as usize as u32 + 1) as usize as *const u8, (at + 4) as usize as *mut u32);
            if lbu(tail as usize as u32) != 0 {
                return 0;
            }
            if marker == b':' {
                let span = (lw(at + 4) & mask).wrapping_sub(lw(at)) as i32;
                sw(at + 4, span.checked_div(size as i32).unwrap_or_else(|| divide_trap()) as u32);
            }
        }
        _ => return 0,
    }
    if lw(at + 4) == 0 {
        sw(at + 4, 1);
    }
    sw(at + 8, size);
    1
}

/// `ls`: lists the directories named, or those of SystemPartition and OSLoadPartition, wrapped at
/// 78 columns (0x81048400).
#[cfg(target_arch = "mips")]
pub fn ls_command(argc: u32, argv: *mut *mut u8, env: u32, _table: u32) -> u32 {
    use crate::arcs_io::{Close, GetDirectoryEntry, Open};
    use crate::libc_stdio::printf_console;
    use crate::libc_string_mem::{strcat, strcpy};
    let mut words = WordTable([0; crate::string_table::STRING_TABLE_SIZE]);
    let (mut argc, mut argv) = (argc, argv);
    if argc == 1 {
        let paths = crate::boot_start_system::boot_start_system_fn_048d30();
        if paths == 0 {
            unsafe { printf_console(text::NO_PATH.as_ptr()) };
            return 1;
        }
        let count = monitor_commands_fn_03e0d4(paths as usize as *const u8, words.0.as_mut_ptr());
        if count == 0 {
            unsafe { printf_console(text::BAD_PATH.as_ptr()) };
            return 1;
        }
        // The words start one slot in, as if the table held the command word first.
        argc = count + 1;
        argv = words.0.as_mut_ptr().cast::<*mut u8>().wrapping_sub(1);
    }
    let report = |code: u32, path: *const u8| crate::libc_errno_strings::libc_errno_strings_fn_0465b0(code as i32, path);
    for i in 1..argc as usize {
        let path = unsafe { *argv.add(i) };
        let mut fd = 0u32;
        let mut code = Open(path, OPEN_DIRECTORY, &mut fd);
        if code == ERR_NOT_DIRECTORY {
            // A name that is not a directory is tried again with a slash after it.
            let mut slashed = [0u8; 148];
            strcpy(slashed.as_mut_ptr(), path);
            strcat(slashed.as_mut_ptr(), text::SLASH.as_ptr());
            if Open(slashed.as_ptr(), OPEN_DIRECTORY, &mut fd) != 0 {
                report(code, path);
                continue;
            }
            code = 0;
        }
        if code != 0 {
            if code != ERR_NO_MEDIA {
                report(code, path);
            }
            continue;
        }
        unsafe { printf_console(text::DIRECTORY_HEADER.as_ptr(), path) };
        let mut entries = [0u8; DIRENT_SIZE * DIRENT_BATCH as usize];
        let mut got = 0u32;
        let mut column = 0u32;
        let mut printed = false;
        let mut result = GetDirectoryEntry(fd, entries.as_mut_ptr(), DIRENT_BATCH, &mut got);
        let mut abandoned = false;
        'listing: while result == 0 && got != 0 {
            for n in 0..got as usize {
                let entry = unsafe { entries.as_mut_ptr().add(n * DIRENT_SIZE) };
                let name_len = u32::from_be_bytes(unsafe { [*entry, *entry.add(1), *entry.add(2), *entry.add(3)] });
                if name_len > NAME_MAX {
                    // A name this long ends the listing, without the newline or the status check.
                    unsafe { *entry.add(DIRENT_LAST) = 0 };
                    abandoned = true;
                    break 'listing;
                }
                printed = true;
                let mut end = column + name_len;
                if end > LINE_WIDTH {
                    unsafe { printf_console(text::NEWLINE.as_ptr()) };
                    column = 0;
                    end = name_len;
                }
                let gap = if column != 0 { text::TWO_SPACES } else { text::NOTHING };
                unsafe { printf_console(text::TWO_STRINGS.as_ptr(), gap.as_ptr(), entry.add(DIRENT_NAME)) };
                column = end + 2;
            }
            result = GetDirectoryEntry(fd, entries.as_mut_ptr(), DIRENT_BATCH, &mut got);
        }
        if !abandoned {
            if printed {
                unsafe { printf_console(text::NEWLINE.as_ptr()) };
            }
            if result != 0 && result != ERR_NOT_DIRECTORY {
                report(result, path);
            }
        }
        let closed = Close(fd);
        if closed != 0 {
            report(closed, path);
        }
    }
    0
}

/// The command table, in the stock order: the name, the handler and the usage text of each
/// command. The addresses above each line are those of the stock name and usage strings.
#[cfg(target_arch = "mips")]
// Global keeps the table in .data, where stock has it; a plain static lands in .rodata and overflows.
pub static COMMANDS: Global<[Command; 29]> = Global::new([
    // 0x81048e70, 0x81048e78
    command(b"auto\0", auto_command, b"autoboot:\tauto\0"),
    // 0x81048e88, 0x81048e90
    command(b"boot\0", crate::boot_start_system::boot_command, b"boot:\t\tboot [-f FILE] [-n] [ARGS]\0"),
    // 0x81048eb4, 0x81048ec0
    command(b".checksum\0", crate::memory_commands::checksum_command, b"checksum:\tchecksum RANGE\0"),
    // 0x81048edc, 0x81048ee4
    command(b"date\0", date_handler(crate::date_time::date_command), b"date:\t\tdate [mmddhhmm[ccyy|yy][.ss]]\0"),
    // 0x81048f0c, 0x81048f14
    command(b".dump\0", crate::memory_commands::dump_command, b"dump:\t\tdump [-(b|h|w)] [-(o|d|u|x|c|B)] RANGE\0"),
    // 0x81048f44, 0x81048f4c
    command(b"exit\0", exit_command, b"exit:\t\texit\0"),
    // 0x81048f58, 0x81048f60
    command(b".fill\0", crate::memory_commands::fill_command, b"fill:\t\tfill [-(b|h|w)] [-v VAL] RANGE\0"),
    // 0x81048f88, 0x81048f8c
    command(b"get\0", crate::memory_commands::get_command, b"get:\t\tg [-(b|h|w|d)] ADDRESS\0"),
    // 0x81048fac, 0x81048fb0
    command(b"put\0", crate::memory_commands::put_command, b"put:\t\tp [-(b|h|w|d)] ADDRESS VALUE\0"),
    // 0x81048fd4, 0x81048fd8
    command(b".g\0", crate::memory_commands::get_command, b"get:\t\tg [-(b|h|w|d)] ADDRESS\0"),
    // 0x81048ff8, 0x81048ffc
    command(b".p\0", crate::memory_commands::put_command, b"put:\t\tp [-(b|h|w|d)] ADDRESS VALUE\0"),
    // 0x81049020, 0x81049024
    command(b".go\0", crate::boot_start_system::go_command, b"go:\t\tgo [INITIAL_PC]\0"),
    // 0x8104903c, 0x81049044
    command(b"help\0", help_command, b"help:\t\thelp or ? [COMMAND]\0"),
    // 0x81049060, 0x81049064
    command(b".?\0", help_command, b"help:\t\t? [COMMAND]\0"),
    // 0x81049078, 0x81049080
    command(b"init\0", init_command, b"initialize:\tinit\0"),
    // 0x81049094, 0x8104909c
    command(b"hinv\0", crate::hinv::hinv_command, b"inventory:\thinv [-v] [-t [-p]]\0"),
    // 0x810490bc, 0x810490c0
    command(b"ls\0", ls_command, b"list files:\tls DEVICE\0"),
    // 0x810490d8, 0x810490e0
    command(b"passwd\0", crate::password::passwd_command, b"passwd:\t\tpasswd\0"),
    // 0x810490f0, 0x810490f8
    command(b".play\0", crate::audio_chime::play_command, b"play <tune #>\0"),
    // 0x81049108, 0x8104910c
    command(b"off\0", crate::power_off_reset::off_command, b"power off machine:\toff\0"),
    // 0x81049124, 0x81049130
    command(b"printenv\0", crate::env_commands::printenv_command, b"printenv:\tprintenv [ENV_VAR_LIST]\0"),
    // 0x81049154, 0x8104915c
    command(b".reboot\0", reboot_command, b"reboot:\t\treboot\0"),
    // 0x8104916c, 0x81049178
    command(b"resetenv\0", crate::env_commands::resetenv_command, b"resetenv:\tresetenv\0"),
    // 0x8104918c, 0x81049194
    command(b"resetpw\0", crate::password::resetpw_command, b"resetpw:\tresetpw\0"),
    // 0x810491a8, 0x810491b0
    command(b"setenv\0", crate::env_commands::setenv_command, b"setenv:\t\tsetenv ENV_VAR STRING\0"),
    // 0x810491d0, 0x810491d8
    command(b"single\0", crate::boot_start_system::single_command, b"single user:\tsingle\0"),
    // 0x810491ec, 0x810491f8
    command(b"unsetenv\0", crate::env_commands::unsetenv_command, b"unsetenv:\tunsetenv ENV_VAR\0"),
    // 0x81049214, 0x8104921c
    command(b"version\0", version_command, b"version:\tversion\0"),
    Command { name: core::ptr::null(), handler: None, usage: b"\0".as_ptr() },
]);

/// `date` takes its word vector as an address; the call is the same on this 32-bit target.
#[cfg(target_arch = "mips")]
const fn date_handler(f: fn(u32, u32, u32, u32) -> u32) -> Handler {
    unsafe { core::mem::transmute(f) }
}

#[cfg(target_arch = "mips")]
const fn command(name: &'static [u8], handler: Handler, usage: &'static [u8]) -> Command {
    Command { name: name.as_ptr(), handler: Some(handler), usage: usage.as_ptr() }
}

/// The address of the command table, which the prompt loop is given.
#[cfg(target_arch = "mips")]
pub fn command_table() -> u32 {
    COMMANDS.as_ptr() as usize as u32
}

/// The prompt loop: reads a line and runs its command until input ends (0x8103dec0). `!!` repeats the
/// last line; an unknown name runs as a program when `run_programs` is set.
#[cfg(target_arch = "mips")]
pub fn monitor_command_loop(table: u32, prompt: *const u8, run_programs: u32, fallback: u32) -> u32 {
    use crate::libc_stdio::{gets_console, printf_console};
    use crate::libc_string_mem::{strcpy, strncmp};
    let mut words = WordTable([0; crate::string_table::STRING_TABLE_SIZE]);
    let mut line = [0u8; BUFFER + 4];
    let words_at = words.0.as_mut_ptr();
    let argv = words_at.cast::<*mut u8>();
    let last = LAST_LINE.as_ptr().cast::<u8>();
    loop {
        crate::libc_setjmp::setjmp(PROMPT_JUMP.as_ptr().cast());
        crate::arcs_io::device_ioctl(0, IOCTL_PROMPT_FLAG, 1);
        unsafe { printf_console(text::STRING_FORMAT.as_ptr(), prompt) };
        if gets_console(line.as_mut_ptr()).is_null() {
            return 0;
        }
        let count;
        if strncmp(line.as_ptr(), text::REPEAT.as_ptr(), 3) == 0 && unsafe { *last } != 0 {
            count = monitor_commands_fn_03e0d4(monitor_commands_fn_03f350(last, 0), words_at);
            unsafe { printf_console(text::LINE.as_ptr(), last) };
        } else {
            count = monitor_commands_fn_03e0d4(monitor_commands_fn_03f350(line.as_ptr(), 0), words_at);
            if count == 0 {
                continue;
            }
            strcpy(last, line.as_ptr());
        }
        let name = unsafe { *argv };
        let mut entry = monitor_commands_fn_03e30c(table as *const Command, name);
        if entry.is_null() && fallback != 0 {
            entry = monitor_commands_fn_03e30c(fallback as *const Command, name);
        }
        if entry.is_null() {
            if run_programs != 0 {
                crate::env_core::setenv_normal(text::KERNNAME.as_ptr(), name);
                let stored = crate::libc_string_mem::ram::lw_native(words_at as usize as u32 + STRTAB_COUNT as u32);
                let code = crate::arcs_loader::warning(name as usize as u32, stored, argv as usize as u32, env_table());
                if code != 0 && code == ERR_NO_SUCH_FILE {
                    let reason = crate::libc_errno_strings::libc_errno_strings_fn_046550(code as i32);
                    unsafe { printf_console(text::UNABLE_TO_EXECUTE.as_ptr(), name, reason) };
                }
            } else {
                unsafe { printf_console(text::NOT_FOUND.as_ptr(), name) };
            }
        } else if let Some(handler) = unsafe { (*entry).handler } {
            if handler(count, argv, env_table(), table) != 0 {
                print_usage(entry);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::libc_string_mem::ram;

    /// What SGI's routines did under Unicorn (tests/record/monitor_stock.py).
    const STOCK: &str = include_str!("../tests/monitor_stock.txt");

    fn unhex(t: &str) -> Vec<u8> {
        if t == "-" {
            return Vec::new();
        }
        (0..t.len() / 2).map(|i| u8::from_str_radix(&t[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    fn records<'a>(kind: &'a str) -> impl Iterator<Item = Vec<&'a str>> + 'a {
        STOCK.lines().filter(move |l| l.split(' ').next() == Some(kind)).map(|l| l.split(' ').skip(1).collect())
    }

    fn text_at(p: *const u8) -> Vec<u8> {
        let mut v = Vec::new();
        while unsafe { *p.add(v.len()) } != 0 {
            v.push(unsafe { *p.add(v.len()) });
        }
        v
    }

    #[test]
    fn expansion_and_words_match_the_stock_routines() {
        // The byte after the terminator is a quote; reading past the line would fail as an open quote.
        let trailing = [b'\\', 0, b'"'];
        let got = expand_variables(trailing.as_ptr(), false, &|_| core::ptr::null());
        assert_eq!(text_at(got.unwrap()), b"\\".to_vec());
        for r in records("expand") {
            let (nested, env, line, outcome, answer, asked) = (r[0] == "1", r[1], unhex(r[2]), r[4], unhex(r[5]), unhex(r[6]));
            let value = (env != "none").then(|| [unhex(env), vec![0]].concat());
            let name = std::cell::RefCell::new(Vec::new());
            let lookup = |n: *const u8| {
                *name.borrow_mut() = text_at(n);
                value.as_ref().map_or(core::ptr::null(), |v| v.as_ptr())
            };
            let line = [line, vec![0]].concat();
            let got = expand_variables(line.as_ptr(), nested, &lookup);
            let case = format!("{r:?}");
            match (outcome, got) {
                ("ok", Ok(p)) => assert_eq!(text_at(p), answer, "{case}"),
                ("err", Err(m)) => assert_eq!(&m[..m.len() - 1], &answer[..], "{case}"),
                (_, got) => panic!("{case}: got {got:?}"),
            }
            assert_eq!(*name.borrow(), asked, "{case}");
        }
        for r in records("words") {
            let line = [unhex(r[0]), vec![0]].concat();
            let (mut words, mut status) = (Vec::new(), "ok".to_string());
            let mut p = line.as_ptr();
            while unsafe { *p } != 0 {
                match next_word(&mut p) {
                    Err(m) => {
                        status = format!("err {}", String::from_utf8_lossy(&m[..m.len() - 1]).bytes().map(|b| format!("{b:02x}")).collect::<String>());
                        break;
                    }
                    Ok(t) if t.is_null() => {
                        status = "empty".into();
                        break;
                    }
                    Ok(t) => words.push(text_at(t)),
                }
            }
            let want: Vec<Vec<u8>> = if r[2] == "-" { Vec::new() } else { r[2].split(',').map(unhex).collect() };
            assert_eq!(words, want, "{r:?}");
            assert_eq!(status, r[3..].join(" "), "{r:?}");
        }
    }

    #[test]
    fn numbers_and_ranges_match_the_stock_routines() {
        let (text, out) = (0x4000u32, 0x5000u32);
        for kind in ["scale32", "scale64"] {
            for r in records(kind) {
                ram::reset();
                ram::poke(text, &[unhex(r[0]), vec![0]].concat());
                let want_end = r[3].parse::<u32>().unwrap();
                let end = if kind == "scale32" {
                    ram::poke(out, &0xdeadbeefu32.to_be_bytes());
                    monitor_commands_fn_046e00(text as usize as *const u8, out as usize as *mut u32)
                } else {
                    ram::poke(out, &0xdead0001u32.to_be_bytes());
                    ram::poke(out + 4, &0xbeef0002u32.to_be_bytes());
                    monitor_commands_fn_046eb8(text as usize as *const u8, out as usize as *mut u32)
                };
                let value = if kind == "scale32" { format!("{:08x}", ram::lw(out)) } else { format!("{:08x}{:08x}", ram::lw(out), ram::lw(out + 4)) };
                assert_eq!((value, end as usize as u32 - text), (r[2].to_string(), want_end), "{kind} {r:?}");
            }
        }
        for r in records("range") {
            ram::reset();
            ram::poke(text, &[unhex(r[0]), vec![0]].concat());
            for i in 0..3 {
                ram::poke(out + 4 * i, &(0xa0a0a000u32 + i).to_be_bytes());
            }
            let size = r[1].parse().unwrap();
            let got = monitor_commands_fn_03e4c8(text as usize as *const u8, size, out as usize as *mut u32);
            let words = format!("{} {:08x} {:08x} {:08x}", got, ram::lw(out), ram::lw(out + 4), ram::lw(out + 8));
            assert_eq!(words, r[3..].join(" "), "{r:?}");
        }
    }

    #[test]
    fn range_status_matches_the_stock_routine() {
        let nodes = 0x8000u32;
        let head = std::cell::Cell::new(0);
        let next = |prev: u32| if prev == 0 { head.get() } else { ram::lw(prev + 16) };
        let mut checked = 0;
        for r in STOCK.lines().filter_map(|l| l.strip_prefix("nodes ").or_else(|| l.strip_prefix("rangestatus "))) {
            let f: Vec<&str> = r.split(' ').collect();
            if f.len() == 2 {
                ram::reset();
                let list: Vec<Vec<u32>> = if f[1] == "-" { Vec::new() } else { f[1].split(',').map(|n| n.split(':').map(|v| v.parse().unwrap()).collect()).collect() };
                for (k, n) in list.iter().enumerate() {
                    let at = nodes + 0x20 * k as u32;
                    for (i, v) in [n[0], n[1], n[2]].into_iter().enumerate() {
                        ram::poke(at + 4 * i as u32, &v.to_be_bytes());
                    }
                    let after = if k + 1 < list.len() { at + 0x20 } else { 0 };
                    ram::poke(at + 16, &after.to_be_bytes());
                }
                head.set(if list.is_empty() { 0 } else { nodes });
            } else {
                let hex = |t: &str| u32::from_str_radix(t, 16).unwrap();
                assert_eq!(range_status(hex(f[1]), hex(f[2]), &next), hex(f[4]), "{r}");
                checked += 1;
            }
        }
        assert_eq!(checked, 714);
    }

    #[test]
    fn commands_are_found_with_or_without_the_hidden_dot() {
        let names: Vec<Vec<u8>> = records("table").next().unwrap()[0].split(',').map(|n| [unhex(n), vec![0]].concat()).collect();
        let mut table: Vec<Command> = names.iter().map(|n| Command { name: n.as_ptr(), handler: None, usage: core::ptr::null() }).collect();
        table.push(Command { name: core::ptr::null(), handler: None, usage: core::ptr::null() });
        for r in records("find") {
            let name = [unhex(r[0]), vec![0]].concat();
            let found = monitor_commands_fn_03e30c(table.as_ptr(), name.as_ptr());
            let index = if found.is_null() { -1 } else { (unsafe { found.offset_from(table.as_ptr()) }) as i64 };
            assert_eq!(index.to_string(), r[2], "{r:?}");
        }
    }
}
