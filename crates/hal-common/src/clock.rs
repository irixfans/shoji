//! Count/Compare clock arithmetic every R4000-family HAL shares: the kernel gives the clock to
//! the HAL, a board only supplies the reference it calibrates Count against.

/// System time increment in 100 ns units, and the clock interval in Count ticks it implies.
pub const TIME_INCREMENT: u32 = 100_000;

/// `PCR.StallScaleFactor`: Count ticks per microsecond, rounded up so a stall is never short.
pub fn stall_scale(rate: u32) -> u32 {
    rate.div_ceil(1_000_000)
}

pub fn interval_ticks(rate: u32, increment_100ns: u32) -> u32 {
    (rate as u64 * increment_100ns as u64 / 10_000_000) as u32
}

/// Next Compare value after an interrupt: one interval on, or a fresh interval from now if
/// Count has already passed it (the system was stalled longer than a tick).
pub fn next_compare(compare: u32, interval: u32, count_now: u32) -> u32 {
    let next = compare.wrapping_add(interval);
    if (count_now.wrapping_sub(next) as i32) >= 0 {
        count_now.wrapping_add(interval)
    } else {
        next
    }
}

/// The 64-bit performance counter: wraps of Count accumulated at each read or tick.
#[derive(Default)]
pub struct PerfCounter {
    total: u64,
    last: u32,
}

impl PerfCounter {
    pub const fn new() -> Self {
        PerfCounter { total: 0, last: 0 }
    }

    /// Folds in the ticks since the last call. It must be called at least once per Count wrap
    /// (about 43 s at 100 MHz); the clock interrupt does.
    pub fn update(&mut self, count_now: u32) -> u64 {
        self.total += count_now.wrapping_sub(self.last) as u64;
        self.last = count_now;
        self.total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stall_scale_rounds_up() {
        assert_eq!(stall_scale(100_250_000), 101);
        assert_eq!(stall_scale(100_000_000), 100);
    }

    #[test]
    fn the_clock_interval_is_ten_milliseconds() {
        assert_eq!(interval_ticks(100_000_000, TIME_INCREMENT), 1_000_000);
    }

    #[test]
    fn compare_advances_by_an_interval() {
        assert_eq!(next_compare(1000, 500, 1200), 1500);
    }

    #[test]
    fn compare_rearms_from_now_when_the_tick_was_missed() {
        assert_eq!(next_compare(1000, 500, 1800), 2300);
        // across a Count wrap
        assert_eq!(next_compare(u32::MAX - 100, 500, 50), 399);
        assert_eq!(next_compare(u32::MAX - 100, 500, 900), 1400);
    }

    #[test]
    fn the_performance_counter_accumulates_across_wraps() {
        let mut p = PerfCounter::default();
        assert_eq!(p.update(0xf000_0000), 0xf000_0000);
        assert_eq!(p.update(0x1000_0000), 0x1_1000_0000);
        assert_eq!(p.update(0x1000_0010), 0x1_1000_0010);
    }
}
