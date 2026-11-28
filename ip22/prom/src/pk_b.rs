//! Work package b: the next small routines slice 1 runs (docs/research/specs/spec-ip24prom-b.md).
//! A frame, hazard slot, delay slot or `t9` return is each routine's behaviour, so most are SGI's instructions in `naked_asm`; `board_class` and `strcat` are Rust.

use core::arch::naked_asm;

use crate::hw::{rd8, rd32, wr8};

unsafe extern "C" {
    fn fn_01984(bank: u32, half: u32);
    fn fn_0b028() -> u32;
    fn fn_0cf58(c: u32) -> u32;
    fn fn_0d360(p: u32);
    fn fn_0be10(c: u32) -> u32;
    fn fn_0e69c();
    fn fn_01e00();
    fn fn_01e34();
    fn fn_01e68();
    fn fn_20388(c: u32) -> u32;
    fn fn_2ca38(p: u32, n: u32) -> u32;
}

/// Calls `fn_0d360` with the address of a local, then returns the word at `0xa8741330`.
#[unsafe(export_name = "rb_fn_0dc14")]
#[unsafe(link_section = ".text.fn_0dc14")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_after_0d360() -> u32 {
    naked_asm!(
        ".set noreorder",
        "addiu $sp, $sp, -40",
        "sw $ra, 20($sp)",
        "jal fn_0d360",
        "addiu $a0, $sp, 24",
        "lw $ra, 20($sp)",
        "lui $v0, 0xa874",
        "lw $v0, 4912($v0)",
        "jr $ra",
        "addiu $sp, $sp, 40",
    )
}

/// Calls `fn_20388` with the low byte of its argument; the argument is also stored in the caller's home slot.
#[unsafe(export_name = "rb_fn_0be10")]
#[unsafe(link_section = ".text.fn_0be10")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_20388_low_byte(_c: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "andi $t6, $a0, 0xff",
        "jal fn_20388",
        "move $a0, $t6",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// If `fn_0cf58(c)` is nonzero, returns `fn_2ca38(&low byte of c in the frame, 1)`; else `fn_0be10(low byte of c)`.
