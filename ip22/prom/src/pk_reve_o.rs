//! Rev E work package o: the 12 functions of `pk_o.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

/// `(src, dst, n)`: a memory move that copies forward, or backward when `src < dst < src + n`, in words of 16 or 32 bytes when both are aligned alike.
#[unsafe(export_name = "rb_fn_45f90")]
#[unsafe(link_section = ".text.fn_45f90")]
#[unsafe(naked)]
pub unsafe extern "C" fn move_bytes() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "beq $a2, $zero, 6f",
        "nop",
        "beq $a0, $a1, 6f",
        "slt $at, $a1, $a0",
        "bne $at, $zero, 1f",
        "nop",
        "add $v0, $a0, $a2",
        "slt $at, $a1, $v0",
        "beq $at, $zero, 1f",
        "nop",
        "beq $zero, $zero, 7f",
        "nop",
        "1:",
        "slti $at, $a2, 16",
        "bne $at, $zero, 4f",
        "nop",
        "andi $v0, $a0, 0x3",
        "andi $v1, $a1, 0x3",
        "bne $v0, $v1, 4f",
        "nop",
        "beq $v0, $zero, 2f",
        "nop",
        "addiu $t0, $zero, 4",
        "lwl $v0, 0($a0)",
        "sub $v1, $t0, $v1",
        "swl $v0, 0($a1)",
        "addu $a0, $a0, $v1",
        "addu $a1, $a1, $v1",
        "subu $a2, $a2, $v1",
        "2:",
        "slti $at, $a2, 16",
        "bne $at, $zero, 4f",
        "nop",
        "3:",
        "lw $v0, 0($a0)",
        "lw $v1, 4($a0)",
        "lw $t0, 8($a0)",
        "lw $t1, 12($a0)",
        "addiu $a2, $a2, -16",
        "slti $at, $a2, 16",
        "addiu $a0, $a0, 16",
        "addiu $a1, $a1, 16",
        "sw $v0, -16($a1)",
        "sw $v1, -12($a1)",
        "sw $t0, -8($a1)",
        "beq $at, $zero, 3b",
        "sw $t1, -4($a1)",
        "4:",
        "beq $a2, $zero, 6f",
        "nop",
        "addu $v1, $a0, $a2",
        "5:",
        "lb $v0, 0($a0)",
        "addiu $a0, $a0, 1",
        "addiu $a1, $a1, 1",
        "bne $a0, $v1, 5b",
        "sb $v0, -1($a1)",
        "6:",
        "jr $ra",
        "nop",
        "7:",
        "slti $at, $a2, 16",
        "add $a0, $a0, $a2",
        "bne $at, $zero, 8f",
        "add $a1, $a1, $a2",
        "andi $v0, $a0, 0x3",
        "andi $v1, $a1, 0x3",
        "beq $v0, $v1, 10f",
        "nop",
        "8:",
        "beq $a2, $zero, 6b",
        "nop",
        "addiu $a0, $a0, -1",
        "addiu $a1, $a1, -1",
        "subu $v1, $a0, $a2",
        "9:",
        "lb $v0, 0($a0)",
        "addiu $a0, $a0, -1",
        "addiu $a1, $a1, -1",
        "bne $a0, $v1, 9b",
        "sb $v0, 1($a1)",
        "jr $ra",
        "nop",
        "10:",
        "beq $v0, $zero, 13f",
        "addiu $at, $zero, 3",
        "beq $v0, $at, 12f",
        "addiu $at, $zero, 2",
        "beq $v0, $at, 11f",
        "nop",
        "lb $v0, -1($a0)",
        "addiu $a0, $a0, -1",
        "addiu $a1, $a1, -1",
        "addiu $a2, $a2, -1",
        "beq $zero, $zero, 13f",
        "sb $v0, 0($a1)",
        "11:",
        "lh $v0, -2($a0)",
        "addiu $a0, $a0, -2",
        "addiu $a1, $a1, -2",
        "addiu $a2, $a2, -2",
        "beq $zero, $zero, 13f",
        "sh $v0, 0($a1)",
        "12:",
        "lb $v0, -1($a0)",
        "lh $v1, -3($a0)",
        "addiu $a0, $a0, -3",
        "addiu $a1, $a1, -3",
        "addiu $a2, $a2, -3",
        "sb $v0, 2($a1)",
        "sh $v1, 0($a1)",
        "13:",
        "slti $at, $a2, 32",
        "bne $at, $zero, 14f",
        "nop",
        "lw $v0, -4($a0)",
        "lw $v1, -8($a0)",
        "lw $t0, -12($a0)",
        "lw $t1, -16($a0)",
        "lw $t2, -20($a0)",
        "lw $t3, -24($a0)",
        "lw $t4, -28($a0)",
        "lw $t5, -32($a0)",
        "addiu $a0, $a0, -32",
        "addiu $a1, $a1, -32",
        "addiu $a2, $a2, -32",
        "sw $v0, 28($a1)",
        "sw $v1, 24($a1)",
        "sw $t0, 20($a1)",
        "sw $t1, 16($a1)",
        "sw $t2, 12($a1)",
        "sw $t3, 8($a1)",
        "sw $t4, 4($a1)",
        "beq $zero, $zero, 13b",
        "sw $t5, 0($a1)",
        "14:",
        "slti $at, $a2, 16",
        "bne $at, $zero, 15f",
        "nop",
        "lw $v0, -4($a0)",
        "lw $v1, -8($a0)",
        "lw $t0, -12($a0)",
        "lw $t1, -16($a0)",
        "addiu $a0, $a0, -16",
        "addiu $a1, $a1, -16",
        "addiu $a2, $a2, -16",
        "sw $v0, 12($a1)",
        "sw $v1, 8($a1)",
        "sw $t0, 4($a1)",
        "beq $zero, $zero, 14b",
        "sw $t1, 0($a1)",
        "15:",
        "slti $at, $a2, 4",
        "bne $at, $zero, 8b",
        "nop",
        "lw $v0, -4($a0)",
        "addiu $a0, $a0, -4",
        "addiu $a1, $a1, -4",
        "addiu $a2, $a2, -4",
        "beq $zero, $zero, 15b",
        "sw $v0, 0($a1)",
    )
}

