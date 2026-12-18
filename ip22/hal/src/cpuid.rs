//! The stage's view of the processor: the ARC names of an R4x00 part from PRId, and the Count-rate
//! arithmetic its delays use. The firmware stage (devarc) includes this file by path.

/// What a PRId names: the short part name and the ARC identifiers of the processor and its FPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Names {
    pub part: &'static str,
    pub cpu: &'static str,
    pub fpu: &'static str,
}

const R4000: Names = Names { part: "R4000", cpu: "MIPS-R4000", fpu: "MIPS-R4000FPC" };
const R4400: Names = Names { part: "R4400", cpu: "MIPS-R4400", fpu: "MIPS-R4400FPC" };
const R4600: Names = Names { part: "R4600", cpu: "MIPS-R4600", fpu: "MIPS-R4600FPC" };
const R4700: Names = Names { part: "R4700", cpu: "MIPS-R4700", fpu: "MIPS-R4700FPC" };
const R5000: Names = Names { part: "R5000", cpu: "MIPS-R5000", fpu: "MIPS-R5000FPC" };

/// The part a PRId names (implementation in bits 15:8; revision 0x40 and up is the R4400); `None` for any
/// other, which the stage refuses rather than call it something else.
pub fn names(prid: u32) -> Option<Names> {
    match (prid >> 8 & 0xff, prid & 0xff) {
        (0x04, rev) if rev >= 0x40 => Some(R4400),
        (0x04, _) => Some(R4000),
        (0x20, _) => Some(R4600),
        (0x21, _) => Some(R4700),
        (0x23, _) => Some(R5000),
        _ => None,
    }
}

/// Count ticks per second from a Count delta and the ticks of a 1 MHz reference over the same time; `None`
/// when the reference did not move or the rate does not fit 32 bits.
pub fn rate_hz(count_ticks: u32, ref_ticks: u32) -> Option<u32> {
    let hz = u64::from(count_ticks) * 1_000_000 / u64::from(ref_ticks.max(1));
    u32::try_from(hz).ok().filter(|_| ref_ticks != 0)
}

/// Count ticks in `us` microseconds at `hz`.
pub fn ticks_for_us(hz: u32, us: u32) -> u64 {
    u64::from(hz) * u64::from(us) / 1_000_000
}

/// Milliseconds in `ticks` Count ticks at `hz`.
pub fn millis(ticks: u64, hz: u32) -> u64 {
    ticks * 1000 / u64::from(hz)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_prid_names_its_own_part_and_fpu() {
        let by = |prid| names(prid).map(|n| (n.part, n.cpu, n.fpu));
        assert_eq!(by(0x0450), Some(("R4400", "MIPS-R4400", "MIPS-R4400FPC")));
        assert_eq!(by(0x0430), Some(("R4000", "MIPS-R4000", "MIPS-R4000FPC")));
        assert_eq!(by(0x2012), Some(("R4600", "MIPS-R4600", "MIPS-R4600FPC")));
        assert_eq!(by(0x2150), Some(("R4700", "MIPS-R4700", "MIPS-R4700FPC")));
        assert_eq!(by(0x2310), Some(("R5000", "MIPS-R5000", "MIPS-R5000FPC")));
        assert_eq!(by(0x2321), Some(("R5000", "MIPS-R5000", "MIPS-R5000FPC")));
    }

    #[test]
    fn the_r4000_and_r4400_split_at_revision_0x40_as_the_hals_decode_does() {
        assert_eq!(names(0x043f).unwrap().part, "R4000");
        assert_eq!(names(0x0440).unwrap().part, "R4400");
    }

    #[test]
    fn a_part_the_stage_has_no_name_for_gets_none_and_not_the_r4400s() {
        for prid in [0x0900, 0x0e00, 0x2200, 0x0000, 0xab37] {
            assert_eq!(names(prid), None, "{prid:#x}");
        }
    }

    #[test]
    fn every_part_the_hal_decodes_has_a_name_the_stage_agrees_with() {
        for (prid, config) in [(0x0430u32, 1 << 17), (0x0450, 1 << 17), (0x2012, 0), (0x2150, 0), (0x2321, 0)] {
            let hal = mips_cpu::r4000::decode(prid, config).unwrap().part;
            assert!(hal.starts_with(names(prid).unwrap().part), "{hal}");
        }
    }

    #[test]
    fn the_rate_is_count_ticks_over_a_megahertz_reference() {
        assert_eq!(rate_hz(1_500_000, 20_000), Some(75_000_000));
        assert_eq!(rate_hz(1_800_000, 20_000), Some(90_000_000));
        assert_eq!(rate_hz(2_660_000, 20_000), Some(133_000_000));
        assert_eq!(rate_hz(1, 0), None, "a reference that did not move measures nothing");
        assert_eq!(rate_hz(u32::MAX, 1), None, "nor does a rate past 32 bits");
    }

    #[test]
    fn a_delay_is_the_measured_rate_not_75_mhz() {
        assert_eq!(ticks_for_us(75_000_000, 1000), 75_000);
        assert_eq!(ticks_for_us(90_000_000, 1000), 90_000);
        assert_eq!(ticks_for_us(133_333_333, 4_000_000), 533_333_332);
        assert_eq!(millis(90_000_000, 90_000_000), 1000);
        assert_eq!(millis(75_000, 75_000_000), 1);
        assert_eq!(ticks_for_us(250_000_000, u32::MAX), 1_073_741_823_750, "a long wait does not wrap");
    }
}
