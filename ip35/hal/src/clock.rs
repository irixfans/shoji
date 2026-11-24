//! Count/Compare clock and its calibration against the Hub real-time counter (design 4.5).
use hal_common::clock::{interval_ticks, next_compare, stall_scale, TIME_INCREMENT};
use bedrock::pi;
use mmio::Backend;

/// RT ticks one calibration window waits for (2 ms at 1.25 MHz), and the number of windows.
pub const CAL_RT_TICKS: u64 = 2500;
pub const CAL_SAMPLES: u32 = 8;
const RT_MASK: u64 = (1 << 52) - 1;
/// RT reads one calibration sample may spend before the counter is called dead.
const CAL_POLLS: u32 = if cfg!(test) { 100_000 } else { 10_000_000 };

pub fn rt_count<B: Backend>(b: &mut B) -> u64 {
    bedrock::bedrock64(b, bedrock::PI + pi::RT_COUNT) & RT_MASK
}

/// Count ticks per second from a Count delta and a delta of twice the RT time (the sum of the
/// two RT reads that bracket each Count read).
pub fn count_rate(count_delta: u64, rt_sum_delta: u64) -> u32 {
    (count_delta * 2 * pi::RT_HZ / rt_sum_delta) as u32
}

/// A Count read bracketed by two RT reads: its time is their midpoint, so the latency of the
/// device loads cancels instead of lengthening one end of the window. Returns the Count value,
/// the sum of the two RT values (twice the midpoint) and the width of the bracket in RT ticks:
/// the midpoint is wrong by at most half of it, so a sample taken while the host stalled in
/// the middle shows up as wide.
fn sample<B: Backend>(b: &mut B) -> (u32, u64, u64) {
    let before = rt_count(b);
    let count = b.count();
    let after = rt_count(b);
    (count, before + after, after.wrapping_sub(before) & RT_MASK)
}

/// Measures the Count rate against the RT counter (1.25 MHz): eight windows of 2500 RT ticks
/// (2 ms), each a bracketed Count sample at both ends. The window whose two brackets are
/// narrowest wins: a window disturbed by the host (QEMU descheduled between an RT read and the
/// Count read, which on a loaded machine moved the plain mean by 7 percent) has wide brackets
/// and loses. Returns 0 if the RT counter does not run. A first version zeroed Count and read
/// RT once at each end; that put the device-load latency on one end only and read 2.7 percent
/// high on a 90 MHz Count.
pub fn measure_count_rate<B: Backend>(b: &mut B) -> u32 {
    let mut best: Option<(u64, u32)> = None;
    for _ in 0..CAL_SAMPLES {
        let (c0, r0, w0) = sample(b);
        let start = r0 / 2;
        let mut polls = 0;
        while rt_count(b).wrapping_sub(start) & RT_MASK < CAL_RT_TICKS {
            polls += 1;
            if polls > CAL_POLLS {
                return 0;
            }
        }
        let (c1, r1, w1) = sample(b);
        let width = w0 + w1;
        let rate = count_rate(c1.wrapping_sub(c0) as u64, r1.wrapping_sub(r0));
        if best.map_or(true, |(bw, _)| width < bw) {
            best = Some((width, rate));
        }
    }
    best.map_or(0, |(_, rate)| rate)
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
    use mips_cpu::Cp0;
    use mmio::rec::{Op, Recorder};

    #[test]
    fn the_rate_is_measured_against_the_rt_counter() {
        for hz in [90_000_000u64, 97_500_000, 100_000_000, 150_000_000] {
            let mut r = bedrock::recorder_with_clock(hz);
            let rate = measure_count_rate(&mut r) as i64;
            assert!((rate - hz as i64).abs() * 1000 < hz as i64, "within 0.1 percent: {hz} {rate}");
        }
    }

    #[test]
    fn device_load_latency_does_not_bias_the_rate() {
        // loads of 0.25 to 5 us against a 2 ms window
        for step in [250, 1_000, 5_000] {
            let mut r = bedrock::recorder_with_clock(90_000_000);
            r.step_ns = step;
            let rate = measure_count_rate(&mut r) as i64;
            assert!((rate - 90_000_000).abs() * 1000 < 90_000_000, "step {step}: {rate}");
        }
    }

    #[test]
    fn a_window_the_host_disturbed_is_not_used() {
        // a 200 us stall between an RT read and the Count read after it, in the end sample of
        // windows 0, 3 and 5 (Count reads 1, 7 and 11): those windows read several percent off
        let mut r = bedrock::recorder_with_clock(90_000_000);
        r.hiccups = [1u64, 7, 11].iter().map(|&n| (n, 200_000)).collect();
        let rate = measure_count_rate(&mut r) as i64;
        assert!((rate - 90_000_000).abs() * 100 < 90_000_000, "within 1 percent: {rate}");
        // and the same stalls would have moved a plain mean of the windows by more than that
        let mut r = bedrock::recorder_with_clock(90_000_000);
        r.hiccups = [1u64, 7, 11].iter().map(|&n| (n, 200_000)).collect();
        let mut total = (0u64, 0u64);
        for _ in 0..CAL_SAMPLES {
            let (c0, r0, _) = sample(&mut r);
            while rt_count(&mut r) - r0 / 2 < CAL_RT_TICKS {}
            let (c1, r1, _) = sample(&mut r);
            total.0 += c1.wrapping_sub(c0) as u64;
            total.1 += r1 - r0;
        }
        let mean = count_rate(total.0, total.1) as i64;
        assert!((mean - 90_000_000).abs() * 100 > 90_000_000, "the mean is off by over 1 percent: {mean}");
    }

    #[test]
    fn calibration_gives_up_when_the_rt_counter_does_not_run() {
        let mut r = Recorder::new();
        r.regs.insert(0x0103_0100, 12345);
        assert_eq!(measure_count_rate(&mut r), 0);
    }

    #[test]
    fn calibration_reads_only_the_rt_counter_and_never_writes_count() {
        let mut r = bedrock::recorder_with_clock(100_000_000);
        calibrate(&mut r);
        assert!(!r.ops.iter().any(|o| matches!(o, Op::SetCount(_))));
        // every RT read is a doubleword at PI + 0x30100
        assert!(r.io_reads().iter().all(|&(pa, bytes)| pa == 0x0103_0100 && bytes == 8));
    }

    #[test]
    fn calibration_gives_the_stall_scale_and_the_ten_millisecond_interval() {
        let mut r = bedrock::recorder_with_clock(100_000_000);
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
        let mut r = bedrock::recorder_with_clock(100_000_000);
        stall(&mut r, 100, 5);
        assert!(r.count() >= 500);
    }
}
