//! The Octane's part of the chain loader: where the little-endian PROM keeps the layer in flash, and how HEART's memory bank
//! descriptors decode into the ranges the saved-data record carries. The PROM's hand-over and the layer share these values.
//! The staging addresses and the layer's entry are the Origin shim's (`ip27`), so the layer cannot tell the routes apart.
use crate::ip27::RECORD_MAX;

pub use crate::ip27::{LAYER_MAX, LAYER_PHYS, MEMORY_FREE, RECORD_PHYS, STAGING_PAGES};

/// HEART's processor-interface block, and the four bank descriptor words in it.
pub const HEART_PHYS: u32 = 0x0ff0_0000;
pub const BANK_REGS: u32 = HEART_PHYS + 0x20;
pub const BANKS: u32 = 4;

/// The boot flash through the reset-vector window. The little-endian image holds no SGI code, so the reset path sits at its start and
/// the slot table (`tools/pack/layerslot.py`) follows it; the table names the flash that holds the record page and then the layer,
/// which the packer puts after the table and well clear of the flash's last 64 KiB block, the PROM's variables (chips
/// `platforms/ip30/prom-environment.md`).
pub const FLASH_PHYS: u32 = 0x1fc0_0000;
pub const SLOT_TABLE: u32 = 0x1_0000;
pub const BLOB_FLASH: u32 = 0x1_0100;
/// The record page's length in the slot; the layer follows it.
pub const SLOT_PAGE: u32 = 0x200;
pub const BLOB_BYTES: u32 = SLOT_PAGE + LAYER_MAX;
/// The part of the flash the PROM owns for its variables: the last 64 KiB block of the 1 MiB part.
pub const PDS_FLASH: u32 = 0xf_0000;
/// The layer's entry in RAM, uncached.
pub const LAYER_ENTRY: u32 = 0xa000_0000 | LAYER_PHYS;

/// A bank descriptor (bit 31 valid, bits 21:16 the size in 32 MiB units less one, bits 8:0 the base in 32 MiB units above
/// `0x20000000`; software expectation: Linux `heart.h`, OpenBSD `ip30.h`, as `crates/heart` has it).
pub const BANK_VALID: u32 = 1 << 31;
pub const UNIT: u64 = 32 << 20;
pub const BASE_MASK: u32 = 0x1ff;
/// The base that, added to a descriptor's, moves its bank to physical 0 through the 34-bit wrap. QEMU's `x-heart-bank-wrap`;
/// not hardware (replan ruling 15, [octane design](../../../docs/designs/octane-nt-platform.md)).
pub const WRAP_BASE: u32 = 0x1f0;

/// The descriptor with its base moved to the wrap, which every valid bank gets so RAM answers at physical 0.
pub const fn wrapped(d: u32) -> u32 {
    if d & BANK_VALID == 0 { d } else { (d & !BASE_MASK) | (((d & BASE_MASK) + WRAP_BASE) & BASE_MASK) }
}

/// The `(first page, pages)` a valid bank covers where the processor sees it: `0x20000000` plus the base, modulo 2^34.
pub const fn bank_range(d: u32) -> Option<(u32, u32)> {
    if d & BANK_VALID == 0 {
        return None;
    }
    let bytes = (((d >> 16) & 0x3f) as u64 + 1) * UNIT;
    let phys = (0x2000_0000 + (d & BASE_MASK) as u64 * UNIT) & ((1 << 34) - 1);
    Some(((phys >> 12) as u32, (bytes >> 12) as u32))
}

/// The widget windows start here (`0x10000000 + (widget << 24)`, 16 MiB each; Linux `ip30-xtalk.c`). QEMU's wrapped RAM answers under
/// them (HEART manual page, bank base wrap), so NT can have none of it.
pub const WIDGET_WINDOWS_PHYS: u64 = 0x1000_0000;

/// The bytes from physical 0 that NT may be given out of `total`.
pub const fn usable_ram(total: u64) -> u64 {
    if total < WIDGET_WINDOWS_PHYS { total } else { WIDGET_WINDOWS_PHYS }
}

/// The ranges of the four descriptors as the PROM left them.
pub fn banks(descs: [u32; BANKS as usize]) -> impl Iterator<Item = (u32, u32)> {
    descs.into_iter().filter_map(bank_range)
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec::Vec;

    #[test]
    fn a_256_mib_bank_at_the_ram_base_is_where_the_descriptor_says() {
        // crates/heart's a_256_mib_bank_wraps_to_physical_zero uses the same word
        assert_eq!(bank_range(0x8147_0000), Some((0x2_0000, 0x1_0000)));
    }

    #[test]
    fn the_wrap_moves_a_bank_to_physical_zero_and_the_next_bank_follows_it() {
        assert_eq!(wrapped(0x8147_0000), 0x8147_01f0);
        assert_eq!(bank_range(wrapped(0x8147_0000)), Some((0, 0x1_0000)));
        assert_eq!(bank_range(wrapped(0x8107_0008)), Some((0x1_0000, 0x1_0000)));
    }

    #[test]
    fn an_invalid_descriptor_is_neither_wrapped_nor_listed() {
        assert_eq!(wrapped(0x0147_0000), 0x0147_0000);
        assert_eq!(bank_range(0), None);
        assert_eq!(banks([0, 0x0147_0000, 0, 0]).count(), 0);
    }

    #[test]
    fn four_banks_are_listed_in_register_order() {
        let d = [0x8147_0000, 0x8147_0008, 0, 0x8107_0018];
        let w: Vec<_> = banks(d.map(wrapped)).collect();
        assert_eq!(w, [(0, 0x1_0000), (0x1_0000, 0x1_0000), (0x3_0000, 0x1_0000)]);
    }

    #[test]
    fn ram_above_the_widget_windows_is_not_offered_to_nt() {
        // the model's widget windows start at 0x10000000 and hide wrapped RAM under them: 512 MiB as one bank or two reaches NT as 256
        assert_eq!(usable_ram(128 << 20), 128 << 20);
        assert_eq!(usable_ram(256 << 20), 256 << 20);
        assert_eq!(usable_ram(512 << 20), 256 << 20);
        assert_eq!(usable_ram(2 << 30), 256 << 20);
        let two = banks([0x8147_0000, 0x8147_0008, 0, 0].map(wrapped)).fold(0, |n, (first, pages)| n.max(u64::from(first + pages) << 12));
        assert_eq!(usable_ram(two), 256 << 20);
    }

    #[test]
    fn the_slot_is_clear_of_the_stage_and_of_the_proms_variables() {
        assert!(SLOT_TABLE + 72 <= BLOB_FLASH && BLOB_FLASH + BLOB_BYTES <= PDS_FLASH);
        assert_eq!(BLOB_BYTES % 4, 0);
        assert_eq!(LAYER_ENTRY, crate::ip35::LAYER_ENTRY);
    }
}
