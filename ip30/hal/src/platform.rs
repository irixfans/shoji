//! The platform configuration data (design 6): little-endian words on the ARC system node that
//! tell the HAL what the firmware stage found. Without the block the Octane's defaults apply.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    /// The Octane and the Octane2 (IP30).
    Octane,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    pub board: Board,
    /// The onboard Bridge's widget (15): the slots NT sees as PCI bus 0.
    pub bridge_widget: u8,
    /// HEART's Crossbow widget (8), which the Bridge's interrupt packets and direct map name.
    pub heart_widget: u8,
    pub cpus: u8,
    /// Bridge pin of the IOC3 SuperIO interrupt: 4 on the Octane.
    pub ioc3_pin: u8,
    pub ioc3_device: u8,
    /// Bit n set: a card sits in device slot n. The firmware stage probes; the HAL must not, since
    /// an empty slot's configuration read ends in a bus error that NT 4.0's R10000 kernel path
    /// turns into a bug check.
    pub pci_present: u8,
    /// The Bridges beyond the onboard one, PCI buses 1 and 2 in this order: the PCI module and a one-slot PCI adapter.
    pub expansions: [Option<Expansion>; MAX_EXPANSIONS],
}

/// A Bridge on a Crossbow port of its own: the PCI module (widget 13) or a one-slot PCI adapter (an XIO port, 9 to 12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expansion {
    pub widget: u8,
    /// Bit n set: a card sits in device slot n. The stage probes only the devices the board has.
    pub present: u8,
}

pub const MAX_EXPANSIONS: usize = 2;
/// The module's port and its slots 1 to 3 as configuration devices 1 to 3 (inferred). Devices 0 and 4 to 7 are unknown, so refused.
pub const MODULE_WIDGET: u8 = 13;
pub const MODULE_DEVICES: u8 = 0b0000_1110;
/// A one-slot adapter's slot is device 1 (inferred, the same step as the module's).
pub const ADAPTER_DEVICES: u8 = 0b0000_0010;
/// PCI buses NT sees, the onboard one included.
pub const MAX_BUSES: usize = 1 + MAX_EXPANSIONS;
/// A device number no slot has.
const NO_DEVICE: u8 = 0xff;
/// HEART's level 0 vectors below the onboard Bridge's pins (8 to 15) belong to the expansions' pins.
pub const EXPANSION_VECTORS: u8 = 8;

pub const VERSION: u32 = 4;
pub const WORDS: usize = 8;
/// The block with the expansions after the eight words: a count, then a widget and a device mask each. No expansion: version 4.
pub const EXPANSION_VERSION: u32 = 5;
pub const EXPANSION_WORDS: usize = WORDS + 1 + 2 * MAX_EXPANSIONS;

impl Platform {
    pub const OCTANE: Platform = Platform {
        board: Board::Octane,
        bridge_widget: 15,
        heart_widget: heart::WIDGET,
        cpus: 1,
        ioc3_pin: 4,
        ioc3_device: 2,
        pci_present: 0b0000_1111,
        expansions: [None; MAX_EXPANSIONS],
    };

    /// Words: version, board kind (4 Octane), Bridge widget, HEART widget, CPU count, IOC3 pin, IOC3
    /// device, the mask of occupied device slots; version 5 adds the expansions. `None` when the block is short, of another version
    /// or names a value out of range, so a bad block is not half used.
    pub fn parse(w: &[u32]) -> Option<Platform> {
        if w.len() < WORDS || !matches!(w[0], VERSION | EXPANSION_VERSION) {
            return None;
        }
        let board = match w[1] {
            4 => Board::Octane,
            _ => return None,
        };
        let small = |v: u32, max: u32| (v <= max).then_some(v as u8);
        Some(Platform {
            board,
            bridge_widget: small(w[2], 15).filter(|&v| v != 0)?,
            heart_widget: small(w[3], 15).filter(|&v| v != 0)?,
            cpus: small(w[4], crate::irq::MAX_CPUS as u32).filter(|&v| v != 0)?,
            ioc3_pin: small(w[5], bridge::PINS as u32 - 1)?,
            ioc3_device: small(w[6], bridge::DEVICES as u32 - 1)?,
            pci_present: small(w[7], 0xff)?,
            expansions: if w[0] == EXPANSION_VERSION { parse_expansions(&w[WORDS..])? } else { [None; MAX_EXPANSIONS] },
        })
    }

