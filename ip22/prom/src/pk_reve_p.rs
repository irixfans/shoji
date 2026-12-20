//! Rev E work package p: the 8 functions of `pk_p.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

use crate::hw::{rd16, rd32, wr16};

/// `(p)`: sets bit 0 of the halfword at `p + 14`.
#[unsafe(export_name = "rb_fn_4e7b8")]
#[unsafe(link_section = ".text.fn_4e7b8")]
#[inline(never)]
pub unsafe extern "C" fn set_flag_bit0(p: u32) {
    unsafe { wr16(p + 14, rd16(p + 14) | 1) }
}

/// `(n, x0, y0, x1, y1)`: 1 when the horizontal or vertical segment overlaps the rectangle at `n + 16`, else 0. SGI's instructions: the fifth argument is read from the caller's slot, and the last test reads the bottom edge where the horizontal case reads the left one.
#[unsafe(export_name = "rb_fn_4e7cc")]
#[unsafe(link_section = ".text.fn_4e7cc")]
#[unsafe(naked)]
pub unsafe extern "C" fn segment_hits_node() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lw $t6, 16($sp)",
        "nop",
        "bne $a2, $t6, 2f",
        "nop",
        "lw $t7, 20($a0)",
        "nop",
        "slt $at, $a2, $t7",
        "bne $at, $zero, 4f",
        "or $v0, $zero, $zero",
        "lw $t8, 28($a0)",
        "nop",
        "slt $at, $t8, $a2",
        "bne $at, $zero, 4f",
        "or $v0, $zero, $zero",
        "lw $v1, 16($a0)",
        "nop",
        "slt $at, $v1, $a1",
        "bne $at, $zero, 1f",
        "slt $v0, $a3, $v1",
        "jr $ra",
        "xori $v0, $v0, 0x1",
        "1:",
        "lw $t9, 24($a0)",
        "nop",
        "slt $v0, $t9, $a1",
        "jr $ra",
        "xori $v0, $v0, 0x1",
        "2:",
        "lw $t0, 16($a0)",
        "nop",
        "slt $at, $a1, $t0",
        "bne $at, $zero, 4f",
        "or $v0, $zero, $zero",
        "lw $t1, 24($a0)",
        "nop",
        "slt $at, $t1, $a1",
        "bne $at, $zero, 4f",
        "or $v0, $zero, $zero",
        "lw $t2, 20($a0)",
        "lw $t3, 16($sp)",
        "slt $at, $t2, $a2",
        "bne $at, $zero, 3f",
        "nop",
        "lw $t4, 28($a0)",
        "nop",
        "slt $v0, $t3, $t4",
        "jr $ra",
        "xori $v0, $v0, 0x1",
        "3:",
        "lw $t5, 28($a0)",
        "nop",
        "slt $v0, $t5, $a2",
        "jr $ra",
        "xori $v0, $v0, 0x1",
        "or $v0, $zero, $zero",
        "4:",
        "jr $ra",
        "nop",
    )
}

/// `(n, x, y)`: 1 when the point lies inside the rectangle at `n + 16` (left, top, right, bottom, signed, edges included), else 0.
#[unsafe(export_name = "rb_fn_4e8a4")]
#[unsafe(link_section = ".text.fn_4e8a4")]
#[inline(never)]
pub unsafe extern "C" fn point_in_node(n: u32, x: i32, y: i32) -> u32 {
    unsafe {
        (x >= rd32(n + 16) as i32 && x <= rd32(n + 24) as i32 && y >= rd32(n + 20) as i32 && y <= rd32(n + 28) as i32) as u32
    }
}

