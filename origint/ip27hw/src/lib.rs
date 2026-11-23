//! Origin (IP27 software platform) register access. Nothing else in OrigiNT issues a device
//! load or store, a CACHE operation or a coprocessor 0 access.
//!
//! A 32-bit kernel cannot form an I/O-space address, so device registers are reached with a
//! 64-bit physical address through the KX window ([`Backend::io_read`]). [`rule`] holds the
//! byte-order choices, [`mmio::Mmio`] is the hardware and [`rec::Recorder`] the host-test double.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(any(test, feature = "rec"))]
extern crate std;

pub mod backend;
pub mod map;
pub mod rule;
pub mod xbow;

#[cfg(target_arch = "mips")]
mod asm;
#[cfg(target_arch = "mips")]
pub mod mmio;
#[cfg(any(test, feature = "rec"))]
pub mod rec;

pub use backend::Backend;
