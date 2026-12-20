//! The IRQL the console holds while it takes the board back from a video driver.

/// Whether `text` is the head of a bug check's screen ("STOP: ..."): the print after which no driver may run again.
pub fn is_stop_text(text: &[u8]) -> bool {
    text.windows(5).any(|w| w == b"STOP:")
}

/// The level `HalDisplayString` runs at: `high` for a takeback or a bug check's text, so a driver thread on this
/// processor cannot push into the stream the HAL writes. A bug check keeps it, since it ends the machine; any other
/// print gives the caller's level back on drop, as the driver's own thread goes on running after it.
pub struct Raised<F: FnMut(u8) -> u8> {
    swap: F,
    back: Option<u8>,
}

impl<F: FnMut(u8) -> u8> Raised<F> {
    /// `swap` sets the level and returns the old one (`KeSwapIrql`); `taking_back` is the first print after a driver
    /// acquired the board.
    pub fn new(mut swap: F, high: u8, taking_back: bool, text: &[u8]) -> Self {
        let stop = is_stop_text(text);
        let back = if taking_back || stop { Some(swap(high)).filter(|_| !stop) } else { None };
        Raised { swap, back }
    }
}

impl<F: FnMut(u8) -> u8> Drop for Raised<F> {
    fn drop(&mut self) {
        if let Some(old) = self.back {
            (self.swap)(old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    const HIGH: u8 = 8;

    fn swap(level: &Cell<u8>) -> impl FnMut(u8) -> u8 + '_ {
        move |new| level.replace(new)
    }

    #[test]
    fn a_takeback_by_an_ordinary_print_returns_at_the_callers_level() {
        for caller in [0, 1, 2, 3, 7] {
            let level = Cell::new(caller);
            {
                let _r = Raised::new(swap(&level), HIGH, true, b"bcm570x: DriverEntry\n");
                assert_eq!(level.get(), HIGH, "the takeback runs below the raise");
            }
            assert_eq!(level.get(), caller);
        }
    }

    #[test]
    fn a_bug_checks_text_stays_raised() {
        let level = Cell::new(2);
        drop(Raised::new(swap(&level), HIGH, true, b"\n*** STOP: 0x0000000A (0x00080000)"));
        assert_eq!(level.get(), HIGH);
        // a later part of the screen, or a stop after an earlier takeback, raises too
        level.set(0);
        drop(Raised::new(swap(&level), HIGH, false, b"\nSTOP: c000021a {Fatal System Error}\n"));
        assert_eq!(level.get(), HIGH);
    }

    #[test]
    fn an_ordinary_print_with_the_board_already_ours_leaves_the_level_alone() {
        let level = Cell::new(2);
        let calls = Cell::new(0);
        drop(Raised::new(
            |new| {
                calls.set(calls.get() + 1);
                level.replace(new)
            },
            HIGH,
            false,
            b"ioc4kbd: ready\n",
        ));
        assert_eq!((calls.get(), level.get()), (0, 2));
    }

    #[test]
    fn stop_text_is_found_anywhere_in_the_print() {
        assert!(is_stop_text(b"\nSTOP: c000021a {Fatal System Error}\n"));
        assert!(is_stop_text(b"*** STOP: 0x0000001E (0xC0000005)"));
        assert!(!is_stop_text(b"bcm570x: register miniport status 00000000\n"));
        assert!(!is_stop_text(b""));
    }
}
