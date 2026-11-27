//! Work package al: the decompressor's helpers and the program loader of slice 6 (flash 0x29ef4, 0x2a0f4, 0x2a144, 0x2a614, 0x2a674, 0x2a718, 0x39508, 0x3952c, 0x3a5ac, 0x3a60c). Spec: docs/research/specs/spec-ip27prom-al.md.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64};

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// A base plus an offset formed where it is used, so the compiler keeps no register for it across a call.
macro_rules! at {
    ($base:expr, $off:expr) => {{
        let r: u64;
        unsafe { asm!("daddiu {r}, {b}, {o}", r = out(reg) r, b = in(reg) $base, o = const $off, options(nostack, preserves_flags)) };
        r
    }};
}

unsafe extern "C" {
    fn fn_569cc(fmt: u64, ...) -> u64;
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_581b4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_58b60(nasid: u64, name: u64, buf: u64, default: u64, flags: u64) -> i64;
    fn fn_55590(s: u64) -> u64;
    fn fn_55030(nasid: u64, name: u64, flags: u64) -> u64;
    fn fn_50320(rec: u64, kind: u64) -> u64;
    fn fn_045f8(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64);
    fn fn_549dc(dst: u64, src: u64, len: u64) -> u64;
    fn fn_29f70(out: u64) -> i64;
    fn fn_29ef4();
    fn fn_2a144(buf: u64, len: u64) -> u64;
    fn fn_2a220(a0: u64, a1: u64, a2: u64, a3: u64) -> i64;
    fn fn_2a1a8(code: u64) -> u64;
    fn fn_2a840(buf: u64, len: u64) -> u64;
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

/// 0x29ef4: the decompressor's output flush: runs the checksum (0x2a144) over the bytes held, hands each to the callback the PROM keeps at +28760,
/// adds their number to the total at +28768 and empties the buffer. Nothing when it holds none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_29ef4")]
#[unsafe(link_section = ".text.ovf.fn_29ef4")]
pub unsafe extern "C" fn flush_output() {
    unsafe {
        let d = g!(-32504);
        let mut n = lw(d + 28728);
        if n == 0 {
            return;
        }
        fn_2a144(rd64(d + 28720), n as u64);
        n = lw(d + 28728);
        if n != 0 {
            let mut i = 0u64;
            loop {
                let cb: unsafe extern "C" fn(u64) = core::mem::transmute(rd64(d + 28760));
                cb(rd8(rd64(d + 28720) + i) as u64);
                n = lw(d + 28728);
                i = (i as i32).wrapping_add(1) as i64 as u64;
                if i >= n as u64 {
                    break;
                }
            }
        }
        let total = lw(d + 28768).wrapping_add(n);
        wr32(d + 28728, 0);
        wr32(d + 28768, total as u32);
    }
}

/// 0x2a0f4: the decompression loop: clears the counters at +28772, +28776 and +28728 and runs 0x29f70 until it answers non-zero (that answer is the
/// result) or leaves a non-zero word in its out parameter, then flushes (0x29ef4) and gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a0f4")]
#[unsafe(link_section = ".text.ovf.fn_2a0f4")]
pub unsafe extern "C" fn decompress_loop() -> i64 {
    unsafe {
        let mut word = 0u64;
        let d = g!(-32504);
        wr32(d + 28772, 0);
        wr32(d + 28776, 0);
        wr32(d + 28728, 0);
        loop {
            let r = fn_29f70(&mut word as *mut u64 as u64);
            if r != 0 {
                return r;
            }
            if core::ptr::read_volatile(&word as *const u64 as *const u32) != 0 {
                fn_29ef4();
                return 0;
            }
        }
    }
}

/// 0x2a144: `(buf, len)`: the CRC-32 (reflected, the table at gp-32536 plus 0x50000 plus 28776) of `len` bytes folded into the running value at
/// +30176 of the PROM's data (gp-32496). A null `buf` resets it to all ones. Gives its complement.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a144")]
#[unsafe(link_section = ".text.ovf.fn_2a144")]
pub unsafe extern "C" fn crc_update(buf: u64, len: u64) -> u64 {
    unsafe {
        let state = g!(-32496) + 30176;
        let mut crc: u64 = u64::MAX;
        if buf != 0 {
            crc = lw(state) as u64;
            let (mut p, mut n) = (buf, len as i64);
            if n != 0 {
                let table = g!(-32536) + 0x50000 + 28776;
                loop {
                    let idx = (rd8(p) as u64 ^ crc) & 0xff;
                    let e = lw(table + (idx << 2)) as u64;
                    n = (n as i32).wrapping_sub(1) as i64;
                    p += 1;
                    crc = e ^ (((crc as u32) >> 8) as u64);
                    if n == 0 {
                        break;
                    }
                }
            }
        }
        wr32(state, crc as u32);
        !crc
    }
}

/// 0x2a614: `(nasid)`: the number the node's variable `XboxNasid` (the name at gp-32552 plus 27888) holds, as a signed halfword; its default is "-1".
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a614")]
#[unsafe(link_section = ".text.ovf.fn_2a614")]
pub unsafe extern "C" fn node_number(nasid: u64) -> i64 {
    unsafe {
        let mut text = MaybeUninit::<[u64; 2]>::uninit();
        asm!("/* {0} */", in(reg) text.as_mut_ptr(), options(nostack));
        let buf = text.as_mut_ptr() as u64;
        fn_581b4(buf, g!(-32544) + 368, u64::MAX);
        fn_58b60(nasid, g!(-32552) + 27888, at!(buf, 8), buf, 0);
        fn_55590(at!(buf, 8)) as i16 as i64
    }
}

/// 0x2a674: `(rec, idx, addr, a3, a4)`: a segment of the program being loaded. With `addr` zero it is taken from the record's entry `idx` (doublewords at
/// +160, +168 and +176 of its 128 bytes) and must lie in the range its +168 and +176 give, or a line is printed and the answer is -1. Prints a line and
/// calls 0x45f8 on the address with `a3` and `a4`. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a674")]
#[unsafe(link_section = ".text.ovf.fn_2a674")]
pub unsafe extern "C" fn place_segment(rec: u64, idx: u64, addr: u64, a3: u64, a4: u64) -> i64 {
    unsafe {
        let mut keep = [a3, a4];
        let k = &mut keep as *mut [u64; 2] as *mut u64;
        core::ptr::write_volatile(k, a3);
        core::ptr::write_volatile(k.add(1), a4);
        let mut s0 = addr;
        if s0 == 0 {
            let e = rec + (idx << 7);
            let lo = rd64(e + 168);
            s0 = rd64(e + 160);
            if s0 < lo || s0 >= rd64(e + 176).wrapping_add(lo) {
                fn_57844(g!(-32544) + 32216);
                return -1;
            }
        }
        fn_569cc(g!(-32544) + 32256, s0);
        fn_045f8(s0, core::ptr::read_volatile(k), 0, 6, core::ptr::read_volatile(k.add(1)));
        0
    }
}

/// 0x2a718: `(rec, idx, src, dst, a4, a5)`: loads the entry `idx` of the program record. `src` and `dst` default to the entry's +152 plus `rec` and +168.
/// The kind in its +144 (low three bits) is 0, a copy of the +176 bytes rounded up to eight (0x549dc), or 3, a decompression (0x2a220) with the output
/// cursor, count and input pointer of the PROM's data set first; another kind prints a line naming it and gives -1. The checksum of the result (0x2a840 over +176 bytes)
/// must equal the entry's +192, or lines are printed and the answer is -1. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a718")]
#[unsafe(link_section = ".text.ovf.fn_2a718")]
pub unsafe extern "C" fn load_entry(rec: u64, idx: u64, src: u64, dst: u64, a4: u64, a5: u64) -> i64 {
    unsafe {
        let e = rec + (idx << 7);
        let src = if src == 0 { rd64(e + 152).wrapping_add(rec) } else { src };
        let dst = if dst == 0 { rd64(e + 168) } else { dst };
        let kind = rd64(e + 144) & 7;
        match kind {
            0 => {
                fn_549dc(dst, src, (rd64(e + 176) + 7) & !7);
            }
            3 => {
                let d = g!(-32504);
                wr64(d + 28712, dst);
                wr32(d + 28704, 0);
                wr64(d + 28688, src);
                let r = fn_2a220(g!(-32488), g!(-32480), a4, a5 as i32 as i64 as u64);
                if r < 0 {
                    let msg = fn_2a1a8(r as u64);
                    fn_57844(g!(-32544) + 32072, msg);
                    return -1;
                }
            }
            _ => {
                fn_57844(g!(-32544) + 32096, kind);
                return -1;
            }
        }
        let sum = fn_2a840(dst, rd64(e + 176));
        if rd64(e + 192) != sum {
            fn_57844(g!(-32544) + 32136);
            fn_57844(g!(-32544) + 32184, rd64(e + 192), sum);
            return -1;
        }
        0
    }
}

/// 0x39508: `(nasid)`: 0x55030 on the node with the variable named at gp-31200 plus 27888 (the same name 0x2a614 reads).
#[inline(never)]
#[unsafe(export_name = "rb_fn_39508")]
#[unsafe(link_section = ".text.fn_39508")]
pub unsafe extern "C" fn clear_node_variable(nasid: u64) -> u64 {
    unsafe { fn_55030(nasid, g!(-31200) + 27888, 0) }
}

/// 0x3952c: `(rec)`: -1 for a null record or when 0x50320 finds no board for it (kind 2). Otherwise byte +24 of that board, or the halfword at +32 of `rec`
/// when bit 0 of the board's byte +2 is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3952c")]
#[unsafe(link_section = ".text.fn_3952c")]
pub unsafe extern "C" fn board_unit(rec: u64) -> i64 {
    unsafe {
        if rec == 0 {
            return -1;
        }
        let h = rd16(rec + 32) as i16 as i64;
        let b = fn_50320(rec, 2);
        if b == 0 {
            return -1;
        }
        if rd8(b + 2) & 1 == 0 { rd8(b + 24) as i64 } else { h }
    }
}

/// 0x3a5ac: `(rec, v)`: stores `v` as a halfword at +32 and, for each of the record's `rd8(rec + 23)` words (from +36), at +34 of the address in the node's range
/// the word forms (as in 0x3bb8c).
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a5ac")]
#[unsafe(link_section = ".text.ovf.fn_3a5ac")]
pub unsafe extern "C" fn set_unit_halfwords(rec: u64, v: u64) {
    unsafe {
        let mut n = rd8(rec + 23) as i64;
        wr16(rec + 32, v as u16);
        if n <= 0 {
            return;
        }
        let node = ((rec >> 32) & 0xff) << 32;
        let mut i = 0i64;
        let mut p = rec;
        loop {
            let a = (((rd32(p + 36) as i32 as i64 as u64).wrapping_add(node)) & 0xff_ffff_ffff) | 0x9600_0000_0000_0000;
            wr16(a + 34, v as u16);
            n = rd8(rec + 23) as i64;
            i += 1;
            p += 4;
            if i >= n {
                return;
            }
        }
    }
}

/// 0x3a60c: `(rec, v)`: stores `v` as a halfword at +32 and puts it in bits 63:32 of each of the three doublewords at +16, +8 and +0, keeping their low
/// bits under the mask at gp-30304.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a60c")]
#[unsafe(link_section = ".text.fn_3a60c")]
pub unsafe extern "C" fn set_halfword_fields(rec: u64, v: u64) {
    unsafe {
        wr16(rec + 32, v as u16);
        let w16 = rd64(rec + 16);
        let mask = g!(-30304);
        let w8 = rd64(rec + 8);
        let w0 = rd64(rec);
        let hi = v << 32;
        wr64(rec + 16, hi | (mask & w16));
        wr64(rec + 8, hi | (mask & w8));
        wr64(rec, hi | (mask & w0));
    }
}