/// `(x)`: the low halfword of `x` with its bytes exchanged.
#[unsafe(export_name = "rb_fn_463f8")]
#[unsafe(link_section = ".text.fn_463f8")]
#[unsafe(naked)]
pub unsafe extern "C" fn swap16() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "srl $v0, $a0, 0x8",
        "andi $v0, $v0, 0xff",
        "sll $v1, $a0, 0x8",
        "or $v0, $v0, $v1",
        "jr $ra",
        "andi $v0, $v0, 0xffff",
    )
}

/// `(x)`: `x` with its four bytes reversed.
#[unsafe(export_name = "rb_fn_46410")]
#[unsafe(link_section = ".text.fn_46410")]
#[unsafe(naked)]
pub unsafe extern "C" fn swap32() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sll $v0, $a0, 0x18",
        "srl $v1, $a0, 0x18",
        "or $v0, $v0, $v1",
        "andi $v1, $a0, 0xff00",
        "sll $v1, $v1, 0x8",
        "or $v0, $v0, $v1",
        "srl $v1, $a0, 0x8",
        "andi $v1, $v1, 0xff00",
        "jr $ra",
        "or $v0, $v0, $v1",
    )
}

/// `(p, i)`: `p[24] - 12 - 8 * i`, less for each slot `k` from 0 to `i` (the words at `p + 44 + 4k`, none when `i` is negative) 75 when it is null, else the record's word at +24 less its word at +16.
#[unsafe(export_name = "rb_fn_475e0")]
#[unsafe(link_section = ".text.fn_475e0")]
#[unsafe(naked)]
pub unsafe extern "C" fn space_left() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lw $v1, 24($a0)",
        "bltz $a1, 3f",
        "addiu $v1, $v1, -12",
        "sll $t6, $a1, 0x2",
        "addu $a3, $t6, $a0",
        "addiu $a3, $a3, 4",
        "or $a2, $a0, $zero",
        "1:",
        "lw $v0, 44($a2)",
        "addiu $a2, $a2, 4",
        "beq $v0, $zero, 2f",
        "addiu $a0, $zero, 75",
        "lw $t7, 24($v0)",
        "lw $t8, 16($v0)",
        "beq $zero, $zero, 2f",
        "subu $a0, $t7, $t8",
        "2:",
        "bne $a3, $a2, 1b",
        "subu $v1, $v1, $a0",
        "3:",
        "sll $t9, $a1, 0x3",
        "jr $ra",
        "subu $v0, $v1, $t9",
    )
}

/// Stores `a0`, `a1` and `a2` in the argument slots at `sp + 0`, `+ 4` and `+ 8` (no frame) and returns 0.
#[unsafe(export_name = "rb_fn_4b4cc")]
#[unsafe(link_section = ".text.fn_4b4cc")]
#[unsafe(naked)]
pub unsafe extern "C" fn spill_args() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sw $a0, 0($sp)",
        "sw $a1, 4($sp)",
        "sw $a2, 8($sp)",
        "jr $ra",
        "or $v0, $zero, $zero",
    )
}

