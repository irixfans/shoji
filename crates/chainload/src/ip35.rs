//! The IP35 part of the chain loader: where the record and layer sit in the flash tail and in RAM, the Bedrock's
//! memory configuration and the reset stores. The stub, the shim and the layer share these values.
use crate::ip27::{LAYER_MAX, MEMORY_FREE, RECORD_MAX};

pub use crate::ip27::{LAYER_PHYS, RECORD_PHYS, STAGING_PAGES};

/// The node's own Bedrock register window (physical `0x0100_0000`).
pub const HUB_PHYS: u32 = 0x0100_0000;
/// The memory configuration doubleword (bank enables and sizes by lane, swap selector in bits 33:32). The PROM's alias
/// `+0x1f80008` is this window's `+0x780008`.
pub const MD_MEMORY_CONFIG: u32 = HUB_PHYS + 0x78_0008;
/// Network interface reset enable and port reset: the stock PROM's and IRIX 6.5.30's restart stores 1, then 6.
pub const NI_RESET_ENABLE: u32 = HUB_PHYS + 0x68_0010;
pub const NI_PORT_RESET: u32 = HUB_PHYS + 0x68_0008;
pub const RESET_ENABLE: u64 = 1;
pub const PORT_RESET_LOCAL: u64 = 6;

/// The record and layer in the flash tail (past the 6.210 payload), and the bytes the stub copies to RAM at `RECORD_PHYS`.
pub const BLOB_FLASH: u32 = 0x16_8800;
pub const BLOB_BYTES: u32 = RECORD_MAX + LAYER_MAX;
/// The layer's entry in RAM, uncached.
pub const LAYER_ENTRY: u32 = 0xa000_0000 | LAYER_PHYS;
/// The PROM's restart parameter block; a stale signature would send a second processor to a dead restart block.
pub const SPB_PHYS: u32 = 0x1000;

/// ARC memory type the saved ranges carry for usable RAM.
pub const MEMORY_FREE_KIND: u8 = MEMORY_FREE;

/// Size of one populated bank from its lane's code: 32 MiB shifted left by the code, 0 meaning none.
pub const fn bank_bytes(code: u64) -> u64 {
    if code == 0 { 0 } else { 32 << 20 << code }
}

/// The `(first page, pages)` of each enabled bank: lane `l` holds its size code in bits `8l+7:8l+4` and the enables of banks
/// `2l` and `2l+1` below; a bank starts at its number << 30, address bits 31:30 xor the swap (PROM 6.210, chips `prom-md-config`).
pub fn banks(config: u64) -> impl Iterator<Item = (u32, u32)> {
    let swap = (config >> 32) & 3;
    (0..8u64).filter_map(move |b| {
        let lane = config >> (8 * (b >> 1));
        let bytes = bank_bytes(lane >> 4 & 15);
        if lane >> (b & 1) & 1 == 0 || bytes == 0 {
            return None;
        }
        let number = (b & 4) | ((b & 3) ^ swap);
        Some((((number << 30) >> 12) as u32, (bytes >> 12) as u32))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ip27::STAGING_PHYS;
    extern crate std;
    use std::vec::Vec;

    #[test]
    fn the_stages_own_word_is_one_256_mib_bank() {
        // devarc's reset-vector stage writes 0x31: bank 0 on, size code 3
        assert_eq!(banks(0x31).collect::<Vec<_>>(), [(0, 0x1_0000)]);
    }

    #[test]
    fn a_pair_of_banks_in_one_lane_shares_the_code() {
        // 0x33: banks 0 and 1 of 256 MiB; bank 1 starts at 1 GiB
        assert_eq!(banks(0x33).collect::<Vec<_>>(), [(0, 0x1_0000), (0x4_0000, 0x1_0000)]);
    }

    #[test]
    fn size_codes_follow_the_32_mib_shift_and_five_is_a_gibibyte() {
        assert_eq!((bank_bytes(0), bank_bytes(1), bank_bytes(3), bank_bytes(5)), (0, 64 << 20, 256 << 20, 1 << 30));
    }

    #[test]
    fn a_disabled_or_unsized_bank_is_not_listed() {
        assert_eq!(banks(0x30).count(), 0);
        assert_eq!(banks(0x01).count(), 0);
        // the bits above the lanes (the PROM sets 7 << 56) change nothing
        assert_eq!(banks(0x0700_0000_0000_0031).collect::<Vec<_>>(), [(0, 0x1_0000)]);
    }

    #[test]
    fn the_swap_selector_moves_banks_within_their_four() {
        // bank 0 on with swap 1: it sits where bank 1 would
        assert_eq!(banks(1 << 32 | 0x31).collect::<Vec<_>>(), [(0x4_0000, 0x1_0000)]);
        assert_eq!(banks(0x31 | 0x31 << 16).collect::<Vec<_>>().len(), 2);
    }

    #[test]
    fn the_tail_holds_the_blob_and_the_stub_copies_whole_words() {
        assert!(BLOB_FLASH >= 0x16_86a8 && BLOB_FLASH + BLOB_BYTES <= 0x20_0000 && BLOB_BYTES % 4 == 0);
        assert_eq!(STAGING_PHYS, RECORD_PHYS);
    }
}
