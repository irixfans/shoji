//! Work package c: the next routines slice 1 runs (docs/research/specs/spec-ip24prom-c.md).
//! As in package b, a frame, hazard slot or delay slot is each routine's behaviour, so most are SGI's instructions in `naked_asm`; `nvram_checksum` is Rust.

use core::arch::naked_asm;

use crate::hw::rd32;

unsafe extern "C" {
    fn fn_110b0(index: u32, count: u32, dst: u32);
    fn fn_11050() -> u32;
    fn fn_1111c(index: u32, count: u32) -> u32;
    fn fn_0ea90();
    fn fn_10ab8(n: u32);
    fn fn_0e5e8(size: u32, step: u32);
    fn fn_0e618(size: u32, step: u32);
    fn fn_0e648(size: u32, step: u32);
    fn fn_30fc0(p: u32, n: u32) -> u32;
    fn fn_3e400(key: u32) -> u32;
    fn fn_0cf58(c: u32) -> u32;
    fn fn_0f568(a0: u32, a1: u32) -> u32;
    fn fn_1130c(a0: u32) -> u32;
    fn fn_43484(a0: u32, a1: u32, buf: u32);
    fn fn_43764(a0: u32, a1: u32, a2: u32) -> u32;
    fn fn_311e0(slot: u32) -> u32;
    fn fn_3ce24(p: u32, s: u32, q: u32);
    fn fn_3e46c(a0: u32, entry: u32) -> u32;
    fn fn_0afe4() -> u32;
    fn fn_0afcc() -> u32;
    fn fn_01a5c() -> u32;
    fn fn_03cd4(a0: u32, a1: u32);
}

/// The checksum over the 255 words at `0xbfbe0104`..`0xbfbe04fc` (the low byte of each): start `0xa5`, xor in a byte, and rotate left by one after every odd index.
#[unsafe(export_name = "rb_fn_11050")]
#[unsafe(link_section = ".text.fn_11050")]
#[inline(never)]
pub unsafe extern "C" fn nvram_checksum() -> u32 {
    let mut v: u8 = 0xa5;
    let mut i = 0u32;
    while i < 256 {
        if i != 0 {
            v ^= unsafe { rd32(0xbfbe_0100 + 4 * i) } as u8;
        }
        if i & 1 != 0 {
            v = v.rotate_left(1);
        }
        i += 1;
    }
    v as u32
}

/// Calls `fn_110b0(index, count, 0xa87416f8)` and returns that buffer's address.
#[unsafe(export_name = "rb_fn_1111c")]
#[unsafe(link_section = ".text.fn_1111c")]
#[unsafe(naked)]
pub unsafe extern "C" fn nvram_read_buf(_index: u32, _count: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a2, 0xa874",
        "jal fn_110b0",
        "addiu $a2, $a2, 5880",
        "lw $ra, 20($sp)",
        "lui $v0, 0xa874",
        "addiu $v0, $v0, 5880",
        "jr $ra",
        "addiu $sp, $sp, 24",
    )
}

/// Copies `count` bytes from the word-spaced window at `0xbfbe0100 + 4 * index` to `dst`, reads the same words once more, and ends `dst` with a NUL.
#[unsafe(export_name = "rb_fn_110b0")]
#[unsafe(link_section = ".text.fn_110b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn nvram_read(_index: u32, _count: u32, _dst: u32) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0xbfbe",
        "ori $at, $at, 0x100",
        "sll $v1, $a0, 0x2",
        "move $a3, $a1",
        "slt $t0, $zero, $a1",
        "addu $v0, $v1, $at",
        "beqz $t0, 2f",
        "addiu $a1, $a1, -1",
        "1:",
        "lw $t6, 0($v0)",
        "slt $t0, $zero, $a1",
        "addiu $a1, $a1, -1",
        "addiu $a2, $a2, 1",
        "addiu $v0, $v0, 4",
        "bnez $t0, 1b",
        "sb $t6, -1($a2)",
        "2:",
        "slt $t0, $zero, $a3",
        "beqz $t0, 4f",
        "addiu $a3, $a3, -1",
        "lui $at, 0xbfbe",
        "addu $v0, $v1, $at",
        "3:",
        "lw $zero, 256($v0)",
        "slt $t0, $zero, $a3",
        "addiu $a3, $a3, -1",
        "bnez $t0, 3b",
        "addiu $v0, $v0, 4",
        "4:",
        "jr $ra",
        "sb $zero, 0($a2)",
    )
}

