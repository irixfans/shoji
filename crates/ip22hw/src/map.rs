//! Physical addresses of the blocks the HAL touches (design section 2). The hardware backend
//! reaches them through KSEG1; nothing here is a virtual address.

pub const KSEG0: u32 = 0x8000_0000;
pub const KSEG1: u32 = 0xa000_0000;

pub const MC: u32 = 0x1fa0_0000;
/// MC refresh-period counter, 100 ns per tick.
pub const MC_RPSS: u32 = 0x1fa0_1000;
pub const HPC3: u32 = 0x1fb8_0000;
pub const IOC: u32 = 0x1fbd_9800;
/// Indy (IOC2): INT3 inside the IOC.
pub const INT3: u32 = IOC + 0x80;
/// Indigo2: a separate INT2 block. Its register layout beyond the address is unknown.
pub const INT2: u32 = 0x1fbd_9000;
pub const RTC: u32 = HPC3 + 0x60000;

/// 8-bit devices: a word access to these is a bug (design section 3).
pub const BYTE_DEVICES: [(u32, u32); 5] = [
    (HPC3 + 0x44000, 8),
    (HPC3 + 0x4c000, 8),
    (HPC3 + 0x54000, 0x100),
    (INT2, 0xc00),
    (RTC, 0x10000),
];

pub fn is_byte_device(phys: u32) -> bool {
    BYTE_DEVICES.iter().any(|&(base, len)| phys >= base && phys < base + len)
}
