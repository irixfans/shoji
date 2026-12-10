//! The order a driver looks for the card in: every PCI bus from 0 upward, every device number on each.

use crate::{DEVICE, VENDOR};

/// Device numbers on a bus; a slot number's low five bits, with function 0.
pub const SLOTS_PER_BUS: u32 = 32;
/// PCI bus numbers are eight bits wide.
pub const MAX_BUSES: u32 = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found {
    pub bus: u32,
    pub slot: u32,
    pub revision: u8,
    pub subsystem_vendor: u16,
    pub subsystem_device: u16,
}

/// Finds the first ICE1724. `get(bus, slot, cfg)` stands for `HalGetBusData`: it fills `cfg` with the slot's configuration space
/// and returns the byte count. Zero for slot 0 means the bus does not exist, which ends the scan; a short count on any other slot is
/// an empty slot, so a bus with nothing in slot 0 is still scanned.
pub fn find_on_buses(mut get: impl FnMut(u32, u32, &mut [u32; 64]) -> usize) -> Option<Found> {
    let mut cfg = [0u32; 64];
    for bus in 0..MAX_BUSES {
        for slot in 0..SLOTS_PER_BUS {
            cfg.fill(0);
            let n = get(bus, slot, &mut cfg);
            if n == 0 && slot == 0 {
                return None;
            }
            // the subsystem IDs are at 0x2c, so the slot must have returned at least that much
            if n >= 0x30 && cfg[0] as u16 == VENDOR && (cfg[0] >> 16) as u16 == DEVICE {
                return Some(Found {
                    bus,
                    slot,
                    revision: cfg[2] as u8,
                    subsystem_vendor: cfg[11] as u16,
                    subsystem_device: (cfg[11] >> 16) as u16,
                });
            }
        }
    }
    None
}
