//! The address-space base `boot -n` forms the top of free memory in.

/// The start of the cached, unmapped window: a page number shifted left by 12 and or-ed with this is its address.
pub const KSEG0: u32 = 0x8000_0000;
