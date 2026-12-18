//! Leaf routines of the uncaptured commands (`single`, `ping`, `diag_scsi`, `diag_enet`) rebuilt in Rust: a signed maximum, a word
//! clear and two fields of the record the monitor's globals point to. Checked against SGI's by the differential harness
//! (scenarios_io6.py, group h). Spec: docs/research/specs/spec-io6prom-h.md.

#![allow(dead_code)]

use crate::hw::{rd32s, rd64, sx, wr32};

const GLOBALS_F: u64 = 0xc000_0000_11f4_5070;

// 0x18ee8: the larger of two signed 64-bit numbers.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18ee8")]
#[unsafe(link_section = ".text.fn_18ee8")]
pub unsafe extern "C" fn max_signed(a: u64, b: u64) -> u64 { if (b as i64) < (a as i64) { a } else { b } }

// 0x49f2c: clears the word its argument points to.
#[inline(never)]
#[unsafe(export_name = "rb_fn_49f2c")]
#[unsafe(link_section = ".text.fn_49f2c")]
pub unsafe extern "C" fn clear_word(p: u64) { unsafe { wr32(p, 0) } }

// 0x66c34 and 0x66c60: words 68 and 64 of the record that a global pointer names.
#[inline(never)]
#[unsafe(export_name = "rb_fn_66c34")]
#[unsafe(link_section = ".text.fn_66c34")]
pub unsafe extern "C" fn record_word_68() -> u64 { unsafe { sx(rd32s(rd64(GLOBALS_F + 24024) + 68)) } }

#[inline(never)]
#[unsafe(export_name = "rb_fn_66c60")]
#[unsafe(link_section = ".text.fn_66c60")]
pub unsafe extern "C" fn record_word_64() -> u64 { unsafe { sx(rd32s(rd64(GLOBALS_F + 24024) + 64)) } }
