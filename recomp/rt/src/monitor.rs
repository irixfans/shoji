//! An Origin monitor's entry. It is entered before its own mapping exists, so it reaches everything by `jal` until the
//! TLB is written, then moves to the mapped addresses.

use crate::spill::copy_spill;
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
    copy_spill!(),
    // the caller's stack is mapped under its ASID, which the first TLB write drops: use ours, in node memory
    "jal recomp_monitor_stack",
    "nop",
    "move $29, $2",
    "jal recomp_monitor_enter",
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

extern "C" {
    /// The ARCS EnterInteractiveMode vector slot: its Rust half needs the address it was called from. It never returns;
    /// the type is the one SGI's callers cast it to.
    pub fn arc_enter_interactive_mode() -> i64;
    /// Calls `run(argument)` with the stack pointer at `top`; `run` does not return.
    #[link_name = "recomp_run_on_stack"]
    pub fn run_on_stack(top: u64, run: unsafe extern "C" fn(u64), argument: u64) -> !;
    /// Calls `function(x, y, z, function)` with the stack 64 bytes under `top`, or under the current one when `top` is 0,
    /// and returns what it returns.
    #[link_name = "recomp_call_on_stack"]
    pub fn call_on_stack(x: i64, y: i64, z: i64, function: i64, top: u64) -> i64;
}

global_asm!(
    ".pushsection .text.arc_enter_interactive_mode, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl arc_enter_interactive_mode",
    "arc_enter_interactive_mode:",
    "dla $25, recomp_arc_exit",
    "move $5, $31",
    "jr $25",
    "li $4, 4",
    ".set pop",
    ".popsection",
    ".pushsection .text.recomp_run_on_stack, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl recomp_run_on_stack",
    "recomp_run_on_stack:",
    "move $29, $4",
    "move $25, $5",
    "jr $25",
    "move $4, $6",
    ".globl recomp_call_on_stack",
    "recomp_call_on_stack:",
    "daddiu $29, $29, -16",
    "sd $31, 8($29)",
    "bnez $8, 1f",
    "move $25, $7",
    "move $8, $29",
    "1:",
    "sd $29, -32($8)",
    "daddiu $8, $8, -64",
    "jalr $25",
    "move $29, $8",
    "ld $29, 32($29)",
    "ld $31, 8($29)",
    "jr $31",
    "daddiu $29, $29, 16",
    ".set pop",
    ".popsection",
);

/// The global pointer, which a launch uses to pass an argument and our code leaves alone.
#[inline(always)]
pub fn read_global() -> u64 {
    let value: u64;
    unsafe { asm!("move {0}, $28", out(reg) value, options(nomem, nostack)) };
    value
}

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
