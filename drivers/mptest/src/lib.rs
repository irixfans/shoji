//! mptest.exe: runs a fixed computation pinned to each processor in turn and reports what each processor's own accounting
//! made of it. The Win32 side is `app`, built for the NT target only; what it computes and prints is host-tested.
#![cfg_attr(target_arch = "mips", no_std)]
#![cfg_attr(target_arch = "mips", no_builtins)]
#![allow(dead_code)]

pub mod perf;
pub mod report;
pub mod work;

#[cfg(target_arch = "mips")]
mod app;

#[cfg(test)]
mod tests;
