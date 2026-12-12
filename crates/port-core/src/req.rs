//! The request buffers and the `IOCTL_SAY` line, over a raw pointer and length so they test without the DDK types.
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;

/// The output buffer as a `T`, if it is big enough and present.
///
/// # Safety
/// `ptr` must be valid for `len` bytes, aligned for `T`, and not aliased for `'a`.
pub unsafe fn out_buf<'a, T>(ptr: *mut c_void, len: u32) -> Option<&'a mut T> {
    if (len as usize) < size_of::<T>() || ptr.is_null() {
        None
    } else {
        Some(&mut *(ptr as *mut T))
    }
}

/// The input buffer as a `T`, if it is big enough and present.
///
/// # Safety
/// `ptr` must be valid for `len` bytes and aligned for `T`.
pub unsafe fn in_buf<'a, T>(ptr: *const c_void, len: u32) -> Option<&'a T> {
    if (len as usize) < size_of::<T>() || ptr.is_null() {
        None
    } else {
        Some(&*(ptr as *const T))
    }
}

/// The longest text `IOCTL_SAY` passes on, with its terminating zero. The Indy's HAL stays at its highest IRQL after the first
/// `HalDisplayString`, so a bench program sends all its lines in one request.
pub const SAY_LINE: usize = 1536;

/// The display driver's line for the serial console as a zero-terminated string, cut to fit.
///
/// # Safety
/// `input` must be valid for `len` bytes when it is not null.
pub unsafe fn say_line(input: *const u8, len: u32) -> [u8; SAY_LINE] {
    let mut line = [0u8; SAY_LINE];
    let n = if input.is_null() { 0 } else { (len as usize).min(SAY_LINE - 1) };
    ptr::copy_nonoverlapping(input, line.as_mut_ptr(), n);
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffers_check_size_and_null() {
        let mut word = 7u32;
        let p = (&mut word as *mut u32).cast::<c_void>();
        unsafe {
            assert_eq!(out_buf::<u32>(p, 4).map(|r| *r), Some(7));
            assert!(out_buf::<u32>(p, 3).is_none());
            assert!(out_buf::<u32>(ptr::null_mut(), 4).is_none());
            assert_eq!(in_buf::<u32>(p, 8).copied(), Some(7));
            assert!(in_buf::<u32>(p, 0).is_none());
            assert!(in_buf::<u32>(ptr::null(), 4).is_none());
        }
    }

    #[test]
    fn say_line_cuts_and_terminates() {
        let long = [b'x'; SAY_LINE + 20];
        let line = unsafe { say_line(long.as_ptr(), long.len() as u32) };
        assert_eq!(&line[..SAY_LINE - 1], &long[..SAY_LINE - 1]);
        assert_eq!(line[SAY_LINE - 1], 0);
        let short = unsafe { say_line(b"hi".as_ptr(), 2) };
        assert_eq!(&short[..3], b"hi\0");
        assert_eq!(unsafe { say_line(ptr::null(), 0) }, [0u8; SAY_LINE]);
    }
}
