//! Work package nw06: 30 routines of the CPU PROM's monitor commands in flash 0x18cec-0x1c09c (module number and NIC, ELSC switches and
//! password, NVRAM dump and edit, the ELSC console ring, Hub error spool, config print, flash write). Spec: docs/research/specs/spec-ip27prom-nw06.md.

#![allow(dead_code, unused_unsafe, unused_assignments, clippy::missing_safety_doc)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd8, rd16, rd32, rd64, wr32, wr64};

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

unsafe extern "C" {
    fn fn_04010() -> u64;
    fn fn_0411c(a0: u64) -> u64;
    fn fn_0a394(ctx: u64, i: u64) -> i64;
    fn fn_0a4ec(ctx: u64, lo: u64, hi: u64) -> u64;
    fn fn_0adac(ctx: u64) -> u64;
    fn fn_190b8(a0: u64, a1: u64, a2: u64) -> i64;
    fn fn_18f44(a0: u64) -> u64;
    fn fn_18ff4(a0: u64, a1: u64, a2: u64) -> i64;
    fn fn_1957c(a0: u64, a1: u64) -> i64;
    fn fn_195c8(a0: u64, a1: u64) -> i64;
    fn fn_19724(a0: u64, a1: u64, a2: u64) -> i64;
    fn fn_19878(a0: u64) -> u64;
    fn fn_18cec(a0: u64, a1: u64) -> i64;
    fn fn_18dcc(a0: u64, a1: u64) -> i64;
    fn fn_1a2d0(a0: u64) -> u64;
    fn fn_1a35c(a0: u64) -> i64;
    fn fn_1a4fc(a0: u64) -> u64;
    fn fn_1a554(a0: u64, a1: u64, a2: u64) -> u64;
    fn fn_1a578() -> u64;
    fn fn_1a59c() -> u64;
    fn fn_1a5c0(a0: u64) -> u64;
    fn fn_1a5f0() -> u64;
    fn fn_1a614() -> u64;
    fn fn_1a7f4(a0: u64) -> u64;
    fn fn_1a828(a0: u64, a1: u64) -> u64;
    fn fn_1a890(a0: u64, a1: u64, a2: u64) -> u64;
    fn fn_1a948(a0: u64, a1: u64, a2: u64) -> u64;
    fn fn_1b444(a0: u64, a1: u64) -> u64;
    fn fn_1b600(a0: u64) -> u64;
    fn fn_1c838(a0: u64, a1: u64) -> i64;
    fn fn_216f8(a0: u64, a1: u64) -> i64;
    fn fn_24008(a0: u64) -> u64;
    fn fn_25c88(a0: u64) -> i64;
    fn fn_25d0c(a0: u64, a1: u64, a2: u64) -> i64;
    fn fn_2c2d4(a0: u64, a1: u64) -> u64;
    fn fn_2c8d8(a0: u64, a1: u64) -> u64;
    fn fn_32560(a0: u64, a1: u64) -> u64;
    fn fn_32cbc(a0: u64) -> u64;
    fn fn_32d00(a0: u64) -> u64;
    fn fn_37f90(a0: u64, a1: u64) -> u64;
    fn fn_3a64c(a0: u64, a1: u64, a2: u64, a3: u64) -> i64;
    fn fn_3ab30(a0: u64) -> u64;
    fn fn_3d138(a0: u64, a1: u64, a2: u64, a3: u64) -> i64;
    fn fn_3d2a8(a0: u64) -> i64;
    fn fn_3e054(a0: u64, a1: u64, a2: u64) -> i64;
    fn fn_3ded8(a0: u64, a1: u64, a2: u64, a3: u64) -> i64;
    fn fn_459ec(a0: u64, a1: u64, a2: u64) -> i64;
    fn fn_45884(a0: u64, a1: u64) -> u64;
    fn fn_46dc0(a0: u64) -> u64;
    fn fn_46f64(a0: u64) -> u64;
    fn fn_4667c(a0: u64, a1: u64) -> u64;
    fn fn_4791c(a0: u64, a1: u64) -> u64;
    fn fn_4cf50(a0: u64, a1: u64) -> u64;
    fn fn_4d61c(a0: u64) -> u64;
    fn fn_4ec64(a0: u64, a1: u64) -> i64;
    fn fn_4f0d0(a0: u64) -> u64;
    fn fn_50320(a0: u64, a1: u64) -> u64;
    fn fn_541c0(a0: u64, a1: u64) -> i64;
    fn fn_549dc(a0: u64, a1: u64, a2: u64) -> u64;
    fn fn_55104(a0: u64, a1: u64, a2: u64, a3: u64) -> u64;
    fn fn_55590(a0: u64) -> u64;
    fn fn_5566c(a0: u64, a1: u64) -> u64;
    fn fn_562cc(a0: u64, a1: u64, a2: u64) -> i64;
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_57afc(a0: u64, a1: u64, a2: u64) -> u64;
    fn fn_581b4(a0: u64, a1: u64, a2: u64) -> u64;
    fn fn_58b60(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> u64;
    fn fn_5ac1c() -> u64;
    fn fn_5ad88(a0: u64) -> u64;
}

const UNCACHED: u64 = 0x9600_0000_0000_0000;
const M40: u64 = 0xFF_FFFF_FFFF;

#[inline(always)]
fn sx32(v: u32) -> u64 {
    v as i32 as i64 as u64
}

#[inline(always)]
fn sx16(v: u16) -> u64 {
    v as i16 as i64 as u64
}

/// The text `n` past the first string pool.
#[inline(always)]
unsafe fn s1(n: u64) -> u64 {
    g!(-32744) + n
}

/// Prints `fmt` with the error text 0x3ab30 gives for `code`. Its own piece: the callers share one copy to stay in free flash.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18e18_err")]
#[unsafe(link_section = ".text.ovf.fn_18e18.err")]
unsafe extern "C" fn err_line(fmt: u64, code: u64) -> u64 {
    unsafe {
        let e = fn_3ab30(code);
        fn_57844(fmt, e)
    }
}

/// 0x18cec: `(a, out)`: 0x3e054 of a scratch block, the slot gp-32712 and `a`, then clears the doubleword at `out` and has 0x3ded8 fill `out`+2; a positive callee answer is -123.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18cec")]
#[unsafe(link_section = ".text.fn_18cec")]
pub unsafe extern "C" fn read_id_block(a: u64, out: u64) -> i64 {
    let mut buf = MaybeUninit::<[u64; 12]>::uninit();
    let b = buf.as_mut_ptr() as u64;
    let r = unsafe { fn_3e054(b, g!(-32712), a) };
    if r != 0 {
        return if r > 0 { -123 } else { r };
    }
    unsafe { wr64(out, 0) };
    let r = unsafe { fn_3ded8(b, out + 2, 0, 0) };
    if r != 0 {
        return if r > 0 { -123 } else { r };
    }
    0
}

/// 0x18d6c: `()`: reads the module NIC of the current node with 0x18cec and prints it, or the error text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18d6c")]
#[unsafe(link_section = ".text.fn_18d6c")]
pub unsafe extern "C" fn show_module_nic() -> u64 {
    unsafe {
        let mut v = MaybeUninit::<u64>::uninit();
        let r = fn_18cec(fn_04010(), v.as_mut_ptr() as u64);
        if r < 0 {
            return err_line(g!(-32720) + 9304, r as u64);
        }
        fn_57844(s1(16472), v.assume_init())
    }
}

/// 0x18dcc: `(dev, v)`: after 0x3d2a8 on `dev` writes the byte `v` to its register 1802 (0x3a64c); the first negative answer is returned, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18dcc")]
#[unsafe(link_section = ".text.fn_18dcc")]
pub unsafe extern "C" fn write_byte_1802(dev: u64, v: u64) -> i64 {
    let mut b = v as u8;
    unsafe {
        let r = fn_3d2a8(dev);
        if r < 0 {
            return r;
        }
        let r = fn_3a64c(dev, 1802, &mut b as *mut u8 as u64, 1);
        if r < 0 {
            return r;
        }
    }
    0
}

/// 0x18e18: `(s, set)`: with `set` writes the number in `s` (0x32cbc) as the byte through 0x18dcc; without, prints the partition id (0x4f0d0).
#[inline(never)]
#[unsafe(export_name = "rb_fn_18e18")]
#[unsafe(link_section = ".text.ovf.fn_18e18")]
pub unsafe extern "C" fn partition_command(s: u64, set: u64) -> u64 {
    unsafe {
        if set != 0 {
            let v = fn_32cbc(s);
            let me = fn_04010();
            return fn_18dcc(me, sx32(v as u32)) as u64;
        }
        let me = fn_04010();
        let id = fn_4f0d0(me);
        fn_57844(s1(16448), id)
    }
}

/// The rest of 0x190b8 for a board of kind 49: collects its chain of records into `out` (0x18ff4), through the router when the board names one. Its own piece: the
/// whole function does not fit one hole of free flash.
#[inline(never)]
#[unsafe(export_name = "rb_fn_190b8_chain")]
#[unsafe(link_section = ".text.ovf.fn_190b8.chain")]
unsafe extern "C" fn chain_boards(s2: u64, out: u64) -> i64 {
    unsafe {
        let c = fn_18ff4(s2, out, 48);
        if c < 0 {
            return -1;
        }
        if fn_18f44(s2) != 0 {
            return if fn_18ff4(s2, out + ((c as u64) << 3), 78) < 0 { -1 } else { 0 };
        }
        let q = fn_50320(s2, 9);
        if q == 0 {
            return -1;
        }
        let h = rd16(q + 120);
        if h as i16 != -1 {
            let a0 = UNCACHED | (M40 & sx32(rd32(q + 124)).wrapping_add(sx16(h) << 32));
            if rd8(a0 + 5) != 49 {
                return -1;
            }
            return if fn_18ff4(a0, out + ((c as u64) << 3), 48) < 0 { -1 } else { 0 };
        }
        if c <= 0 {
            return 0;
        }
        let end = out + ((c as u64) << 3);
        let mut p = out;
        loop {
            let e = rd64(p);
            p += 8;
            if rd8(e + 5) == 17 && fn_46f64(sx16(rd16(s2 + 32))) != 0 {
                return link_warning(s1(27408), s2);
            }
            if p == end {
                return 0;
            }
        }
    }
}

/// Prints a link-down warning for the board record `rec` (its number and slot) and the numbering warning; gives -1. Its own piece to keep 0x190b8 in free flash.
#[inline(never)]
#[unsafe(export_name = "rb_fn_190b8_warn")]
#[unsafe(link_section = ".text.ovf.fn_190b8.warn")]
unsafe extern "C" fn link_warning(fmt: u64, rec: u64) -> i64 {
    unsafe {
        fn_57844(fmt, sx16(rd16(rec + 32)), (rd8(rec + 10) & 15) as u64);
        fn_57844(s1(27296));
    }
    -1
}

/// 0x190b8: `(nasid, out, n)`: clears `n` doublewords at `out`, finds the node's hub record and the board it names, and leaves up to two records in `out`;
/// -1 with a console line when the node has none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_190b8")]
#[unsafe(link_section = ".text.ovf.fn_190b8")]
pub unsafe extern "C" fn find_boards(nasid: u64, out: u64, n: u64) -> i64 {
    unsafe {
        fn_4667c(out, n << 3);
        let a1 = nasid << 32;
        let base = UNCACHED.wrapping_add(a1);
        let v1 = rd64((base | 0x2000) + 72) & M40;
        let w = sx32(rd32((base | v1) + 20));
        let a0 = if w == 0 { 0 } else { UNCACHED | (M40 & w.wrapping_add(a1)) };
        let hub = fn_45884(a0, 17);
        if hub == 0 {
            fn_57844(s1(27128), nasid);
            return -1;
        }
        if rd32(g!(-30880)) != 0 {
            wr64(out, hub);
            return 0;
        }
        let t = fn_50320(hub, 2);
        if t == 0 {
            fn_57844(s1(27176), nasid);
            wr64(out, hub);
            return -1;
        }
        let h = rd16(t + 60);
        if h as i16 == -1 {
            if fn_46f64(sx16(rd16(hub + 32))) == 0 {
                wr64(out, hub);
                return 0;
            }
            return link_warning(s1(27232), hub);
        }
        let s2 = UNCACHED | (M40 & sx32(rd32(t + 64)).wrapping_add(sx16(h) << 32));
        let k = rd8(s2 + 5);
        if k != 49 {
            if k == 17 {
                wr64(out + 8, s2);
                wr64(out, hub);
                return 0;
            }
            fn_57844(s1(27344), sx16(rd16(hub + 32)));
            return -1;
        }
        chain_boards(s2, out)
    }
}

/// 0x193a8: `(args, mode)`: mode 1 sets the module number (0x4ec64) when the system controller answers, else prints it (0x46dc0, or the PROM's own config line when
/// the controller is there); returns the last call's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_193a8")]
#[unsafe(link_section = ".text.ovf.fn_193a8")]
pub unsafe extern "C" fn module_command(args: u64, mode: u64) -> u64 {
    unsafe {
        let mut w: u32 = 0;
        let cur = fn_04010();
        let flag = g!(-30880);
        if mode != 1 {
            if rd32(flag) == 0 {
                let r = fn_46dc0(cur);
                return fn_57844(s1(16424), r);
            }
            let n = fn_5ac1c();
            let a1 = if rd32(flag) == 0 { g!(-32720) + 392 } else { g!(-32720) + 376 };
            let mut buf = MaybeUninit::<[u64; 6]>::uninit();
            let b = buf.as_mut_ptr() as u64;
            fn_58b60(n, a1, b, g!(-32720) + 1320, 0);
            let t = fn_55590(b);
            return fn_57844(s1(16424), t);
        }
        let val = fn_32cbc(args);
        let mut v0 = val;
        if rd32(flag) == 0 {
            let r = fn_4ec64(cur, sx32(val as u32));
            v0 = r as u64;
            if r < 0 {
                v0 = fn_57844(s1(16344));
            }
        }
        let p = rd64(args + 8);
        let empty = rd32(p) == 0;
        let again = rd32(flag);
        if empty {
            if again == 0 {
                return v0;
            }
            return fn_57844(s1(16368));
        }
        let n = fn_5ac1c();
        let mut slots = MaybeUninit::<[u64; 6]>::uninit();
        let sl = slots.as_mut_ptr() as *mut u64;
        let r = fn_190b8(n, sl as u64, 6);
        if r < 0 {
            return r as u64;
        }
        let mut name = MaybeUninit::<[u8; 24]>::uninit();
        let nb = name.as_mut_ptr() as u64;
        fn_581b4(nb, g!(-32720) + 368, val);
        let mut last = 0u64;
        for i in 0..6 {
            let e = *sl.add(i);
            last = e;
            if e != 0 {
                fn_2c8d8(sx16(rd16(e + 32)), &mut w as *mut u32 as u64);
                let a1 = if rd32(flag) != 0 { g!(-32720) + 376 } else { g!(-32720) + 392 };
                let e = *sl.add(i);
                fn_55104(sx16(rd16(e + 32)), a1, nb, 0);
                let e = *sl.add(i);
                last = fn_2c2d4(sx16(rd16(e + 32)), sx32(w));
            }
        }
        last
    }
}

/// 0x195c8: `(dev, s)`: after 0x3d2a8 copies up to four bytes of the string `s`, padded with spaces, to the device's register 1793 (0x3a64c).
#[inline(never)]
#[unsafe(export_name = "rb_fn_195c8")]
#[unsafe(link_section = ".text.fn_195c8")]
pub unsafe extern "C" fn write_name(dev: u64, s: u64) -> i64 {
    unsafe {
        let r = fn_3d2a8(dev);
        if r < 0 {
            return r;
        }
        let mut buf = [0u8; 4];
        let mut p = s;
        for slot in buf.iter_mut() {
            let c = rd8(p);
            if c == 0 {
                *slot = 32;
            } else {
                *slot = c;
                p += 1;
            }
        }
        fn_3a64c(dev, 1793, buf.as_mut_ptr() as u64, 4)
    }
}

/// 0x19668: `(arg, set)`: with `set` reads a name from `arg` (0x32560) and writes it with 0x195c8; without, reads it back (0x1957c) and prints it; errors print the controller's text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19668")]
#[unsafe(link_section = ".text.fn_19668")]
pub unsafe extern "C" fn password_command(arg: u64, set: u64) -> u64 {
    unsafe {
        let me = fn_04010();
        let mut buf = MaybeUninit::<[u8; 40]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        if set != 0 {
            fn_32560(arg, b);
            let r = fn_195c8(me, b);
            if r < 0 {
                return err_line(s1(16256), r as u64);
            }
            return r as u64;
        }
        let r = fn_1957c(me, b);
        if r < 0 {
            return err_line(s1(16288), r as u64);
        }
        fn_57844(s1(16320), b)
    }
}

/// 0x19724: `(dev, a, b)`: after 0x3d2a8 writes the bytes `a` and `b` to the device's registers 1797 and 1798; the first negative answer is returned, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19724")]
#[unsafe(link_section = ".text.fn_19724")]
pub unsafe extern "C" fn write_two_bytes(dev: u64, a: u64, b: u64) -> i64 {
    let mut a = a as u8;
    let mut b = b as u8;
    unsafe {
        let r = fn_3d2a8(dev);
        if r < 0 {
            return r;
        }
        let r = fn_3a64c(dev, 1797, &mut a as *mut u8 as u64, 1);
        if r < 0 {
            return r;
        }
        let r = fn_3a64c(dev, 1798, &mut b as *mut u8 as u64, 1);
        if r < 0 {
            return r;
        }
    }
    0
}

/// 0x1979c: `(arg, set)`: with `set` parses two numbers from `arg` (0x32cbc twice) and writes them as bytes with 0x19724; without, reads them (0x25d0c) and prints both.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1979c")]
#[unsafe(link_section = ".text.fn_1979c")]
pub unsafe extern "C" fn debug_switches_command(arg: u64, set: u64) -> u64 {
    unsafe {
        let me = fn_04010();
        if set != 0 {
            let a = fn_32cbc(arg) as u8;
            let b = fn_32cbc(arg) as u8;
            let r = fn_19724(me, b as u64, a as u64);
            if r < 0 {
                return err_line(s1(16168), r as u64);
            }
            return r as u64;
        }
        let mut pair = MaybeUninit::<[u8; 2]>::uninit();
        let p = pair.as_mut_ptr() as *mut u8;
        let r = fn_25d0c(me, p as u64 + 1, p as u64);
        if r < 0 {
            return err_line(s1(16208), r as u64);
        }
        fn_57844(s1(16248), *p.add(1) as u64, *p as u64)
    }
}

/// 0x19878: `(m)`: a space (0x32d00), then bits 7 to 0 of `m` as two texts ("XX" set, "--" clear).
#[inline(never)]
#[unsafe(export_name = "rb_fn_19878")]
#[unsafe(link_section = ".text.fn_19878")]
pub unsafe extern "C" fn print_bits(m: u64) -> u64 {
    unsafe {
        fn_32d00(32);
        let mut r = 0;
        for i in (0..8).rev() {
            r = fn_57844(if m & (1 << i) != 0 { s1(15920) } else { s1(15924) });
        }
        r
    }
}

/// 0x19920: `()`: reads the debug switch pair (0x25d0c) and the hardware switches (0x25c88) and prints the three rows as bits and hex.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19920")]
#[unsafe(link_section = ".text.ovf.fn_19920")]
pub unsafe extern "C" fn show_switches() -> u64 {
    unsafe {
        let me = fn_04010();
        let mut pair = MaybeUninit::<[u8; 2]>::uninit();
        let p = pair.as_mut_ptr() as *mut u8;
        let mut r = fn_25d0c(me, p as u64, p as u64 + 1);
        if r >= 0 {
            r = fn_25c88(me);
        }
        if r < 0 {
            return err_line(s1(15928), r as u64);
        }
        let s0 = r as u64;
        let (b0, b1) = (*p as u64, *p.add(1) as u64);
        fn_57844(s1(15968));
        fn_57844(s1(16048), b0, b1);
        fn_19878(b0);
        fn_19878(b1);
        fn_57844(s1(16080), s0);
        fn_19878(s0);
        fn_57844(s1(16136), b0, s0 ^ b1);
        fn_19878(b0);
        fn_19878(s0 ^ b1);
        fn_32d00(10)
    }
}

/// 0x19a0c: `(arg, n)`: a hex dump of the controller's NVRAM: an optional count (n of 2 or more), a start address, 16 bytes a line with the address first, stopping on the abort check
/// (0x4d61c) or past 0x7ff.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19a0c")]
#[unsafe(link_section = ".text.ovf.fn_19a0c")]
pub unsafe extern "C" fn nvram_dump(arg: u64, n: u64) {
    unsafe {
        let mut count = if n >= 2 { fn_32cbc(arg) } else { 1 };
        let mut addr = fn_32cbc(arg);
        let me = fn_04010();
        let mut a32 = addr as u32;
        let nl = g!(-32720) + 1020;
        let abort = arg + 1208;
        let mut col = 0u32;
        let mut b = 0u8;
        loop {
            if count == 0 || fn_4d61c(abort) != 0 {
                if col != 0 {
                    fn_57844(nl);
                }
                return;
            }
            if addr >= 2048 {
                if col != 0 {
                    fn_57844(nl);
                }
                fn_57844(s1(15736), addr);
                break;
            }
            let r = fn_3d138(me, sx32(a32), &mut b as *mut u8 as u64, 1);
            if r < 0 {
                if col != 0 {
                    fn_57844(nl);
                }
                err_line(s1(15792), r as u64);
                break;
            }
            if col == 0 {
                fn_57844(s1(15904), addr);
            }
            fn_57844(s1(15912), b as u64);
            col += 1;
            if col == 16 {
                fn_57844(nl);
                col = 0;
            }
            a32 = a32.wrapping_add(1);
            count = count.wrapping_sub(1);
            addr += 1;
        }
        if col != 0 {
            fn_57844(nl);
        }
    }
}

/// 0x19bc4: `(arg, mode)`: edits the controller's NVRAM: mode 0 or 1 reads hex bytes line by line (0x37f90) and writes each, mode 2 or more fills from a start address with a byte
/// (mode 3 and over also take a count); the first address past 0x7ff or failed write ends it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19bc4")]
#[unsafe(link_section = ".text.ovf.fn_19bc4")]
pub unsafe extern "C" fn nvram_edit(arg: u64, mode: u64) {
    unsafe {
        let count = if mode >= 3 { fn_32cbc(arg) } else { 1 };
        let fill = if mode >= 2 { fn_32cbc(arg) } else { 0 };
        let mut addr = fn_32cbc(arg);
        let me = fn_04010();
        let mut a32 = addr as u32;
        let mut b = 0u8;
        if mode < 2 {
            let mut line = MaybeUninit::<[u8; 80]>::uninit();
            let l = line.as_mut_ptr() as *mut u8;
            loop {
                if addr >= 2048 {
                    fn_57844(s1(15736), addr);
                    return;
                }
                let r = fn_3d138(me, sx32(a32), &mut b as *mut u8 as u64, 1);
                if r < 0 {
                    err_line(s1(15792), r as u64);
                    return;
                }
                fn_57844(s1(15840), addr, b as u64);
                if fn_37f90(l as u64, 80) == 0 {
                    return;
                }
                let c = *l;
                if c != 0 {
                    if !(c.is_ascii_digit() || (b'A'..=b'F').contains(&c) || (b'a'..=b'f').contains(&c)) {
                        return;
                    }
                    b = fn_57afc(l as u64, 0, 16) as u8;
                    let r = fn_3a64c(me, sx32(a32), &mut b as *mut u8 as u64, 1);
                    if r < 0 {
                        err_line(s1(15856), r as u64);
                        return;
                    }
                }
                a32 = a32.wrapping_add(1);
                addr += 1;
            }
        }
        if count == 0 {
            return;
        }
        let end = count.wrapping_add(addr);
        b = fill as u8;
        loop {
            if addr >= 2048 {
                fn_57844(s1(15736), addr);
                return;
            }
            let r = fn_3a64c(me, sx32(a32), &mut b as *mut u8 as u64, 1);
            if r < 0 {
                err_line(s1(15856), r as u64);
                return;
            }
            addr += 1;
            a32 = a32.wrapping_add(1);
            if addr == end {
                return;
            }
        }
    }
}

/// 0x1a2d0: `(q)`: takes the next byte from the 128-byte input ring at `q` (read index +136, write index +132, bytes from +4), waiting on 0x1a35c while it is empty;
/// -1 when that fails other than with -10.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a2d0")]
#[unsafe(link_section = ".text.ovf.fn_1a2d0")]
pub unsafe extern "C" fn ring_get(q: u64) -> u64 {
    unsafe {
        let mut idx = sx32(rd32(q + 136));
        let mut head = rd32(q + 132);
        while head == idx as u32 {
            let r = fn_1a35c(q);
            if r < 0 && r != -10 {
                return u64::MAX;
            }
            idx = sx32(rd32(q + 136));
            head = rd32(q + 132);
        }
        let next = (idx as u32).wrapping_add(1) as i32;
        let s = next >> 31;
        let m = (((next ^ s).wrapping_sub(s)) & 0x7f) ^ s;
        let byte = rd8(idx.wrapping_add(q) + 4) as u64;
        wr32(q + 136, m.wrapping_sub(s) as u32);
        byte
    }
}

/// 0x1a4fc: `(q)`: 1 when the ring at `q` has a byte; when it looks empty asks 0x1a35c to fill it and looks again.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a4fc")]
#[unsafe(link_section = ".text.fn_1a4fc")]
pub unsafe extern "C" fn ring_ready(q: u64) -> u64 {
    unsafe {
        if rd32(q + 132) != rd32(q + 136) {
            return 1;
        }
        fn_1a35c(q);
        (rd32(q + 132) != rd32(q + 136)) as u64
    }
}

/// 0x1a578: `()`: 0x1a4fc on the current node's ring.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a578")]
#[unsafe(link_section = ".text.fn_1a578")]
pub unsafe extern "C" fn console_ready() -> u64 {
    unsafe { fn_1a4fc(fn_04010()) }
}

/// 0x1a5f0: `()`: 0x1a2d0 on the current node's ring.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a5f0")]
#[unsafe(link_section = ".text.fn_1a5f0")]
pub unsafe extern "C" fn console_get() -> u64 {
    unsafe { fn_1a2d0(fn_04010()) }
}

/// 0x1a614: `()`: the ELSC console loop: each byte typed (0x1a5f0) is printed, a 3 ends it; between bytes it prints an interrupt note and clears the interrupt word
/// when bit 4 of the doubleword at gp-30872 is set, and prints a pending message (0x1a554), then waits 100,000 (0x5ad88).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a614")]
#[unsafe(link_section = ".text.fn_1a614")]
pub unsafe extern "C" fn elsc_console() -> u64 {
    unsafe {
        let mut line = MaybeUninit::<[u8; 80]>::uninit();
        let l = line.as_mut_ptr() as u64;
        loop {
            if fn_1a578() != 0 {
                let c = fn_1a5f0();
                if c == 3 {
                    return c;
                }
                fn_57844(s1(15592), c);
            }
            if (rd64(g!(-30872)) >> 4) & 1 != 0 {
                fn_57844(s1(15624));
                wr64(g!(-30864), 4);
            }
            let me = fn_04010();
            if fn_1a554(me, l, 80) != 0 {
                fn_57844(s1(15664), l);
            }
            fn_5ad88(100000);
        }
    }
}

/// 0x1a6f8: `(arg, set)`: with `set` reads a command line (0x32560), sends it to the controller (0x541c0) when it starts with "mon" and prints the answer; otherwise
/// the console loop. Without `set` echoes typed bytes until a 3 or the abort check (0x4d61c).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a6f8")]
#[unsafe(link_section = ".text.fn_1a6f8")]
pub unsafe extern "C" fn elsc_command(arg: u64, set: u64) -> u64 {
    unsafe {
        let me = fn_04010();
        if set != 0 {
            let buf = me + 440;
            fn_32560(arg, buf);
            if fn_4791c(buf, s1(15688)) == 0 {
                return fn_1a614();
            }
            let r = fn_541c0(me, 0);
            if r < 0 {
                return err_line(s1(15696), r as u64);
            }
            return fn_57844(s1(15720), me + 536);
        }
        loop {
            let c = fn_1a5f0();
            if c == 3 {
                return 3;
            }
            let a = fn_4d61c(arg + 1208);
            if a != 0 {
                return a;
            }
            fn_1a5c0(c);
            fn_1a59c();
        }
    }
}

/// 0x1a890: `(w, _, pf)`: prints one Hub error spool entry through `pf`: the entry number line, the command fields of `w` (0x1a828 spells a field) and the cache line address.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a890")]
#[unsafe(link_section = ".text.ovf.fn_1a890")]
pub unsafe extern "C" fn spool_entry(w: u64, _idx: u64, pf: u64) -> u64 {
    unsafe {
        let pf: unsafe extern "C" fn(u64, ...) -> u64 = core::mem::transmute(pf);
        pf(g!(-32688) + 9472);
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        fn_1a828(b, (w >> 13) & 0x3ff);
        let kind = if (w << 51) as i64 >= 0 { g!(-32688) + 9548 } else { g!(-32688) + 9544 };
        pf(g!(-32688) + 9488, (w >> 23) & 0xff, kind, b, (w >> 9) & 7, (w >> 6) & 7, (w >> 3) & 7);
        let v = fn_1a7f4(w);
        pf(g!(-32688) + 9552, v, (w >> 31) << 7)
    }
}

/// 0x1a948: `(nasid, cpu, pf)`: dumps a node's error spool through `pf`: the heading with the CPU letter, then each doubleword of the spool aligned down to its size (0x1a890), then the trailer.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a948")]
#[unsafe(link_section = ".text.ovf.fn_1a948")]
pub unsafe extern "C" fn spool_dump(nasid: u64, cpu: u64, pf: u64) -> u64 {
    unsafe {
        let pfn: unsafe extern "C" fn(u64, ...) -> u64 = core::mem::transmute(pf);
        let t0 = g!(-30856);
        let hi = nasid << 32;
        let a7 = t0.wrapping_add(hi);
        let size = if rd64(a7 + 1064) != 0 {
            let s = rd64(a7 + 1064).wrapping_sub(1) as u32;
            sx32(4096u32.wrapping_shl(s & 31))
        } else {
            0
        };
        let s5 = UNCACHED.wrapping_add(hi);
        let end = s5 | (rd64(t0.wrapping_add(hi.wrapping_add(sx32((cpu as u32).wrapping_shl(3)))) + 1048) & M40);
        pfn(g!(-32688) + 9592, nasid, sx32((cpu as u32).wrapping_add(65)));
        let mask = !sx32((size as u32).wrapping_sub(1));
        let start = s5 | (M40 & (end & mask));
        if start < end {
            let mut p = start;
            let mut i = 0u32;
            loop {
                fn_1a890(rd64(p), i as u64, pf);
                p += 8;
                if p >= end {
                    break;
                }
                i += 1;
            }
        }
        pfn(g!(-32688) + 9624)
    }
}

/// 0x1aa54: `(n, set)`: spool command: a CPU selection text from `n` (0x32560, else the default "A"/"B" by the word at gp-30912) and a node number (0x32cbc); dumps the spool for CPU A and B as selected.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1aa54")]
#[unsafe(link_section = ".text.ovf.fn_1aa54")]
pub unsafe extern "C" fn spool_command(n: u64, set: u64) -> u64 {
    unsafe {
        let mut sel = MaybeUninit::<[u8; 32]>::uninit();
        let b = sel.as_mut_ptr() as u64;
        let node;
        if set >= 2 {
            fn_32560(n, b);
            node = fn_32cbc(n);
        } else {
            node = fn_5ac1c();
            let a1 = if rd64(g!(-30912)) == 0 { s1(15586) } else { s1(15584) };
            fn_4cf50(b, a1);
        }
        let pf = g!(-32680);
        let mut v0 = fn_5566c(b, 97);
        if v0 == 0 {
            v0 = fn_5566c(b, 65);
        }
        if v0 != 0 {
            v0 = fn_1a948(sx16(node as u16), 0, pf);
        }
        let mut v0b = fn_5566c(b, 98);
        if v0b == 0 {
            v0b = fn_5566c(b, 66);
        }
        if v0b != 0 {
            return fn_1a948(sx16(node as u16), 1, pf);
        }
        v0b
    }
}

/// 0x1ab30: `(n, set)`: as 0x1aa54 but sends a non-maskable interrupt: prints a line and sets the node's CPU A or B request word (+112, +120 of the table at gp-30856) to -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ab30")]
#[unsafe(link_section = ".text.ovf.fn_1ab30")]
pub unsafe extern "C" fn nmi_command(n: u64, set: u64) -> u64 {
    unsafe {
        let mut sel = MaybeUninit::<[u8; 32]>::uninit();
        let b = sel.as_mut_ptr() as u64;
        if set >= 2 {
            fn_32560(n, b);
        } else {
            fn_4cf50(b, s1(11584));
        }
        let node = fn_32cbc(n);
        let mut v0 = fn_5566c(b, 97);
        if v0 == 0 {
            v0 = fn_5566c(b, 65);
        }
        if v0 != 0 {
            v0 = fn_57844(s1(15520), node);
            wr64(g!(-30856).wrapping_add(node << 32) + 112, u64::MAX);
        }
        v0 = fn_5566c(b, 98);
        if v0 == 0 {
            v0 = fn_5566c(b, 66);
        }
        if v0 != 0 {
            v0 = fn_57844(s1(15552), node);
            wr64(g!(-30856).wrapping_add(node << 32) + 120, u64::MAX);
        }
        v0
    }
}

/// 0x1ac18: `(arg)`: soft reset: parses a node number (0x32cbc), prints it and sets that node's request words (+104 of gp-30848's table to 0, +128 of gp-30856's to 1).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ac18")]
#[unsafe(link_section = ".text.ovf.fn_1ac18")]
pub unsafe extern "C" fn reset_command(arg: u64) -> u64 {
    unsafe {
        let node = fn_32cbc(arg);
        let r = fn_57844(s1(15472), node);
        wr64(g!(-30848).wrapping_add(node << 32) + 104, 0);
        wr64(g!(-30856).wrapping_add(node << 32) + 128, 1);
        r
    }
}

/// 0x1b600: `(p)`: prints the CPU and Hub speeds (the doublewords at +16 and +24 divided by one million), the config register line and has 0x1b444 decode the word at +4.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b600")]
#[unsafe(link_section = ".text.ovf.fn_1b600")]
pub unsafe extern "C" fn print_config(p: u64) -> u64 {
    unsafe {
        let a = rd64(p + 16) / 1_000_000;
        fn_57844(s1(15192), a);
        let b = rd64(p + 24) / 1_000_000;
        fn_57844(s1(15216), b);
        fn_57844(s1(15240), 16, sx32(rd32(p + 4)));
        fn_1b444(rd32(p + 4) as u64, 0)
    }
}

/// 0x1b680: `(arg, flags)`: config command: with bit 0 of `flags` takes a node number from `arg` (0x32cbc), else the local one; prints the config flashed in the PROM, and for another node
/// the values loaded from that node's CPU (reading CP0 config through 0x459ec and 0x1c838).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b680")]
#[unsafe(link_section = ".text.ovf.fn_1b680")]
pub unsafe extern "C" fn config_command(arg: u64, flags: u64) -> u64 {
    unsafe {
        let node = if flags & 1 != 0 { fn_32cbc(arg) } else { fn_5ac1c() };
        let mut buf = MaybeUninit::<[u64; 10]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        fn_549dc(b, g!(-30840).wrapping_add(node << 32), 80);
        fn_57844(s1(15272));
        fn_1b600(b);
        let here = fn_5ac1c();
        if here == node {
            let a1 = rd64(g!(-30912));
            let ch = if a1 == 0 { 65 } else { 66 };
            fn_57844(s1(15320), node, ch);
            let v = fn_0411c(16);
            fn_57844(s1(15240), 16, v);
            fn_1b444(v, 1);
        }
        let n16 = sx16(node as u16);
        let r = fn_459ec(n16, 0, 0);
        if r < 0 {
            return r as u64;
        }
        if fn_1c838(n16, b) < 0 {
            return fn_57844(s1(15424));
        }
        fn_57844(s1(15376));
        fn_1b600(b)
    }
}

/// 0x1b7a4: `(arg, set)`: prints a router NIC: of the node `arg` names (0x32cbc) when `set`, else of node 0, through 0x216f8; failures print the error text of 0x24008.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b7a4")]
#[unsafe(link_section = ".text.ovf.fn_1b7a4")]
pub unsafe extern "C" fn router_nic_command(arg: u64, set: u64) -> u64 {
    unsafe {
        let n = if set != 0 { fn_32cbc(arg) } else { 0 };
        let mut v = MaybeUninit::<u64>::uninit();
        let r = fn_216f8(n, v.as_mut_ptr() as u64);
        if r < 0 {
            let e = fn_24008(r as u64);
            return fn_57844(s1(15160), e);
        }
        fn_57844(s1(7984), v.assume_init())
    }
}

/// 0x1badc: `(arg, set)`: prints a NIC (the `%y` text) read by 0x562cc for the node `arg` names (0x32cbc) when `set`, else the local one; a failure prints "Could not access NIC.".
#[inline(never)]
#[unsafe(export_name = "rb_fn_1badc")]
#[unsafe(link_section = ".text.fn_1badc")]
pub unsafe extern "C" fn nic_command(arg: u64, set: u64) -> u64 {
    unsafe {
        let node = if set != 0 { fn_32cbc(arg) } else { fn_5ac1c() };
        let mut v = MaybeUninit::<u64>::uninit();
        let r = fn_562cc(sx16(node as u16), 1, v.as_mut_ptr() as u64);
        if r < 0 {
            return fn_57844(s1(15136));
        }
        fn_57844(s1(7984), v.assume_init())
    }
}

/// The first half of 0x1be78: erases the flash blocks of each sector `m` selects, by the mode word at ctx+8. Its own piece, for the same reason as 0x190b8's.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1be78_erase")]
#[unsafe(link_section = ".text.ovf.fn_1be78.erase")]
unsafe extern "C" fn erase_blocks(ctx: u64, m: u64) {
    unsafe {
        let mut s2: u64 = 0;
        let mut s3: u64 = 0;
        for i in 0..16u32 {
            if m & (1 << i) != 0 {
                let mode = sx32(rd32(ctx + 8));
                if mode == 0 {
                    fn_0a4ec(ctx, s2, s2);
                } else if mode == 1 {
                    if i < 15 {
                        fn_0a4ec(ctx, s2, s2);
                    } else {
                        for x in [0xf_0000u64, 0xf_8000, 0xf_a000, 0xf_c000] {
                            fn_0a4ec(ctx, x, x);
                        }
                    }
                } else if mode == 2 {
                    if i < 15 {
                        fn_0a4ec(ctx, s3, s2);
                    } else {
                        for (lo, hi) in [(0x7_8000u64, 0xf_0000u64), (0x7_c000, 0xf_8000), (0x7_d000, 0xf_a000), (0x7_e000, 0xf_c000)] {
                            fn_0a4ec(ctx, lo, hi);
                        }
                    }
                }
            }
            s2 = s2.wrapping_add(0x1_0000);
            s3 = s3.wrapping_add(0x8000);
        }
    }
}

/// 0x1be78: `(ctx, mask)`: for each bit of the low 16 of `mask`, by the mode word at ctx+8, erases the flash blocks of that sector (0x0a4ec; mode 1 and 2 differ for the last two
/// sectors), then checks each (0x0a394); the first negative answer is returned, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1be78")]
#[unsafe(link_section = ".text.ovf.fn_1be78")]
pub unsafe extern "C" fn flash_erase_sectors(ctx: u64, mask: u64) -> i64 {
    unsafe {
        fn_0adac(ctx);
        let m = mask & 0xffff;
        if m == 0 {
            return 0;
        }
        erase_blocks(ctx, m);
        for i in 0..16u32 {
            if m & (1 << i) != 0 {
                let r = fn_0a394(ctx, i as u64);
                if r < 0 {
                    return r;
                }
            }
        }
        0
    }
}
