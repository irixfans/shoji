//! Smallest NT kernel driver in Rust: DriverEntry prints a marker and leaves
//! a registry value behind. The externs are hand-written; no DDK headers.
#![no_std]

use core::ffi::c_void;
use core::panic::PanicInfo;

type NtStatus = i32;
const STATUS_SUCCESS: NtStatus = 0;
const RTL_REGISTRY_ABSOLUTE: u32 = 0;
const REG_SZ: u32 = 1;

extern "C" {
    fn DbgPrint(fmt: *const u8, ...) -> u32;
    fn RtlWriteRegistryValue(
        relative_to: u32,
        path: *const u16,
        name: *const u16,
        ty: u32,
        data: *const c_void,
        len: u32,
    ) -> NtStatus;
}

/// NUL-terminated UTF-16 from an ASCII literal, at compile time.
const fn wide<const N: usize>(s: &[u8; N]) -> [u16; N] {
    let mut out = [0u16; N];
    let mut i = 0;
    while i < N {
        out[i] = s[i] as u16;
        i += 1;
    }
    out
}

static KEY: [u16; 60] = wide(b"\\Registry\\Machine\\System\\CurrentControlSet\\Services\\rustdrv\0");
static NAME: [u16; 7] = wide(b"Marker\0");
static VALUE: [u16; 16] = wide(b"rust driver ran\0");

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(_driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    DbgPrint(b"RUSTNT: DriverEntry reached\n\0".as_ptr());
    let st = RtlWriteRegistryValue(
        RTL_REGISTRY_ABSOLUTE,
        KEY.as_ptr(),
        NAME.as_ptr(),
        REG_SZ,
        VALUE.as_ptr().cast(),
        core::mem::size_of_val(&VALUE) as u32,
    );
    DbgPrint(b"RUSTNT: registry write status %08x\n\0".as_ptr(), st);
    STATUS_SUCCESS
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
