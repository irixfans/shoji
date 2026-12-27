//! The O2's RAM as CRIME's eight bank controls describe it, and how that RAM reaches NT. The bank
//! control layout, the probe and the packing are the stock PROM's (chips `platforms/ip32/prom-memory.md`,
//! established for PROM 4.8 and 4.18; crime 153e9b7 `devices/re/memory.md` and `software/kernel/memory-banks.md`).

/// Control bit 8: the bank is built from 64 Mbit parts, 128 MiB; clear is 32 MiB (16 Mbit).
pub const BANK_128M: u64 = 0x100;
/// Bytes of RAM the low aliases at KSEG0 and KSEG1 reach.
pub const LOW_BYTES: u64 = 256 << 20;
/// Where the whole decoded window sits in the physical map; NT addresses RAM above `LOW_BYTES` here.
pub const FULL_WINDOW: u64 = 0x4000_0000;

pub fn bank_bytes(control: u64) -> u64 {
    if control & BANK_128M != 0 { 128 << 20 } else { 32 << 20 }
}

/// Total RAM: bank 0's size plus the size of every other bank whose control differs from bank 0's.
/// The PROM leaves an empty bank holding a copy of bank 0's control, so it adds nothing.
pub fn total_bytes(controls: &[u64; 8]) -> u64 {
    bank_bytes(controls[0]) + controls[1..].iter().filter(|&&c| c != controls[0]).map(|&c| bank_bytes(c)).sum::<u64>()
}

/// What a bank's four-offset probe found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    Absent,
    Mib32,
    Mib128,
}

impl Bank {
    fn bytes(self) -> u64 {
        match self {
            Bank::Absent => 0,
            Bank::Mib32 => 32 << 20,
            Bank::Mib128 => 128 << 20,
        }
    }
}

/// Each bank is probed at `n * 128 MiB` in the full window, at these offsets from it.
pub const PROBE_OFFSETS: [u32; 4] = [0, (32 << 20) - 8, 32 << 20, (128 << 20) - 8];

/// The doubleword the probe stores at `offset`: its complement in the high word, itself in the low.
pub fn probe_value(offset: u32) -> u64 {
    u64::from(!offset) << 32 | u64::from(offset)
}

/// The control for probing bank `n`: 128 MiB parts decoding at `n * 128 MiB`. The PROM writes it to banks
/// `n` to 7 together, so the lowest match, bank `n`, answers and no access misses every bank.
pub fn probe_control(n: usize) -> u64 {
    BANK_128M | ((n as u64 * (128 << 20)) >> 25) & 0x1f
}

/// What the four reads of `PROBE_OFFSETS`, after the four stores, say about the part: a 32 MiB part wraps
/// at 32 MiB, so offset 0 reads what offset 32 MiB stored and offset 32 MiB - 8 what the last one stored;
/// a 128 MiB part reads all four as stored; anything else is empty. A 64 MiB part would pass as 128 MiB
/// (no such size exists; PROM question 1).
pub fn classify(read: &[u64; 4]) -> Bank {
    let v = PROBE_OFFSETS.map(probe_value);
    if *read == v {
        Bank::Mib128
    } else if *read == [v[2], v[3], v[2], v[3]] {
        Bank::Mib32
    } else {
        Bank::Absent
    }
}

/// The controls the PROM programs after probing, or `None` when bank 0 holds nothing (the PROM stops
/// there): every 128 MiB bank in bank order from decode offset 0, then every 32 MiB bank, then each absent
/// bank as a copy of bank 0's control. RAM is dense from 0 and a bank's position follows its size.
pub fn layout(found: &[Bank; 8]) -> Option<[u64; 8]> {
    if found[0] == Bank::Absent {
        return None;
    }
    let mut controls = [0u64; 8];
    let mut addr = 0u64;
    for (kind, geometry) in [(Bank::Mib128, BANK_128M), (Bank::Mib32, 0)] {
        for n in (0..8).filter(|&n| found[n] == kind) {
            controls[n] = geometry | (addr >> 25) & 0x1f;
            addr += kind.bytes();
        }
    }
    for n in (0..8).filter(|&n| found[n] == Bank::Absent) {
        controls[n] = controls[0];
    }
    Some(controls)
}