/// Returns 1 when the checksum byte at index 0 equals `fn_11050()` and byte 1 has `& 0x3f == 8`, else 0.
#[unsafe(export_name = "rb_fn_116e8")]
#[unsafe(link_section = ".text.fn_116e8")]
#[unsafe(naked)]
pub unsafe extern "C" fn nvram_valid() -> u32 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "move $a0, $zero",
        "jal fn_1111c",
        "li $a1, 1",
        "lbu $v1, 0($v0)",
        "jal fn_11050",
        "sb $v1, 31($sp)",
        "lbu $v1, 31($sp)",
        "li $a0, 1",
        "beq $v0, $v1, 1f",
        "nop",
        "b 2f",
        "move $v0, $zero",
        "1:",
        "jal fn_1111c",
        "li $a1, 1",
        "lbu $t6, 0($v0)",
        "li $at, 8",
        "andi $t7, $t6, 0x3f",
        "beq $t7, $at, 2f",
        "li $v0, 1",
        "b 2f",
        "move $v0, $zero",
        "2:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// Clears bit 10 of the word at `0xbfa00004`, calls `fn_0ea90`, calls `fn_10ab8(5)`, sets the bit and calls `fn_0ea90` again.
#[unsafe(export_name = "rb_fn_041d4")]
#[unsafe(link_section = ".text.fn_041d4")]
#[unsafe(naked)]
pub unsafe extern "C" fn pulse_cpuctrl_bit10() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $t6, 0xbfa0",
        "lw $t7, 4($t6)",
        "li $at, -1025",
        "lui $t9, 0xbfa0",
        "and $t8, $t7, $at",
        "jal fn_0ea90",
        "sw $t8, 4($t9)",
        "jal fn_10ab8",
        "li $a0, 5",
        "lui $t0, 0xbfa0",
        "lw $t1, 4($t0)",
        "lui $t3, 0xbfa0",
        "ori $t2, $t1, 0x400",
        "jal fn_0ea90",
        "sw $t2, 4($t3)",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// For each 128-byte line of `[addr, addr + len)`: loads it, loads its alias `line ^ 0x400000` (or-ed with `0x88000000` when below it) and runs cache op `0x13` there.
#[unsafe(export_name = "rb_fn_0e590")]
#[unsafe(link_section = ".text.fn_0e590")]
#[unsafe(naked)]
pub unsafe extern "C" fn scache_invalidate_range(_addr: u32, _len: u32) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "move $t0, $a0",
        "move $t5, $a1",
        "addu $t5, $t5, $t0",
        "li $at, -128",
        "and $t0, $t0, $at",
        "1:",
        "lw $zero, 0($t0)",
        "lui $t1, 0x40",
        "xor $t1, $t1, $t0",
        "lui $t2, 0x8800",
        "sltu $at, $t1, $t2",
        "beqz $at, 2f",
        "nop",
        "lui $at, 0x8800",
        "or $t1, $t1, $at",
        "2:",
        "lw $zero, 0($t1)",
        "cache 0x13, 0($t1)",
        "addiu $t0, $t0, 128",
        "sltu $at, $t0, $t5",
        "bnez $at, 1b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Like the instruction and data cache tag clears, with cache op `0xb`; returns at once when Config bit 17 is set.
