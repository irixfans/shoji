//! Work package u: 23 small routines at the start of the flash code (0x39a8 to 0x3b4c; `0x3ad4` is in package n): Euclid's greatest common divisor, accessors of the
//! PRId and FIR registers, the floating-point registers the PROM keeps state in, `$sp`, `$gp` and `$ra`, all SGI's instructions in `naked_asm`.
//! Specified in docs/research/specs/spec-ip35prom-u.md.

use core::arch::naked_asm;

/// Greatest common divisor by Euclid's algorithm, in SGI's instructions: a zero argument returns the other.
/// The order test is signed, so an argument with bit 63 set can loop for ever; SGI's callers pass small values.
#[unsafe(export_name = "rb_fn_039a8")]
#[unsafe(link_section = ".text.fn_039a8")]
#[unsafe(naked)]
pub unsafe extern "C" fn gcd(_a: u64, _b: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "1:",
        "bnez $a0, 2f",
        "nop",
        "jr $ra",
        "move $v0, $a1",
        "2:",
        "bnez $a1, 3f",
        "nop",
        "jr $ra",
        "move $v0, $a0",
        "3:",
        "slt $at, $a0, $a1",
        "beqz $at, 4f",
        "nop",
        "ddivu $zero, $a1, $a0",
        "mfhi $a1",
        "b 1b",
        "nop",
        "4:",
        "ddivu $zero, $a0, $a1",
        "move $a0, $a1",
        "mfhi $a1",
        "b 1b",
        "nop",
    )
}

/// Returns coprocessor 0 register 15 (PRId).
#[unsafe(export_name = "rb_fn_039f8")]
#[unsafe(link_section = ".text.fn_039f8")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_prid() -> u64 {
    naked_asm!(
        ".set noreorder",
        "mfc0 $v0, $15, 0",
        "jr $ra",
        "nop",
    )
}

/// Returns floating-point control register 0 (FIR); the nop is SGI's, not a delay slot.
#[unsafe(export_name = "rb_fn_03a04")]
#[unsafe(link_section = ".text.fn_03a04")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_fir() -> u64 {
    naked_asm!(
        ".set noreorder",
        "cfc1 $v0, $0",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// `$f0 = value`.
#[unsafe(export_name = "rb_fn_03a14")]
#[unsafe(link_section = ".text.fn_03a14")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_f0(_value: u64) {
    naked_asm!(
        ".set noreorder",
        "dmtc1 $a0, $f0",
        "jr $ra",
        "nop",
    )
}

/// Returns `$f0`.
#[unsafe(export_name = "rb_fn_03a20")]
#[unsafe(link_section = ".text.fn_03a20")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_f0() -> u64 {
    naked_asm!(
        ".set noreorder",
        "dmfc1 $v0, $f0",
        "jr $ra",
        "nop",
    )
}

/// Sets bit 16 of `$f0` when `flag` is non-zero, clears it otherwise, and returns the new `$f0` (left in `v0`, SGI's instructions).
#[unsafe(export_name = "rb_fn_03a44")]
#[unsafe(link_section = ".text.fn_03a44")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_f0_bit16(_flag: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dmfc1 $v0, $f0",
        "lui $at, 0xfffe",
        "ori $at, $at, 0xffff",
        "and $v0, $v0, $at",
        "beqz $a0, 1f",
        "nop",
        "lui $at, 1",
        "or $v0, $v0, $at",
        "1:",
        "dmtc1 $v0, $f0",
        "jr $ra",
        "nop",
    )
}

/// Returns `$f4`.
#[unsafe(export_name = "rb_fn_03a8c")]
#[unsafe(link_section = ".text.fn_03a8c")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_f4() -> u64 {
    naked_asm!(
        ".set noreorder",
        "dmfc1 $v0, $f4",
        "jr $ra",
        "nop",
    )
}

/// Returns 9600 (0x2580).
#[unsafe(export_name = "rb_fn_03a98")]
#[unsafe(link_section = ".text.fn_03a98")]
#[unsafe(naked)]
pub unsafe extern "C" fn baud_9600() -> u64 {
    naked_asm!(
        ".set noreorder",
        "addiu $v0, $zero, 0x2580",
        "jr $ra",
        "nop",
    )
}

/// `$f4 = value`, a second copy of 0x3a80.
#[unsafe(export_name = "rb_fn_03aa4")]
#[unsafe(link_section = ".text.fn_03aa4")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_f4_b(_value: u64) {
    naked_asm!(
        ".set noreorder",
        "dmtc1 $a0, $f4",
        "jr $ra",
        "nop",
    )
}

