//! PCI configuration cycles through a head (type 0 only). The chip takes 32-bit accesses; narrower
//! fields are edited by read-modify-write, as the stock PROM does.
use crate::{Head, SLOTS};
use mmio::Io;

pub const CFG0: u64 = 0x2_0000;

/// Configuration device number of internal slot `slot`: device 0 is the PIC itself.
pub const fn device_of_slot(slot: u8) -> u8 {
    slot + 1
}

/// Whether `device` is one of the four configuration devices that answer (1 to 4).
pub const fn answers(device: u8) -> bool {
    device >= 1 && device <= SLOTS
}

/// Offset in the head of configuration register `reg` (dword aligned) of `device`, function `func`.
pub const fn offset(device: u8, func: u8, reg: u16) -> u64 {
    CFG0 + device as u64 * 0x1000 + func as u64 * 0x100 + reg as u64
}

impl Head {
    pub fn cfg_read32<B: Io>(self, b: &mut B, device: u8, func: u8, reg: u16) -> u32 {
        b.io_read(self.base() + offset(device, func, reg & !3), 4) as u32
    }

    pub fn cfg_write32<B: Io>(self, b: &mut B, device: u8, func: u8, reg: u16, v: u32) {
        b.io_write(self.base() + offset(device, func, reg & !3), 4, v as u64);
    }

    pub fn cfg_read16<B: Io>(self, b: &mut B, device: u8, func: u8, reg: u16) -> u16 {
        (self.cfg_read32(b, device, func, reg) >> (8 * (reg & 2))) as u16
    }

    pub fn cfg_read8<B: Io>(self, b: &mut B, device: u8, func: u8, reg: u16) -> u8 {
        (self.cfg_read32(b, device, func, reg) >> (8 * (reg & 3))) as u8
    }

    pub fn cfg_write16<B: Io>(self, b: &mut B, device: u8, func: u8, reg: u16, v: u16) {
        let sh = 8 * (reg & 2);
        let old = self.cfg_read32(b, device, func, reg);
        self.cfg_write32(b, device, func, reg, old & !(0xffff << sh) | (v as u32) << sh);
    }

    pub fn cfg_write8<B: Io>(self, b: &mut B, device: u8, func: u8, reg: u16, v: u8) {
        let sh = 8 * (reg & 3);
        let old = self.cfg_read32(b, device, func, reg);
        self.cfg_write32(b, device, func, reg, old & !(0xff << sh) | (v as u32) << sh);
    }
}
