//! Display IDs: the range the kernel accepts and where the XMAP5 mode table holds an ID's entry. Which IDs the X server
//! allocates for double-buffered windows is not known (gr2 `questions/vc1-express.md`), so nothing here picks one.

/// Entries in the mode table: the per-pixel ID from VC1's line tables is five bits, `(x << 5) | id`.
pub const ENTRIES: u32 = 32;

/// `id` as `RRM_LoadDisplayMode` takes it from its request: the kernel refuses a negative ID and one at or above the count
/// it holds (established, gr2 `aea595d1`). The count is capped at the table, so no ID past the five bits passes.
pub const fn check(id: i32, count: u32) -> Option<u8> {
    let limit = if count < ENTRIES { count } else { ENTRIES };
    if id < 0 || id as u32 >= limit {
        return None;
    }
    Some(id as u8)
}

/// The byte address that selects the mode entry of `id` before the mode port is written: `4 * id`, with the high address
/// byte 0 (established); None for an ID the table does not hold.
pub const fn mode_address(id: i32) -> Option<u8> {
    match check(id, ENTRIES) {
        Some(n) => Some(n * 4),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_negative_id_or_one_at_the_count_is_refused() {
        assert_eq!(check(-1, 4), None);
        assert_eq!(check(0, 4), Some(0));
        assert_eq!(check(3, 4), Some(3));
        assert_eq!(check(4, 4), None);
        assert_eq!(check(0, 0), None);
    }

    #[test]
    fn no_count_lets_an_id_past_the_five_bit_table_through() {
        assert_eq!(check(31, 1000), Some(31));
        assert_eq!(check(32, 1000), None);
        assert_eq!(check(i32::MAX, u32::MAX), None);
    }

    #[test]
    fn an_entry_is_four_bytes_up_and_the_last_fits_the_low_address_byte() {
        assert_eq!(mode_address(0), Some(0));
        assert_eq!(mode_address(5), Some(20));
        assert_eq!(mode_address(31), Some(124));
        assert_eq!(mode_address(32), None);
        assert_eq!(mode_address(-1), None);
    }
}
