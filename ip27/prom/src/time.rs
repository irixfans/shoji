//! time subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use core::arch::{asm, naked_asm};

/// 0x045bc: busy-wait `n` passes of a two-instruction loop (the count is tested before the
/// decrement, so a zero count still takes one pass).
#[inline(never)]
#[unsafe(export_name = "rb_fn_045bc")]
#[unsafe(link_section = ".text.fn_045bc")]
pub unsafe extern "C" fn spin_delay(n: u64) {
    unsafe {
        asm!(
            ".set push",
            ".set noreorder",
            "1:",
            "bnez {n}, 1b",
            "daddiu {n}, {n}, -1",
            ".set pop",
            n = inout(reg) n => _,
            options(nomem, nostack)
        )
    }
}

/// 0x1c294: `(s)`: a decimal seconds string with an optional fraction to microseconds (`0x55590` of the whole part times 1,000,000 plus the digits after the first '.').
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1c294")]
#[unsafe(link_section = ".text.fn_1c294")]
pub unsafe extern "C" fn parse_micros() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -32",
        "sd $17, 16($29)",
        "sd $16, 0($29)",
        "sd $31, 8($29)",
        "jal fn_55590",
        "or $16, $4, $0",
        "lui $1, 0xf",
        "ori $1, $1, 0x4240",
        "mult $2, $1",
        "addiu $5, $0, 46",
        "mflo $17",
        "jal fn_5566c",
        "or $4, $16, $0",
        "lui $7, 0xf",
        "beq $2, $0, .Lbc_1c318",
        "ld $31, 8($29)",
        "daddiu $16, $2, 1",
        "lbu $3, 1($2)",
        "beq $3, $0, .Lbc_1c318",
        "ori $7, $7, 0x4240",
        "addiu $8, $0, 10",
        "lbu $4, 1($2)",
        ".Lbc_1c2ec:",
        "div $0, $7, $8",
        "addiu $10, $4, -48",
        "mflo $7",
        "nop",
        "nop",
        "mult $7, $10",
        "lbu $4, 1($16)",
        "daddiu $16, $16, 1",
        "mflo $9",
        "bne $4, $0, .Lbc_1c2ec",
        "addu $17, $17, $9",
        ".Lbc_1c318:",
        "ld $16, 0($29)",
        "or $2, $17, $0",
        "ld $17, 16($29)",
        "jr $31",
        "daddiu $29, $29, 32",
        ".set pop",
    )
}

/// 0x5a908: the timer base word from the flash clock rate. Assembly: the delay routines call it, so
/// it must take SGI's instruction count.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_5a908")]
#[unsafe(link_section = ".text.fn_5a908")]
pub unsafe extern "C" fn timer_base_word() -> u64 {
    naked_asm!(
        ".set push\n .set noreorder",
        "ld $5, -0x77f8($gp)", // FLASH_CLOCK_WORD
        "lui $4, 0xf",
        "ld $5, 0($5)",
        "ori $4, $4, 0x4240", // 1,000,000
        "ddivu $0, $5, $4",
        "mflo $3",
        "dsrl $3, $3, 1",
        "teq $4, $0, 7",
        "daddiu $3, $3, -1",
        "dsll $2, $3, 20",
        "dsll $3, $3, 27",
        "jr $31",
        "or $2, $2, $3",
        ".set pop",
    )
}

/// Starts the real-time counter from zero and programs `PI_RT_LOCAL_CTRL` with bit 16, bit 0 and the
/// Hub-clock to real-time-clock ratio, halved and less one, in bits 7:1. Hand assembly: the counter
/// runs from the second store, so every instruction after it moves the times the PROM stamps later.
#[unsafe(export_name = "rb_fn_5ac50")]
#[unsafe(link_section = ".text.fn_5ac50")]
#[unsafe(naked)]
pub unsafe extern "C" fn rt_counter_init() {
    naked_asm!(
        ".set push\n .set noreorder",
        "lui $5,0x9200\n lui $6,0x9200\n dsll $5,$5,16\n lui $7,0x9000\n ori $5,$5,0x100",
        "dsll $6,$6,16\n dsll $7,$7,16\n ori $6,$6,0x103\n dsll $5,$5,16\n ori $7,$7,0x1000",
        "dsll $6,$6,16\n ori $5,$5,0x160\n dsll $7,$7,16\n ori $6,$6,0x100", // a1 PI_RT_LOCAL_CTRL, a2 PI_RT_COUNT
        "lui $2,0x1\n ori $7,$7,0x60", // a3 = the configuration block
        "sd $2,0($5)", // PI_RT_LOCAL_CTRL = 0x10000
        "sd $0,0($6)", // PI_RT_COUNT = 0
        "ld $2,24($7)\n ld $3,32($7)", // Hub clock, real-time clock
        "ddivu $0,$2,$3\n bnez $3,1f\n move $0,$0\n break 7",
        "1: lui $3,0x1\n ori $3,$3,0x1\n mflo $2\n dsrl $2,$2,1\n daddi $2,$2,-1\n dsll $2,$2,1\n or $2,$2,$3",
        "jr $31",
        "sd $2,0($5)", // PI_RT_LOCAL_CTRL = ratio / 2 - 1 in bits 7:1, bit 16, bit 0
        ".set pop",
    )
}

/// The real-time counter in microseconds: the 1.25 MHz count times 8 over 10. Clobbers v0, a1 and a2.
#[unsafe(export_name = "rb_fn_5ad4c")]
#[unsafe(link_section = ".text.fn_5ad4c")]
#[unsafe(naked)]
pub unsafe extern "C" fn usec_now() -> u64 {
    naked_asm!(
        ".set push\n .set noreorder",
        "lui $5,0x9200\n li $6,10\n dsll $5,$5,16\n ori $5,$5,0x103\n dsll $5,$5,16\n ori $5,$5,0x100",
        "ld $2,0($5)\n dsll $2,$2,3\n ddivu $0,$2,$6",
        "bnez $6,1f\n move $0,$0\n break 7", // SGI's divide-by-zero check, never taken
        "1: mflo $2",
        "jr $31\n nop",
        ".set pop",
    )
}

/// Busy-waits `usec` microseconds: one counter read for the start, then reads until the counter
/// reaches the start plus `usec * 10 / 8` ticks. Clobbers a0, a1, a2, v0, at and LO, and leaves
/// a1 = the counter's address and a2 = 1.
#[unsafe(export_name = "rb_fn_5ad88")]
#[unsafe(link_section = ".text.fn_5ad88")]
#[unsafe(naked)]
pub unsafe extern "C" fn delay_usec(_usec: u64) {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "li $6,10\n lui $5,0x9200\n dmultu $4,$6\n li $6,1",
        "dsll $5,$5,16\n ori $5,$5,0x103\n dsll $5,$5,16\n ori $5,$5,0x100",
        "ld $2,0($5)\n mflo $4\n dsrl $4,$4,3\n daddu $4,$4,$2",
        // Each pass SGI divides the counter's address by a2 (= 1) twice, each with its zero check, so a
        // pass takes the same number of instructions as SGI's; the address is unchanged.
        "1: ddivu $0,$5,$6\n bnez $6,2f\n move $0,$0\n break 7",
        "2: mflo $5\n nop\n nop",
        "ddivu $0,$5,$6\n bnez $6,3f\n move $0,$0\n break 7",
        "3: mflo $5\n ld $2,0($5)\n sltu $1,$2,$4\n bnez $1,1b\n nop",
        "jr $31\n nop",
        ".set pop",
    )
}