#[unsafe(export_name = "rb_fn_0e648")]
#[unsafe(link_section = ".text.fn_0e648")]
#[unsafe(naked)]
pub unsafe extern "C" fn scache_clear_tags(_size: u32, _step: u32) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mfc0 $t0, $16",
        "nop",
        "nop",
        "lui $at, 0x2",
        "and $t0, $t0, $at",
        "beqz $t0, 1f",
        "nop",
        "jr $ra",
        "nop",
        "1:",
        "mtc0 $zero, $28",
        "mtc0 $zero, $29",
        "lui $t0, 0x8800",
        "addu $a0, $a0, $t0",
        "nop",
        "2:",
        "cache 0xb, 0($t0)",
        "addu $t0, $t0, $a1",
        "sltu $at, $t0, $a0",
        "bnez $at, 2b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Runs the three tag clears over the range words at `0xa87c7ad8`, `0xa87c7ae0` and `0xa87c7ae8` (size, then step).
#[unsafe(export_name = "rb_fn_0e69c")]
#[unsafe(link_section = ".text.fn_0e69c")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_all_cache_tags() {
    naked_asm!(
        ".set noreorder",
        "addiu $sp, $sp, -40",
        "sw $ra, 36($sp)",
        "lui $a0, 0xa87c",
        "lui $a1, 0xa87c",
        "lw $a0, 31448($a0)",
        "jal fn_0e5e8",
        "lw $a1, 31452($a1)",
        "lui $a0, 0xa87c",
        "lui $a1, 0xa87c",
        "lw $a0, 31456($a0)",
        "jal fn_0e618",
        "lw $a1, 31460($a1)",
        "lui $a0, 0xa87c",
        "lui $a1, 0xa87c",
        "lw $a0, 31464($a0)",
        "jal fn_0e648",
        "lw $a1, 31468($a1)",
        "lw $ra, 36($sp)",
        "addiu $sp, $sp, 40",
        "jr $ra",
        "nop",
    )
}

/// Returns 1 when `fn_30fc0(base + 0x6a07c, 4)` is zero and the word there is `0xdeadbeef`, else 0.
#[unsafe(export_name = "rb_fn_15c40")]
#[unsafe(link_section = ".text.fn_15c40")]
#[unsafe(naked)]
pub unsafe extern "C" fn check_magic(_base: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "lui $at, 0x6",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "ori $at, $at, 0xa07c",
        "addu $a0, $a0, $at",
        "jal fn_30fc0",
        "li $a1, 4",
        "lw $ra, 20($sp)",
        "bnez $v0, 1f",
        "lui $at, 0xdead",
        "lw $t6, 24($sp)",
        "lui $t7, 0x7",
        "addu $t7, $t7, $t6",
        "lw $t7, -24452($t7)",
        "ori $at, $at, 0xbeef",
        "beq $t7, $at, 2f",
        "li $v0, 1",
        "1:",
        "b 2f",
        "move $v0, $zero",
        "2:",
        "jr $ra",
        "addiu $sp, $sp, 24",
    )
}

/// With `p = fn_3e400(0x9fc50d20)`: returns 0 when `p` is nonnull and `*p == 'v'`, else `fn_0cf58() != 0`.
#[unsafe(export_name = "rb_fn_2ce34")]
#[unsafe(link_section = ".text.fn_2ce34")]
#[unsafe(naked)]
pub unsafe extern "C" fn env_not_v() -> u32 {
    naked_asm!(
        ".set noreorder",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a0, 0x9fc5",
        "jal fn_3e400",
        "addiu $a0, $a0, 3360",
        "sltiu $t6, $v0, 1",
        "bnez $t6, 1f",
        "move $v1, $v0",
        "lbu $v0, 0($v1)",
        "nop",
        "xori $t7, $v0, 0x76",
        "sltu $v0, $zero, $t7",
        "beqz $v0, 2f",
        "lw $ra, 20($sp)",
        "1:",
        "jal fn_0cf58",
        "nop",
        "sltu $t8, $zero, $v0",
        "move $v0, $t8",
        "lw $ra, 20($sp)",
        "2:",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Maps a character through the table at `0x9fc7eef0`: a digit gives `c - 48`, a non-letter `999999`, a letter `c - 87`, with `c` first replaced by the byte at `+0x102` when the entry's bit 0 is set.
#[unsafe(export_name = "rb_fn_426b0")]
#[unsafe(link_section = ".text.fn_426b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn digit_value(_c: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "lui $t7, 0x9fc8",
        "andi $t6, $a0, 0xff",
        "addiu $t7, $t7, -4368",
        "addu $v0, $t6, $t7",
        "lbu $v1, 1($v0)",
        "sw $a0, 0($sp)",
        "andi $t8, $v1, 0x4",
        "beqz $t8, 1f",
        "move $a0, $t6",
        "jr $ra",
        "addiu $v0, $t6, -48",
        "1:",
        "andi $t9, $v1, 0x3",
        "beqz $t9, 3f",
        "andi $t0, $v1, 0x1",
        "beqz $t0, 2f",
        "nop",
        "lbu $a0, 258($v0)",
        "nop",
        "2:",
        "jr $ra",
        "addiu $v0, $a0, -87",
        "3:",
        "lui $v1, 0xf",
        "ori $v1, $v1, 0x423f",
        "jr $ra",
        "move $v0, $v1",
    )
}

