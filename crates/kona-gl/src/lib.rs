//! The InfiniteReality (KONA) pipe as a `gl-core` back end. The pipe transforms, lights and rasterises for itself: this crate turns
//! object-space vertices and changed state into the token words its firmware runs, and nothing else. The display driver checks those
//! words against `kona::glwire` and writes them to the command FIFO (`kona::glsub`).
//!
//! - `token` has the encoders, one per sender the pages read, each with the checks the library's sender makes.
//! - `geometry` has [`TokenGeometry`], the back end, and the [`Handle`] the head takes the words from.
//! - `table` has the entry points the kona command map grades established, and which of them this crate encodes.
//!
//! What is refused, with the pipe's own state left alone: texturing (the frame goes to the CPU path), a point size other than 1 (points dropped
//! and counted), factors the sender rejects, the packed byte and short forms, and the integer forms of `glTexGen` and `glColorTableParameter`.
#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

pub mod geometry;
pub mod table;
pub mod token;

pub use geometry::{refusals, refused, Buffers, Config, Handle, TokenGeometry};

#[cfg(test)]
mod tests;
