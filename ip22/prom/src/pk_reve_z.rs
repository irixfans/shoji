//! Rev E work package z: the 13 functions of `pk_z.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

use crate::hw::{rd32, wr32};

/// `(a, r, s, c, e, m, k)`: stores `e` at `r` and `a` at +0x804 of the block the word at `0xa8740d60` points to; returns 0 when the word at `s` equals `(e & m) << k`, else 1. SGI's instructions: `c` goes to the caller's slot and the expected value is a frame word.
#[unsafe(export_name = "rb_fn_09508")]
#[unsafe(link_section = ".text.fn_09508")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_and_check_field() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -8",
        "lw $t6, 24($sp)",
        "sw $a3, 20($sp)",
        "lui $t7, 0xa874",
        "sw $t6, 0($a1)",
        "lw $t7, 3424($t7)",
        "nop",
        "sw $a0, 2052($t7)",
        "lw $t8, 0($a2)",
        "lw $t0, 28($sp)",
        "lw $t9, 24($sp)",
        "lw $t2, 32($sp)",
        "sw $t8, 0($sp)",
        "lw $t4, 0($sp)",
        "and $t1, $t9, $t0",
        "sllv $t3, $t1, $t2",
        "beq $t4, $t3, 1f",
        "sw $t3, 4($sp)",
        "beq $zero, $zero, 2f",
        "addiu $v0, $zero, 1",
        "1:",
        "or $v0, $zero, $zero",
        "2:",
        "jr $ra",
        "addiu $sp, $sp, 8",
    )
}

/// `(a, r, c, v, n)`: stores `v` at `r` and `a` at +0x804 of the block the word at `0xa8740d60` points to; returns 0 when the word at `r` reads back as `v` in sign-and-magnitude over `n` bits, else 1. SGI's instructions: the masks are frame words and `c` goes to the caller's slot.
#[unsafe(export_name = "rb_fn_09564")]
#[unsafe(link_section = ".text.fn_09564")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_and_check_sign_magnitude() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -16",
        "lw $t6, 32($sp)",
        "addiu $t8, $zero, 1",
        "addiu $t7, $t6, 31",
        "sllv $t9, $t8, $t7",
        "addiu $t0, $t9, -1",
        "sw $a2, 24($sp)",
        "sw $t9, 8($sp)",
        "sw $t0, 4($sp)",
        "sw $a3, 0($a1)",
        "lui $t1, 0xa874",
        "lw $t1, 3424($t1)",
        "lui $at, 0x8000",
        "and $t2, $a3, $at",
        "beq $t2, $zero, 1f",
        "sw $a0, 2052($t1)",
        "lw $t4, 4($sp)",
        "lw $t6, 8($sp)",
        "negu $t3, $a3",
        "and $t5, $t3, $t4",
        "or $t8, $t6, $t5",
        "beq $zero, $zero, 2f",
        "sw $t8, 12($sp)",
        "1:",
        "lw $t7, 8($sp)",
        "lw $t0, 4($sp)",
        "nor $t9, $t7, $zero",
        "and $t1, $a3, $t0",
        "and $t2, $t9, $t1",
        "sw $t2, 12($sp)",
        "2:",
        "lw $t3, 0($a1)",
        "lw $t4, 12($sp)",
        "nop",
        "beq $t3, $t4, 3f",
        "nop",
        "beq $zero, $zero, 4f",
        "addiu $v0, $zero, 1",
        "3:",
        "or $v0, $zero, $zero",
        "4:",
        "jr $ra",
        "addiu $sp, $sp, 16",
    )
}

/// Restores the word at `0xa0001014` and Status from the words `0x0a098` saved. SGI's instructions: the first load sits before the frame is made.
#[unsafe(export_name = "rb_fn_0aaac")]
#[unsafe(link_section = ".text.fn_0aaac")]
#[unsafe(naked)]
pub unsafe extern "C" fn hook_exceptions_off() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t6, 0xa874",
        "lw $t6, 3444($t6)",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $t7, 0xa000",
        "lui $a0, 0xa874",
        "sw $t6, 4116($t7)",
        "lw $a0, 3448($a0)",
        "jal fn_464d0",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Stores 1 in the word at `0xa8740d70`. SGI's instructions: the value is made before the address and the store sits in the return's delay slot, four words where Rust needs five.