/// Calls `fn_43484(a0, a2, buf)` on a local buffer whose first byte it clears, then `fn_43764(a0, a1, a2)`, with the buffer in place of `a0` when its first byte came back nonzero.
#[unsafe(export_name = "rb_fn_43404")]
#[unsafe(link_section = ".text.fn_43404")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_43764_with_buf(_a0: u32, _a1: u32, _a2: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "addiu $sp, $sp, -112",
        "sw $a1, 116($sp)",
        "sw $ra, 20($sp)",
        "sw $a2, 120($sp)",
        "move $a1, $a2",
        "sw $a0, 112($sp)",
        "sb $zero, 32($sp)",
        "jal fn_43484",
        "addiu $a2, $sp, 32",
        "lbu $t6, 32($sp)",
        "lw $a1, 116($sp)",
        "beqz $t6, 1f",
        "lw $a0, 112($sp)",
        "b 2f",
        "addiu $a0, $sp, 32",
        "lw $a0, 112($sp)",
        "1:",
        "nop",
        "2:",
        "lw $a2, 120($sp)",
        "jal fn_43764",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 112",
        "jr $ra",
        "nop",
    )
}

/// Stores `0xfeeddead` and HI at `0xa87c7ad0`, moves `sp` to a stack at `0x087ffff0 - 4096` in `ra`'s segment (saved at `0xa8740e40`), and stores `fn_01a5c()` at `0xa8740dbc`; the caller keeps the new stack.
#[unsafe(export_name = "rb_fn_009d4")]
#[unsafe(link_section = ".text.fn_009d4")]
#[unsafe(naked)]
pub unsafe extern "C" fn boot_stack_setup() -> u32 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v0, 0xfeed",
        "ori $v0, $v0, 0xdead",
        "lui $at, 0xa87c",
        "sw $v0, 31440($at)",
        "mfhi $v0",
        "lui $at, 0xa87c",
        "sw $v0, 31444($at)",
        "lui $v0, 0xe000",
        "and $v1, $v0, $ra",
        "lui $sp, 0xa87f",
        "nor $v0, $v0, $zero",
        "ori $sp, $sp, 0xfff0",
        "and $sp, $sp, $v0",
        "or $sp, $sp, $v1",
        "lui $at, 0xa874",
        "sw $sp, 3648($at)",
        "addiu $sp, $sp, -4096",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_01a5c",
        "nop",
        "lw $ra, 20($sp)",
        "lui $at, 0xa874",
        "sw $v0, 3516($at)",
        "jr $ra",
        "addiu $sp, $sp, 24",
    )
}

