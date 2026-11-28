//! Work package i: the first small routines slice 2 adds (docs/research/specs/spec-ip24prom-i.md).
//! Leaves with no frame or delay-slot contract are Rust; a routine whose frame, delay slot, Status or Cause move or call through a pointer is its behaviour is SGI's instructions in `naked_asm`.

use core::arch::naked_asm;

use crate::hw::{rd32, rd8, wr32};

/// Returns `0x08000000`.
#[unsafe(export_name = "rb_fn_0bde4")]
#[unsafe(link_section = ".text.fn_0bde4")]
#[inline(never)]
pub unsafe extern "C" fn return_08000000() -> u32 {
    0x0800_0000
}

/// Does nothing.
#[unsafe(export_name = "rb_fn_0d348")]
#[unsafe(link_section = ".text.fn_0d348")]
#[inline(never)]
pub unsafe extern "C" fn nothing_b() {}

/// Returns 1.
#[unsafe(export_name = "rb_fn_31920")]
#[unsafe(link_section = ".text.fn_31920")]
#[inline(never)]
pub unsafe extern "C" fn return_one() -> u32 {
    1
}

/// Returns `0x9fc4ca8c`, the address of a constant in the PROM's own data.
#[unsafe(export_name = "rb_fn_0be04")]
#[unsafe(link_section = ".text.fn_0be04")]
#[inline(never)]
pub unsafe extern "C" fn address_ca8c() -> u32 {
    0x9fc4_ca8c
}

/// `(p, v)`: stores `v` in the word at `p + 48` and returns 0. SGI's instructions: the store sits before the return and the result is cleared in its delay slot.
#[unsafe(export_name = "rb_fn_2c15c")]
#[unsafe(link_section = ".text.fn_2c15c")]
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
#[unsafe(export_name = "rb_fn_2c1f8")]
#[unsafe(link_section = ".text.fn_2c1f8")]
#[inline(never)]
pub unsafe extern "C" fn get_field_40(p: u32) -> u32 {
    unsafe { rd32(p + 40) }
}

/// `(p)`: the word at `p + 36`.
#[unsafe(export_name = "rb_fn_2c228")]
#[unsafe(link_section = ".text.fn_2c228")]
#[inline(never)]
pub unsafe extern "C" fn get_field_36(p: u32) -> u32 {
    unsafe { rd32(p + 36) }
}

/// Zeroes the word at `0xa8746514`, the flag `fn_3371c` tests. SGI's instructions: the store is in the return's delay slot.
#[unsafe(export_name = "rb_fn_336a0")]
#[unsafe(link_section = ".text.fn_336a0")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_alarm_flag() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0xa874",
        "jr $ra",
        "sw $zero, 25876($at)",
    )
}

/// `(a, p)`: zeroes the word at `p`, then stores `a` at `p + 4`. SGI's instructions: the second store is in the return's delay slot.
#[unsafe(export_name = "rb_fn_44a38")]
#[unsafe(link_section = ".text.fn_44a38")]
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
#[unsafe(export_name = "rb_fn_1f230")]
#[unsafe(link_section = ".text.fn_1f230")]
#[inline(never)]
pub unsafe extern "C" fn byte_bit7(p: u32) -> u32 {
    unsafe { rd8(rd32(p + 328)) as u32 & 0x80 }
}

/// Zeroes the words at `0xa8746530`, `0xa8746534` and `0xa8746538`, in that order. SGI's instructions: it rebuilds the address before each store.
#[unsafe(export_name = "rb_fn_33ac0")]
#[unsafe(link_section = ".text.fn_33ac0")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_words_6530() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0xa874",
        "sw $zero, 25904($at)",
        "lui $at, 0xa874",
        "sw $zero, 25908($at)",
        "lui $at, 0xa874",
        "jr $ra",
        "sw $zero, 25912($at)",
    )
}

