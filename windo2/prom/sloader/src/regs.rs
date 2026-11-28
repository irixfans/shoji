//! Every hardware address the loader names. The one file with address
//! literals outside the reset assembly's immediates.
//!
//! CRIME has no register unit in the chips repository yet, so its names
//! follow the register census in `devices/crime/crime.h`; MACE's follow
//! `devices/mace/registers.toml`. These move to the generated crate when
//! the CRIME unit exists. Addresses are KSEG1 (uncached).

pub const CRIME_BASE: u32 = 0xb400_0000;
/// CRIME control (`CRM_CONTROL`); bits 13:12 are tested at reset.
pub const CRIME_CONTROL: u32 = CRIME_BASE + 0x008;
/// CRIME free-running timer (`CRM_TIMER`).
pub const CRIME_TIMER: u32 = CRIME_BASE + 0x038;
/// CRIME memory controller control (`MC_CONTROL`).
pub const CRIME_MC_CONTROL: u32 = CRIME_BASE + 0x200;
/// CRIME `MC_ECC_REPLACE`; the re-entry stores the start reason here.
pub const CRIME_MC_ECC_REPLACE: u32 = CRIME_BASE + 0x270;

/// MACE ISA ring base; bit 0 holds the ISA bus and its UARTs in reset.
pub const MACE_ISA_RING_BASE: u32 = 0xbf31_0000;
/// MACE ISA miscellaneous register: bit 0 enables flash writes, bits 5:4
/// are the two lamps. Two 32-bit halves; the low half is at +4.
pub const MACE_ISA_MISC: u32 = MACE_ISA_RING_BASE + 8;
pub const ISA_MISC_FLASH_WRITE: u32 = 0x1;
pub const ISA_MISC_LAMPS: u32 = 0x30;

/// MACE UART ports. One byte per register, registers 0x100 apart, on the
/// last byte lane of each doubleword.
pub const UART_A_BASE: u32 = 0xbf39_0000;
pub const UART_B_BASE: u32 = 0xbf39_8000;
pub const UART_FCR_LANE: u32 = 0x207;
const UART_A: u32 = UART_A_BASE + 7;
pub const UART_DATA: u32 = UART_A;
pub const UART_IER: u32 = UART_A + 0x100;
pub const UART_FCR: u32 = UART_A + 0x200;
pub const UART_LCR: u32 = UART_A + 0x300;
pub const UART_MCR: u32 = UART_A + 0x400;
pub const UART_LSR: u32 = UART_A + 0x500;
pub const LSR_DATA_READY: u8 = 0x01;
pub const LSR_ERRORS: u8 = 0x0e;
pub const LSR_OVERRUN: u8 = 0x02;
pub const LSR_PARITY: u8 = 0x04;
pub const LSR_FRAMING: u8 = 0x08;
pub const LSR_BREAK: u8 = 0x10;
pub const LSR_TX_EMPTY: u8 = 0x20;
pub const MCR_DTR: u8 = 0x01;

/// The ISA window's first byte lane, where the clock chip's bytes sit.
pub const RTC_RAM: u32 = 0xbf3a_0007;
/// Battery RAM byte holding the count of resets.
pub const RTC_RESET_COUNT: u32 = RTC_RAM + 0x3f00;

/// The flash part and the part of it the serial recovery loader may program.
pub const FLASH_BASE: u32 = 0xbfc0_0000;
pub const FLASH_END: u32 = 0xbfc8_0000;
pub const FLASH_WRITABLE_FROM: u32 = 0xbfc0_4000;
/// How far up the flash this build sits: 0, but for the little-endian loader of the dual-order image.
pub const FLASH_SHIFT: u32 = match u32::from_str_radix(env!("FLASH_SHIFT"), 10) {
    Ok(v) => v,
    Err(_) => panic!("FLASH_SHIFT is not a number"),
};

/// With the divisor latch open the data and interrupt-enable registers hold
/// the baud divisor's low and high bytes.
pub const UART_DLL: u32 = UART_DATA;
pub const UART_DLM: u32 = UART_IER;
