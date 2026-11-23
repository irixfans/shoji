//! The CRIME bank-control registers the size routine reads.

use crate::regs::CRIME_BASE;

/// Bank 0's register; the other seven follow at doubleword steps.
pub const CRIME_BANK0: u32 = CRIME_BASE + 0x208;
pub const BANK_STEP: u32 = 8;
pub const BANK_COUNT: u32 = 8;

/// The firmware's own ranges in physical memory: permanent text and data, a temporary range
/// above it and one below.
pub const FIRMWARE_PERMANENT_BASE: u32 = 0x100_0000;
pub const FIRMWARE_TEMPORARY_BASE: u32 = 0x110_0000;
pub const FIRMWARE_TEMPORARY_LOW_BASE: u32 = 0xd5_0000;
