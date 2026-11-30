//! Work package z: 25 leaf routines no slice runs (docs/research/specs/spec-ip24prom-z.md).
//! Rust only where it keeps SGI's frame and stored words (ip22/prom/README.md); the rest is SGI's own instructions in `naked_asm`.

use core::arch::naked_asm;

use crate::hw::{rd32, wr32};

/// One `nop` of padding before `0x06660`; no caller. SGI's instruction kept so the word stays put.
#[unsafe(export_name = "rb_fn_0665c")]
#[unsafe(link_section = ".text.fn_0665c")]
#[unsafe(naked)]
pub unsafe extern "C" fn pad_nop_0665c() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "nop",
    )
}

/// Two `nop`s of padding before `0x07270`; no caller. SGI's instructions kept.
#[unsafe(export_name = "rb_fn_07268")]
#[unsafe(link_section = ".text.fn_07268")]
#[unsafe(naked)]
pub unsafe extern "C" fn pad_nops_07268() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "nop",
        "nop",
    )
}

/// Three `nop`s of padding before `0x08230`; no caller. SGI's instructions kept.
#[unsafe(export_name = "rb_fn_08224")]
#[unsafe(link_section = ".text.fn_08224")]
#[unsafe(naked)]
pub unsafe extern "C" fn pad_nops_08224() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "nop",
        "nop",
        "nop",
    )
}

/// Three `nop`s of padding before `0x08420`; no caller. SGI's instructions kept.
#[unsafe(export_name = "rb_fn_08414")]
#[unsafe(link_section = ".text.fn_08414")]
#[unsafe(naked)]
pub unsafe extern "C" fn pad_nops_08414() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "nop",
        "nop",
        "nop",
    )
}

/// Three `nop`s of padding before `0x08710`; no caller. SGI's instructions kept.
#[unsafe(export_name = "rb_fn_08704")]
#[unsafe(link_section = ".text.fn_08704")]
#[unsafe(naked)]
pub unsafe extern "C" fn pad_nops_08704() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "nop",
        "nop",
        "nop",
    )
}

/// `(a, r, s, c, e, m, k)`: stores `e` at `r` and `a` at +0x804 of the block the word at `0xa8740d60` points to; returns 0 when the word at `s` equals `(e & m) << k`, else 1. SGI's instructions: `c` goes to the caller's slot and the expected value is a frame word.
#[unsafe(export_name = "rb_fn_089f8")]
#[unsafe(link_section = ".text.fn_089f8")]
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
#[unsafe(export_name = "rb_fn_08a54")]
#[unsafe(link_section = ".text.fn_08a54")]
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

/// `(argc, argv)`: prints the usage text and returns 1 unless `argc` is 2 and `argv[1]` parses to 0 to 3; below 2 clears the word at `0xa8740c60`; then `0x0adf4(mode)` and returns 0. SGI's instructions: three `nop`s open the range, and the frame keeps `argv` and the parsed value.
#[unsafe(export_name = "rb_fn_09994")]
#[unsafe(link_section = ".text.fn_09994")]
#[unsafe(naked)]
pub unsafe extern "C" fn led_command() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "nop",
        "nop",
        "nop",
        "addiu $sp, $sp, -32",
        "sw $a0, 32($sp)",
        "lw $t8, 32($sp)",
        "lui $t7, 0x9fc5",
        "addiu $t6, $zero, -1",
        "addiu $t7, $t7, -16352",
        "addiu $at, $zero, 2",
        "sw $ra, 20($sp)",
        "sw $a1, 36($sp)",
        "sw $t6, 28($sp)",
        "beq $t8, $at, 1f",
        "sw $t7, 24($sp)",
        "jal fn_3cac0",
        "or $a0, $t7, $zero",
        "beq $zero, $zero, 5f",
        "addiu $v0, $zero, 1",
        "1:",
        "lw $t9, 36($sp)",
        "addiu $a1, $sp, 28",
        "lw $a0, 4($t9)",
        "jal fn_42710",
        "nop",
        "lw $t0, 28($sp)",
        "nop",
        "bltz $t0, 2f",
        "slti $at, $t0, 4",
        "bne $at, $zero, 3f",
        "nop",
        "2:",
        "lw $a0, 24($sp)",
        "jal fn_3cac0",
        "nop",
        "beq $zero, $zero, 5f",
        "addiu $v0, $zero, 1",
        "3:",
        "lw $t1, 28($sp)",
        "nop",
        "slti $at, $t1, 2",
        "beq $at, $zero, 4f",
        "lui $at, 0xa874",
        "sw $zero, 3168($at)",
        "4:",
        "lw $a0, 28($sp)",
        "jal fn_0adf4",
        "nop",
        "or $v0, $zero, $zero",
        "5:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// Polls bit 6 of the word at `0xbfa0204c` with `0x10ab8(1)` between reads, up to 500,000 passes; on a timeout prints the words at `0xbfa02034` and `0xbfa0204c`, clears the word at `0xbfa02044` and returns 1, else 0. SGI's instructions: result and pass count are frame words.
