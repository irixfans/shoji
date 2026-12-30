//! The segment SGI calls `post1`: memory sizing, the first-page test, the
//! power-on diagnostic and the copy of the firmware to RAM. Entered by the
//! first-stage loader with the start reason, the firmware segment and the
//! battery counter.

#![cfg_attr(not(test), no_std)]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

pub mod logic;
mod lz4;
pub mod regs;

#[cfg(target_arch = "mips")]
pub mod hw;

#[cfg(target_arch = "mips")]
pub mod boot;
#[cfg(target_arch = "mips")]
mod cache;
#[cfg(target_arch = "mips")]
pub mod diag;
#[cfg(target_arch = "mips")]
mod mem;
#[cfg(target_arch = "mips")]
mod memtest;
#[cfg(target_arch = "mips")]
mod mte;
