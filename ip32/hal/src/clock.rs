//! Count/Compare clock, calibration and the performance counter (design 3.5).
use crate::Backend;

/// The CRIME timer runs at about 66.67 MHz (design 3.5; an approximation until measured).
pub const CRIME_TIMER_HZ: u64 = 66_666_667;
/// CRIME ticks one calibration run waits for (3.5 ms; shorter runs are dominated by the jitter of
/// the timer read under emulation).
pub const CAL_CRIME_TICKS: u64 = 234_960;
pub const CAL_SAMPLES: u64 = 4;
/// Polls of the CRIME timer before a calibration run is abandoned.
const CAL_POLLS: u32 = if cfg!(test) { 1000 } else { 10_000_000 };
pub use hal_common::clock::{interval_ticks, next_compare, stall_scale, PerfCounter, TIME_INCREMENT};
/// The R5000 O2's Count rate, used for the clock if the calibration finds no running timer.
pub const NOMINAL_COUNT_HZ: u32 = 100_000_000;

/// Count ticks per second from Count ticks and CRIME timer ticks measured over the same spans.
pub fn count_rate(count_ticks: u64, timer_ticks: u64) -> u32 {
    if timer_ticks == 0 {
        return 0;
    }
    (count_ticks * CRIME_TIMER_HZ / timer_ticks) as u32
}

/// The CRIME timer and, taken around the (slow) timer read, the Count at that moment.
fn stamp<B: Backend>(b: &mut B) -> (u32, u32) {
    let before = b.count();
    let timer = crime::timer(b) as u32;
    let after = b.count();
    (timer, before.wrapping_add(after.wrapping_sub(before) / 2))
}

/// Four runs of at least 234960 timer ticks; returns the Count and timer ticks that really passed,
/// summed, or (0, 0) if the timer does not run. `stamp` centres Count on the slow timer read.
pub fn measure_count_rate<B: Backend>(b: &mut B) -> (u64, u64) {
    let (mut count, mut timer) = (0u64, 0u64);
    for _ in 0..CAL_SAMPLES {
        let (t0, c0) = stamp(b);
        let mut polls = 0;
        let (t1, c1) = loop {
            let s = stamp(b);
            if s.0.wrapping_sub(t0) >= CAL_CRIME_TICKS as u32 {
                break s;
            }
            polls += 1;
            if polls > CAL_POLLS {
                return (0, 0);
            }
        };
        count += c1.wrapping_sub(c0) as u64;
        timer += t1.wrapping_sub(t0) as u64;
    }
    (count, timer)
}

/// Spins for `us` microseconds of Count at `scale` ticks per microsecond.
pub fn stall<B: Backend>(b: &mut B, scale: u32, us: u32) {
    let ticks = (us as u64 * scale as u64).min(u32::MAX as u64) as u32;
    let start = b.count();
    while b.count().wrapping_sub(start) < ticks {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use crime::rule::wire64;
    use mips_cpu::Cp0;

    #[test]
    fn a_100_mhz_count_calibrates_to_100_mhz() {
        // 234960 CRIME ticks at 66.667 MHz is 3.5244 ms: 352440 Count ticks at 100 MHz
        let rate = count_rate(4 * 352_440, 4 * CAL_CRIME_TICKS);
        assert!((rate as i64 - 100_000_000).abs() < 10_000, "{rate}");
        assert_eq!(stall_scale(rate), 100);
    }

    #[test]
    fn calibration_uses_the_timer_ticks_that_really_passed() {
        let mut r = Recorder::new();
        // each run: the timer reads 0, then 200 ticks past the target. The recorder's virtual time
        // advances one step per read, and a stamp is three reads (Count, timer, Count), so Count
        // runs 1.5 per timer tick when each step is half the run's Count ticks over three.
        for _ in 0..4 {
            r.queue(crime::TIMER, 0);
            r.queue(crime::TIMER, wire64(CAL_CRIME_TICKS + 200));
        }
        r.count_hz = (CAL_CRIME_TICKS + 200) * 3 / 2 * 1_000_000_000 / (3 * r.step_ns);
        let (c, t) = measure_count_rate(&mut r);
        let rate = count_rate(c, t);
        let want = CRIME_TIMER_HZ as i64 * 3 / 2;
        assert!((rate as i64 - want).abs() < want / 1000, "{rate}");
    }

    #[test]
    fn calibration_gives_up_when_the_timer_does_not_run() {
        let mut r = Recorder::new();
        set64(&mut r, crime::TIMER, 12345);
        assert_eq!(measure_count_rate(&mut r), (0, 0));
    }

    #[test]
    fn stall_waits_the_requested_ticks() {
        let mut r = Recorder::new();
        r.count_hz = 100_000_000;
        stall(&mut r, 100, 5); // 500 ticks
        assert!(r.count() >= 500);
    }
}
