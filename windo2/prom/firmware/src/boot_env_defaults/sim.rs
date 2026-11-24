//! Host-test stand-ins for the calls that change state or read the device. Each logs the way the recorder's stand-ins
//! do, so a run on the stock check and a run on the Rust compare line by line.

use crate::boot_env_defaults_regs::{SIM_DESCRIPTOR, SIM_HINV_PATH};
use crate::config_tree_core::ext::{get_cstr, put_cstr, w32, w8, with};
use std::cell::RefCell;

/// What a test scripts the device to answer: the path text of each node, the open and ioctl results, and the bytes
/// the ioctl copies out.
#[derive(Default)]
pub struct Script {
    pub paths: Vec<(u32, Vec<u8>)>,
    pub open: u32,
    pub ioctl: u32,
    pub header: Vec<u8>,
}

thread_local!(static SCRIPT: RefCell<Script> = RefCell::new(Script::default()));

pub fn script<R>(f: impl FnOnce(&mut Script) -> R) -> R {
    SCRIPT.with(|s| f(&mut s.borrow_mut()))
}

fn log(s: String) {
    with(|w| w.log.push(s));
}

pub fn getenv(name: &'static [u8]) -> u32 {
    let key = &name[..name.len() - 1];
    let at = with(|w| w.env.get(key).copied().unwrap_or(0));
    log(format!("getenv {} {}", String::from_utf8_lossy(key), if at == 0 { "unset" } else { "set" }));
    at
}

pub fn set_env(name: &'static [u8], value: u32) {
    let key = name[..name.len() - 1].to_vec();
    let text = get_cstr(value);
    log(format!("set {} {}", String::from_utf8_lossy(&key), String::from_utf8_lossy(&text)));
    let at = put_cstr(None, &text);
    with(|w| w.env.insert(key, at));
}

pub fn hinv_path(node: u32) -> u32 {
    let text = script(|s| s.paths.iter().find(|(n, _)| *n == node).map(|(_, t)| t.clone()));
    put_cstr(Some(SIM_HINV_PATH), &text.unwrap_or_else(|| panic!("no path scripted for {node:#x}")));
    log(format!("hinv {node:#x}"));
    SIM_HINV_PATH
}

pub fn open(path: u32, mode: u32, out: u32) -> u32 {
    let ret = script(|s| s.open);
    log(format!("open {} {mode:#x} -> {ret:#x}", String::from_utf8_lossy(&get_cstr(path))));
    if ret == 0 {
        w32(out, SIM_DESCRIPTOR);
    }
    ret
}

pub fn ioctl(fd: u32, request: u32, arg: u32) -> u32 {
    let ret = script(|s| s.ioctl);
    log(format!("ioctl {fd:#x} {request:#x} -> {ret:#x}"));
    if ret == 0 {
        for (i, b) in script(|s| s.header.clone()).into_iter().enumerate() {
            w8(arg + i as u32, u32::from(b));
        }
    }
    ret
}

pub fn close(fd: u32) -> u32 {
    log(format!("close {fd:#x} -> 0x0"));
    0
}
