//! The Express (GR2) board for the Indigo, Indigo2 and Indy XZ: the probe, the microcode image checker and
//! loaders, and the bring-up sequence as data over `gr2-defs`. No SGI microcode lives here; the checker takes
//! the user's files. The console token encoders, the FIFO writer and the 2D head (`gdi`) are the display driver's
//! side, and the text head (`text`) the HAL's.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod bringup;
pub mod cursor;
pub mod did;
pub mod display;
pub mod fifo;
pub mod gdi;
pub mod handover;
pub mod image;
pub mod load;
pub mod loader;
pub mod palette;
pub mod probe;
pub mod refresh;
pub mod start;
pub mod stream;
pub mod text;
pub mod timing;
pub mod token;

#[cfg(test)]
mod tests;

use mmio::Io;

/// How a little-endian CPU reaches the board's byte and half-word ports (request GR2-9). `Narrow` issues the byte and
/// half-word accesses the vendor code does, at the lane-equivalent address (+3 and +2 of the port's word), which is the
/// first thing the host contract advises. The others are its fallback: a word store of the value in the first lane
/// (bits 31:24 for a byte, 31:16 for a half-word), under one of `mmio`'s rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Narrow,
    Through,
    Xor4,
    Reversed,
}

impl Lane {
    /// The word-store rule, None for narrow accesses.
    pub const fn word(self) -> Option<mmio::Lane> {
        match self {
            Lane::Narrow => None,
            Lane::Through => Some(mmio::Lane::Through),
            Lane::Xor4 => Some(mmio::Lane::Xor4),
            Lane::Reversed => Some(mmio::Lane::Reversed),
        }
    }
}

impl From<mmio::Lane> for Lane {
    fn from(l: mmio::Lane) -> Self {
        match l {
            mmio::Lane::Through => Lane::Through,
            mmio::Lane::Xor4 => Lane::Xor4,
            mmio::Lane::Reversed => Lane::Reversed,
        }
    }
}

/// The board's graphics window. Word accesses to RAM, FIFO, microstores and HQ2 registers are the same in
/// both byte orders; the byte and half-word ports are reached through `lane`, the value in the first lane
/// the way the big-endian drivers see them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub base: u64,
    pub lane: Lane,
}

impl Window {
    pub fn rd<B: Io>(&self, b: &mut B, off: u64) -> u32 {
        b.read32(self.base + off)
    }

    pub fn wr<B: Io>(&self, b: &mut B, off: u64, v: u32) {
        b.write32(self.base + off, v)
    }

    pub fn port_rd<B: Io>(&self, b: &mut B, off: u64) -> u8 {
        match self.lane.word() {
            Some(l) => (l.read32(b, self.base + off) >> 24) as u8,
            None => b.read8(self.base + off + 3),
        }
    }

    pub fn port_wr<B: Io>(&self, b: &mut B, off: u64, v: u8) {
        match self.lane.word() {
            Some(l) => l.write32(b, self.base + off, (v as u32) << 24),
            None => b.write8(self.base + off + 3, v),
        }
    }

    pub fn port16_wr<B: Io>(&self, b: &mut B, off: u64, v: u16) {
        match self.lane.word() {
            Some(l) => l.write32(b, self.base + off, (v as u32) << 16),
            None => b.write16(self.base + off + 2, v),
        }
    }
}