/// Stores into `0xa8740db0` the word at `0x9fc6dd18` when `fn_0afe4()` is zero, else the one at `dd10` when `fn_0afcc() < 2`, else `dd14`.
#[unsafe(export_name = "rb_fn_0c54c")]
#[unsafe(link_section = ".text.fn_0c54c")]
#[unsafe(naked)]
pub unsafe extern "C" fn pick_table_word() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_0afe4",
        "nop",
        "beqz $v0, 2f",
        "lui $t8, 0x9fc7",
        "jal fn_0afcc",
        "nop",
        "slti $at, $v0, 2",
        "bnez $at, 1f",
        "lui $t7, 0x9fc7",
        "lui $t6, 0x9fc7",
        "lw $t6, -8940($t6)",
        "lui $at, 0xa874",
        "b 3f",
        "sw $t6, 3504($at)",
        "1:",
        "lw $t7, -8944($t7)",
        "lui $at, 0xa874",
        "b 3f",
        "sw $t7, 3504($at)",
        "2:",
        "lw $t8, -8936($t8)",
        "lui $at, 0xa874",
        "sw $t8, 3504($at)",
        "3:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// When the word at `0x9fc556d0` is nonzero, calls `fn_0f568` and also `fn_1130c(a0)` unless `a1` points to a non-empty string; returns the first call's result.
#[unsafe(export_name = "rb_fn_11684")]
#[unsafe(link_section = ".text.fn_11684")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_f568_then_1130c(_a0: u32, _a1: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "lui $t6, 0x9fc5",
        "lw $t6, 22224($t6)",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "sw $a0, 32($sp)",
        "beqz $t6, 2f",
        "move $v1, $zero",
        "jal fn_0f568",
        "sw $a1, 36($sp)",
        "lw $a1, 36($sp)",
        "lw $a0, 32($sp)",
        "beqz $a1, 1f",
        "move $v1, $v0",
        "lbu $t7, 0($a1)",
        "nop",
        "bnez $t7, 3f",
        "lw $ra, 20($sp)",
        "1:",
        "jal fn_1130c",
        "sw $v1, 28($sp)",
        "lw $v1, 28($sp)",
        "nop",
        "2:",
        "lw $ra, 20($sp)",
        "3:",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "move $v0, $v1",
    )
}

/// When the byte at `0xa8745dc8 + 4 * slot` is zero, calls `fn_3ce24(slot address, 0x9fc513d0, 2 * fn_311e0(slot) / 1000000)`; returns the slot address.
#[unsafe(export_name = "rb_fn_31418")]
#[unsafe(link_section = ".text.fn_31418")]
#[unsafe(naked)]
pub unsafe extern "C" fn scaled_slot(_slot: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "jal fn_311e0",
        "sw $a0, 32($sp)",
        "lui $at, 0xf",
        "ori $at, $at, 0x4240",
        "sll $a2, $v0, 0x1",
        "div $zero, $a2, $at",
        "lw $t7, 32($sp)",
        "lui $t9, 0xa874",
        "addiu $t9, $t9, 24008",
        "sll $t8, $t7, 0x2",
        "addu $a0, $t8, $t9",
        "lbu $t0, 0($a0)",
        "lui $a1, 0x9fc5",
        "addiu $a1, $a1, 5072",
        "mflo $a2",
        "bnez $t0, 1f",
        "lw $ra, 20($sp)",
        "jal fn_3ce24",
        "sw $a0, 24($sp)",
        "lw $a0, 24($sp)",
        "nop",
        "lw $ra, 20($sp)",
        "1:",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "move $v0, $a0",
    )
}

/// Walks the zero-ended word list at `*0xa8746d60`, calling `fn_3e46c(a0, entry)` until one returns nonzero, and returns that (0 when none).
#[unsafe(export_name = "rb_fn_3e400")]
#[unsafe(link_section = ".text.fn_3e400")]
#[unsafe(naked)]
pub unsafe extern "C" fn first_nonzero_match(_a0: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "addiu $sp, $sp, -32",
        "sw $s0, 20($sp)",
        "lui $s0, 0xa874",
        "lw $s0, 28000($s0)",
        "sw $s1, 24($sp)",
        "move $s1, $a0",
        "sw $ra, 28($sp)",
        "beqz $s0, 2f",
        "move $v1, $zero",
        "lw $a1, 0($s0)",
        "nop",
        "beqz $a1, 2f",
        "move $a0, $s1",
        "1:",
        "jal fn_3e46c",
        "addiu $s0, $s0, 4",
        "bnez $v0, 2f",
        "move $v1, $v0",
        "lw $a1, 0($s0)",
        "nop",
        "bnez $a1, 1b",
        "move $a0, $s1",
        "2:",
        "lw $ra, 28($sp)",
        "lw $s0, 20($sp)",
        "lw $s1, 24($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "move $v0, $v1",
    )
}

