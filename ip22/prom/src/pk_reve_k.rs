//! Rev E work package k: the 11 functions of `pk_k.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

use crate::hw::{rd32, rd8, wr8};

unsafe extern "C" {
    fn fn_0b578(n: u32) -> u32;
}

/// `(p)`: for `i` from 0 to 7 writes byte 0 through the pointer at `p + 328`, byte `i` through the one at `p + 332`, byte 0 through the first again and reads back the byte at the second; returns 0 at the first read that is not `i`, else 1.
#[unsafe(export_name = "rb_fn_20370")]
#[unsafe(link_section = ".text.fn_20370")]
#[inline(never)]
pub unsafe extern "C" fn probe_register_pairs(p: u32) -> u32 {
    let mut i = 0;
    while i < 8 {
        unsafe {
            wr8(rd32(p + 328), 0);
            wr8(rd32(p + 332), i as u8);
            wr8(rd32(p + 328), 0);
            if rd8(rd32(p + 332)) as u32 != i {
                return 0;
            }
        }
        i += 1;
    }
    1
}

/// `(a, b, n)`: 0 when the strings match up to a NUL or `n` bytes, else the first differing byte of `a` minus that of `b`.
#[unsafe(export_name = "rb_fn_4cce0")]
#[unsafe(link_section = ".text.fn_4cce0")]
#[inline(never)]
pub unsafe extern "C" fn strncmp(a: u32, b: u32, n: i32) -> i32 {
    let mut i = 0;
    while (i as i32) < n {
        let (x, y) = unsafe { (rd8(a + i), rd8(b + i)) };
        if x != y {
            return x as i32 - y as i32;
        }
        if x == 0 {
            return 0;
        }
        i += 1;
    }
    0
}

/// `(a)`: 0 when bit 13 of `r = 0x0ae68(a)` is clear, else `(256 + (r & 0x1f00))` shifted left by 14, or by 16 when the word at `0xa8740d80` is 5 or more.
#[unsafe(export_name = "rb_fn_0b5b4")]
#[unsafe(link_section = ".text.fn_0b5b4")]
#[inline(never)]
pub unsafe extern "C" fn bank_size(a: u32) -> u32 {
    let r = unsafe { fn_0b578(a) };
    if r & 0x2000 == 0 {
        return 0;
    }
    let k = unsafe { rd32(0xa874_0d80) };
    ((r & 0x1f00) + 256) << if k < 5 { 14 } else { 16 }
}

/// Returns the word at `0xa8740dbc` when it is not zero; else adds `0x0aea4(i)` for `i` from 0 to 3 into that word and returns it. SGI's instructions: `s0` to `s2` are saved and the word's address is kept in `s1`.
#[unsafe(export_name = "rb_fn_0c328")]
#[unsafe(link_section = ".text.fn_0c328")]
#[unsafe(naked)]
pub unsafe extern "C" fn total_memory() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -40",
        "sw $s1, 28($sp)",
        "lui $s1, 0xa874",
        "addiu $s1, $s1, 3516",
        "lw $v1, 0($s1)",
        "sw $ra, 36($sp)",
        "sw $s2, 32($sp)",
        "bne $v1, $zero, 2f",
        "sw $s0, 24($sp)",
        "or $s0, $zero, $zero",
        "addiu $s2, $zero, 4",
        "1:",
        "jal fn_0b5b4",
        "or $a0, $s0, $zero",
        "lw $t6, 0($s1)",
        "addiu $s0, $s0, 1",
        "addu $t7, $t6, $v0",
        "bne $s0, $s2, 1b",
        "sw $t7, 0($s1)",
        "lui $v1, 0xa874",
        "lw $v1, 3516($v1)",
        "nop",
        "2:",
        "lw $ra, 36($sp)",
        "lw $s0, 24($sp)",
        "lw $s1, 28($sp)",
        "lw $s2, 32($sp)",
        "addiu $sp, $sp, 40",
        "jr $ra",
        "or $v0, $v1, $zero",
    )
}

