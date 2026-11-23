//! Bus address translation (design 3.8). MIPS has no port space, so I/O ports come back as
//! memory addresses.

const INTERNAL: u32 = 0;
const PCI_BUS: u32 = 5;
const SPACE_MEMORY: u32 = 0;
const SPACE_IO: u32 = 1;

/// PCI I/O window: 32 MiB at physical 0x1800_0000.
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

/// A device's I/O BAR and the memory BAR that mirrors its registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IoMirror {
    pub io_base: u32,
    pub io_len: u32,
    pub mem_base: u32,
}

/// Translates a PCI I/O port into the matching offset in the device's memory BAR, for a machine
/// model that has no PCI I/O window. Returns the CPU physical address.
pub fn io_as_memory(mirrors: &[IoMirror], port: u64) -> Option<u64> {
    mirrors
        .iter()
        .find(|m| port >= m.io_base as u64 && port < m.io_base as u64 + m.io_len as u64)
        .map(|m| PCI_MEM_HIGH_BASE + m.mem_base as u64 + (port - m.io_base as u64))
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
    fn an_io_port_maps_to_the_same_offset_in_the_memory_bar() {
        let m = [IoMirror { io_base: 0x1000, io_len: 0x100, mem_base: 0x8000_0000 }, IoMirror { io_base: 0x1100, io_len: 0x100, mem_base: 0x8000_1000 }];
        assert_eq!(io_as_memory(&m, 0x1087), Some(0x2_8000_0087));
        assert_eq!(io_as_memory(&m, 0x1100), Some(0x2_8000_1000));
        assert_eq!(io_as_memory(&m, 0x1200), None);
    }

    #[test]
    fn dma_addresses_add_the_view() {
        assert_eq!(dma_logical(0x0010_0000, 0x4000_0000), 0x4010_0000);
        assert_eq!(dma_logical(0x0010_0000, 0), 0x0010_0000);
    }
}