#[unsafe(export_name = "rb_fn_09d28")]
#[unsafe(link_section = ".text.fn_09d28")]
#[unsafe(naked)]
pub unsafe extern "C" fn wait_vdma_idle() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "sw $zero, 24($sp)",
        "sw $zero, 28($sp)",
        "1:",
        "lui $t6, 0xbfa0",
        "lw $t7, 8268($t6)",
        "nop",
        "andi $t8, $t7, 0x40",
        "beq $t8, $zero, 2f",
        "nop",
        "jal fn_10ab8",
        "addiu $a0, $zero, 1",
        "lw $t9, 28($sp)",
        "lui $at, 0x7",
        "ori $at, $at, 0xa120",
        "addiu $t0, $t9, 1",
        "slt $at, $t0, $at",
        "bne $at, $zero, 1b",
        "sw $t0, 28($sp)",
        "2:",
        "lw $t1, 28($sp)",
        "lui $at, 0x7",
        "ori $at, $at, 0xa120",
        "bne $t1, $at, 3f",
        "nop",
        "addiu $t2, $zero, 1",
        "sw $t2, 24($sp)",
        "lui $t3, 0xbfa0",
        "lw $t4, 8260($t3)",
        "lui $t5, 0xbfa0",
        "sw $t4, 28($sp)",
        "sw $zero, 8260($t5)",
        "lui $t6, 0xbfa0",
        "lui $t7, 0xbfa0",
        "lw $a2, 8268($t7)",
        "lw $a1, 8244($t6)",
        "lui $a0, 0x9fc5",
        "jal fn_3cac0",
        "addiu $a0, $a0, -15832",
        "3:",
        "lw $ra, 20($sp)",
        "lw $v0, 24($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// Saves the word at `0xa0001014` and Status in `0xa8740d74` and `0xa8740d78`, stores `0x9fc0a5dc` at `0xa0001014` and sets Status bits 10 and 0. SGI's instructions: Status goes through `0x3e240` and `0x3e250` and the return address is saved.
#[unsafe(export_name = "rb_fn_0a098")]
#[unsafe(link_section = ".text.fn_0a098")]
#[unsafe(naked)]
pub unsafe extern "C" fn hook_exceptions_on() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $t6, 0xa000",
        "lw $t7, 4116($t6)",
        "lui $at, 0xa874",
        "jal fn_3e240",
        "sw $t7, 3444($at)",
        "lui $at, 0xa874",
        "lui $t8, 0x9fc1",
        "sw $v0, 3448($at)",
        "addiu $t8, $t8, -23076",
        "lui $t9, 0xa000",
        "sw $t8, 4116($t9)",
        "lui $a0, 0xa874",
        "lw $a0, 3448($a0)",
        "nop",
        "ori $t0, $a0, 0x400",
        "or $a0, $t0, $zero",
        "ori $t1, $a0, 0x1",
        "jal fn_3e250",
        "or $a0, $t1, $zero",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Restores the word at `0xa0001014` and Status from the words `0x0a098` saved. SGI's instructions: the first load sits before the frame is made.
