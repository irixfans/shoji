//! HPC3 SCSI channel registers and bits (HPC3 specification, SCSI section).

use crate::backend::{Backend, Regs};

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

pub fn set_descriptor_endian_little<B: Backend>(r: &mut Regs<B>) {
    let v = r.read32(GIO_MISC);
    r.write32(GIO_MISC, v | GIO_MISC_DESC_LITTLE);
}

impl<B: Backend> Regs<B> {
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

/// The HPC3 block seen through [`Hw`](crate::hw::Hw), for code written against [`Backend`].
/// `count_hz` is the Count rate, which `stall_us` spins on.
pub struct Window<'a, H: crate::hw::Hw> {
    pub hw: &'a mut H,
    pub count_hz: u32,
}

impl<H: crate::hw::Hw> Backend for Window<'_, H> {
    fn read8(&mut self, off: u32) -> u8 {
        self.hw.read8(crate::map::HPC3 + off)
    }
    fn write8(&mut self, off: u32, v: u8) {
        self.hw.write8(crate::map::HPC3 + off, v)
    }
    fn read32(&mut self, off: u32) -> u32 {
        self.hw.read32(crate::map::HPC3 + off)
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.hw.write32(crate::map::HPC3 + off, v)
    }
    fn sync(&mut self) {
        self.hw.sync()
    }
    fn stall_us(&mut self, us: u32) {
        let ticks = (self.count_hz as u64 * us as u64 / 1_000_000) as u32;
        let t0 = self.hw.count();
        while self.hw.count().wrapping_sub(t0) < ticks {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::HPC3;
    use crate::rec::Recorder;

    #[test]
    fn gio_misc_is_set_through_the_hpc3_window_without_disturbing_other_bits() {
        let mut r = Recorder::new();
        r.set(32, HPC3 + GIO_MISC, 1);
        let w = Window { hw: &mut r, count_hz: 100_000_000 };
        let mut regs = crate::backend::Regs::new(w, crate::backend::Layout::SCSI0);
        set_descriptor_endian_little(&mut regs);
        drop(regs);
        assert_eq!(r.writes32(), [(HPC3 + GIO_MISC, 1 | GIO_MISC_DESC_LITTLE)]);
    }
}
