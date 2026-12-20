//! Rev E work package b: the 12 functions of `pk_b.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

use crate::hw::{rd8, rd32, wr8};

unsafe extern "C" {
    fn fn_01884(bank: u32, half: u32);
    fn fn_0b738() -> u32;
    fn fn_0c438(c: u32) -> u32;
    fn fn_327e8(p: u32, n: u32) -> u32;
}

/// Index-store-tag with a zero tag over `[0x88000000, 0x88000000 + size)` in strides of `step`: the instruction cache.
#[unsafe(export_name = "rb_fn_0ebf4")]
#[unsafe(link_section = ".text.fn_0ebf4")]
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
#[unsafe(export_name = "rb_fn_0ec24")]
#[unsafe(link_section = ".text.fn_0ec24")]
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

/// Saves `ra`, `sp`, `s8` and `s0` to `s7` into the buffer at `a0` and returns 0 (a setjmp).
#[unsafe(export_name = "rb_fn_4a2c0")]
#[unsafe(link_section = ".text.fn_4a2c0")]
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
#[unsafe(export_name = "rb_fn_4a2f4")]
#[unsafe(link_section = ".text.fn_4a2f4")]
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
#[unsafe(export_name = "rb_fn_04c88")]
#[unsafe(link_section = ".text.fn_04c88")]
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
#[unsafe(export_name = "rb_fn_04cc8")]
#[unsafe(link_section = ".text.fn_04cc8")]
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
#[unsafe(export_name = "rb_fn_01884")]
#[unsafe(link_section = ".text.fn_01884")]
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
#[unsafe(export_name = "rb_fn_01760")]
#[unsafe(link_section = ".text.fn_01760")]
#[unsafe(naked)]
pub unsafe extern "C" fn bank_config(_bank: i32, _size: i32) -> u32 {
    naked_asm!(
        ".set noreorder",
        "bgtz $a1, 1f",
        "move $t9, $ra",
        "jal fn_01884",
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
        "jal fn_01884",
        "ori $a1, $a1, 0xff",
        "jr $t9",
        "move $v0, $t3",
    )
}

/// `(16 * n + 0x3807c0) / (32 * n) - 2`, signed. SGI's instructions: the divide traps (`break 7` on a zero divisor, `break 6` on overflow) as the PROM's own check.
#[unsafe(export_name = "rb_fn_242b0")]
#[unsafe(link_section = ".text.fn_242b0")]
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
#[unsafe(export_name = "rb_fn_0b738")]
#[unsafe(link_section = ".text.fn_0b738")]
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
#[unsafe(export_name = "rb_fn_4c390")]
#[unsafe(link_section = ".text.fn_4c390")]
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

/// Reads the serial channel's status byte (offset `0x13` in the block `fn_0b738` selects: `0x1fbd9880` when it is nonzero,
/// `0x1fbd9000` otherwise) and returns bit 1.
#[unsafe(export_name = "rb_fn_13be0")]
#[unsafe(link_section = ".text.fn_13be0")]
#[unsafe(naked)]
pub unsafe extern "C" fn serial_status_bit1() -> u32 {
    naked_asm!(
        ".set noreorder",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_0b738",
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

const _: unsafe extern "C" fn(u32, u32) = fn_01884;

const _: unsafe extern "C" fn() -> u32 = fn_0b738;

const _: unsafe extern "C" fn(u32) -> u32 = fn_0c438;

const _: unsafe extern "C" fn(u32, u32) -> u32 = fn_327e8;