/// Adds `0x0aea4(i)` for each `i` from 0 to 3 whose `0x0af00(i)` is below `0x20000000` and returns the sum. SGI's instructions: `s0` to `s3` are saved and the loop state is kept in them.
#[unsafe(export_name = "rb_fn_0c398")]
#[unsafe(link_section = ".text.fn_0c398")]
#[unsafe(naked)]
pub unsafe extern "C" fn sum_bank_sizes() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -40",
        "sw $s3, 32($sp)",
        "sw $s2, 28($sp)",
        "sw $s1, 24($sp)",
        "sw $s0, 20($sp)",
        "sw $ra, 36($sp)",
        "or $s1, $zero, $zero",
        "or $s0, $zero, $zero",
        "lui $s2, 0x2000",
        "addiu $s3, $zero, 4",
        "1:",
        "jal fn_0b610",
        "or $a0, $s0, $zero",
        "sltu $at, $v0, $s2",
        "beq $at, $zero, 2f",
        "nop",
        "jal fn_0b5b4",
        "or $a0, $s0, $zero",
        "addu $s1, $s1, $v0",
        "2:",
        "addiu $s0, $s0, 1",
        "bne $s0, $s3, 1b",
        "nop",
        "lw $ra, 36($sp)",
        "or $v0, $s1, $zero",
        "lw $s1, 24($sp)",
        "lw $s0, 20($sp)",
        "lw $s2, 28($sp)",
        "lw $s3, 32($sp)",
        "jr $ra",
        "addiu $sp, $sp, 40",
    )
}

/// Calls `0x0bd70()` and `0x0bde4()`, then `0x3dc80(first, 0x10000000)`; with `n = (result + 4095) >> 12` calls `0x10e8c(second + 8192, n - 2, 3)` and `0x10e8c(0, 2, 3)`. SGI's instructions: both results are kept in frame words.
#[unsafe(export_name = "rb_fn_0c4ac")]
#[unsafe(link_section = ".text.fn_0c4ac")]
#[unsafe(naked)]
pub unsafe extern "C" fn map_memory() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -40",
        "sw $ra, 20($sp)",
        "jal fn_0c398",
        "nop",
        "jal fn_0c40c",
        "sw $v0, 36($sp)",
        "lw $a0, 36($sp)",
        "sw $v0, 28($sp)",
        "jal fn_45f00",
        "lui $a1, 0x1000",
        "lw $a0, 28($sp)",
        "addiu $a1, $v0, 4095",
        "srl $t6, $a1, 0xc",
        "addiu $a1, $t6, -2",
        "addiu $a2, $zero, 3",
        "jal fn_1145c",
        "addiu $a0, $a0, 8192",
        "or $a0, $zero, $zero",
        "addiu $a1, $zero, 2",
        "jal fn_1145c",
        "addiu $a2, $zero, 3",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 40",
        "jr $ra",
        "nop",
    )
}

/// Calls `0x0ce6c()`; returns 0 when that is 0, else 1 when the word at +4 of the record its word at +52 points to is 18, 20, 32, 33 or 35, and 0 for any other. SGI's instructions: the return address is reloaded in a delay slot.
#[unsafe(export_name = "rb_fn_0d510")]
#[unsafe(link_section = ".text.fn_0d510")]
#[unsafe(naked)]
pub unsafe extern "C" fn record_type_listed() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_0d48c",
        "nop",
        "lw $ra, 20($sp)",
        "beq $v0, $zero, 2f",
        "nop",
        "lw $t6, 52($v0)",
        "addiu $at, $zero, 18",
        "lw $v1, 4($t6)",
        "nop",
        "beq $v1, $at, 1f",
        "addiu $at, $zero, 35",
        "beq $v1, $at, 1f",
        "addiu $at, $zero, 20",
        "beq $v1, $at, 1f",
        "addiu $at, $zero, 33",
        "beq $v1, $at, 1f",
        "addiu $at, $zero, 32",
        "bne $v1, $at, 3f",
        "or $v0, $zero, $zero",
        "1:",
        "beq $zero, $zero, 3f",
        "addiu $v0, $zero, 1",
        "2:",
        "or $v0, $zero, $zero",
        "3:",
        "jr $ra",
        "addiu $sp, $sp, 24",
    )
}

