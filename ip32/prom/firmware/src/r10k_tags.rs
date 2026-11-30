//! The R10000 cache routines' tag words and hit test, kept apart from the `cache` instructions so a host
//! test can check them.

/// TagHi written before a primary data-cache tag store (bit 30), and before a secondary-cache one (bit 31).
pub const DCACHE_TAG_HI: u32 = 1 << 30;
pub const SCACHE_TAG_HI: u32 = 1 << 31;

/// The primary data-cache tag for address `a`: physical tag bits from `a << 3 >> 15`, state 0xc8.
pub const fn dcache_tag_lo(a: u32) -> u32 {
    ((a << 3) >> 15 << 8) | 0xc8
}

/// The secondary-cache tag: bits from `a << 3 >> 21`, state 0xc00 and the index bits 13:12 of `a`.
pub const fn scache_tag_lo(a: u32) -> u32 {
    ((a << 3) >> 21 << 13) | 0xc00 | (a & 0x3000)
}

/// Whether a primary data-cache tag read back (TagLo) holds `a`'s line in a valid state. As SGI's probe does,
/// it compares the tag with the address bits unshifted, so only addresses whose bits 8 and up of `a << 3 >> 15`
/// are the whole value can hit.
pub const fn dcache_tag_hits(a: u32, tag: u32) -> bool {
    tag & !0xff == (a << 3) >> 15 && tag & 0xc0 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_words_from_a_kseg0_address() {
        assert_eq!(dcache_tag_lo(0x8123_4560), 0x0012_34c8);
        assert_eq!(scache_tag_lo(0x8123_4560), 0x0009_0c00);
        assert_eq!(scache_tag_lo(0x8123_7560), 0x0009_3c00);
    }

    #[test]
    fn a_tag_hits_only_with_its_address_bits_and_a_valid_state() {
        let a = 0x8120_0000;
        assert!(dcache_tag_hits(a, 0x1200 | 0xc0));
        assert!(dcache_tag_hits(a, 0x1200 | 0x40));
        assert!(!dcache_tag_hits(a, 0x1200));
        assert!(!dcache_tag_hits(a, 0x1300 | 0xc0));
        assert!(!dcache_tag_hits(0x8123_4560, 0x0012_34c0));
    }
}
