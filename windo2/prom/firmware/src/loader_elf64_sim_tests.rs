//! Host model of what the 64-bit ELF loader asks of the rest of the firmware: a file the test
//! scripts, the memory descriptors, the console and the entries of other stages. Every request is
//! logged in the text form `tests/loader_elf64_stock.txt` records.

use super::*;
use crate::config_tree_core::ext::{get_cstr, with};
use std::cell::RefCell;

/// Stand-in for the network filesystem driver's address.
pub const NETWORK_DRIVER: u32 = 0x8102_9cd8;
/// The first descriptor number `open` hands out again after a reopen.
pub const FIRST_FD: u32 = 5;

#[derive(Default)]
pub struct Script {
    pub file: Vec<u8>,
    pub pos: u64,
    pub debug: bool,
    pub verbose: u32,
    pub fd_entry: u32,
    pub valid_fds: std::ops::Range<u32>,
    pub next_fd: u32,
    pub reads: u32,
    pub read_fail: Option<(u32, u32)>,
    pub short_read: Option<(u32, u32)>,
    pub seek_fail: u32,
    pub open_fail: u32,
    pub descriptor: u32,
    pub fits: Vec<u32>,
    pub fit_calls: usize,
    pub range: u32,
    pub register: u32,
}

thread_local!(pub static SCRIPT: RefCell<Script> = RefCell::new(Script::default()));

fn script<R>(f: impl FnOnce(&mut Script) -> R) -> R {
    SCRIPT.with(|s| f(&mut s.borrow_mut()))
}

fn log(line: String) {
    with(|w| w.log.push(line));
}

fn text(fmt: &[u8]) -> String {
    String::from_utf8_lossy(&fmt[..fmt.len() - 1]).replace('\n', "\\n")
}

/// The conversions of `fmt` with the words they take, in the form the recording uses. `printf`'s
/// first word is the register after the format, so a 64-bit value starts on an odd word; a report's
/// first word is the second argument register, so it starts on an even one. A word equal to `STALE`
/// shows as `*`.
fn consumed(fmt: &[u8], words: &[u32], dword_on_odd: bool) -> String {
    let word = |i: usize| words.get(i).copied().unwrap_or(0);
    let (mut out, mut index) = (Vec::new(), 0usize);
    let mut i = 0;
    while fmt[i] != 0 {
        if fmt[i] != b'%' {
            i += 1;
            continue;
        }
        i += 1;
        let mut longs = 0;
        while fmt[i] == b'l' {
            longs += 1;
            i += 1;
        }
        i += 1;
        let item = if longs == 2 {
            while (index % 2 == 1) != dword_on_odd {
                index += 1;
            }
            index += 2;
            if word(index - 2) == STALE && word(index - 1) == STALE {
                "*".to_string()
            } else {
                format!("{:x}:{:x}", word(index - 2), word(index - 1))
            }
        } else {
            index += 1;
            if word(index - 1) == STALE { "*".to_string() } else { format!("{:x}", word(index - 1)) }
        };
        out.push(item);
    }
    out.join(" ")
}

pub fn debug() -> bool {
    script(|s| s.debug)
}
pub fn verbose_word() -> u32 {
    script(|s| s.verbose)
}
pub fn set_verbose_word(v: u32) {
    script(|s| s.verbose = v);
}

pub fn fd_entry(fd: u32) -> u32 {
    script(|s| if s.valid_fds.contains(&fd) { s.fd_entry } else { 0 })
}
pub fn network_driver() -> u32 {
    NETWORK_DRIVER
}

pub fn open(name: u32, fd: &mut u32) -> u32 {
    let rc = script(|s| {
        if s.open_fail != 0 {
            return s.open_fail;
        }
        s.pos = 0;
        *fd = s.next_fd;
        s.next_fd += 1;
        0
    });
    log(format!("open {} -> {rc}", String::from_utf8_lossy(&get_cstr(name))));
    rc
}

pub fn close(fd: u32) {
    log(format!("close {fd}"));
}

pub fn read(fd: u32, buf: u32, count: u32, actual: &mut u32) -> u32 {
    let (rc, n) = script(|s| {
        s.reads += 1;
        if let Some((nth, rc)) = s.read_fail {
            if nth == s.reads {
                return (rc, 0);
            }
        }
        let mut n = count.min((s.file.len() as u64).saturating_sub(s.pos) as u32);
        if let Some((nth, k)) = s.short_read {
            if nth == s.reads {
                n = n.min(k);
            }
        }
        for i in 0..n {
            w8(buf + i, u32::from(s.file[s.pos as usize + i as usize]));
        }
        s.pos += u64::from(n);
        (0, n)
    });
    *actual = n;
    log(format!("read {fd} {count:#x} -> {rc} {n:#x}"));
    rc
}

pub fn seek(fd: u32, pos: &mut [u32; 2]) -> u32 {
    let rc = script(|s| {
        if s.seek_fail != 0 {
            return s.seek_fail;
        }
        s.pos = pair(pos[0], pos[1]);
        0
    });
    log(format!("seek {fd} {:#x} {:#x} -> {rc}", pos[0], pos[1]));
    rc
}

pub fn printf(fmt: &'static [u8], a: &[u32]) {
    log(format!("printf {} | {}", text(fmt), consumed(fmt, a, true)));
}

pub fn report(_name: u32, fmt: &'static [u8], a: u32, b: u32) {
    log(format!("report {} | {}", text(fmt), consumed(fmt, &[a, b], false)));
}

pub fn putchar(c: u32) {
    log(format!("putc {c:x}"));
}

pub fn largest_free_descriptor() -> u32 {
    let d = script(|s| s.descriptor);
    log(format!("desc_max -> {d:#x}"));
    d
}

pub fn free_descriptor_at(addr: u32, size: u32) -> u32 {
    let r = script(|s| {
        s.fit_calls += 1;
        s.fits.get(s.fit_calls - 1).or(s.fits.last()).copied().unwrap_or(1)
    });
    log(format!("desc_at {addr:#x} {size:#x} -> {r:#x}"));
    r
}

pub fn range_status(addr: u32, size: u32) -> u32 {
    let r = script(|s| s.range);
    log(format!("range {addr:#x} {size:#x} -> {r:#x}"));
    r
}

pub fn register_image(start: u32, end: u32) -> u32 {
    let r = script(|s| s.register);
    log(format!("register {start:#x} {end:#x} -> {r:#x}"));
    r
}

pub fn set_kernname(_name_text: &'static [u8], value: u32) {
    log(format!("kernname {}", String::from_utf8_lossy(&get_cstr(value))));
}

pub fn flush_caches() {
    log("flush".to_string());
}
