//! Power-off through the DS1685 (HalReturnToFirmware routine 1). The sequence is the O2 PROM's own
//! power-off routine (docs/research/specs/spec-fw-power-off-reset.md), except that every wait is bounded.
use crate::clock::stall;
use crate::Backend;
use mace::dev::{self, RTC};

const REG_A: u32 = 0x0a;
/// Bank 1 extended control registers.
const XCTRL4A: u32 = 0x4a;
const XCTRL4B: u32 = 0x4b;

/// Divider bits 6:4 are the oscillator control (bit 4 is the bank select).
const A_DV2: u8 = 0x40;
const A_DV1: u8 = 0x20;
const A_BANK: u8 = 0x10;

/// 4B: wake-up interrupt enable, auxiliary battery enable, kickstart enable.
const X4B_WIE: u8 = 0x02;
const X4B_ABE: u8 = 0x80;
const X4B_KSE: u8 = 0x01;
/// 4A: wake-up flag and kickstart flag (a set flag keeps the supply on), and PAB (power pin to high impedance).
const X4A_FLAGS: u8 = 0x03;
const X4A_PAB: u8 = 0x08;

/// The PROM loops on both without a bound; the supply drops within the first pass or not at all.
const FLAG_POLLS: u32 = 5;
const PASSES: u32 = 3;
const SECOND_US: u32 = 1_000_000;

fn reg<B: Backend>(b: &mut B, n: u32) -> u8 {
    dev::read(b, RTC, n)
}

fn put<B: Backend>(b: &mut B, n: u32, v: u8) {
    dev::write(b, RTC, n, v)
}

fn modify<B: Backend>(b: &mut B, n: u32, f: impl FnOnce(u8) -> u8) {
    let v = reg(b, n);
    put(b, n, f(v));
}

/// Asks the clock to release the supply. Returns only if the supply stayed on after a few
/// passes, with register A as it was found. `scale` is Count ticks per microsecond.
pub fn power_off<B: Backend>(b: &mut B, scale: u32) {
    let a = reg(b, REG_A);
    let idle = (a & !A_DV2) | A_DV1;
    for _ in 0..PASSES {
        put(b, REG_A, idle | A_BANK);
        b.sync();
        modify(b, XCTRL4B, |v| v & !X4B_WIE);
        modify(b, XCTRL4B, |v| v | X4B_ABE | X4B_KSE);
        let mut flags = reg(b, XCTRL4A);
        let mut polls = 0;
        loop {
            put(b, XCTRL4A, flags & !X4A_FLAGS);
            b.sync();
            stall(b, scale, SECOND_US);
            flags = reg(b, XCTRL4A);
            polls += 1;
            if flags & X4A_FLAGS == 0 || polls == FLAG_POLLS {
                break;
            }
        }
        // A flag still set keeps the supply on whatever PAB does: give up rather than assert it.
        if flags & X4A_FLAGS == 0 {
            put(b, XCTRL4A, flags | X4A_PAB);
        }
        put(b, REG_A, idle);
        b.sync();
        stall(b, scale, SECOND_US);
        if flags & X4A_FLAGS != 0 {
            break;
        }
    }
    // Restore what the PROM left in A, in case the caller carries on.
    put(b, REG_A, a);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    const SCALE: u32 = 100;

    fn rec() -> Recorder {
        let mut r = Recorder::new();
        r.count_hz = 100_000_000;
        r.step_ns = 1_000_000; // keeps the one-second stalls to a few thousand reads
        r
    }

    fn at(n: u32) -> u64 {
        dev::reg(RTC, n)
    }

    /// The register writes to the clock as (register address, value).
    fn clock_writes(r: &Recorder) -> std::vec::Vec<(u64, u64)> {
        writes(r, 1).into_iter().filter(|(a, _)| (at(0)..at(0x100)).contains(a)).collect()
    }

    #[test]
    fn a_clean_pass_selects_bank_1_enables_kickstart_clears_flags_then_sets_pab() {
        let mut r = rec();
        set8(&mut r, at(REG_A), 0x4f); // oscillator bit 6 set, bank 0
        set8(&mut r, at(XCTRL4B), 0x02);
        set8(&mut r, at(XCTRL4A), 0x03);
        // the first two check reads after a clear still show a flag, the third does not
        r.queue(at(XCTRL4A), 0x03);
        r.queue(at(XCTRL4A), 0x03);
        r.queue(at(XCTRL4A), 0x03);
        r.queue(at(XCTRL4A), 0x00);
        power_off(&mut r, SCALE);
        let idle = ((0x4f & !0x40) | 0x20) as u64;
        let w = clock_writes(&r);
        assert_eq!(w[0], (at(REG_A), idle | 0x10));
        assert_eq!(w[1], (at(XCTRL4B), 0x00), "wake-up interrupt enable cleared");
        assert_eq!(w[2], (at(XCTRL4B), 0x81), "battery and kickstart enabled");
        assert_eq!(w[3], (at(XCTRL4A), 0x00), "flags cleared");
        assert_eq!(w[4], (at(XCTRL4A), 0x00), "cleared again while a flag stays set");
        assert_eq!(w[5], (at(XCTRL4A), 0x00), "and a third time");
        assert_eq!(w[6], (at(XCTRL4A), 0x08), "PAB only once both flags are clear");
        assert_eq!(w[7], (at(REG_A), idle));
    }

    #[test]
    fn register_a_is_read_once_and_one_second_passes_after_each_flag_clear() {
        let mut r = rec();
        power_off(&mut r, SCALE);
        let a_reads = r.io_reads().iter().filter(|(a, _)| *a == at(REG_A)).count();
        assert_eq!(a_reads, 1);
        assert!(r.now_ns >= 1_000_000_000);
    }

    #[test]
    fn a_flag_that_never_clears_is_given_up_on_without_asserting_pab_and_a_is_restored() {
        let mut r = rec();
        set8(&mut r, at(REG_A), 0x20);
        r.masked.insert(at(XCTRL4A), (0xff, 0x03));
        power_off(&mut r, SCALE);
        let w = clock_writes(&r);
        assert!(w.iter().all(|&(a, v)| a != at(XCTRL4A) || v & 0x08 == 0));
        assert_eq!(w.last(), Some(&(at(REG_A), 0x20)));
        let polls = r.io_reads().iter().filter(|(a, _)| *a == at(XCTRL4A)).count();
        assert_eq!(polls as u32, 1 + FLAG_POLLS);
        assert!(r.now_ns < 60_000_000_000);
    }

    #[test]
    fn a_supply_that_stays_on_after_pab_is_retried_only_a_bounded_number_of_passes() {
        let mut r = rec();
        power_off(&mut r, SCALE);
        let passes = clock_writes(&r).iter().filter(|&&(a, v)| a == at(REG_A) && v & 0x10 != 0).count();
        assert_eq!(passes as u32, PASSES);
    }
}
