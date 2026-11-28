//! Work package ac: the partition checks and the memory-bank settings that follow the NUMAlink set-up (flash 0x4b438, 0x4b5fc, 0x4b70c, 0x4b778). Spec: docs/research/specs/spec-ip27prom-ac.md.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr8};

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
    fn fn_3cf7c(blk: u64, partition: u64) -> u64;
    fn fn_3d04c(blk: u64, idx: u64) -> u64;
    fn fn_3d0b4(nasid: u64, a: u64, fmt: u64, b: u64, c: u64, d: u64);
    fn fn_3d0f0(code: u64) -> u64;
    fn fn_4667c(p: u64, len: u64) -> u64;
    fn fn_46a90(v: u64) -> u64;
    fn fn_55104(nasid: u64, name: u64, value: u64, flags: u64);
    fn fn_5566c(s: u64, c: u64) -> u64;
    fn fn_58b60(nasid: u64, name: u64, buf: u64, default: u64, flags: u64) -> i64;
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

/// 0x4b438: `(blk)`: prints the heading, then checks the router partitions. Two routers of one module must share the partition id
/// (byte +161) of the entry their +144 halfword names: a mismatch prints both NICs and gives 1. Then each entry that is a hub
/// (kind 1) without bit 16 or bit 28 of its flags, or a router (kind 2) without bits 0 and 2 of its halfword +38, and has a
/// partition id above zero (byte +161 for a router, +40 for a hub) must pass 0x3cf7c; a failure prints the id and gives 1.
/// Prints `DONE` and gives 0 otherwise.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4b438")]
#[unsafe(link_section = ".text.fn_4b438")]
pub unsafe extern "C" fn check_partitions(blk: u64) -> u64 {
    unsafe {
        let pool = g!(-31104);
        fn_57844(pool + 27360);
        let mut n = lw(blk + 8);
        if n > 0 {
            let mut e = blk;
            let mut end = blk + ((n as u64) << 9);
            loop {
                if rd8(e + 32) == 2 && rd16(e + 38) & 1 == 0 {
                    let mate = rd16(e + 144) as i16 as i64;
                    if mate != -1 {
                        let m = blk + ((mate as u64) << 9);
                        if rd8(e + 161) != rd8(m + 161) {
                            fn_57844(pool + 1020);
                            fn_57844(pool + 27408, rd64(e + 40), rd64(m + 40));
                            return 1;
                        }
                    }
                }
                e += 512;
                if e >= end {
                    break;
                }
            }
            let mut i = 0i64;
            e = blk;
            loop {
                let kind = rd8(e + 32);
                let id;
                if kind == 1 {
                    if rd32(e + 36) & 0x1001_0000 != 0 {
                        id = 0;
                    } else {
                        id = rd8(e + 40) as i8 as i64;
                    }
                } else if rd16(e + 38) & 5 != 0 {
                    id = 0;
                } else {
                    id = rd8(e + 161) as i8 as i64;
                }
                if id > 0 {
                    if fn_3cf7c(blk, id as u64) != 0 {
                        fn_57844(pool + 1020);
                        fn_57844(pool + 27496, id as u64);
                        return 1;
                    }
                    n = lw(blk + 8);
                    i += 1;
                    e += 512;
                    end = blk + ((n as u64) << 9);
                    if i < n {
                        continue;
                    }
                    break;
                }
                e += 512;
                i += 1;
                if e >= end {
                    break;
                }
            }
        }
        fn_57844(pool + 2392);
        0
    }
}

/// 0x4b5fc: `(blk)`: gives each router entry (kind 2) its partition id (byte +161): zero when bit 0 of its halfword +38 is set,
/// else 0x3d04c's answer for the entry or, when that fails, for the entry its +144 halfword names. When both fail it prints the
/// warning with the router's NIC and leaves the byte alone. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4b5fc")]
#[unsafe(link_section = ".text.fn_4b5fc")]
pub unsafe extern "C" fn assign_router_partitions(blk: u64) -> u64 {
    unsafe {
        let mut pad = MaybeUninit::<[u64; 1]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
        let mut n = lw(blk + 8);
        if n <= 0 {
            return 0;
        }
        let mut i = 0i64;
        let mut e = blk;
        loop {
            if rd8(e + 32) as u64 == k!(2) {
                if rd16(e + 38) & 1 != 0 {
                    wr8(e + 161, 0);
                    n = lw(blk + 8);
                } else {
                    let mut v = fn_3d04c(blk, i as u64) as i64;
                    if v == k!(u64::MAX) as i64 {
                        let mate = rd16(e + 144) as i16 as i64;
                        if mate != k!(u64::MAX) as i64 {
                            v = fn_3d04c(blk, mate as u64) as i64;
                        }
                    }
                    if v != k!(u64::MAX) as i64 {
                        wr8(e + 161, v as u8);
                    } else {
                        fn_57844(g!(-31104) + 28064, rd64(e + 40));
                    }
                    n = lw(blk + 8);
                }
                i += 1;
                e += 512;
                if i < n {
                    continue;
                }
                return 0;
            }
            i += 1;
            e += 512;
            if i >= n {
                return 0;
            }
        }
    }
}

/// 0x4b70c: `(blk)`: 0 when some hub entry (kind 1, bit 16 of its flags clear) has a byte +41 below 6, else 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4b70c")]
#[unsafe(link_section = ".text.fn_4b70c")]
pub unsafe extern "C" fn all_hubs_numbered(blk: u64) -> u64 {
    unsafe {
        let n = lw(blk + 8);
        if n <= 0 {
            return 1;
        }
        let end = blk + ((n as u64) << 9);
        let mut e = blk;
        loop {
            if rd8(e + 32) == 1 && rd32(e + 36) & 0x1_0000 == 0 && rd8(e + 41) < 6 {
                return 0;
            }
            e += 512;
            if e >= end {
                return 1;
            }
        }
    }
}

