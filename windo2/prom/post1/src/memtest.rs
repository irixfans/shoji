//! The first-page test and the move of the cache-resident stack into RAM.

use crate::hw::*;
use crate::mem::blink_lamps;
use crate::regs::*;

/// Bytes tested, and bytes of stack moved (one doubleword more than tested,
/// which covers the word the caller saves the stack pointer in).
pub const TEST_BYTES: u32 = 0x1000;
const MOVE_BYTES: u32 = 0x1008;

/// A read of CRIME after each write: the write is known to have reached the
/// bus before the value is read back.
#[inline(always)]
fn flush() {
    let _ = r64(CRIME_ID);
}

/// Test `len` bytes at physical `start` through the uncached alias: walking
/// ones and zeros, a neighbour pattern, then the address fill checked,
/// inverted and checked. A mismatch blinks the lamps forever.
pub fn test(start: u32, len: u32) {
    let base = KSEG1.wrapping_add(start);
    let end = base.wrapping_add(len);
    let mut off = 24u32;
    loop {
        let mut v = 1u64;
        while v != 0 {
            w64(base + off, v);
            flush();
            if r64(base + off) != v { blink_lamps() }
            v <<= 1;
        }
        if off == 0 { break }
        off -= 8;
    }
    let mut off = 24u32;
    loop {
        let mut v = !1u64;
        loop {
            w64(base + off, v);
            flush();
            if r64(base + off) != v { blink_lamps() }
            let t = !v << 1;
            v = !t;
            if t == 0 { break }
        }
        if off == 0 { break }
        off -= 8;
    }
    // Each word and its upper neighbour, the last one wrapping to the first.
    let mut p = WORD_PATTERN;
    let mut a = base;
    let mut b = base + 4;
    loop {
        w32(a, p);
        p = !p;
        w32(b, p);
        let got = r32(a);
        p = !p;
        if got != p { blink_lamps() }
        b += 4;
        a += 4;
        if b == end {
            b = base;
            continue;
        }
        if a == end { break }
    }
    let mut a = base;
    while a != end {
        w64(a, addr_pattern(a));
        a += 8;
    }
    let mut a = base;
    while a != end {
        let got = r64(a);
        if got != addr_pattern(a) { blink_lamps() }
        w64(a, !got);
        a += 8;
    }
    let mut a = base;
    while a != end {
        if r64(a) != !addr_pattern(a) { blink_lamps() }
        a += 8;
    }
}

/// An address above its own complement.
fn addr_pattern(a: u32) -> u64 {
    (u64::from(a) << 32) | u64::from(!a)
}

/// Test the first page, then copy the cache-resident stack into it. The
/// caches are initialised next, which discards the stack's cached copy.
pub fn test_and_save_stack() {
    test(0, TEST_BYTES);
    let mut off = 0;
    while off != MOVE_BYTES {
        w64(KSEG1 | off, r64(KSEG0 | off));
        off += 8;
    }
}
