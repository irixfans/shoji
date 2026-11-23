//! Finding boot segments in the flash.
//!
//! A segment starts on a window-aligned address with a 0x40-byte header:
//! `SHDR` at +8, the segment length at +0xc, the name's length at +0x10 and
//! the name at +0x14. The sixteen header words sum to zero, and the body
//! words from +0x40 to the length rounded up to a word sum to zero too.

use crate::hw::Hw;
use crate::regs;

pub const HEADER_BYTES: u32 = 0x40;
const MAGIC: u32 = u32::from_be_bytes(*b"SHDR");
const OFF_MAGIC: u32 = 8;
const OFF_LENGTH: u32 = 12;
const OFF_NAME_LEN: u32 = 16;
const OFF_NAME: u32 = 20;

/// Where segments may live and how they are spaced.
#[derive(Clone, Copy)]
pub struct Window {
    pub base: u32,
    pub end: u32,
    pub align: u32,
}

pub const FLASH: Window = Window {
    base: regs::FLASH_BASE,
    end: regs::FLASH_END,
    align: 0x100,
};

/// True when `p` holds a well-formed header: aligned, `SHDR`, a word-multiple
/// length, and a zero header sum.
pub fn header_ok(h: &mut impl Hw, w: &Window, p: u32) -> bool {
    if p & (w.align - 1) != 0 {
        return false;
    }
    if h.r32(p + OFF_MAGIC) != MAGIC || h.r32(p + OFF_LENGTH) & 3 != 0 {
        return false;
    }
    let mut sum = 0u32;
    for i in 0..16 {
        sum = sum.wrapping_add(h.r32(p + 4 * i));
    }
    sum == 0
}

/// True when the body words sum to zero. A length under the header size is
/// refused: SGI's loop would read until the address wrapped.
pub fn body_ok(h: &mut impl Hw, seg: u32) -> bool {
    let len = h.r32(seg + OFF_LENGTH);
    let end = seg.wrapping_add(len).wrapping_add(3) & !3;
    let mut p = seg + HEADER_BYTES;
    if end < p {
        return false;
    }
    let mut sum = 0u32;
    while p != end {
        sum = sum.wrapping_add(h.r32(p));
        p += 4;
    }
    sum == 0
}

/// The segment after `cur` (the first one when `cur` is 0): the next valid
/// header at or after the end of `cur`, scanning in window steps. A header
/// with an empty name, or running off the window, ends the list.
pub fn next_segment(h: &mut impl Hw, w: &Window, cur: u32) -> u32 {
    let mut p = if cur == 0 {
        w.base
    } else if header_ok(h, w, cur) {
        let len = h.r32(cur + OFF_LENGTH);
        (cur.wrapping_add(len).wrapping_add(w.align - 1)) & !(w.align - 1)
    } else {
        cur + w.align
    };
    loop {
        if p >= w.end {
            return 0;
        }
        if header_ok(h, w, p) {
            return if h.r8(p + OFF_NAME_LEN) != 0 { p } else { 0 };
        }
        p += w.align;
    }
}

/// The first segment after `after` whose name is `name`, or 0.
pub fn find_segment(h: &mut impl Hw, w: &Window, name: &[u8], after: u32) -> u32 {
    let mut s = next_segment(h, w, after);
    while s != 0 {
        if h.r8(s + OFF_NAME_LEN) as usize == name.len() && name_matches(h, s, name) {
            return s;
        }
        s = next_segment(h, w, s);
    }
    0
}

fn name_matches(h: &mut impl Hw, seg: u32, name: &[u8]) -> bool {
    name.iter()
        .enumerate()
        .all(|(i, &c)| h.r8(seg + OFF_NAME + i as u32) == c)
}

/// The first segment called `name` whose body sum is good, or 0.
pub fn find_checked(h: &mut impl Hw, w: &Window, name: &[u8]) -> u32 {
    let mut s = find_segment(h, w, name, 0);
    while s != 0 {
        if body_ok(h, s) {
            return s;
        }
        s = find_segment(h, w, name, s);
    }
    0
}