/// `(name, table)`: `L = 0x441d0(name)`; for each pointer `e` of `table` up to `table + 4 * [table + 772]` runs `0x4485c(e, name, L)`; the first `e` with a zero result and `e[L]` equal to `=` is returned, else 0. SGI's instructions: `s0` to `s4` are saved.
#[unsafe(export_name = "rb_fn_4b834")]
#[unsafe(link_section = ".text.fn_4b834")]
#[unsafe(naked)]
pub unsafe extern "C" fn find_name_entry() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -48",
        "sw $ra, 44($sp)",
        "sw $s4, 40($sp)",
        "sw $s1, 28($sp)",
        "or $s1, $a1, $zero",
        "or $s4, $a0, $zero",
        "sw $s3, 36($sp)",
        "sw $s2, 32($sp)",
        "jal fn_4c460",
        "sw $s0, 24($sp)",
        "lw $t6, 772($s1)",
        "or $s2, $v0, $zero",
        "sll $t7, $t6, 0x2",
        "addu $t8, $s1, $t7",
        "sltu $at, $s1, $t8",
        "beq $at, $zero, 3f",
        "or $s0, $s1, $zero",
        "addiu $s3, $zero, 61",
        "1:",
        "lw $a0, 0($s0)",
        "or $a1, $s4, $zero",
        "jal fn_4caec",
        "or $a2, $s2, $zero",
        "bne $v0, $zero, 2f",
        "nop",
        "lw $v1, 0($s0)",
        "nop",
        "addu $t9, $v1, $s2",
        "lbu $t0, 0($t9)",
        "nop",
        "bne $s3, $t0, 2f",
        "nop",
        "beq $zero, $zero, 4f",
        "or $v0, $v1, $zero",
        "2:",
        "lw $t1, 772($s1)",
        "addiu $s0, $s0, 4",
        "sll $t2, $t1, 0x2",
        "addu $t3, $s1, $t2",
        "sltu $at, $s0, $t3",
        "bne $at, $zero, 1b",
        "nop",
        "3:",
        "or $v0, $zero, $zero",
        "4:",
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

/// `(a, b)`: the byte difference of the first mismatch of two strings, 0 when both end together.
#[unsafe(export_name = "rb_fn_4c3e0")]
#[unsafe(link_section = ".text.fn_4c3e0")]
#[unsafe(naked)]
pub unsafe extern "C" fn strcmp() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lbu $v1, 0($a0)",
        "lbu $t6, 0($a1)",
        "addiu $a1, $a1, 1",
        "bne $v1, $t6, 3f",
        "sltiu $v0, $v1, 1",
        "1:",
        "beq $v0, $zero, 2f",
        "addiu $a0, $a0, 1",
        "jr $ra",
        "or $v0, $zero, $zero",
        "2:",
        "lbu $v1, 0($a0)",
        "lbu $t7, 0($a1)",
        "addiu $a1, $a1, 1",
        "beq $v1, $t7, 1b",
        "sltiu $v0, $v1, 1",
        "3:",
        "lbu $t8, -1($a1)",
        "addiu $a1, $a1, -1",
        "subu $v0, $v1, $t8",
        "jr $ra",
        "nop",
    )
}

/// `(v, p)`: stores `v` at `p + 4` and its sign extension (0 or -1) at `p`.
#[unsafe(export_name = "rb_fn_4ccac")]
#[unsafe(link_section = ".text.fn_4ccac")]
#[unsafe(naked)]
pub unsafe extern "C" fn widen_pair() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "bgez $a0, 1f",
        "addiu $t6, $zero, -1",
        "beq $zero, $zero, 2f",
        "sw $t6, 0($a1)",
        "1:",
        "sw $zero, 0($a1)",
        "2:",
        "jr $ra",
        "sw $a0, 4($a1)",
    )
}

/// `(s, c)`: the address of the last byte of `s` (NUL included) that equals `c`, or 0.
#[unsafe(export_name = "rb_fn_4ce80")]
#[unsafe(link_section = ".text.fn_4ce80")]
#[unsafe(naked)]
pub unsafe extern "C" fn strrchr() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "or $v1, $zero, $zero",
        "1:",
        "lbu $v0, 0($a0)",
        "nop",
        "bne $a1, $v0, 2f",
        "nop",
        "or $v1, $a0, $zero",
        "2:",
        "bne $v0, $zero, 1b",
        "addiu $a0, $a0, 1",
        "jr $ra",
        "or $v0, $v1, $zero",
    )
}

/// `(p, v)`: stores `v` at `p + 48`.
#[unsafe(export_name = "rb_fn_4dc20")]
#[unsafe(link_section = ".text.fn_4dc20")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_word_48() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "sw $a1, 48($a0)",
    )
}

/// `(p, f)`: with `h = p[14]` as a halfword: `f` nonzero clears bits 3:2 and sets bit 1; zero clears bit 1 and sets bits 3:2.
#[unsafe(export_name = "rb_fn_4dcc0")]
#[unsafe(link_section = ".text.fn_4dcc0")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_halfword_flags() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "beq $a1, $zero, 1f",
        "nop",
        "lh $t6, 14($a0)",
        "nop",
        "ori $t7, $t6, 0x2",
        "sh $t7, 14($a0)",
        "lh $t8, 14($a0)",
        "nop",
        "andi $t9, $t8, 0xfff3",
        "jr $ra",
        "sh $t9, 14($a0)",
        "1:",
        "lh $t0, 14($a0)",
        "nop",
        "andi $t1, $t0, 0xfffd",
        "sh $t1, 14($a0)",
        "lh $t2, 14($a0)",
        "nop",
        "ori $t3, $t2, 0xc",
        "sh $t3, 14($a0)",
        "jr $ra",
        "nop",
    )
}

/// `(p, a, b)`: stores `a` at `p + 40` and `b` at `p + 44`.
#[unsafe(export_name = "rb_fn_4dd48")]
#[unsafe(link_section = ".text.fn_4dd48")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_words_40_44() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sw $a1, 40($a0)",
        "jr $ra",
        "sw $a2, 44($a0)",
    )
}
