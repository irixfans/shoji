//! The Indy's way into the NT ARC layer: our little-endian PROM's hand-over, and the bank move under it.

#[path = "../../../ip22/prom/src/handover.rs"]
pub mod handover;

/// Writes MEMCFG0 and MEMCFG1 and jumps, touching no RAM in between: the stack goes with the banks.
pub unsafe fn move_banks_and_jump(memcfg0: u32, memcfg1: u32, entry: u32, arg: u32) -> ! {
    core::arch::asm!(
        ".set push", ".set noreorder", ".set noat",
        // interrupts off, and exceptions to the flash
        "lui $10, 0x2040", "mtc0 $10, $12", "nop", "nop", "nop",
        // the MC, at a little-endian CPU's addresses
        "lui $10, 0xbfa0", "sw $8, 0xc0($10)", "sw $9, 0xc8($10)",
        "jr $25", "nop",
        ".set pop",
        in("$4") arg, in("$8") memcfg0, in("$9") memcfg1, in("$25") entry, options(noreturn),
    )
}
