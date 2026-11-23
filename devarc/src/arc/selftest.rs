//! Calls the vector the way a loaded program would, for the entries NT's
//! osloader does not exercise on a normal boot. Built with the `selftest`
//! feature and run before the boot.
use super::status::*;
use crate::mem::{cstr, rd32};
use crate::p;

const SPB: u32 = 0xa000_1000;

fn entry(slot: u32) -> u32 {
    unsafe { rd32(rd32(SPB + 0x20) + 4 * slot) }
}
fn cstring(buf: &mut [u8; 64], s: &[u8]) -> u32 {
    buf[..s.len()].copy_from_slice(s);
    buf[s.len()] = 0;
    buf.as_ptr() as u32
}
/// The board's boot disk name followed by `tail`.
fn on_disk(buf: &mut [u8; 64], tail: &[u8]) -> u32 {
    let dev = crate::board::BOOT_DEV.as_bytes();
    buf[..dev.len()].copy_from_slice(dev);
    buf[dev.len()..dev.len() + tail.len()].copy_from_slice(tail);
    buf[dev.len() + tail.len()] = 0;
    buf.as_ptr() as u32
}
fn call1(slot: u32, a: u32) -> u32 {
    let f: extern "C" fn(u32) -> u32 = unsafe { core::mem::transmute(entry(slot) as usize) };
    f(a)
}
fn call2(slot: u32, a: u32, b: u32) -> u32 {
    let f: extern "C" fn(u32, u32) -> u32 = unsafe { core::mem::transmute(entry(slot) as usize) };
    f(a, b)
}
fn call3(slot: u32, a: u32, b: u32, c: u32) -> u32 {
    let f: extern "C" fn(u32, u32, u32) -> u32 = unsafe { core::mem::transmute(entry(slot) as usize) };
    f(a, b, c)
}
fn call4(slot: u32, a: u32, b: u32, c: u32, d: u32) -> u32 {
    let f: extern "C" fn(u32, u32, u32, u32) -> u32 = unsafe { core::mem::transmute(entry(slot) as usize) };
    f(a, b, c, d)
}

struct Check(u32);
impl Check {
    fn t(&mut self, name: &str, ok: bool) {
        p!("selftest: {:<44} {}\n", name, if ok { "ok" } else { "FAIL" });
        if !ok {
            self.0 += 1;
        }
    }
}

pub fn run() {
    let mut c = Check(0);
    let mut b = [0u8; 64];
    let (mut id, mut cnt) = (0u32, 0u32);

    c.t("board memory decodes as programmed", crate::board::memory_ok());
    let comp = call1(15, on_disk(&mut b, b""));
    c.t("GetComponent names the RAM disk", comp != 0 && unsafe { rd32(comp + 4) } == 25);
    let ctl = call1(11, comp);
    c.t("GetParent reaches its controller", ctl != 0 && unsafe { rd32(ctl + 4) } == 13);

    c.t("Open partition(2)", call3(23, on_disk(&mut b, b"partition(2)"), 0, &mut id as *mut u32 as u32) == ESUCCESS);
    let mut info = [0u32; 17];
    c.t("GetFileInformation", call2(32, id, info.as_mut_ptr() as u32) == ESUCCESS);
    p!("selftest: partition(2) start {} end {} type {}\n", info[0], info[2], info[6]);
    c.t("partition(2) byte range", info[0] == (32 + 4096) * 512 && info[2] == info[0] + 32768 * 512);
    let (mut a, mut z) = ([0u8; 200], [0u8; 62]);
    let off = [0u32, 0];
    call3(28, id, off.as_ptr() as u32, 0);
    c.t("Read 200 bytes at 0", call4(25, id, a.as_mut_ptr() as u32, 200, &mut cnt as *mut u32 as u32) == 0 && cnt == 200);
    let off = [137u32, 0];
    call3(28, id, off.as_ptr() as u32, 0);
    call4(25, id, z.as_mut_ptr() as u32, 62, &mut cnt as *mut u32 as u32);
    c.t("Seek 137, Read 62 is byte granular", cnt == 62 && z[..] == a[137..199]);
    let back = [(-100i32) as u32, 0xffff_ffff];
    c.t("Seek relative backwards", call3(28, id, back.as_ptr() as u32, 1) == ESUCCESS);
    let huge = [0u32, 0x7fff_ffff];
    c.t("Seek past the end is EINVAL", call3(28, id, huge.as_ptr() as u32, 0) == EINVAL);
    c.t("Close", call1(24, id) == ESUCCESS);
    c.t("Read on a closed id is EBADF", call4(25, id, a.as_mut_ptr() as u32, 4, &mut cnt as *mut u32 as u32) == EBADF);

    c.t("Open a FAT file by path", call3(23, on_disk(&mut b, b"partition(1)\\os\\winnt40\\hal.dll"), 0, &mut id as *mut u32 as u32) == ESUCCESS);
    let mut mz = [0u8; 2];
    call4(25, id, mz.as_mut_ptr() as u32, 2, &mut cnt as *mut u32 as u32);
    c.t("file starts with MZ", mz == *b"MZ");
    call2(32, id, info.as_mut_ptr() as u32);
    c.t("GetFileInformation gives the file size", info[0] == 0 && info[2] == 42080);
    call1(24, id);
    c.t("a missing file is ENOENT", call3(23, on_disk(&mut b, b"partition(1)\\nope"), 0, &mut id as *mut u32 as u32) == ENOENT);

    let mut v = [0u8; 64];
    let mut n = [0u8; 64];
    let ok = call2(31, cstring(&mut n, b"DevarcTest"), cstring(&mut v, b"a;b"));
    let mut q = [0u8; 64];
    let got = call1(30, cstring(&mut q, b"DEVARCTEST"));
    c.t("SetEnvironmentVariable then Get (any case)", ok == ESUCCESS && got != 0 && unsafe { cstr(got) } == b"a;b");
    call2(31, cstring(&mut n, b"DEVARCTEST"), cstring(&mut v, b"c"));
    let got = call1(30, cstring(&mut q, b"devarctest"));
    c.t("a second Set replaces the value", got != 0 && unsafe { cstr(got) } == b"c");
    c.t("an unknown variable is NULL", call1(30, cstring(&mut q, b"NOSUCH")) == 0);

    let tf = {
        let f: extern "C" fn() -> u32 = unsafe { core::mem::transmute(entry(20) as usize) };
        f()
    };
    let year = unsafe { rd32(tf) } & 0xffff;
    c.t("GetTime returns a year", year == 2026);
    c.t("GetReadStatus on the console is EAGAIN", call1(26, 0) == EAGAIN);

    let w = b"selftest: \x9b1mCSI write\x9b0m\n";
    let f: extern "C" fn(u32, u32, u32, u32) -> u32 = unsafe { core::mem::transmute(entry(27) as usize) };
    f(1, w.as_ptr() as u32, w.len() as u32, &mut cnt as *mut u32 as u32);
    c.t("Write to console id 1", cnt == w.len() as u32);

    let rb = unsafe { rd32(SPB + 0x0c) };
    let sum = (0..unsafe { rd32(rb + 4) } / 4).fold(0u32, |s, i| s.wrapping_add(unsafe { rd32(rb + 4 * i) }));
    c.t("restart block signature and checksum", unsafe { rd32(rb) } == 0x4254_5352 && sum == 0);
    p!("selftest: {} failed\n", c.0);
}
