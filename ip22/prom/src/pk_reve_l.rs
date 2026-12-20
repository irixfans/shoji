//! Rev E work package l: the 5 functions of `pk_l.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

use crate::hw::{rd32, wr32};

/// `(a, b, c)`: the signed 64-bit sum of the pairs at `a` and `b` (high word first) stored at `c`; 1 when it overflowed.
#[unsafe(export_name = "rb_fn_4cbd0")]
#[unsafe(link_section = ".text.fn_4cbd0")]
#[inline(never)]
pub unsafe extern "C" fn add_i64_overflow(a: u32, b: u32, c: u32) -> u32 {
    unsafe {
        let (ah, bh) = (rd32(a), rd32(b));
        let lo = rd32(b + 4).wrapping_add(rd32(a + 4));
        wr32(c + 4, lo);
        let carry = (lo < rd32(a + 4) || lo < rd32(b + 4)) as u32;
        let hi = rd32(a).wrapping_add(rd32(b)).wrapping_add(carry);
        wr32(c, hi);
        let (na, nb, nh) = ((ah as i32) < 0, (bh as i32) < 0, (hi as i32) < 0);
        (na == nb && nh != na) as u32
    }
}

/// Writes a command byte pair to the byte-wide device up to five times until `0x217ac` echoes the value.
#[unsafe(export_name = "rb_fn_25d3c")]
#[unsafe(link_section = ".text.fn_25d3c")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_pair_until_echo() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -48",
        "sw $s5, 40($sp)",
        "sw $s3, 32($sp)",
        "sw $s4, 36($sp)",
        "sw $s2, 28($sp)",
        "sw $s1, 24($sp)",
        "sw $s0, 20($sp)",
        "lui $s3, 0xbfbd",
        "lui $s5, 0xbfbd",
        "or $s2, $a0, $zero",
        "sw $ra, 44($sp)",
        "addiu $s0, $zero, 5",
        "ori $s5, $s5, 0x9843",
        "ori $s3, $s3, 0x9847",
        "lui $s1, 0xbfc0",
        "addiu $s4, $zero, 96",
        "1:",
        "jal fn_25a38",
        "nop",
        "sb $s4, 0($s3)",
        "lw $zero, 0($s1)",
        "jal fn_25a38",
        "nop",
        "sb $s2, 0($s5)",
        "lw $zero, 0($s1)",
        "addiu $a0, $zero, 2",
        "jal fn_25acc",
        "addiu $a1, $zero, 32",
        "beq $v0, $s2, 2f",
        "addiu $s0, $s0, -1",
        "bne $s0, $zero, 1b",
        "nop",
        "2:",
        "lw $ra, 44($sp)",
        "lw $s0, 20($sp)",
        "lw $s1, 24($sp)",
        "lw $s2, 28($sp)",
        "lw $s3, 32($sp)",
        "lw $s4, 36($sp)",
        "lw $s5, 40($sp)",
        "jr $ra",
        "addiu $sp, $sp, 48",
    )
}

/// Up to two tries of a device reset command sequence, ending with a result of 0 or 13.
#[unsafe(export_name = "rb_fn_25744")]
#[unsafe(link_section = ".text.fn_25744")]
#[unsafe(naked)]
pub unsafe extern "C" fn reset_sequence_a() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $s1, 24($sp)",
        "sw $s0, 20($sp)",
        "sw $ra, 28($sp)",
        "addiu $s0, $zero, 1",
        "addiu $s1, $zero, 250",
        "1:",
        "jal fn_25d3c",
        "addiu $a0, $zero, 16",
        "jal fn_25c80",
        "nop",
        "addiu $a0, $zero, 1",
        "jal fn_25acc",
        "addiu $a1, $zero, 246",
        "or $v1, $s0, $zero",
        "or $a0, $v0, $zero",
        "beq $s0, $zero, 2f",
        "addiu $s0, $s0, -1",
        "bne $a0, $s1, 1b",
        "nop",
        "2:",
        "beq $v0, $s1, 3f",
        "nop",
        "jal fn_25d3c",
        "or $a0, $zero, $zero",
        "beq $zero, $zero, 4f",
        "addiu $v0, $zero, 13",
        "3:",
        "jal fn_25c80",
        "nop",
        "addiu $a0, $zero, 1",
        "jal fn_25acc",
        "addiu $a1, $zero, 243",
        "addiu $a0, $zero, 1",
        "jal fn_25acc",
        "addiu $a1, $zero, 40",
        "jal fn_25d3c",
        "or $a0, $zero, $zero",
        "or $v0, $zero, $zero",
        "4:",
        "lw $ra, 28($sp)",
        "lw $s0, 20($sp)",
        "lw $s1, 24($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// Runs a request record's two hooks and releases it, returning its error.
