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

/// Profile intervals are in 100 ns units. The floor (100 us) keeps the handler from taking the CPU; a
/// start before any set runs at 1 ms.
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

/// The system clock and, when started, the profile interrupt, both on Compare, which always holds
/// whichever deadline comes first.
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

    /// Writes Compare for the first deadline. One Count has passed, or passes during the write, would wait
    /// for a Count wrap, so a deadline within `COMPARE_MARGIN` of Count is written as Count plus the margin.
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

    /// The IP7 interrupt (writing Compare clears it): says which deadlines came and moves them on.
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
        // Count passed the clock's deadline while interrupts were off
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
        let mut r = Recorder::new();
        r.count_hz = 100_000_000;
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
    fn stall_waits_the_requested_ticks() {
        let mut r = Recorder::new();
        r.count_hz = 100_000_000;
        stall(&mut r, 100, 5); // 500 ticks
        assert!(r.count() >= 500);
    }
}
