//! The Hub's request-buffer entry for a graphics widget, as IRIX's `hub_setup_prb(nasid, widget, 3, 2)` sets it on an IP35 node. Only
//! the arithmetic is here: nothing writes it, because the alias base is not read from any held file and what the entry's other fields
//! mean is unknown (kona 087929eb `platforms/ir/ip35-attach.md`; chips `platforms/ip35/graphics-widget-attach.md`).

/// The II block's local alias (inferred: chips writes the entry as +0x400198 from the local block, kona calls the base unknown).
pub const II_LOCAL_ALIAS: u64 = 0x9200_0000_01c0_0000;
/// Offset of entry 0 inside the II block, and the entry stride (established by the Bedrock page: `0x198 + 8 * i`).
pub const PRB_OFFSET: u64 = 0x198;
pub const PRB_STRIDE: u64 = 8;
/// The credit field: the entry's low byte.
pub const CREDITS_MASK: u64 = 0xff;
/// Set when the mode argument is not 1 (established for the call; what the bit means is unknown).
pub const MODE_BIT: u64 = 1 << 42;

/// The entry's index: 0 for widget 0, widget 7 less for widgets 8 to 15; none for the others (inferred from the two pages).
pub const fn prb_index(widget: u32) -> Option<u32> {
    match widget {
        0 => Some(0),
        8..=15 => Some(widget - 7),
        _ => None,
    }
}

/// The entry's address from the II block's local alias `base`.
pub const fn prb_address(base: u64, widget: u32) -> Option<u64> {
    match prb_index(widget) {
        Some(i) => Some(base + PRB_OFFSET + PRB_STRIDE * i as u64),
        None => None,
    }
}

/// `old` with the credits in the low byte and the mode bit as `hub_setup_prb` leaves them. The other bits are kept as read: the reading
/// does not say the call clears them.
pub const fn prb_value(old: u64, credits: u8, mode: u32) -> u64 {
    let v = (old & !CREDITS_MASK) | credits as u64;
    if mode != 1 { v | MODE_BIT } else { v }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_index_skips_widgets_1_to_7() {
        assert_eq!([prb_index(0), prb_index(8), prb_index(10), prb_index(15)], [Some(0), Some(1), Some(3), Some(8)]);
        assert_eq!([prb_index(1), prb_index(7), prb_index(16)], [None, None, None]);
    }

    #[test]
    fn the_address_is_the_block_base_plus_0x198_and_eight_a_widget() {
        assert_eq!(prb_address(II_LOCAL_ALIAS, 0), Some(0x9200_0000_01c0_0198));
        assert_eq!(prb_address(II_LOCAL_ALIAS, 10), Some(0x9200_0000_01c0_0198 + 24));
        assert_eq!(prb_address(0x1000, 3), None);
    }

    #[test]
    fn a_call_with_mode_2_sets_the_mode_bit_and_three_credits_and_keeps_the_rest() {
        assert_eq!(prb_value(0, 3, 2), 0x0000_0400_0000_0003);
        assert_eq!(prb_value(0xffff_0000_0000_00ff, 3, 2) & 0xffff_0000_0000_0000, 0xffff_0000_0000_0000);
        assert_eq!(prb_value(0x7, 3, 1), 3, "mode 1 sets no bit");
    }
}
