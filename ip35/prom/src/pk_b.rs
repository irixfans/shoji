//! Work package b: leaf routines the first slice runs, small enough to read whole.
//!
//! Floating-point and coprocessor-0 register accessors (the PROM keeps state in `$f0`, `$f3` and `$f4`, and `$22`
//! of coprocessor 0 as scratch that no other code touches), the counted delay loop, and five memory and register
//! helpers. Specified in docs/research/specs/spec-ip35prom-b.md.

use core::arch::naked_asm;

use crate::hw::{rd32, rd64, wr32, wr64};

/// `$f3 = value`.
#[unsafe(export_name = "rb_fn_03a2c")]
#[unsafe(link_section = ".text.fn_03a2c")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_f3(_value: u64) {
    naked_asm!(".set noreorder", "dmtc1 $a0, $f3", "jr $ra", "nop")
}

/// Returns `$f3`.
#[unsafe(export_name = "rb_fn_03a38")]
#[unsafe(link_section = ".text.fn_03a38")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_f3() -> u64 {
    naked_asm!(".set noreorder", "dmfc1 $v0, $f3", "jr $ra", "nop")
}

/// Returns bit 16 of `$f0`.
#[unsafe(export_name = "rb_fn_03a70")]
#[unsafe(link_section = ".text.fn_03a70")]
#[unsafe(naked)]
pub unsafe extern "C" fn f0_bit16() -> u64 {
    naked_asm!(".set noreorder", "dmfc1 $v0, $f0", "dsrl $v0, $v0, 16", "jr $ra", "andi $v0, $v0, 1")
}

/// `$f4 = value`.
#[unsafe(export_name = "rb_fn_03a80")]
#[unsafe(link_section = ".text.fn_03a80")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_f4(_value: u64) {
    naked_asm!(".set noreorder", "dmtc1 $a0, $f4", "jr $ra", "nop")
}

/// Counts `a0` down to zero in SGI's two instructions: the loop's length is what the waits built on it measure.
#[unsafe(export_name = "rb_fn_040e0")]
#[unsafe(link_section = ".text.fn_040e0")]
#[unsafe(naked)]
pub unsafe extern "C" fn count_down(_count: u64) {
    naked_asm!(".set noreorder", "1:", "bnez $a0, 1b", "daddiu $a0, $a0, -1", "jr $ra", "nop")
}

/// Coprocessor 0 register 17 (LLAddr) = value.
#[unsafe(export_name = "rb_fn_6b890")]
#[unsafe(link_section = ".text.fn_6b890")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_lladdr(_value: u64) {
    naked_asm!(".set noreorder", "dmtc0 $a0, $17", "jr $ra", "nop")
}

/// This processor slice's number, the processor interface's CPU_NUM register (`+0x1000020` of the node window).
/// SGI's instructions: Rust's address building is a word longer than the function.
#[unsafe(export_name = "rb_fn_6b530")]
#[unsafe(link_section = ".text.fn_6b530")]
#[unsafe(naked)]
pub unsafe extern "C" fn cpu_number() -> u64 {
    naked_asm!(
        "# leasm: outline",
        ".set noreorder",
        ".set noat",
        "lui $at, 0x9200",
        "dsll $at, $at, 16",
        "ori $at, $at, 0x100",
        "dsll $at, $at, 16",
        "ori $at, $at, 0x20",
        "jr $ra",
        "ld $v0, 0($at)",
    )
}

/// Clears the local block's scratch register 3 (`+0x1608018`).
#[unsafe(export_name = "rb_fn_066dc")]
#[unsafe(link_section = ".text.fn_066dc")]
#[inline(never)]
pub unsafe extern "C" fn clear_scratch3() {
    unsafe { crate::hw::wr64_in(0x9200_0000_0160_8018, 0) }
}

/// Copies the two doublewords at `node + 0x400220` into the record at `rec + 184`.
#[unsafe(export_name = "rb_fn_0b4d8")]
#[unsafe(link_section = ".text.fn_0b4d8")]
#[unsafe(naked)]
pub unsafe extern "C" fn copy_pair(_node: u64, _rec: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0x40",
        "daddu $at, $a0, $at",
        "ld $v0, 544($at)",
        "sd $v0, 184($a1)",
        "ld $at, 552($at)",
        "jr $ra",
        "sd $at, 192($a1)",
    )
}

/// Clears bit 1 of the word at `rec + 732`.
#[unsafe(export_name = "rb_fn_0fa38")]
#[unsafe(link_section = ".text.fn_0fa38")]
#[inline(never)]
pub unsafe extern "C" fn clear_flag(rec: u64) {
    unsafe { wr32(rec + 732, rd32(rec + 732) & !2) }
}

/// Stores `value` at `*table + index * 4`.
#[unsafe(export_name = "rb_fn_128f4")]
#[unsafe(link_section = ".text.fn_128f4")]
#[inline(never)]
pub unsafe extern "C" fn table_store(table: u64, index: u64, value: u64) {
    unsafe { wr64(rd64(table) + index * 4, value) }
}
