//! Number conversion: digit values, string to number in base 2, 8, 10 or 16
//! with a warning on overflow, and the 64-bit add on word pairs. A pair is
//! two words in memory, high word first.

use crate::libc_string_mem::ram::{console_message, lbu, lw, sw};
use crate::libc_string_mem::{ctype_flags, strcat, CTYPE};

/// Printed when the converted value does not fit (0x81052ce0, 0x81052d00).
const OVERFLOW_32: &[u8] = b"WARNING: conversion overflow\n\0";
const OVERFLOW_64: &[u8] = b"WARNING: conversion overflow\n\0";

/// Value of a hex digit, 0 to 15 (either case), or 999999 for any other character.
pub fn digit_value(c: i32) -> i32 {
    let c = c & 0xff;
    let flags = ctype_flags(c);
    if flags & 4 != 0 {
        return c - 48;
    }
    if flags & 3 == 0 {
        return 999_999;
    }
    let c = if flags & 1 != 0 { CTYPE[(c + 0x102) as usize] as i32 } else { c };
    c - 87
}

/// Where the number ends and what it is. Stores 0 to `out` first, as the
/// stock routine does even for a null string.
fn convert(s: u32, out: Option<u32>) -> (u32, u32) {
    if let Some(o) = out {
        sw(o, 0);
    }
    if s == 0 {
        return (0, 0);
    }
    let mut p = s;
    let mut base: u32 = 10;
    let mut acc: u32 = 0;
    let mut neg = false;
    let mut overflow = 0u32;
    let mut c = lbu(p) as i32;
    if ctype_flags(c) & 8 != 0 {
        loop {
            p += 1;
            c = lbu(p) as i32;
            if ctype_flags(c) & 8 == 0 {
                break;
            }
        }
    }
    while c == b'-' as i32 {
        p += 1;
        neg = !neg;
        c = lbu(p) as i32;
    }
    if c == b'0' as i32 {
        p += 1;
        c = lbu(p) as i32;
        base = 2;
        match c as u8 {
            b'B' | b'b' => {
                p += 1;
                c = lbu(p) as i32;
            }
            b'X' | b'x' => {
                base = 16;
                p += 1;
                c = lbu(p) as i32;
            }
            _ => base = 8,
        }
    }
    let mut d = digit_value(c) as u32;
    if d < base {
        let limit = u32::MAX / base;
        loop {
            p += 1;
            if limit < acc {
                overflow += 1;
            }
            acc = acc.wrapping_mul(base);
            if u32::MAX - d < acc {
                overflow += 1;
            }
            acc = acc.wrapping_add(d);
            d = digit_value(lbu(p) as i32) as u32;
            if d >= base {
                break;
            }
        }
    }
    if overflow != 0 || (acc == 1 << 31 && neg) {
        console_message(OVERFLOW_32);
    }
    if neg {
        acc = acc.wrapping_neg();
    }
    if let Some(o) = out {
        sw(o, acc);
    }
    (acc, p)
}

/// Converts the number at `s` (spaces, signs, then a 0b, 0, or 0x prefix or
/// plain decimal) into `*out` and returns the first character after it.
pub fn strtoul_base(s: *const u8, out: *mut u32) -> *const u8 {
    let (_, end) = convert(s as u32, Some(out as u32));
    end as usize as *const u8
}

/// The stock routine that only calls `strtoul_base`.
pub fn libc_strtol_fn_03e948(s: *const u8, out: *mut u32) -> *const u8 {
    strtoul_base(s, out)
}

/// The converted value alone.
pub fn atoi_hex_or_dec(s: *const u8) -> u32 {
    convert(s as u32, None).0
}

/// `strtoul_base` for a string that is hex with or without its 0x: a copy
/// with the prefix put in front goes through the conversion otherwise.
pub fn libc_strtol_fn_03ec24(s: *const u8, out: *mut u32) -> *const u8 {
    if has_hex_prefix(s as u32) {
        return strtoul_base(s, out);
    }
    let mut buf = crate::libc_string_mem::ram::Scratch::<128>::new();
    let b = buf.addr();
    for (i, ch) in b"0x\0".iter().enumerate() {
        crate::libc_string_mem::ram::sb(b + i as u32, *ch as u32);
    }
    strcat(b as usize as *mut u8, s);
    strtoul_base(b as usize as *const u8, out)
}

