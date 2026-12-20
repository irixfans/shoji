//! Where a miniport looks for its IOC3: every PCI bus from 0 upward, every device on each. The IP27 boards have it on bus 0; the
//! IP35 HAL numbers the IO-8's and the Fuel's IOC3 head as bus 1.

/// Device numbers on a bus.
pub const SLOTS_PER_BUS: u32 = 8;
/// A bus the HAL reports is below this; PCI bus numbers are eight bits wide.
pub const MAX_BUSES: u32 = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found {
    pub bus: u32,
    pub slot: u32,
    /// Memory BAR0 with its flag bits clear.
    pub bar0: u32,
    pub command: u16,
    /// The Interrupt Line byte (0x3c).
    pub interrupt_line: u8,
}

impl Found {
    /// The bus level to register INTA at. The IP35 HAL reports its Bridge pin plus one in the Interrupt Line byte (1 to 8); without one, the
    /// device number plus one, which is the pin on the IP27 boards.
    pub fn interrupt_level(&self) -> u32 {
        match self.interrupt_line {
            l @ 1..=8 => l as u32,
            _ => (self.slot & 31) + 1,
        }
    }
}

/// Finds the first IOC3. `get(bus, slot, cfg)` stands for `HalGetBusData`: it fills `cfg` (the first 0x40 bytes of the slot's
/// configuration space) and returns the byte count. Zero for slot 0 means the bus does not exist, which ends the scan; a short count
/// on any other slot is an empty slot.
pub fn find_on_buses(vendor: u16, device: u16, mut get: impl FnMut(u32, u32, &mut [u32; 16]) -> usize) -> Option<Found> {
    let mut cfg = [0u32; 16];
    for bus in 0..MAX_BUSES {
        for slot in 0..SLOTS_PER_BUS {
            cfg.fill(0);
            let n = get(bus, slot, &mut cfg);
            if n == 0 && slot == 0 {
                return None;
            }
            if n >= 0x40 && cfg[0] as u16 == vendor && (cfg[0] >> 16) as u16 == device {
                return Some(Found { bus, slot, bar0: cfg[4] & !0xf, command: cfg[1] as u16, interrupt_line: cfg[15] as u8 });
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    const V: u16 = 0x10a9;
    const D: u16 = 0x0003;

    /// Bus `buses` and above do not exist; the IOC3 is at (`bus`, `slot`); other slots are empty (two bytes).
    fn bus_data(buses: u32, at: Option<(u32, u32)>) -> impl FnMut(u32, u32, &mut [u32; 16]) -> usize {
        move |bus, slot, cfg| {
            if bus >= buses {
                return 0;
            }
            if at == Some((bus, slot)) {
                cfg[0] = V as u32 | (D as u32) << 16;
                cfg[1] = 0x0006;
                cfg[4] = 0x1000_0008;
                return 0x40;
            }
            cfg[0] = 0xffff;
            2
        }
    }

    #[test]
    fn the_ioc3_on_bus_1_is_found_with_its_bar_and_command() {
        let f = find_on_buses(V, D, bus_data(2, Some((1, 4)))).unwrap();
        assert_eq!(f, Found { bus: 1, slot: 4, bar0: 0x1000_0008 & !0xf, command: 6, interrupt_line: 0 });
    }

    #[test]
    fn bus_0_is_still_scanned_first_and_empty_slots_do_not_end_a_bus() {
        let f = find_on_buses(V, D, bus_data(2, Some((0, 7)))).unwrap();
        assert_eq!((f.bus, f.slot), (0, 7));
    }

    #[test]
    fn the_scan_stops_at_the_first_bus_that_does_not_exist() {
        let mut seen = std::vec::Vec::new();
        let mut inner = bus_data(2, None);
        assert_eq!(find_on_buses(V, D, |b, s, c| { seen.push(b); inner(b, s, c) }), None);
        assert_eq!(seen.iter().max(), Some(&2));
    }

    #[test]
    fn the_interrupt_line_byte_is_kept_and_is_the_level_when_it_names_a_bridge_pin() {
        let with = |line: u32| {
            let mut inner = bus_data(2, Some((1, 4)));
            find_on_buses(V, D, |b, s, c| { let n = inner(b, s, c); c[15] = 0x0100 | line; n }).unwrap()
        };
        assert_eq!(with(1).interrupt_line, 1);
        assert_eq!([1, 6, 8].map(|l| with(l).interrupt_level()), [1, 6, 8], "the level the HAL named, not the device number plus one");
    }

    #[test]
    fn with_no_level_in_the_line_byte_the_level_is_the_device_number_plus_one() {
        let found = |slot, interrupt_line| Found { bus: 0, slot, bar0: 0, command: 0, interrupt_line };
        // an unset line (0), the PCI "unknown" 0xff and anything past the Bridge's eight pins name no pin
        assert_eq!([0, 0xff, 9].map(|l| found(3, l).interrupt_level()), [4, 4, 4]);
        assert_eq!(found(2 | 1 << 5, 0).interrupt_level(), 3, "the function bits are not the device");
    }

    #[test]
    fn another_vendors_card_is_not_taken() {
        assert_eq!(find_on_buses(V, D + 1, bus_data(2, Some((1, 4)))), None);
    }
}
