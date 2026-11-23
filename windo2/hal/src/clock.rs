//! Count/Compare clock, calibration and the performance counter (design 3.5).
use o2hw::map::CRIME_TIMER;
use o2hw::{rule, Backend};

/// The CRIME timer runs at about 66.67 MHz (design 3.5; an approximation until measured).
pub const CRIME_TIMER_HZ: u64 = 66_666_667;
/// CRIME ticks one calibration sample waits for.
pub const CAL_CRIME_TICKS: u64 = 23_496;
pub const CAL_SAMPLES: u64 = 4;
/// Polls of the CRIME timer before a calibration run is abandoned.
const CAL_POLLS: u32 = if cfg!(test) { 1000 } else { 10_000_000 };
pub use hal_common::clock::{interval_ticks, next_compare, stall_scale, PerfCounter, TIME_INCREMENT};

/// Count ticks per second from the Count deltas of `CAL_SAMPLES` runs of `CAL_CRIME_TICKS`.
pub fn count_rate(deltas: &[u32; CAL_SAMPLES as usize]) -> u32 {
    let sum: u64 = deltas.iter().map(|&d| d as u64).sum();
    (sum * CRIME_TIMER_HZ / (CAL_SAMPLES * CAL_CRIME_TICKS)) as u32
}

/// Measures the Count rate against the CRIME timer: zero Count, wait 23496 CRIME ticks, read
/// Count, four times. `timer_wait` spins the CRIME timer; the caller owns the zeroing of Count.
pub fn measure_count_rate<B: Backend>(b: &mut B) -> u32 {
    let mut deltas = [0u32; CAL_SAMPLES as usize];
    for d in deltas.iter_mut() {
        let t0 = rule::read64(b, CRIME_TIMER) as u32;
        let c0 = b.count();
        let mut polls = 0;
        while (rule::read64(b, CRIME_TIMER) as u32).wrapping_sub(t0) < CAL_CRIME_TICKS as u32 {
            polls += 1;
            if polls > CAL_POLLS {
                return 0; // the timer does not run
            }
        }
        *d = b.count().wrapping_sub(c0);
    }
    count_rate(&deltas)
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
    use o2hw::rec::Recorder;

    #[test]
    fn a_100_mhz_count_calibrates_to_100_mhz() {
        // 23496 CRIME ticks at 66.667 MHz is 352.44 us: 35244 Count ticks at 100 MHz
        let rate = count_rate(&[35_244; 4]);
        assert!((rate as i64 - 100_000_000).abs() < 10_000, "{rate}");
        assert_eq!(stall_scale(rate), 100);
    }

    #[test]
    fn calibration_reads_the_timer_until_enough_ticks_pass() {
        let mut r = Recorder::new();
        // the timer reads 0 for the first load of each run, then runs past the target
        for _ in 0..4 {
            r.queue_raw(64, CRIME_TIMER, 0);
            r.queue_raw(64, CRIME_TIMER, rule::wire64(CAL_CRIME_TICKS));
        }
        r.count_step = 35_244;
        let rate = measure_count_rate(&mut r);
        assert!((rate as i64 - 100_000_000).abs() < 10_000, "{rate}");
    }

    #[test]
    fn calibration_gives_up_when_the_timer_does_not_run() {
        let mut r = Recorder::new();
        r.set_reg64(CRIME_TIMER, 12345);
        assert_eq!(measure_count_rate(&mut r), 0);
    }

    #[test]
    fn stall_waits_the_requested_ticks() {
        let mut r = Recorder::new();
        r.count_step = 10;
        stall(&mut r, 100, 5); // 500 ticks
        assert!(r.count >= 500);
    }
}
