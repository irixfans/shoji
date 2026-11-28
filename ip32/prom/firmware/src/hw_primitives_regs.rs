//! Addresses the small shared helpers touch.

use crate::regs::CRIME_BASE;

/// CRIME identification: the low four bits are the revision.
pub const CRIME_ID: u32 = CRIME_BASE;
/// CRIME free-running timer, 66 ticks to the microsecond.
pub const CRIME_TIMER: u32 = CRIME_BASE + 0x038;
pub const TIMER_TICKS_PER_US: u32 = 66;