/// The RAM at the bottom of the map the stage keeps its framebuffer shadow, RAM disk and load area in:
/// the first 128 MiB, or all of it when less.
pub fn stage_bytes(total: u64) -> u32 {
    total.min(128 << 20) as u32
}

/// Offsets the stage's read-back test touches: the start and the last doubleword of each 32 MiB of RAM
/// the low aliases reach. RAM above them is reached only through the full window.
pub fn low_check_offsets(total: u64) -> impl Iterator<Item = u32> {
    let steps = total.min(LOW_BYTES) >> 25;
    (0..steps).flat_map(|k| [(k << 25) as u32, ((k + 1) << 25) as u32 - 8])
}

/// What NT is told: pages of RAM at address 0 (the low aliases' reach), and `(first page, pages)` of
/// the rest, which NT reaches in the full window.
#[derive(Debug, PartialEq, Eq)]
pub struct Split {
    pub low_pages: u32,
    pub extra_first: u32,
    pub extra_pages: u32,
}

pub fn split(total: u64) -> Split {
    let low = total.min(LOW_BYTES);
    Split { low_pages: (low >> 12) as u32, extra_first: ((FULL_WINDOW + LOW_BYTES) >> 12) as u32, extra_pages: ((total - low) >> 12) as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    use Bank::*;

    fn packed(found: [Bank; 8]) -> [u64; 8] {
        layout(&found).expect("bank 0 holds RAM")
    }

    /// The probe as the stage runs it on a part of `size` bytes: four stores, then four loads, the address
    /// wrapping modulo the size; an empty bank (`None`) reads zero.
    fn probe(size: Option<u64>) -> Bank {
        let mut mem = std::collections::BTreeMap::new();
        for o in PROBE_OFFSETS {
            if let Some(size) = size {
                mem.insert(u64::from(o) % size, probe_value(o));
            }
        }
        classify(&PROBE_OFFSETS.map(|o| size.and_then(|s| mem.get(&(u64::from(o) % s)).copied()).unwrap_or(0)))
    }

    #[test]
    fn eight_128m_banks_are_a_gigabyte() {
        assert_eq!(total_bytes(&packed([Mib128; 8])), 1 << 30);
    }

    #[test]
    fn a_bank_that_copies_bank_0_adds_nothing() {
        for n in 1..=8 {
            let mut found = [Absent; 8];
            found[..n].fill(Mib128);
            assert_eq!(total_bytes(&packed(found)), (n as u64) << 27, "{n} banks");
        }
    }

    #[test]
    fn a_32m_bank_counts_32_mib() {
        let mut c = [0; 8];
        c[1] = 1;
        assert_eq!(total_bytes(&c), 64 << 20, "bank 0 and bank 1, the rest copies of bank 0");
        c[2] = 2;
        assert_eq!(total_bytes(&c), 96 << 20);
        c[0] = BANK_128M;
        c[3..].fill(BANK_128M);
        assert_eq!(total_bytes(&c), (128 + 32 + 32) << 20, "banks 1 and 2 differ from bank 0, the rest copy it");
    }

    #[test]
    fn up_to_256_mib_is_all_low() {
        let s = split(128 << 20);
        assert_eq!((s.low_pages, s.extra_pages), (0x8000, 0));
        let s = split(256 << 20);
        assert_eq!((s.low_pages, s.extra_pages), (0x10000, 0));
    }

    #[test]
    fn a_gigabyte_has_768_mib_in_the_full_window_above_the_low_256() {
        assert_eq!(split(1 << 30), Split { low_pages: 0x10000, extra_first: 0x50000, extra_pages: 0x30000 });
        assert_eq!(split(384 << 20), Split { low_pages: 0x10000, extra_first: 0x50000, extra_pages: 0x8000 });
    }

    #[test]
    fn the_probe_tells_32_mib_128_mib_and_nothing_apart() {
        assert_eq!(probe(Some(32 << 20)), Mib32);
        assert_eq!(probe(Some(128 << 20)), Mib128);
        assert_eq!(probe(None), Absent);
        assert_eq!(probe(Some(64 << 20)), Mib128, "no 64 MiB size exists; one would pass as 128");
    }

    #[test]
    fn a_bank_that_echoes_one_pattern_or_floats_high_is_absent() {
        assert_eq!(classify(&[probe_value(0); 4]), Absent);
        assert_eq!(classify(&[u64::MAX; 4]), Absent);
        let mut v = PROBE_OFFSETS.map(probe_value);
        v[3] ^= 1;
        assert_eq!(classify(&v), Absent, "one data bit stuck on the last offset");
    }

    #[test]
    fn the_probe_values_follow_the_proms_form() {
        assert_eq!(probe_value(0), 0xffff_ffff_0000_0000);
        assert_eq!(probe_value(32 << 20), 0xfdff_ffff_0200_0000);
    }

    #[test]
    fn probing_bank_n_decodes_it_at_n_times_128_mib() {
        assert_eq!([0, 1, 2, 7].map(probe_control), [0x100, 0x104, 0x108, 0x11c]);
    }

    #[test]
    fn banks_pack_128_mib_ones_first_then_32_mib_ones_and_empty_ones_copy_bank_0() {
        // bank 0 32 MiB, bank 1 128 MiB, bank 2 empty, bank 3 128 MiB, bank 4 32 MiB
        let c = packed([Mib32, Mib128, Absent, Mib128, Mib32, Absent, Absent, Absent]);
        assert_eq!(c[1], 0x100, "the first 128 MiB bank sits at 0");
        assert_eq!(c[3], 0x104, "the next at 128 MiB");
        assert_eq!(c[0], 8, "the first 32 MiB bank follows at 256 MiB (bits 29:25 = 8)");
        assert_eq!(c[4], 9);
        assert_eq!([c[2], c[5], c[6], c[7]], [c[0]; 4]);
        assert_eq!(total_bytes(&c), (128 + 128 + 32 + 32) << 20);
    }

    #[test]
    fn a_gigabyte_of_32_mib_parts_fills_banks_at_every_32_mib() {
        let c = packed([Mib32; 8]);
        assert_eq!(c, [0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(total_bytes(&c), 256 << 20);
    }

    #[test]
    fn nothing_in_bank_0_is_no_layout() {
        assert_eq!(layout(&[Absent, Mib128, Mib128, Absent, Absent, Absent, Absent, Absent]), None);
    }

    #[test]
    fn a_mixed_layout_splits_into_the_low_aliases_and_the_full_window() {
        let total = total_bytes(&packed([Mib128, Mib128, Mib32, Mib32, Absent, Absent, Absent, Absent]));
        assert_eq!(total, 320 << 20);
        assert_eq!(split(total), Split { low_pages: 0x10000, extra_first: 0x50000, extra_pages: 0x4000 });
    }

    #[test]
    fn the_stage_keeps_its_data_in_the_first_128_mib_or_all_there_is() {
        assert_eq!(stage_bytes(32 << 20), 32 << 20);
        assert_eq!(stage_bytes(1 << 30), 128 << 20);
    }

    #[test]
    fn the_read_back_test_touches_each_32_mib_start_and_end_the_low_aliases_reach() {
        let at = |total: u64| low_check_offsets(total).collect::<std::vec::Vec<_>>();
        assert_eq!(at(32 << 20), [0, 0x1ff_fff8]);
        assert_eq!(at(96 << 20), [0, 0x1ff_fff8, 0x200_0000, 0x3ff_fff8, 0x400_0000, 0x5ff_fff8]);
        assert_eq!(at(1 << 30).len(), 16, "nothing past the 256 MiB the low aliases reach");
        assert_eq!(*at(1 << 30).last().unwrap(), 0xfff_fff8);
    }
}
