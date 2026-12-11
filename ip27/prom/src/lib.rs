//! SGI's IP27 CPU PROM rebuilt in Rust, a function at a time.
//!
//! Each rebuilt function carries the section `.text.fn_<offset>` (`.text.k1.fn_<offset>` when it
//! must be linked at the reset-vector alias) and the export name `fn_<offset>`; `build.rs` places the
//! section at SGI's address for that function, so every code pointer the PROM stores and every jump
//! into it still lands. Functions not yet rebuilt stay SGI's bytes in the user's image and are called
//! through the symbols `fn_<offset>` that `build.rs` defines.
#![no_std]
#![feature(asm_experimental_arch)]

pub mod hw;
pub mod baseio;
pub mod boot;
pub mod cache;
pub mod console;
pub mod cpu;
pub mod decompress;
pub mod diag;
pub mod environment;
pub mod error_report;
pub mod flash;
#[cfg(feature = "nt-handover")]
pub mod handover;
pub mod hub;
pub mod i2c;
pub mod ioc3;
pub mod klconfig;
pub mod l1;
pub mod leaf;
pub mod libc;
pub mod memory;
pub mod monitor;
pub mod names;
pub mod nic;
#[cfg(feature = "os-type")]
pub mod ostype;
#[cfg(feature = "os-type")]
pub mod ostype_le;
pub mod partition;
pub mod reset;
pub mod router;
pub mod time;
pub mod uart;
pub mod unknown;
pub mod util;
pub mod xtalk;
// Subsystem modules (router so far) and, until each moves, one module per work package (see README.md).
