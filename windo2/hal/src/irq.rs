//! Interrupt tables and sources (design 3.4). The kernel dispatches on Cause bits, so an
//! IRQL is a property of the CPU line; CRIME's 32 causes are grouped onto IP2..IP6.
use o2hw::map::{CRIME_INT_MASK, MACE_ISA_INT_MASK, MACE_PCI_CONTROL};
use o2hw::{rule, Backend};

/// IRQL of Cause line IP0..IP7. It must not decrease with the line number.
pub const LINE_IRQL: [u8; 8] = [1, 2, 3, 4, 5, 5, 6, 7];

pub fn irql_mask() -> [u8; 32] {
    hal_common::irql_mask(&LINE_IRQL)
}

pub fn irql_table() -> [u8; 9] {
    hal_common::irql_table(&LINE_IRQL)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// CRIME interrupt cause bit 0..31.
    Crime(u8),
    /// MACE ISA interrupt bit 0..31.
    Isa(u8),
}

/// Vector number: `0x20 + n` for CRIME bit n, `0x40 + n` for ISA bit n.
pub fn vector(s: Source) -> u32 {
    match s {
        Source::Crime(n) => 0x20 + n as u32,
        Source::Isa(n) => 0x40 + n as u32,
    }
}

pub fn source_of_vector(v: u32) -> Option<Source> {
    match v {
        0x20..=0x3f => Some(Source::Crime((v - 0x20) as u8)),
        0x40..=0x5f => Some(Source::Isa((v - 0x40) as u8)),
        _ => None,
    }
}

/// IRQL a source reports, `None` for sources left masked (soft, renderer, video).
pub fn irql(s: Source) -> Option<u8> {
    match s {
        Source::Crime(n) => match n {
            3..=5 => Some(3),
            6 => Some(5),
            7 | 20 | 21 | 30 => Some(6),
            8..=15 | 16..=19 => Some(4),
            _ => None,
        },
        Source::Isa(n) => match n {
            0..=7 => Some(5),
            8..=31 => Some(3),
            _ => None,
        },
    }
}

/// The CRIME cause an ISA bit arrives through (groups: audio, misc, serial and parallel).
pub fn isa_parent(n: u8) -> u8 {
    match n {
        0..=7 => 6,
        8..=15 => 5,
        _ => 4,
    }
}

/// `HalGetInterruptVector` takes a bus level: 0..31 names a CRIME bit, 32..63 an ISA bit.
pub fn from_bus_level(level: u32) -> Option<(u32, u8)> {
    let s = match level {
        0..=31 => Source::Crime(level as u8),
        32..=63 => Source::Isa((level - 32) as u8),
        _ => return None,
    };
    irql(s).map(|i| (vector(s), i))
}

/// CRIME causes that report a hardware error; they are serviced before any device.
const CRIME_ERRORS: [u8; 4] = [20, 21, 7, 30];

/// The CRIME causes in `pending` in service order: errors first, then ascending.
pub fn service_order(pending: u64) -> impl Iterator<Item = u8> {
    let errors = CRIME_ERRORS.into_iter().filter(move |&b| pending & (1 << b) != 0);
    let rest = (0..32u8).filter(move |&b| pending & (1 << b) != 0 && !CRIME_ERRORS.contains(&b));
    errors.chain(rest)
}

/// The HAL's copy of the two enable registers, which are not read back.
#[derive(Default)]
pub struct Enables {
    pub crime: u64,
    pub isa: u64,
}

impl Enables {
    pub fn enable<B: Backend>(&mut self, b: &mut B, s: Source) {
        match s {
            Source::Isa(n) => {
                self.isa |= 1 << n;
                rule::write64(b, MACE_ISA_INT_MASK, self.isa);
                self.crime |= 1 << isa_parent(n);
            }
            Source::Crime(n) => {
                if (8..16).contains(&n) {
                    // the model's MACE masks every PCI pin until this register opens it
                    let control = rule::read32(b, MACE_PCI_CONTROL);
                    rule::write32(b, MACE_PCI_CONTROL, control | 1 << (n - 8));
                }
                self.crime |= 1 << n;
            }
        }
        rule::write64(b, CRIME_INT_MASK, self.crime);
    }