/// 0x4b778: `(nasid)`: settles the bank-enable variables of a node against the Hub's memory configuration. Compares the two CPU
/// slots' presence characters ('1' or '2' for each of the node's two processor slots) with the variable of the same name, reporting
/// a difference, and stores them. Then writes the bank variables (`DisableMemMask`, `DisableMemSz` and the ones beside them): for
/// each of the eight banks a character built from the Hub's three-bit field and the mask, compared with the variable's, each
/// difference reported (0x3d0b4 and a line) and the built string stored with 0x55104.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4b778")]
#[unsafe(link_section = ".text.ovf.fn_4b778")]
pub unsafe extern "C" fn settle_bank_variables(nasid: u64) {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 17]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let pool = g!(-31104);
        fn_4667c(sp, 4);
        fn_4667c(sp + 4, 4);
        let hub = k!(0x9200_0000_0180_0000) + (nasid << 32);
        if rd64(hub + 64) != 0 {
            wr8(sp, if rd64(hub + 80) != 0 { b'2' } else { b'1' });
        }
        if rd64(hub + 72) != 0 {
            wr8(sp + 1, if rd64(hub + 88) != 0 { b'2' } else { b'1' });
        }
        let name_cpu = pool + 12448;
        if fn_58b60(nasid, name_cpu, sp + 4, 0, 0) >= 0 {
            if rd8(sp) != rd8(sp + 4) {
                let a = fn_3d0f0(rd8(sp + 4) as u64 - 48);
                let b = fn_3d0f0(rd8(sp) as u64 - 48);
                fn_3d0b4(nasid, 0, pool + 12456, a, b, 0);
                let a = fn_3d0f0(rd8(sp + 4) as u64 - 48);
                let b = fn_3d0f0(rd8(sp) as u64 - 48);
                fn_57844(pool + 12496, nasid, a, b);
            }
            if rd8(sp + 1) != rd8(sp + 5) {
                let a = fn_3d0f0(rd8(sp + 5) as u64 - 48);
                let b = fn_3d0f0(rd8(sp + 1) as u64 - 48);
                fn_3d0b4(nasid, 0, pool + 12552, a, b, 0);
                let a = fn_3d0f0(rd8(sp + 5) as u64 - 48);
                let b = fn_3d0f0(rd8(sp + 1) as u64 - 48);
                fn_57844(pool + 12592, nasid, a, b);
            }
        }
        fn_55104(nasid, name_cpu, sp, 0);
        let cfg = fn_46a90(rd64(k!(0x9200_0000_01a0_0000) + (nasid << 32) + 24));
        let mask = sp + 8;
        let built = sp + 24;
        let given = sp + 40;
        fn_4667c(mask, 16);
        fn_4667c(built, 16);
        fn_4667c(given, 16);
        fn_58b60(nasid, pool + 1472, mask, 0, 0);
        let mut i = 0u64;
        while i < 8 {
            let field = (cfg >> (3 * i)) & 7;
            let c = if field != 0 {
                b'2'
            } else if fn_5566c(mask, 48 + i) != 0 {
                b'1'
            } else {
                b'0'
            };
            wr8(built + i, c);
            i += 1;
        }
        let name_mask = pool + 12648;
        let r = fn_58b60(nasid, name_mask, given, 0, 0);
        if r >= 0 {
            let mut i = 0u64;
            while i < 8 {
                let p = rd8(given + i);
                let c = rd8(built + i);
                if p != c {
                    let x = fn_3d0f0(p as u64 - 48);
                    let y = fn_3d0f0(c as u64 - 48);
                    fn_3d0b4(nasid, 0, pool + 12656, i, x, y);
                    let x = fn_3d0f0(rd8(given + i) as u64 - 48);
                    let y = fn_3d0f0(rd8(built + i) as u64 - 48);
                    fn_57844(pool + 12704, nasid, i, x, y);
                }
                i += 1;
            }
        }
        fn_55104(nasid, name_mask, built, 0);
        let size_var = sp + 56;
        let size_built = sp + 72;
        let sizes_var = sp + 88;
        fn_4667c(size_var, 16);
        fn_4667c(size_built, 16);
        fn_4667c(sizes_var, 16);
        fn_58b60(nasid, pool + 11800, size_var, 0, 0);
        let mut i = 0u64;
        while i < 8 {
            let field = (cfg >> (3 * i)) & 7;
            let c = if field != 0 {
                (field + 48) as u8
            } else if fn_5566c(mask, 48 + i) != 0 {
                rd8(size_var + i)
            } else {
                b'0'
            };
            wr8(size_built + i, c);
            i += 1;
        }
        let name_order = pool + 12768;
        if fn_58b60(nasid, name_order, sizes_var, 0, 0) >= 0 {
            let mut i = 0u64;
            while i < 8 {
                let c = rd8(size_built + i);
                let p = rd8(sizes_var + i);
                if c != p {
                    let size = |ch: u8| -> u64 { if ch == b'0' { 0 } else { (4u32 << ((ch as u32).wrapping_sub(48) & 31)) as u64 } };
                    fn_3d0b4(nasid, 0, pool + 12784, i, size(p), size(c));
                    fn_57844(pool + 12848, nasid, i, size(rd8(sizes_var + i)), size(rd8(size_built + i)));
                }
                i += 1;
            }
        }
        fn_55104(nasid, name_order, size_built, 0);
    }
}
