//! Physical map of the O2 as NT sees it (windo2 design, section 2). Addresses are KSEG1.

pub const fn kseg1(phys: u32) -> u32 {
    0xa000_0000 | phys
}

pub const KSEG0: u32 = 0x8000_0000;

pub const CRIME: u32 = kseg1(0x1400_0000);
pub const CRIME_ID: u32 = CRIME;
pub const CRIME_CONTROL: u32 = CRIME + 0x08;
pub const CRIME_INT_STATUS: u32 = CRIME + 0x10;
pub const CRIME_INT_MASK: u32 = CRIME + 0x18;
pub const CRIME_TIMER: u32 = CRIME + 0x38;
/// CRIME CPU interface control: bit 11 is the cold reset.
pub const CRIME_CONTROL_COLD_RESET: u64 = 1 << 11;

/// MACE PCI bridge revision word.
pub const MACE_PCI_REV: u32 = kseg1(0x1f08_000c);

/// MACE PCI bridge registers.
pub const MACE_PCI: u32 = kseg1(0x1f08_0000);
/// MACE PCI control: bits 0..7 let PCI interrupt pins 0..7 through to CRIME causes 8..15.
pub const MACE_PCI_CONTROL: u32 = MACE_PCI + 0x08;

pub const MACE_ISA: u32 = kseg1(0x1f31_0000);
pub const MACE_ISA_MISC: u32 = MACE_ISA + 0x08;
pub const MACE_ISA_INT_STATUS: u32 = MACE_ISA + 0x10;
pub const MACE_ISA_INT_MASK: u32 = MACE_ISA + 0x18;
/// MACE miscellaneous control bit 0: boot flash write enable.
pub const MACE_ISA_MISC_FLASH_WRITE: u64 = 1;

pub const UART1: u32 = kseg1(0x1f39_0000);
pub const UART2: u32 = kseg1(0x1f39_8000);
pub const RTC: u32 = kseg1(0x1f3a_0000);
pub const FLASH: u32 = kseg1(0x1fc0_0000);
pub const FLASH_ENV: u32 = FLASH + 0x4000;

pub const GBE: u32 = kseg1(0x1600_0000);