#[unsafe(export_name = "rb_fn_34d9c")]
#[unsafe(link_section = ".text.fn_34d9c")]
#[unsafe(naked)]
pub unsafe extern "C" fn put_char(_c: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_0cf58",
        "sw $a0, 24($sp)",
        "beqz $v0, 1f",
        "addiu $a0, $sp, 27",
        "jal fn_2ca38",
        "li $a1, 1",
        "b 2f",
        "lw $ra, 20($sp)",
        "1:",
        "lbu $a0, 27($sp)",
        "jal fn_0be10",
        "nop",
        "lw $ra, 20($sp)",
        "2:",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Index-store-tag with a zero tag over `[0x88000000, 0x88000000 + size)` in strides of `step`: the instruction cache.
#[unsafe(export_name = "rb_fn_0e5e8")]
#[unsafe(link_section = ".text.fn_0e5e8")]
#[unsafe(naked)]
pub unsafe extern "C" fn icache_clear_tags(_size: u32, _step: u32) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mtc0 $zero, $28",
        "mtc0 $zero, $29",
        "lui $t0, 0x8800",
        "addu $a0, $a0, $t0",
        "nop",
        "1:",
        "cache 0x8, 0($t0)",
        "addu $t0, $t0, $a1",
        "sltu $at, $t0, $a0",
        "bnez $at, 1b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// The same for the data cache.
#[unsafe(export_name = "rb_fn_0e618")]
#[unsafe(link_section = ".text.fn_0e618")]
#[unsafe(naked)]
pub unsafe extern "C" fn dcache_clear_tags(_size: u32, _step: u32) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mtc0 $zero, $28",
        "mtc0 $zero, $29",
        "lui $t0, 0x8800",
        "addu $a0, $a0, $t0",
        "nop",
        "1:",
        "cache 0x9, 0($t0)",
        "addu $t0, $t0, $a1",
        "sltu $at, $t0, $a0",
        "bnez $at, 1b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Fills the instruction cache from `[0x88000000, +size)` in strides of `step`, both words at `0xa87c7ad8`.
#[unsafe(export_name = "rb_fn_01e00")]
#[unsafe(link_section = ".text.fn_01e00")]
#[unsafe(naked)]
pub unsafe extern "C" fn icache_fill_range() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a0, 0xa87c",
        "lw $a0, 31448($a0)",
        "lui $v0, 0xa87c",
        "lui $t1, 0x8800",
        "lw $v0, 31452($v0)",
        "addu $a0, $a0, $t1",
        "1:",
        "cache 0x14, 0($t1)",
        "addu $t1, $t1, $v0",
        "sltu $at, $t1, $a0",
        "bnez $at, 1b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Loads one word per `step` over `[0x88000000, +size)`, both words at `0xa87c7ae0`.
#[unsafe(export_name = "rb_fn_01e34")]
#[unsafe(link_section = ".text.fn_01e34")]
#[unsafe(naked)]
pub unsafe extern "C" fn touch_range_a() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a0, 0xa87c",
        "lw $a0, 31456($a0)",
        "lui $v0, 0xa87c",
        "lui $t1, 0x8800",
        "lw $v0, 31460($v0)",
        "addu $a0, $a0, $t1",
        "1:",
        "lw $zero, 0($t1)",
        "addu $t1, $t1, $v0",
        "sltu $at, $t1, $a0",
        "bnez $at, 1b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// The same with the words at `0xa87c7ae8`.
#[unsafe(export_name = "rb_fn_01e68")]
#[unsafe(link_section = ".text.fn_01e68")]
#[unsafe(naked)]
pub unsafe extern "C" fn touch_range_b() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a0, 0xa87c",
        "lw $a0, 31464($a0)",
        "lui $v0, 0xa87c",
        "lui $t1, 0x8800",
        "lw $v0, 31468($v0)",
        "addu $a0, $a0, $t1",
        "1:",
        "lw $zero, 0($t1)",
        "addu $t1, $t1, $v0",
        "sltu $at, $t1, $a0",
        "bnez $at, 1b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_0e69c`, then the range routines (`fn_01e68` only if its size word is nonzero), then `fn_0e69c` again.
#[unsafe(export_name = "rb_fn_02830")]
#[unsafe(link_section = ".text.fn_02830")]
#[unsafe(naked)]
pub unsafe extern "C" fn prime_caches() {
    naked_asm!(
        ".set noreorder",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_0e69c",
        "nop",
        "lui $t6, 0xa87c",
        "lw $t6, 31464($t6)",
        "nop",
        "beqz $t6, 1f",
        "nop",
        "jal fn_01e68",
        "nop",
        "1:",
        "jal fn_01e34",
        "nop",
        "jal fn_01e00",
        "nop",
        "jal fn_0e69c",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Saves `ra`, `sp`, `s8` and `s0` to `s7` into the buffer at `a0` and returns 0 (a setjmp).
#[unsafe(export_name = "rb_fn_42030")]
#[unsafe(link_section = ".text.fn_42030")]
#[unsafe(naked)]
pub unsafe extern "C" fn save_context(_buf: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "sw $ra, 0($a0)",
        "sw $sp, 4($a0)",
        "sw $fp, 8($a0)",
        "sw $s0, 12($a0)",
        "sw $s1, 16($a0)",
        "sw $s2, 20($a0)",
        "sw $s3, 24($a0)",
        "sw $s4, 28($a0)",
        "sw $s5, 32($a0)",
        "sw $s6, 36($a0)",
        "sw $s7, 40($a0)",
        "jr $ra",
        "move $v0, $zero",
    )
}

/// Restores what `save_context` saved and returns to the saved `ra` with `v0 = value` (1 if `value` is 0).
#[unsafe(export_name = "rb_fn_42064")]
#[unsafe(link_section = ".text.fn_42064")]
#[unsafe(naked)]
pub unsafe extern "C" fn restore_context(_buf: u32, _value: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "lw $ra, 0($a0)",
        "lw $sp, 4($a0)",
        "lw $fp, 8($a0)",
        "lw $s0, 12($a0)",
        "lw $s1, 16($a0)",
        "lw $s2, 20($a0)",
        "lw $s3, 24($a0)",
        "lw $s4, 28($a0)",
        "lw $s5, 32($a0)",
        "lw $s6, 36($a0)",
        "lw $s7, 40($a0)",
        "move $v0, $a1",
        "bnez $v0, 1f",
        "nop",
        "li $v0, 1",
        "1:",
        "jr $ra",
        "nop",
    )
}

/// Sets the CPU's Config cache-attribute field (bits 2:0) to 3 (cached), then waits out the hazard with eight `nop`s.
#[unsafe(export_name = "rb_fn_04798")]
#[unsafe(link_section = ".text.fn_04798")]
#[unsafe(naked)]
pub unsafe extern "C" fn config_k0_cached() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mfc0 $t0, $16",
        "nop",
        "li $at, -8",
        "and $t0, $t0, $at",
        "ori $t0, $t0, 3",
        "mtc0 $t0, $16",
        "nop", "nop", "nop", "nop", "nop", "nop", "nop", "nop",
        "jr $ra",
        "nop",
    )
}