/// Writes each address into itself at power-of-two offsets from `base` below `min(size, 0x1000000)`, reads them back and calls `fn_03cd4` for each mismatch; returns 1 on any. Keeps its return address in `k1`.
#[unsafe(export_name = "rb_fn_046f0")]
#[unsafe(link_section = ".text.fn_046f0")]
#[unsafe(naked)]
pub unsafe extern "C" fn memtest_power_of_two(_base: u32, _size: u32) -> u32 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "move $s2, $a1",
        "lui $v0, 0x1000",
        "slt $at, $v0, $s2",
        "move $k1, $ra",
        "beqz $at, 1f",
        "move $s1, $a0",
        "move $s2, $v0",
        "1:",
        "move $v0, $zero",
        "li $s3, 4",
        "2:",
        "addu $a0, $s1, $s3",
        "sll $s3, $s3, 0x1",
        "slt $at, $s3, $s2",
        "bnez $at, 2b",
        "sw $a0, 0($a0)",
        "li $s3, 4",
        "3:",
        "addu $a0, $s1, $s3",
        "lw $a2, 0($a0)",
        "beq $a0, $a2, 4f",
        "nop",
        "jal fn_03cd4",
        "move $a1, $a0",
        "li $v0, 1",
        "4:",
        "sll $s3, $s3, 0x1",
        "slt $at, $s3, $s2",
        "bnez $at, 3b",
        "nop",
        "jr $k1",
        "nop",
    )
}

/// Returns 0 when the flag word at `0xa8741338` is set. Otherwise reads the low byte of `0xbfbe0000` up to 1,000,000 more times; if it ever changes, sets the flag and returns 0, else returns 1.
#[unsafe(export_name = "rb_fn_0db04")]
#[unsafe(link_section = ".text.fn_0db04")]
#[unsafe(naked)]
pub unsafe extern "C" fn rtc_stuck() -> u32 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t6, 0xa874",
        "lw $t6, 4920($t6)",
        "lui $a2, 0xbfbe",
        "beqz $t6, 1f",
        "lui $a0, 0xf",
        "jr $ra",
        "move $v0, $zero",
        "1:",
        "lw $v1, 0($a2)",
        "ori $a0, $a0, 0x4240",
        "lui $v0, 0xf",
        "ori $v0, $v0, 0x423f",
        "beqz $a0, 4f",
        "andi $t7, $v1, 0xff",
        "move $a1, $t7",
        "2:",
        "lw $t8, 0($a2)",
        "move $a0, $v0",
        "andi $t9, $t8, 0xff",
        "beq $a1, $t9, 3f",
        "li $t0, 1",
        "lui $at, 0xa874",
        "sw $t0, 4920($at)",
        "jr $ra",
        "move $v0, $zero",
        "3:",
        "bnez $v0, 2b",
        "addiu $v0, $v0, -1",
        "4:",
        "li $v0, 1",
        "jr $ra",
        "nop",
    )
}