#[unsafe(export_name = "rb_fn_0a0fc")]
#[unsafe(link_section = ".text.fn_0a0fc")]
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
        "jal fn_3e250",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Stores 1 in the word at `0xa8740d70`. SGI's instructions: the value is made before the address and the store sits in the return's delay slot, four words where Rust needs five.
#[unsafe(export_name = "rb_fn_0a134")]
#[unsafe(link_section = ".text.fn_0a134")]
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

/// `(va, len, page, table, mode)`: after `len` bytes at `va` span at most 1,024 pages inside one 4 MiB window and `table` is page aligned, clears the 4 KiB `table` and writes `(page++ << 6) | f` for each page, `f` by `mode` (2: 5, 3: 3, 4: 3 with 128 added to the first page number, else 7); returns 1 on a refused span, else 0. SGI's instructions: the mode is a `jr` through the table at `0x9fc4c404` and the loop state is in frame words.
#[unsafe(export_name = "rb_fn_0a144")]
#[unsafe(link_section = ".text.fn_0a144")]
#[unsafe(naked)]
pub unsafe extern "C" fn build_vdma_page_table() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -40",
        "sw $a0, 40($sp)",
        "lw $t7, 40($sp)",
        "sw $a1, 44($sp)",
        "lw $t9, 44($sp)",
        "andi $t8, $t7, 0xfff",
        "addu $t0, $t8, $t9",
        "addiu $t1, $t0, 4095",
        "srl $t2, $t1, 0xc",
        "addiu $t6, $zero, 1",
        "slti $at, $t2, 1025",
        "sw $ra, 20($sp)",
        "sw $a2, 48($sp)",
        "sw $a3, 52($sp)",
        "sw $t6, 28($sp)",
        "bne $at, $zero, 1f",
        "sw $t2, 36($sp)",
        "beq $zero, $zero, 12f",
        "addiu $v0, $zero, 1",
        "1:",
        "lw $t3, 40($sp)",
        "lw $t5, 44($sp)",
        "lui $at, 0xffc0",
        "addu $t6, $t3, $t5",
        "addiu $t7, $t6, -1",
        "and $t8, $t7, $at",
        "and $t4, $t3, $at",
        "beq $t4, $t8, 2f",
        "nop",
        "beq $zero, $zero, 12f",
        "addiu $v0, $zero, 1",
        "2:",
        "lw $t9, 52($sp)",
        "nop",
        "andi $t0, $t9, 0xfff",
        "beq $t0, $zero, 3f",
        "nop",
        "beq $zero, $zero, 12f",
        "addiu $v0, $zero, 1",
        "3:",
        "lw $a0, 52($sp)",
        "jal fn_3df58",
        "addiu $a1, $zero, 4096",
        "lw $t1, 56($sp)",
        "nop",
        "sltiu $at, $t1, 6",
        "beq $at, $zero, 4f",
        "nop",
        "sll $t1, $t1, 0x2",
        "lui $at, 0x9fc5",
        "addu $at, $at, $t1",
        "lw $t1, -15356($at)",
        "nop",
        "jr $t1",
        "nop",
        "4:",
        "lw $t3, 40($sp)",
        "lui $at, 0x3f",
        "ori $at, $at, 0xffff",
        "and $t5, $t3, $at",
        "lw $t2, 52($sp)",
        "srl $t6, $t5, 0xc",
        "lw $t8, 36($sp)",
        "sll $t7, $t6, 0x2",
        "addu $t4, $t2, $t7",
        "blez $t8, 11f",
        "sw $t4, 32($sp)",
        "5:",
        "lw $t9, 48($sp)",
        "lw $t3, 32($sp)",
        "sll $t0, $t9, 0x6",
        "ori $t1, $t0, 0x7",
        "sw $t1, 0($t3)",
        "lw $t4, 48($sp)",
        "lw $t2, 32($sp)",
        "lw $t5, 36($sp)",
        "addiu $t8, $t4, 1",
        "addiu $t7, $t2, 4",
        "addiu $t6, $t5, -1",
        "sw $t6, 36($sp)",
        "sw $t7, 32($sp)",
        "bgtz $t6, 5b",
        "sw $t8, 48($sp)",
        "beq $zero, $zero, 11f",
        "nop",
        "lw $t0, 40($sp)",
        "lui $at, 0x3f",
        "ori $at, $at, 0xffff",
        "and $t1, $t0, $at",
        "lw $t9, 52($sp)",
        "srl $t3, $t1, 0xc",
        "lw $t7, 36($sp)",
        "sll $t5, $t3, 0x2",
        "addu $t2, $t9, $t5",
        "blez $t7, 11f",
        "sw $t2, 32($sp)",
        "6:",
        "lw $t4, 48($sp)",
        "lw $t0, 32($sp)",
        "sll $t8, $t4, 0x6",
        "ori $t6, $t8, 0x5",
        "sw $t6, 0($t0)",
        "lw $t2, 48($sp)",
        "lw $t9, 32($sp)",
        "lw $t1, 36($sp)",
        "addiu $t7, $t2, 1",
        "addiu $t5, $t9, 4",
        "addiu $t3, $t1, -1",
        "sw $t3, 36($sp)",
        "sw $t5, 32($sp)",
        "bgtz $t3, 6b",
        "sw $t7, 48($sp)",
        "beq $zero, $zero, 11f",
        "nop",
        "lw $t8, 40($sp)",
        "lui $at, 0x3f",
        "ori $at, $at, 0xffff",
        "and $t6, $t8, $at",
        "lw $t4, 52($sp)",
        "srl $t0, $t6, 0xc",
        "lw $t5, 36($sp)",
        "sll $t1, $t0, 0x2",
        "addu $t9, $t4, $t1",
        "blez $t5, 11f",
        "sw $t9, 32($sp)",
        "7:",
        "lw $t2, 48($sp)",
        "lw $t8, 32($sp)",
        "sll $t7, $t2, 0x6",
        "ori $t3, $t7, 0x3",
        "sw $t3, 0($t8)",
        "lw $t9, 48($sp)",
        "lw $t4, 32($sp)",
        "lw $t6, 36($sp)",
        "addiu $t5, $t9, 1",
        "addiu $t1, $t4, 4",
        "addiu $t0, $t6, -1",
        "sw $t0, 36($sp)",
        "sw $t1, 32($sp)",
        "bgtz $t0, 7b",
        "sw $t5, 48($sp)",
        "beq $zero, $zero, 11f",
        "nop",
        "lw $t7, 40($sp)",
        "lui $at, 0x3f",
        "ori $at, $at, 0xffff",
        "and $t3, $t7, $at",
        "lw $t2, 52($sp)",
        "srl $t8, $t3, 0xc",
        "lw $t1, 36($sp)",
        "sll $t6, $t8, 0x2",
        "addu $t4, $t2, $t6",
        "blez $t1, 11f",
        "sw $t4, 32($sp)",
        "8:",
        "lw $t9, 28($sp)",
        "nop",
        "beq $t9, $zero, 9f",
        "nop",
        "lw $t5, 48($sp)",
        "lw $t8, 32($sp)",
        "addiu $t0, $t5, 128",
        "sll $t7, $t0, 0x6",
        "ori $t3, $t7, 0x3",
        "sw $t3, 0($t8)",
        "beq $zero, $zero, 10f",
        "sw $zero, 28($sp)",
        "9:",
        "lw $t2, 48($sp)",
        "lw $t1, 32($sp)",
        "sll $t6, $t2, 0x6",
        "ori $t4, $t6, 0x3",
        "sw $t4, 0($t1)",
        "10:",
        "lw $t9, 36($sp)",
        "lw $t0, 32($sp)",
        "lw $t3, 48($sp)",
        "addiu $t5, $t9, -1",
        "addiu $t7, $t0, 4",
        "addiu $t8, $t3, 1",
        "sw $t8, 48($sp)",
        "sw $t7, 32($sp)",
        "bgtz $t5, 8b",
        "sw $t5, 36($sp)",
        "11:",
        "or $v0, $zero, $zero",
        "12:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 40",
        "jr $ra",
        "nop",
    )
}

