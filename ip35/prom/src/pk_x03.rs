//! Work package x03: 20 one-register readers at `0x3bec`-`0x3cd8`: floating-point registers 18 to 24 and coprocessor 0 registers 1 to 12 and 14.
//! Specified in docs/research/specs/spec-ip35prom-x03.md.

use core::arch::naked_asm;

use crate::dmfc1;

/// Returns `$f18`.
#[unsafe(export_name = "rb_fn_03bec")]
#[unsafe(link_section = ".text.fn_03bec")]
#[inline(never)]
pub extern "C" fn get_f18() -> u64 {
    dmfc1!("18")
}

/// Returns `$f19`.
#[unsafe(export_name = "rb_fn_03bf8")]
#[unsafe(link_section = ".text.fn_03bf8")]
#[inline(never)]
pub extern "C" fn get_f19() -> u64 {
    dmfc1!("19")
}

/// Returns `$f20`.
#[unsafe(export_name = "rb_fn_03c04")]
#[unsafe(link_section = ".text.fn_03c04")]
#[inline(never)]
pub extern "C" fn get_f20() -> u64 {
    dmfc1!("20")
}

/// Returns `$f21`.
#[unsafe(export_name = "rb_fn_03c10")]
#[unsafe(link_section = ".text.fn_03c10")]
#[inline(never)]
pub extern "C" fn get_f21() -> u64 {
    dmfc1!("21")
}

/// Returns `$f22`.
#[unsafe(export_name = "rb_fn_03c1c")]
#[unsafe(link_section = ".text.fn_03c1c")]
#[inline(never)]
pub extern "C" fn get_f22() -> u64 {
    dmfc1!("22")
}

/// Returns `$f23`.
#[unsafe(export_name = "rb_fn_03c28")]
#[unsafe(link_section = ".text.fn_03c28")]
#[inline(never)]
pub extern "C" fn get_f23() -> u64 {
    dmfc1!("23")
}

/// Returns `$f24`.
#[unsafe(export_name = "rb_fn_03c34")]
#[unsafe(link_section = ".text.fn_03c34")]
#[inline(never)]
pub extern "C" fn get_f24() -> u64 {
    dmfc1!("24")
}

/// Returns coprocessor 0 register 1; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03c70")]
#[unsafe(link_section = ".text.fn_03c70")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_1() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $1")
}

/// Returns coprocessor 0 register 2; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03c78")]
#[unsafe(link_section = ".text.fn_03c78")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_2() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $2")
}

/// Returns coprocessor 0 register 3; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03c80")]
#[unsafe(link_section = ".text.fn_03c80")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_3() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $3")
}

/// Returns coprocessor 0 register 4; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03c88")]
#[unsafe(link_section = ".text.fn_03c88")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_4() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $4")
}

/// Returns coprocessor 0 register 5; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03c90")]
#[unsafe(link_section = ".text.fn_03c90")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_5() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $5")
}

/// Returns coprocessor 0 register 6; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03c98")]
#[unsafe(link_section = ".text.fn_03c98")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_6() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $6")
}

/// Returns coprocessor 0 register 7; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03ca0")]
#[unsafe(link_section = ".text.fn_03ca0")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_7() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $7")
}

/// Returns coprocessor 0 register 8; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03ca8")]
#[unsafe(link_section = ".text.fn_03ca8")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_8() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $8")
}

/// Returns coprocessor 0 register 9; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03cb0")]
#[unsafe(link_section = ".text.fn_03cb0")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_9() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $9")
}

/// Returns coprocessor 0 register 10; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03cb8")]
#[unsafe(link_section = ".text.fn_03cb8")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_10() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $10")
}

/// Returns coprocessor 0 register 11; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03cc0")]
#[unsafe(link_section = ".text.fn_03cc0")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_11() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $11")
}

/// Returns coprocessor 0 register 12; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03cc8")]
#[unsafe(link_section = ".text.fn_03cc8")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_12() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $12")
}

/// Returns coprocessor 0 register 14; the read is in the return's delay slot because the routine has eight bytes.
#[unsafe(export_name = "rb_fn_03cd8")]
#[unsafe(link_section = ".text.fn_03cd8")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_cp0_14() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $14")
}
