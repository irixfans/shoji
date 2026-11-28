//! Leaf routines of slice 6 rebuilt in Rust: a ring-buffer distance and two flag words. Each is checked against SGI's by the differential harness (scenarios_io6.py, group f).
//! Spec: docs/research/specs/spec-io6prom-f.md.

#![allow(dead_code)]

use crate::hw::{rd64, sx, wr32};

const GLOBALS_F: u64 = 0xc000_0000_11f4_5070;

// 0x28378: head minus tail of a 1024-entry ring, wrapped into 0..1023 and kept as a 32-bit number.
#[inline(never)]
#[unsafe(export_name = "rb_fn_28378")]
#[unsafe(link_section = ".text.fn_28378")]
pub unsafe extern "C" fn ring_count(p: u64) -> u64 {
    unsafe {
        let d = rd64(p + 8).wrapping_sub(rd64(p + 16)) as i32;
        sx(if d < 0 { d.wrapping_add(1024) } else { d })
    }
}

// 0x38404 and 0x6f708: clear and set one word of the monitor's globals.
#[inline(never)]
#[unsafe(export_name = "rb_fn_38404")]
#[unsafe(link_section = ".text.fn_38404")]
pub unsafe extern "C" fn clear_flag() { unsafe { wr32(GLOBALS_F + 30096, 0) } }

#[inline(never)]
#[unsafe(export_name = "rb_fn_6f708")]
#[unsafe(link_section = ".text.fn_6f708")]
pub unsafe extern "C" fn set_flag() { unsafe { wr32(GLOBALS_F + 30096, 1) } }
