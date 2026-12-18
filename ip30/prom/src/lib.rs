//! SGI's IP30 PROM (Octane and Octane2, R10000 family) rebuilt in Rust, a function at a time.
//!
//! The method and layout are the IP27 and IP35 rebuilds' (`ip27/prom`, `ip35/prom`): each rebuilt function
//! carries the section `.text.fn_<offset>` (`.text.k1.fn_<offset>` when it must be linked at the reset-vector
//! alias) and the export name `rb_fn_<offset>`; `build.rs` places the section at SGI's address for that function,
//! and a function not rebuilt yet stays SGI's bytes in the user's image and is called through the symbol
//! `fn_<offset>`. The Octane's PROM runs from flash through the cached alias `0x9fc00000` after its reset block.
#![no_std]
#![feature(asm_experimental_arch)]

#[cfg(all(feature = "nt-handover", target_endian = "big"))]
compile_error!("nt-handover is the little-endian build's: a big-endian PROM runs SGI's own start-up");
#[cfg(all(not(feature = "nt-handover"), target_endian = "little"))]
compile_error!("a little-endian build carries only the hand-over: build it with the nt-handover feature");

#[cfg(feature = "nt-handover")]
pub mod handover;
#[cfg(feature = "nt-handover")]
pub mod nvram;
#[cfg(all(feature = "nt-handover", target_endian = "little"))]
pub mod le;
#[cfg(all(feature = "vpro", target_endian = "little"))]
pub mod v12;

// SGI's functions, rebuilt as the big-endian sequences they are: the little-endian image has none of them yet (README.md).
#[cfg(target_endian = "big")]
pub mod hw;
// One module per work package, named for the flash range it covers (see README.md).
#[cfg(target_endian = "big")]
pub mod pk_a;
#[cfg(target_endian = "big")]
pub mod pk_b;
#[cfg(target_endian = "big")]
pub mod pk_c;
#[cfg(target_endian = "big")]
pub mod pk_d;
#[cfg(target_endian = "big")]
pub mod pk_e;
#[cfg(target_endian = "big")]
pub mod pk_f;
#[cfg(target_endian = "big")]
pub mod pk_g;
#[cfg(target_endian = "big")]
pub mod pk_h;
#[cfg(target_endian = "big")]
pub mod pk_i;
#[cfg(target_endian = "big")]
pub mod pk_j;
#[cfg(target_endian = "big")]
pub mod pk_k;
#[cfg(target_endian = "big")]
pub mod pk_l;
#[cfg(target_endian = "big")]
pub mod pk_m;
