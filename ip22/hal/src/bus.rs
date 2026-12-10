//! Bus address translation (design 4.6). NT has no GIO interface type: every on-board chip and
//! the Newport slot are `Internal`, physical equals the bus address, and I/O space is reported
//! as memory because MIPS has no port space. Everything else, EISA and PCI included, is refused.
use crate::irq::INTERNAL;

const MEMORY_SPACE: u32 = 0;

/// `HalTranslateBusAddress`: the physical address and the address space it lives in.
pub fn translate(interface: u32, bus: u32, addr: u64, _space: u32) -> Option<(u64, u32)> {
    (interface == INTERNAL && bus == 0).then_some((addr, MEMORY_SPACE))
}

/// Bytes `HalGetBusData` and `HalSetBusData` move for any bus data type: none. Unknown: no source
/// describes EISA or GIO configuration data here, so nothing is invented for either.
pub fn bus_data(_bus_data_type: u32, _bus: u32, _slot: u32, _len: u32) -> u32 {
    0
}

/// A DMA master's bus address for a physical page: the MC decodes it with the CPU's map, so
/// they are the same (inferred; the design leaves RAM at base 0 against the alias unknown).
pub fn dma_logical(phys: u64, len: u32) -> Option<u32> {
    let end = phys.checked_add(len as u64)?;
    (end <= 1 << 32).then_some(phys as u32)
}

/// The low 512 MiB, all KSEG0 and KSEG1 reach.
pub const KSEG_REACH: u64 = (1 << 29) - 1;

/// The uncached KSEG1 alias of a KSEG0 address, and the way back.
pub fn kseg1_alias(kseg0: u32) -> u32 {
    kseg0 | 1 << 29
}

pub fn kseg0_of(kseg1: u32) -> u32 {
    kseg1 & !(1 << 29)
}

/// The physical address behind a KSEG0 or KSEG1 address.
pub fn kseg_phys(addr: u32) -> u64 {
    (addr & (u32::MAX >> 3)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_board_chips_translate_to_themselves_as_memory() {
        assert_eq!(translate(INTERNAL, 0, 0x1fb9_0000, 0), Some((0x1fb9_0000, 0)));
        assert_eq!(translate(INTERNAL, 0, 0x1fbd_9840, 1), Some((0x1fbd_9840, 0)), "port space is memory");
    }

    #[test]
    fn other_buses_and_numbers_are_refused() {
        assert_eq!(translate(5, 0, 0x1000, 0), None);
        assert_eq!(translate(2, 0, 0x1000, 0), None);
        assert_eq!(translate(INTERNAL, 1, 0x1000, 0), None);
    }

    #[test]
    fn a_common_buffer_is_the_kseg1_alias_of_its_kseg0_pages() {
        assert_eq!(kseg1_alias(0x80e6_0000), 0xa0e6_0000);
        assert_eq!(kseg0_of(0xa0e6_0000), 0x80e6_0000);
        assert_eq!(kseg_phys(0xa0e6_0490), 0x00e6_0490);
        assert_eq!(kseg_phys(0x80e6_0490), 0x00e6_0490);
    }

    #[test]
    fn no_bus_data_type_moves_a_byte() {
        // 1 is EisaConfiguration and 4 PCIConfiguration; 11 and 0x80 are past the DDK's list.
        for ty in [0, 1, 2, 4, 10, 11, 0x80] {
            assert_eq!(bus_data(ty, 0, 0, 256), 0, "type {ty}");
        }
    }

    #[test]
    fn dma_addresses_are_physical_and_must_fit_32_bits() {
        assert_eq!(dma_logical(0x0800_0000, 0x1000), Some(0x0800_0000));
        assert_eq!(dma_logical(0xffff_f000, 0x1000), Some(0xffff_f000));
        assert_eq!(dma_logical(0xffff_f000, 0x1001), None);
        assert_eq!(dma_logical(0x1_0000_0000, 1), None);
    }
}
