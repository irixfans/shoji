//! Count/Compare clock and its calibration against the Hub real-time counter (design 4.5).
use hal_common::clock::{interval_ticks, next_compare, stall_scale, TIME_INCREMENT};
use ip27hw::map::{self, pi};
use ip27hw::{rule, Backend};

/// RT ticks one calibration sample waits for (2 ms at 1.25 MHz), and the number of samples.
pub const CAL_RT_TICKS: u64 = 2500;
pub const CAL_SAMPLES: u32 = 4;
const RT_MASK: u64 = (1 << 52) - 1;
/// RT reads one calibration sample may spend before the counter is called dead.
const CAL_POLLS: u32 = if cfg!(test) { 100_000 } else { 10_000_000 };

pub fn rt_count<B: Backend>(b: &mut B) -> u64 {
    rule::hub64(b, map::HUB_PI + pi::RT_COUNT) & RT_MASK
}

/// Count ticks per second from the Count and RT deltas summed over the samples.
pub fn count_rate(count_delta: u64, rt_delta: u64) -> u32 {
    (count_delta * pi::RT_HZ / rt_delta) as u32
}

/// Measures the Count rate: zero Count, read the RT counter, wait for 2500 RT ticks, read Count;
/// four samples summed. The RT delta is the one actually seen, so a late read costs only the
/// latency of one device load against 2 ms. Returns 0 if the RT counter does not run.
pub fn measure_count_rate<B: Backend>(b: &mut B) -> u32 {
    let (mut counts, mut rts) = (0u64, 0u64);
    for _ in 0..CAL_SAMPLES {
        b.set_count(0);
        let t0 = rt_count(b);
        let mut t = t0;
        let mut polls = 0;
        while t.wrapping_sub(t0) & RT_MASK < CAL_RT_TICKS {
            polls += 1;
            if polls > CAL_POLLS {
                return 0;
            }
            t = rt_count(b);
        }
        counts += b.count() as u64;
        rts += t.wrapping_sub(t0) & RT_MASK;
    }
    count_rate(counts, rts)
}

/// `PCR.StallScaleFactor` and the other numbers one calibration yields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Calibration {
    pub rate: u32,
    pub stall_scale: u32,
    pub interval: u32,
}

pub fn calibrate<B: Backend>(b: &mut B) -> Calibration {
    let rate = measure_count_rate(b);
    Calibration { rate, stall_scale: stall_scale(rate), interval: interval_ticks(rate, TIME_INCREMENT) }
}

/// The system clock: Compare advances by one interval per interrupt.
pub struct Clock {
    pub interval: u32,
    pub compare: u32,
}

impl Clock {
    pub fn arm<B: Backend>(b: &mut B, interval: u32) -> Clock {
        let compare = b.count().wrapping_add(interval);
        b.set_compare(compare);
        Clock { interval, compare }
    }

    /// The IP7 interrupt: writing Compare clears the request.
    pub fn tick<B: Backend>(&mut self, b: &mut B) {
        self.compare = next_compare(self.compare, self.interval, b.count());
        b.set_compare(self.compare);
    }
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
    use ip27hw::rec::{Op, Recorder};

    #[test]
    fn the_rate_is_measured_against_the_rt_counter() {
        for hz in [97_500_000u64, 100_000_000, 195_000_000 / 2, 150_000_000] {
            let mut r = Recorder::with_clock(hz);
            let rate = measure_count_rate(&mut r) as i64;
            assert!((rate - hz as i64).abs() * 100 < hz as i64, "{hz}: measured {rate}");
            assert!((rate - hz as i64).abs() * 1000 < hz as i64, "within 0.1 percent: {hz} {rate}");
        }
    }

    #[test]
    fn calibration_gives_up_when_the_rt_counter_does_not_run() {
        let mut r = Recorder::new();
        r.regs.insert(0x0103_0100, 12345);
        assert_eq!(measure_count_rate(&mut r), 0);
    }

    #[test]
    fn each_sample_zeroes_count_and_waits_for_enough_rt_ticks() {
        let mut r = Recorder::with_clock(100_000_000);
        calibrate(&mut r);
        let zeros = r.ops.iter().filter(|o| matches!(o, Op::SetCount(0))).count();
        assert_eq!(zeros, 4);
        // every RT read is a doubleword at PI + 0x30100
        assert!(r.io_reads().iter().all(|&(pa, bytes)| pa == 0x0103_0100 && bytes == 8));
    }

    #[test]
    fn calibration_gives_the_stall_scale_and_the_ten_millisecond_interval() {
        let mut r = Recorder::with_clock(100_000_000);
        let c = calibrate(&mut r);
        assert!((c.rate as i64 - 100_000_000).abs() < 100_000);
        assert_eq!(c.stall_scale, c.rate.div_ceil(1_000_000));
        assert!((c.interval as i64 - 1_000_000).abs() < 1_000);
    }

    #[test]
    fn the_clock_arms_one_interval_ahead_and_rearms_each_tick() {
        let mut r = Recorder::new();
        r.count_fixed = 1000;
        let mut c = Clock::arm(&mut r, 500);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1500)));
        r.count_fixed = 1520;
        c.tick(&mut r);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(2000)));
        r.count_fixed = 9000; // a stalled system skips ahead rather than firing in a burst
        c.tick(&mut r);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(9500)));
    }

    #[test]
    fn stall_waits_the_requested_ticks() {
        let mut r = Recorder::with_clock(100_000_000);
        stall(&mut r, 100, 5);
        assert!(r.count() >= 500);
    }
}
