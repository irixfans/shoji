//! Rev E work package n: the 3 functions of `pk_n.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

use crate::hw::rd32;

/// send one byte to the channel, repeating while the status asks (spec n).
#[unsafe(export_name = "rb_fn_23978")]
#[unsafe(link_section = ".text.fn_23978")]
#[unsafe(naked)]
pub unsafe extern "C" fn send_channel_byte() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -48",
        "sw $ra, 44($sp)",
        "sw $s4, 40($sp)",
        "sw $s3, 36($sp)",
        "sw $s2, 32($sp)",
        "sw $s1, 28($sp)",
        "sw $s0, 24($sp)",
        "sw $a1, 52($sp)",
        "lw $v0, 328($a0)",
        "or $s0, $a0, $zero",
        "lbu $t6, 0($v0)",
        "andi $s4, $a1, 0xff",
        "andi $t7, $t6, 0x10",
        "beq $t7, $zero, 2f",
        "or $s1, $zero, $zero",
        "1:",
        "lbu $t8, 0($v0)",
        "nop",
        "andi $t9, $t8, 0x10",
        "bne $t9, $zero, 1b",
        "nop",
        "2:",
        "addiu $s3, $zero, 24",
        "addiu $s2, $zero, 23",
        "or $v0, $s1, $zero",
        "3:",
        "beq $s1, $zero, 4f",
        "addiu $s1, $s1, 1",
        "jal fn_2355c",
        "or $a0, $s0, $zero",
        "beq $v0, $zero, 4f",
        "nop",
        "lw $t0, 328($s0)",
        "nop",
        "sb $s2, 0($t0)",
        "lw $t1, 332($s0)",
        "nop",
        "lbu $zero, 0($t1)",
        "nop",
        "4:",
        "lw $t2, 328($s0)",
        "nop",
        "sb $s3, 0($t2)",
        "lw $t3, 332($s0)",
        "nop",
        "sb $s4, 0($t3)",
        "lw $v0, 328($s0)",
        "nop",
        "lbu $t4, 0($v0)",
        "nop",
        "andi $t5, $t4, 0x10",
        "beq $t5, $zero, 6f",
        "nop",
        "5:",
        "lbu $t6, 0($v0)",
        "nop",
        "andi $t7, $t6, 0x10",
        "bne $t7, $zero, 5b",
        "nop",
        "6:",
        "lbu $t8, 0($v0)",
        "nop",
        "andi $t9, $t8, 0x40",
        "bne $t9, $zero, 3b",
        "or $v0, $s1, $zero",
        "lw $ra, 44($sp)",
        "lw $s0, 24($sp)",
        "lw $s1, 28($sp)",
        "lw $s2, 32($sp)",
        "lw $s3, 36($sp)",
        "lw $s4, 40($sp)",
        "jr $ra",
        "addiu $sp, $sp, 48",
    )
}

/// store `a0` and `a1` in the caller's slots, return 1 (spec n).
#[unsafe(export_name = "rb_fn_28b78")]
#[unsafe(link_section = ".text.fn_28b78")]
#[unsafe(naked)]
pub unsafe extern "C" fn store_two_args() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sw $a0, 0($sp)",
        "sw $a1, 4($sp)",
        "jr $ra",
        "addiu $v0, $zero, 1",
    )
}

/// `p[1] - p[2]`, plus 1024 when negative (a 1024-entry ring's fill) (spec n).
#[unsafe(export_name = "rb_fn_37638")]
#[unsafe(link_section = ".text.fn_37638")]
#[inline(never)]
pub unsafe extern "C" fn ring_count(p: u32) -> i32 {
    unsafe {
        let d = rd32(p + 4).wrapping_sub(rd32(p + 8)) as i32;
        if d < 0 { d + 1024 } else { d }
    }
}
