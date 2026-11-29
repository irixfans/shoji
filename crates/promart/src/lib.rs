//! Boot art drawn by code for every PROM, over a canvas that only fills rectangles. Palette
//! entries and fills are the O2 GBE console's 8-bit indexed model; other consoles map onto it.
#![cfg_attr(not(any(test, feature = "host")), no_std)]

pub mod badge;
#[allow(dead_code)] // the generated file also carries the test constants
mod badge_data;
pub mod canvas;
pub mod cells;
pub mod cube;
pub mod flag;
pub mod glint;
#[cfg(any(test, feature = "host"))]
pub mod host;
pub mod raster;

pub use canvas::Canvas;
