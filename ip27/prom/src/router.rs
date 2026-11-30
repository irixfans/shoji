//! Router and network discovery. Work package ai moved here: the routing tables' distribution (flash 0x4d8a8). Spec: docs/research/specs/spec-ip27prom-ai.md. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr64};

/// A constant loaded where it is used, so the compiler holds no callee-saved register for it across a call.
macro_rules! k {
    ($v:expr) => {{
        let r: u64;
        unsafe { asm!("dli {r}, {v}", r = out(reg) r, v = const (($v) as u64 as i64), options(nostack, preserves_flags)) };
        r
    }};
}

/// The pool's address plus an offset, formed where it is used so the compiler keeps no spill slot for it.
macro_rules! at {
    ($base:expr, $off:expr) => {{
        let r: u64;
        unsafe { asm!("daddiu {r}, {b}, {o}", r = out(reg) r, b = in(reg) $base, o = const $off, options(nostack, preserves_flags)) };
        r
    }};
}

/// A value the compiler knows nothing about, so it does not turn shifts on it into masks held across calls.
#[inline(always)]
fn opaque(mut v: u64) -> u64 {
    unsafe { asm!("/* {0} */", inout(reg) v, options(nomem, nostack, preserves_flags)) };
    v
}

unsafe extern "C" {
    fn fn_569cc(fmt: u64, ...) -> u64;
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_5ac1c() -> u64;
    fn fn_5a7a0(blk: u64, idx: u64, reg: u64, out: u64) -> i64;
    fn fn_5a854(blk: u64, idx: u64, reg: u64, v: u64) -> i64;
    fn fn_46b84(blk: u64, from: u64, to: u64, flag: u64) -> i64;
    fn fn_3c5cc(route: u64, step: u64, limit: u64) -> i64;
    fn fn_3c5a8(route: u64) -> i64;
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

#[inline(always)]
unsafe fn lh(a: u64) -> i64 {
    unsafe { rd16(a) as i16 as i64 }
}

/// 0x4d8a8, helper: writes `n` words of the entry's table, from `src`, to the neighbour's registers from `reg`, eight bytes apart. False at the first failure.
/// Its own piece: inlined four times the function is over its range.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d8a8_push")]
#[unsafe(link_section = ".text.ovf.fn_4d8a8.push")]
unsafe extern "C" fn write_table_words(blk: u64, idx: u64, reg: u64, src: u64, n: u64) -> bool {
    unsafe {
        let mut i = 0;
        while i < n {
            if fn_5a854(blk, idx, reg + 8 * i, rd32(src + 4 * i) as u64) < 0 {
                return false;
            }
            i += 1;
        }
        true
    }
}

/// 0x4d8a8: "Distributing routing tables". Copies the local node's two tables into the network interface's registers, then for each hub or router
/// entry of its table prints it and writes that neighbour's tables. Gives 0, or the answer that stopped it (-1 before a router's lookup).
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d8a8")]
#[unsafe(link_section = ".text.ovf.fn_4d8a8")]
pub unsafe extern "C" fn distribute_routing_tables() -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 4]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let nasid = fn_5ac1c();
        let pool = k!(0xc000_0000_1fc5_dfe8u64);
        fn_569cc(at!(pool, 576));
        let blk = (nasid << 32) | k!(0xa800_0000_01b0_0000u64);
        let ni = k!(0x9200_0000_0163_8000u64);
        let mut i = 0;
        while i < 16 {
            wr64(ni + 0x100 + 8 * i, rd32(blk + 72 + 4 * i) as u64);
            i += 1;
        }
        i = 0;
        while i < 32 {
            wr64(ni + 8 * i, rd32(blk + 136 + 4 * i) as u64);
            i += 1;
        }
        let mut count = lw(blk + 8);
        if count < 2 {
            return 0;
        }
        let mut ret: i64 = -1;
        let mut idx = 1u64;
        let mut e = blk;
        loop {
            let kind = rd8(e + 544);
            if kind == 1 {
                fn_569cc(at!(pool, 608), idx, rd64(e + 576), lh(e + 546) as u64);
                if !write_table_words(blk, idx, k!(0x63_8100u64), e + 584, 16) || !write_table_words(blk, idx, k!(0x63_8000u64), e + 648, 32) {
                    return ret;
                }
                count = lw(blk + 8);
            } else if kind == 2 {
                fn_569cc(at!(pool, 656), idx, rd64(e + 552), (lh(e + 546) >> 4) as u64, rd8(e + 548) as u64);
                if fn_5a7a0(blk, idx, 24, sp + 8) < 0 {
                    return ret;
                }
                let v = rd64(sp + 8);
                let v = if lw(blk + 16) < 65 {
                    (v & !k!(0xffu64 << 28)) | k!(1u64 << 33)
                } else {
                    ((((v & !k!(0xfffu64 << 36)) | k!(1407u64 << 37)) & !k!(0xffu64 << 28)) | k!(127u64 << 29)) & !1
                };
                wr64(sp + 8, v);
                if fn_5a854(blk, idx, 24, v) < 0 {
                    return ret;
                }
                let route = fn_46b84(blk, 0, idx, 0);
                if route == -1 {
                    return ret;
                }
                ret = fn_3c5cc(route as u64, 10000, k!(3_000_000u64));
                if ret < 0 {
                    return ret;
                }
                ret = fn_5a7a0(blk, idx, 32, sp + 8);
                if ret < 0 {
                    fn_3c5a8(route as u64);
                    return ret;
                }
                let v = (rd64(sp + 8) & !k!(0xfu64 << 56)) | ((opaque(lh(e + 546) as u64) & 0xf) << 56) | k!(1u64 << 60);
                wr64(sp + 8, v);
                ret = fn_5a854(blk, idx, 32, v);
                if ret < 0 {
                    fn_3c5a8(route as u64);
                    return ret;
                }
                ret = fn_3c5a8(route as u64);
                if ret < 0 {
                    fn_3c5a8(route as u64);
                    return ret;
                }
                if fn_5a7a0(blk, idx, 16, sp + 8) < 0 {
                    return ret;
                }
                wr64(sp + 8, rd64(sp + 8) | ((rd8(e + 548) as u64) << 12) | 0x800);
                let mut hw = lh(e + 546);
                if hw < 0 {
                    fn_57844(at!(pool, 712), idx);
                    wr16(e + 546, 0);
                    hw = 0;
                }
                let v = (rd64(sp + 8) & !0x7c0) | ((opaque(hw as u64) as i64 >> 4) as u64) << 6;
                wr64(sp + 8, v);
                if fn_5a854(blk, idx, 16, v) < 0 || !write_table_words(blk, idx, k!(0x7_0100u64), e + 676, 16) || !write_table_words(blk, idx, k!(0x7_0000u64), e + 740, 32) {
                    return ret;
                }
                count = lw(blk + 8);
            }
            idx += 1;
            if (idx as i64) >= count {
                return 0;
            }
            e += 512;
        }
    }
}
