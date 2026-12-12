//! The Hub's request-buffer entry for a graphics widget, as IRIX's `hub_setup_prb(nasid, widget, 3, 2)` leaves it on an IP35 node
//! (kona `platforms/ir/ip35-attach.md`; chips `platforms/ip35/graphics-widget-attach.md`, `devices/bedrock_ii/registers.md`).

/// The node-addressed II block alias the kernels' own constant names: the Hub alias `0x9200000001800000` plus the I/O block offset `0x400000`,
/// then `nasid << 33` on IP35 (established: a `.lit8` literal in the IP27 and IP35 kernels, kona `ip35-attach.md`).
pub const II_NODE_ALIAS: u64 = 0x9200_0000_01c0_0000;
/// The same block through the node's local alias, `0x9200000001400000` (the entry is `0x9200000001400198 + 8 * i`; established).
pub const II_LOCAL_ALIAS: u64 = 0x9200_0000_0140_0000;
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

/// The request-buffer entry's fields (chips `devices/bedrock_ii/registers.md`, `pio_request_buffer_w0`; Linux 2.5.40 SN1 headers).
const NACK_A: u64 = 0x3fff << 8;
const NACK_B: u64 = 0x3fff << 24;
const OVERFLOW_SHIFT: u32 = 43;
const OVERFLOW_MASK: u64 = 0x1f << OVERFLOW_SHIFT;

/// `old` as `hub_setup_prb(nasid, widget, credits, mode)` leaves it (software expectation, from the call's stores): both NACK counters
/// (21:8 and 37:24) cleared, the overflow count (47:43) set to 1, the credits in the low byte, and bit 42 (fire-and-forget) set when `mode` is
/// not 1. The other bits, error flags and the 41:40 mode field, are kept as read; the reading does not say the call touches them.
pub const fn prb_value(old: u64, credits: u8, mode: u32) -> u64 {
    let v = (old & !(NACK_A | NACK_B | OVERFLOW_MASK | CREDITS_MASK)) | 1 << OVERFLOW_SHIFT | credits as u64;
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
        assert_eq!(prb_address(II_LOCAL_ALIAS, 0), Some(0x9200_0000_0140_0198));
        assert_eq!(prb_address(II_LOCAL_ALIAS, 10), Some(0x9200_0000_0140_0198 + 24));
        assert_eq!(prb_address(II_NODE_ALIAS + (3 << 33), 0), Some(0x9200_0000_01c0_0198 + (3 << 33)));
        assert_eq!(prb_address(0x1000, 3), None);
    }

    #[test]
    fn a_call_with_mode_2_sets_the_mode_bit_one_overflow_and_three_credits() {
        assert_eq!(prb_value(0, 3, 2), 0x0000_0c00_0000_0003);
        assert_eq!(prb_value(0x7, 3, 1), 0x0000_0800_0000_0003, "mode 1 sets no mode bit");
    }

    #[test]
    fn the_nack_counters_and_old_overflow_count_are_cleared_and_the_error_bits_are_kept() {
        let old = u64::MAX;
        let v = prb_value(old, 1, 1);
        assert_eq!(v & (0x3fff << 8 | 0x3fff << 24), 0, "nack counters");
        assert_eq!(v >> 43 & 0x1f, 1, "overflow count");
        assert_eq!(v & 0xff, 1, "credits");
        // errors (63, 51:48), fire-and-forget (42), mode (41:40) and the gaps between the fields stay as read
        for bit in [63, 51, 50, 49, 48, 42, 41, 40, 39, 38, 23, 22] {
            assert_eq!(v >> bit & 1, 1, "bit {bit}");
        }
    }
}
