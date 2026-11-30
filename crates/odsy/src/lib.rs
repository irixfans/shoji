//! The VPro (Odyssey) board of the Octane2, Fuel, Tezro and Onyx 350 as a chip crate over `odsy-defs`: the widget probe,
//! the command FIFO writer, the words of a quad fill and of a PIO pixel cell, and the display driver head that sends them.
//! Only what a public driver (OpenBSD's text console) has run on a real board is here; the rest of the design waits for a bench.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod fifo;
pub mod gdi;
pub mod probe;
pub mod words;

pub use gdi::Gdi;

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
}

#[cfg(test)]
mod tests;
