//! The line the HAL prints on serial channel B for a cache error, before it bug-checks. The cache-error
//! vector saves the three registers uncached; the decoding is pure so it runs on the host.
use crate::banner::Line;
use core::fmt::Write;

/// Where the exception goes: 0xBFC00300 with Status.BEV set, else this offset into KSEG1 (R4000/R4400 manual, Figure 5-15).
pub const VECTOR_BEV: u32 = 0xbfc0_0300;
pub const VECTOR_NORMAL: u32 = 0xa000_0100;

/// What the cache-error vector saves before anything cached runs.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct CacheErrState {
    pub error_epc: u32,
    pub cache_err: u32,
    pub status: u32,
    pub prid: u32,
}

/// Which CacheErr layout the processor has. The R4400 differs from the R4000 by the EW bit; the R5000 family follows the
/// NEC VR5000's layout (inferred for an SGI part). The R4600 and R4700 are read with the R4000 layout because IRIX does (software
/// expectation: no R4600 manual is held); any other processor is not decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    R4000,
    R4400,
    R5000,
    Unknown,
}

impl Layout {
    pub fn of(prid: u32) -> Layout {
        match ((prid >> 8) & 0xff, prid & 0xff) {
            (0x04, rev) if rev >= 0x40 => Layout::R4400,
            (0x04 | 0x20 | 0x21, _) => Layout::R4000,
            (0x23, _) => Layout::R5000,
            _ => Layout::Unknown,
        }
    }

    /// The error flags this layout defines, by bit (bit 31 and 30 are the reference and the cache in every known layout).
    fn flags(self) -> &'static [(u32, &'static str)] {
        const R4000: [(u32, &str); 7] =
            [(1 << 29, " ED"), (1 << 28, " ET"), (1 << 27, " ES"), (1 << 26, " EE"), (1 << 25, " EB"), (1 << 24, " EI"), (0, "")];
        const R4400: [(u32, &str); 7] =
            [(1 << 29, " ED"), (1 << 28, " ET"), (1 << 27, " ES"), (1 << 26, " EE"), (1 << 25, " EB"), (1 << 24, " EI"), (1 << 23, " EW")];
        const R5000: [(u32, &str); 7] = [(1 << 29, " ED"), (1 << 28, " ET"), (1 << 26, " EE"), (1 << 25, " EB"), (1 << 24, " EI"), (0, ""), (0, "")];
        match self {
            Layout::R4000 => &R4000,
            Layout::R4400 => &R4400,
            Layout::R5000 => &R5000,
            Layout::Unknown => &[],
        }
    }

    /// Mask of the virtual-index field: bits 2:0 on the R4000 family, 1:0 on the VR5000 layout.
    fn pidx_mask(self) -> u32 {
        if self == Layout::R5000 { 3 } else { 7 }
    }
}

const DATA: u32 = 1 << 31;
const SECONDARY: u32 = 1 << 30;
/// SIdx, bits 21:3: physical address bits 21:3 of the reference.
const SIDX: u32 = ((1 << 22) - 1) & !7;

