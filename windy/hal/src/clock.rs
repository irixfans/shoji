//! Count/Compare clock helpers (design 4.3). The arithmetic is shared in `hal_common::clock`;
//! the calibration against the 8254 and the MC counter is `ip22hw::timer`.
use ip22hw::hw::Hw;

/// Busy-waits on Count for `us` microseconds at `scale` Count ticks per microsecond.
pub fn stall<H: Hw>(h: &mut H, scale: u32, us: u32) {
    let ticks = (scale as u64 * us as u64).min(u32::MAX as u64) as u32;
    let t0 = h.count();
    while h.count().wrapping_sub(t0) < ticks {}
}

/// Compare is parked a full Count wrap away: writing it clears the match left by the kernel
/// zeroing both registers, and the clock interrupt is not connected until milestone 4.
pub fn park_compare<H: Hw>(h: &mut H) {
    let now = h.count();
    h.set_compare(now.wrapping_sub(1));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ip22hw::rec::{Op, Recorder};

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
