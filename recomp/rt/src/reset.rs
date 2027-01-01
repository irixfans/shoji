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

// A processor waiting for a launch may touch no stack, so only jumps lead into and out of its loop. They keep to the
// 256 MB it runs in: the slot is called at the flash's uncached address, which needs no TLB entry.
#[cfg(feature = "ip35-reset")]
global_asm!(
    ".pushsection .text.slave_entry, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl slave_entry",
    "slave_entry:",
    "jal recomp_slave_reset",
    "nop",
    "j recomp_slave_loop",
    "nop",
    ".globl recomp_launch",
    "recomp_launch:",
    "move $29, $6",
    "move $28, $7",
    "move $25, $4",
    "jalr $25",
    "move $4, $5",
    "j recomp_slave_loop",
    "nop",
    ".set pop",
    ".popsection",
);

#[cfg(feature = "ip35-reset")]
extern "C" {
    /// Vector slot 0x10: clears the processor and waits for a launch.
    pub fn slave_entry() -> !;
}

/// Calls `run(argument)` with those stack and global pointers, then goes back to waiting for a launch.
#[cfg(feature = "ip35-reset")]
#[inline(always)]
pub unsafe fn launch(run: u64, argument: u64, stack: u64, global: u64) -> ! {
    // a call would save the return address on the stack this does not have
    core::arch::asm!("j recomp_launch", in("$4") run, in("$5") argument, in("$6") stack, in("$7") global, options(noreturn))
}

/// Starts the wait for a launch again.
#[cfg(feature = "ip35-reset")]
#[inline(always)]
pub unsafe fn wait_for_launch() -> ! {
    core::arch::asm!("j recomp_slave_loop", options(noreturn))
}
