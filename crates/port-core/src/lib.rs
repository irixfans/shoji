//! What the video miniports (`newport.sys`, `crime.sys`, `rad4.sys` and the later heads') share, so each keeps only its
//! board: finding, mapping, mode set and palette.
//!
//! Everything but [`nt`] is plain Rust and tests on the host. [`nt`] is the VideoPort glue over the DDK bindings.
#![no_std]

pub mod modes;
pub mod pin;
pub mod req;
pub mod shared;

#[cfg(feature = "nt")]
pub mod frame;
#[cfg(feature = "nt")]
pub mod nt;
