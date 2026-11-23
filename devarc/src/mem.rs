//! Raw memory access for the firmware's own RAM and for guest-supplied pointers.
use core::ptr::{read_volatile, write_volatile};

pub unsafe fn rd32(a: u32) -> u32 {
    unsafe { read_volatile(a as *const u32) }
}
pub unsafe fn wr32(a: u32, v: u32) {
    unsafe { write_volatile(a as *mut u32, v) }
}
pub unsafe fn wr16(a: u32, v: u16) {
    unsafe { write_volatile(a as *mut u16, v) }
}

/// A NUL-terminated string at a guest address, without the NUL.
pub unsafe fn cstr(a: u32) -> &'static [u8] {
    let mut n = 0;
    unsafe {
        while *((a + n) as *const u8) != 0 {
            n += 1;
        }
        core::slice::from_raw_parts(a as *const u8, n as usize)
    }
}

/// Case-insensitive ASCII equality.
pub fn eq_nocase(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

pub fn parse_dec(s: &[u8]) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    s.iter().try_fold(0u32, |n, &c| {
        c.is_ascii_digit().then(|| n * 10 + u32::from(c - b'0'))
    })
}

pub fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w.eq_ignore_ascii_case(n))
}
