//! The InfiniteReality (KONA) pipe's XIO widget below the drivers: the byte-lane probe, the XG
//! attach sequence, the map RAM test, the command writer with the finish rule for a cut command, and the head's
//! image-write push and solid fills.
//! No firmware lives here, so the pipe stays in its textport. Design:
//! [graphics-kona](../../docs/designs/graphics-kona.md), step B. XG definitions are hand-written in
//! `xg` until kona-defs covers them (request K14).
#![no_std]

#[cfg(test)]
extern crate std;

pub mod attach;
pub mod display;
pub mod gdi;
pub mod head;
#[cfg(all(target_arch = "mips", feature = "kx"))]
pub mod kx;
pub mod lanes;
pub mod mapram;
pub mod probe;
pub mod tokens;
pub mod wire;
pub mod xg;

#[cfg(test)]
mod tests;

pub use attach::{attach, bring_up, Error, Pipe};
pub use cmd_core::Stall;
pub use lanes::{Lanes, Rule};
