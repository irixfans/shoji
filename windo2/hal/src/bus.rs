//! Bus address translation (design 3.8). MIPS has no port space, so I/O ports come back as
//! memory addresses.

const INTERNAL: u32 = 0;
const PCI_BUS: u32 = 5;
const SPACE_MEMORY: u32 = 0;
const SPACE_IO: u32 = 1;

/// PCI I/O window: 32 MiB at physical 0x1800_0000. The model reverses bytes within each aligned
/// word (port a^3), so stock miniports' natural-address port reads need its little-endian lane mode.
const PCI_IO_BASE: u64 = 0x1800_0000;
const PCI_IO_SIZE: u64 = 32 << 20;
/// PCI memory above 0x8000_0000 is reached through the high window: CPU = PCI + 2^33.
const PCI_MEM_HIGH_BASE: u64 = 0x2_0000_0000;

/// Returns the CPU physical address and the address space it is in, or `None` for a bus
/// or range the O2 does not have.
pub fn translate(interface: u32, bus: u32, addr: u64, space: u32) -> Option<(u64, u32)> {
    match (interface, bus) {
        (INTERNAL, 0) => Some((addr, SPACE_MEMORY)),
        (PCI_BUS, 0) if space == SPACE_IO => (addr < PCI_IO_SIZE).then_some((PCI_IO_BASE + addr, SPACE_MEMORY)),
        (PCI_BUS, 0) if space == SPACE_MEMORY => Some((PCI_MEM_HIGH_BASE + addr, SPACE_MEMORY)),
        _ => None,
    }
}

/// The uncached KSEG1 alias of a KSEG0 address, and the way back.
pub fn kseg1_alias(kseg0: u32) -> u32 {
    kseg0 | 0x2000_0000
}

pub fn kseg0_of(kseg1: u32) -> u32 {
    kseg1 & !0x2000_0000
}

/// The physical address behind a KSEG0 or KSEG1 address.
pub fn kseg_phys(addr: u32) -> u64 {
    (addr & 0x1fff_ffff) as u64
}

/// A bus-master address for RAM at `phys` (below 256 MiB): physical plus the DMA view.
pub fn dma_logical(phys: u64, view_base: u32) -> u64 {
    phys + view_base as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_addresses_pass_through() {
        assert_eq!(translate(0, 0, 0x1600_0000, 0), Some((0x1600_0000, 0)));
        assert_eq!(translate(0, 1, 0, 0), None);
    }

    #[test]
    fn pci_io_ports_land_in_the_io_window_as_memory() {
        assert_eq!(translate(5, 0, 0x1000, 1), Some((0x1800_1000, 0)));
        assert_eq!(translate(5, 0, 0x1ff_ffff, 1), Some((0x19ff_ffff, 0)));
        assert_eq!(translate(5, 0, 0x200_0000, 1), None);
    }

    #[test]
    fn pci_memory_uses_the_high_window() {
        assert_eq!(translate(5, 0, 0x8000_0000, 0), Some((0x2_8000_0000, 0)));
    }

    #[test]
    fn other_buses_and_the_second_pci_bus_are_refused() {
        assert_eq!(translate(5, 1, 0, 0), None);
        assert_eq!(translate(1, 0, 0, 0), None);
    }

    #[test]
    fn the_uncached_alias_keeps_the_physical_address() {
        assert_eq!(kseg1_alias(0x8000_9000), 0xa000_9000);
        assert_eq!(kseg0_of(0xa000_9000), 0x8000_9000);
        assert_eq!(kseg_phys(0xa000_9000), 0x9000);
        assert_eq!(kseg_phys(0x8000_9000), 0x9000);
    }

    #[test]
    fn a_bus_master_address_is_the_ram_offset_in_the_view_that_keeps_byte_addresses() {
        // measured on the model: through 0x4000_0000 a byte read of a^0 returned byte a^3
        assert_eq!(dma_logical(0x0241_1b00, o2hw::rule::PCI_DMA_VIEW_BASE), 0x0241_1b00);
    }

    #[test]
    fn dma_addresses_add_the_view() {
        assert_eq!(dma_logical(0x0010_0000, 0x4000_0000), 0x4010_0000);
        assert_eq!(dma_logical(0x0010_0000, 0), 0x0010_0000);
    }
}
