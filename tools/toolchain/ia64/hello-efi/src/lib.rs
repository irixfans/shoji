//! The smallest EFI application: gnu-efi's IA-64 start-up code relocates the image and calls
//! `_entry`, which prints through the system table's console output protocol.
#![no_std]

use core::ffi::c_void;

#[repr(C)]
pub struct TextOutput {
    reset: unsafe extern "C" fn(*mut TextOutput, bool) -> usize,
    output_string: unsafe extern "C" fn(*mut TextOutput, *const u16) -> usize,
}

/// The EFI 1.10 system table, up to the console output protocol.
#[repr(C)]
pub struct SystemTable {
    header: [u64; 3],
    firmware_vendor: *const u16,
    firmware_revision: u32,
    console_in_handle: *mut c_void,
    con_in: *mut c_void,
    console_out_handle: *mut c_void,
    con_out: *mut TextOutput,
}

fn print(st: &SystemTable, s: &str) {
    let mut buf = [0u16; 128];
    for (d, c) in buf.iter_mut().take(127).zip(s.encode_utf16()) {
        *d = c;
    }
    unsafe { ((*st.con_out).output_string)(st.con_out, buf.as_ptr()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn _entry(_image: *mut c_void, st: *const SystemTable) -> usize {
    print(unsafe { &*st }, "hello from Rust on IA-64\r\n");
    0
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