fn has_hex_prefix(s: u32) -> bool {
    lbu(s) == b'0' as u32 && (lbu(s + 1) == b'x' as u32 || lbu(s + 1) == b'X' as u32)
}

/// The stock routine that only calls `libc_strtol_fn_03ec24`.
pub fn libc_strtol_fn_03ed54(s: *const u8, out: *mut u32) -> *const u8 {
    libc_strtol_fn_03ec24(s, out)
}

/// 64-bit `strtoul_base`: `out` is a pair.
pub fn strtoull_base(s: *const u8, out: *mut u32) -> *const u8 {
    let (_, end) = convert64(s as u32, out as u32);
    end as usize as *const u8
}

fn convert64(s: u32, out: u32) -> (u64, u32) {
    sw(out + 4, 0);
    sw(out, 0);
    if s == 0 {
        return (0, 0);
    }
    let mut p = s;
    let mut base: u32 = 10;
    let mut acc: u64 = 0;
    let mut neg = false;
    let mut overflow = 0u32;
    let mut c = lbu(p) as i32;
    if ctype_flags(c) & 8 != 0 {
        loop {
            p += 1;
            c = lbu(p) as i32;
            if ctype_flags(c) & 8 == 0 {
                break;
            }
        }
    }
    while c == b'-' as i32 {
        p += 1;
        neg = !neg;
        c = lbu(p) as i32;
    }
    if c == b'0' as i32 {
        p += 1;
        c = lbu(p) as i32;
        base = 2;
        match c as u8 {
            b'B' | b'b' => {
                p += 1;
                c = lbu(p) as i32;
            }
            b'X' | b'x' => {
                base = 16;
                p += 1;
                c = lbu(p) as i32;
            }
            _ => base = 8,
        }
    }
    let mut d = digit_value(c) as u32;
    while d < base {
        if acc > u64::MAX / base as u64 {
            overflow += 1;
        }
        acc = acc.wrapping_mul(base as u64);
        if acc > u64::MAX - d as u64 {
            overflow += 1;
        }
        acc = acc.wrapping_add(d as u64);
        p += 1;
        d = digit_value(lbu(p) as i32) as u32;
    }
    if overflow != 0 || (acc == 1 << 63 && neg) {
        console_message(OVERFLOW_64);
    }
    if neg {
        acc = acc.wrapping_neg();
    }
    sw(out, (acc >> 32) as u32);
    sw(out + 4, acc as u32);
    (acc, p)
}

/// 64-bit `libc_strtol_fn_03ec24`.
pub fn libc_strtol_fn_03ecbc(s: *const u8, out: *mut u32) -> *const u8 {
    if has_hex_prefix(s as u32) {
        return strtoull_base(s, out);
    }
    let mut buf = crate::libc_string_mem::ram::Scratch::<128>::new();
    let b = buf.addr();
    for (i, ch) in b"0x\0".iter().enumerate() {
        crate::libc_string_mem::ram::sb(b + i as u32, *ch as u32);
    }
    strcat(b as usize as *mut u8, s);
    strtoull_base(b as usize as *const u8, out)
}

/// Does nothing: SGI's lock release around console output.
pub fn empty_lock_release() {}

/// Always 1.
pub fn libc_strtol_fn_03e608() -> u32 {
    1
}

/// Always 0.
pub fn libc_strtol_fn_03e610() -> u32 {
    0
}

