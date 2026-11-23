//! The firmware vector entries for Halt, PowerDown, Restart, Reboot and EnterInteractiveMode
//! point here at first. Each calls through the same entry of the vector the parameter block
//! names, which the start-up code has by then pointed at the flash routines.

use crate::config_tree_core::ext::*;
use crate::config_tree_core_regs::SPB_FIRMWARE_VECTOR;

/// Vector word offsets: entries 3 to 7.
const HALT: u32 = 0x0c;
const POWER_DOWN: u32 = 0x10;
const RESTART: u32 = 0x14;
const REBOOT: u32 = 0x18;
const ENTER_INTERACTIVE_MODE: u32 = 0x1c;

/// Call the routine the current vector holds at `offset`.
fn through_vector(offset: u32) {
    let routine = r32(r32(SPB_FIRMWARE_VECTOR) + offset);
    call0(routine);
}

pub extern "C" fn arcs_enter_interactive_stub() {
    through_vector(ENTER_INTERACTIVE_MODE)
}

pub extern "C" fn arcs_halt_stub() {
    through_vector(HALT)
}

pub extern "C" fn arcs_powerdown_stub() {
    through_vector(POWER_DOWN)
}

pub extern "C" fn arcs_restart_stub() {
    through_vector(RESTART)
}

pub extern "C" fn arcs_reboot_stub() {
    through_vector(REBOOT)
}
