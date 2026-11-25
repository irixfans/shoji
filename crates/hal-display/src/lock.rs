//! A lock for the console that is safe at any IRQL and in a bug check: it waits a bounded time, then takes over.
use core::sync::atomic::{AtomicU32, Ordering};

/// Spins to wait for the holder: well over the longest redraw (a scroll on a head that cannot copy rows).
pub const SPINS: u32 = 1 << 26;

pub struct Lock(AtomicU32);

/// Held until dropped. `took_over` says the wait ran out, so the holder was frozen or is this processor's interrupted code.
pub struct Guard<'a> {
    lock: &'a Lock,
    pub took_over: bool,
}

impl Lock {
    pub const fn new() -> Lock {
        Lock(AtomicU32::new(0))
    }

    /// Takes the lock, waiting up to `spins` tries for the holder to leave, and then takes it anyway: a bug check may
    /// find the other processor stopped with it held.
    pub fn enter(&self, spins: u32) -> Guard<'_> {
        for _ in 0..spins {
            if self.0.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed).is_ok() {
                return Guard { lock: self, took_over: false };
            }
            core::hint::spin_loop();
        }
        self.0.store(1, Ordering::Relaxed);
        Guard { lock: self, took_over: true }
    }
}

impl Default for Lock {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.lock.0.store(0, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_lock_is_taken_and_released_on_drop() {
        let l = Lock::new();
        let g = l.enter(1);
        assert!(!g.took_over);
        drop(g);
        assert!(!l.enter(1).took_over);
    }

    #[test]
    fn a_lock_whose_holder_never_leaves_is_taken_over_after_the_wait() {
        let l = Lock::new();
        let held = l.enter(1);
        let g = l.enter(100);
        assert!(g.took_over);
        drop(g);
        // the takeover released it; the frozen holder's guard is leaked in the real case
        core::mem::forget(held);
        assert!(!l.enter(1).took_over);
    }

    #[test]
    fn a_holder_that_leaves_in_time_is_waited_for() {
        let l = Lock::new();
        let g = l.enter(1);
        let waited = std::thread::scope(|s| {
            let t = s.spawn(|| l.enter(u32::MAX).took_over);
            std::thread::sleep(std::time::Duration::from_millis(20));
            drop(g);
            t.join().unwrap()
        });
        assert!(!waited);
    }
}
