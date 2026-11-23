//! The hand-written assembly: CACHE operations, coprocessor 0 accesses and `sync`. Everything
//! runs under `.set noreorder` with explicit nops for coprocessor hazards.
use core::arch::global_asm;

macro_rules! cache_op {
    ($name:literal, $op:literal) => {
        global_asm!(
            ".set push",
            ".set noreorder",
            ".set mips3",
            ".text",
            concat!(".globl ", $name),
            concat!($name, ":"),
            concat!("  cache ", $op, ", 0($4)"),
            "  jr $31",
            "  nop",
            ".set pop",
        );
    };
}

cache_op!("ip22hw_cache_00", "0x00");
cache_op!("ip22hw_cache_01", "0x01");
cache_op!("ip22hw_cache_0d", "0x0d");
cache_op!("ip22hw_cache_10", "0x10");
cache_op!("ip22hw_cache_11", "0x11");
cache_op!("ip22hw_cache_15", "0x15");
cache_op!("ip22hw_cache_03", "0x03");
cache_op!("ip22hw_cache_13", "0x13");
cache_op!("ip22hw_cache_17", "0x17");

macro_rules! mfc0 {
    ($name:literal, $reg:literal) => {
        global_asm!(
            ".set push",
            ".set noreorder",
            ".text",
            concat!(".globl ", $name),
            concat!($name, ":"),
            concat!("  mfc0 $2, $", $reg),
            "  jr $31",
            "  nop",
            ".set pop",
        );
    };
}

mfc0!("ip22hw_mfc0_status", "12");
mfc0!("ip22hw_mfc0_config", "16");
mfc0!("ip22hw_mfc0_prid", "15");
mfc0!("ip22hw_mfc0_wired", "6");
mfc0!("ip22hw_mfc0_entryhi", "10");
mfc0!("ip22hw_mfc0_count", "9");

global_asm!(
    ".set push",
    ".set noreorder",
    ".text",
    ".globl ip22hw_sync",
    "ip22hw_sync:",
    "  jr $31",
    "  sync",
    // two nops let the new interrupt mask take effect
    ".globl ip22hw_mtc0_status",
    "ip22hw_mtc0_status:",
    "  mtc0 $4, $12",
    "  nop",
    "  nop",
    "  jr $31",
    "  nop",
    // Writing Compare clears a pending IP7.
    ".globl ip22hw_mtc0_compare",
    "ip22hw_mtc0_compare:",
    "  mtc0 $4, $11",
    "  nop",
    "  jr $31",
    "  nop",
    ".globl ip22hw_mtc0_wired",
    "ip22hw_mtc0_wired:",
    "  mtc0 $4, $6",
    "  nop",
    "  jr $31",
    "  nop",
    // void ip22hw_tlbwi(index, hi, lo0, lo1)
    ".globl ip22hw_tlbwi",
    "ip22hw_tlbwi:",
    "  mtc0 $5, $10",
    "  mtc0 $6, $2",
    "  mtc0 $7, $3",
    "  mtc0 $4, $0",
    "  nop",
    "  nop",
    "  tlbwi",
    "  nop",
    "  nop",
    "  jr $31",
    "  nop",
    ".set pop",
);

// The board-level cache answers stores to XKPHYS 0x9000000080000000 plus the cache index, which
// needs Status.KX (0x80) and so runs with interrupts off (software expectation: Linux sc-ip22.c).
global_asm!(
    ".set push",
    ".set noreorder",
    ".set noat",
    ".set mips3",
    ".text",
    // void ip22hw_sc_wipe(first, last): a word store of zero per 32-byte line, first to last.
    ".globl ip22hw_sc_wipe",
    "ip22hw_sc_wipe:",
    "  mfc0 $8, $12",
    "  li $1, 0x80",
    "  mtc0 $1, $12",
    "  nop",
    "  nop",
    "  nop",
    "  nop",
    "  lui $1, 0x9000",
    "  dsll32 $1, $1, 0",
    "  li $9, 1",
    "  dsll $9, $9, 31",
    "  or $1, $1, $9",
    "  or $4, $4, $1",
    "  or $5, $5, $1",
    "1:",
    "  sw $0, 0($4)",
    "  bne $4, $5, 1b",
    "  daddu $4, $4, 32",
    "  mtc0 $8, $12",
    "  nop",
    "  nop",
    "  nop",
    "  jr $31",
    "  nop",
    // void ip22hw_sc_disable(): a halfword store of zero at the control address.
    ".globl ip22hw_sc_disable",
    "ip22hw_sc_disable:",
    "  mfc0 $8, $12",
    "  li $1, 0x80",
    "  mtc0 $1, $12",
    "  nop",
    "  nop",
    "  nop",
    "  nop",
    "  lui $1, 0x9000",
    "  dsll32 $1, $1, 0",
    "  li $9, 1",
    "  dsll $9, $9, 31",
    "  or $1, $1, $9",
    "  sh $0, 0($1)",
    "  mtc0 $8, $12",
    "  nop",
    "  nop",
    "  nop",
    "  jr $31",
    "  nop",
    ".set pop",
);
