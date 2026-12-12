//! gdiscene.exe: a fixed GDI scene drawn on the screen DC, the display driver's counters after each part (it prints them
//! on the debug port, `ESC_REPORT`) and in `D:\GDISCENE.TXT`. The scene is deterministic: the same calls in the same
//! order at the same places on every run, so two drivers' screens can be compared by hash. After it the pointer is
//! moved to two known places for a hardware cursor to be seen at.
#![cfg_attr(target_arch = "mips", no_std)]
#![cfg_attr(target_arch = "mips", no_builtins)]
#![allow(dead_code)]

pub mod welcome;

// the Win32 program builds only for the NT target; the host builds the logic crate for its tests
#[cfg(target_arch = "mips")]
mod app;
