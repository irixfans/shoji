//! The O2's hardware backend: device registers through KSEG1 (the chips are in `crime` and `mace`),
//! and the R5000's CACHE, coprocessor 0 and TLB operations through hand-written assembly.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(target_arch = "mips")]
mod asm;
#[cfg(target_arch = "mips")]
mod mmio;

#[cfg(target_arch = "mips")]
pub use mmio::Mmio;
