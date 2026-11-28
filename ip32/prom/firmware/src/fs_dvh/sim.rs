//! Host-test stand-ins: a scripted disk driver and the pieces of the firmware around the
//! filesystem. The driver logs the way the recorder's does, so a run on the stock routines and a
//! run on the Rust compare line by line.

use crate::arcs_io::{E_BLOCK, E_BUFFER, E_COUNT, E_ERROR, E_OP, OP_IOCTL, OP_READ, OP_WRITE};
use crate::config_tree_core::ext::{r16, r32, r8, register, w16, w32, w8, with};
use crate::fs_dvh_regs::*;
use std::cell::RefCell;

/// What a test scripts the disk and its driver to answer.
#[derive(Default)]
pub struct Script {
    pub debug: u32,
    pub header: Vec<u8>,
    pub disk: Vec<u8>,
    /// Calls that fail, by kind (`hdr`, `retry`, `xfer`) and the 1-based count of that kind: what
    /// the driver returns and the error it leaves in the entry.
    pub fail: Vec<(String, u32, u32, u32)>,
    /// Transfers (1-based count) that complete with a different count.
    pub short: Vec<(u32, u32)>,
    counts: [u32; 3],
}

thread_local!(static SCRIPT: RefCell<Script> = RefCell::new(Script::default()));

pub fn script<R>(f: impl FnOnce(&mut Script) -> R) -> R {
    SCRIPT.with(|s| f(&mut s.borrow_mut()))
}

/// The test disk: sector `n` holds bytes that depend on `n` and the offset, so a misplaced read
/// shows.
pub fn pattern_disk(sectors: u32) -> Vec<u8> {
    (0..sectors * 512).map(|i| (i.wrapping_mul(31).wrapping_add((i >> 9) * 7).wrapping_add(5) & 0xff) as u8).collect()
}

fn log(s: String) {
    with(|w| w.log.push(s));
}

/// Register the driver as the first function of the model, which is where the recorder puts it.
pub fn install_driver() -> u32 {
    let addr = register(driver);
    assert_eq!(addr, SIM_DRIVER);
    addr
}

fn fails(s: &mut Script, kind: usize, name: &str) -> Option<(u32, u32)> {
    s.counts[kind] += 1;
    let n = s.counts[kind];
    s.fail.iter().find(|(k, c, _, _)| k == name && *c == n).map(|(_, _, ret, err)| (*ret, *err))
}

fn driver(args: &[u32]) -> u32 {
    let entry = args[1];
    let (op, request, count, block) = (r32(entry + E_OP), r32(entry + E_BUFFER), r32(entry + E_COUNT), r32(entry + E_BLOCK));
    let (ret, err, done, line) = script(|s| match op {
        OP_IOCTL if request == IOCTL_GET_VOLUME_HEADER => {
            let failed = fails(s, 0, "hdr");
            if failed.is_none() {
                for (i, b) in s.header.iter().enumerate() {
                    w8(count + i as u32, u32::from(*b));
                }
            }
            let (ret, err) = failed.unwrap_or((0, 0));
            (ret, err, None, format!("ioctl 0x6406 {count:#x} -> {ret} {err}"))
        }
        OP_IOCTL if request == IOCTL_SET_RETRIES => {
            let (ret, err) = fails(s, 1, "retry").unwrap_or((0, 0));
            (ret, err, None, format!("ioctl 0x641d {:#x} -> {ret} {err}", r32(count)))
        }
        OP_READ | OP_WRITE => {
            let name = if op == OP_READ { "read" } else { "write" };
            let n = s.counts[2] + 1;
            let failed = fails(s, 2, "xfer");
            let (ret, err) = failed.unwrap_or((0, 0));
            let mut done = count;
            if failed.is_none() {
                if let Some((_, short)) = s.short.iter().find(|(k, _)| *k == n) {
                    done = *short;
                }
                let at = block as usize * 512;
                if s.disk.len() < at + count as usize {
                    s.disk.resize(at + count as usize, 0);
                }
                for i in 0..count {
                    if op == OP_READ {
                        w8(request + i, u32::from(s.disk[at + i as usize]));
                    } else {
                        s.disk[at + i as usize] = r8(request + i) as u8;
                    }
                }
            }
            let data: Vec<u32> = (0..count).map(|i| r8(request + i)).collect();
            let head: String = data.iter().take(4).map(|b| format!("{b:02x}")).collect();
            let line = format!(
                "{name} {block:#x} {request:#x} {count:#x} sum {:#x} head {head} -> {ret} {err} {done:#x}",
                data.iter().sum::<u32>()
            );
            (ret, err, if ret == 0 { Some(done) } else { None }, line)
        }
        _ => panic!("driver operation {op:#x}"),
    });
    if ret != 0 || err != 0 {
        w32(entry + E_ERROR, err);
    }
    if let Some(done) = done {
        w32(entry + E_COUNT, done);
    }
    log(line);
    ret
}

pub fn debug_level() -> u32 {
    script(|s| s.debug)
}

pub fn probe_header() -> u32 {
    SIM_PROBE_HEADER
}

pub fn open_header() -> u32 {
    SIM_OPEN_HEADER
}

pub fn swap_words(at: u32, n: u32) {
    for i in 0..n {
        w32(at + 4 * i, r32(at + 4 * i).swap_bytes());
    }
}

pub fn swap_halfwords(at: u32, n: u32) {
    for i in 0..n {
        w16(at + 2 * i, (r16(at + 2 * i) as u16).swap_bytes().into());
    }
}
