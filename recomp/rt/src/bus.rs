//! Memory that holds the big-endian image whatever the CPU's byte order, as devices and flash read it, through plain pointers.
//! Accesses are volatile, and a doubleword is one access, on o32 too.

use crate::window::Window;

pub unsafe fn read8(p: *const u8) -> u8 {
    Window::new(p as usize).read8(0)
}

pub unsafe fn write8(p: *mut u8, v: u8) {
    Window::new(p as usize).write8(0, v)
}

pub unsafe fn read16(p: *const u16) -> u16 {
    Window::new(p as usize).read16(0)
}

pub unsafe fn write16(p: *mut u16, v: u16) {
    Window::new(p as usize).write16(0, v)
}

pub unsafe fn read32(p: *const u32) -> u32 {
    Window::new(p as usize).read32(0)
}

pub unsafe fn write32(p: *mut u32, v: u32) {
    Window::new(p as usize).write32(0, v)
}

pub unsafe fn read64(p: *const u64) -> u64 {
    Window::new(p as usize).read64(0)
}

pub unsafe fn write64(p: *mut u64, v: u64) {
    Window::new(p as usize).write64(0, v)
}