/// `(p)`: calls `0x432bc` with the words at `p + 832`, `p + 900` and `p + 824`, then `0x38d50(p)`. SGI's instructions: `p` is kept in the caller's first argument slot.
#[unsafe(export_name = "rb_fn_268bc")]
#[unsafe(link_section = ".text.fn_268bc")]
#[unsafe(naked)]
pub unsafe extern "C" fn free_three_then_38d50() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "lw $a0, 832($a0)",
        "jal fn_4b54c",
        "nop",
        "lw $t7, 24($sp)",
        "nop",
        "lw $a0, 900($t7)",
        "jal fn_4b54c",
        "nop",
        "lw $t8, 24($sp)",
        "nop",
        "lw $a0, 824($t8)",
        "jal fn_4b54c",
        "nop",
        "lw $a0, 24($sp)",
        "jal fn_3ca80",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(d, s, n)`: copies at most `n` bytes of the string `s` to `d`, padding with zero bytes up to `n` when it ends sooner; returns `d`, and does nothing for `n` of 0 or less. SGI's instructions: `s0` is saved at 4(sp).
#[unsafe(export_name = "rb_fn_4cd5c")]
#[unsafe(link_section = ".text.fn_4cd5c")]
#[unsafe(naked)]
pub unsafe extern "C" fn strncpy() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -8",
        "sw $s0, 4($sp)",
        "or $s0, $a1, $zero",
        "or $v0, $a2, $zero",
        "or $v1, $a0, $zero",
        "blez $a2, 5f",
        "or $a3, $zero, $zero",
        "1:",
        "lbu $a1, 0($s0)",
        "addiu $a0, $a0, 1",
        "addiu $s0, $s0, 1",
        "bne $a1, $zero, 4f",
        "sb $a1, -1($a0)",
        "addiu $a3, $a3, 1",
        "slt $at, $a3, $a2",
        "beq $at, $zero, 3f",
        "2:",
        "addiu $a3, $a3, 1",
        "slt $at, $a3, $v0",
        "sb $zero, 0($a0)",
        "bne $at, $zero, 2b",
        "addiu $a0, $a0, 1",
        "3:",
        "beq $zero, $zero, 6f",
        "or $v0, $v1, $zero",
        "4:",
        "addiu $a3, $a3, 1",
        "slt $at, $a3, $v0",
        "bne $at, $zero, 1b",
        "nop",
        "5:",
        "or $v0, $v1, $zero",
        "6:",
        "lw $s0, 4($sp)",
        "jr $ra",
        "addiu $sp, $sp, 8",
    )
}

/// `(d, s, n)`: appends at most `n` bytes of the string `s` to the string `d` and then a zero byte; returns `d`. SGI's instructions: `s0` is saved at 4(sp).
#[unsafe(export_name = "rb_fn_4cdd4")]
#[unsafe(link_section = ".text.fn_4cdd4")]
#[unsafe(naked)]
pub unsafe extern "C" fn strncat() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -8",
        "sw $s0, 4($sp)",
        "lbu $a3, 0($a0)",
        "or $v1, $a0, $zero",
        "or $s0, $a1, $zero",
        "or $v0, $a2, $zero",
        "beq $a3, $zero, 2f",
        "addiu $a0, $a0, 1",
        "1:",
        "lbu $a3, 0($a0)",
        "addiu $a0, $a0, 1",
        "bne $a3, $zero, 1b",
        "nop",
        "2:",
        "lbu $a1, 0($s0)",
        "addiu $a0, $a0, 0",
        "addiu $s0, $s0, 1",
        "beq $a1, $zero, 5f",
        "sb $a1, -1($a0)",
        "3:",
        "addiu $v0, $v0, -1",
        "bgez $v0, 4f",
        "nop",
        "addiu $a0, $a0, -1",
        "beq $zero, $zero, 5f",
        "sb $zero, 0($a0)",
        "4:",
        "lbu $a1, 0($s0)",
        "addiu $a0, $a0, 1",
        "addiu $s0, $s0, 1",
        "bne $a1, $zero, 3b",
        "sb $a1, -1($a0)",
        "5:",
        "lw $s0, 4($sp)",
        "addiu $sp, $sp, 8",
        "jr $ra",
        "or $v0, $v1, $zero",
    )
}

/// `(p)`: 1 when the word at `p` is `0x0be5a941`, or becomes it after `0x3e1b8` reverses a copy and `0x48bc0(p)` runs, and `0x48b90(p)` then returns 0; else 0. SGI's instructions: the copy and `p` are frame words.
#[unsafe(export_name = "rb_fn_50f48")]
#[unsafe(link_section = ".text.fn_50f48")]
#[unsafe(naked)]
pub unsafe extern "C" fn check_magic_record() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "sw $a0, 32($sp)",
        "lw $v0, 0($a0)",
        "lui $at, 0xbe5",
        "ori $at, $at, 0xa941",
        "beq $v0, $at, 2f",
        "addiu $a0, $sp, 28",
        "sw $v0, 28($sp)",
        "jal fn_46438",
        "addiu $a1, $zero, 1",
        "lw $t7, 28($sp)",
        "lui $at, 0xbe5",
        "ori $at, $at, 0xa941",
        "bne $t7, $at, 1f",
        "nop",
        "lw $a0, 32($sp)",
        "jal fn_50e90",
        "nop",
        "beq $zero, $zero, 3f",
        "lw $a0, 32($sp)",
        "1:",
        "beq $zero, $zero, 4f",
        "or $v0, $zero, $zero",
        "2:",
        "lw $a0, 32($sp)",
        "3:",
        "jal fn_50e60",
        "nop",
        "sltiu $t8, $v0, 1",
        "or $v0, $t8, $zero",
        "4:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}
