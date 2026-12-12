//! The VPro (Odyssey) board of the Octane2, Fuel, Tezro and Onyx 350 as a chip crate over `odsy-defs`: the widget probe,
//! the command FIFO writer, the words of a quad fill and of a PIO pixel cell, and the display driver head that sends them.
//! Only what a public driver (OpenBSD's text console) has run on a real board is here; the rest of the design waits for a bench.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(test)]
extern crate std;

pub mod dcd2;
pub mod display;
pub mod fifo;
pub mod genlock;
pub mod gdi;
pub mod head;
pub mod i2c;
pub mod intr;
pub mod modeset;
pub mod probe;
pub mod setup;
pub mod startup;
pub mod timing;
pub mod ucode;
pub mod words;

pub use cmd_core::Stall;
pub use gdi::Gdi;
pub use mmio::mapped;

use mmio::{Io, Lane};

/// The board's register window: the widget's base address and the rule its words reach a little-endian CPU by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub base: u64,
    pub lane: Lane,
}

impl Window {
    pub fn rd<B: Io>(&self, b: &mut B, off: u32) -> u32 {
        self.lane.read32(b, self.base + off as u64)
    }

    pub fn wr<B: Io>(&self, b: &mut B, off: u32, v: u32) {
        self.lane.write32(b, self.base + off as u64, v)
    }

    /// A doubleword store: `hi` is the word the board takes first.
    pub fn wr64<B: Io>(&self, b: &mut B, off: u32, hi: u32, lo: u32) {
        self.lane.write64(b, self.base + off as u64, (hi as u64) << 32 | lo as u64)
    }
}

#[cfg(test)]
mod tests;
