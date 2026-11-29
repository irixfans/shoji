//! The order a driver looks for the card in: every PCI bus from 0 upward, every device number on each.

use crate::{DEVICE, VENDOR};

/// Device numbers on a bus; a slot number's low five bits, with function 0.
pub const SLOTS_PER_BUS: u32 = 32;
/// PCI bus numbers are eight bits wide.
pub const MAX_BUSES: u32 = 256;

/// Finds the first RAD1 as `(bus, slot, revision)`. `get(bus, slot, cfg)` stands for `HalGetBusData`: it fills `cfg` with the
/// slot's configuration space and returns the byte count. Zero for slot 0 means the bus does not exist, which ends the scan;
/// a short count on any other slot is an empty slot.
pub fn find_on_buses(mut get: impl FnMut(u32, u32, &mut [u32; 64]) -> usize) -> Option<(u32, u32, u8)> {
    let mut cfg = [0u32; 64];
    for bus in 0..MAX_BUSES {
        for slot in 0..SLOTS_PER_BUS {
            let n = get(bus, slot, &mut cfg);
            if n == 0 && slot == 0 {
                return None;
            }
            if n >= 0x14 && cfg[0] as u16 == VENDOR && (cfg[0] >> 16) as u16 == DEVICE {
                return Some((bus, slot, cfg[2] as u8));
            }
        }
    }
    None
}
