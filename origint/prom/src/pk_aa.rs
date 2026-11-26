//! Work package aa: the memory-disable list and the routing lookup cache of slice 5 (flash 0x46790, 0x46b84). Spec: docs/research/specs/spec-ip27prom-aa.md.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd32, rd64, rd8, wr64, wr8};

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
    fn fn_58b60(nasid: u64, name: u64, buf: u64, default: u64, flags: u64) -> i64;
    fn fn_55fd8(nasid: u64, buf: u64) -> u64;
    fn fn_5566c(s: u64, c: u64) -> u64;
    fn fn_54e20(s: u64) -> u64;
    fn fn_4669c(list: u64, mask: u64) -> u64;
    fn fn_58ac4(code: u64) -> u64;
    fn fn_55220(nasid: u64, name: u64, value: u64, msg: u64, a: u64, b: u64) -> i64;
    fn fn_55104(nasid: u64, name: u64, value: u64, flags: u64);
    fn fn_55030(nasid: u64, name: u64, flags: u64);
    fn fn_581b4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_5ac1c() -> u64;
    fn fn_1dad4(blk: u64, from: u64, to: u64, flag: u64) -> i64;
    fn fn_569cc(fmt: u64, ...) -> u64;
}

/// 0x46790: `(nasid, list)`: settles the memory-disable variables for the node. For each bank digit '0' to '7' that `list` names, the
/// size and reason strings (`DisableMemSz`, `MemDisReason`, eight characters each) take the bank's size code and a reason ('1' for a
/// size code other than zero, '4' for code 6 on a 180 or 195 MHz node); the mask (`DisableMemMask`) is checked against `list` and
/// the three variables are written back, or removed when `list` is empty. A Hub register field above 1 sets `SwapBank`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46790")]
#[unsafe(link_section = ".text.fn_46790")]
pub unsafe extern "C" fn memory_disable_list(nasid: u64, list: u64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 8]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let pool = g!(-31104);
        let size = sp;
        let reason = sp + 16;
        let codes = sp + 32;
        let mask = sp + 40;
        let name_size = pool + 11800;
        let name_reason = pool + 11832;
        let name_mask = pool + 1472;
        fn_58b60(nasid, name_size, size, pool + 11816, 0);
        fn_58b60(nasid, name_reason, reason, pool + 11816, 0);
        wr8(sp + 24, 0);
        wr8(sp + 8, 0);
        fn_55fd8(nasid, codes);
        let swap = (rd64(k!(0x9200_0000_01a0_0000) + (nasid << 32) + 24) >> 32) & 3;
        fn_58b60(nasid, name_mask, mask, 0, 0);
        let mhz = (rd64(k!(0x9000_0000_3000_0000) + (nasid << 32) + 112) / 1_000_000) as u32 as i32 as i64;
        let mut i = 0u64;
        while i < 8 {
            let c = 48 + i;
            if fn_5566c(list, c) == 0 {
                wr8(reason + i, 48);
                wr8(size + i, 48);
            } else {
                let named = fn_5566c(mask, c);
                let code = rd8(codes + i);
                if named == 0 {
                    wr8(size + i, code.wrapping_add(48));
                }
                if code != 0 && (4u32 << (code & 31)) == 256 && (mhz == 180 || mhz == 195) {
                    wr8(reason + i, 52);
                } else if rd8(reason + i) == 48 {
                    wr8(reason + i, 49);
                }
            }
            i += 1;
        }
        let ret;
        if fn_54e20(list) != 0 {
            let bad = fn_4669c(list, mask);
            let mut r = rd32(sp + 56) as i32 as i64;
            if bad != 0 {
                r = fn_55220(nasid, name_mask, list, fn_58ac4(43), 0, 0);
            }
            fn_55104(nasid, name_size, size, 0);
            fn_55104(nasid, name_reason, reason, 0);
            ret = r;
        } else {
            fn_55030(nasid, name_mask, 0);
            fn_55030(nasid, name_size, 0);
            fn_55030(nasid, name_reason, 0);
            ret = rd32(sp + 56) as i32 as i64;
        }
        if swap >= 2 {
            fn_581b4(size, pool + 368, swap);
            fn_55104(nasid, pool + 11848, size, 0);
        }
        ret
    }
}

/// 0x46b84: `(blk, from, to, flag)`: the routing lookup (0x1dad4), with the answers for `from` zero and `flag` zero kept in a
/// table of 1024 doublewords (all ones means not yet known) that the first call creates in the node's RAM.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46b84")]
#[unsafe(link_section = ".text.fn_46b84")]
pub unsafe extern "C" fn route_lookup_cached(blk: u64, from: u64, to: u64, flag: u64) -> i64 {
    unsafe {
        let mut pad = MaybeUninit::<[u64; 0]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
        let cell = k!(0xc000_0000_1fcc_4cc8) + 28728;
        if rd64(cell) == 0 {
            let base = (k!(0x9600_0000_0000_0000) + (fn_5ac1c() << 32)) | 0x1c0_0000;
            wr64(cell, base);
            // SGI's three-instruction fill loop (the store in the branch's delay slot): the table is filled while the Hub's counter runs.
            asm!(
                ".set push",
                ".set noreorder",
                "1:",
                "daddiu {p}, {p}, 8",
                "bne {p}, {end}, 1b",
                "sd {v}, -8({p})",
                ".set pop",
                p = inout(reg) base => _,
                end = in(reg) base + 8192,
                v = in(reg) u64::MAX,
                options(nostack),
            );
        }
        let table = (k!(0x9600_0000_0000_0000) + (fn_5ac1c() << 32)) | 0x1c0_0000;
        wr64(cell, table);
        if from != 0 || flag != 0 {
            return fn_1dad4(blk, from, to, flag);
        }
        if to == 0 {
            return -1;
        }
        if to >= 1024 {
            fn_569cc(g!(-31104) + 26872, from, to);
            return fn_1dad4(blk, from, to, flag);
        }
        let hit = rd64(table + to * 8);
        if hit != u64::MAX {
            return hit as i64;
        }
        let r = fn_1dad4(blk, from, to, flag);
        wr64(rd64(cell) + to * 8, r as u64);
        r
    }
}
