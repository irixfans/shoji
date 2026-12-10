//! The part of a display driver DLL no head changes. GDI draws into a cached copy of the screen (the mirror); each
//! hooked call then puts its result on the screen, by the chip's own engine when the head's [`Chip`] handles it and by
//! pushing the touched rectangle from the mirror when not. [`Platform`] decides which and counts what it did; the
//! `nt` feature adds the win32k.sys glue around it. Chip-free: the heads' crates implement [`Chip`].
#![no_std]

#[cfg(test)]
extern crate alloc;
#[cfg(test)]
extern crate std;

mod bus;
mod dirty;
mod geom;
pub mod glesc;
pub mod glstream;
mod platform;
mod primary;
pub mod stopblock;

#[cfg(any(feature = "nt", feature = "nt-ship"))]
pub mod nt;

pub use bus::{Counted, Counting};
pub use dirty::Dirty;
pub use geom::{Point, Rect};
pub use primary::{primary_order, PrimaryOrder};
pub use platform::{Chip, GlTexFunc, GlTexParams, GlTri, Glyph, Mirror, Owner, Platform, Pointer, Stats};
pub use stopblock::StopBlock;

/// The private video request every head's miniport answers for its display driver: the input is a line of text, which the
/// miniport puts on the HAL's console and so on the serial line. It is how a test program's counts leave a guest
/// that has no other channel (the HAL takes the screen for the line, so it is sent after the screen is read).
pub const IOCTL_SAY: u32 = 0x0023_2004;

/// Private escapes, outside the OpenGL range 0x1100..0x11ff: the counters, resetting them, and a line of text for the
/// serial line ([`IOCTL_SAY`]).
pub const ESC_STATS: u32 = 0x1F01;
pub const ESC_RESET: u32 = 0x1F02;
pub const ESC_SAY: u32 = 0x1F03;

/// Whether this build answers the three test escapes: `nt` keeps them for the heads that have not moved to `nt-ship`,
/// whose ship build answers none and whose bench build turns on `test-hooks`.
pub const TEST_HOOKS: bool = cfg!(any(feature = "nt", feature = "test-hooks"));

/// Whether `code` is one of the test escapes this build answers.
pub const fn is_test_escape(code: u32) -> bool {
    TEST_HOOKS && matches!(code, ESC_STATS | ESC_RESET | ESC_SAY)
}

#[cfg(test)]
mod hook_tests {
    use super::*;

    #[test]
    fn a_build_answers_the_test_escapes_only_with_test_hooks() {
        for code in [ESC_STATS, ESC_RESET, ESC_SAY] {
            assert_eq!(is_test_escape(code), cfg!(any(feature = "nt", feature = "test-hooks")), "{code:#x}");
        }
    }

    #[test]
    fn no_other_escape_is_a_test_escape() {
        for code in [0, 8, 0x1100, 0x1101, 0x1F00, 0x1F04, 0x1F05] {
            assert!(!is_test_escape(code), "{code:#x}");
        }
    }
}
