//! SGI's IP30 PROM (Octane and Octane2, R10000 family) rebuilt in Rust, a function at a time.
//!
//! The method and layout are the IP27 and IP35 rebuilds' (`ip27/prom`, `ip35/prom`): each rebuilt function
//! carries the section `.text.fn_<offset>` (`.text.k1.fn_<offset>` when it must be linked at the reset-vector
//! alias) and the export name `rb_fn_<offset>`; `build.rs` places the section at SGI's address for that function,
//! and a function not rebuilt yet stays SGI's bytes in the user's image and is called through the symbol
//! `fn_<offset>`. The Octane's PROM runs from flash through the cached alias `0x9fc00000` after its reset block.
#![no_std]
#![feature(asm_experimental_arch)]

pub mod hw;
// One module per work package, named for the flash range it covers (see README.md).
pub mod pk_a;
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
