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
    pub const SCSI1: Layout = Layout { dma: 0x12000, wd: 0x48000 };
    /// The SCSI channels in order; the Indy has the first only.
    pub const SCSI: [Layout; 2] = [Layout::SCSI0, Layout::SCSI1];
    /// Ethernet: `dma` is the receive channel (transmit is 0x2000 on), `wd` the Seeq.
    pub const ENET: Layout = Layout { dma: 0x14000, wd: 0x54000 };
}

/// Bytes a SCSI channel's WD33C93A window and its DMA registers span.
pub const SCSI_CHIP_LEN: u32 = 0x400;
pub const SCSI_DMA_LEN: u32 = 0x2000;
/// The INT3 local 0 bit of each channel's chip interrupt (board wiring: chips devices/int2, software expectation).
pub const SCSI_IRQ_BIT: [u32; 2] = [1, 2];

/// Which SCSI channel a miniport's find-adapter call is for. `chip` is the WD33C93A window start the configuration tree
/// gave, 0 when it gave none; bit n of `claimed` is set for a channel already taken. With no range only the first call has
/// an answer (the Indy's), and no channel is handed out twice.
pub fn scsi_channel_for(chip: u32, claimed: u32) -> Option<usize> {
    let n = if chip == 0 { 0 } else { Layout::SCSI.iter().position(|l| PHYS + l.wd == chip)? };
    (claimed >> n & 1 == 0 && (chip != 0 || claimed == 0)).then_some(n)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The PROM and IRIX reach controller 1's chip at 0x1fbc8000 and iris decodes it only there.
    #[test]
    fn the_second_chip_is_at_the_address_the_prom_uses() {
        assert_eq!(PHYS + Layout::SCSI1.wd, 0x1fbc_8000);
        assert_eq!(PHYS + Layout::SCSI1.dma, 0x1fb9_2000);
    }

    #[test]
    fn a_tree_range_selects_its_channel_once() {
        assert_eq!(scsi_channel_for(0x1fbc_4000, 0), Some(0));
        assert_eq!(scsi_channel_for(0x1fbc_8000, 0), Some(1));
        assert_eq!(scsi_channel_for(0x1fbc_8000, 1), Some(1));
        assert_eq!(scsi_channel_for(0x1fbc_4000, 1), None, "taken");
        assert_eq!(scsi_channel_for(0x1fbc_8000, 2), None, "taken");
        assert_eq!(scsi_channel_for(0x1fbd_0000, 0), None, "not a SCSI chip");
    }

    #[test]
    fn no_range_means_the_indys_one_controller_and_only_once() {
        assert_eq!(scsi_channel_for(0, 0), Some(0));
        assert_eq!(scsi_channel_for(0, 1), None);
        assert_eq!(scsi_channel_for(0, 2), None);
    }
}
