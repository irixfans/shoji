//! Rev E work package i: the 28 functions of `pk_i.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

use crate::hw::{rd32, rd8};

/// Returns `0x08000000`.
#[unsafe(export_name = "rb_fn_0c40c")]
#[unsafe(link_section = ".text.fn_0c40c")]
#[inline(never)]
pub unsafe extern "C" fn return_08000000() -> u32 {
    0x0800_0000
}

/// Does nothing.
#[unsafe(export_name = "rb_fn_0d968")]
#[unsafe(link_section = ".text.fn_0d968")]
#[inline(never)]
pub unsafe extern "C" fn nothing_b() {}

/// Returns 1.
#[unsafe(export_name = "rb_fn_37660")]
#[unsafe(link_section = ".text.fn_37660")]
#[inline(never)]
pub unsafe extern "C" fn return_one() -> u32 {
    1
}

/// `(p, v)`: stores `v` in the word at `p + 48` and returns 0. SGI's instructions: the store sits before the return and the result is cleared in its delay slot.
#[unsafe(export_name = "rb_fn_31f0c")]
#[unsafe(link_section = ".text.fn_31f0c")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_field_48(_p: u32, _v: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "sw $a1, 48($a0)",
        "jr $ra",
        "or $v0, $zero, $zero",
    )
}

/// `(p)`: the word at `p + 40`.
#[unsafe(export_name = "rb_fn_31fa8")]
#[unsafe(link_section = ".text.fn_31fa8")]
#[inline(never)]
pub unsafe extern "C" fn get_field_40(p: u32) -> u32 {
    unsafe { rd32(p + 40) }
}

/// `(p)`: the word at `p + 36`.
#[unsafe(export_name = "rb_fn_31fd8")]
#[unsafe(link_section = ".text.fn_31fd8")]
#[inline(never)]
pub unsafe extern "C" fn get_field_36(p: u32) -> u32 {
    unsafe { rd32(p + 36) }
}

/// `(a, p)`: zeroes the word at `p`, then stores `a` at `p + 4`. SGI's instructions: the second store is in the return's delay slot.
#[unsafe(export_name = "rb_fn_4ccc8")]
#[unsafe(link_section = ".text.fn_4ccc8")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_pair(_a: u32, _p: u32) {
    naked_asm!(
        ".set noreorder",
        "sw $zero, 0($a1)",
        "jr $ra",
        "sw $a0, 4($a1)",
    )
}

/// `(p)`: bit 7 of the byte that the word at `p + 328` points to.
#[unsafe(export_name = "rb_fn_2355c")]
#[unsafe(link_section = ".text.fn_2355c")]
#[inline(never)]
pub unsafe extern "C" fn byte_bit7(p: u32) -> u32 {
    unsafe { rd8(rd32(p + 328)) as u32 & 0x80 }
}

/// `(a, b)`: the smaller of two signed words.
#[unsafe(export_name = "rb_fn_45f00")]
#[unsafe(link_section = ".text.fn_45f00")]
#[inline(never)]
pub unsafe extern "C" fn min_signed(a: i32, b: i32) -> i32 {
    if a < b { a } else { b }
}

/// `(p)`: `word[p + 8] | (word[p + 4] & 0xf) << 5 | word[p + 36] << 9`.
#[unsafe(export_name = "rb_fn_2631c")]
#[unsafe(link_section = ".text.fn_2631c")]
#[inline(never)]
pub unsafe extern "C" fn pack_fields(p: u32) -> u32 {
    unsafe { rd32(p + 8) | (rd32(p + 4) & 0xf) << 5 | rd32(p + 36) << 9 }
}

/// `(n)`: the smallest `k >= 1` with `2^k >= n` (signed; 0 for `n < 2`). The doubling wraps as SGI's does, so an `n` above `2^30` never ends.
#[unsafe(export_name = "rb_fn_0b788")]
#[unsafe(link_section = ".text.fn_0b788")]
#[inline(never)]
pub unsafe extern "C" fn ceil_log2(n: i32) -> u32 {
    if n < 2 {
        return 0;
    }
    let (mut v, mut k) = (1i32, 0u32);
    loop {
        v = v.wrapping_shl(1);
        k += 1;
        if v >= n {
            return k;
        }
    }
}

/// `(s, c)`: the address of the first byte of the string at `s` that equals `c`, the NUL included, or 0. SGI's instructions: Rust's loop is a dozen bytes longer than the function.
#[unsafe(export_name = "rb_fn_4ce54")]
#[unsafe(link_section = ".text.fn_4ce54")]
#[unsafe(naked)]
pub unsafe extern "C" fn find_byte(_s: u32, _c: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "1:",
        "lbu $v0, 0($a0)",
        "nop",
        "bne $a1, $v0, 2f",
        "nop",
        "jr $ra",
        "or $v0, $a0, $zero",
        "2:",
        "bne $v0, $zero, 1b",
        "addiu $a0, $a0, 1",
        "or $v0, $zero, $zero",
        "jr $ra",
        "nop",
    )
}

/// `(i)`: entry `i` of the 20-word hook table at `0xa8740dd0`, or 0 when `i` is outside 0 to 19 (signed).
#[unsafe(export_name = "rb_fn_0d48c")]
#[unsafe(link_section = ".text.fn_0d48c")]
#[inline(never)]
pub unsafe extern "C" fn hook_entry(i: i32) -> u32 {
    if !(0..20).contains(&i) {
        return 0;
    }
    unsafe { rd32(0xa874_0dd0 + 4 * i as u32) }
}

