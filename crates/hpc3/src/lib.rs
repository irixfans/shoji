//! The HPC3: the single register-access layer ([`Regs`] over a [`Block`] window onto the HPC3 I/O
//! block), the SCSI channel registers, DMA descriptor chains ([`dma`]) and the Ethernet channels
//! ([`enet`]). The WD33C93A and the Seeq 8003 sit behind it and take a [`Regs`].
#![no_std]

use mmio::Block;

pub mod dma;
pub mod enet;

/// Where the first HPC3's register block sits in physical memory, on the Indy and the Indigo2.
pub const PHYS: u32 = 0x1fb8_0000;

/// 8-bit devices behind the HPC3 sit in bits 7:0 of a word. A little-endian
/// byte access at word offset +0 reaches them (big-endian code uses +3).
pub const LANE: u32 = 0;

/// Word registers keep their value for a little-endian CPU on these chips
/// (HPC3 specification: word-oriented code is not endian sensitive).
pub const WORD_SWAP: bool = false;

#[inline]
fn word(v: u32) -> u32 {
    if WORD_SWAP {
        v.swap_bytes()
    } else {
        v
    }
}

/// Where one SCSI channel's registers sit in the HPC3 block.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// Channel DMA registers (channel 0 `+0x10000`, channel 1 `+0x12000`).
    pub dma: u32,
    /// WD33C93A: address/status register at +0, data/command at +4.
    pub wd: u32,
}

impl Layout {
    pub const SCSI0: Layout = Layout { dma: 0x10000, wd: 0x44000 };
    pub const SCSI1: Layout = Layout { dma: 0x12000, wd: 0x4c000 };
    /// Ethernet: `dma` is the receive channel (transmit is 0x2000 on), `wd` the Seeq.
    pub const ENET: Layout = Layout { dma: 0x14000, wd: 0x54000 };
}

pub struct Regs<B: Block> {
    pub b: B,
    pub layout: Layout,
}

impl<B: Block> Regs<B> {
    pub fn new(b: B, layout: Layout) -> Self {
        Regs { b, layout }
    }

    #[inline]
    pub fn read32(&mut self, off: u32) -> u32 {
        word(self.b.read32(off))
    }

    #[inline]
    pub fn write32(&mut self, off: u32, v: u32) {
        self.b.write32(off, word(v));
    }

    #[inline]
    pub fn dev8_read(&mut self, off: u32) -> u8 {
        self.b.read8(off + LANE)
    }

    #[inline]
    pub fn dev8_write(&mut self, off: u32, v: u8) {
        self.b.write8(off + LANE, v);
    }

    #[inline]
    pub fn sync(&mut self) {
        self.b.sync();
    }

    #[inline]
    pub fn stall_us(&mut self, us: u32) {
        self.b.stall_us(us);
    }
}

// ---- SCSI channel registers and bits (HPC3 specification, SCSI section) ----

/// Offsets within a channel's DMA window.
#[derive(Clone, Copy, Debug)]
pub enum Reg {
    Cbp = 0x0000,
    Nbdp = 0x0004,
    Bc = 0x1000,
    Ctrl = 0x1004,
    Gio = 0x1008,
    Dev = 0x100c,
    DmaCfg = 0x1010,
    PioCfg = 0x1014,
}

pub mod ctrl {
    pub const INT: u32 = 1 << 0;
    /// Little-endian data packing. Set for a little-endian CPU.
    pub const ENDIAN_LITTLE: u32 = 1 << 1;
    /// Set: memory to device.
    pub const DIR_OUT: u32 = 1 << 2;
    pub const FLUSH: u32 = 1 << 3;
    pub const ACTIVE: u32 = 1 << 4;
    /// Write-only: while set, a write leaves ch_active as it is.
    pub const ACTIVE_MASK: u32 = 1 << 5;
    /// Set at power-on; must be 0 before ch_active can be set.
    pub const RESET: u32 = 1 << 6;
    pub const PARITY_ERR: u32 = 1 << 7;
}

/// The global GIO miscellaneous register, shared with the Ethernet channels.
pub const GIO_MISC: u32 = 0x30004;
/// GIO_MISC bit 1: descriptors are fetched little-endian. The HAL sets it
/// once; the SCSI driver relies on it and never touches the register.
pub const GIO_MISC_DESC_LITTLE: u32 = 1 << 1;

pub fn set_descriptor_endian_little<B: Block>(r: &mut Regs<B>) {
    let v = r.read32(GIO_MISC);
    r.write32(GIO_MISC, v | GIO_MISC_DESC_LITTLE);
}

impl<B: Block> Regs<B> {
    #[inline]
    pub fn hpc_read(&mut self, r: Reg) -> u32 {
        let o = self.layout.dma + r as u32;
        self.read32(o)
    }

    #[inline]
    pub fn hpc_write(&mut self, r: Reg, v: u32) {
        let o = self.layout.dma + r as u32;
        self.write32(o, v);
    }
}