/// `(a, b)`: the smaller of two signed words.
#[unsafe(export_name = "rb_fn_3dc80")]
#[unsafe(link_section = ".text.fn_3dc80")]
#[inline(never)]
pub unsafe extern "C" fn min_signed(a: i32, b: i32) -> i32 {
    if a < b { a } else { b }
}

/// `(p)`: `word[p + 8] | (word[p + 4] & 0xf) << 5 | word[p + 36] << 9`.
#[unsafe(export_name = "rb_fn_22000")]
#[unsafe(link_section = ".text.fn_22000")]
#[inline(never)]
pub unsafe extern "C" fn pack_fields(p: u32) -> u32 {
    unsafe { rd32(p + 8) | (rd32(p + 4) & 0xf) << 5 | rd32(p + 36) << 9 }
}

/// `(p)`: the word at `p + 44`, or the word at `0xa8743fe0` when `p` is zero. SGI's instructions: the load's hazard `nop` keeps the function at SGI's length.
#[unsafe(export_name = "rb_fn_2c204")]
#[unsafe(link_section = ".text.fn_2c204")]
#[unsafe(naked)]
pub unsafe extern "C" fn field_44_or_default(_p: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "bne $a0, $zero, 1f",
        "lui $v0, 0xa874",
        "lw $v0, 16352($v0)",
        "jr $ra",
        "nop",
        "1:",
        "lw $v0, 44($a0)",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// `(n)`: the smallest `k >= 1` with `2^k >= n` (signed; 0 for `n < 2`). The doubling wraps as SGI's does, so an `n` above `2^30` never ends.
#[unsafe(export_name = "rb_fn_0b078")]
#[unsafe(link_section = ".text.fn_0b078")]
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
#[unsafe(export_name = "rb_fn_44bc4")]
#[unsafe(link_section = ".text.fn_44bc4")]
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
#[unsafe(export_name = "rb_fn_0ce6c")]
#[unsafe(link_section = ".text.fn_0ce6c")]
#[inline(never)]
pub unsafe extern "C" fn hook_entry(i: i32) -> u32 {
    if !(0..20).contains(&i) {
        return 0;
    }
    unsafe { rd32(0xa874_0dd0 + 4 * i as u32) }
}

/// Zeroes the words at `0xa8745dec`, `0xa8745de8`, `0xa8745df4` and `0xa8745df0`, in that order.
#[unsafe(export_name = "rb_fn_31a64")]
#[unsafe(link_section = ".text.fn_31a64")]
#[inline(never)]
pub unsafe extern "C" fn clear_words_5de8() {
    unsafe {
        wr32(0xa874_5dec, 0);
        wr32(0xa874_5de8, 0);
        wr32(0xa874_5df4, 0);
        wr32(0xa874_5df0, 0);
    }
}

/// `(a)`: stores `a` at `0xa8747384` and zero at `0xa8747380`. SGI's instructions: it rebuilds the address before the second store.
#[unsafe(export_name = "rb_fn_3e6b0")]
#[unsafe(link_section = ".text.fn_3e6b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_pair_7380(_a: u32) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0xa874",
        "sw $a0, 29572($at)",
        "lui $at, 0xa874",
        "jr $ra",
        "sw $zero, 29568($at)",
    )
}

/// Stores `a0` at `0(sp)`, the caller's first argument slot, in the return's delay slot.
#[unsafe(export_name = "rb_fn_31a00")]
#[unsafe(link_section = ".text.fn_31a00")]
#[unsafe(naked)]
pub unsafe extern "C" fn save_arg0_a() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "sw $a0, 0($sp)",
    )
}