#[unsafe(export_name = "rb_fn_10b98")]
#[unsafe(link_section = ".text.fn_10b98")]
#[unsafe(naked)]
pub unsafe extern "C" fn finish_request() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "jal fn_0d48c",
        "nop",
        "beq $v0, $zero, 1f",
        "or $a1, $v0, $zero",
        "lw $t6, 44($v0)",
        "nop",
        "bne $t6, $zero, 2f",
        "nop",
        "1:",
        "beq $zero, $zero, 5f",
        "addiu $v0, $zero, 4",
        "2:",
        "lw $t7, 88($v0)",
        "or $v1, $zero, $zero",
        "beq $t7, $zero, 3f",
        "addiu $t8, $zero, 2",
        "sw $t8, 56($a1)",
        "sw $a1, 28($sp)",
        "lw $t9, 88($a1)",
        "addiu $a0, $a1, 56",
        "jalr $t9",
        "nop",
        "lw $a1, 28($sp)",
        "or $v1, $v0, $zero",
        "3:",
        "addiu $t0, $zero, 2",
        "sw $t0, 0($a1)",
        "lw $a0, 52($a1)",
        "sw $a1, 28($sp)",
        "sw $v1, 24($sp)",
        "lw $t9, 48($a1)",
        "nop",
        "jalr $t9",
        "nop",
        "lw $v1, 24($sp)",
        "lw $a1, 28($sp)",
        "or $v1, $v1, $v0",
        "beq $v1, $zero, 4f",
        "or $a0, $a1, $zero",
        "lw $v0, 32($a1)",
        "addiu $v1, $zero, 8",
        "beq $v0, $zero, 4f",
        "nop",
        "beq $zero, $zero, 4f",
        "or $v1, $v0, $zero",
        "4:",
        "jal fn_0d4bc",
        "sw $v1, 24($sp)",
        "lw $v0, 24($sp)",
        "nop",
        "5:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// Sends two bytes and polls `0x1f320` twice, setting the record's state word.
#[unsafe(export_name = "rb_fn_23578")]
#[unsafe(link_section = ".text.fn_23578")]
#[unsafe(naked)]
pub unsafe extern "C" fn poll_two_stages() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lw $t7, 328($a1)",
        "or $a3, $a0, $zero",
        "addiu $t6, $zero, 24",
        "or $a0, $a1, $zero",
        "sb $t6, 0($t7)",
        "lw $t9, 332($a0)",
        "addiu $t8, $zero, 6",
        "lui $a1, 0x3",
        "sb $t8, 0($t9)",
        "sw $a3, 24($sp)",
        "sw $a0, 28($sp)",
        "jal fn_2364c",
        "ori $a1, $a1, 0xd090",
        "lw $a2, 28($sp)",
        "lw $a3, 24($sp)",
        "andi $t0, $v0, 0x1000",
        "beq $t0, $zero, 1f",
        "addiu $at, $zero, 17",
        "addiu $t1, $zero, 1",
        "sw $t1, 24($a3)",
        "beq $zero, $zero, 6f",
        "addiu $v0, $zero, 1",
        "1:",
        "beq $v0, $at, 3f",
        "or $a0, $a2, $zero",
        "addiu $at, $zero, 142",
        "bne $v0, $at, 2f",
        "addiu $t2, $zero, 2",
        "beq $zero, $zero, 6f",
        "or $v0, $zero, $zero",
        "2:",
        "sw $t2, 24($a3)",
        "beq $zero, $zero, 6f",
        "addiu $v0, $zero, 2",
        "3:",
        "addiu $a1, $zero, 5000",
        "jal fn_2364c",
        "sw $a3, 24($sp)",
        "lw $a3, 24($sp)",
        "andi $t3, $v0, 0x1000",
        "beq $t3, $zero, 4f",
        "addiu $at, $zero, 142",
        "addiu $t4, $zero, 1",
        "sw $t4, 24($a3)",
        "4:",
        "beq $v0, $at, 5f",
        "addiu $t5, $zero, 2",
        "sw $t5, 24($a3)",
        "beq $zero, $zero, 6f",
        "addiu $v0, $zero, 2",
        "5:",
        "or $v0, $zero, $zero",
        "6:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}
