//! Work package c: flash 0x034ec to 0x06674.

use core::arch::asm;

/// 0x03f74: store `v` in FP register 0.
#[unsafe(export_name = "fn_03f74")]
#[unsafe(link_section = ".text.fn_03f74")]
pub unsafe extern "C" fn set_f0(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f0", v = in(reg) v, options(nomem, nostack)) }
}
