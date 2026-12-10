//! SGI's Indy and Indigo2 PROM (IP24 5.3 Rev B10 first, IP22 5.3 Rev E after it) rebuilt in Rust, a function at a time.
//!
//! The method and layout are the IP27 and IP35 rebuilds' (`ip27/prom`, `ip35/prom`): each rebuilt function carries
//! the section `.text.fn_<offset>` (`.text.k1.fn_<offset>` when it must be linked at the reset-vector alias) and the
//! export name `rb_fn_<offset>`; `build.rs` places the section at SGI's address for that function, and a function not
//! rebuilt yet stays SGI's bytes in the user's image and is called through the symbol `fn_<offset>`. The code is
//! 32-bit (o32) and runs from the flash window at `0x9fc00000` and `0xbfc00000`.
#![no_std]
#![feature(asm_experimental_arch)]

pub mod hw;
#[cfg(feature = "os-type")]
pub mod ostype;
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
pub mod pk_m;
pub mod pk_n;
pub mod pk_o;
pub mod pk_p;
pub mod pk_u;
pub mod pk_y;
pub mod pk_z;
