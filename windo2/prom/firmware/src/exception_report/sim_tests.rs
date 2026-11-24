//! Host-test stand-ins for what the reports call. Each logs one line in the form the recording
//! writes (`tests/record/exception_tables.py`); a call that never returns unwinds to the test.
//! Pointers to the field tables and to the default handler print as names, since the Rust and
//! stock addresses differ.

use super::sys::Arg;
use super::unexpected_exception;
use crate::exception_report::sys::{table_cache, table_cause, table_exc, table_status};
use std::cell::RefCell;

pub const RECORD: u32 = 0x8106_1838;
pub const DEFAULT_FRAME: u32 = 0x8106_1a38;
pub const FAULT_TABLE: u32 = 0x8105_8980;
pub const INT_TABLE: u32 = 0x8105_8a00;
pub const CACHE_TABLE: u32 = 0x8105_8a40;
pub const CURRENT: u32 = 0x8106_1824;
/// The coprocessor 1 status word read by the FPE case.
pub const FCR31: u32 = 0x800;

thread_local!(static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) });
thread_local!(static DUMP: RefCell<u32> = const { RefCell::new(1) });

/// The payload of the unwind a stopping call ends with.
pub struct Stop;

pub fn take_log() -> Vec<String> {
    LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

fn log(line: String) {
    LOG.with(|l| l.borrow_mut().push(line));
}

fn stop() -> ! {
    std::panic::panic_any(Stop)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn cstr(s: &[u8]) -> &[u8] {
    let n = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    &s[..n]
}

/// How a word prints in the log and in the state lines: a name for the default handler or a field
/// table, else hex.
pub fn word(n: u32) -> String {
    let names = [
        (unexpected_exception as *const () as usize as u32, "@DEF"),
        (table_exc(), "@T_EXC"),
        (table_status(), "@T_STATUS"),
        (table_cause(), "@T_CAUSE"),
        (table_cache(), "@T_CACHE"),
    ];
    match names.iter().find(|(v, _)| *v == n) {
        Some((_, name)) => name.to_string(),
        None => format!("{n:#x}"),
    }
}

pub fn record_base() -> u32 {
    RECORD
}

pub fn default_frame() -> u32 {
    DEFAULT_FRAME
}

pub fn fault_table() -> u32 {
    FAULT_TABLE
}

pub fn int_table() -> u32 {
    INT_TABLE
}

pub fn cache_table() -> u32 {
    CACHE_TABLE
}

pub fn dump_saved_regs() -> u32 {
    DUMP.with(|d| *d.borrow())
}

pub fn set_dump_saved_regs(v: u32) {
    DUMP.with(|d| *d.borrow_mut() = v);
}

pub fn clear_current() {
    crate::exception_report::sys::w32(CURRENT, 0);
}

pub fn current_cpu() -> u32 {
    0
}

pub fn read_fcr31() -> u32 {
    FCR31
}

pub fn printf(fmt: &'static [u8], args: &[Arg]) {
    let mut line = format!("P {}", hex(cstr(fmt)));
    for a in args {
        match a {
            Arg::Num(n) => line += &format!(" {}", word(*n)),
            Arg::Str(s) => line += &format!(" s:{}", hex(cstr(s))),
        }
    }
    log(line);
}

pub fn puts(s: &[u8]) {
    log(format!("S {}", hex(cstr(s))));
}

pub fn panic_text(text: &'static [u8]) -> ! {
    log(format!("X {}", hex(cstr(text))));
    stop()
}

pub fn longjmp(buf: u32, val: u32) -> ! {
    log(format!("J {buf:#x} {val}"));
    stop()
}

pub fn ecc_decode_hang() -> ! {
    log("E".to_string());
    stop()
}

pub fn spin() -> ! {
    log("Z".to_string());
    stop()
}

pub fn reset_exception_state() {
    log("R".to_string());
}
