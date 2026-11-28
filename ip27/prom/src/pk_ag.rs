//! Work package ag: the memory bank tests of slice 5 (flash 0x4caec). Spec: docs/research/specs/spec-ip27prom-ag.md.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd64, wr64, wr8};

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
    fn fn_581b4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_54e20(s: u64) -> u64;
    fn fn_5566c(s: u64, c: u64) -> u64;
    fn fn_03f80() -> u64;
    fn fn_55e9c(nasid: u64, bank: u64, base: u64, size: u64);
    fn fn_47668(name: u64, addr: u64, size: u64, flag: u64, extra: u64) -> i64;
    fn fn_5485c(nasid: u64) -> u64;
    fn fn_5ac1c() -> u64;
    fn fn_58438(rec: u64, nasid: u64);
    fn fn_46dc0(rec: u64) -> u64;
    fn fn_54ecc(a: u64, fmt: u64, b: u64, c: u64, d: u64);
}

/// 0x4caec: `(nasid, local, list, extra)`: tests the node's memory banks. For each bank 0 to 7 (printing a dot each time; a bank
/// `list` names is tested only with bit 56 of the control word set) it asks the bank's base and size (0x55e9c) and runs the memory test
/// (0x47668) on the bank: on the local node's bank `local` selects, 32 MB are left out; a 256 MB bank is tested in four pieces unless the
/// node's clock reads 180 or 195 MHz, when a line is printed (0x54ecc, 0x57844) and the bank counts as failed. A failed bank has its
/// digit appended to `list`. Gives -1 when any failed, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4caec")]
#[unsafe(link_section = ".text.fn_4caec")]
pub unsafe extern "C" fn test_banks(nasid: u64, local: u64, list: u64, extra: u64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 86]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let hub = k!(0x9200_0000_01a0_0000) + (nasid << 32);
        let flag840 = (rd64(hub + 24) & 0x1000_0000 != 0) as u64;
        let end0 = list + (fn_54e20(list) as u32 as i32 as i64 as u64);
        let mut cur = end0;
        let s6 = (rd64(hub + 24) >> 32) & 3;
        let half = (s6 as i64 / 2) as u64;
        let mut bank = 0u64;
        while bank < 8 {
            let digit = 48 + bank;
            fn_57844(g!(-31104) + 22392);
            let listed = fn_5566c(list, digit) != 0;
            if listed && (fn_03f80() << 7) as i64 >= 0 {
                bank += 1;
                continue;
            }
            fn_55e9c(nasid, bank, sp, sp + 8);
            let size0 = rd64(sp + 8);
            let is256 = size0 == 0x1000_0000;
            if local != 0 && bank == half {
                wr64(sp, rd64(sp) + 0x200_0000);
                wr64(sp + 8, size0.wrapping_add(k!(0xffff_ffff_fe00_0000)));
            }
            let size = rd64(sp + 8);
            if (size as i64) <= 0 {
                bank += 1;
                continue;
            }
            if local != 0 && bank == half {
                fn_581b4(sp + 16, g!(-31104) + 22400, bank, g!(-31104) + 22424);
            } else {
                fn_581b4(sp + 16, g!(-31104) + 22432, bank);
            }
            let mut bad = false;
            if !is256 {
                bad = fn_47668(sp + 16, (nasid << 32) + k!(0xa800_0000_0000_0000) | (k!(0xff_ffff_ffff) & rd64(sp)), rd64(sp + 8), flag840, extra) < 0;
            } else {
                let mhz = (rd64(nasid.wrapping_shl(32) + k!(0x9000_0000_3000_0000) + 112) / 1_000_000) as u32 as i32 as i64;
                if mhz == 180 || mhz == 195 {
                    let slot = fn_5485c(nasid);
                    let me = fn_5ac1c();
                    let nic = if nasid == me {
                        rd64(k!(0x9200_0000_0160_0108)) >> 56
                    } else {
                        fn_58438(sp + 56, nasid);
                        fn_46dc0(sp + 56)
                    };
                    fn_54ecc(0, g!(-31104) + 22440, nic, slot, bank);
                    fn_57844(g!(-31104) + 22544, nic, slot, bank);
                    if (fn_03f80() << 7) as i64 >= 0 {
                        fn_57844(g!(-31104) + 5120, bank, nic, slot);
                    }
                    bad = true;
                } else {
                    let base = rd64(sp);
                    let size = rd64(sp + 8);
                    let tests = [
                        (base, size.wrapping_add(k!(0xffff_ffff_f400_0000))),
                        (base.wrapping_add(size).wrapping_add(k!(0xffff_ffff_f800_0000)), 0x400_0000u64),
                        (base.wrapping_add(size), 0x400_0000u64),
                        (base.wrapping_add(size).wrapping_add(0x800_0000), 0x400_0000u64),
                    ];
                    for (a, n) in tests {
                        if fn_47668(sp + 16, (nasid << 32) + k!(0xa800_0000_0000_0000) | (k!(0xff_ffff_ffff) & a), n, flag840, extra) < 0 {
                            bad = true;
                            break;
                        }
                    }
                }
            }
            if bad {
                wr8(cur, digit as u8);
                cur += 1;
            }
            bank += 1;
        }
        wr8(cur, 0);
        if cur != end0 { -1 } else { 0 }
    }
}
