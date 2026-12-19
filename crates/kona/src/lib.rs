//! The InfiniteReality (KONA) pipe's XIO widget below the drivers: the byte-lane probe, the XG
//! attach sequence, the map RAM test, the command writer with the finish rule for a cut command, the head's
//! image-write push and solid fills, the take-back at a bug check (`stop`), the firmware load from the user's own IRIX files (`fw`; no firmware lives here, so
//! without those files the pipe stays in its textport), and the InfiniteReality3 or 4 decision from the attach reads (`board`), and the pipe's half of an OpenGL ICD: the GL tokens' wire
//! lengths (`glwire`), the context switch (`glctx`) and the sub-escapes that carry a run of commands to the pipe (`glsub`). Design:
//! [graphics-kona](../../docs/designs/graphics-kona.md), step B. `xg` is kona-defs's XG module with the kick register added.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod attach;
pub mod board;
pub mod display;
pub mod events;
pub mod fw;
pub mod gdi;
pub mod glctx;
pub mod glsub;
pub mod glwire;
pub mod head;
pub mod hostmem;
pub mod hub;
pub mod ip35;
#[cfg(all(target_arch = "mips", feature = "kx"))]
pub mod kx;
pub mod lanes;
pub mod mapram;
pub mod pool;
pub mod probe;
pub mod startup;
pub mod stop;
pub mod tokens;
pub mod visual;
pub mod window;
pub mod wire;
pub mod xg;

#[cfg(test)]
mod fwtests;
#[cfg(test)]
mod gltests;
#[cfg(test)]
mod stoptests;
#[cfg(test)]
mod tests;

pub use attach::{attach, bring_up, Error, Pipe};
pub use cmd_core::{Stall, Wait};
pub use lanes::{Lanes, Rule};
