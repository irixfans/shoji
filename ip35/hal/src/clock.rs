//! Count/Compare clock and its calibration against the Hub real-time counter (design 4.5).
use hal_common::clock::{interval_ticks, next_compare, stall_scale, TIME_INCREMENT};
use crate::irq::MAX_CPUS;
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

/// Profile intervals are in 100 ns units. The floor keeps the handler from taking the CPU (100 us is 10,000
/// Count ticks at 100 MHz). A start before any set runs at 1 ms.
pub const PROFILE_MIN: u32 = 1_000;
pub const PROFILE_DEFAULT: u32 = 10_000;
/// Compare must be this many Count ticks ahead of Count when it is written.
pub const COMPARE_MARGIN: u32 = 64;
/// Compare is compared as a signed distance, so a deadline may be at most this many Count ticks away.
const PROFILE_MAX_TICKS: u32 = i32::MAX as u32;

/// Count ticks for a profile interval, held between the floor and what Compare can reach; 0 when the rate is unknown.
pub fn profile_ticks(rate: u32, interval: u32) -> u32 {
    let ticks = |i: u32| (rate as u64 * i as u64 / 10_000_000).min(PROFILE_MAX_TICKS as u64) as u32;
    ticks(interval).max(ticks(PROFILE_MIN))
}

/// The interval in 100 ns units that `ticks` Count ticks make: what `HalSetProfileInterval` reports back.
pub fn profile_interval(rate: u32, ticks: u32) -> u32 {
    if rate == 0 {
        return 0;
    }
    (ticks as u64 * 10_000_000 / rate as u64).min(u32::MAX as u64) as u32
}

/// What one IP7 interrupt was for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Due {
    pub clock: bool,
    pub profile: bool,
}

/// The system clock and, when started, the profile interrupt, both on Compare: it is always set to whichever
/// deadline comes first.
#[derive(Clone, Copy)]
pub struct Clock {
    pub interval: u32,
    pub compare: u32,
    /// Ticks between profile interrupts, 0 while profiling is off, and the next one's Count.
    profile: u32,
    profile_at: u32,
}

impl Clock {
    pub const fn new(interval: u32) -> Clock {
        Clock { interval, compare: 0, profile: 0, profile_at: 0 }
    }

    pub fn arm<B: Backend>(b: &mut B, interval: u32) -> Clock {
        let compare = b.count().wrapping_add(interval);
        b.set_compare(compare);
        Clock { compare, ..Clock::new(interval) }
    }

    /// Writes Compare for the first deadline. A deadline Count has passed, or passes during the write, would not fire until Count
    /// wraps, so one within `COMPARE_MARGIN` of Count (or already behind it) is written as Count plus the margin, and the write is
    /// repeated if Count got past it meanwhile.
    fn program<B: Backend>(&self, b: &mut B, mut count: u32) {
        let ahead = |at: u32, count: u32| at.wrapping_sub(count) as i32;
        loop {
            let (a, c) = (ahead(self.compare, count), ahead(self.profile_at, count));
            let first = if self.profile == 0 || a <= c { self.compare } else { self.profile_at };
            let at = if ahead(first, count) > COMPARE_MARGIN as i32 { first } else { count.wrapping_add(COMPARE_MARGIN) };
            b.set_compare(at);
            count = b.count();
            if ahead(at, count) > 0 {
                return;
            }
        }
    }

    /// The IP7 interrupt: writing Compare clears the request. A deadline that has come is moved on.
    pub fn tick<B: Backend>(&mut self, b: &mut B) -> Due {
        let count = b.count();
        let due = |at: u32| count.wrapping_sub(at) as i32 >= 0;
        let d = Due { clock: due(self.compare), profile: self.profile != 0 && due(self.profile_at) };
        if d.clock {
            self.compare = next_compare(self.compare, self.interval, count);
        }
        if d.profile {
            self.profile_at = next_compare(self.profile_at, self.profile, count);
        }
        self.program(b, count);
        d
    }

    pub fn start_profile<B: Backend>(&mut self, b: &mut B, ticks: u32) {
        let count = b.count();
        self.profile = ticks;
        self.profile_at = count.wrapping_add(ticks);
        self.program(b, count);
    }

    pub fn stop_profile<B: Backend>(&mut self, b: &mut B) {
        self.profile = 0;
        let count = b.count();
        self.program(b, count);
    }
}

/// One system clock per NT processor, indexed by processor number. Count and Compare are
/// per processor, so `arm` and `tick` must run on the processor they name.
pub struct Clocks {
    clock: [Clock; MAX_CPUS],
    armed: u8,
}