/// Clears the eight words at `0xbfa00184`, `0xbfa0018c` ... `0xbfa001bc`.
#[unsafe(export_name = "rb_fn_0a450")]
#[unsafe(link_section = ".text.fn_0a450")]
#[inline(never)]
pub unsafe extern "C" fn clear_translation_entries() {
    let mut i = 0;
    while i < 8 {
        unsafe { wr32(0xbfa0_0184 + 8 * i, 0) };
        i += 1;
    }
}

/// `(x, tag, addr, flag)`: stores `tag & 0xffe00000` at `0xbfa00184` and `(addr & 0x1fffffff) >> 12 << 6`, plus 2 when `flag` is not zero, at `0xbfa0018c`. SGI's instructions: `x` is spilled to the caller's slot and the first store sits in a branch delay slot.
#[unsafe(export_name = "rb_fn_0a494")]
#[unsafe(link_section = ".text.fn_0a494")]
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
#[unsafe(export_name = "rb_fn_0a5b8")]
#[unsafe(link_section = ".text.fn_0a5b8")]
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
#[unsafe(export_name = "rb_fn_0a5cc")]
#[unsafe(link_section = ".text.fn_0a5cc")]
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
#[unsafe(export_name = "rb_fn_0a83c")]
#[unsafe(link_section = ".text.fn_0a83c")]
#[inline(never)]
pub unsafe extern "C" fn eeprom_select() {
    unsafe {
        wr32(0xbfa0_0034, 0);
        wr32(0xbfa0_0034, 2);
        wr32(0xbfa0_0034, 6);
    }
}

