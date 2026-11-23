//! HPC3 Ethernet channel registers and bits (HPC3 specification, section 3.2).
//! Receive is at `Layout::dma`, transmit 0x2000 on; reset and configuration are shared.

use crate::backend::{Backend, Regs};

/// Channel base offsets from `Layout::dma`.
pub const RX: u32 = 0;
pub const TX: u32 = 0x2000;

/// Register offsets within a channel.
pub mod reg {
    /// Next descriptor pointer; the start writes it.
    pub const NBDP: u32 = 0x0004;
    pub const CTRL: u32 = 0x1004;
}

/// Receive channel only (shared by the pair).
pub mod pair {
    pub const RESET: u32 = 0x1014;
    pub const DMACFG: u32 = 0x1018;
    pub const PIOCFG: u32 = 0x101c;
}

pub mod ctrl {
    /// Little-endian data packing for this channel. Set for a little-endian CPU.
    pub const ENDIAN_LITTLE: u32 = 1 << 8;
    pub const ACTIVE: u32 = 1 << 9;
    /// Write-only: while set, a write leaves ch_active as it is.
    pub const ACTIVE_MASK: u32 = 1 << 10;
    /// Receive only: a frame was longer than its buffer. Cleared by reading the register.
    pub const RBO: u32 = 1 << 11;
    /// Transmit only: late collision (status bit 4).
    pub const LATE_COLLISION: u32 = 1 << 4;
}

pub mod reset {
    /// Resets the channels and the Seeq. Set at power-on; must be 0 before ch_active.
    pub const CH_RESET: u32 = 1 << 0;
    /// Write 1 to clear the Ethernet interrupt (not RBO); reads 1 while it is pending.
    pub const CLRINT: u32 = 1 << 1;
}

/// PIO and DMA cycle counts: reset leaves 16 cycles per state, far too slow.
/// These are the values Linux `sgiseeq` programs (software expectation).
pub const PIOCFG: u32 = 0x161;
pub const DMACFG: u32 = (1 << 15) | (1 << 14) | (1 << 13) | (3 << 16) | 0x026;

impl<B: Backend> Regs<B> {
    #[inline]
    pub fn enet_read(&mut self, chan: u32, off: u32) -> u32 {
        let o = self.layout.dma + chan + off;
        self.read32(o)
    }

    #[inline]
    pub fn enet_write(&mut self, chan: u32, off: u32, v: u32) {
        let o = self.layout.dma + chan + off;
        self.write32(o, v);
    }
}