/// The same with 2 (uncached).
#[unsafe(export_name = "rb_fn_047d8")]
#[unsafe(link_section = ".text.fn_047d8")]
#[unsafe(naked)]
pub unsafe extern "C" fn config_k0_uncached() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mfc0 $t0, $16",
        "nop",
        "li $at, -8",
        "and $t0, $t0, $at",
        "ori $t0, $t0, 2",
        "mtc0 $t0, $16",
        "nop", "nop", "nop", "nop", "nop", "nop", "nop", "nop",
        "jr $ra",
        "nop",
    )
}

/// Writes `half` into one half of a bank's register (the high half for an even bank), then reads CPUCTRL0 so the write lands.
#[unsafe(export_name = "rb_fn_01984")]
#[unsafe(link_section = ".text.fn_01984")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_bank_half(_bank: i32, _half: u32) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t0, 0xbfa0",
        "slti $at, $a0, 2",
        "bnez $at, 1f",
        "ori $t0, $t0, 0xc4",
        "addiu $t0, $t0, 8",
        "1:",
        "andi $t2, $a0, 1",
        "bnez $t2, 2f",
        "lw $t1, 0($t0)",
        "sll $a1, $a1, 16",
        "b 3f",
        "li $t2, 0xffff",
        "2:",
        "lui $t2, 0xffff",
        "3:",
        "and $t1, $t1, $t2",
        "or $t1, $t1, $a1",
        "sw $t1, 0($t0)",
        "lui $at, 0xbfa0",
        "ori $at, $at, 4",
        "lw $at, 0($at)",
        "jr $ra",
        "nop",
    )
}

/// Sets bank `a0`'s register from a size `a1` (0 clears it) and returns the value it built; the return address is kept in `t9`.
#[unsafe(export_name = "rb_fn_01860")]
#[unsafe(link_section = ".text.fn_01860")]
#[unsafe(naked)]
pub unsafe extern "C" fn bank_config(_bank: i32, _size: i32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "bgtz $a1, 1f",
        "move $t9, $ra",
        "jal fn_01984",
        "move $a1, $zero",
        "jr $t9",
        "move $v0, $zero",
        "1:",
        "andi $a2, $a1, 0x2a",
        "beqz $a2, 2f",
        "nop",
        "li $a2, 16384",
        "2:",
        "addi $a1, $a1, -1",
        "sll $a1, $a1, 8",
        "or $a1, $a1, $a2",
        "move $t3, $a1",
        "jal fn_01984",
        "ori $a1, $a1, 0xff",
        "jr $t9",
        "move $v0, $t3",
    )
}

