//! rad4modes.exe: sets every display mode the driver reports and writes what NT answered to `D:\RAD4MODE.TXT`.
#![cfg_attr(target_arch = "mips", no_std)]
#![cfg_attr(target_arch = "mips", no_builtins)]

// the Win32 program builds only for the NT target
#[cfg(target_arch = "mips")]
mod app;
