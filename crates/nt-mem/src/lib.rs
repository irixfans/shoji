//! The few compiler-emitted memory routines, so the image imports nothing
//! for them. Plain byte loops: the crate is `no_builtins`, so LLVM does not
//! turn these loops back into calls to themselves.

#![no_std]
#![no_builtins]

use core::ffi::c_void;

#[no_mangle]
pub unsafe extern "C" fn memcpy(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    let (d8, s8) = (d.cast::<u8>(), s.cast::<u8>());
    let mut i = 0;
    while i < n {
        *d8.add(i) = *s8.add(i);
        i += 1;
    }
    d
}

#[no_mangle]
pub unsafe extern "C" fn memset(d: *mut c_void, c: i32, n: usize) -> *mut c_void {
    let d8 = d.cast::<u8>();
    let mut i = 0;
    while i < n {
        *d8.add(i) = c as u8;
        i += 1;
    }
    d
}

#[no_mangle]
pub unsafe extern "C" fn memmove(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    if (d as usize) < (s as usize) {
        return memcpy(d, s, n);
    }
    let (d8, s8) = (d.cast::<u8>(), s.cast::<u8>());
    let mut i = n;
    while i > 0 {
        i -= 1;
        *d8.add(i) = *s8.add(i);
    }
    d
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    let (a8, b8) = (a.cast::<u8>(), b.cast::<u8>());
    let mut i = 0;
    while i < n {
        let (x, y) = (*a8.add(i), *b8.add(i));
        if x != y {
            return x as i32 - y as i32;
        }
        i += 1;
    }
    0
}
