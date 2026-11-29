//! A do-nothing NT 4.0 driver in Rust: proves the driver target, build-std and the import library path.
#![no_std]

use core::panic::PanicInfo;

unsafe extern "system" {
    fn KeInitializeSpinLock(lock: *mut u32);
    fn IoDeleteDevice(device: *mut u8);
}

#[unsafe(no_mangle)]
pub extern "system" fn DriverEntry(_driver: *mut u8, _path: *mut u8) -> i32 {
    let mut lock = 0u32;
    unsafe { KeInitializeSpinLock(&mut lock) };
    if lock == 0xdead {
        unsafe { IoDeleteDevice(core::ptr::null_mut()) };
    }
    0
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
