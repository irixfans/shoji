//! The IOC3 UART ranges the HAL reports with `HalReportResourceUsage`, and the debugger port it
//! names in `KdComPortInUse`. Both use the PCI bus addresses that the firmware tree's
//! SerialController nodes carry and `ioc3ser.sys` claims: BAR0 plus the port's offset, as a PCI
//! port range in memory space, never a mapped virtual address.
use crate::serial_nodes::{PORT_A, PORT_B, PORT_LEN};
use hal_common::resources::{Range, Space, MAX_RANGES};

/// INTERFACE_TYPE PCIBus: the bus a Bridge's cards are on.
const PCI_BUS: u32 = 5;
/// Ports listed per IOC3: A and B.
const PORTS: usize = 2;
/// The IOC3s whose ports fit in one report.
pub const MAX_CARDS: usize = MAX_RANGES / PORTS;

/// An IOC3 card on one of the Bridges' PCI buses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub bus: u32,
    pub device: u32,
    /// PCI address of its memory BAR0.
    pub bar0: u32,
}

/// The card a function-0 configuration header (its first five dwords) describes, if it is an IOC3 with BAR0 placed.
pub fn card(bus: u32, device: u32, cfg: &[u32; 5]) -> Option<Card> {
    let id = cfg[0];
    let is_ioc3 = id as u16 == ioc3::ps2::VENDOR && (id >> 16) as u16 == ioc3::ps2::DEVICE_ID;
    // an unplaced BAR0 is no address to claim
    let bar0 = cfg[4] & !0xf;
    (is_ioc3 && bar0 != 0).then_some(Card { bus, device, bar0 })
}

fn port(card: &Card, offset: u32) -> Range {
    Range { interface_type: PCI_BUS, bus_number: card.bus, space: Space::PortMemory, start: u64::from(card.bar0) + u64::from(offset), length: PORT_LEN }
}

/// Ports A and B of each card (up to [`MAX_CARDS`]), in `out`; the count.
pub fn ranges(cards: &[Card], out: &mut [Range; MAX_RANGES]) -> usize {
    let mut n = 0;
    for c in cards.iter().take(MAX_CARDS) {
        out[n] = port(c, PORT_A);
        out[n + 1] = port(c, PORT_B);
        n += PORTS;
    }
    n
}

/// Port A of the console IOC3 (bus 0, `device`), the HAL's own console and debugger port, as `KdComPortInUse` holds it; 0 for none.
pub fn debugger_port(cards: &[Card], device: u32) -> u32 {
    cards.iter().find(|c| c.bus == 0 && c.device == device).map_or(0, |c| c.bar0 + PORT_A)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: u32 = 0x0003_10a9;

    #[test]
    fn an_ioc3_header_with_a_placed_bar_is_a_card() {
        let cfg = [ID, 0, 0, 0, 0x1000_0000];
        assert_eq!(card(0, 2, &cfg), Some(Card { bus: 0, device: 2, bar0: 0x1000_0000 }));
    }

    #[test]
    fn the_bar_flag_bits_are_masked() {
        assert_eq!(card(1, 3, &[ID, 0, 0, 0, 0x2010_0008]).map(|c| c.bar0), Some(0x2010_0000));
    }

    #[test]
    fn other_cards_and_unplaced_bars_are_not_listed() {
        assert_eq!(card(0, 1, &[0x1020_1077, 0, 0, 0, 0x1000_0000]), None);
        assert_eq!(card(0, 2, &[ID, 0, 0, 0, 0]), None);
        assert_eq!(card(0, 2, &[ID, 0, 0, 0, 0xf]), None);
    }

    #[test]
    fn each_port_is_a_pci_memory_port_range_from_the_bar() {
        let cards = [Card { bus: 0, device: 2, bar0: 0x1000_0000 }, Card { bus: 1, device: 3, bar0: 0x1000_0000 + 0x20_0000 }];
        let mut out = [Range { interface_type: 0, bus_number: 0, space: Space::Memory, start: 0, length: 0 }; MAX_RANGES];
        assert_eq!(ranges(&cards, &mut out), 4);
        let want = |bus, start| Range { interface_type: 5, bus_number: bus, space: Space::PortMemory, start, length: 8 };
        assert_eq!(out[..4], [want(0, 0x1002_0178), want(0, 0x1002_0170), want(1, 0x1022_0178), want(1, 0x1022_0170)]);
    }

    #[test]
    fn more_cards_than_a_report_holds_are_left_out() {
        let cards = [Card { bus: 0, device: 2, bar0: 0x1000_0000 }; MAX_CARDS + 2];
        let mut out = [Range { interface_type: 0, bus_number: 0, space: Space::Memory, start: 0, length: 0 }; MAX_RANGES];
        assert_eq!(ranges(&cards, &mut out), MAX_RANGES);
    }

    #[test]
    fn no_cards_report_nothing() {
        let mut out = [Range { interface_type: 0, bus_number: 0, space: Space::Memory, start: 0, length: 0 }; MAX_RANGES];
        assert_eq!(ranges(&[], &mut out), 0);
    }

    #[test]
    fn the_debugger_port_is_port_a_of_the_console_card_as_the_node_carries_it() {
        let cards = [Card { bus: 1, device: 2, bar0: 0x1020_0000 }, Card { bus: 0, device: 2, bar0: 0x1000_0000 }];
        assert_eq!(debugger_port(&cards, 2), 0x1002_0178);
    }

    #[test]
    fn the_tree_nodes_and_the_report_name_the_same_ranges_as_the_chip_crate_does() {
        assert_eq!((u64::from(PORT_A), u64::from(PORT_B), PORT_LEN), (ioc3::UART_A, ioc3::UART_B, ioc3::uart::PORT_LEN));
        let card = Card { bus: 0, device: 2, bar0: 0x1000_0000 };
        let mut out = [Range { interface_type: 0, bus_number: 0, space: Space::Memory, start: 0, length: 0 }; MAX_RANGES];
        ranges(&[card], &mut out);
        for (range, offset) in out[..2].iter().zip([PORT_A, PORT_B]) {
            let mut b = [0u8; crate::serial_nodes::NODE_BYTES];
            crate::serial_nodes::node_list(card.bar0, offset, 4, &mut b);
            let start = u32::from_le_bytes(b[12..16].try_into().unwrap());
            let len = u32::from_le_bytes(b[20..24].try_into().unwrap());
            assert_eq!((u64::from(start), len), (range.start, range.length));
        }
    }

    #[test]
    fn no_console_card_leaves_the_debugger_port_unset() {
        assert_eq!(debugger_port(&[Card { bus: 1, device: 2, bar0: 0x1020_0000 }], 2), 0);
        assert_eq!(debugger_port(&[], 2), 0);
    }
}