impl Clocks {
    pub const fn new(interval: u32) -> Clocks {
        Clocks { clock: [Clock::new(interval); MAX_CPUS], armed: 0 }
    }

    /// Arms processor `n`'s clock one interval ahead; false, and nothing written, if it already is.
    pub fn arm<B: Backend>(&mut self, b: &mut B, n: usize) -> bool {
        if self.is_armed(n) {
            return false;
        }
        self.clock[n] = Clock::arm(b, self.clock[n].interval);
        self.armed |= 1 << n;
        true
    }

    pub fn tick<B: Backend>(&mut self, b: &mut B, n: usize) -> Due {
        self.clock[n].tick(b)
    }

    /// Processor `n`'s profile interrupt every `ticks` Count ticks; Compare is that processor's own. A processor whose
    /// clock is not armed has no deadline to share Compare with, so nothing is written.
    pub fn start_profile<B: Backend>(&mut self, b: &mut B, n: usize, ticks: u32) {
        if self.is_armed(n) {
            self.clock[n].start_profile(b, ticks);
        }
    }

    pub fn stop_profile<B: Backend>(&mut self, b: &mut B, n: usize) {
        self.clock[n].stop_profile(b);
    }

    pub fn is_armed(&self, n: usize) -> bool {
        self.armed >> n & 1 != 0
    }

