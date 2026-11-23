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

/// The system clock: Compare always holds the Count of the next tick.
pub struct Clock {
    interval: u32,
    compare: u32,
}

impl Clock {
    pub const fn new() -> Clock {
        Clock { interval: 0, compare: 0 }
    }

    /// Starts the clock: the first interrupt is one interval from now.
    pub fn arm<H: Hw>(&mut self, h: &mut H, count_hz: u32) {
        self.interval = interval_ticks(count_hz, TIME_INCREMENT);
        self.compare = h.count().wrapping_add(self.interval);
        h.set_compare(self.compare);
    }

    /// One IP7 interrupt: writing Compare clears it and schedules the next. Returns Count as read.
    pub fn tick<H: Hw>(&mut self, h: &mut H) -> u32 {
        let now = h.count();
        self.compare = next_compare(self.compare, self.interval, now);
        h.set_compare(self.compare);
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ip22hw::rec::{Op, Recorder};

    #[test]
    fn the_clock_ticks_every_10_ms_of_count() {
        let mut r = Recorder::new();
        r.count = 1000;
        let mut c = Clock::new();
        c.arm(&mut r, 75_000_000);
        assert_eq!(r.ops, [Op::SetCompare(1000 + 750_000)]);
        r.count = 1000 + 750_000 + 40;
        assert_eq!(c.tick(&mut r), 751_040);
        assert_eq!(r.ops[1], Op::SetCompare(1000 + 2 * 750_000), "the schedule does not drift with the late entry");
    }

    #[test]
    fn a_tick_missed_by_more_than_an_interval_restarts_from_now() {
        let mut r = Recorder::new();
        let mut c = Clock::new();
        c.arm(&mut r, 75_000_000);
        r.count = 5_000_000;
        c.tick(&mut r);
        assert_eq!(r.ops[1], Op::SetCompare(5_750_000));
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
