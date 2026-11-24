//! Physical addresses of the blocks the HAL touches (design section 2). The hardware backend
//! reaches them through KSEG1; nothing here is a virtual address.

pub const KSEG0: u32 = 0x8000_0000;
pub const KSEG1: u32 = 0xa000_0000;

pub use mc::{MC, MC_RPSS};
pub const HPC3: u32 = 0x1fb8_0000;
pub use ioc2::{INT2, INT3, IOC};
pub use ds1386::RTC;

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
