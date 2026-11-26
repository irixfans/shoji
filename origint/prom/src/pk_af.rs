//! Work package af: the routing tables' build of slice 5 (flash 0x4dd10). Spec: docs/research/specs/spec-ip27prom-af.md.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr64};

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

unsafe extern "C" {
    fn fn_569cc(fmt: u64, ...) -> u64;
    fn fn_1ff64(size: u64) -> u64;
    fn fn_1ff40(msg: u64);
    fn fn_1fe10(blk: u64) -> i64;
    fn fn_1fb4c(blk: u64, buf: u64) -> i64;
    fn fn_1f978(blk: u64, buf: u64) -> i64;
    fn fn_1f884(blk: u64) -> i64;
    fn fn_03f80() -> u64;
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

/// 0x4dd10: `(blk)`: `Calculating routes`: builds the routing tables of the node's table, gives 0 or -1. Resets the PROM's bump allocator, takes 1 MB from
/// it and calls the four stages (0x1fe10, 0x1fb4c, 0x1f978, 0x1f884), each of which must not give -1. A table of fewer than three entries
/// does nothing; one of more than 512 prints a message (0x1ff40) and fails. With bit 63 of the control word set each router entry
/// (kind 2) then gives the six port records before it a halfword at +144 of -1, where bit 5 of byte +147 is set, from its own +48.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4dd10")]
#[unsafe(link_section = ".text.fn_4dd10")]
pub unsafe extern "C" fn build_routing_tables(blk: u64) -> i64 {
    unsafe {
        wr64(k!(0xc000_0000_1fcc_4cc8) + 28744, 0);
        let buf = fn_1ff64(k!(0x10_0000));
        if rd32(k!(0xc000_0000_1fcd_ddd0)) != 0 {
            fn_569cc(g!(-31104) + 31056);
        }
        let n = lw(blk + 8);
        if n < 3 {
            return 0;
        }
        if n >= 513 {
            fn_1ff40(g!(-31104) + 31080);
            return -1;
        }
        if fn_1fe10(blk) == k!(u64::MAX) as i64 {
            return -1;
        }
        if fn_1fb4c(blk, buf) == k!(u64::MAX) as i64 || fn_1f978(blk, buf) == k!(u64::MAX) as i64 || fn_1f884(blk) == k!(u64::MAX) as i64 {
            return -1;
        }
        if fn_03f80() >> 63 == 0 {
            return 0;
        }
        let mut n = lw(blk + 8);
        if n <= 0 {
            return 0;
        }
        let mut i = 0i64;
        let mut e = blk;
        loop {
            if rd8(e + 32) == 2 {
                let mut a = e;
                while a != e - 96 {
                    if rd8(a + 147) & 0x20 != 0 && rd16(a + 144) as i16 as i64 == k!(u64::MAX) as i64 {
                        let v = rd16(e + 48);
                        wr16(a + 144, v);
                    }
                    a -= 16;
                }
                n = lw(blk + 8);
            }
            let more = i + 1 < n;
            i += 1;
            e += 512;
            if !more {
                return 0;
            }
        }
    }
}
