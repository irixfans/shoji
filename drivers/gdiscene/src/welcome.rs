//! The first-logon Welcome box, which opens at a time the Run value does not control. If it opens after the scene it
//! covers part of the scene area and the screen hash changes, so the program closes it before drawing.

/// How long the program waits for the box to open before drawing without it.
pub const WELCOME_WAIT_MS: u32 = 60_000;
/// Poll interval, and the time given the box to go after each close request.
const STEP_MS: u32 = 500;
/// How long a box that ignores close requests is retried before the program draws anyway.
const CLOSE_MS: u32 = 10_000;

/// The shell as the program sees it.
pub trait Shell {
    fn welcome_up(&mut self) -> bool;
    fn close_welcome(&mut self);
    fn sleep(&mut self, ms: u32);
}

/// Waits up to `wait_ms` for the Welcome box, asks it to close until it is gone (at most `CLOSE_MS`), and says whether it was seen.
pub fn dismiss_welcome<S: Shell>(shell: &mut S, wait_ms: u32) -> bool {
    let mut waited = 0;
    while !shell.welcome_up() {
        if waited >= wait_ms {
            return false;
        }
        shell.sleep(STEP_MS);
        waited += STEP_MS;
    }
    let mut closing = 0;
    while shell.welcome_up() && closing < CLOSE_MS {
        shell.close_welcome();
        shell.sleep(STEP_MS);
        closing += STEP_MS;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shell whose box opens after `opens_at` ms and closes after it has been asked `needs` times.
    struct Fake {
        now: u32,
        opens_at: Option<u32>,
        needs: u32,
        asked: u32,
    }

    impl Shell for Fake {
        fn welcome_up(&mut self) -> bool {
            matches!(self.opens_at, Some(t) if self.now >= t) && self.asked < self.needs
        }
        fn close_welcome(&mut self) {
            self.asked += 1;
        }
        fn sleep(&mut self, ms: u32) {
            self.now += ms;
        }
    }

    fn fake(opens_at: Option<u32>, needs: u32) -> Fake {
        Fake { now: 0, opens_at, needs, asked: 0 }
    }

    #[test]
    fn a_box_that_never_opens_costs_the_whole_wait_and_is_not_reported() {
        let mut s = fake(None, 1);
        assert!(!dismiss_welcome(&mut s, 5_000));
        assert_eq!(s.now, 5_000);
        assert_eq!(s.asked, 0);
    }

    #[test]
    fn a_box_already_open_is_closed_at_once() {
        let mut s = fake(Some(0), 1);
        assert!(dismiss_welcome(&mut s, 60_000));
        assert_eq!(s.asked, 1);
        assert_eq!(s.now, STEP_MS);
    }

    #[test]
    fn a_box_that_opens_late_is_waited_for_and_closed() {
        let mut s = fake(Some(20_000), 1);
        assert!(dismiss_welcome(&mut s, 60_000));
        assert_eq!(s.asked, 1);
        assert!(s.now >= 20_000 && s.now < 22_000);
    }

    #[test]
    fn a_box_that_opens_after_the_wait_is_left_alone() {
        let mut s = fake(Some(30_000), 1);
        assert!(!dismiss_welcome(&mut s, 10_000));
        assert_eq!(s.asked, 0);
    }

    #[test]
    fn a_box_that_ignores_the_first_requests_is_asked_again() {
        let mut s = fake(Some(0), 3);
        assert!(dismiss_welcome(&mut s, 60_000));
        assert_eq!(s.asked, 3);
    }

    #[test]
    fn a_box_that_never_closes_is_given_up_on() {
        let mut s = fake(Some(0), u32::MAX);
        assert!(dismiss_welcome(&mut s, 60_000));
        assert_eq!(s.now, CLOSE_MS);
    }
}
