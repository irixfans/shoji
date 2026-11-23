//! Memory size from CRIME's bank-control registers, and the first memory descriptors built from it.

use crate::memory_sizing_regs::*;

const MB: u32 = 1 << 20;
/// Bit 8 of a bank register: 128 MB parts, clear for 32 MB.
pub(crate) const BANK_128MB: u64 = 0x100;
/// The firmware lists no more than this much free memory.
pub const FREE_MEMORY_LIMIT: u32 = 256 * MB;

/// Bank 0 gives 32 or 128 MB; each later bank that reads differently from bank 0 adds the
/// same by its own bit 8. A bank that reads like bank 0 is taken as absent.
pub fn size_from_banks(banks: &[u64; BANK_COUNT as usize]) -> u32 {
    let part = |v: u64| if v & BANK_128MB != 0 { 128 * MB } else { 32 * MB };
    let mut total = part(banks[0]);
    for &v in &banks[1..] {
        if v != banks[0] {
            total = total.wrapping_add(part(v));
        }
    }
    total
}

/// Pages of the first FreeMemory range, which starts at page 2, for a size already limited
/// to `FREE_MEMORY_LIMIT`.
pub fn free_memory_pages(limited: u32) -> u32 {
    (limited.wrapping_add(0xfff) >> 12).wrapping_sub(2)
}

/// The base of the first FreeMemory range.
pub fn first_free_page_base() -> u32 {
    0
}

/// Total memory in bytes, from the eight bank registers read in order.
#[cfg(target_arch = "mips")]
pub fn memory_size_bytes() -> u32 {
    let mut banks = [0u64; BANK_COUNT as usize];
    for (i, b) in banks.iter_mut().enumerate() {
        *b = crate::hw::r64(CRIME_BANK0 + i as u32 * BANK_STEP);
    }
    size_from_banks(&banks)
}

/// Add FreeMemory for the first two pages and for page 2 up to the size or 256 MB.
#[cfg(target_arch = "mips")]
pub fn create_initial_free_memory() {
    use crate::memory_descriptors::{FREE_MEMORY, add_free_descriptor};
    let base = first_free_page_base();
    let size = memory_size_bytes();
    let limited = crate::libc_stdio::min_signed(size as i32, FREE_MEMORY_LIMIT as i32) as u32;
    let pages = free_memory_pages(limited);
    add_free_descriptor(base + 0x2000, pages, FREE_MEMORY);
    add_free_descriptor(0, 2, FREE_MEMORY);
}

/// Mark the firmware's own ranges: permanent text and data, then two temporary ranges.
#[cfg(target_arch = "mips")]
pub fn create_firmware_descriptors() {
    use crate::memory_descriptors::{FIRMWARE_PERMANENT, FIRMWARE_TEMPORARY, split_descriptor_type};
    split_descriptor_type(FIRMWARE_PERMANENT_BASE, 0x100, FIRMWARE_PERMANENT);
    split_descriptor_type(FIRMWARE_TEMPORARY_BASE, 0x300, FIRMWARE_TEMPORARY);
    split_descriptor_type(FIRMWARE_TEMPORARY_LOW_BASE, 0x2b0, FIRMWARE_TEMPORARY);
}

#[cfg(test)]
mod tests {
    use super::*;

    // The eight registers the stock capture read: every bank set, none equal to bank 0.
    const STOCK: [u64; 8] = [0x100, 0x104, 0x108, 0x10c, 0x110, 0x114, 0x118, 0x11c];

    #[test]
    fn stock_capture_is_a_gigabyte() {
        assert_eq!(size_from_banks(&STOCK), 1024 * MB);
    }

    #[test]
    fn banks_reading_like_bank_zero_are_absent() {
        let one = [0x100u64; 8];
        assert_eq!(size_from_banks(&one), 128 * MB);
        let mut mixed = [0u64; 8];
        mixed[1] = 0x1; // differs from bank 0, 32 MB part
        mixed[2] = 0x100; // differs from bank 0, 128 MB part
        assert_eq!(size_from_banks(&mixed), 32 * MB + 32 * MB + 128 * MB);
    }

    #[test]
    fn free_memory_stops_at_256_mb_and_skips_two_pages() {
        assert_eq!(free_memory_pages(FREE_MEMORY_LIMIT), 0x10000 - 2);
        assert_eq!(free_memory_pages(32 * MB), 0x2000 - 2);
    }

    /// Bank-register sets and the size SGI's routine returned for them, recorded under an emulator.
    #[test]
    fn matches_the_stock_routine() {
        for line in include_str!("../tests/size_stock.txt").lines() {
            let (regs, size) = line.split_once(" -> ").unwrap();
            let v: Vec<u64> = regs.split(' ').map(|r| u64::from_str_radix(r, 16).unwrap()).collect();
            let banks: [u64; 8] = v.try_into().unwrap();
            assert_eq!(size_from_banks(&banks), u32::from_str_radix(size, 16).unwrap(), "{line}");
        }
    }
}
