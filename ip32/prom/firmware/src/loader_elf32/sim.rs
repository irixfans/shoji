//! Host-test stand-ins for what the loader calls. Each logs the way the recorder's stand-ins do, so
//! a run on the stock routines and a run on the Rust compare line by line.

use crate::config_tree_core::ext::with;
use crate::loader_elf32_regs::{SIM_DESCRIPTOR as DESCRIPTOR, SIM_OTHER_DRIVER, SIM_TFTP_DRIVER as TFTP_DRIVER};
use std::cell::RefCell;


/// What a test scripts the firmware to answer.
#[derive(Default)]
pub struct Script {
    pub file: Vec<u8>,
    pub tftp: bool,
    pub top: Option<(u32, u32)>,
    pub fits: (u32, u32),
    pub reserved: Vec<(u32, u32)>,
    pub list_rc: u32,
    pub open_rc: u32,
    pub read_fail: Vec<(u32, u32)>,
    pub short_read: Vec<(u32, u32)>,
    pub seek_fail: Vec<(u32, u32)>,
    pub bad_fd: bool,
    reads: u32,
    seeks: u32,
    next_fd: u32,
    open: Vec<(u32, u32)>,
}

thread_local!(static SCRIPT: RefCell<Script> = RefCell::new(Script::default()));

pub fn script<R>(f: impl FnOnce(&mut Script) -> R) -> R {
    SCRIPT.with(|s| f(&mut s.borrow_mut()))
}

impl Script {
    /// A file open as `fd`, positioned after the five bytes the boot loader read.
    pub fn start(&mut self, fd: u32) {
        self.reads = 0;
        self.seeks = 0;
        self.open = vec![(fd, 5)];
        self.next_fd = fd + 1;
    }
}

