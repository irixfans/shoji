//! The line the HAL prints on serial channel B for a cache error, before it bug-checks. The cache-error
//! vector saves the three registers uncached; the decoding is pure so it runs on the host.
use crate::banner::Line;
use core::fmt::Write;

/// What the cache-error vector saves before anything cached runs.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct CacheErrState {
    pub error_epc: u32,
    pub cache_err: u32,
    pub status: u32,
}

/// CacheErr bit 31 picks the reference (1 data, 0 instruction) and bit 30 the cache (1 secondary,
/// 0 primary); bits 29, 28, 26 and 25 are error flags (inferred: Linux `cache_parity_error`).
const DATA: u32 = 1 << 31;
const SECONDARY: u32 = 1 << 30;
const FLAGS: [(u32, &str); 4] = [(1 << 29, " ED"), (1 << 28, " ET"), (1 << 26, " EE"), (1 << 25, " EB")];
/// The index field, bits 21:0 as Linux prints it; its split into secondary and primary parts is not used.
const INDEX: u32 = (1 << 22) - 1;

pub fn describe(s: &CacheErrState) -> Line {
    let mut l = Line::new();
    let _ = write!(
        l,
        "\r\nWindy HAL: cache error in the {} cache, {} reference:",
        if s.cache_err & SECONDARY != 0 { "secondary" } else { "primary" },
        if s.cache_err & DATA != 0 { "data" } else { "instruction" }
    );
    for (bit, name) in FLAGS {
        if s.cache_err & bit != 0 {
            let _ = l.write_str(name);
        }
    }
    let _ = write!(
        l,
        " index {:#x}, CacheErr {:#010x} ErrorEPC {:#010x} Status {:#010x}\r\n",
        s.cache_err & INDEX, s.cache_err, s.error_epc, s.status
    );
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::string::String;

    fn text(s: &CacheErrState) -> String {
        String::from_utf8(describe(s).bytes().to_vec()).unwrap()
    }

    #[test]
    fn bits_31_and_30_pick_the_reference_and_the_cache() {
        let t = |v| text(&CacheErrState { cache_err: v, ..Default::default() });
        assert!(t(0).contains("primary cache, instruction reference"));
        assert!(t(1 << 31).contains("primary cache, data reference"));
        assert!(t(1 << 30).contains("secondary cache, instruction reference"));
        assert!(t(3 << 30).contains("secondary cache, data reference"));
    }

    #[test]
    fn the_line_carries_the_three_saved_registers_and_the_flags() {
        let s = CacheErrState { cache_err: 0xb200_1234, error_epc: 0x8001_0000, status: 0x3040_0004 };
        assert_eq!(
            text(&s),
            "\r\nWindy HAL: cache error in the primary cache, data reference: ED ET EB index 0x1234, \
             CacheErr 0xb2001234 ErrorEPC 0x80010000 Status 0x30400004\r\n"
        );
    }

    #[test]
    fn the_longest_line_fits_its_buffer() {
        let s = CacheErrState { cache_err: u32::MAX, error_epc: u32::MAX, status: u32::MAX };
        let t = text(&s);
        assert!(t.ends_with("Status 0xffffffff\r\n"), "{t:?}");
    }
}
