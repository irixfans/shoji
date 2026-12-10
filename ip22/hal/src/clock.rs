//! Count/Compare clock helpers (design 4.3). The arithmetic is shared in `hal_common::clock`;
//! the calibration against the 8254 and the MC counter is `ip22hw::timer`.
use hal_common::clock::{interval_ticks, next_compare, TIME_INCREMENT};
use ip22hw::hw::Hw;

/// Busy-waits on Count for `us` microseconds at `scale` Count ticks per microsecond.
pub fn stall<H: Hw>(h: &mut H, scale: u32, us: u32) {
    let ticks = (scale as u64 * us as u64).min(u32::MAX as u64) as u32;
    let t0 = h.count();
    while h.count().wrapping_sub(t0) < ticks {}
}

/// Compare is parked a full Count wrap away: writing it clears the match left by the kernel
/// zeroing both registers. Phase 1 arms the clock.
pub fn park_compare<H: Hw>(h: &mut H) {
    let now = h.count();
    h.set_compare(now.wrapping_sub(1));
}

/// Profile intervals are in 100 ns units. The floor keeps the handler from taking the CPU (100 us is 7,500 Count ticks
/// at 75 MHz). A start before any set runs at 1 ms.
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

/// What one IP7 interrupt was for, and Count as read for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Due {
    pub clock: bool,
    pub profile: bool,
    pub count: u32,
}

/// The system clock and, when started, the profile interrupt, both on Compare: it is always set to whichever
/// deadline comes first.
pub struct Clock {
    interval: u32,
    compare: u32,
    /// Ticks between profile interrupts, 0 while profiling is off, and the next one's Count.
    profile: u32,
    profile_at: u32,
}

impl Clock {
    pub const fn new() -> Clock {
        Clock { interval: 0, compare: 0, profile: 0, profile_at: 0 }
    }

    /// Starts the clock: the first interrupt is one interval from now.
    pub fn arm<H: Hw>(&mut self, h: &mut H, count_hz: u32) {
        self.interval = interval_ticks(count_hz, TIME_INCREMENT);
        self.compare = h.count().wrapping_add(self.interval);
        h.set_compare(self.compare);
    }

    /// Writes Compare for the first deadline. A deadline Count has passed, or passes during the write, would not fire until Count
    /// wraps, so one within `COMPARE_MARGIN` of Count (or already behind it) is written as Count plus the margin, and the write is
    /// repeated if Count got past it meanwhile.
    fn program<H: Hw>(&self, h: &mut H, mut count: u32) {
        let ahead = |at: u32, count: u32| at.wrapping_sub(count) as i32;
        loop {
            let (a, c) = (ahead(self.compare, count), ahead(self.profile_at, count));
            let first = if self.profile == 0 || a <= c { self.compare } else { self.profile_at };
            let at = if ahead(first, count) > COMPARE_MARGIN as i32 { first } else { count.wrapping_add(COMPARE_MARGIN) };
            h.set_compare(at);
            count = h.count();
            if ahead(at, count) > 0 {
                return;
            }
        }
    }

    /// One IP7 interrupt: writing Compare clears it. A deadline that has come is moved on.
    pub fn tick<H: Hw>(&mut self, h: &mut H) -> Due {
        let count = h.count();
        let due = |at: u32| count.wrapping_sub(at) as i32 >= 0;
        let d = Due { clock: due(self.compare), profile: self.profile != 0 && due(self.profile_at), count };
        if d.clock {
            self.compare = next_compare(self.compare, self.interval, count);
        }
        if d.profile {
            self.profile_at = next_compare(self.profile_at, self.profile, count);
        }
        self.program(h, count);
        d
    }

    /// Does nothing before `arm`: there is no clock deadline to share Compare with.
    pub fn start_profile<H: Hw>(&mut self, h: &mut H, ticks: u32) {
        if self.interval == 0 {
            return;
        }
        let count = h.count();
        self.profile = ticks;
        self.profile_at = count.wrapping_add(ticks);
        self.program(h, count);
    }

