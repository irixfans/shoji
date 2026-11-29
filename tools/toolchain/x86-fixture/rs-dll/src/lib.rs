//! A tiny NT 4.0 user-mode DLL in Rust: one import, one undecorated export.
#![no_std]

use core::panic::PanicInfo;

unsafe extern "system" {
    fn GetTickCount() -> u32;
}

#[unsafe(no_mangle)]
pub extern "system" fn DllEntryPoint(_module: *mut u8, _reason: u32, _reserved: *mut u8) -> i32 {
    1
}

#[unsafe(no_mangle)]
pub extern "system" fn FixAdd(a: u32, b: u32) -> u32 {
    a.wrapping_add(b).wrapping_add(unsafe { GetTickCount() } & 0)
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
