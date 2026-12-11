//! The O2's RAM as CRIME's eight bank controls describe it, and how that RAM reaches NT. The bank
//! control layout and the sizing rule are the PROM's (crime dd6f256, memory controller page).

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

/// The controls for `present` leading 128 MiB banks (1 to 8): bank n decodes at n * 128 MiB, and each
/// empty bank is a copy of bank 0's control.
pub fn controls_for(present: usize) -> [u64; 8] {
    let mut c = [BANK_128M; 8];
    for (n, v) in c.iter_mut().enumerate().take(present.clamp(1, 8)) {
        *v = BANK_128M | 4 * n as u64;
    }
    c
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

/// How many leading banks answer `answers`, the stage's store and load test of a bank, at least 1: bank
/// 0 is the RAM the stage runs in.
pub fn present_banks(mut answers: impl FnMut(usize) -> bool) -> usize {
    (1..8).take_while(|&n| answers(n)).count() + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_128m_banks_are_a_gigabyte() {
        assert_eq!(total_bytes(&controls_for(8)), 1 << 30);
    }

    #[test]
    fn a_bank_that_copies_bank_0_adds_nothing() {
        for n in 1..=8 {
            assert_eq!(total_bytes(&controls_for(n)), (n as u64) << 27, "{n} banks");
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
    fn the_present_banks_are_the_leading_run_and_never_fewer_than_one() {
        let alive = |k: usize| move |n: usize| n < k;
        for k in 1..=8 {
            assert_eq!(present_banks(alive(k)), k);
        }
        assert_eq!(present_banks(|_| false), 1, "bank 0 is the RAM the stage runs in");
        assert_eq!(present_banks(|n| n != 2), 2, "a gap ends the run");
    }
}