    pub fn stop_profile<H: Hw>(&mut self, h: &mut H) {
        if self.interval == 0 {
            return;
        }
        self.profile = 0;
        let count = h.count();
        self.program(h, count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ip22hw::rec::{Op, Recorder};

    fn armed(r: &mut Recorder, at: u32) -> Clock {
        r.count = at;
        let mut c = Clock::new();
        c.arm(r, 50_000);
        c
    }

    #[test]
    fn the_clock_arms_one_interval_ahead_and_rearms_each_tick() {
        let mut r = Recorder::new();
        r.count = 1000;
        let mut c = Clock::new();
        c.arm(&mut r, 75_000_000);
        assert_eq!(r.ops, [Op::SetCompare(1000 + 750_000)]);
        r.count = 1000 + 750_000 + 40;
        let d = c.tick(&mut r);
        assert_eq!((d.clock, d.count), (true, 751_040), "Count as read, for the performance counter");
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1000 + 2 * 750_000)), "the schedule does not drift with the late entry");
    }

    #[test]
    fn a_tick_missed_by_more_than_an_interval_restarts_from_now() {
        let mut r = Recorder::new();
        let mut c = Clock::new();
        c.arm(&mut r, 75_000_000);
        r.count = 5_000_000;
        c.tick(&mut r);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(5_750_000)));
    }

    #[test]
    fn a_profile_interval_is_counted_in_ticks_and_held_between_the_floor_and_what_compare_reaches() {
        assert_eq!(profile_ticks(75_000_000, PROFILE_DEFAULT), 75_000);
        assert_eq!(profile_ticks(75_000_000, 1), 7_500, "100 us is the floor");
        assert_eq!(profile_ticks(75_000_000, u32::MAX), i32::MAX as u32);
        assert_eq!(profile_ticks(0, PROFILE_DEFAULT), 0);
    }

    #[test]
    fn the_interval_reported_back_is_the_one_the_ticks_make() {
        assert_eq!(profile_interval(75_000_000, profile_ticks(75_000_000, 5_000)), 5_000);
        assert_eq!(profile_interval(75_000_000, profile_ticks(75_000_000, 1)), 1_000, "the floor, in 100 ns units");
        assert_eq!(profile_interval(0, 5), 0);
    }

    #[test]
    fn profiling_takes_compare_when_its_deadline_is_first_and_gives_it_back() {
        let mut r = Recorder::new();
        let mut c = armed(&mut r, 1000);
        c.start_profile(&mut r, 100);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1100)));
        r.count = 1100;
        let d = c.tick(&mut r);
        assert_eq!((d.clock, d.profile), (false, true));
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1200)));
        c.stop_profile(&mut r);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1000 + c.interval)), "the clock's deadline did not move");
    }

    #[test]
    fn a_clock_deadline_that_comes_with_a_profile_one_serves_both() {
        let mut r = Recorder::new();
        let mut c = armed(&mut r, 1000);
        let clock_at = 1000 + c.interval;
        c.start_profile(&mut r, c.interval / 2);
        r.count = clock_at - c.interval / 2;
        let d = c.tick(&mut r);
        assert_eq!((d.clock, d.profile), (false, true));
        r.count = clock_at;
        let d = c.tick(&mut r);
        assert_eq!((d.clock, d.profile), (true, true));
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(clock_at + c.interval / 2)), "the profile's next deadline is before the clock's");
    }

    #[test]
    fn a_stopped_profile_does_not_report_and_a_tick_it_left_behind_only_rearms() {
        let mut r = Recorder::new();
        let mut c = armed(&mut r, 1000);
        c.start_profile(&mut r, 100);
        c.stop_profile(&mut r);
        r.count = 1100;
        let d = c.tick(&mut r);
        assert_eq!((d.clock, d.profile), (false, false));
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1000 + c.interval)));
    }

    #[test]
    fn profile_deadlines_wrap_with_count_and_skip_ahead_when_the_system_stalled() {
        let mut r = Recorder::new();
        let mut c = armed(&mut r, u32::MAX - 50);
        c.start_profile(&mut r, 100);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(49)));
        r.count = 60;
        assert!(c.tick(&mut r).profile);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(149)));
        r.count = 5000;
        assert!(c.tick(&mut r).profile);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(5100)), "one interrupt, not a burst");
    }

    #[test]
    fn stopping_a_profile_with_the_clocks_deadline_already_past_does_not_write_a_past_compare() {
        // a Compare that Count has passed does not fire until Count wraps
        let mut r = Recorder::new();
        let mut c = armed(&mut r, 1000);
        r.count = 1000 + c.interval + 100;
        c.stop_profile(&mut r);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1000 + c.interval + 100 + COMPARE_MARGIN)));
    }

    #[test]
    fn a_deadline_a_few_ticks_ahead_is_pushed_out_to_a_margin() {
        let mut r = Recorder::new();
        let mut c = armed(&mut r, 1000);
        r.count = 1000 + c.interval - 2;
        c.stop_profile(&mut r);
        assert_eq!(r.ops.last(), Some(&Op::SetCompare(1000 + c.interval - 2 + COMPARE_MARGIN)));
    }

    #[test]
    fn a_compare_that_count_passed_during_the_write_is_written_again() {
        let mut r = Recorder::new();
        let mut c = armed(&mut r, 1000);
        r.ops.clear();
        let d = 1000 + c.interval;
        // Count reads d-30 first, and 80 ticks later once the first write is done
        r.queue_count(d - 30);
        r.queue_count(d + 50);
        c.stop_profile(&mut r);
        assert_eq!(r.ops, [Op::SetCompare(d - 30 + COMPARE_MARGIN), Op::SetCompare(d + 50 + COMPARE_MARGIN)]);
    }

    #[test]
    fn a_profile_started_before_the_clock_is_armed_is_ignored() {
        let mut r = Recorder::new();
        let mut c = Clock::new();
        c.start_profile(&mut r, 100);
        c.stop_profile(&mut r);
        assert!(r.ops.is_empty(), "no Compare write against a clock deadline that does not exist yet");
    }

    #[test]
    fn a_stall_waits_for_its_ticks_even_across_a_count_wrap() {
        let mut r = Recorder::new();
        r.count = 0xffff_ff00;
        r.count_step = 100;
        stall(&mut r, 100, 10);
        // 1000 ticks at 100 per read: one read starts it, ten more finish it
        assert_eq!(r.count, 0xffff_ff00u32.wrapping_add(100 * 11));
    }

    #[test]
    fn a_zero_stall_returns_after_one_read() {
        let mut r = Recorder::new();
        r.count_step = 1;
        stall(&mut r, 100, 0);
        assert_eq!(r.count, 2);
    }

    #[test]
    fn compare_is_set_just_behind_count_to_clear_the_stale_match() {
        let mut r = Recorder::new();
        r.count = 1000;
        park_compare(&mut r);
        assert_eq!(r.ops, [Op::SetCompare(999)]);
        let mut r = Recorder::new();
        park_compare(&mut r);
        assert_eq!(r.ops, [Op::SetCompare(u32::MAX)]);
    }
}
