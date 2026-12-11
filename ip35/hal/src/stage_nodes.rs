//! What the IP35 stage's configuration tree names that Setup or a driver reads back. This file is also compiled into the
//! stage (`devarc/src/ip35.rs`, `#[path]`), so the tree and these tests share one definition. It uses only `core` and `arcfw`.
use arcfw::tree::resource_list;

/// The Cirrus Logic CL-GD5446 (PCI vendor and device): the headless console card, which the CD's own `cirrus.sys` drives.
pub const CIRRUS: (u16, u16) = (0x1013, 0x00b8);

/// The `[Map.Display]` name of the CD's Cirrus entry, and of the entry that loads `vga.sys`. Text-mode Setup stops at a menu for a
/// display it cannot identify.
pub const CIRRUS_NAME: &str = "CIRRUS";
pub const VGA_NAME: &str = "S3";

/// The identifier a fitted PCI display card gets: the Cirrus its own, any other card (QEMU's VGA fixture) the `vga.sys` entry.
pub fn display_name(vendor: u16, device: u16) -> &'static str {
    if (vendor, device) == CIRRUS { CIRRUS_NAME } else { VGA_NAME }
}

/// The Fuel's onboard ISP12160 has two buses, which are `scsi(0)` and `scsi(1)`; ISP1040 option cards number after them so the system disk keeps its path.
pub const ONBOARD_BUSES: usize = 2;

/// The ARC adapter number of the `card`th ISP1040 option card.
pub const fn option_card_number(onboard: bool, card: usize) -> usize {
    if onboard { ONBOARD_BUSES + card } else { card }
}

/// The tree name of SCSI adapter `number`: the onboard chip's buses name the ISP12160 (`ql12160`), the option cards the ISP1040 (the CD's `ql10wnt`).
pub const fn scsi_name(onboard: bool, number: usize) -> &'static str {
    if onboard && number < ONBOARD_BUSES { "QL12160" } else { "QL10WNT" }
}

/// The IOC3's UART registers from its BAR0: port A is the console and debugger port, port B is `ioc3ser`'s.
pub const PORT_A: u32 = 0x2_0178;
pub const PORT_B: u32 = 0x2_0170;
/// The span of one port's byte registers.
pub const PORT_LEN: u32 = 8;
/// Bytes a node's resource list takes: the header, the port and the interrupt.
pub const NODE_BYTES: usize = 40;

/// The resource list of the SerialController node for the IOC3 port at `offset` of a card whose BAR0 is at PCI address `bar0`: a
/// Port descriptor in memory space, then the Interrupt descriptor with the bus level `level` that `HalGetInterruptVector` takes
/// (the Bridge pin plus one). Unknown: the UART's clock, so none is listed. Returns the bytes used.
pub fn ioc3_uart_list(bar0: u32, offset: u32, level: u32, out: &mut [u8; NODE_BYTES]) -> usize {
    resource_list(out, &[(1, [bar0 + offset, 0, PORT_LEN]), (2, [level, level, 0])], &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_cirrus_card_is_named_for_the_cds_cirrus_driver() {
        assert_eq!(display_name(0x1013, 0x00b8), "CIRRUS");
        // QEMU's VGA, an older Cirrus part and a card of another make keep the entry that loads vga.sys
        for (v, d) in [(0x1234, 0x1111), (0x1013, 0x00a0), (0x5333, 0x8811)] {
            assert_eq!(display_name(v, d), "S3");
        }
    }

    #[test]
    fn option_cards_on_a_fuel_number_after_the_onboard_chips_two_buses_and_keep_their_own_driver_name() {
        assert_eq!((option_card_number(true, 0), option_card_number(true, 1)), (2, 3));
        assert_eq!((option_card_number(false, 0), option_card_number(false, 1)), (0, 1));
        assert_eq!((scsi_name(true, 0), scsi_name(true, 1), scsi_name(true, 2)), ("QL12160", "QL12160", "QL10WNT"));
        assert_eq!(scsi_name(false, 0), "QL10WNT");
    }

    #[test]
    fn a_uart_node_holds_a_memory_port_at_bar0_plus_the_offset_and_the_interrupt_level() {
        let mut b = [0u8; NODE_BYTES];
        assert_eq!(ioc3_uart_list(0x1000_0000, PORT_B, 1, &mut b), NODE_BYTES);
        let w: std::vec::Vec<u32> = b.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        // version 1 revision 2, two descriptors; Port (1) device-exclusive (1), flags 0 (memory); start low and high, length;
        // then Interrupt (2) with level, vector and affinity
        assert_eq!(w[..6], [0x0002_0001, 2, 0x0000_0101, 0x1002_0170, 0, 8]);
        assert_eq!(w[6..], [0x0000_0102, 1, 1, 0]);
    }

    #[test]
    fn the_console_port_is_the_one_the_stage_prints_on() {
        // devarc's UART constant is BAR0's window + 0x20178 (port A); ioc3ser takes the other
        assert_eq!((PORT_A, PORT_B), (0x20178, 0x20170));
    }
}
