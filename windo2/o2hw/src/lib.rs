//! O2 register access. Nothing else in windo2 issues an MMIO load or store.
//! `Backend` is the raw access, `Mmio` the hardware, `Recorder` the host-test double.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(any(test, feature = "rec"))]
extern crate std;

pub mod backend;
pub mod map;
pub mod rule;

#[cfg(target_arch = "mips")]
mod asm;
#[cfg(target_arch = "mips")]
pub mod mmio;
#[cfg(any(test, feature = "rec"))]
pub mod rec;

pub use backend::Backend;