pub fn describe(s: &CacheErrState) -> Line {
    let mut l = Line::new();
    let layout = Layout::of(s.prid);
    if layout == Layout::Unknown {
        // a processor IRIX has no layout for: the raw value is all that is said
        let _ = write!(
            l,
            "\r\nWindy HAL: cache error, CacheErr layout of PRId {:#06x} unknown, CacheErr {:#010x} ErrorEPC {:#010x} Status {:#010x}\r\n",
            s.prid, s.cache_err, s.error_epc, s.status
        );
        return l;
    }
    let _ = write!(
        l,
        "\r\nWindy HAL: cache error in the {} cache, {} reference:",
        if s.cache_err & SECONDARY != 0 { "secondary" } else { "primary" },
        if s.cache_err & DATA != 0 { "data" } else { "instruction" }
    );
    for &(bit, name) in layout.flags() {
        if bit != 0 && s.cache_err & bit != 0 {
            let _ = l.write_str(name);
        }
    }
    let _ = write!(
        l,
        " SIdx {:#x} PIdx {:#x}, CacheErr {:#010x} ErrorEPC {:#010x} Status {:#010x}\r\n",
        s.cache_err & SIDX,
        s.cache_err & layout.pidx_mask(),
        s.cache_err,
        s.error_epc,
        s.status
    );
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::string::String;

    const R4400: u32 = 0x0450;

    fn text(s: &CacheErrState) -> String {
        String::from_utf8(describe(s).bytes().to_vec()).unwrap()
    }

    #[test]
    fn the_vector_is_the_bev_slot_or_the_kseg1_offset() {
        assert_eq!(VECTOR_BEV, 0xbfc0_0200 + 0x100);
        assert_eq!(VECTOR_NORMAL, 0xa000_0000 + 0x100);
    }

    #[test]
    fn the_layout_follows_the_processor_id() {
        assert_eq!(Layout::of(0x0430), Layout::R4000);
        assert_eq!(Layout::of(0x0450), Layout::R4400);
        assert_eq!(Layout::of(0x2321), Layout::R5000);
        assert_eq!(Layout::of(0x2012), Layout::R4000, "R4600, as IRIX reads it");
        assert_eq!(Layout::of(0x2110), Layout::R4000, "R4700, as IRIX reads it");
        assert_eq!(Layout::of(0x2800), Layout::Unknown);
    }

    #[test]
    fn bits_31_and_30_pick_the_reference_and_the_cache() {
        let t = |v| text(&CacheErrState { cache_err: v, prid: R4400, ..Default::default() });
        assert!(t(0).contains("primary cache, instruction reference"));
        assert!(t(1 << 31).contains("primary cache, data reference"));
        assert!(t(1 << 30).contains("secondary cache, instruction reference"));
        assert!(t(3 << 30).contains("secondary cache, data reference"));
    }

    #[test]
    fn the_line_carries_the_three_saved_registers_and_the_flags() {
        let s = CacheErrState { cache_err: 0xb200_1234, error_epc: 0x8001_0000, status: 0x3040_0004, prid: R4400 };
        assert_eq!(
            text(&s),
            "\r\nWindy HAL: cache error in the primary cache, data reference: ED ET EB SIdx 0x1230 PIdx 0x4, \
             CacheErr 0xb2001234 ErrorEPC 0x80010000 Status 0x30400004\r\n"
        );
    }

    #[test]
    fn es_and_ei_are_r4000_family_flags_and_ew_is_r4400_only() {
        let t = |prid, v| text(&CacheErrState { cache_err: v, prid, ..Default::default() });
        assert!(t(0x0430, 1 << 27 | 1 << 24).contains(": ES EI SIdx"));
        assert!(!t(0x0430, 1 << 23).contains("EW"));
        assert!(t(R4400, 1 << 23).contains(": EW SIdx"));
    }

    #[test]
    fn the_r5000_layout_has_no_es_and_a_two_bit_virtual_index() {
        let s = CacheErrState { cache_err: 1 << 27 | 1 << 24 | 0x7, prid: 0x2321, ..Default::default() };
        let t = text(&s);
        assert!(t.contains(": EI SIdx 0x0 PIdx 0x3"), "{t}");
    }

    #[test]
    fn an_r4600_is_decoded_with_the_r4000_layout_and_an_unknown_processor_is_not() {
        let s = CacheErrState { cache_err: 1 << 31 | 1 << 29 | 0x5, prid: 0x2012, ..Default::default() };
        let t = text(&s);
        assert!(t.contains("primary cache, data reference: ED SIdx 0x0 PIdx 0x5"), "{t}");
        let s = CacheErrState { cache_err: 0xffff_ffff, prid: 0x2800, ..Default::default() };
        let t = text(&s);
        assert!(t.contains("layout of PRId 0x2800 unknown"), "{t}");
        assert!(!t.contains("data reference") && !t.contains(" ED"));
    }

    #[test]
    fn the_longest_line_fits_its_buffer() {
        let s = CacheErrState { cache_err: u32::MAX, error_epc: u32::MAX, status: u32::MAX, prid: R4400 };
        let t = text(&s);
        assert!(t.ends_with("Status 0xffffffff\r\n"), "{t:?}");
        let s = CacheErrState { prid: 0xffff_ffff, ..s };
        assert!(text(&s).ends_with("Status 0xffffffff\r\n"));
    }
}
