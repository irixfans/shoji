//! odsygl.dll: the VPro (Odyssey) board's OpenGL ICD. `gl-core` is the whole of it (the OpenGL state machine, the CPU rasteriser
//! and the `Drv*` exports); this file names the head, gives the DLL an allocator and the few C library functions the compiler
//! calls. The CPU rasterises; the pixels it writes go to `odsy.dll` through `ExtEscape` as a span stream, which `odsy.dll` draws
//! as quad fills and pixel pushes. Untextured, unblended, depth-off triangles go to the board's own raster only after
//! `glOrigamiHardware(2)` and only when `odsy.dll` finds the microcode loaded (see `odsy::gdi`).
#![no_std]
#![no_builtins]

use core::ffi::c_void;

use gl_core::icd::{HeadInfo, ProcessHeap};

#[global_allocator]
static HEAP: ProcessHeap = ProcessHeap;

#[no_mangle]
pub static GL_HEAD: HeadInfo = HeadInfo { vendor: "Origami", renderer: "Origami VPro spans (odsygl)", driver_version: 1, engine_frames: false };

// What rustc's final link would add for `alloc`: the build stops at objects, so the two symbols are defined here under
// the names the pinned nightly mangles them to (a toolchain bump shows as two undefined externals at link time).
#[export_name = "_RNvCsSpIW33BCx0_7___rustc35___rust_no_alloc_shim_is_unstable_v2"]
pub extern "C" fn no_alloc_shim_is_unstable() {}

#[export_name = "_RNvCsSpIW33BCx0_7___rustc26___rust_alloc_error_handler"]
pub extern "C" fn alloc_error_handler(_size: usize, _align: usize) -> ! {
    loop {}
}

#[no_mangle]
pub unsafe extern "system" fn DllEntryPoint(_h: *mut c_void, _reason: u32, _r: *mut c_void) -> i32 {
    1
}

// No C runtime is linked: the compiler's block copies and fills call these.
#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    for i in 0..n {
        *(dst as *mut u8).add(i) = *(src as *const u8).add(i);
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memmove(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    let (d, s) = (dst as *mut u8, src as *const u8);
    if (d as usize) < (s as usize) {
        for i in 0..n {
            *d.add(i) = *s.add(i);
        }
    } else {
        for i in (0..n).rev() {
            *d.add(i) = *s.add(i);
        }
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut c_void, c: i32, n: usize) -> *mut c_void {
    for i in 0..n {
        *(dst as *mut u8).add(i) = c as u8;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    for i in 0..n {
        let d = *(a as *const u8).add(i) as i32 - *(b as *const u8).add(i) as i32;
        if d != 0 {
            return d;
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn bcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    memcmp(a, b, n)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
