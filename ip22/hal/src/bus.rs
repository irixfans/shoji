//! Bus address translation (design 4.6). NT has no GIO interface type: every on-board chip and
//! the Newport slot are `Internal`, physical equals the bus address, and I/O space is reported
//! as memory because MIPS has no port space. Everything else, EISA and PCI included, is refused.
use crate::irq::INTERNAL;
use ioc2::eisa::SlotId;

const MEMORY_SPACE: u32 = 0;

/// Internal buses 0 and 1: ScsiPort calls each SCSI adapter node's miniport on the bus numbered by the node's place in the tree
/// (observed on iris: the Indigo2's second node arrives as bus 1). Addresses are physical on both.
pub const INTERNAL_BUSES: u32 = 2;

/// `HalTranslateBusAddress`: the physical address and the address space it lives in.
pub fn translate(interface: u32, bus: u32, addr: u64, _space: u32) -> Option<(u64, u32)> {
    (interface == INTERNAL && bus < INTERNAL_BUSES).then_some((addr, MEMORY_SPACE))
}

/// Bytes `HalSetBusData` and every other bus data call move for a type with no data here: none. Unknown: no source
/// describes GIO configuration data, and EISA's is only the slot ID ([`eisa_slot_information`]).
pub fn bus_data(_bus_data_type: u32, _bus: u32, _slot: u32, _len: u32) -> u32 {
    0
}

/// `EisaConfiguration` in the DDK's bus data types.
pub const EISA_CONFIGURATION: u32 = 1;
/// Bytes of the DDK's `CM_EISA_SLOT_INFORMATION`: return code, flags, major and minor revision, a 16-bit checksum, the
/// function count, the function information byte and the compressed ID.
pub const EISA_SLOT_LEN: usize = 12;
/// The EISA BIOS return code for an empty slot.
const EISA_EMPTY_SLOT: u8 = 0x83;

/// The slot record for what the ID reads said. Only the ID is ever read from a slot, so the function count is 0 and the
/// revisions, flags and checksum are zero (no function records are held in any shipped software). `None` for a board that
/// never became ready.
pub fn eisa_slot_information(id: SlotId) -> Option<[u8; EISA_SLOT_LEN]> {
    let mut r = [0u8; EISA_SLOT_LEN];
    match id {
        SlotId::Empty => r[0] = EISA_EMPTY_SLOT,
        SlotId::Board(b) => r[8..].copy_from_slice(&b),
        SlotId::NotReady => return None,
    }
    Some(r)
}

/// Copies `len` bytes of `src` from `off` into `dst`, as many as fit; the count moved.
pub fn copy_out(src: &[u8], off: u32, len: u32, dst: &mut [u8]) -> u32 {
    let tail = src.get(off as usize..).unwrap_or(&[]);
    let n = tail.len().min(len as usize).min(dst.len());
    dst[..n].copy_from_slice(&tail[..n]);
    n as u32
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
        assert_eq!(translate(INTERNAL, INTERNAL_BUSES, 0x1000, 0), None);
    }

    /// ScsiPort numbers each SCSI adapter node's bus by its place in the tree and translates the node's ranges on that bus.
    #[test]
    fn the_second_scsi_adapters_bus_translates_its_chip() {
        assert_eq!(translate(INTERNAL, 1, 0x1fbc_8000, 0), Some((0x1fbc_8000, 0)));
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
        // 1 is EisaConfiguration (answered by `eisa_slot_information`, not here) and 4 PCIConfiguration; 11 and 0x80 are
        // past the DDK's list.
        for ty in [0, 1, 2, 4, 10, 11, 0x80] {
            assert_eq!(bus_data(ty, 0, 0, 256), 0, "type {ty}");
        }
    }

    #[test]
    fn an_empty_slot_answers_with_the_bios_code_and_a_board_with_its_id_and_no_functions() {
        let e = eisa_slot_information(SlotId::Empty).unwrap();
        assert_eq!((e[0], &e[1..]), (0x83, &[0u8; 11][..]));
        let b = eisa_slot_information(SlotId::Board([0x25, 0xa4, 0x01, 0x23])).unwrap();
        assert_eq!(b, [0, 0, 0, 0, 0, 0, 0, 0, 0x25, 0xa4, 0x01, 0x23]);
        assert_eq!(u32::from_le_bytes(b[8..].try_into().unwrap()), 0x2301_a425, "the compressed ID is the bytes in port order");
        assert_eq!(eisa_slot_information(SlotId::NotReady), None);
    }

    #[test]
    fn copy_out_moves_what_fits_from_the_offset() {
        let src = [1u8, 2, 3, 4, 5];
        let mut d = [0u8; 8];
        assert_eq!(copy_out(&src, 0, 8, &mut d), 5);
        assert_eq!(copy_out(&src, 3, 8, &mut d), 2);
        assert_eq!(d[..2], [4, 5]);
        assert_eq!(copy_out(&src, 2, 2, &mut d), 2);
        assert_eq!(copy_out(&src, 9, 4, &mut d), 0);
        assert_eq!(copy_out(&src, 0, 5, &mut d[..3]), 3);
    }

    #[test]
    fn dma_addresses_are_physical_and_must_fit_32_bits() {
        assert_eq!(dma_logical(0x0800_0000, 0x1000), Some(0x0800_0000));
        assert_eq!(dma_logical(0xffff_f000, 0x1000), Some(0xffff_f000));
        assert_eq!(dma_logical(0xffff_f000, 0x1001), None);
        assert_eq!(dma_logical(0x1_0000_0000, 1), None);
    }
}
