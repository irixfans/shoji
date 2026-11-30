//! The R10000 cache routines' tag words and hit test, kept apart from the `cache` instructions so a host
//! test can check them.

/// TagHi written before a primary data-cache tag store (bit 30), and before a secondary-cache one (bit 31).
pub const DCACHE_TAG_HI: u32 = 1 << 30;
pub const SCACHE_TAG_HI: u32 = 1 << 31;

/// The primary data-cache tag for address `a`: physical tag bits from `a << 3 >> 15`, state 0xc8.
pub const fn dcache_tag_lo(a: u32) -> u32 {
    ((a << 3) >> 15 << 8) | 0xc8
}

/// The instruction-cache tag `icache_fill_tags` stores: the primary data-cache tag's address bits, state 0x48.
pub const fn icache_tag_lo(a: u32) -> u32 {
    ((a << 3) >> 15 << 8) | 0x48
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

/// Whether `tag` holds `a`'s line: a non-zero state in the two bits at `state_shift` and the address bits
/// `a << 3 >> addr_shift` above them, as the probe routines test it.
pub const fn tag_hits(a: u32, tag: u32, state_shift: u32, addr_shift: u32) -> bool {
    tag >> state_shift & 3 != 0 && tag >> (state_shift + 2) == (a << 3) >> addr_shift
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
    fn the_instruction_tag_is_the_data_tag_with_state_0x48() {
        assert_eq!(icache_tag_lo(0x8123_4560), 0x0012_3448);
    }

    #[test]
    fn the_probe_hits_on_address_bits_and_a_nonzero_state() {
        let a = 0x8123_4560;
        let want = (a << 3) >> 15;
        assert!(tag_hits(a, want << 8 | 0x40, 6, 15));
        assert!(!tag_hits(a, want << 8, 6, 15));
        assert!(!tag_hits(a, (want + 1) << 8 | 0xc0, 6, 15));
        let want = (a << 3) >> 21;
        assert!(tag_hits(a, want << 12 | 0x400, 10, 21));
        assert!(!tag_hits(a, want << 12 | 0x3ff, 10, 21));
        assert!(!tag_hits(a, (want + 1) << 12 | 0xc00, 10, 21));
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