    /// The onboard Bridge's slots as the PCI code sees them. Every present slot is a function NT may see:
    /// the two ISP1040s, the IOC3 and the audio chip.
    pub fn slots(&self) -> bridge::pci::Slots {
        bridge::pci::Slots { widget: self.bridge_widget, head: None, present: self.pci_present, skip: None, ioc3_device: self.ioc3_device, ioc3_pin: self.ioc3_pin }
    }

    /// PCI buses NT sees: the onboard Bridge's, then each expansion's.
    pub fn buses(&self) -> u8 {
        1 + self.expansions.iter().flatten().count() as u8
    }

    /// The expansion that is PCI bus `bus` (1 and up).
    pub fn expansion(&self, bus: u8) -> Option<Expansion> {
        self.expansions.iter().flatten().nth(usize::from(bus.checked_sub(1)?)).copied()
    }

    /// The widget of PCI bus `bus`'s Bridge.
    pub fn widget_of(&self, bus: u8) -> Option<u8> {
        if bus == 0 { Some(self.bridge_widget) } else { self.expansion(bus).map(|e| e.widget) }
    }

    /// PCI bus `bus`'s slots; `None` for a bus the machine lacks. An expansion names no IOC3: an add-in one reaches its pin as INTB.
    pub fn bus_slots(&self, bus: u8) -> Option<bridge::pci::Slots> {
        if bus == 0 {
            return Some(self.slots());
        }
        let e = self.expansion(bus)?;
        Some(bridge::pci::Slots { widget: e.widget, head: None, present: e.present, skip: None, ioc3_device: NO_DEVICE, ioc3_pin: 0 })
    }

    /// The Bridge pins of expansion `bus` a card can raise: INTA and INTC at its device's own pin, INTB and INTD at the pin with bit 2
    /// flipped (`bridge::pci::octane_module_pin`, a software expectation: the IRIX kernel's rule; no board trace is held).
    pub fn expansion_pins(&self, bus: u8) -> u8 {
        let Some(e) = self.expansion(bus) else { return 0 };
        heart::module_pins(e.present)
    }

    /// The HEART vector of expansion `bus`'s pin `pin`: 0 up over the pins `expansion_pins` names, in bus order. The vector is the OS's
    /// choice; two valid expansions need at most eight, clear of the onboard Bridge's 8 to 15.
    pub fn expansion_vector(&self, bus: u8, pin: u8) -> Option<u8> {
        if pin >= bridge::PINS || self.expansion_pins(bus) >> pin & 1 == 0 {
            return None;
        }
        let before: u32 = (1..bus).map(|b| self.expansion_pins(b).count_ones()).sum();
        let below = (self.expansion_pins(bus) & ((1u16 << pin) - 1) as u8).count_ones();
        Some((before + below) as u8)
    }

    /// The expansion pin that raises HEART vector `vector`.
    pub fn expansion_source(&self, vector: u8) -> Option<(u8, u8)> {
        (1..self.buses()).find_map(|bus| (0..bridge::PINS).find(|&pin| self.expansion_vector(bus, pin) == Some(vector)).map(|pin| (bus, pin)))
    }

    /// Every HEART vector bit the HAL routes a Bridge pin to.
    pub fn owned_vectors(&self) -> u64 {
        heart::pin_vectors((1..self.buses()).map(|b| self.expansion_pins(b).count_ones()).sum())
    }

    /// Whether HEART level 0 vector `v` is free for a widget that raises its own interrupt: not one of the Bridge pins' vectors.
    pub fn direct_vector(&self, v: u8) -> bool {
        v < 16 && self.owned_vectors() >> v & 1 == 0
    }
}