/// Stores `a0` at `0(sp)` in the return's delay slot, as `fn_31a00` does.
#[unsafe(export_name = "rb_fn_37754")]
#[unsafe(link_section = ".text.fn_37754")]
#[unsafe(naked)]
pub unsafe extern "C" fn save_arg0_b() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "sw $a0, 0($sp)",
    )
}

/// Stores `a0` and `a1` at `0(sp)` and `4(sp)`, the caller's first two argument slots.
#[unsafe(export_name = "rb_fn_37748")]
#[unsafe(link_section = ".text.fn_37748")]
#[unsafe(naked)]
pub unsafe extern "C" fn save_args01() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sw $a0, 0($sp)",
        "jr $ra",
        "sw $a1, 4($sp)",
    )
}

/// Stores `a0` at `0(sp)` and returns 0.
#[unsafe(export_name = "rb_fn_4a2b0")]
#[unsafe(link_section = ".text.fn_4a2b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn save_arg0_zero() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sw $a0, 0($sp)",
        "jr $ra",
        "or $v0, $zero, $zero",
    )
}

/// Stores `a0` and `a1` at `0(sp)` and `4(sp)` and returns 0.
#[unsafe(export_name = "rb_fn_50e50")]
#[unsafe(link_section = ".text.fn_50e50")]
#[unsafe(naked)]
pub unsafe extern "C" fn save_args01_zero() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sw $a0, 0($sp)",
        "sw $a1, 4($sp)",
        "jr $ra",
        "or $v0, $zero, $zero",
    )
}

/// Returns Status (CP0 register 12), with the two `nop` words the hazard needs.
#[unsafe(export_name = "rb_fn_464c0")]
#[unsafe(link_section = ".text.fn_464c0")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_status() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mfc0 $v0, $12",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Returns Cause (CP0 register 13), with the hazard `nop` words.
#[unsafe(export_name = "rb_fn_464e8")]
#[unsafe(link_section = ".text.fn_464e8")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cause() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mfc0 $v0, $13",
        "nop",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Returns Cause and writes `a0` to it, with the hazard `nop` words.
#[unsafe(export_name = "rb_fn_464fc")]
#[unsafe(link_section = ".text.fn_464fc")]
#[unsafe(naked)]
pub unsafe extern "C" fn swap_cause() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mfc0 $v0, $13",
        "nop",
        "mtc0 $a0, $13",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Returns the floating-point control and status register and writes `a0` to it; the soft-float target has no mnemonic for either move, so they are `.word`.
#[unsafe(export_name = "rb_fn_46530")]
#[unsafe(link_section = ".text.fn_46530")]
#[unsafe(naked)]
pub unsafe extern "C" fn swap_fcsr() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        ".word 0x4442f800 # cfc1 v0,c1_fcsr",
        "nop",
        "nop",
        ".word 0x44c4f800 # ctc1 a0,c1_fcsr",
        "jr $ra",
        "nop",
    )
}

/// Replaces the segment bits of `sp` (bits 31:29) with those of `a0`, keeping the rest; returns through `ra`.
#[unsafe(export_name = "rb_fn_04d08")]
#[unsafe(link_section = ".text.fn_04d08")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_stack_segment() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0x1fff",
        "ori $at, $at, 0xffff",
        "and $sp, $sp, $at",
        "jr $ra",
        "or $sp, $sp, $a0",
    )
}

/// Moves `ra` into KSEG0 (clears its bits 31:29, then sets bit 31) and returns through it.
#[unsafe(export_name = "rb_fn_04c50")]
#[unsafe(link_section = ".text.fn_04c50")]
#[unsafe(naked)]
pub unsafe extern "C" fn return_to_cached() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0x1fff",
        "ori $at, $at, 0xffff",
        "and $ra, $ra, $at",
        "lui $at, 0x8000",
        "or $ra, $ra, $at",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_12208()` in a 24-byte frame.
#[unsafe(export_name = "rb_fn_02c48")]
#[unsafe(link_section = ".text.fn_02c48")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_118dc() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_12208",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a0, f)`: calls `f(a0)` and returns what it returns.
#[unsafe(export_name = "rb_fn_3775c")]
#[unsafe(link_section = ".text.fn_3775c")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_through_pointer() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jalr $a1",
        "sw $a0, 24($sp)",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a0, a1)`: calls `fn_50e40(a1)`, keeping `a0` in its frame.
#[unsafe(export_name = "rb_fn_3777c")]
#[unsafe(link_section = ".text.fn_3777c")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_48b20_second() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "jal fn_50e40",
        "or $a0, $a1, $zero",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_461d8(0xa8740dd0, 80)`: clears the poll hook table.
#[unsafe(export_name = "rb_fn_0d168")]
#[unsafe(link_section = ".text.fn_0d168")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_table_0dd0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a0, 0xa874",
        "addiu $a0, $a0, 3536",
        "jal fn_461d8",
        "addiu $a1, $zero, 80",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_25a38()`, writes `0xd4` to the byte at `0xbfbe9847` and reads the flash word at `0xbfc00000` to make the write land.
#[unsafe(export_name = "rb_fn_25c50")]
#[unsafe(link_section = ".text.fn_25c50")]
#[unsafe(naked)]
pub unsafe extern "C" fn serial_reset_and_flush() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_25a38",
        "nop",
        "addiu $t6, $zero, 212",
        "lui $t7, 0xbfbe",
        "sb $t6, -26553($t7)",
        "lw $ra, 20($sp)",
        "lui $t8, 0xbfc0",
        "lw $zero, 0($t8)",
        "jr $ra",
        "addiu $sp, $sp, 24",
    )
}
