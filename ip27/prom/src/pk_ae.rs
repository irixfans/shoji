//! Work package ae: the NUMAlink topology dump and the router sweep that follow it (flash 0x25b38, 0x25bd0, 0x4e888, 0x4ebb8). Spec: docs/research/specs/spec-ip27prom-ae.md.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8};

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// A constant loaded where it is used, so the compiler holds no callee-saved register for it across a call.
macro_rules! k {
    ($v:expr) => {{
        let r: u64;
        unsafe { asm!("dli {r}, {v}", r = out(reg) r, v = const (($v) as u64 as i64), options(nostack, preserves_flags)) };
        r
    }};
}

type Printer = unsafe extern "C" fn(fmt: u64, ...) -> u64;

unsafe extern "C" {
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_581b4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_46b84(blk: u64, from: u64, to: u64, flag: u64) -> i64;
    fn fn_25b38(blk: u64, port: u64, buf: u64) -> u64;
    fn fn_32560(a: u64, buf: u64) -> u64;
    fn fn_32cbc(a: u64) -> u64;
    fn fn_5566c(s: u64, c: u64) -> u64;
    fn fn_5ac1c() -> u64;
    fn fn_4e888(blk: u64, printer: u64, summary: u64);
    fn fn_3c8c8(blk: u64, idx: u64);
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

/// 0x25b38: `(blk, link, buf)`: writes into `buf` the name of the entry the halfword at `link` (+2: the port) points to: `Not connected`
/// for a negative index, `Entry %d Hub %lx` for a hub entry, `Entry %d Router %lx port %d` for the others. Gives `buf`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_25b38")]
#[unsafe(link_section = ".text.fn_25b38")]
pub unsafe extern "C" fn link_name(blk: u64, link: u64, buf: u64) -> u64 {
    unsafe {
        let pool = g!(-32544);
        let idx = rd16(link) as i16 as i64;
        if idx < 0 {
            fn_581b4(buf, pool + 25888);
            return buf;
        }
        let e = blk + ((idx as u64) << 9);
        if rd8(e + 32) == 1 {
            fn_581b4(buf, pool + 25904, idx as u64, rd64(e + 64));
        } else {
            let port = rd8(link + 2) as u64;
            fn_581b4(buf, pool + 25928, idx as u64, rd64(e + 40), port);
        }
        buf
    }
}

/// 0x25bd0: `(node, flags)`: prints the topology heading for a node and dumps its table (0x4e888, through the PROM's own print routine).
/// Bit 1 of `flags` asks for the summary when the variable 0x32560 reads holds a `v`; bit 0 names the node by 0x32cbc, else it is the
/// local one.
#[inline(never)]
#[unsafe(export_name = "rb_fn_25bd0")]
#[unsafe(link_section = ".text.ovf.fn_25bd0")]
pub unsafe extern "C" fn dump_topology(node: u64, flags: u64) {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 6]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let mut summary = 0u64;
        if flags & 2 != 0 {
            fn_32560(node, sp);
            summary = (fn_5566c(sp, 118) != 0) as u64;
        }
        let n = if flags & 1 != 0 { fn_32cbc(node) } else { fn_5ac1c() };
        let id = n as i16 as i64 as u64;
        fn_57844(g!(-32552) + 12616, id);
        fn_4e888((id << 32) | g!(-30584), g!(-32560), summary);
    }
}

/// 0x4e888: `(blk, print, summary)`: dumps a node's table through `print`. For each entry (the route comes from 0x46b84): a hub
/// prints its id, its node number, module, slot, flags, PROM version and route, its module and partition and space, and without
/// `summary` the port 1 connection and status. A router (not with `summary` equal to 1) prints its id, its numbers and route and, for
/// each of its six ports, the connection (0x25b38) and the status. Any other kind prints `Bad entry`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4e888")]
#[unsafe(link_section = ".text.fn_4e888")]
pub unsafe extern "C" fn dump_table(blk: u64, print: u64, summary: u64) {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 28]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let printer: Printer = core::mem::transmute(print as usize);
        let mut n = lw(blk + 8);
        if n <= 0 {
            return;
        }
        let mut i = 0u64;
        let mut e = blk;
        loop {
            let route = fn_46b84(blk, 0, i, 0) as u64;
            let kind = rd8(e + 32);
            if kind as u64 == k!(1) {
                let pool = g!(-31104);
                printer(pool + 25960, i, rd64(e + 64));
                printer(
                    pool + 25984,
                    rd16(e + 34) as i16 as i64 as u64,
                    rd8(e + 44) as u64,
                    rd8(e + 43) as u64,
                    rd32(e + 36) as i32 as i64 as u64,
                    rd8(e + 41) as u64,
                    rd8(e + 42) as u64,
                );
                printer(if i == 0 { pool + 26048 } else { pool + 26040 }, route);
                let space = if rd32(e + 36) & 0x1000_0000 != 0 { pool + 26104 } else { pool + 26096 };
                printer(pool + 26056, rd8(e + 44) as u64, rd8(e + 40) as u64, space);
                if summary != k!(1) {
                    let name = fn_25b38(blk, e + 48, sp);
                    printer(g!(-31104) + 26120, name);
                    let st = if rd8(e + 51) & 2 != 0 { g!(-31104) + 26176 } else { g!(-31104) + 26180 };
                    printer(g!(-31104) + 26152, st);
                }
            } else if kind as u64 == k!(2) {
                if summary != k!(1) {
                    let pool = g!(-31104);
                    printer(pool + 26184, i, rd64(e + 40));
                    let hw = rd16(e + 34) as i16 as i64;
                    printer(pool + 26208, (hw >> 4) as u64, hw as u64, rd8(e + 162) as u64, rd16(e + 38) as u64, route);
                    let space = if rd16(e + 38) & 4 != 0 { pool + 26104 } else { pool + 26096 };
                    printer(pool + 26056, rd8(e + 37) as u64, rd8(e + 161) as u64, space);
                    let mut port = 1u64;
                    let mut p = e + 64;
                    while p != e + 160 {
                        let name = fn_25b38(blk, p, sp);
                        printer(g!(-31104) + 26264, port, name);
                        let f = rd8(p + 3);
                        let a = if f & 1 != 0 { g!(-31104) + 26328 } else { g!(-31104) + 26332 };
                        let b = if f & 2 != 0 { g!(-31104) + 26176 } else { g!(-31104) + 26180 };
                        printer(g!(-31104) + 26296, port, a, b);
                        p += 16;
                        port += 1;
                    }
                }
            } else {
                printer(g!(-31104) + 26336, i, kind as u64);
            }
            n = lw(blk + 8);
            i += 1;
            e += 512;
            if i as i64 >= n {
                return;
            }
        }
    }
}

/// 0x4ebb8: `(blk)`: 0x3c8c8 on each router entry (kind 2) whose halfword +38 has bit 0 clear, with its index.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4ebb8")]
#[unsafe(link_section = ".text.ovf.fn_4ebb8")]
pub unsafe extern "C" fn sweep_routers(blk: u64) {
    unsafe {
        let n = lw(blk + 8);
        if n <= 0 {
            return;
        }
        let mut i = 0i64;
        let mut e = blk;
        let mut end = blk + ((n as u64) << 9);
        loop {
            if rd8(e + 32) == 2 && rd16(e + 38) & 1 == 0 {
                fn_3c8c8(blk, i as u64);
                let n = lw(blk + 8);
                i += 1;
                e += 512;
                end = blk + ((n as u64) << 9);
                if i < n {
                    continue;
                }
                return;
            }
            e += 512;
            i += 1;
            if e >= end {
                return;
            }
        }
    }
}
