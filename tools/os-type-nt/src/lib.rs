//! os_type.exe: sets the byte the Origin PROM reads to choose IRIX or NT, then restarts. A Win32 console program, so no
//! boot-time native program stands in for a Microsoft file.
#![cfg_attr(not(test), no_std)]
// no_builtins keeps the compiler from turning the loops into strlen and memset calls: no C runtime is linked
#![no_builtins]

pub mod cmd;
#[cfg(not(test))]
mod nt;

#[cfg(test)]
mod tests;
