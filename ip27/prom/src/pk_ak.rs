//! Work package ak: small routines of slice 6 (flash 0x2a9a0, 0x2aa0c, 0x393cc, 0x3bb24, 0x3bb8c, 0x3d124, 0x3d138, 0x3d2a8). Spec: docs/research/specs/spec-ip27prom-ak.md.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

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
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_58b60(nasid: u64, name: u64, buf: u64, default: u64, flags: u64) -> i64;
    fn fn_55590(s: u64) -> u64;
    fn fn_3726c(a: u64, b: u64, n: u64) -> i64;
    fn fn_4791c(rec: u64, key: u64) -> i64;
    fn fn_474a8(a: u64, b: u64, c: u64) -> u64;
    fn fn_5ac1c() -> u64;
    fn fn_2a544(nasid: u64);
    fn fn_546b0(lock: u64, timeout: u64);
    fn fn_556d8(lock: u64);
    #[allow(clippy::too_many_arguments)]
    fn fn_5435c(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64, a8: u64, a9: u64, a10: u64) -> i64;
    fn fn_3d138(rec: u64, addr: u64, out: u64, count: u64) -> i64;
}

/// 0x2a9a0: `(rec, name)`: when `name` starts with the seven characters of the PROM's text at +2088 and the record's doubleword at +72 is below 2,
/// prints a line and calls 0x2a544 on the local node. Gives 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a9a0")]
#[unsafe(link_section = ".text.ovf.fn_2a9a0")]
pub unsafe extern "C" fn check_name(rec: u64, name: u64) -> u64 {
    unsafe {
        if fn_3726c(name, g!(-32544) + 2088, 7) == 0 && rd64(rec + 72) < 2 {
            fn_57844(g!(-32544) + 32288);
            fn_2a544(fn_5ac1c());
        }
        1
    }
}

/// 0x2aa0c: `(rec, key)`: the index of the first of the record's 128-byte entries (from +128, their number a doubleword at +120) that 0x4791c
/// accepts for `key`, or -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2aa0c")]
#[unsafe(link_section = ".text.ovf.fn_2aa0c")]
pub unsafe extern "C" fn find_entry(rec: u64, key: u64) -> i64 {
    unsafe {
        if rd64(rec + 120) == 0 {
            return -1;
        }
        let mut p = rec + 128;
        let mut i = 0u64;
        loop {
            if fn_4791c(p, key) == 0 {
                return i as i64;
            }
            i += 1;
            if i >= rd64(rec + 120) {
                return -1;
            }
            p += 128;
        }
    }
}

/// 0x393cc: `(nasid, rec)`: when bits 33:32 of the node's register at +24 of the PROM's base (gp-30808) are not zero, swaps the three pairs of
/// adjacent 3-bit fields at bits 8:6 and 11:9, 14:12 and 17:15, 20:18 and 23:21, writes it back and swaps the halfwords at +60 and +62 of the record
/// 0x474a8 finds for `rec`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_393cc")]
#[unsafe(link_section = ".text.fn_393cc")]
pub unsafe extern "C" fn swap_fields(nasid: u64, rec: u64) {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 1]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let reg = g!(-30808) + (nasid << 32) + 24;
        let mut w = rd64(reg);
        if (w >> 32) & 3 == 0 {
            return;
        }
        let mut lo = 6u32;
        while lo < 21 {
            let hi = lo + 3;
            let (a, b) = ((w >> lo) & 7, (w >> hi) & 7);
            w = (w & !((7u64 << lo) | (7u64 << hi))) | (a << hi) | (b << lo);
            lo += 6;
        }
        wr64(reg, w);
        let r = fn_474a8(rec, 0, 3);
        if r != 0 {
            let (x, y) = (rd16(r + 60), rd16(r + 62));
            wr16(r + 62, x);
            wr16(r + 60, y);
        }
    }
}

/// 0x3bb24: `(rec)`: stores at +14 the number the variable named by the PROM's text at +392 (+376 when the word at gp-30880 is set) holds for the node
/// the record's address names (default "0"). Gives that number.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3bb24")]
#[unsafe(link_section = ".text.ovf.fn_3bb24")]
pub unsafe extern "C" fn set_unit_number(rec: u64) -> u64 {
    unsafe {
        let mut text = MaybeUninit::<[u64; 1]>::uninit();
        asm!("/* {0} */", in(reg) text.as_mut_ptr(), options(nostack));
        let buf = text.as_mut_ptr() as u64;
        let name = if rd32(g!(-30880)) == 0 { 392 } else { 376 };
        fn_58b60((rec >> 32) & 0xff, g!(-31216) + name, buf, g!(-31216) + 1320, 0);
        let v = fn_55590(buf);
        wr16(rec + 14, v as u16);
        v
    }
}