fn log(s: String) {
    with(|w| w.log.push(s));
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn cstr(a: u32) -> Vec<u8> {
    let mut v = Vec::new();
    while crate::config_tree_core::ext::r8(a + v.len() as u32) != 0 {
        v.push(crate::config_tree_core::ext::r8(a + v.len() as u32) as u8);
    }
    v
}

/// The text a format produces: `%d`, `%x` and `%llx`, the last taken from an even pair of argument
/// slots as o32 passes a doubleword. `first_slot` is the slot of `args[0]`.
fn render(fmt: &[u8], args: &[u32], first_slot: usize) -> Vec<u8> {
    let (mut out, mut slot, mut i) = (Vec::new(), first_slot, 0);
    let arg = |slot: usize| args.get(slot - first_slot).copied().unwrap_or(0);
    while fmt[i] != 0 {
        if fmt[i] != b'%' {
            out.push(fmt[i]);
            i += 1;
            continue;
        }
        i += 1;
        let long = fmt[i] == b'l';
        while fmt[i] == b'l' {
            i += 1;
        }
        match (fmt[i], long) {
            (b'd', _) => {
                out.extend((arg(slot) as i32).to_string().bytes());
                slot += 1;
            }
            (b'x', false) => {
                out.extend(format!("{:x}", arg(slot)).bytes());
                slot += 1;
            }
            (b'x', true) => {
                slot += slot & 1;
                out.extend(format!("{:x}", u64::from(arg(slot)) << 32 | u64::from(arg(slot + 1))).bytes());
                slot += 2;
            }
            _ => panic!("format {}", String::from_utf8_lossy(fmt)),
        }
        i += 1;
    }
    out
}

pub fn printf(fmt: &'static [u8], args: &[u32]) {
    log(format!("printf {}", hex(&render(fmt, args, 1))));
}

pub fn putchar(c: u32) {
    log(format!("putchar {c:#x}"));
}

pub fn report(path: u32, fmt: &'static [u8], a: u32, b: u32) {
    log(format!("report {} {}", hex(&cstr(path)), hex(&render(fmt, &[a, b], 2))));
}

pub fn list_init(low: u32, high: u32) -> u32 {
    let rc = script(|s| s.list_rc);
    log(format!("list {low:#x} {high:#x} -> {rc}"));
    rc
}

pub fn flush_all() {
    log("flush".into());
}

pub fn set_kernname(path: u32) {
    log(format!("kernname {}", hex(&cstr(path))));
}

pub fn fs_driver(fd: u32) -> Option<u32> {
    script(|s| {
        if s.bad_fd || !s.open.iter().any(|(f, _)| *f == fd) {
            None
        } else {
            Some(if s.tftp { TFTP_DRIVER } else { SIM_OTHER_DRIVER })
        }
    })
}

pub fn tftp_driver() -> u32 {
    TFTP_DRIVER
}

pub fn open(path: u32, mode: u32) -> (u32, u32) {
    let (rc, fd) = script(|s| {
        if s.open_rc != 0 {
            return (s.open_rc, u32::MAX);
        }
        let fd = s.next_fd;
        s.next_fd += 1;
        s.open.push((fd, 0));
        (0, fd)
    });
    log(format!("open {} {mode} -> {rc} {fd:#x}", hex(&cstr(path))));
    (rc, fd)
}

pub fn close(fd: u32) {
    script(|s| s.open.retain(|(f, _)| *f != fd));
    log(format!("close {fd:#x}"));
}

pub fn seek(fd: u32, high: u32, low: u32) -> u32 {
    let rc = script(|s| {
        s.seeks += 1;
        let n = s.seeks;
        if let Some((_, rc)) = s.seek_fail.iter().find(|(k, _)| *k == n) {
            return *rc;
        }
        match s.open.iter_mut().find(|(f, _)| *f == fd) {
            Some(file) => {
                file.1 = low;
                0
            }
            None => 4,
        }
    });
    log(format!("seek {fd:#x} {high:#x} {low:#x} -> {rc}"));
    rc
}

pub fn read(fd: u32, buf: u32, count: u32, got: &mut u32) -> u32 {
    let (rc, data) = script(|s| {
        s.reads += 1;
        let n = s.reads;
        let Some(at) = s.open.iter().position(|(f, _)| *f == fd) else { return (4, None) };
        if let Some((_, rc)) = s.read_fail.iter().find(|(k, _)| *k == n) {
            return (*rc, Some(Vec::new()));
        }
        let pos = s.open[at].1 as usize;
        let mut len = (count as usize).min(s.file.len().saturating_sub(pos));
        if let Some((_, short)) = s.short_read.iter().find(|(k, _)| *k == n) {
            len = len.min(*short as usize);
        }
        s.open[at].1 += len as u32;
        (0, Some(s.file[pos.min(s.file.len())..pos.min(s.file.len()) + len].to_vec()))
    });
    if let Some(data) = data {
        for (i, b) in data.iter().enumerate() {
            crate::config_tree_core::ext::w8(buf + i as u32, u32::from(*b));
        }
        *got = data.len() as u32;
    }
    // A bad descriptor leaves the count alone, which stock leaves as stack garbage: not logged.
    let counted = if rc == 0 { format!(" {:#x}", *got) } else { String::new() };
    log(format!("read {fd:#x} {count:#x} -> {rc}{counted}"));
    rc
}

pub fn top_free_descriptor() -> u32 {
    let area = script(|s| s.top);
    let a = match area {
        Some((base, pages)) => {
            crate::config_tree_core::ext::w32(DESCRIPTOR, 3);
            crate::config_tree_core::ext::w32(DESCRIPTOR + 4, base);
            crate::config_tree_core::ext::w32(DESCRIPTOR + 8, pages);
            DESCRIPTOR
        }
        None => 0,
    };
    log(format!("top -> {a:#x}"));
    a
}

pub fn fits_free(addr: u32, len: u32) -> bool {
    let (lo, hi) = script(|s| s.fits);
    let ok = addr >= lo && u64::from(addr) + u64::from(len) <= u64::from(hi);
    log(format!("fits {addr:#x} {len:#x} -> {}", u32::from(ok)));
    ok
}

pub fn overlaps_loaded(addr: u32, len: u32) -> u32 {
    let hit = script(|s| s.reserved.iter().any(|(lo, hi)| addr < *hi && u64::from(addr) + u64::from(len) > u64::from(*lo)));
    log(format!("overlap {addr:#x} {len:#x} -> {}", u32::from(hit)));
    u32::from(hit)
}
