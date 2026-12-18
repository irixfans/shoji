//! Erase and program the node boot flash the way SGI's flash tools do, and lay the dual-order boot
//! block on it. Part, command set and lane readings carry ratings in README.md.
#![no_std]

extern crate alloc;

pub mod bootblock;
pub mod driver;
pub mod image;
pub mod install;
pub mod log;
#[cfg(any(test, feature = "model"))]
pub mod model;
#[cfg(test)]
mod mips;

pub use driver::{Bus, Error, Little, Part, Unit, Window, IP27_NODE, IP35_POSITION};
