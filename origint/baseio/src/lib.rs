//! SGI's IP27 base I/O PROM monitor rebuilt in Rust, a function at a time, at SGI's addresses (`.text.fn_<offset>`, from 0xc000000011c00000).
//! A function not yet rebuilt stays SGI's bytes in the user's image and is called through the symbol `fn_<offset>`.
#![no_std]
#![feature(asm_experimental_arch)]

pub mod hw;
pub mod pk_a;
