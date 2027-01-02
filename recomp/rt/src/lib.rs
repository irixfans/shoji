//! What the generated PROM crates reach the machine through, with the only inline assembly they have: one MIPS IV privileged
//! instruction per function (no select field, no hazard nops), the exception entry, device windows and SGI's tables.
#![no_std]
// Safety, for every function here: kernel mode, and the caller owns what the instruction changes.
#![allow(clippy::missing_safety_doc)]
#![feature(asm_experimental_arch)]
// `return_address` is LLVM's, which Rust exposes no other way
#![cfg_attr(target_pointer_width = "32", feature(link_llvm_intrinsics), allow(internal_features))]

pub mod bus;
#[cfg(all(any(feature = "ip27-reset", feature = "ip35-reset"), target_pointer_width = "64"))]
mod cache;
mod entry;
#[cfg(target_pointer_width = "64")]
mod spill;
#[cfg(target_pointer_width = "64")]
mod fault;
#[cfg(all(feature = "monitor-entry", target_pointer_width = "64"))]
mod monitor;
#[cfg(all(feature = "ip24-reset", target_pointer_width = "32", target_endian = "little"))]
pub mod nt_ip24;
#[cfg(target_pointer_width = "32")]
mod o32;
#[cfg(all(any(feature = "ip27-reset", feature = "ip35-reset"), target_pointer_width = "64"))]
mod reset;
#[cfg(all(feature = "ip24-reset", target_pointer_width = "32"))]
mod reset_ip24;
#[cfg(all(feature = "ip24-reset", target_pointer_width = "32"))]
pub mod packed;
#[cfg(all(feature = "ip30-reset", target_pointer_width = "64"))]
mod reset_ip30;
#[cfg(target_pointer_width = "64")]
mod sn;
mod window;

#[cfg(all(any(feature = "ip27-reset", feature = "ip35-reset"), target_pointer_width = "64"))]
pub use cache::{claim_dcache_lines, clear_dcache, clear_icache, clear_scache};
pub use entry::{exception_entry_address, Frame};
#[cfg(target_pointer_width = "64")]
pub use fault::{arm_fault_return, longjmp, return_from_fault, save_gpr_context, setjmp};
#[cfg(target_pointer_width = "64")]
pub use sn::report_fault;
#[cfg(all(feature = "monitor-entry", target_pointer_width = "64"))]
pub use monitor::{arc_enter_interactive_mode, call_on_stack, install_vectors, monitor_entry, read_global, run_on_stack};
#[cfg(all(any(feature = "ip27-reset", feature = "ip35-reset"), target_pointer_width = "64"))]
pub use reset::{launch, reset_entry, slave_entry, wait_for_launch};
#[cfg(all(feature = "ip24-reset", target_pointer_width = "32"))]
pub use reset_ip24::reset_entry;
#[cfg(all(feature = "ip30-reset", target_pointer_width = "64"))]
pub use reset_ip30::reset_entry;
#[cfg(target_pointer_width = "32")]
pub use o32::{call_on_stack, longjmp, read_sp, restore_fp, run_on_stack, save_fp, setjmp};
pub use window::{be_read16, be_read32, be_read64, be_read8, Window};
#[cfg(target_pointer_width = "32")]
pub use window::{bus_load64, bus_read, bus_store64, bus_write, load64, read_halves, store64};
#[cfg(target_pointer_width = "64")]
pub use window::NodeWindow;

use core::arch::asm;

#[cfg(target_pointer_width = "32")]
extern "C" {
    #[link_name = "llvm.returnaddress"]
    fn llvm_return_address(level: i32) -> *const u8;
}

/// Where the function this is inlined into returns to. That function must be `#[inline(never)]`.
#[cfg(target_pointer_width = "32")]
#[inline(always)]
pub unsafe fn return_address() -> u32 {
    llvm_return_address(0) as u32
}

// The registers are named because rustc otherwise hands a 32-bit operand `$at` on the 64-bit targets.
pub unsafe fn mfc0<const REG: u8>() -> u32 {
    let v: u32;
    asm!("mfc0 $2, ${reg}", out("$2") v, reg = const REG, options(nostack));
    v
}

pub unsafe fn mtc0<const REG: u8>(v: u32) {
    asm!("mtc0 $4, ${reg}", in("$4") v, reg = const REG, options(nostack));
}

/// The floating-point moves take a register's bits as they are; the caller has enabled the FPU.
pub unsafe fn mfc1<const REG: u8>() -> u32 {
    let v: u32;
    asm!("mfc1 $2, $f{reg}", out("$2") v, reg = const REG, options(nostack));
    v
}

pub unsafe fn mtc1<const REG: u8>(v: u32) {
    asm!("mtc1 $4, $f{reg}", in("$4") v, reg = const REG, options(nostack));
}

/// The FPU's control registers: 0 is FIR, 31 is FCSR.
pub unsafe fn cfc1<const REG: u8>() -> u32 {
    let v: u32;
    asm!("cfc1 $2, ${reg}", out("$2") v, reg = const REG, options(nostack));
    v
}

pub unsafe fn ctc1<const REG: u8>(v: u32) {
    asm!("ctc1 $4, ${reg}", in("$4") v, reg = const REG, options(nostack));
}

#[cfg(target_pointer_width = "64")]
pub unsafe fn dmfc1<const REG: u8>() -> u64 {
    let v: u64;
    asm!("dmfc1 {v}, $f{reg}", v = out(reg) v, reg = const REG, options(nostack));
    v
}

#[cfg(target_pointer_width = "64")]
pub unsafe fn dmtc1<const REG: u8>(v: u64) {
    asm!("dmtc1 {v}, $f{reg}", v = in(reg) v, reg = const REG, options(nostack));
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

/// Takes the breakpoint exception with the instruction's whole 20-bit code, as SGI's compiled checks do.
pub unsafe fn trap<const CODE: u32>() {
    // the assembler takes the field as two 10-bit halves
    asm!("break {hi}, {lo}", hi = const CODE >> 10, lo = const CODE & 0x3ff, options(nostack));
}

/// Spacing for a CP0 hazard.
#[inline(always)]
pub unsafe fn nop() {
    asm!("nop", options(nostack));
}
