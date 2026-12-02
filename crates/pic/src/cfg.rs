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

/// Where the stage places the BARs of head 0's onboard devices, a megabyte each so a window serves one. The firmware that ran
/// before the stage leaves them unset, and a driver reads the BAR from configuration space.
pub const IOC4_BAR0: u32 = 0x1000_0000;
pub const ISP12160_BAR1: u32 = 0x1020_0000;
pub const BCM5701_BAR0: u32 = 0x1040_0000;

/// A BAR the stage sets: its configuration register and bus address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub reg: u16,
    pub addr: u32,
}

/// The BAR to set for the device with identity word `id` (vendor in the low half), if the stage places it.
pub const fn onboard_bar(id: u32) -> Option<Bar> {
    match id {
        0x100a_10a9 => Some(Bar { reg: 0x10, addr: IOC4_BAR0 }),
        0x1216_1077 => Some(Bar { reg: 0x14, addr: ISP12160_BAR1 }),
        0x1645_14e4 => Some(Bar { reg: 0x10, addr: BCM5701_BAR0 }),
        _ => None,
    }
}

impl Head {
    /// Sets the device's BAR and turns on memory decoding and bus mastering.
    pub fn place_bar<B: Io>(self, b: &mut B, device: u8, bar: Bar) {
        self.cfg_write32(b, device, 0, bar.reg, bar.addr);
        self.cfg_write32(b, device, 0, 0x04, 0x6);
    }
}