/// Zeroes the bytes at offsets `0x07`, `0x0f`, `0x17`, `0x1b` of the block at `0xbfbd9880`; when strapping bit 5 (`0xbfbd9858`) is clear, writes `2`, `0x42`, `0x82` to its offset `0x3f` and `3` to `0x23`; then words `0x30`, `0xf3` to `0xbfbd9878`, `0xbfbd9850`.
#[unsafe(export_name = "rb_fn_00d58")]
#[unsafe(link_section = ".text.fn_00d58")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_serial_regs() {
    naked_asm!(
        ".set noreorder",
        "lui $t2, 0xbfbd",
        "ori $t2, $t2, 0x9880",
        "sb $zero, 7($t2)",
        "sb $zero, 15($t2)",
        "sb $zero, 23($t2)",
        "sb $zero, 27($t2)",
        "lui $t1, 0xbfbe",
        "lw $t1, -26536($t1)",
        "andi $t1, $t1, 0x20",
        "bnez $t1, 1f",
        "nop",
        "li $t1, 2",
        "sb $t1, 63($t2)",
        "li $t1, 66",
        "sb $t1, 63($t2)",
        "li $t1, 130",
        "sb $t1, 63($t2)",
        "li $t1, 3",
        "sb $t1, 35($t2)",
        "1:",
        "lui $t0, 0xbfbd",
        "ori $t0, $t0, 0x9878",
        "li $t1, 48",
        "sw $t1, 0($t0)",
        "li $t1, 243",
        "lui $t0, 0xbfbd",
        "ori $t0, $t0, 0x9850",
        "sw $t1, 0($t0)",
        "jr $ra",
        "nop",
    )
}

/// Writes `0` to `0xbfb91004` and `0x17` to `0xbfbc0003`, reads the byte at `0xbfbc0007` and later writes a zero to it, with a run of padding no-ops between.
#[unsafe(export_name = "rb_fn_00dcc")]
#[unsafe(link_section = ".text.fn_00dcc")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_chan_regs() {
    naked_asm!(
        ".set noreorder",
        "lui $t0, 0xbfb9",
        "ori $t0, $t0, 0x1004",
        "sw $zero, 0($t0)",
        "li $t1, 23",
        "lui $t0, 0xbfbc",
        "ori $t0, $t0, 0x3",
        "sb $t1, 0($t0)",
        "lui $t0, 0xbfbc",
        "ori $t0, $t0, 0x7",
        "lb $zero, 0($t0)",
        "nop",
        "nop",
        "nop",
        "nop",
        "nop",
        "nop",
        "nop",
        "nop",
        "sb $zero, 0($t0)",
        "nop",
        "nop",
        "nop",
        "nop",
        "nop",
        "nop",
        "nop",
        "nop",
        "jr $ra",
        "nop",
    )
}

const _: unsafe extern "C" fn(u32, u32, u32) = fn_110b0;
const _: unsafe extern "C" fn() -> u32 = fn_11050;
const _: unsafe extern "C" fn(u32, u32) -> u32 = fn_1111c;
const _: unsafe extern "C" fn() = fn_0ea90;
const _: unsafe extern "C" fn(u32) = fn_10ab8;
const _: unsafe extern "C" fn(u32, u32) = fn_0e5e8;
const _: unsafe extern "C" fn(u32, u32) = fn_0e618;
const _: unsafe extern "C" fn(u32, u32) = fn_0e648;
const _: unsafe extern "C" fn(u32, u32) -> u32 = fn_30fc0;
const _: unsafe extern "C" fn(u32) -> u32 = fn_3e400;
const _: unsafe extern "C" fn(u32) -> u32 = fn_0cf58;
const _: unsafe extern "C" fn(u32, u32) -> u32 = fn_0f568;
const _: unsafe extern "C" fn(u32) -> u32 = fn_1130c;
const _: unsafe extern "C" fn(u32, u32, u32) = fn_43484;
const _: unsafe extern "C" fn(u32, u32, u32) -> u32 = fn_43764;
const _: unsafe extern "C" fn(u32) -> u32 = fn_311e0;
const _: unsafe extern "C" fn(u32, u32, u32) = fn_3ce24;
const _: unsafe extern "C" fn(u32, u32) -> u32 = fn_3e46c;
const _: unsafe extern "C" fn() -> u32 = fn_0afe4;
const _: unsafe extern "C" fn() -> u32 = fn_0afcc;
const _: unsafe extern "C" fn() -> u32 = fn_01a5c;
const _: unsafe extern "C" fn(u32, u32) = fn_03cd4;