    /// Bit n set once processor n takes clock interrupts, which is when it counts as started.
    pub fn armed(&self) -> u8 {
        self.armed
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
    fn a_profile_interval_is_counted_in_ticks_and_held_between_the_floor_and_what_compare_reaches() {
        assert_eq!(profile_ticks(100_000_000, PROFILE_DEFAULT), 100_000);
        assert_eq!(profile_ticks(100_000_000, 1), 10_000, "100 us is the floor");
        assert_eq!(profile_ticks(100_000_000, u32::MAX), i32::MAX as u32);
        assert_eq!(profile_ticks(0, PROFILE_DEFAULT), 0);
    }

    #[test]
    fn the_interval_reported_back_is_the_one_the_ticks_make() {
        assert_eq!(profile_interval(100_000_000, profile_ticks(100_000_000, 5_000)), 5_000);
        assert_eq!(profile_interval(97_500_000, profile_ticks(97_500_000, 1)), 1_000, "the floor, in 100 ns units");
        assert_eq!(profile_interval(100_000_000, i32::MAX as u32), 214_748_364);
        assert_eq!(profile_interval(0, 5), 0);
    }

    #[test]
    fn profiling_takes_compare_when_its_deadline_is_first_and_gives_it_back() {
        let mut r = Recorder::new();
        r.count_fixed = 1000;
        let mut c = Clock::arm(&mut r, 500);
        c.start_profile(&mut r, 100);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1100)));
        r.count_fixed = 1100;
        assert_eq!(c.tick(&mut r), Due { clock: false, profile: true });
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1200)));
        assert_eq!(c.compare, 1500, "the clock's deadline did not move");
        c.stop_profile(&mut r);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1500)));
    }

    #[test]
    fn a_clock_deadline_that_comes_with_a_profile_one_serves_both() {
        let mut r = Recorder::new();
        r.count_fixed = 1000;
        let mut c = Clock::arm(&mut r, 500);
        c.start_profile(&mut r, 250);
        r.count_fixed = 1250;
        assert_eq!(c.tick(&mut r), Due { clock: false, profile: true });
        r.count_fixed = 1500;
        assert_eq!(c.tick(&mut r), Due { clock: true, profile: true });
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1750)), "profile 1750 is before clock 2000");
        r.count_fixed = 1750;
        assert_eq!(c.tick(&mut r), Due { clock: false, profile: true });
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(2000)));
    }

    #[test]
    fn a_stopped_profile_does_not_report_and_a_tick_it_left_behind_only_rearms() {
        let mut r = Recorder::new();
        r.count_fixed = 1000;
        let mut c = Clock::arm(&mut r, 500);
        c.start_profile(&mut r, 100);
        c.stop_profile(&mut r);
        r.count_fixed = 1100;
        assert_eq!(c.tick(&mut r), Due { clock: false, profile: false });
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1500)));
    }

    #[test]
    fn profile_deadlines_wrap_with_count_and_skip_ahead_when_the_system_stalled() {
        let mut r = Recorder::new();
        r.count_fixed = u32::MAX - 50;
        let mut c = Clock::arm(&mut r, 1_000_000);
        c.start_profile(&mut r, 100);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(49)));
        r.count_fixed = 60;
        assert_eq!(c.tick(&mut r), Due { clock: false, profile: true });
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(149)));
        r.count_fixed = 5000;
        assert_eq!(c.tick(&mut r), Due { clock: false, profile: true });
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(5100)), "one interrupt, not a burst");
    }

    #[test]
    fn stopping_or_starting_a_profile_with_the_clocks_deadline_already_past_does_not_write_a_past_compare() {
        // Count passed the clock's deadline while interrupts were off: a Compare that Count has passed does not fire until Count wraps
        let mut r = Recorder::new();
        r.count_fixed = 1000;
        let mut c = Clock::arm(&mut r, 500);
        r.count_fixed = 1600;
        c.stop_profile(&mut r);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1600 + COMPARE_MARGIN)));
        c.start_profile(&mut r, 100_000);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1600 + COMPARE_MARGIN)), "the late clock deadline is still the first");
    }

    #[test]
    fn a_deadline_a_few_ticks_ahead_is_pushed_out_to_a_margin() {
        let mut r = Recorder::new();
        r.count_fixed = 1000;
        let mut c = Clock::arm(&mut r, 500);
        r.count_fixed = 1498;
        c.tick(&mut r);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1498 + COMPARE_MARGIN)), "the clock's 1500 is 2 ticks away");
    }

    #[test]
    fn a_compare_that_count_passed_during_the_write_is_written_again() {
        // 100 Count ticks go by during the first write (a host stall between the read and the write)
        let mut r = bedrock::recorder_with_clock(100_000_000);
        r.step_ns = 0;
        r.now_ns = 10_000;
        r.hiccups.push((1, 1_000));
        let mut c = Clock::new(500);
        c.compare = 1010;
        c.stop_profile(&mut r);
        let mut compares = r.ops.iter().filter_map(|o| if let Op::SetCompare(v) = o { Some(*v) } else { None });
        assert_eq!((compares.next(), compares.next(), compares.next()), (Some(1000 + COMPARE_MARGIN), Some(1100 + COMPARE_MARGIN), None));
    }

    #[test]
    fn a_calibrated_rate_gives_a_one_millisecond_default_profile() {
        let mut r = bedrock::recorder_with_clock(100_000_000);
        let cal = calibrate(&mut r);
        let ticks = profile_ticks(cal.rate, PROFILE_DEFAULT);
        assert!((ticks as i64 - 100_000).abs() < 100, "1 ms of Count: {ticks}");
        assert!((profile_interval(cal.rate, ticks) as i64 - PROFILE_DEFAULT as i64).abs() < 10);
    }

    #[test]
    fn a_profile_runs_on_the_processor_that_started_it() {
        let mut r = Recorder::new();
        let mut c = Clocks::new(500);
        r.count_fixed = 1000;
        c.arm(&mut r, 0);
        r.count_fixed = 3000;
        c.arm(&mut r, 2);
        c.start_profile(&mut r, 2, 100);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(3100)));
        r.count_fixed = 1520;
        assert_eq!(c.tick(&mut r, 0), Due { clock: true, profile: false });
        r.count_fixed = 3100;
        assert_eq!(c.tick(&mut r, 2), Due { clock: false, profile: true });
        c.stop_profile(&mut r, 2);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(3500)));
        let writes = r.ops.len();
        c.start_profile(&mut r, 1, 100);
        assert_eq!(r.ops.len(), writes, "processor 1's clock is not armed");
    }

    #[test]
    fn stall_waits_the_requested_ticks() {
        let mut r = bedrock::recorder_with_clock(100_000_000);
        stall(&mut r, 100, 5);
        assert!(r.count() >= 500);
    }

    #[test]
    fn each_of_four_clocks_is_armed_once_on_its_own_count() {
        let mut r = Recorder::new();
        let mut c = Clocks::new(500);
        for (n, count) in [(0usize, 1000u32), (1, 2000), (2, 3000), (3, 4000)] {
            r.count_fixed = count;
            assert!(c.arm(&mut r, n));
            assert_eq!(r.ops.last(), Some(&Op::SetCompare(count + 500)));
        }
        let writes = r.ops.len();
        assert!((0..4).all(|n| !c.arm(&mut r, n)) && r.ops.len() == writes, "a second arm writes nothing");
        assert_eq!(c.armed(), 0b1111);
    }

    #[test]
    fn a_tick_advances_only_the_named_processors_compare() {
        let mut r = Recorder::new();
        let mut c = Clocks::new(500);
        r.count_fixed = 1000;
        c.arm(&mut r, 0);
        r.count_fixed = 3000;
        c.arm(&mut r, 2);
        r.count_fixed = 3520;
        c.tick(&mut r, 2);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(4000)));
        r.count_fixed = 1520;
        c.tick(&mut r, 0);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(2000)), "processor 0 still counts from its own 1500");
        assert_eq!((c.is_armed(1), c.is_armed(2)), (false, true));
    }
}
