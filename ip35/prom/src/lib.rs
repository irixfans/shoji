//! SGI's IP35 CPU PROM (Origin 300 and 3000, Fuel, Tezro) rebuilt in Rust, a function at a time.
//!
//! The method and layout are the IP27 rebuild's (`ip27/prom`): each rebuilt function carries the section
//! `.text.fn_<offset>` (`.text.k1.fn_<offset>` when it must be linked at the reset-vector alias) and the export
//! name `rb_fn_<offset>`; `build.rs` places the section at SGI's address for that function, and a function not
//! rebuilt yet stays SGI's bytes in the user's image and is called through the symbol `fn_<offset>`.
#![no_std]
#![feature(asm_experimental_arch)]

pub mod hw;
#[cfg(feature = "nt-handover")]
pub mod handover;
pub mod hub;
// Subsystem modules (cpu, l1, memory and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
// Subsystem modules (cpu, error_report, l1 and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
// Subsystem modules (cpu, klconfig, l1 and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
// Subsystem modules (cpu, l1, router and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
// Subsystem modules (cpu, l1, monitor and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
// Subsystem modules (console, cpu, l1 and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
pub mod console;
// Subsystem modules (boot, cpu, l1 and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
pub mod baseio;
pub mod boot;
// Subsystem modules (cache, cpu, l1 and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
pub mod cache;
// Subsystem modules (cpu, l1, nic and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
// Subsystem modules (cpu, l1, reset and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
pub mod cpu;
pub mod decompress;
pub mod error_report;
// Subsystem modules (cpu, diag, l1 and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
pub mod diag;
// Subsystem modules (cpu, environment, l1 and time so far) and, until each moves, one module per work package, named for the flash range it covers (see README.md).
pub mod environment;
pub mod ioc3;
pub mod l1;
pub mod leaf;
pub mod libc;
pub mod memory;
pub mod router;
pub mod monitor;
pub mod nic;
#[cfg(feature = "os-type")]
pub mod ostype;
#[cfg(feature = "os-type")]
pub mod ostype_le;
pub mod partition;
pub mod reset;
pub mod time;
pub mod util;
pub mod uart;
pub mod unknown;
pub mod xtalk;
pub mod klconfig;
pub mod flash;
pub mod pk_b;
pub mod pk_c;
pub mod pk_d;
pub mod pk_e;
pub mod pk_f;
pub mod pk_g;
pub mod pk_h;
pub mod pk_i;
pub mod pk_j;
pub mod pk_k;
pub mod pk_l;
pub mod pk_m;
pub mod pk_n;
pub mod pk_o;
pub mod pk_p;
pub mod pk_q;
pub mod pk_r;
pub mod pk_u;
pub mod pk_x01;
pub mod pk_x02;
pub mod pk_x03;
pub mod pk_x04;
pub mod pk_x05;