/// Returns `$f4`, a second copy of 0x3a8c.
#[unsafe(export_name = "rb_fn_03ab0")]
#[unsafe(link_section = ".text.fn_03ab0")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_f4_b() -> u64 {
    naked_asm!(
        ".set noreorder",
        "dmfc1 $v0, $f4",
        "jr $ra",
        "nop",
    )
}

/// Returns 9600, a second copy of 0x3a98.
#[unsafe(export_name = "rb_fn_03abc")]
#[unsafe(link_section = ".text.fn_03abc")]
#[unsafe(naked)]
pub unsafe extern "C" fn baud_9600_b() -> u64 {
    naked_asm!(
        ".set noreorder",
        "addiu $v0, $zero, 0x2580",
        "jr $ra",
        "nop",
    )
}

/// `$f5 = value`.
#[unsafe(export_name = "rb_fn_03ac8")]
#[unsafe(link_section = ".text.fn_03ac8")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_f5(_value: u64) {
    naked_asm!(
        ".set noreorder",
        "dmtc1 $a0, $f5",
        "jr $ra",
        "nop",
    )
}

/// Returns `$f6`.
#[unsafe(export_name = "rb_fn_03ae0")]
#[unsafe(link_section = ".text.fn_03ae0")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_f6() -> u64 {
    naked_asm!(
        ".set noreorder",
        "dmfc1 $v0, $f6",
        "jr $ra",
        "nop",
    )
}

/// `$f6 = value`.
#[unsafe(export_name = "rb_fn_03aec")]
#[unsafe(link_section = ".text.fn_03aec")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_f6(_value: u64) {
    naked_asm!(
        ".set noreorder",
        "dmtc1 $a0, $f6",
        "jr $ra",
        "nop",
    )
}

/// Returns `$f7`.
#[unsafe(export_name = "rb_fn_03af8")]
#[unsafe(link_section = ".text.fn_03af8")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_f7() -> u64 {
    naked_asm!(
        ".set noreorder",
        "dmfc1 $v0, $f7",
        "jr $ra",
        "nop",
    )
}

/// `$f7 = value`.
#[unsafe(export_name = "rb_fn_03b04")]
#[unsafe(link_section = ".text.fn_03b04")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_f7(_value: u64) {
    naked_asm!(
        ".set noreorder",
        "dmtc1 $a0, $f7",
        "jr $ra",
        "nop",
    )
}

/// Returns with `$sp = value`: the move sits in the delay slot of the return.
#[unsafe(export_name = "rb_fn_03b10")]
#[unsafe(link_section = ".text.fn_03b10")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_sp(_value: u64) {
    naked_asm!(
        ".set noreorder",
        "jr $ra",
        "move $sp, $a0",
    )
}

/// Returns `$sp`.
#[unsafe(export_name = "rb_fn_03b18")]
#[unsafe(link_section = ".text.fn_03b18")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_sp() -> u64 {
    naked_asm!(
        ".set noreorder",
        "jr $ra",
        "move $v0, $sp",
    )
}

/// Returns with `$gp = value`.
#[unsafe(export_name = "rb_fn_03b20")]
#[unsafe(link_section = ".text.fn_03b20")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_gp(_value: u64) {
    naked_asm!(
        ".set noreorder",
        "jr $ra",
        "move $gp, $a0",
    )
}

/// Returns `$gp`.
#[unsafe(export_name = "rb_fn_03b28")]
#[unsafe(link_section = ".text.fn_03b28")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_gp() -> u64 {
    naked_asm!(
        ".set noreorder",
        "jr $ra",
        "move $v0, $gp",
    )
}

/// Returns `$ra`, the caller's return address.
#[unsafe(export_name = "rb_fn_03b30")]
#[unsafe(link_section = ".text.fn_03b30")]
#[unsafe(naked)]
pub unsafe extern "C" fn get_ra() -> u64 {
    naked_asm!(
        ".set noreorder",
        "jr $ra",
        "move $v0, $ra",
    )
}

/// `$f14 = value`.
#[unsafe(export_name = "rb_fn_03b38")]
#[unsafe(link_section = ".text.fn_03b38")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_f14(_value: u64) {
    naked_asm!(
        ".set noreorder",
        "dmtc1 $a0, $f14",
        "jr $ra",
        "nop",
    )
}

/// `$f15 = value`.
#[unsafe(export_name = "rb_fn_03b44")]
#[unsafe(link_section = ".text.fn_03b44")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_f15(_value: u64) {
    naked_asm!(
        ".set noreorder",
        "dmtc1 $a0, $f15",
        "jr $ra",
        "nop",
    )
}
