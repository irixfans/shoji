//! konagl.dll: the InfiniteReality (KONA) pipe's OpenGL ICD. `gl-core` is the state machine and the `Drv*` machinery; `kona-gl` turns
//! its object-space vertices and state into the pipe's token words; this file is the head that sends them to `kona.dll` as `SUBMIT`
//! escapes, gives the DLL an allocator and the few C library functions the compiler calls.
//!
//! Not drawn yet, and said so rather than guessed: the buffer-configuration words (sent only when configured), texturing, and the
//! `glFinish` wait for the pipe's reply (the return page the reply needs is not built). The pipe draws nothing unless the display
//! driver is given the escape route and the pipe's firmware is running.
// a host test binary has std, a panic handler and a C library of its own
#![cfg_attr(not(test), no_std)]
#![cfg_attr(not(test), no_builtins)]

extern crate alloc;

pub mod submit;
#[cfg(test)]
mod tests;

#[cfg(not(test))]
mod dll;