/// 0x3bb8c: `(rec, v)`: stores `v` at +24, then for each of the record's `rd8(rec + 23)` words (from +36) forms an address in the node's range
/// (0x96000000_00000000 plus the word and the node's bits, 40 bits) and, where the byte there is 2, stores `v` at +16 of it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3bb8c")]
#[unsafe(link_section = ".text.ovf.fn_3bb8c")]
pub unsafe extern "C" fn set_units(rec: u64, v: u64) {
    unsafe {
        let mut n = rd8(rec + 23) as i64;
        wr64(rec + 24, v);
        if n <= 0 {
            return;
        }
        let node = ((rec >> 32) & 0xff) << 32;
        let mut i = 0i64;
        let mut p = rec;
        loop {
            let a = (((rd32(p + 36) as i32 as i64 as u64).wrapping_add(node)) & 0xff_ffff_ffff) | 0x9600_0000_0000_0000;
            i += 1;
            p += 4;
            if rd8(a) == 2 {
                wr64(a + 16, v);
                n = rd8(rec + 23) as i64;
            }
            if i >= n {
                return;
            }
        }
    }
}

/// 0x3d124: `(rec, i)`: clears the word at +284 of the 64-byte slot `i & 7`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d124")]
#[unsafe(link_section = ".text.fn_3d124")]
pub unsafe extern "C" fn clear_slot(rec: u64, i: u64) {
    unsafe { wr32(rec + ((i & 7) << 6) + 284, 0) }
}

/// 0x3d138: `(rec, addr, out, count)`: reads bytes of the device at `addr` through 0x5435c, one request each under the lock 15, into `out`: `count` of
/// them when it is not negative, otherwise until the next byte of `out` is zero or -count are read. Gives the last request's answer, which is
/// negative when it failed (the bytes before it are kept). When the byte at +28824 of the PROM's text is 55 and `addr` is 1792 to 1807,
/// copies `count` bytes from the PROM's table at +27032 + `addr` and gives `count`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d138")]
#[unsafe(link_section = ".text.ovf.fn_3d138")]
pub unsafe extern "C" fn read_device_bytes(rec: u64, addr: u64, out: u64, count: i64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 2]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let text = g!(-31152);
        let mut at = addr as i32;
        let mut p = out;
        if rd8(text + 28824) == 55 && (addr as i64) >= 1792 && (addr as i64) < 1808 {
            let mut i = 0;
            while (i as i64) < count {
                wr8(p + i, rd8(text + 27032 + addr + i));
                i += 1;
            }
            return count;
        }
        let neg = (0i32.wrapping_sub(count as i32)) as i64;
        let mut n = 0i64;
        loop {
            wr8(sp, at as u8);
            fn_546b0(15, k!(5_000_000u64));
            let r = fn_5435c(rd16(rec) as i16 as i64 as u64, (((at >> 8) & 7) | 0x50) as u64, sp, 1, sp + 4, sp + 8, 1, sp + 12, u64::MAX, k!(1_000_000u64), 0);
            fn_556d8(15);
            let b = rd8(sp + 8);
            p += 1;
            if r < 0 {
                return r;
            }
            n += 1;
            wr8(p - 1, b);
            if count >= 0 {
                if count == n {
                    return r;
                }
            } else if rd8(p) == 0 || neg == n {
                return r;
            }
            at = at.wrapping_add(1);
        }
    }
}

/// 0x3d2a8: `(rec)`: reads one byte at 1792 (0x3d138): 0 for 0x37, -124 for another value, and a negative answer as it is.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d2a8")]
#[unsafe(link_section = ".text.fn_3d2a8")]
pub unsafe extern "C" fn check_id(rec: u64) -> i64 {
    unsafe {
        let mut b = MaybeUninit::<[u64; 1]>::uninit();
        asm!("/* {0} */", in(reg) b.as_mut_ptr(), options(nostack));
        let buf = b.as_mut_ptr() as u64;
        let r = fn_3d138(rec, 1792, buf, 1);
        if r < 0 {
            return r;
        }
        if rd8(buf) == 0x37 { 0 } else { -124 }
    }
}