/// `(n)`: calls the hook at `n + 36` with `(n, 1)`. SGI's instructions: a 24-byte frame and the call through `jalr`.
#[unsafe(export_name = "rb_fn_4ed90")]
#[unsafe(link_section = ".text.fn_4ed90")]
#[unsafe(naked)]
pub unsafe extern "C" fn notify_node_1() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lw $t9, 36($a0)",
        "addiu $a1, $zero, 1",
        "jalr $t9",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(n, buf, len)`: clears the first byte of `buf` when it is not null, then stores `buf` at `n + 40`, `len` at +44, 9 at +52 and 0 at +56 and +60. SGI's instructions: the 9 is loaded in the first branch's delay slot.
#[unsafe(export_name = "rb_fn_4efa8")]
#[unsafe(link_section = ".text.fn_4efa8")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_text_buffer() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "beq $a1, $zero, 1f",
        "addiu $t6, $zero, 9",
        "sb $zero, 0($a1)",
        "1:",
        "sw $a1, 40($a0)",
        "sw $a2, 44($a0)",
        "sw $t6, 52($a0)",
        "sw $zero, 56($a0)",
        "jr $ra",
        "sw $zero, 60($a0)",
    )
}

/// Returns 1.
#[unsafe(export_name = "rb_fn_50e48")]
#[unsafe(link_section = ".text.fn_50e48")]
#[inline(never)]
pub unsafe extern "C" fn return_one_b() -> u32 {
    1
}

/// `(g, x0, first, x1, last)`: for each row from `first` to `last` sets a colour that steps from 96 by `160 / (g[44] - 1)` a row (16.16 fixed point) and fills the row from `x0` to `x1` through the operations at +4 and +12. SGI's instructions: the divide checks for zero and overflow with `break`.
#[unsafe(export_name = "rb_fn_51580")]
#[unsafe(link_section = ".text.fn_51580")]
#[unsafe(naked)]
pub unsafe extern "C" fn fill_gradient_rows() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -64",
        "sw $ra, 60($sp)",
        "sw $s6, 56($sp)",
        "sw $s5, 52($sp)",
        "sw $s4, 48($sp)",
        "sw $s3, 44($sp)",
        "sw $s2, 40($sp)",
        "sw $s1, 36($sp)",
        "sw $s0, 32($sp)",
        "lw $t6, 44($a0)",
        "lui $t8, 0xa0",
        "addiu $t7, $t6, -1",
        "div $zero, $t8, $t7",
        "lw $t9, 80($sp)",
        "or $s1, $a0, $zero",
        "or $s5, $a1, $zero",
        "or $s6, $a3, $zero",
        "bne $t7, $zero, 1f",
        "nop",
        "break 0x7",
        "1:",
        "addiu $at, $zero, -1",
        "bne $t7, $at, 2f",
        "lui $at, 0x8000",
        "bne $t8, $at, 2f",
        "nop",
        "break 0x6",
        "2:",
        "lui $at, 0x60",
        "or $s0, $a2, $zero",
        "addiu $s4, $t9, 1",
        "mflo $s3",
        "nop",
        "nop",
        "multu $a2, $s3",
        "mflo $s2",
        "addu $s2, $s2, $at",
        "slt $at, $t9, $a2",
        "bne $at, $zero, 4f",
        "lw $ra, 60($sp)",
        "3:",
        "lw $t0, 0($s1)",
        "lw $a0, 4($s1)",
        "lw $t9, 4($t0)",
        "sra $a1, $s2, 0x10",
        "jalr $t9",
        "nop",
        "lw $a0, 4($s1)",
        "sw $s0, 16($sp)",
        "lw $t1, 0($s1)",
        "or $a1, $s5, $zero",
        "lw $t9, 12($t1)",
        "or $a2, $s0, $zero",
        "jalr $t9",
        "or $a3, $s6, $zero",
        "addiu $s0, $s0, 1",
        "bne $s4, $s0, 3b",
        "addu $s2, $s2, $s3",
        "lw $ra, 60($sp)",
        "4:",
        "lw $s0, 32($sp)",
        "lw $s1, 36($sp)",
        "lw $s2, 40($sp)",
        "lw $s3, 44($sp)",
        "lw $s4, 48($sp)",
        "lw $s5, 52($sp)",
        "lw $s6, 56($sp)",
        "jr $ra",
        "addiu $sp, $sp, 64",
    )
}

/// `(g, c, font)`: draws the glyph for byte `c` of `font` through the operation at +24 and returns its width; a byte below 7 uses font 1 and its own value as the index, and a byte below the font's first glyph returns 0. SGI's instructions: the glyph descriptor is built in the frame.
#[unsafe(export_name = "rb_fn_51684")]
#[unsafe(link_section = ".text.fn_51684")]
#[unsafe(naked)]
pub unsafe extern "C" fn draw_char() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -64",
        "andi $t6, $a1, 0xff",
        "slti $at, $t6, 7",
        "sw $ra, 20($sp)",
        "sw $a1, 68($sp)",
        "sw $a2, 72($sp)",
        "or $a3, $a0, $zero",
        "bne $at, $zero, 2f",
        "or $v1, $t6, $zero",
        "andi $t7, $t6, 0x80",
        "beq $t7, $zero, 1f",
        "addiu $a0, $zero, 32",
        "beq $zero, $zero, 1f",
        "addiu $a0, $zero, 66",
        "1:",
        "subu $a2, $v1, $a0",
        "bgez $a2, 3f",
        "lw $t0, 72($sp)",
        "beq $zero, $zero, 5f",
        "or $v0, $zero, $zero",
        "2:",
        "addiu $t8, $zero, 1",
        "sw $t8, 72($sp)",
        "or $a2, $v1, $zero",
        "lw $t0, 72($sp)",
        "3:",
        "lw $t9, 8($a3)",
        "sll $t1, $t0, 0x2",
        "subu $t1, $t1, $t0",
        "sll $t1, $t1, 0x2",
        "addu $v0, $t9, $t1",
        "lw $t2, 4($v0)",
        "sll $t3, $a2, 0x3",
        "addu $v1, $t2, $t3",
        "lh $t5, 0($v1)",
        "lw $t4, 0($v0)",
        "sll $t6, $t5, 0x1",
        "addu $t7, $t4, $t6",
        "sw $t7, 40($sp)",
        "lbu $t8, 2($v1)",
        "addiu $a1, $sp, 40",
        "sh $t8, 44($sp)",
        "lbu $t0, 3($v1)",
        "lh $t4, 44($sp)",
        "sh $t0, 46($sp)",
        "lb $t9, 4($v1)",
        "addiu $t6, $t4, 15",
        "negu $t1, $t9",
        "sh $t1, 48($sp)",
        "lb $t2, 5($v1)",
        "nop",
        "negu $t3, $t2",
        "sh $t3, 50($sp)",
        "lh $t5, 6($v1)",
        "sh $zero, 54($sp)",
        "sh $t5, 52($sp)",
        "bgez $t6, 4f",
        "sra $t7, $t6, 0x4",
        "addiu $at, $t6, 15",
        "sra $t7, $at, 0x4",
        "4:",
        "sh $t7, 56($sp)",
        "lw $a0, 4($a3)",
        "sw $v1, 60($sp)",
        "lw $t8, 0($a3)",
        "nop",
        "lw $t9, 24($t8)",
        "nop",
        "jalr $t9",
        "nop",
        "lw $v1, 60($sp)",
        "nop",
        "lh $v0, 6($v1)",
        "nop",
        "5:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 64",
        "jr $ra",
        "nop",
    )
}
