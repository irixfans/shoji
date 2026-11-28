//! A driver entry that calls one ntoskrnl import, to prove the ELF-to-COFF route links.
#![no_std]

use core::ffi::c_void;

unsafe extern "C" {
    fn DbgPrint(format: *const u8, ...) -> u32;
}

#[unsafe(no_mangle)]
pub extern "C" fn DriverEntry(_driver: *mut c_void, _registry: *mut c_void) -> i32 {
    unsafe { DbgPrint(c"hello from Rust on IA-64, %d\n".as_ptr().cast(), 64) };
    0
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