/// Stores `a0` at `0(sp)` in the return's delay slot, as `fn_31a00` does.
#[unsafe(export_name = "rb_fn_31a14")]
#[unsafe(link_section = ".text.fn_31a14")]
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
#[unsafe(export_name = "rb_fn_31a08")]
#[unsafe(link_section = ".text.fn_31a08")]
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
#[unsafe(export_name = "rb_fn_42020")]
#[unsafe(link_section = ".text.fn_42020")]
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
#[unsafe(export_name = "rb_fn_48b30")]
#[unsafe(link_section = ".text.fn_48b30")]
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
#[unsafe(export_name = "rb_fn_3e240")]
#[unsafe(link_section = ".text.fn_3e240")]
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
#[unsafe(export_name = "rb_fn_3e268")]
#[unsafe(link_section = ".text.fn_3e268")]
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
#[unsafe(export_name = "rb_fn_3e27c")]
#[unsafe(link_section = ".text.fn_3e27c")]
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
#[unsafe(export_name = "rb_fn_3e2b0")]
#[unsafe(link_section = ".text.fn_3e2b0")]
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
#[unsafe(export_name = "rb_fn_04818")]
#[unsafe(link_section = ".text.fn_04818")]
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
#[unsafe(export_name = "rb_fn_04760")]
#[unsafe(link_section = ".text.fn_04760")]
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

/// Calls `fn_118dc()` in a 24-byte frame.
#[unsafe(export_name = "rb_fn_029a4")]
#[unsafe(link_section = ".text.fn_029a4")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_118dc() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_118dc",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a0, f)`: calls `f(a0)` and returns what it returns.
#[unsafe(export_name = "rb_fn_31a1c")]
#[unsafe(link_section = ".text.fn_31a1c")]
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

/// Calls `fn_3bc6c()` in a 24-byte frame.
#[unsafe(export_name = "rb_fn_38bf0")]
#[unsafe(link_section = ".text.fn_38bf0")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_3bc6c() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_3bc6c",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_3dd10()` and returns 0.
#[unsafe(export_name = "rb_fn_38c80")]
#[unsafe(link_section = ".text.fn_38c80")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_3dd10_zero() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_3dd10",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "or $v0, $zero, $zero",
    )
}

/// Calls `fn_43038()` in a 24-byte frame.
#[unsafe(export_name = "rb_fn_38d50")]
#[unsafe(link_section = ".text.fn_38d50")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_43038() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_43038",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a0, a1)`: calls `fn_33f70(a0, a1, 0)`.
#[unsafe(export_name = "rb_fn_3e3c0")]
#[unsafe(link_section = ".text.fn_3e3c0")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_33f70_third_zero() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_33f70",
        "or $a2, $zero, $zero",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a0, a1)`: calls `fn_48b20(a1)`, keeping `a0` in its frame.
#[unsafe(export_name = "rb_fn_31a3c")]
#[unsafe(link_section = ".text.fn_31a3c")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_48b20_second() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "jal fn_48b20",
        "or $a0, $a1, $zero",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_0cbc8(a0, 0x7409, &local)` and returns the local.
#[unsafe(export_name = "rb_fn_3bbf8")]
#[unsafe(link_section = ".text.fn_3bbf8")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_variable_7409() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "addiu $a2, $sp, 28",
        "jal fn_0cbc8",
        "addiu $a1, $zero, 29705",
        "lw $ra, 20($sp)",
        "lw $v0, 28($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// Calls `fn_10c14(0x08740000, 192, 6)`.
#[unsafe(export_name = "rb_fn_02808")]
#[unsafe(link_section = ".text.fn_02808")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_10c14_c0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a0, 0x874",
        "addiu $a1, $zero, 192",
        "jal fn_10c14",
        "addiu $a2, $zero, 6",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_03578(1, 2, 3000)`.
#[unsafe(export_name = "rb_fn_032a4")]
#[unsafe(link_section = ".text.fn_032a4")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_03578_1_2_3000() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "addiu $a0, $zero, 1",
        "addiu $a1, $zero, 2",
        "jal fn_03578",
        "addiu $a2, $zero, 3000",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_063c0(4, 0x9fc4c094)`.