    pub fn disable<B: Backend>(&mut self, b: &mut B, s: Source) {
        match s {
            Source::Isa(n) => {
                self.isa &= !(1 << n);
                rule::write64(b, MACE_ISA_INT_MASK, self.isa);
                let group = isa_parent(n);
                if !(0..32u8).any(|k| isa_parent(k) == group && self.isa & (1 << k) != 0) {
                    self.crime &= !(1 << group);
                }
            }
            Source::Crime(n) => self.crime &= !(1 << n),
        }
        rule::write64(b, CRIME_INT_MASK, self.crime);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use o2hw::rec::Recorder;

    #[test]
    fn irql_never_decreases_with_the_line() {
        assert!(LINE_IRQL.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn status_masks_match_the_design_table() {
        assert_eq!(irql_table(), [0xff, 0xfe, 0xfc, 0xf8, 0xf0, 0xc0, 0x80, 0x00, 0x00]);
    }

    #[test]
    fn irql_mask_picks_the_highest_pending_line() {
        let t = irql_mask();
        // Cause bits 15:12 -> IP7 IP6 IP5 IP4
        assert_eq!(t[0b1000], 7);
        assert_eq!(t[0b1111], 7);
        assert_eq!(t[0b0100], 6);
        assert_eq!(t[0b0110], 6);
        assert_eq!(t[0b0010], 5);
        assert_eq!(t[0b0001], 5);
        // bits 11:8 -> IP3 IP2 IP1 IP0, indexed from 16
        assert_eq!(t[16 + 0b1000], 4);
        assert_eq!(t[16 + 0b0100], 3);
        assert_eq!(t[16 + 0b0010], 2);
        assert_eq!(t[16 + 0b0001], 1);
        assert_eq!(t[16 + 0b0101], 3);
        assert_eq!(t[0], 0);
        assert_eq!(t[16], 0);
    }

    #[test]
    fn vectors_follow_the_source_numbering() {
        assert_eq!(vector(Source::Crime(8)), 0x28);
        assert_eq!(vector(Source::Isa(9)), 0x49);
        assert_eq!(source_of_vector(0x2f), Some(Source::Crime(15)));
        assert_eq!(source_of_vector(0x4d), Some(Source::Isa(13)));
        assert_eq!(source_of_vector(0x1f), None);
        for n in 0..32 {
            assert_eq!(source_of_vector(vector(Source::Crime(n))), Some(Source::Crime(n)));
            assert_eq!(source_of_vector(vector(Source::Isa(n))), Some(Source::Isa(n)));
        }
    }

    #[test]
    fn every_source_reports_the_design_irql() {
        assert_eq!(irql(Source::Crime(8)), Some(4)); // SCSI 0
        assert_eq!(irql(Source::Crime(9)), Some(4));
        assert_eq!(irql(Source::Crime(3)), Some(3)); // Ethernet
        assert_eq!(irql(Source::Crime(5)), Some(3)); // misc group
        assert_eq!(irql(Source::Crime(6)), Some(5)); // audio group
        assert_eq!(irql(Source::Crime(16)), Some(4)); // GBE
        assert_eq!(irql(Source::Crime(20)), Some(6)); // CPU interface error
        assert_eq!(irql(Source::Crime(7)), Some(6)); // MACE PCI error
        assert_eq!(irql(Source::Crime(0)), None);
        assert_eq!(irql(Source::Crime(22)), None);
        assert_eq!(irql(Source::Isa(9)), Some(3)); // PS/2 keyboard
        assert_eq!(irql(Source::Isa(3)), Some(5)); // audio
        assert_eq!(irql(Source::Isa(20)), Some(3)); // serial
    }

    #[test]
    fn a_source_never_reports_a_lower_irql_than_the_line_it_arrives_on() {
        // The group of an ISA bit and its CRIME parent must report the same IRQL, or the
        // masking by IRQL would let the child through while the parent is masked.
        for n in 0..32u8 {
            assert_eq!(irql(Source::Isa(n)), irql(Source::Crime(isa_parent(n))));
        }
    }

    #[test]
    fn errors_are_serviced_before_devices() {
        let pending = (1u64 << 9) | (1 << 8) | (1 << 21) | (1 << 3) | (1 << 30);
        let order: std::vec::Vec<u8> = service_order(pending).collect();
        assert_eq!(order, [21, 30, 3, 8, 9]);
        assert_eq!(service_order(0).count(), 0);
        assert_eq!(service_order(1 << 40).count(), 0);
    }

    #[test]
    fn bus_levels_map_onto_vectors() {
        assert_eq!(from_bus_level(9), Some((0x29, 4)));
        assert_eq!(from_bus_level(32 + 11), Some((0x4b, 3)));
        assert_eq!(from_bus_level(0), None);
        assert_eq!(from_bus_level(64), None);
    }

    #[test]
    fn enabling_a_crime_source_writes_the_swapped_mask() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        e.enable(&mut r, Source::Crime(8));
        assert_eq!(r.stores64(), [(CRIME_INT_MASK, rule::wire64(1u64 << 8))]);
        e.disable(&mut r, Source::Crime(8));
        assert_eq!(r.stores64()[1], (CRIME_INT_MASK, 0));
    }

    #[test]
    fn enabling_a_pci_cause_opens_its_mace_pin_and_keeps_the_other_control_bits() {
        let mut r = Recorder::new();
        r.set_reg32(MACE_PCI_CONTROL, 0xff00_0100);
        let mut e = Enables::default();
        e.enable(&mut r, Source::Crime(9));
        assert_eq!(
            r.ops[1],
            o2hw::rec::Op::Store32(MACE_PCI_CONTROL, rule::wire32(0xff00_0102))
        );
        assert_eq!(r.stores64(), [(CRIME_INT_MASK, rule::wire64(1u64 << 9))]);
        let mut r = Recorder::new();
        e.enable(&mut r, Source::Crime(3));
        assert!(r.ops.iter().all(|o| !matches!(o, o2hw::rec::Op::Store32(..))));
    }

    #[test]
    fn an_isa_child_also_enables_its_group_until_the_last_child_goes() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        e.enable(&mut r, Source::Isa(9));
        e.enable(&mut r, Source::Isa(11));
        assert_eq!(e.isa, (1 << 9) | (1 << 11));
        assert_eq!(e.crime, 1 << 5);
        e.disable(&mut r, Source::Isa(9));
        assert_eq!(e.crime, 1 << 5);
        e.disable(&mut r, Source::Isa(11));
        assert_eq!(e.crime, 0);
        assert_eq!(r.stores64()[0], (MACE_ISA_INT_MASK, rule::wire64(1u64 << 9)));
        assert_eq!(r.stores64()[1], (CRIME_INT_MASK, rule::wire64(1u64 << 5)));
    }
}
