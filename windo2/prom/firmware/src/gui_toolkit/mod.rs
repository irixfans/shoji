//! The graphical menu's toolkit: windows kept in one list, buttons, labels, text fields and
//! message dialogs, drawn through the display driver's operation table with the console's bitmap fonts.
//!
//! The display driver supplies the device record (`CONSOLE_DISPLAY`): its operation table and
//! handle, the font table (+8), the pointer position, the screen size and the logo.

#![allow(unused_unsafe)]
#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

pub mod backdrop;
pub mod regs;
pub mod device;
pub mod text;
#[cfg(target_arch = "mips")]
pub mod screen;
#[cfg(target_arch = "mips")]
pub mod widgets;
#[cfg(target_arch = "mips")]
pub mod field;
pub mod frames;
pub mod icons;

#[cfg(target_arch = "mips")]
pub use field::*;
#[cfg(target_arch = "mips")]
pub use screen::*;
#[cfg(target_arch = "mips")]
pub use text::*;
#[cfg(target_arch = "mips")]
pub use widgets::*;
pub use icons::button_image;

/// Memory words of the window records and the device record, at the stock addresses.
#[cfg(target_arch = "mips")]
pub(crate) mod mem {
    use core::ptr::{read_volatile, write_volatile};

    pub fn ld(a: u32) -> u32 {
        crate::be::Be::be(unsafe { read_volatile(a as usize as *const u32) })
    }
    pub fn st(a: u32, v: u32) {
        unsafe { write_volatile(a as usize as *mut u32, crate::be::Be::be(v)) }
    }
    pub fn ldi(a: u32) -> i32 {
        ld(a) as i32
    }
    pub fn ld16(a: u32) -> u16 {
        crate::be::Be::be(unsafe { read_volatile(a as usize as *const u16) })
    }
    pub fn ldh(a: u32) -> i16 {
        ld16(a) as i16
    }
    pub fn st16(a: u32, v: u16) {
        unsafe { write_volatile(a as usize as *mut u16, crate::be::Be::be(v)) }
    }
    pub fn ld8(a: u32) -> u8 {
        unsafe { read_volatile(a as usize as *const u8) }
    }
    pub fn st8(a: u32, v: u8) {
        unsafe { write_volatile(a as usize as *mut u8, v) }
    }
}

/// The 32-bit address a window record stores for a function.
#[cfg(target_arch = "mips")]
pub(crate) fn code_address(f: *const ()) -> u32 {
    f as usize as u32
}
