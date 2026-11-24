//! Which R4x00 the HAL runs on and what its primary caches look like, from PRId and Config
//! (design 4.4). Class A is R4000PC and R4400PC. Classes B and C need secondary or board-level
//! cache work the HAL does not do yet.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// R4000PC, R4400PC: direct-mapped primaries, no secondary cache.
    A,
    /// R4000SC, R4400SC: secondary cache on the module.
    B,
    /// R4600, R4700, R5000: two-way primaries, a board-level cache that must be wiped and kept off.
    C,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Primary {
    pub size: u32,
    pub line: u32,
    pub ways: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cpu {
    pub part: &'static str,
    pub class: Class,
    pub icache: Primary,
    pub dcache: Primary,
    /// Bytes per secondary cache line, from Config.SB; 0 when the part has none.
    pub scache_line: u32,
}

const CONFIG_SC_ABSENT: u32 = 1 << 17;

/// `None` for a part the HAL has no cache routines for.
pub fn decode(prid: u32, config: u32) -> Option<Cpu> {
    let imp = (prid >> 8) & 0xff;
    let rev = prid & 0xff;
    let (part, class, ways) = match imp {
        0x04 => {
            let r4400 = rev >= 0x40;
            let sc = config & CONFIG_SC_ABSENT == 0;
            let part = match (r4400, sc) {
                (false, false) => "R4000PC",
                (false, true) => "R4000SC",
                (true, false) => "R4400PC",
                (true, true) => "R4400SC",
            };
            (part, if sc { Class::B } else { Class::A }, 1)
        }
        0x20 => ("R4600", Class::C, 2),
        0x21 => ("R4700", Class::C, 2),
        0x23 => ("R5000", Class::C, 2),
        _ => return None,
    };
    let size = |shift: u32| 4096u32 << ((config >> shift) & 7);
    let line = |bit: u32| if config & (1 << bit) != 0 { 32 } else { 16 };
    // Config.SB, bits 23:22: block of 4, 8, 16 or 32 words. Only class B has the field.
    let scache_line = if class == Class::B { 16 << ((config >> 22) & 3) } else { 0 };
    Some(Cpu {
        part,
        class,
        icache: Primary { size: size(9), line: line(5), ways },
        dcache: Primary { size: size(6), line: line(4), ways },
        scache_line,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_r4400pc_has_direct_mapped_primaries() {
        // Config: IC 2 (16 KiB), DC 2 (16 KiB), IB and DB set (32-byte lines), SC absent
        let config = (2 << 9) | (2 << 6) | (1 << 5) | (1 << 4) | (1 << 17);
        let c = decode(0x0450, config).unwrap();
        assert_eq!((c.part, c.class), ("R4400PC", Class::A));
        assert_eq!((c.dcache.size, c.dcache.line, c.dcache.ways), (16384, 32, 1));
        let c = decode(0x0430, (1 << 9) | (1 << 6) | (1 << 17)).unwrap();
        assert_eq!((c.part, c.icache.size, c.icache.line), ("R4000PC", 8192, 16));
    }

    #[test]
    fn secondary_cache_and_board_cache_parts_are_other_classes() {
        assert_eq!(decode(0x0450, 0).unwrap().class, Class::B);
        let r5000 = decode(0x2321, (3 << 9) | (3 << 6) | (1 << 5) | (1 << 4)).unwrap();
        assert_eq!((r5000.part, r5000.class, r5000.dcache.size, r5000.dcache.ways), ("R5000", Class::C, 32768, 2));
        assert_eq!(decode(0x2012, 0).unwrap().part, "R4600");
        assert!(decode(0x0900, 0).is_none());
    }

    #[test]
    fn a_secondary_cache_line_comes_from_config_sb() {
        let base = (2 << 9) | (2 << 6) | (1 << 5) | (1 << 4);
        assert_eq!(decode(0x0450, base | (1 << 22)).unwrap().scache_line, 32);
        assert_eq!(decode(0x0450, base | (3 << 22)).unwrap().scache_line, 128);
        assert_eq!(decode(0x0430, base).unwrap().scache_line, 16, "an R4000SC with SB 0");
        assert_eq!(decode(0x0450, base | (1 << 17) | (3 << 22)).unwrap().scache_line, 0, "no secondary cache");
    }

    #[test]
    fn the_r4600_has_two_16_kib_ways_and_the_r5000_two_32_kib_ones() {
        let r4600 = decode(0x2012, (2 << 9) | (2 << 6) | (1 << 5) | (1 << 4)).unwrap();
        assert_eq!((r4600.dcache.size, r4600.dcache.ways, r4600.dcache.line), (16384, 2, 32));
        assert_eq!((r4600.icache.size, r4600.icache.ways), (16384, 2));
        let r5000 = decode(0x2321, (3 << 9) | (3 << 6) | (1 << 5) | (1 << 4)).unwrap();
        assert_eq!((r5000.icache.size, r5000.icache.ways, r5000.scache_line), (32768, 2, 0));
        assert_eq!(decode(0x2150, (2 << 9) | (2 << 6)).unwrap().part, "R4700");
    }
}
