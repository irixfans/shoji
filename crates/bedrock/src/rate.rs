//! The CPU's Count rate measured against the Bedrock's 1.25 MHz real-time counter (IP35 design, section 4.5), shared by the HAL and the
//! firmware stage.
use crate::{bedrock64, pi, PI};
use mmio::Backend;

/// RT ticks one calibration window waits for (2 ms at 1.25 MHz), and the number of windows.
pub const CAL_RT_TICKS: u64 = 2500;
pub const CAL_SAMPLES: u32 = 8;
pub const RT_MASK: u64 = (1 << 52) - 1;
/// RT reads one calibration sample may spend before the counter is called dead.
const CAL_POLLS: u32 = if cfg!(any(test, feature = "rec")) { 100_000 } else { 10_000_000 };

/// What a calibration reads: the Bedrock's RT counter and the CPU's Count. Every `Backend` is one; the firmware stage, which has no
/// backend, implements it for its own accessors.
pub trait Clocks {
    fn rt_ticks(&mut self) -> u64;
    fn count_ticks(&mut self) -> u32;
}

impl<B: Backend> Clocks for B {
    fn rt_ticks(&mut self) -> u64 {
        bedrock64(self, PI + pi::RT_COUNT) & RT_MASK
    }
    fn count_ticks(&mut self) -> u32 {
        self.count()
    }
}

pub fn rt_count<C: Clocks>(b: &mut C) -> u64 {
    b.rt_ticks()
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
pub fn sample<C: Clocks>(b: &mut C) -> (u32, u64, u64) {
    let before = rt_count(b);
    let count = b.count_ticks();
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
pub fn measure_count_rate<C: Clocks>(b: &mut C) -> u32 {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A clock pair that is not a `Backend`, as the firmware stage's is: each read advances time by `step_ns`, Count runs at `hz`.
    struct Fake {
        now_ns: u64,
        step_ns: u64,
        hz: u64,
        rt_runs: bool,
    }

    impl Clocks for Fake {
        fn rt_ticks(&mut self) -> u64 {
            self.now_ns += self.step_ns;
            if self.rt_runs { self.now_ns * pi::RT_HZ / 1_000_000_000 } else { 7 }
        }
        fn count_ticks(&mut self) -> u32 {
            self.now_ns += self.step_ns;
            (self.now_ns * self.hz / 1_000_000_000) as u32
        }
    }

    #[test]
    fn a_clock_pair_that_is_not_a_backend_is_measured_the_same_way() {
        for hz in [90_000_000u64, 250_000_000] {
            let mut c = Fake { now_ns: 0, step_ns: 400, hz, rt_runs: true };
            let rate = measure_count_rate(&mut c) as i64;
            assert!((rate - hz as i64).abs() * 1000 < hz as i64, "within 0.1 percent: {hz} {rate}");
        }
    }

    #[test]
    fn a_stopped_rt_counter_measures_nothing() {
        let mut c = Fake { now_ns: 0, step_ns: 400, hz: 90_000_000, rt_runs: false };
        assert_eq!(measure_count_rate(&mut c), 0);
    }
}
