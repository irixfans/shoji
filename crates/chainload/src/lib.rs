//! The chain loader: a big-endian program that the stock PROM boots from a volume header, stages
//! what the little-endian ARC stage needs, and restarts the CPU little-endian. This crate is the
//! part every board shares and the host can test; each board's binary under `chainload/` adds a
//! few lines of its own.
#![cfg_attr(not(test), no_std)]
#[cfg(test)]
extern crate std;

pub mod arcs;
pub mod ip22;
pub mod ip27;
pub mod ip30;
pub mod ip35;
pub mod saved;
