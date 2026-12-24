//! SGI's Indy and Indigo2 PROM (IP24 5.3 Rev B10 first, IP22 5.3 Rev E after it) rebuilt in Rust, a function at a time.
//!
//! The method and layout are the IP27 and IP35 rebuilds' (`ip27/prom`, `ip35/prom`): each rebuilt function carries
//! the section `.text.fn_<offset>` (`.text.k1.fn_<offset>` when it must be linked at the reset-vector alias) and the
//! export name `rb_fn_<offset>`; `build.rs` places the section at SGI's address for that function, and a function not
//! rebuilt yet stays SGI's bytes in the user's image and is called through the symbol `fn_<offset>`. The code is
//! 32-bit (o32) and runs from the flash window at `0x9fc00000` and `0xbfc00000`.
#![no_std]
#![feature(asm_experimental_arch)]

#[cfg(all(feature = "nt-handover", target_endian = "big"))]
compile_error!("nt-handover is the little-endian build's: a big-endian PROM runs SGI's own start-up");
#[cfg(all(not(feature = "nt-handover"), target_endian = "little"))]
compile_error!("a little-endian build carries only the hand-over: build it with the nt-handover feature");

#[cfg(feature = "nt-handover")]
pub mod env;
#[cfg(feature = "nt-handover")]
pub mod handover;
#[cfg(feature = "nt-handover")]
pub mod mcinit;
#[cfg(feature = "nt-handover")]
pub mod newport;
#[cfg(all(feature = "nt-handover", target_endian = "little"))]
pub mod le;
#[cfg(all(feature = "nt-handover", target_endian = "little"))]
mod order;
// The one-image flash's little-endian half switches back to IRIX; its big-endian half is hooked by `hook/`, which includes this file.
#[cfg(all(feature = "dual-image", target_endian = "little"))]
pub mod ostype;

// SGI's functions, rebuilt as the big-endian sequences they are: the little-endian image has none of them yet (README.md).
#[cfg(target_endian = "big")]
pub mod hw;
// One module per work package, named for the flash range it covers (see README.md).
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_a;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_b;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_c;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_d;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_e;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_f;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_g;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_h;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_i;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_j;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_k;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_l;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_m;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_n;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_o;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_p;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_q;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_u;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_y;
#[cfg(all(target_endian = "big", not(feature = "rev-e")))]
pub mod pk_z;
// The Rev E build: every function of the IP22 image as assembly, generated into the build tree by tools/genrebuild.py.
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve;
// The Rev E functions rebuilt in Rust, one module per IP24 work package they came from (reve-map.txt); pk_reve.rs leaves them out.
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_a;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_b;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_c;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_d;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_e;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_f;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_g;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_i;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_j;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_k;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_l;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_m;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_n;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_o;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_p;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_y;
#[cfg(all(feature = "rev-e", target_endian = "big"))]
pub mod pk_reve_z;
