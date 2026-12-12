//! The hand-written assembly: 64-bit device accesses, CACHE operations, CP0 and TLB writes.
//! Explicit nops cover the R5000's coprocessor hazards.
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

cache_op!("o2hw_cache_00", "0x00");
cache_op!("o2hw_cache_01", "0x01");
cache_op!("o2hw_cache_0d", "0x0d");
cache_op!("o2hw_cache_10", "0x10");
cache_op!("o2hw_cache_11", "0x11");
cache_op!("o2hw_cache_15", "0x15");
cache_op!("o2hw_cache_03", "0x03");
cache_op!("o2hw_cache_13", "0x13");
cache_op!("o2hw_cache_17", "0x17");

global_asm!(
    ".set push",
    ".set noreorder",
    ".set mips3",
    ".text",
    // u64 o2hw_ld64(addr): one aligned `ld`, result in v0 (low) and v1 (high).
    ".globl o2hw_ld64",
    "o2hw_ld64:",
    "  ld $2, 0($4)",
    "  dsra32 $3, $2, 0",
    "  jr $31",
    "  sll $2, $2, 0",
    // void o2hw_sd64(addr, lo, hi): one aligned `sd`.
    ".globl o2hw_sd64",
    "o2hw_sd64:",
    "  dsll32 $3, $6, 0",
    "  dsll32 $2, $5, 0",
    "  dsrl32 $2, $2, 0",
    "  or $3, $3, $2",
    "  jr $31",
    "  sd $3, 0($4)",
    ".globl o2hw_sync",
    "o2hw_sync:",
    "  jr $31",
    "  sync",
    ".globl o2hw_mfc0_status",
    "o2hw_mfc0_status:",
    "  mfc0 $2, $12",
    "  jr $31",
    "  nop",
    // void o2hw_mtc0_status(v): two nops let the new interrupt mask take effect.
    ".globl o2hw_mtc0_status",
    "o2hw_mtc0_status:",
    "  mtc0 $4, $12",
    "  nop",
    "  nop",
    "  jr $31",
    "  nop",
    ".globl o2hw_mfc0_wired",
    "o2hw_mfc0_wired:",
    "  mfc0 $2, $6",
    "  jr $31",
    "  nop",
    ".globl o2hw_mfc0_prid",
    "o2hw_mfc0_prid:",
    "  mfc0 $2, $15",
    "  jr $31",
    "  nop",
    ".globl o2hw_mfc0_config",
    "o2hw_mfc0_config:",
    "  mfc0 $2, $16",
    "  jr $31",
    "  nop",
    ".globl o2hw_mtc0_wired",
    "o2hw_mtc0_wired:",
    "  mtc0 $4, $6",
    "  nop",
    "  nop",
    "  jr $31",
    "  nop",
    ".globl o2hw_mfc0_entryhi",
    "o2hw_mfc0_entryhi:",
    "  mfc0 $2, $10",
    "  jr $31",
    "  nop",
    ".globl o2hw_mfc0_count",
    "o2hw_mfc0_count:",
    "  mfc0 $2, $9",
    "  jr $31",
    "  nop",
    // Writing Compare also clears a pending IP7.
    ".globl o2hw_mtc0_compare",
    "o2hw_mtc0_compare:",
    "  mtc0 $4, $11",
    "  nop",
    "  jr $31",
    "  nop",
    // void o2hw_tlbwi(index, hi, lo0, lo1)
    ".globl o2hw_tlbwi",
    "o2hw_tlbwi:",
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

// The cache-error vector `KeSetCacheErrorRoutine` points the processor at: it runs uncached with ERL set, so it saves
// CP0 into the HAL's `W2_CACHE_ERR_AREA` through its uncached alias, moves the stack there and calls `w2_cache_error`.
global_asm!(
    ".set push",
    ".set noreorder",
    ".set mips3",
    ".text",
    ".globl w2_cache_error_vector",
    "w2_cache_error_vector:",
    "  lui $26, %hi(W2_CACHE_ERR_AREA)",
    "  addiu $26, $26, %lo(W2_CACHE_ERR_AREA)",
    "  lui $27, 0x2000",
    "  or $26, $26, $27",
    "  dmfc0 $27, $30",
    "  sd $27, 0($26)",
    "  mfc0 $27, $27",
    "  sd $27, 8($26)",
    "  mfc0 $27, $26",
    "  sd $27, 16($26)",
    "  mfc0 $27, $28",
    "  sd $27, 24($26)",
    "  mfc0 $27, $16",
    "  sd $27, 32($26)",
    "  mfc0 $27, $15",
    "  sd $27, 40($26)",
    "  mfc0 $27, $12",
    "  sd $27, 48($26)",
    "  mfc0 $27, $13",
    "  sd $27, 56($26)",
    "  addiu $29, $26, 0x1ff0",
    "  move $4, $26",
    "  lui $27, %hi(w2_cache_error)",
    "  addiu $27, $27, %lo(w2_cache_error)",
    "  lui $26, 0x2000",
    "  or $27, $27, $26",
    "  jr $27",
    "  nop",
    ".set pop",
);
