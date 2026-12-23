//! What the generated PROM crates reach the machine through, with the only inline assembly they have: one MIPS IV privileged
//! instruction per function (no select field, no hazard nops), the exception entry, device windows and SGI's tables.
#![no_std]
// Safety, for every function here: kernel mode, and the caller owns what the instruction changes.
#![allow(clippy::missing_safety_doc)]
#![feature(asm_experimental_arch)]

mod entry;
#[cfg(target_pointer_width = "32")]
mod o32;
mod window;

pub use entry::{exception_entry_address, Frame};
#[cfg(target_pointer_width = "32")]
pub use o32::{call_on_stack, longjmp, restore_fp, run_on_stack, save_fp, setjmp};
pub use window::{be_read16, be_read32, be_read64, be_read8, Window};
#[cfg(target_pointer_width = "64")]
pub use window::NodeWindow;

use core::arch::asm;

// The registers are named because rustc otherwise hands a 32-bit operand `$at` on the 64-bit targets.
pub unsafe fn mfc0<const REG: u8>() -> u32 {
    let v: u32;
    asm!("mfc0 $2, ${reg}", out("$2") v, reg = const REG, options(nostack));
    v
}

pub unsafe fn mtc0<const REG: u8>(v: u32) {
    asm!("mtc0 $4, ${reg}", in("$4") v, reg = const REG, options(nostack));
}

#[cfg(target_pointer_width = "64")]
pub unsafe fn dmfc0<const REG: u8>() -> u64 {
    let v: u64;
    asm!("dmfc0 {v}, ${reg}", v = out(reg) v, reg = const REG, options(nostack));
    v
}

#[cfg(target_pointer_width = "64")]
pub unsafe fn dmtc0<const REG: u8>(v: u64) {
    asm!("dmtc0 {v}, ${reg}", v = in(reg) v, reg = const REG, options(nostack));
}

/// CACHE with operation code `OP` on the line `addr` names.
pub unsafe fn cache<const OP: u8>(addr: usize) {
    asm!("cache {op}, 0({addr})", op = const OP, addr = in(reg) addr, options(nostack));
}

/// Reads the TLB entry Index names into EntryHi, EntryLo0, EntryLo1 and PageMask.
pub unsafe fn tlbr() {
    asm!("tlbr", options(nostack));
}

/// Writes the TLB entry Index names.
pub unsafe fn tlbwi() {
    asm!("tlbwi", options(nostack));
}

/// Writes the TLB entry Random names.
pub unsafe fn tlbwr() {
    asm!("tlbwr", options(nostack));
}

/// Sets Index to the entry that matches EntryHi.
pub unsafe fn tlbp() {
    asm!("tlbp", options(nostack));
}

pub unsafe fn sync() {
    asm!("sync", options(nostack));
}

/// Takes the breakpoint exception with `CODE`, as SGI's compiled checks do.
pub unsafe fn trap<const CODE: u32>() {
    asm!("break {code}", code = const CODE, options(nostack));
}

/// Spacing for a CP0 hazard.
#[inline(always)]
pub unsafe fn nop() {
    asm!("nop", options(nostack));
}
