//! SGI's IP27 base I/O PROM monitor rebuilt in Rust, a function at a time, at SGI's addresses (`.text.fn_<offset>`, from 0xc000000011c00000).
//! A function not yet rebuilt stays SGI's bytes in the user's image and is called through the symbol `fn_<offset>`.
#![no_std]
#![feature(asm_experimental_arch)]

pub mod hw;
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
pub mod pk_q;
pub mod pk_r;
pub mod pk_s;
