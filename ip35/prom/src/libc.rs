//! The libc subsystem (see subsystems.tsv): the formatted print of one value, the hex digits of a byte and the string
//! appenders built on them. Scenarios: tools/ip27prom-diff/scenarios_ip35_libc_r9.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd32, rd64, rd8, wr64, wr8};

macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

unsafe extern "C" {
    fn fn_29ec4(out: u64, byte: u64);
    fn fn_675a0(s: u64) -> u64;
    fn fn_675f4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
}

/// The byte at `a`, fetched as the aligned word that holds it and shifted down, as SGI's code reads its stack tables.
#[inline(always)]
unsafe fn byte_in_word(a: u64) -> u8 {
    unsafe {
        let mut shift = (a & 3) * 8;
        // Opaque, so the compiler keeps the mask SGI's code computes instead of folding it into the shift.
        asm!("/* {0} */", inout(reg) shift, options(nomem, nostack, preserves_flags));
        ((rd32(a & !3) << (shift as u32)) >> 24) as u8
    }
}

/// 0x218dc: Formats `value` with the format `fmt` into a 200-byte buffer on the stack, then prints the buffer through a
/// fixed format string.
#[unsafe(export_name = "rb_fn_218dc")]
#[unsafe(link_section = ".text.fn_218dc")]
#[inline(never)]
pub unsafe extern "C" fn print_formatted_value(fmt: u64, value: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 200]>::uninit();
        fn_675f4(buf.as_mut_ptr() as u64, fmt, value);
        // The buffer is at sp+0; rebuilt from sp, since a kept pointer would need a saved register and a larger frame.
        let again: u64;
        asm!("daddiu {o}, $sp, 0", o = out(reg) again, options(pure, nomem, nostack));
        fn_680cc(g!(-31608) + 21704, again);
    }
}

/// 0x29ec4: The two lower-case hex digits of `byte`, high digit first, stored at `out` with no terminator. The digits
/// come from a 17-byte table in flash that the routine copies to its frame first.
#[unsafe(export_name = "rb_fn_29ec4")]
#[unsafe(link_section = ".text.fn_29ec4")]
#[inline(never)]
pub unsafe extern "C" fn hex_byte(out: u64, byte: u64) {
    unsafe {
        let t = g!(-31488) + 21696;
        let mut digits = MaybeUninit::<[u64; 4]>::uninit();
        let d = digits.as_mut_ptr() as u64;
        wr64(d, rd64(t));
        wr64(d + 8, rd64(t + 8));
        wr8(d + 16, rd8(t + 16));
        wr8(out, byte_in_word(d + ((byte >> 4) & 0xf)));
        wr8(out + 1, byte_in_word(d + (byte & 0xf)));
    }
}

/// 0x2a5bc: Appends the hex of the `n` bytes at `src` to the string at `dst`, then terminates it.
#[unsafe(export_name = "rb_fn_2a5bc")]
#[unsafe(link_section = ".text.fn_2a5bc")]
#[inline(never)]
pub unsafe extern "C" fn append_hex(dst: u64, src: u64, n: i64) {
    unsafe {
        let mut w = dst.wrapping_add(fn_675a0(dst));
        let end = w.wrapping_add((n as i32).wrapping_add(n as i32) as i64 as u64);
        if n > 0 {
            let mut s = src;
            loop {
                fn_29ec4(w, rd8(s) as u64);
                w = w.wrapping_add(2);
                s = s.wrapping_add(1);
                if w == end {
                    break;
                }
            }
        }
        wr8(end, 0);
    }
}

/// 0x2a63c: Appends `n` bytes of text from `src` to the string at `dst`. ':' and ';' become '?' and 0xff a space, in the
/// source too. Visible characters are copied, control and high bytes become '.', spaces are dropped, and a lone ' ' is
/// written when nothing was appended.
#[unsafe(export_name = "rb_fn_2a63c")]
#[unsafe(link_section = ".text.fn_2a63c")]
#[inline(never)]
pub unsafe extern "C" fn append_text(dst: u64, src: u64, n: i64) {
    unsafe {
        let start = dst.wrapping_add(fn_675a0(dst));
        let mut w = start;
        if n > 0 {
            let end = src.wrapping_add(n as u64);
            let mut p = src;
            loop {
                let mut c = rd8(p) as u64;
                if c == b':' as u64 || c == b';' as u64 {
                    wr8(p, b'?');
                    c = b'?' as u64;
                } else if c == 0xff {
                    wr8(p, b' ');
                    c = b' ' as u64;
                }
                p = p.wrapping_add(1);
                if c != b' ' as u64 {
                    wr8(w, if c.wrapping_sub(33) < 95 { c as u8 } else { b'.' });
                    w = w.wrapping_add(1);
                }
                if p == end {
                    break;
                }
            }
        }
        if w == start {
            wr8(w, b' ');
            w = w.wrapping_add(1);
        }
        wr8(w, 0);
    }
}