#[unsafe(export_name = "rb_fn_0aae4")]
#[unsafe(link_section = ".text.fn_0aae4")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_flag_0d70() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $t6, $zero, 1",
        "lui $at, 0xa874",
        "jr $ra",
        "sw $t6, 3440($at)",
    )
}

/// Clears the eight words at `0xbfa00184`, `0xbfa0018c` ... `0xbfa001bc`.
#[unsafe(export_name = "rb_fn_0ae00")]
#[unsafe(link_section = ".text.fn_0ae00")]
#[inline(never)]
pub unsafe extern "C" fn clear_translation_entries() {
    let mut i = 0;
    while i < 8 {
        unsafe { wr32(0xbfa0_0184 + 8 * i, 0) };
        i += 1;
    }
}

/// `(x, tag, addr, flag)`: stores `tag & 0xffe00000` at `0xbfa00184` and `(addr & 0x1fffffff) >> 12 << 6`, plus 2 when `flag` is not zero, at `0xbfa0018c`. SGI's instructions: `x` is spilled to the caller's slot and the first store sits in a branch delay slot.
#[unsafe(export_name = "rb_fn_0ae44")]
#[unsafe(link_section = ".text.fn_0ae44")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_translation_entry() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0xffe0",
        "sw $a0, 0($sp)",
        "and $t6, $a1, $at",
        "lui $t7, 0xbfa0",
        "beq $a3, $zero, 1f",
        "sw $t6, 388($t7)",
        "lui $at, 0x1fff",
        "ori $at, $at, 0xffff",
        "and $t8, $a2, $at",
        "srl $t9, $t8, 0xc",
        "sll $t0, $t9, 0x6",
        "ori $t1, $t0, 0x2",
        "lui $t2, 0xbfa0",
        "beq $zero, $zero, 2f",
        "sw $t1, 396($t2)",
        "1:",
        "lui $at, 0x1fff",
        "ori $at, $at, 0xffff",
        "and $t3, $a2, $at",
        "srl $t4, $t3, 0xc",
        "sll $t5, $t4, 0x6",
        "lui $t6, 0xbfa0",
        "sw $t5, 396($t6)",
        "2:",
        "jr $ra",
        "nop",
    )
}

/// Writes the argument to Context (CP0 register 4). SGI's instructions: the `nop` hazard words around the `mtc0` are the behaviour.
#[unsafe(export_name = "rb_fn_0af68")]
#[unsafe(link_section = ".text.fn_0af68")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_context() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "nop",
        "nop",
        "mtc0 $a0, $4",
        "jr $ra",
        "nop",
    )
}

/// Writes the argument to EntryLo0 (CP0 register 2), then a random TLB entry with `tlbwr`. SGI's instructions: the `lui k0` in the return's delay slot is also the word `0x9fc0a5dc` that `0x0a098` hooks in, so it stays.
#[unsafe(export_name = "rb_fn_0af7c")]
#[unsafe(link_section = ".text.fn_0af7c")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_entrylo0_random() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mtc0 $a0, $2",
        "nop",
        "tlbwr",
        "jr $ra",
        "lui $k0, 0xa874",
    )
}

/// Writes 0, 2 and 6 to the word at `0xbfa00034` in turn: chip select, then clock.
#[unsafe(export_name = "rb_fn_01f2c")]
#[unsafe(link_section = ".text.fn_01f2c")]
#[inline(never)]
pub unsafe extern "C" fn eeprom_select() {
    unsafe {
        wr32(0xbfa0_0034, 0);
        wr32(0xbfa0_0034, 2);
        wr32(0xbfa0_0034, 6);
    }
}

