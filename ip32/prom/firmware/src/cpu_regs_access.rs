//! The CPU's own registers as functions: what the rest of the firmware calls
//! instead of touching coprocessor 0 itself.

use crate::hw;

/// PRId, with the second R5000 part number (implementation 0x28) rewritten to the first (0x23).
pub fn read_prid_normalised() -> u32 {
    crate::cpu::prid_normalised()
}

pub fn get_config_register() -> u32 {
    hw::config()
}

pub fn get_count_register() -> u32 {
    hw::count()
}

pub fn get_status_register() -> u32 {
    hw::status()
}

/// Write Status and return the register as read back.
pub fn set_status_register(v: u32) -> u32 {
    hw::set_status(v);
    hw::status()
}
