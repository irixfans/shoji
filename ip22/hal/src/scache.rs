//! The R4400SC's secondary cache size, found the way the stock PROM finds it: after every doubling offset has been loaded
//! once and the tag at offset 0 cleared, an Index Load Tag at offset N reads back zero exactly when N wraps to index 0, which
//! is when N equals the cache size (chips `platforms/ip22/prom-software.md`, secondary cache, established from the image).

/// The first offset probed and the one past the last: the PROM covers 128 KiB to 4 MiB.
pub const MIN: u32 = 0x2_0000;
pub const LIMIT: u32 = 0x40_0000;

/// The smallest doubling offset from `MIN` whose tag `tag_at` reads as zero; `LIMIT` when none does (a 4 MiB cache has no
/// offset past its own size to wrap with).
pub fn size_from_tags(mut tag_at: impl FnMut(u32) -> u32) -> u32 {
    let mut size = MIN;
    while size < LIMIT {
        if tag_at(size) == 0 {
            return size;
        }
        size <<= 1;
    }
    LIMIT
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cache of `bytes` that holds a valid tag at every index the fill loads touched, and a cleared index 0.
    fn tag_of(bytes: u32) -> impl FnMut(u32) -> u32 {
        move |offset| if offset % bytes == 0 { 0 } else { 0x1000 | offset }
    }

    #[test]
    fn every_power_of_two_from_128_kib_to_2_mib_is_found() {
        for shift in 17..=21 {
            assert_eq!(size_from_tags(tag_of(1 << shift)), 1 << shift, "{} KiB", (1u32 << shift) >> 10);
        }
    }

    #[test]
    fn a_4_mib_cache_is_the_answer_when_no_smaller_offset_wraps() {
        assert_eq!(size_from_tags(tag_of(1 << 22)), LIMIT);
    }

    #[test]
    fn the_probe_stops_at_the_first_zero_tag() {
        let mut seen = std::vec::Vec::new();
        size_from_tags(|o| {
            seen.push(o);
            if o == 0x8_0000 { 0 } else { 1 }
        });
        assert_eq!(seen, [0x2_0000, 0x4_0000, 0x8_0000]);
    }
}
