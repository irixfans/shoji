//! x86 packaging of rad1-dll: the exports and the panic handler come from the rlibs, this only makes them a staticlib.
#![no_std]

// An rlib's exports are dropped from a staticlib unless something names the crate.
extern crate rad1_dll;
