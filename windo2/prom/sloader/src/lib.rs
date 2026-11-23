//! First-stage loader for the O2 PROM.
//!
//! The segment SGI calls `sloader`: reset, the vectors, the stack in cache,
//! the finder for `post1` and `firmware`, the hand-off to `post1`, and the
//! serial recovery loader it falls back to. What the firmware and `post1`
//! depend on sits at SGI's addresses (see `link.ld`).

#![cfg_attr(not(test), no_std)]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

pub mod hw;
pub mod loader;
pub mod regs;
pub mod segment;
pub mod serial;

#[cfg(target_arch = "mips")]
mod reset;
