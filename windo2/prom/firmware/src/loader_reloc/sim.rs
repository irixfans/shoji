//! Host-test stand-ins for what the loader calls. Each logs the way the recorder's stand-ins do, so
//! a run on the stock routines and a run on the Rust compare line by line.

use crate::config_tree_core::ext::{r8, w8, with};
use std::cell::RefCell;

/// The one open file and what a test scripts the firmware to answer.
#[derive(Default)]
pub struct Script {
    pub file: Vec<u8>,
    /// (call number, status) pairs: the nth read or seek fails with the status.
    pub read_fail: Vec<(u32, u32)>,
    pub seek_fail: Vec<(u32, u32)>,
    /// (call number, count): the nth read returns at most that many bytes.
    pub short_read: Vec<(u32, u32)>,
    pub verbose: bool,
    reads: u32,
    seeks: u32,
    position: u32,
}

thread_local!(static SCRIPT: RefCell<Script> = RefCell::new(Script::default()));

pub fn script<R>(f: impl FnOnce(&mut Script) -> R) -> R {
    SCRIPT.with(|s| f(&mut s.borrow_mut()))
}

impl Script {
    /// A fresh load: the counts the scripted failures refer to start again.
    pub fn start(&mut self) {
        self.reads = 0;
        self.seeks = 0;
        self.position = 0;
    }
}

pub fn verbose() -> bool {
    script(|s| s.verbose)
}

fn log(s: String) {
    with(|w| w.log.push(s));
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn cstr(a: u32) -> Vec<u8> {
    let mut v = Vec::new();
    while r8(a + v.len() as u32) != 0 {
        v.push(r8(a + v.len() as u32) as u8);
    }
    v
}

/// The format's text and one value per conversion: `s` as the string's bytes, the others as a word.
pub fn printf(fmt: &'static [u8], args: &[u32]) {
    let mut out = format!("printf {}", hex(&fmt[..fmt.len() - 1]));
    let mut next = args.iter();
    let mut i = 0;
    while i < fmt.len() - 1 {
        if fmt[i] == b'%' {
            i += 1;
            while !fmt[i].is_ascii_alphabetic() {
                i += 1;
            }
            let arg = *next.next().expect("an argument per conversion");
            if fmt[i] == b's' {
                out += &format!(" s{}", hex(&cstr(arg)));
            } else {
                out += &format!(" {arg:#x}");
            }
        }
        i += 1;
    }
    log(out);
}

pub fn flush_all() {
    log("flush".into());
}

pub fn seek(fd: u32, high: u32, low: u32) -> u32 {
    let rc = script(|s| {
        s.seeks += 1;
        let n = s.seeks;
        if let Some((_, rc)) = s.seek_fail.iter().find(|(k, _)| *k == n) {
            return *rc;
        }
        s.position = low;
        0
    });
    log(format!("seek {fd:#x} {high:#x} {low:#x} -> {rc}"));
    rc
}

pub fn read(fd: u32, buf: u32, count: u32, got: &mut u32) -> u32 {
    let (rc, data) = script(|s| {
        s.reads += 1;
        let n = s.reads;
        if let Some((_, rc)) = s.read_fail.iter().find(|(k, _)| *k == n) {
            return (*rc, Vec::new());
        }
        let pos = (s.position as usize).min(s.file.len());
        let mut len = (count as usize).min(s.file.len() - pos);
        if let Some((_, short)) = s.short_read.iter().find(|(k, _)| *k == n) {
            len = len.min(*short as usize);
        }
        s.position += len as u32;
        (0, s.file[pos..pos + len].to_vec())
    });
    for (i, b) in data.iter().enumerate() {
        w8(buf + i as u32, u32::from(*b));
    }
    *got = data.len() as u32;
    let counted = if rc == 0 { format!(" {:#x}", *got) } else { String::new() };
    log(format!("read {fd:#x} {count:#x} -> {rc}{counted}"));
    rc
}
