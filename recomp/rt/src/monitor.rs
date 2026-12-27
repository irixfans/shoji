//! The IO6 monitor's entry. It is entered before its own mapping exists, so it reaches everything by `jal` until the
//! TLB is written, then moves to the mapped addresses.

use core::arch::{asm, global_asm};

extern "C" {
    /// Where the image's entry slot jumps, with the CPU PROM's argument.
    pub fn monitor_entry() -> !;
}

global_asm!(
    ".pushsection .text.monitor_entry, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl monitor_entry",
    "monitor_entry:",
    "move $20, $4",
    // the code the image carries after its data, to where it is linked: by how far we run from our linked address
    "bal 3f",
    "nop",
    "3:",
    "dla $8, 3b",
    "dsubu $8, $31, $8",
    "dla $9, recomp_spill_load",
    "daddu $9, $9, $8",
    "dla $10, recomp_spill_start",
    "daddu $10, $10, $8",
    "dla $11, recomp_spill_end",
    "daddu $11, $11, $8",
    // zero here on a second entry: the clearing below has taken the copy's source
    "lw $12, 0($9)",
    "beqz $12, 5f",
    "nop",
    "4:",
    "sltu $12, $10, $11",
    "beqz $12, 5f",
    "nop",
    "lw $12, 0($9)",
    "sw $12, 0($10)",
    // out of the data cache, and no stale instructions
    "cache 0x15, 0($10)",
    "cache 0x10, 0($10)",
    "daddiu $9, $9, 4",
    "b 4b",
    "daddiu $10, $10, 4",
    "5:",
    "sync",
    // the caller's stack is mapped under its ASID, which the first TLB write drops: use ours, in node memory
    "dli $2, 0x9200000001600000",
    "ld $2, 0($2)",
    "andi $2, $2, 0x0000ff00",
    "dsll $2, $2, 24",
    "dli $29, 0xa800000001ca7470",
    "daddu $29, $29, $2",
    "jal recomp_monitor_map",
    "nop",
    "dla $25, 1f",
    "jr $25",
    "nop",
    "1:",
    // SGI's monitor starts its main routine this far below the top
    "daddiu $29, $2, -4128",
    "move $4, $20",
    "jal recomp_monitor_start",
    "move $5, $2",
    "2:",
    "b 2b",
    "nop",
    ".set pop",
    ".popsection",
);

// The words copied to each low-memory vector: the handler is in another segment, out of a `j`'s reach.
global_asm!(
    ".pushsection .text.vector_stub, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".set noat",
    ".globl vector_stub",
    "vector_stub:",
    "dla $26, exception_entry",
    "jr $26",
    "nop",
    ".globl vector_stub_end",
    "vector_stub_end:",
    ".set pop",
    ".popsection",
);

/// Puts the stub at the refill, XTLB refill, cache error and general vectors and clears Status.BEV, so a fault reaches
/// this image's handler instead of the CPU PROM's.
///
/// # Safety
/// Takes the node's low memory; the caller's image must stay mapped.
pub unsafe fn install_vectors() {
    extern "C" {
        static vector_stub: u32;
        static vector_stub_end: u32;
    }
    let start = core::ptr::addr_of!(vector_stub);
    let words = (core::ptr::addr_of!(vector_stub_end) as usize - start as usize) / 4;
    for vector in [0usize, 0x80, 0x100, 0x180] {
        let to = (0xffff_ffff_8000_0000 + vector) as *mut u32;
        for word in 0..words {
            core::ptr::write_volatile(to.add(word), core::ptr::read_volatile(start.add(word)));
            // out of the data cache, and no stale instructions
            crate::cache::<0x15>(to.add(word) as usize);
            crate::cache::<0x10>(to.add(word) as usize);
        }
    }
    asm!("sync", options(nostack));
    crate::mtc0::<12>(crate::mfc0::<12>() & !0x40_0000);
}
