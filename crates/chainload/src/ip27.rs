//! The Origin 200 and 2000 (IP27 software platform) board part: where the shim stages the layer
//! in RAM, which Hub registers it saves for the little-endian side, and the Hub's reset store.
//! The stub the flash carries and the layer share these values with the shim.

/// The shim's staging area, reserved in its own program file so the PROM's loader hands it out as
/// free memory: the saved-data record first, the layer after it.
pub const STAGING_PHYS: u32 = 0x0041_0000;
pub const RECORD_PHYS: u32 = STAGING_PHYS;
pub const RECORD_MAX: u32 = 0x1000;
pub const LAYER_PHYS: u32 = STAGING_PHYS + RECORD_MAX;
pub const LAYER_MAX: u32 = 0x3_f000;
/// Pages the layer and the record occupy, kept out of NT's free memory.
pub const STAGING_PAGES: (u32, u32) = (STAGING_PHYS >> 12, (STAGING_PHYS + RECORD_MAX + LAYER_MAX) >> 12);

/// Offsets from the node's own Hub register window (physical `0x0100_0000`).
pub const HUB_PHYS: u32 = 0x0100_0000;
/// MD_MEMORY_CONFIG: eight 3-bit bank size codes in bits 23:0 and the controller's other fields.
pub const MD_MEMORY_CONFIG: u32 = HUB_PHYS + 0x20_0018;
/// Network interface port reset; `0x81` resets the whole Hub (the PROM's and IRIX's restart store).
pub const NI_PORT_RESET: u32 = HUB_PHYS + 0x60_0008;
pub const PORT_RESET_WHOLE_HUB: u64 = 0x81;
/// PI_CPU_NUM (the reader's slice) and PI_CPU_ENABLE_A (`_B` eight bytes on); clearing an enable halts that processor.
pub const PI_CPU_NUM: u32 = HUB_PHYS + 0x20;
pub const PI_CPU_ENABLE_A: u32 = HUB_PHYS + 0x50;

/// The stock PROM's restart parameter block; a stale signature would send a second processor to a dead restart block.
pub const SPB_PHYS: u32 = 0x1000;

/// The registers the shim reads back from the PROM-configured Hub and the layer writes again after
/// the whole-Hub reset. Which registers a Hub reset clears is unknown (inferred: the memory
/// configuration, which the PROM redoes on its second pass). The processor interface's cached-alias
/// size is not here: the PROM leaves it at 2 for its own low-memory use, and the stage runs with it off.
pub const RESTORE: [u32; 1] = [MD_MEMORY_CONFIG];

/// ARC memory type the saved ranges carry for usable RAM (ARC 1.2 `MemoryFree`).
pub const MEMORY_FREE: u8 = 7;

/// Bank size in bytes for a 3-bit code: 4 MiB shifted left by the code; code 0 is empty.
pub const fn bank_bytes(code: u64) -> u64 {
    if code == 0 { 0 } else { 4 << 20 << code }
}

/// One bank per 512 MiB of node address space (address bits 31:29 select it).
pub const BANK_STRIDE: u64 = 512 << 20;

/// The `(first page, pages)` of each populated bank in a memory configuration word.
pub fn banks(config: u64) -> impl Iterator<Item = (u32, u32)> {
    (0..8u64).filter_map(move |i| {
        let bytes = bank_bytes(config >> (3 * i) & 7);
        (bytes != 0).then(|| (((i * BANK_STRIDE) >> 12) as u32, (bytes >> 12) as u32))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec::Vec;

    #[test]
    fn codes_give_the_documented_sizes() {
        // chips devices/hub_md: 4 MB shifted left by the code, so 1 is 8 MB, 4 is 64 MB and 5 is 128 MB
        assert_eq!((bank_bytes(0), bank_bytes(1), bank_bytes(4), bank_bytes(5), bank_bytes(7)), (0, 8 << 20, 64 << 20, 128 << 20, 512 << 20));
    }

    #[test]
    fn a_128_mib_bank_zero_is_one_range_from_page_zero() {
        assert_eq!(banks(5).collect::<Vec<_>>(), [(0, 0x8000)]);
        // bank 1 populated too (256 MiB): it starts at 512 MiB
        assert_eq!(banks(5 | 6 << 3).collect::<Vec<_>>(), [(0, 0x8000), (0x2_0000, 0x1_0000)]);
    }

    #[test]
    fn the_staging_area_clears_the_layers_data_and_stack() {
        // devarc's data runs from 0x2000 to 0x50000 and its stack to 0x60000
        assert!(STAGING_PHYS > 0x60000);
        assert_eq!(STAGING_PAGES, (0x410, 0x450));
        assert!(LAYER_PHYS & 0xfff == 0);
    }
}