/// `(16 * n + 0x3807c0) / (32 * n) - 2`, signed. SGI's instructions: the divide traps (`break 7` on a zero divisor, `break 6` on overflow) as the PROM's own check.
#[unsafe(export_name = "rb_fn_1ff90")]
#[unsafe(link_section = ".text.fn_1ff90")]
#[unsafe(naked)]
pub unsafe extern "C" fn divisor_for(_n: i32) -> u32 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sll $v1, $a0, 4",
        "lui $at, 0x38",
        "ori $at, $at, 0x7c0",
        "addu $t6, $v1, $at",
        "sll $t7, $v1, 1",
        "div $zero, $t6, $t7",
        "bnez $t7, 1f",
        "nop",
        "break 7",
        "1:",
        "li $at, -1",
        "bne $t7, $at, 2f",
        "lui $at, 0x8000",
        "bne $t6, $at, 2f",
        "nop",
        "break 6",
        "2:",
        "mflo $v0",
        "addiu $v0, $v0, -2",
        "jr $ra",
        "nop",
    )
}

/// Reads the peripheral bus's strapping word at `0xbfbd9858`: 0 unless its bits 7:5 are `001`; else 2 when bit 0 is set,
/// 1 when bits 4:1 are below 2, and 2 otherwise.
#[unsafe(export_name = "rb_fn_0b028")]
#[unsafe(link_section = ".text.fn_0b028")]
#[inline(never)]
pub unsafe extern "C" fn board_class() -> u32 {
    let v = unsafe { rd32(0xbfbd_9858) };
    if v & 0xe0 != 0x20 {
        0
    } else if v & 1 == 1 || (v & 0x1e) >> 1 >= 2 {
        2
    } else {
        1
    }
}

/// Appends the string at `src` to the one at `dst` (byte by byte, the NUL last) and returns `dst`.
#[unsafe(export_name = "rb_fn_44100")]
#[unsafe(link_section = ".text.fn_44100")]
#[inline(never)]
pub unsafe extern "C" fn strcat(dst: u32, src: u32) -> u32 {
    let mut end = dst;
    while unsafe { rd8(end) } != 0 {
        end += 1;
    }
    let mut i = 0;
    loop {
        let c = unsafe { rd8(src + i) };
        unsafe { wr8(end + i, c) };
        if c == 0 {
            return dst;
        }
        i += 1;
    }
}

/// Reads the serial channel's status byte (offset `0x13` in the block `fn_0b028` selects: `0x1fbd9880` when it is nonzero,
/// `0x1fbd9000` otherwise) and returns bit 1.
#[unsafe(export_name = "rb_fn_132d0")]
#[unsafe(link_section = ".text.fn_132d0")]
#[unsafe(naked)]
pub unsafe extern "C" fn serial_status_bit1() -> u32 {
    naked_asm!(
        ".set noreorder",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_0b028",
        "nop",
        "beqz $v0, 1f",
        "lui $at, 0xa000",
        "lui $v1, 0x1fbd",
        "b 2f",
        "ori $v1, $v1, 0x9880",
        "1:",
        "lui $v1, 0x1fbd",
        "ori $v1, $v1, 0x9000",
        "2:",
        "addiu $t6, $v1, 19",
        "or $t7, $t6, $at",
        "lbu $v0, 0($t7)",
        "lw $ra, 20($sp)",
        "andi $t8, $v0, 2",
        "move $v0, $t8",
        "jr $ra",
        "addiu $sp, $sp, 24",
    )
}

const _: unsafe extern "C" fn(u32, u32) = fn_01984;
const _: unsafe extern "C" fn() -> u32 = fn_0b028;
const _: unsafe extern "C" fn(u32) -> u32 = fn_0cf58;
const _: unsafe extern "C" fn(u32) = fn_0d360;
const _: unsafe extern "C" fn(u32) -> u32 = fn_0be10;
const _: unsafe extern "C" fn() = fn_0e69c;
const _: unsafe extern "C" fn() = fn_01e00;
const _: unsafe extern "C" fn() = fn_01e34;
const _: unsafe extern "C" fn() = fn_01e68;
const _: unsafe extern "C" fn(u32) -> u32 = fn_20388;
const _: unsafe extern "C" fn(u32, u32) -> u32 = fn_2ca38;
