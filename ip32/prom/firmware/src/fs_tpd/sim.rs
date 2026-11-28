//! Host-test stand-ins for what the filesystem calls: a tape behind the driver, and the shared
//! directory code. Each logs the way the recorder's stand-ins do, so a run on the stock routines
//! and a run on the Rust compare line by line.

use crate::arcs_io::{E_BLOCK, E_BUFFER, E_COUNT, E_ERROR};
use crate::config_tree_core::ext::{get_cstr, r32, register, w32, w8, with};
use crate::fs_tpd_regs::{INFO_BYTES, NAME_BYTES, SECTOR};
use std::cell::RefCell;

/// What a test scripts the firmware to answer.
#[derive(Default)]
pub struct Script {
    pub tape: Vec<u8>,
    /// What the directory check says of any block.
    pub check: bool,
    /// The names the directory lookup finds, with the first block and size it gives each.
    pub files: Vec<(Vec<u8>, u32, u32)>,
    /// Driver call numbers (from 1) that fail, with the return code and the error word left.
    pub read_fail: Vec<(u32, u32, u32)>,
    /// Driver call numbers that return fewer bytes than asked.
    pub short: Vec<(u32, u32)>,
    reads: u32,
}

thread_local!(static SCRIPT: RefCell<Script> = RefCell::new(Script::default()));

pub fn script<R>(f: impl FnOnce(&mut Script) -> R) -> R {
    SCRIPT.with(|s| f(&mut s.borrow_mut()))
}

fn log(s: String) {
    with(|w| w.log.push(s));
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The tape driver; the first function a test registers, so its address is the model's first.
pub fn install_driver() -> u32 {
    register(|args| driver(args[1]))
}

fn driver(entry: u32) -> u32 {
    let (op, buffer, count, block) = (r32(entry), r32(entry + E_BUFFER), r32(entry + E_COUNT), r32(entry + E_BLOCK));
    assert_eq!(op, 3, "the filesystem only reads");
    let (rc, data) = script(|s| {
        s.reads += 1;
        let n = s.reads;
        if let Some((_, rc, error)) = s.read_fail.iter().find(|(k, ..)| *k == n) {
            if *error != 0 {
                w32(entry + E_ERROR, *error);
            }
            return (*rc, None);
        }
        let start = (u64::from(block) * u64::from(SECTOR)).min(s.tape.len() as u64) as usize;
        let mut len = (count as usize).min(s.tape.len() - start);
        if let Some((_, short)) = s.short.iter().find(|(k, _)| *k == n) {
            len = len.min(*short as usize);
        }
        (0, Some(s.tape[start..start + len].to_vec()))
    });
    let counted = match data {
        Some(data) => {
            for (i, b) in data.iter().enumerate() {
                w8(buffer + i as u32, u32::from(*b));
            }
            w32(entry + E_COUNT, data.len() as u32);
            format!(" {:#x}", data.len())
        }
        None => String::new(),
    };
    log(format!("driver {op} {block} {count:#x} {buffer:#x} -> {rc}{counted}"));
    rc
}

pub fn register_name(_routine: u32, name: &'static [u8], mask: u32) {
    log(format!("register {} {mask}", hex(&name[..name.len() - 1])));
}

pub fn directory_check(block: u32) -> bool {
    let ok = script(|s| s.check);
    log(format!("check {:#x} -> {}", r32(block), u32::from(ok)));
    ok
}

pub fn directory_find(name: u32, _block: u32, info: u32) -> bool {
    let name = get_cstr(name);
    let found = script(|s| s.files.iter().find(|(n, ..)| *n == name).cloned());
    log(format!("find {} -> {}", hex(&name), u32::from(found.is_some())));
    let Some((_, block, size)) = found else { return false };
    for i in 0..NAME_BYTES {
        w8(info + i, name.get(i as usize).copied().map_or(0, u32::from));
    }
    w32(info + NAME_BYTES, block);
    w32(info + INFO_BYTES - 4, size);
    true
}