/// Parses the words after a version 5 block's eight: the expansion count, then a widget and a device mask each. The module is at
/// widget 13 and takes devices 1 to 3; an adapter is at an XIO port, 9 to 12, and takes device 1. Anything else is refused.
fn parse_expansions(w: &[u32]) -> Option<[Option<Expansion>; MAX_EXPANSIONS]> {
    let n = *w.first()? as usize;
    if n > MAX_EXPANSIONS || w.len() < 1 + 2 * n {
        return None;
    }
    let mut out = [None; MAX_EXPANSIONS];
    for (i, pair) in w[1..1 + 2 * n].chunks(2).enumerate() {
        let widget = u8::try_from(pair[0]).ok().filter(|v| (9..=MODULE_WIDGET).contains(v))?;
        let allowed = if widget == MODULE_WIDGET { MODULE_DEVICES } else { ADAPTER_DEVICES };
        let present = u8::try_from(pair[1]).ok().filter(|m| m & !allowed == 0)?;
        if out[..i].iter().flatten().any(|e: &Expansion| e.widget == widget) {
            return None;
        }
        out[i] = Some(Expansion { widget, present });
    }
    Some(out)
}

/// `CmResourceTypeDeviceSpecific` in a `CM_PARTIAL_RESOURCE_DESCRIPTOR`.
const DEVICE_SPECIFIC: u8 = 5;

