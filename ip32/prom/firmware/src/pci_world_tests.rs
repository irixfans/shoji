//! Host-test stand-ins for what the PCI code calls: the bridge registers answer from a recorded
//! transcript, and every outside effect is logged in the order the recorder wrote it.

use crate::config_tree_core::ext::{get_cstr, take_log};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
pub struct Script {
    /// What the stock run recorded for the call being replayed, and what this run did.
    pub expected: Vec<String>,
    pub actual: Vec<String>,
    /// Return values of the drivers' routines, by address.
    pub rets: HashMap<u32, u32>,
}

thread_local!(pub static SCRIPT: RefCell<Script> = RefCell::new(Script::default()));

fn push(event: String) {
    SCRIPT.with(|s| s.borrow_mut().actual.push(event));
}

/// Moves what the shared model logged (allocations by the tree code) into the event list.
fn drain_model_log() {
    for line in take_log() {
        if line.starts_with("malloc") || line.starts_with("free") {
            push(line);
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn format_text(fmt: &'static [u8], args: &[u32]) -> String {
    let (mut out, mut args, mut i) = (Vec::new(), args.iter(), 0);
    while fmt[i] != 0 {
        if fmt[i] == b'%' {
            let v = *args.next().unwrap();
            match fmt[i + 1] {
                b'd' => out.extend((v as i32).to_string().bytes()),
                b'x' => out.extend(format!("{v:x}").bytes()),
                b'X' => out.extend(format!("{v:X}").bytes()),
                b's' => out.extend(get_cstr(v)),
                c => panic!("conversion {}", c as char),
            }
            i += 2;
        } else {
            out.push(fmt[i]);
            i += 1;
        }
    }
    hex(&out)
}

pub fn bus_r32(addr: u32) -> u32 {
    let off = addr & 0xffff;
    let value = SCRIPT.with(|s| {
        let s = s.borrow();
        let want = s.expected.get(s.actual.len()).map(String::as_str).unwrap_or("");
        let prefix = format!("bus r {off:#x} ");
        want.strip_prefix(prefix.as_str())
            .map(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).unwrap())
            .unwrap_or_else(|| panic!("read {off:#x} where the stock run did {want:?}"))
    });
    push(format!("bus r {off:#x} {value:#x}"));
    value
}

pub fn bus_w32(addr: u32, value: u32) {
    drain_model_log();
    push(format!("bus w {:#x} {value:#x}", addr & 0xffff));
}

pub fn malloc(n: u32) -> u32 {
    drain_model_log();
    let a = crate::config_tree_core::ext::malloc(n);
    drain_model_log();
    a
}

pub fn free(a: u32) {
    drain_model_log();
    crate::config_tree_core::ext::free(a);
    drain_model_log();
}

pub fn add_child(parent: u32, component: u32) -> u32 {
    drain_model_log();
    let node = crate::config_tree_core::AddChild(parent, component, 0);
    drain_model_log();
    node
}

pub fn log(level: u32, msg: &'static [u8], arg: u32) {
    drain_model_log();
    push(format!("log {level} {}", format_text(msg, &[arg])));
}

pub fn say(fmt: &'static [u8], args: &[u32]) {
    drain_model_log();
    push(format!("printf {}", format_text(fmt, args)));
}

pub fn call3(routine: u32, a: u32, b: u32, c: u32) -> u32 {
    drain_model_log();
    push(format!("call {routine:#x} {a:#x} {b:#x} {c:#x}"));
    SCRIPT.with(|s| s.borrow().rets.get(&routine).copied().unwrap_or(0))
}

/// Moves what the model logged since the last call into the event list.
pub fn drain() {
    drain_model_log();
}
