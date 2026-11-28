//! The one-shot timeout: armed in seconds against the relative-time clock, raised as signal 14
//! from the console wait loop's poll.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::rt::Global;

/// The signal a timeout raises.
const SIGNAL_TIMEOUT: i32 = 14;

/// The clock reading at which the armed timeout expires.
static DEADLINE: Global<u32> = Global::new(0);
/// The seconds the timeout was armed for; 0 when none is armed.
static ARMED_SECONDS: Global<u32> = Global::new(0);

pub fn timeout_clear() {
    *ARMED_SECONDS.get() = 0;
}

/// Seconds the previous timeout had left (at least 1) when one was armed, else 0.
pub const fn previous_remaining(armed: bool, deadline: u32, now: u32) -> u32 {
    if !armed {
        return 0;
    }
    let left = deadline.wrapping_sub(now) as i32;
    if left > 1 { left as u32 } else { 1 }
}

/// Whether a timeout armed for `deadline` has expired at `now` (unsigned compare).
pub const fn expired(deadline: u32, now: u32) -> bool {
    now >= deadline
}

/// Arm a timeout of `seconds`; returns what was left of the previous one.
#[cfg(target_arch = "mips")]
pub fn timeout_arm(seconds: u32) -> u32 {
    let now = crate::cpu_clock::GetRelativeTime();
    let left = previous_remaining(*ARMED_SECONDS.get() != 0, *DEADLINE.get(), now);
    *DEADLINE.get() = now.wrapping_add(seconds);
    *ARMED_SECONDS.get() = seconds;
    left
}

/// Raise signal 14 once the armed time has passed.
#[cfg(target_arch = "mips")]
pub fn timeout_check() {
    if *ARMED_SECONDS.get() == 0 {
        return;
    }
    if expired(*DEADLINE.get(), crate::cpu_clock::GetRelativeTime()) {
        *ARMED_SECONDS.get() = 0;
        crate::signals::signal_raise(SIGNAL_TIMEOUT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_is_at_least_one_and_zero_when_unarmed() {
        assert_eq!(previous_remaining(false, 100, 5), 0);
        assert_eq!(previous_remaining(true, 100, 5), 95);
        assert_eq!(previous_remaining(true, 100, 100), 1);
        assert_eq!(previous_remaining(true, 100, 200), 1);
        assert_eq!(previous_remaining(true, 7, 5), 2);
    }

    #[test]
    fn expiry_is_unsigned_at_or_after_the_deadline() {
        assert!(!expired(10, 9));
        assert!(expired(10, 10));
        assert!(expired(10, 11));
        assert!(!expired(0xffff_ff00, 5));
    }
}