/// Reads the word at `0xbfa00034`, writes it back with bit 2 clear, then bit 1 also clear, then bit 2 set again.
#[unsafe(export_name = "rb_fn_0a864")]
#[unsafe(link_section = ".text.fn_0a864")]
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
#[unsafe(export_name = "rb_fn_0a89c")]
#[unsafe(link_section = ".text.fn_0a89c")]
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
#[unsafe(export_name = "rb_fn_0af44")]
#[unsafe(link_section = ".text.fn_0af44")]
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
        "jal fn_0aea4",
        "or $a0, $s0, $zero",
        "beq $v0, $zero, 2f",
        "or $s1, $v0, $zero",
        "jal fn_0af00",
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

/// Stores 512 at `0xbfa00004`, calls `0x0ea90()` to make it land, then loops for ever; the words after the loop are dead. SGI's instructions: the frame and the dead epilogue stay as built.
#[unsafe(export_name = "rb_fn_0b594")]
#[unsafe(link_section = ".text.fn_0b594")]
#[unsafe(naked)]
pub unsafe extern "C" fn reset_and_hang() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "addiu $t6, $zero, 512",
        "lui $t7, 0xbfa0",
        "jal fn_0ea90",
        "sw $t6, 4($t7)",
        "1:",
        "beq $zero, $zero, 1b",
        "nop",
        "nop",
        "nop",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(flags, n)`: with `s = 0x0afe4()`, for each of bits 0 to 3 of `flags` that is set calls `0x3cac0(<format at 0x9fc4c79c + 4*bit>, w)`, `w` the word `bit` of 16-byte entry `n` of the table at `0x9fc6e3ac` (`s` not zero) or `0x9fc6e3dc` (zero). SGI's instructions: `s` is a frame word across each call and the last `ra` reload sits in a branch delay slot.
#[unsafe(export_name = "rb_fn_0b5d0")]
#[unsafe(link_section = ".text.fn_0b5d0")]
#[unsafe(naked)]
pub unsafe extern "C" fn print_option_flags() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "sw $a0, 32($sp)",
        "jal fn_0afe4",
        "sw $a1, 36($sp)",
        "lw $t6, 32($sp)",
        "lw $a2, 36($sp)",
        "andi $t7, $t6, 0x1",
        "beq $t7, $zero, 3f",
        "or $v1, $v0, $zero",
        "beq $v0, $zero, 1f",
        "lui $a0, 0x9fc5",
        "sll $t8, $a2, 0x4",
        "lui $a1, 0x9fc7",
        "addu $a1, $a1, $t8",
        "lw $a1, -7252($a1)",
        "beq $zero, $zero, 2f",
        "nop",
        "1:",
        "sll $t9, $a2, 0x4",
        "lui $a1, 0x9fc7",
        "addu $a1, $a1, $t9",
        "lw $a1, -7204($a1)",
        "nop",
        "2:",
        "addiu $a0, $a0, -14436",
        "jal fn_3cac0",
        "sw $v1, 28($sp)",
        "lw $v1, 28($sp)",
        "lw $a2, 36($sp)",
        "nop",
        "3:",
        "lw $t0, 32($sp)",
        "lui $a0, 0x9fc5",
        "andi $t1, $t0, 0x2",
        "beq $t1, $zero, 6f",
        "addiu $a0, $a0, -14432",
        "beq $v1, $zero, 4f",
        "sll $v0, $a2, 0x4",
        "lui $a1, 0x9fc7",
        "addu $a1, $a1, $v0",
        "lw $a1, -7248($a1)",
        "beq $zero, $zero, 5f",
        "nop",
        "4:",
        "lui $a1, 0x9fc7",
        "addu $a1, $a1, $v0",
        "lw $a1, -7200($a1)",
        "nop",
        "5:",
        "jal fn_3cac0",
        "sw $v1, 28($sp)",
        "lw $v1, 28($sp)",
        "lw $a2, 36($sp)",
        "nop",
        "6:",
        "lw $t2, 32($sp)",
        "lui $a0, 0x9fc5",
        "andi $t3, $t2, 0x4",
        "beq $t3, $zero, 9f",
        "addiu $a0, $a0, -14428",
        "beq $v1, $zero, 7f",
        "sll $v0, $a2, 0x4",
        "lui $a1, 0x9fc7",
        "addu $a1, $a1, $v0",
        "lw $a1, -7244($a1)",
        "beq $zero, $zero, 8f",
        "nop",
        "7:",
        "lui $a1, 0x9fc7",
        "addu $a1, $a1, $v0",
        "lw $a1, -7196($a1)",
        "nop",
        "8:",
        "jal fn_3cac0",
        "sw $v1, 28($sp)",
        "lw $v1, 28($sp)",
        "lw $a2, 36($sp)",
        "nop",
        "9:",
        "lw $t4, 32($sp)",
        "lui $a0, 0x9fc5",
        "andi $t5, $t4, 0x8",
        "beq $t5, $zero, 12f",
        "lw $ra, 20($sp)",
        "beq $v1, $zero, 10f",
        "sll $v0, $a2, 0x4",
        "lui $a1, 0x9fc7",
        "addu $a1, $a1, $v0",
        "lw $a1, -7240($a1)",
        "beq $zero, $zero, 11f",
        "nop",
        "10:",
        "lui $a1, 0x9fc7",
        "addu $a1, $a1, $v0",
        "lw $a1, -7192($a1)",
        "nop",
        "11:",
        "jal fn_3cac0",
        "addiu $a0, $a0, -14424",
        "lw $ra, 20($sp)",
        "12:",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// `(s)`: calls `0x20388(c)` for each byte `c` of the NUL-terminated string `s`. SGI's instructions: `s0` and `s1` are saved and hold the byte and the pointer.
#[unsafe(export_name = "rb_fn_0be38")]
#[unsafe(link_section = ".text.fn_0be38")]
#[unsafe(naked)]
pub unsafe extern "C" fn put_string() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 28($sp)",
        "sw $s1, 24($sp)",
        "sw $s0, 20($sp)",
        "lbu $s0, 0($a0)",
        "or $s1, $a0, $zero",
        "beq $s0, $zero, 2f",
        "andi $a0, $s0, 0xff",
        "1:",
        "jal fn_20388",
        "addiu $s1, $s1, 1",
        "lbu $s0, 0($s1)",
        "nop",
        "bne $s0, $zero, 1b",
        "andi $a0, $s0, 0xff",
        "2:",
        "lw $ra, 28($sp)",
        "lw $s0, 20($sp)",
        "lw $s1, 24($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// Returns 17.
#[unsafe(export_name = "rb_fn_0bf1c")]
#[unsafe(link_section = ".text.fn_0bf1c")]
#[inline(never)]
pub unsafe extern "C" fn const_17() -> u32 {
    17
}