#[unsafe(export_name = "rb_fn_09a98")]
#[unsafe(link_section = ".text.fn_09a98")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_063c0_4() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a1, 0x9fc5",
        "addiu $a1, $a1, -16236",
        "jal fn_063c0",
        "addiu $a0, $zero, 4",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_3df58(0xa8740dd0, 80)`: clears the poll hook table.
#[unsafe(export_name = "rb_fn_0cb48")]
#[unsafe(link_section = ".text.fn_0cb48")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_table_0dd0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a0, 0xa874",
        "addiu $a0, $a0, 3536",
        "jal fn_3df58",
        "addiu $a1, $zero, 80",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_0d360(0xa87416b0)` and returns that address.
#[unsafe(export_name = "rb_fn_106d0")]
#[unsafe(link_section = ".text.fn_106d0")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_block_16b0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a0, 0xa874",
        "jal fn_0d360",
        "addiu $a0, $a0, 5808",
        "lw $ra, 20($sp)",
        "lui $v0, 0xa874",
        "addiu $v0, $v0, 5808",
        "jr $ra",
        "addiu $sp, $sp, 24",
    )
}

/// `(a0)`: calls `fn_110b0(250, 6, a0)`.
#[unsafe(export_name = "rb_fn_118dc")]
#[unsafe(link_section = ".text.fn_118dc")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_110b0_250_6() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "or $a2, $a0, $zero",
        "addiu $a0, $zero, 250",
        "jal fn_110b0",
        "addiu $a1, $zero, 6",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_3df58(0xa8746540, 60)`.
#[unsafe(export_name = "rb_fn_33cc0")]
#[unsafe(link_section = ".text.fn_33cc0")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_block_6540() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a0, 0xa874",
        "addiu $a0, $a0, 25920",
        "jal fn_3df58",
        "addiu $a1, $zero, 60",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_2c204(0)` and then `fn_38d98` with its result.
#[unsafe(export_name = "rb_fn_38d70")]
#[unsafe(link_section = ".text.fn_38d70")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_38d98_with_2c204() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_2c204",
        "or $a0, $zero, $zero",
        "jal fn_38d98",
        "or $a0, $v0, $zero",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_2c204(0)` and then `fn_432f0` with its result.
#[unsafe(export_name = "rb_fn_4336c")]
#[unsafe(link_section = ".text.fn_4336c")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_432f0_with_2c204() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_2c204",
        "or $a0, $zero, $zero",
        "jal fn_432f0",
        "or $a0, $v0, $zero",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_3df58(0xa8746620, 1140)` and zeroes the word at `0xa8746a94`.
#[unsafe(export_name = "rb_fn_37b04")]
#[unsafe(link_section = ".text.fn_37b04")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_block_6620() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a0, 0xa874",
        "addiu $a0, $a0, 26144",
        "jal fn_3df58",
        "addiu $a1, $zero, 1140",
        "lw $ra, 20($sp)",
        "lui $at, 0xa874",
        "sw $zero, 27284($at)",
        "jr $ra",
        "addiu $sp, $sp, 24",
    )
}

/// Calls `fn_21718()`, writes `0xd4` to the byte at `0xbfbe9847` and reads the flash word at `0xbfc00000` to make the write land.
#[unsafe(export_name = "rb_fn_21930")]
#[unsafe(link_section = ".text.fn_21930")]
#[unsafe(naked)]
pub unsafe extern "C" fn serial_reset_and_flush() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_21718",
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

/// Calls `fn_3df58(0xa8742f78, 12)` and stores 7 in the byte at `0xa8742f80`.
#[unsafe(export_name = "rb_fn_21d10")]
#[unsafe(link_section = ".text.fn_21d10")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_block_2f78() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a0, 0xa874",
        "addiu $a0, $a0, 12152",
        "jal fn_3df58",
        "addiu $a1, $zero, 12",
        "lw $ra, 20($sp)",
        "addiu $t6, $zero, 7",
        "lui $at, 0xa874",
        "sb $t6, 12160($at)",
        "jr $ra",
        "addiu $sp, $sp, 24",
    )
}

