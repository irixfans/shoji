//! The user-mode half of an SGI audio chip on NT 4.0 MIPS: what `winmm.dll` loads from `Drivers32` in place of the stock `mmdrv.dll` and the mixer
//! DLL. It answers `wodMessage`, `widMessage`, `auxMessage` and `mxdMessage` over the chip's kernel wave device (`\\.\WaveOut0`, `\\.\WaveIn0`), which
//! every chip driver (`maceaud`, `hal2`, `rad1`) presents with the same control codes. Windows itself sits behind the [`Sys`] trait, so the host
//! tests run the whole message flow against a fake.
#![cfg_attr(not(test), no_std)]

pub mod aux;
pub mod mixer;
mod sys;
pub mod wave;

pub use sys::*;

#[cfg(test)]
mod tests;