/// `*out = *a + *b` on pairs; returns 1 when the signed sum overflows. `out`
/// may be `a` or `b`; the words are read and written in the stock order.
pub fn add_64(a: *const u32, b: *const u32, out: *mut u32) -> u32 {
    let (a, b, out) = (a as u32, b as u32, out as u32);
    let a_hi = lw(a);
    let b_hi = lw(b);
    let lo = lw(b + 4).wrapping_add(lw(a + 4));
    sw(out + 4, lo);
    let carry = if lo < lw(a + 4) || lo < lw(b + 4) { 1 } else { 0 };
    let hi = lw(a).wrapping_add(lw(b)).wrapping_add(carry);
    sw(out, hi);
    let (na, nb) = ((a_hi as i32) < 0, (b_hi as i32) < 0);
    if !na && !nb {
        return ((lw(out) as i32) < 0) as u32;
    }
    if na && nb {
        return (hi as i32 >= 0) as u32;
    }
    0
}

/// `*b += v` (sign-extended); returns `add_64`'s overflow flag.
pub fn add_32_to_64(v: u32, b: *mut u32) -> u32 {
    let mut tmp = crate::libc_string_mem::ram::Scratch::<8>::new();
    let t = tmp.addr();
    make_64_from_32(v, t as usize as *mut u32);
    add_64(t as usize as *const u32, b, b)
}

/// `*out` = the pair (v sign-extended): high word first, then low.
pub fn libc_strtol_fn_03e6f0(v: i32, out: *mut u32) {
    sw(out as u32, if v < 0 { u32::MAX } else { 0 });
    sw(out as u32 + 4, v as u32);
}

/// `*out` = the pair (0, v).
pub fn make_64_from_32(v: u32, out: *mut u32) {
    sw(out as u32, 0);
    sw(out as u32 + 4, v);
}

#[cfg(test)]
mod tests {
    use super::*;

    const VECTORS: &str = include_str!("../tests/vectors/libc_strtol.vec");

    fn p(a: u32) -> *const u8 {
        a as usize as *const u8
    }

    /// A pointer into a scratch buffer, as the offset into the stock routine's stack buffer.
    fn stack(r: u32, base: u32) -> u32 {
        if (0x7ff0_0000..0x8000_0000).contains(&r) { base + (r - 0x7ff0_0000) % 144 } else { r }
    }

    fn dispatch(name: &str, a: &[u32]) -> (u32, u32) {
        let r = match name {
            "digit_value" => digit_value(a[0] as i32) as u32,
            "strtoul_base" => strtoul_base(p(a[0]), p(a[1]) as *mut u32) as usize as u32,
            "libc_strtol_fn_03e948" => libc_strtol_fn_03e948(p(a[0]), p(a[1]) as *mut u32) as usize as u32,
            "strtoull_base" => strtoull_base(p(a[0]), p(a[1]) as *mut u32) as usize as u32,
            "atoi_hex_or_dec" => atoi_hex_or_dec(p(a[0])),
            "libc_strtol_fn_03ec24" => stack(libc_strtol_fn_03ec24(p(a[0]), p(a[1]) as *mut u32) as usize as u32, 0x813e_fff0),
            "libc_strtol_fn_03ecbc" => stack(libc_strtol_fn_03ecbc(p(a[0]), p(a[1]) as *mut u32) as usize as u32, 0x813e_ffe0),
            "libc_strtol_fn_03ed54" => libc_strtol_fn_03ed54(p(a[0]), p(a[1]) as *mut u32) as usize as u32,
            "add_64" => add_64(p(a[0]) as *const u32, p(a[1]) as *const u32, p(a[2]) as *mut u32),
            "add_32_to_64" => add_32_to_64(a[0], p(a[1]) as *mut u32),
            "libc_strtol_fn_03e6f0" => {
                libc_strtol_fn_03e6f0(a[0] as i32, p(a[1]) as *mut u32);
                return (0, 0);
            }
            "make_64_from_32" => {
                make_64_from_32(a[0], p(a[1]) as *mut u32);
                return (0, 0);
            }
            "libc_strtol_fn_03e608" => libc_strtol_fn_03e608(),
            "libc_strtol_fn_03e610" => libc_strtol_fn_03e610(),
            other => panic!("{other}"),
        };
        (r, 0)
    }

    #[test]
    fn matches_the_stock_routines() {
        assert!(crate::libc_string_mem::ram::imp::run_vectors(VECTORS, &mut dispatch) > 50);
    }
}
