//! The InfiniteReality (KONA) pipe's XIO widget below the drivers: the byte-lane probe, the XG
//! attach sequence, the map RAM test and the command writer with the finish rule for a cut command.
//! No firmware lives here, so the pipe stays in its textport. Design:
//! [graphics-kona](../../docs/designs/graphics-kona.md), step B. XG definitions are hand-written in
//! `xg` until kona-defs covers them (request K14).
#![no_std]

#[cfg(test)]
extern crate std;

pub mod attach;
pub mod lanes;
pub mod mapram;
pub mod probe;
pub mod wire;
pub mod xg;

#[cfg(test)]
mod tests;

pub use attach::{attach, bring_up, Error, Pipe};
pub use lanes::{Lanes, Rule};