impl Platform {
    /// Reads the platform words out of the system node's configuration data: a partial resource
    /// list (version and revision, a count) whose one descriptor is device specific, with the
    /// words after its 12-byte header (data size and two reserved words). `None` for anything
    /// else, so a node without the block falls back to the defaults.
    pub fn from_resource_list(data: &[u8]) -> Option<Platform> {
        let word = |i: usize| data.get(4 * i..4 * i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if word(1)? != 1 || word(2)? as u8 != DEVICE_SPECIFIC {
            return None;
        }
        let size = word(3)? as usize;
        if size < 4 * WORDS || data.len() < 24 + size {
            return None;
        }
        let n = (size / 4).min(EXPANSION_WORDS);
        let mut w = [0u32; EXPANSION_WORDS];
        for (i, v) in w.iter_mut().enumerate().take(n) {
            *v = word(6 + i)?;
        }
        Platform::parse(&w[..n])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: [u32; WORDS] = [4, 4, 15, 8, 1, 4, 2, 0x0f];

    #[test]
    fn a_block_parses_into_the_platform() {
        let p = Platform::parse(&[4, 4, 15, 8, 1, 4, 2, 0x07]).unwrap();
        assert_eq!((p.bridge_widget, p.heart_widget, p.cpus, p.ioc3_pin, p.ioc3_device), (15, 8, 1, 4, 2));
        assert_eq!(p.pci_present, 0x07);
        assert_eq!(Platform::parse(&DEFAULT), Some(Platform::OCTANE));
    }

    #[test]
    fn a_block_may_name_two_processors() {
        let p = Platform::parse(&[4, 4, 15, 8, 2, 4, 2, 0x0f]).unwrap();
        assert_eq!(p.cpus, 2);
    }

    #[test]
    fn a_bad_block_is_refused_whole() {
        assert_eq!(Platform::parse(&DEFAULT[..4]), None);
        assert_eq!(Platform::parse(&[3, 4, 15, 8, 1, 4, 2, 0x0f]), None, "the Origin 300's layout");
        assert_eq!(Platform::parse(&[4, 1, 15, 8, 1, 4, 2, 0x0f]), None, "no such board");
        assert_eq!(Platform::parse(&[4, 4, 0, 8, 1, 4, 2, 0x0f]), None, "no Bridge");
        assert_eq!(Platform::parse(&[4, 4, 15, 0, 1, 4, 2, 0x0f]), None, "no HEART");
        assert_eq!(Platform::parse(&[4, 4, 15, 8, 3, 4, 2, 0x0f]), None, "two processors at most");
        assert_eq!(Platform::parse(&[4, 4, 15, 8, 0, 4, 2, 0x0f]), None, "no processor");
        assert_eq!(Platform::parse(&[4, 4, 15, 8, 1, 8, 2, 0x0f]), None, "pin out of range");
        assert_eq!(Platform::parse(&[4, 4, 15, 8, 1, 4, 2, 0x1ff]), None, "slot mask out of range");
    }

    fn list(words: &[u32]) -> std::vec::Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn the_block_the_stage_publishes_parses_out_of_its_resource_list() {
        let d = list(&[0x0002_0001, 1, 5, 32, 0, 0, 4, 4, 15, 8, 1, 4, 2, 0x0f]);
        let p = Platform::from_resource_list(&d).unwrap();
        assert_eq!((p.bridge_widget, p.heart_widget, p.ioc3_device, p.pci_present), (15, 8, 2, 0x0f));
    }

    #[test]
    fn a_node_without_the_block_has_none() {
        assert_eq!(Platform::from_resource_list(&[]), None);
        // a serial controller's list: three descriptors, the first a port
        assert_eq!(Platform::from_resource_list(&list(&[0x0002_0001, 3, 0x0003_0001, 0, 0, 0x1000])), None);
        // the right descriptor but a short data area
        assert_eq!(Platform::from_resource_list(&list(&[0x0002_0001, 1, 5, 8, 0, 0, 4, 4])), None);
    }

    /// Version 5: the stage found the module at widget 13 with cards in slots 1 and 2 and an adapter at widget 10 with its card.
    const WITH_BOTH: [u32; 13] = [5, 4, 15, 8, 1, 4, 2, 0x0f, 2, 13, 0b0110, 10, 0b0010];

    #[test]
    fn a_version_5_block_lists_the_expansions_in_bus_order() {
        let p = Platform::parse(&WITH_BOTH).unwrap();
        assert_eq!(p.expansions, [Some(Expansion { widget: 13, present: 0b0110 }), Some(Expansion { widget: 10, present: 0b0010 })]);
        assert_eq!((p.buses(), p.widget_of(0), p.widget_of(1), p.widget_of(2), p.widget_of(3)), (3, Some(15), Some(13), Some(10), None));
        let one = Platform::parse(&[5, 4, 15, 8, 1, 4, 2, 0x0f, 1, 10, 0b0010]).unwrap();
        assert_eq!((one.buses(), one.widget_of(1), one.widget_of(2)), (2, Some(10), None), "an adapter alone is bus 1");
        let none = Platform::parse(&[5, 4, 15, 8, 1, 4, 2, 0x0f, 0]).unwrap();
        assert_eq!(none, Platform::OCTANE, "a stage that found no expansion says so");
        assert_eq!(Platform::OCTANE.buses(), 1);
    }

    #[test]
    fn a_version_4_block_has_no_expansion() {
        assert!(Platform::parse(&DEFAULT).unwrap().expansions.iter().all(Option::is_none));
        // trailing words of a version 4 block are not an expansion list
        let p = Platform::parse(&[4, 4, 15, 8, 1, 4, 2, 0x0f, 1, 13, 0b0010]).unwrap();
        assert_eq!(p.buses(), 1);
    }

    #[test]
    fn a_bad_expansion_list_is_refused_whole() {
        let at = |tail: &[u32]| Platform::parse(&[&[5, 4, 15, 8, 1, 4, 2, 0x0f][..], tail].concat());
        assert!(at(&[1, 13, 0b1110]).is_some(), "the module with all three slots");
        assert_eq!(at(&[]), None, "no count");
        assert_eq!(at(&[3, 13, 0b10, 12, 0b10, 11, 0b10]), None, "more than the HAL has buses for");
        assert_eq!(at(&[2, 13, 0b10]), None, "a list shorter than its count");
        assert_eq!(at(&[1, 14, 0b10]), None, "widget 14 is not assigned");
        assert_eq!(at(&[1, 15, 0b10]), None, "the onboard Bridge is not an expansion");
        assert_eq!(at(&[1, 8, 0b10]), None, "nor is HEART");
        assert_eq!(at(&[1, 0x10d, 0b10]), None);
        assert_eq!(at(&[2, 13, 0b10, 13, 0b100]), None, "one Bridge per widget");
        // chips devices/octane-pci-module: whether devices 0 and 4 to 7 answer is unknown, so they are refused
        assert_eq!(at(&[1, 13, 0b0000_0001]), None, "device 0");
        assert_eq!(at(&[1, 13, 0b0001_0010]), None, "device 4");
        assert_eq!(at(&[1, 11, 0b0000_0100]), None, "an adapter has the one slot");
    }

    #[test]
    fn the_stages_version_5_block_parses_out_of_its_resource_list() {
        let d = list(&[0x0002_0001, 1, 5, 52, 0, 0, 5, 4, 15, 8, 2, 4, 2, 0x0f, 2, 13, 0b1110, 10, 0b0010]);
        let p = Platform::from_resource_list(&d).unwrap();
        assert_eq!((p.cpus, p.buses(), p.expansion(1).map(|e| e.present)), (2, 3, Some(0b1110)));
        let short = list(&[0x0002_0001, 1, 5, 40, 0, 0, 5, 4, 15, 8, 2, 4, 2, 0x0f, 2, 13]);
        assert_eq!(Platform::from_resource_list(&short), None, "a list cut short is no block");
    }

    #[test]
    fn each_buss_slots_are_its_own_bridges() {
        let p = Platform::parse(&WITH_BOTH).unwrap();
        let s = p.bus_slots(1).unwrap();
        assert_eq!((s.widget, s.head, s.present, s.skip, s.ioc3_device), (13, None, 0b0110, None, 0xff));
        assert_eq!(p.bus_slots(2).unwrap().widget, 10);
        assert_eq!(p.bus_slots(0), Some(p.slots()));
        assert_eq!(p.bus_slots(3), None);
    }

    #[test]
    fn a_card_in_slot_n_is_configuration_device_n_and_an_empty_device_is_not_read() {
        use mmio::rec::Recorder;
        let p = Platform::parse(&WITH_BOTH).unwrap();
        let s = p.bus_slots(1).unwrap();
        let mut r = Recorder::new();
        let cfg = |d: u64| 0x1d00_0000 + 0x2_0000 + d * 0x1000;
        r.regs.insert(cfg(2), 0x2200_1077);
        let mut b = [0u8; 4];
        assert_eq!(bridge::pci::config_read(&mut r, &s, 2, 0, &mut b), 4);
        assert_eq!(u16::from_le_bytes([b[0], b[1]]), 0x1077);
        assert!(r.io_reads().iter().all(|a| *a == (cfg(2), 4)), "only the card's own dword is read");
        let reads = r.io_reads().len();
        // slot 3 is not marked, slot 4 is refused: the answer is "no device here" with no access
        let mut v = [0u8; 2];
        for slot in [3, 4, 0] {
            assert_eq!(bridge::pci::config_read(&mut r, &s, slot, 0, &mut v), 2);
            assert_eq!(v, [0xff, 0xff]);
        }
        assert_eq!(r.io_reads().len(), reads);
    }

    #[test]
    fn expansion_pins_follow_the_devices_and_each_gets_a_vector_below_the_onboard_bridges() {
        let p = Platform::parse(&WITH_BOTH).unwrap();
        assert_eq!((p.expansion_pins(1), p.expansion_pins(2), p.expansion_pins(0), p.expansion_pins(3)), (0b0110_0110, 0b0010_0010, 0, 0));
        assert_eq!([2, 6].map(|pin| p.expansion_vector(1, pin)), [Some(1), Some(3)]);
        assert_eq!([1, 5].map(|pin| p.expansion_vector(2, pin)), [Some(4), Some(5)]);
        assert_eq!(p.expansion_vector(1, 3), None, "slot 3 is empty");
        assert_eq!(p.expansion_vector(1, 8), None);
        assert_eq!((p.expansion_source(5), p.expansion_source(6)), (Some((2, 5)), None));
        assert_eq!(p.owned_vectors(), 0xff00 | 0b11_1111);
        assert_eq!(Platform::OCTANE.owned_vectors(), 0xff00);
        assert_eq!([0, 2, 7, 8, 15, 16].map(|v| Platform::OCTANE.direct_vector(v)), [true, true, true, false, false, false]);
        assert_eq!([5, 6, 7].map(|v| p.direct_vector(v)), [false, true, true], "the six pins hold 0 to 5");
        // the worst case the parser admits still fits vectors 0 to 7
        let worst = Platform::parse(&[5, 4, 15, 8, 1, 4, 2, 0x0f, 2, 13, 0b1110, 9, 0b0010]).unwrap();
        assert_eq!(worst.expansion_vector(2, 5), Some(7));
        assert_eq!(worst.owned_vectors(), 0xffff);
    }
}