/// Calls `fn_337d0(0x9fc28b40, 0x9fc50280, 2)`: its first argument is the address of the function that follows it.
#[unsafe(export_name = "rb_fn_28b10")]
#[unsafe(link_section = ".text.fn_28b10")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_337d0_self_next() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a0, 0x9fc3",
        "lui $a1, 0x9fc5",
        "addiu $a1, $a1, 640",
        "addiu $a0, $a0, -29888",
        "jal fn_337d0",
        "addiu $a2, $zero, 2",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Counts a pass of the idle poll and, on every sixteenth, calls `fn_3371c`; then `fn_0c3c8`, then each of the 20 hook records the table at `0xa8740dd0` points to whose flag word has bit 3 set (it stores 7 in the record and calls the function it names with its argument), then drains `fn_15b6c` through `fn_15ba4`.
#[unsafe(export_name = "rb_fn_0ccf4")]
#[unsafe(link_section = ".text.fn_0ccf4")]
#[unsafe(naked)]
pub unsafe extern "C" fn idle_poll() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v0, 0xa874",
        "lw $v0, 3644($v0)",
        "addiu $sp, $sp, -40",
        "addiu $v0, $v0, 1",
        "andi $t6, $v0, 0xf",
        "lui $at, 0xa874",
        "sw $ra, 36($sp)",
        "sw $s2, 32($sp)",
        "sw $s1, 28($sp)",
        "sw $s0, 24($sp)",
        "bne $t6, $zero, 1f",
        "sw $v0, 3644($at)",
        "jal fn_3371c",
        "nop",
        "1:",
        "jal fn_0c3c8",
        "nop",
        "lui $s0, 0xa874",
        "lui $s2, 0xa874",
        "addiu $s2, $s2, 3616",
        "addiu $s0, $s0, 3536",
        "addiu $s1, $zero, 7",
        "2:",
        "lw $a1, 0($s0)",
        "nop",
        "beq $a1, $zero, 3f",
        "nop",
        "lw $t7, 44($a1)",
        "nop",
        "andi $t8, $t7, 0x8",
        "beq $t8, $zero, 3f",
        "nop",
        "lw $t9, 48($a1)",
        "lw $a0, 52($a1)",
        "jalr $t9",
        "sw $s1, 0($a1)",
        "3:",
        "addiu $s0, $s0, 4",
        "sltu $at, $s0, $s2",
        "bne $at, $zero, 2b",
        "nop",
        "jal fn_15b6c",
        "nop",
        "beq $v0, $zero, 5f",
        "or $a0, $v0, $zero",
        "4:",
        "jal fn_15ba4",
        "nop",
        "jal fn_15b6c",
        "nop",
        "bne $v0, $zero, 4b",
        "or $a0, $v0, $zero",
        "5:",
        "lw $ra, 36($sp)",
        "lw $s0, 24($sp)",
        "lw $s1, 28($sp)",
        "lw $s2, 32($sp)",
        "jr $ra",
        "addiu $sp, $sp, 40",
    )
}

/// When the word at `0xa8746514` is nonzero calls `fn_39fb0()` and, when its result reaches the limit at `0xa8746510`, clears that word and calls `fn_15b2c(14)`.
#[unsafe(export_name = "rb_fn_3371c")]
#[unsafe(link_section = ".text.fn_3371c")]
#[unsafe(naked)]
pub unsafe extern "C" fn alarm_check() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t6, 0xa874",
        "lw $t6, 25876($t6)",
        "addiu $sp, $sp, -24",
        "beq $t6, $zero, 1f",
        "sw $ra, 20($sp)",
        "jal fn_39fb0",
        "nop",
        "lui $t7, 0xa874",
        "lw $t7, 25872($t7)",
        "addiu $a0, $zero, 14",
        "sltu $at, $v0, $t7",
        "bne $at, $zero, 1f",
        "lui $at, 0xa874",
        "jal fn_15b2c",
        "sw $zero, 25876($at)",
        "1:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}
