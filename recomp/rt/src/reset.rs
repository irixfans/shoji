//! The IP27's and IP35's reset entry. Rust cannot run before there is a stack, so this makes one in the primary data cache from the
//! crate's stackless routines and hands the rest to its `recomp_reset`.

use core::arch::global_asm;

extern "C" {
    /// Where the reset vector jumps.
    pub fn reset_entry() -> !;
}

// where each PROM's flash keeps the mode word that becomes Config
#[cfg(not(feature = "ip35-reset"))]
macro_rules! mode_word {
    () => {
        "dli $2, 0x9000000010000064"
    };
}
#[cfg(feature = "ip35-reset")]
macro_rules! mode_word {
    () => {
        "dli $2, 0x9000000018000064"
    };
}
// the IP27's cache tests destroy the stack, so they run between the two halves; the IP35's are not run
#[cfg(not(feature = "ip35-reset"))]
macro_rules! cache_tests {
    () => {
        "beqz $2, 1f\n nop\n jal test_icache_arrays\n nop\n move $16, $2\n jal test_dcache_arrays\n nop\n move $17, $2\n 1:"
    };
}
#[cfg(feature = "ip35-reset")]
macro_rules! cache_tests {
    () => {
        ""
    };
}

// QEMU's Bedrock answers the claimed lines as RAM only while FPR0 bit 1 is set, the flag SGI's reset sets and reads
#[cfg(not(feature = "ip35-reset"))]
macro_rules! cache_as_ram {
    () => {
        ""
    };
}
#[cfg(feature = "ip35-reset")]
macro_rules! cache_as_ram {
    () => {
        "li $2, 2\n dmtc1 $2, $f0"
    };
}

global_asm!(
    ".macro claim_stack",
    "jal clear_icache",
    "nop",
    "jal clear_dcache",
    "nop",
    "jal clear_scache",
    "nop",
    // 32 KB of lines at physical 0x100000, the stack 16 KB in
    "dli $4, 0xa800000000100000",
    "lui $5, 0x10",
    "jal claim_dcache_lines",
    "ori $6, $0, 0x8000",
    cache_as_ram!(),
    "dli $29, 0xa800000000104000",
    ".endm",
    ".pushsection .text.reset_entry, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl reset_entry",
    "reset_entry:",
    // what reset found stays in LLAddr
    "mfc0 $26, $12",
    "mtc0 $26, $17",
    "lui $2, 0x2440",
    "ori $2, $2, 0x80",
    "mtc0 $2, $12",
    // Config from the PROM's mode word, which sizes the caches
    mode_word!(),
    "lw $3, 0($2)",
    "mtc0 $3, $16",
    "claim_stack",
    "move $4, $0",
    "mfc0 $5, $17",
    "jal recomp_reset",
    "move $6, $0",
    "move $16, $0",
    "move $17, $0",
    cache_tests!(),
    "claim_stack",
    "li $4, 1",
    "move $5, $16",
    // the full address: from here on it runs through the TLB
    "dla $25, recomp_reset",
    "jalr $25",
    "move $6, $17",
    "2:",
    "b 2b",
    "nop",
    ".set pop",
    ".popsection",
    ".purgem claim_stack",
);
