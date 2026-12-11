//! `HalTranslateBusAddress` for the ISA interface type. The board has no ISA bus; the legacy VGA ports and memory are decoded by the
//! PCI card that is a VGA controller, so a miniport written for ISA (the CD's `cirrus.sys`, `vga.sys`) gets them through that card's bus.
use bridge::pci::{legacy_vga, ISA};

/// What a translation for an interface type and address becomes.
#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    /// Not an ISA request: translate it as asked.
    AsAsked,
    /// Translate it as a PCI address on this NT bus.
    Pci(u32),
    /// An ISA request with nothing behind it: no such address.
    Refuse,
}

/// Routes ISA bus 0's legacy VGA ports and memory to the PCI bus `vga_bus` finds a VGA controller on. Other ISA addresses have no
/// decoder on the board (unknown: whether the IOC3's or the bridge's legacy ranges answer them), so they are refused.
pub fn route(interface: u32, bus_number: u32, addr: u64, space: u32, vga_bus: impl FnOnce() -> Option<u32>) -> Route {
    if interface != ISA {
        return Route::AsAsked;
    }
    if bus_number != 0 || !legacy_vga(addr, space) {
        return Route::Refuse;
    }
    vga_bus().map_or(Route::Refuse, Route::Pci)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bridge::pci::{SPACE_IO, SPACE_MEMORY};

    #[test]
    fn other_interface_types_are_translated_as_asked_and_never_look_for_a_card() {
        assert_eq!(route(5, 1, 0x3c0, SPACE_IO, || panic!("no scan")), Route::AsAsked);
        assert_eq!(route(0, 0, 0x3c0, SPACE_IO, || panic!("no scan")), Route::AsAsked);
    }

    #[test]
    fn the_legacy_vga_ports_and_memory_go_to_the_bus_with_the_vga_card() {
        assert_eq!(route(ISA, 0, 0x3c0, SPACE_IO, || Some(1)), Route::Pci(1));
        assert_eq!(route(ISA, 0, 0xb_8000, SPACE_MEMORY, || Some(2)), Route::Pci(2));
    }

    #[test]
    fn isa_without_a_vga_card_or_outside_the_vga_ranges_is_refused() {
        assert_eq!(route(ISA, 0, 0x3c0, SPACE_IO, || None), Route::Refuse);
        assert_eq!(route(ISA, 0, 0x3f8, SPACE_IO, || panic!("no scan")), Route::Refuse);
        assert_eq!(route(ISA, 1, 0x3c0, SPACE_IO, || panic!("no scan")), Route::Refuse);
        assert_eq!(route(ISA, 0, 0xa_0000, SPACE_IO, || panic!("no scan")), Route::Refuse);
    }
}
