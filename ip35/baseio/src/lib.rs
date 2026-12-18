//! SGI's IP35 base I/O PROM monitor in Rust, at SGI's addresses (`.text.fn_<offset>`, from 0xc000000013000000).
//! Every function is SGI's instruction sequence in `naked_asm!`, written by `tools/genpk.py`; the image's bytes are the user's.
#![no_std]
#![feature(asm_experimental_arch)]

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
