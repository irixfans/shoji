//! Leaf routines of slice 5 (the command monitor) rebuilt in Rust. Each is checked against SGI's by the differential
//! harness (scenarios_io6.py, group e). Spec: docs/research/specs/spec-io6prom-e.md.

#![allow(dead_code)]

use crate::hw::{rd32s, rd64, rd8};

const GLOBALS_A: u64 = 0xc000_0000_11c9_cd48;

#[inline(never)]
#[unsafe(export_name = "rb_fn_21ed4")]
#[unsafe(link_section = ".text.fn_21ed4")]
pub unsafe extern "C" fn always_zero_21ed4() -> u64 { 0 }

// 0x11308: the last place a character occurs in a string, the end mark included when the character is 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_11308")]
#[unsafe(link_section = ".text.fn_11308")]
pub unsafe extern "C" fn str_last(s: u64, c: u64) -> u64 {
    unsafe {
        let (mut p, mut found) = (s, 0);
        loop {
            let b = rd8(p);
            if c == b as u64 {
                found = p;
            }
            if b == 0 {
                return found;
            }
            p += 1;
        }
    }
}

// 0xba10: the second field of a record that carries the right tag, or the global one for no record.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0ba10")]
#[unsafe(link_section = ".text.fn_0ba10")]
pub unsafe extern "C" fn tagged_field(p: u64) -> u64 {
    unsafe {
        if p == 0 {
            rd64(0xc000_0000_11ec_21c0)
        } else if rd32s(p + 24) == 0x4b45_565e {
            rd64(p + 32)
        } else {
            0
        }
    }
}

// 0x627c4: a table entry for a byte whose two nibbles are 1 to 8 and 1 to 11, else a fixed default.
#[inline(never)]
#[unsafe(export_name = "rb_fn_627c4")]
#[unsafe(link_section = ".text.fn_627c4")]
pub unsafe extern "C" fn nibble_entry(p: u64) -> u64 {
    unsafe {
        let b = rd8(p + 5) as u64;
        let (hi, lo) = (b >> 4, b & 0xf);
        if (1..=8).contains(&hi) && (1..=11).contains(&lo) {
            rd64(GLOBALS_A + 19008 + (hi * 8 + lo) * 8)
        } else {
            0xc000_0000_11c8_5dc0
        }
    }
}