/// Reads the word at `0xbfa00034`, writes it back with bit 2 clear, then bit 1 also clear, then bit 2 set again.
#[unsafe(export_name = "rb_fn_01f54")]
#[unsafe(link_section = ".text.fn_01f54")]
#[inline(never)]
pub unsafe extern "C" fn eeprom_deselect() {
    unsafe {
        let mut v = rd32(0xbfa0_0034);
        v &= !4;
        wr32(0xbfa0_0034, v);
        v &= !2;
        wr32(0xbfa0_0034, v);
        v |= 4;
        wr32(0xbfa0_0034, v);
    }
}

/// `(a, b)`: shifts the top bits of `a | (b << 5)` out, 11 of them from bit 15 down, through bit 3 of the word at `0xbfa00034`, each with bit 2 cleared and set again; clears bit 3 at the end. SGI's instructions: `addi` and the shifting delay slot.
#[unsafe(export_name = "rb_fn_01f8c")]
#[unsafe(link_section = ".text.fn_01f8c")]
#[unsafe(naked)]
pub unsafe extern "C" fn eeprom_shift_out() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t0, 0xbfa0",
        "ori $t0, $t0, 0x34",
        "lw $t1, 0($t0)",
        "addiu $t2, $zero, 11",
        "sll $a1, $a1, 0x5",
        "or $a0, $a0, $a1",
        "1:",
        "andi $a1, $a0, 0x8000",
        "addiu $at, $zero, -9",
        "and $t1, $t1, $at",
        "beq $a1, $zero, 2f",
        "nop",
        "ori $t1, $t1, 0x8",
        "2:",
        "sw $t1, 0($t0)",
        "addiu $at, $zero, -5",
        "and $t1, $t1, $at",
        "sw $t1, 0($t0)",
        "ori $t1, $t1, 0x4",
        "sw $t1, 0($t0)",
        "addi $t2, $t2, -1",
        "bne $t2, $zero, 1b",
        "sll $a0, $a0, 0x1",
        "addiu $at, $zero, -9",
        "and $t1, $t1, $at",
        "sw $t1, 0($t0)",
        "jr $ra",
        "nop",
    )
}

/// `(x)`: the first `i` below 3 whose size `0x0aea4(i)` is not zero and whose base `0x0af00(i)` is at most `x` with `x` below base plus size; -1 when none. SGI's instructions: `s0` to `s3` are saved and hold the bank, the size and `x`.
#[unsafe(export_name = "rb_fn_0b654")]
#[unsafe(link_section = ".text.fn_0b654")]
#[unsafe(naked)]
pub unsafe extern "C" fn find_bank_for_address() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -40",
        "sw $s3, 32($sp)",
        "sw $s2, 28($sp)",
        "sw $s0, 20($sp)",
        "or $s2, $a0, $zero",
        "sw $ra, 36($sp)",
        "sw $s1, 24($sp)",
        "or $s0, $zero, $zero",
        "addiu $s3, $zero, 3",
        "1:",
        "jal fn_0b5b4",
        "or $a0, $s0, $zero",
        "beq $v0, $zero, 2f",
        "or $s1, $v0, $zero",
        "jal fn_0b610",
        "or $a0, $s0, $zero",
        "sltu $at, $s2, $v0",
        "bne $at, $zero, 2f",
        "addu $t6, $v0, $s1",
        "sltu $at, $s2, $t6",
        "beq $at, $zero, 2f",
        "nop",
        "beq $zero, $zero, 3f",
        "or $v0, $s0, $zero",
        "2:",
        "addiu $s0, $s0, 1",
        "bne $s0, $s3, 1b",
        "nop",
        "addiu $v0, $zero, -1",
        "3:",
        "lw $ra, 36($sp)",
        "lw $s0, 20($sp)",
        "lw $s1, 24($sp)",
        "lw $s2, 28($sp)",
        "lw $s3, 32($sp)",
        "jr $ra",
        "addiu $sp, $sp, 40",
    )
}

/// Returns 17.
#[unsafe(export_name = "rb_fn_0c544")]
#[unsafe(link_section = ".text.fn_0c544")]
#[inline(never)]
pub unsafe extern "C" fn const_17() -> u32 {
    17
}
