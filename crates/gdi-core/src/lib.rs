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
pub mod stopblock;

#[cfg(feature = "nt")]
pub mod nt;

pub use bus::{Counted, Counting};
pub use dirty::Dirty;
pub use geom::{Point, Rect};
pub use platform::{Chip, GlTri, Glyph, Mirror, Owner, Platform, Pointer, Stats};
pub use stopblock::StopBlock;

/// The private video request every head's miniport answers for its display driver: the input is a line of text, which the
/// miniport puts on the HAL's console and so on the serial line. It is how a test program's counts leave a guest
/// that has no other channel (the HAL takes the screen for the line, so it is sent after the screen is read).
pub const IOCTL_SAY: u32 = 0x0023_2004;
