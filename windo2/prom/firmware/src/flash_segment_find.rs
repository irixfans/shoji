//! Finds a named segment in the flash area: headers on 256-byte steps whose
//! sixteen words sum to zero, then the name, then the body checksum.

use crate::regs::KSEG1;

/// The flash area the finder walks: the first byte, the end, the step headers
/// sit on, and the part's size; then the routines that program it.
#[repr(C)]
pub struct FlashArea {
    pub start: usize,
    pub end: usize,
    pub step: usize,
    pub size: usize,
    pub write_word: fn(usize, u32, *mut u32),
    pub finish: fn(),
    pub write_enable: fn(u32),
}

impl FlashArea {
    pub const fn new(start: usize, end: usize, step: usize, size: usize) -> Self {
        use crate::flash_write::{finish, set_write_enable, write_word};
        Self { start, end, step, size, write_word, finish, write_enable: set_write_enable }
    }
}

/// The boot flash as the CPU sees it, uncached.
pub const FLASH_BASE: usize = (KSEG1 as usize) | (0x1fc0 << 16);

pub static FLASH_AREA: FlashArea = FlashArea::new(FLASH_BASE, FLASH_BASE + 0x80000, 0x100, 0x80000);

const SHDR: u32 = u32::from_be_bytes(*b"SHDR");
const HEADER_LEN: usize = 0x40;
const OFF_MAGIC: usize = 8;
const OFF_LENGTH: usize = 12;
const OFF_NAME_LEN: usize = 16;
const OFF_NAME: usize = 20;

/// A big-endian word of the segment at `seg`, `off` bytes in.
unsafe fn word(seg: *const u8, off: usize) -> u32 {
    u32::from_be(unsafe { seg.add(off).cast::<u32>().read() })
}

/// Sum of the words in `[from, to)`, modulo 2^32.
unsafe fn word_sum(from: *const u8, to: *const u8) -> u32 {
    let mut sum = 0u32;
    let mut p = from;
    while p != to {
        sum = sum.wrapping_add(u32::from_be(unsafe { p.cast::<u32>().read() }));
        p = p.wrapping_add(4);
    }
    sum
}

/// Aligned to the step, `SHDR` at +8, a length that is a multiple of 4 and the
/// sixteen header words summing to zero.
pub fn segment_header_ok(area: &FlashArea, seg: *const u8) -> bool {
    if (seg as usize) & area.step.wrapping_sub(1) != 0 {
        return false;
    }
    unsafe {
        if word(seg, OFF_MAGIC) != SHDR || word(seg, OFF_LENGTH) & 3 != 0 {
            return false;
        }
        word_sum(seg, seg.add(HEADER_LEN)) == 0
    }
}

/// The words from +0x40 to the end of the segment, rounded up to 4, sum to zero.
pub fn segment_body_checksum_ok(seg: *const u8) -> bool {
    unsafe {
        let end = (seg as usize + word(seg, OFF_LENGTH) as usize + 3) & !3;
        word_sum(seg.add(HEADER_LEN), end as *const u8) == 0
    }
}

/// The segment after `cur` (the first when null), skipping steps with no valid
/// header; null at the end of the area or for an empty name.
pub fn next_segment_header(area: &FlashArea, mut cur: *const u8) -> *const u8 {
    loop {
        cur = if cur.is_null() {
            area.start as *const u8
        } else if !segment_header_ok(area, cur) {
            cur.wrapping_add(area.step)
        } else {
            let len = unsafe { word(cur, OFF_LENGTH) } as usize;
            ((cur as usize + len + area.step - 1) & !(area.step - 1)) as *const u8
        };
        if cur as usize >= area.end || segment_header_ok(area, cur) {
            break;
        }
    }
    if cur as usize >= area.end || unsafe { cur.add(OFF_NAME_LEN).read() } == 0 {
        core::ptr::null()
    } else {
        cur
    }
}

/// The next header after `prev` (the first when null) whose name is `name`.
pub fn find_next_matching_segment(area: &FlashArea, name: *const u8, prev: *const u8) -> *const u8 {
    let mut cur = next_segment_header(area, prev);
    while !cur.is_null() {
        let len = unsafe { cur.add(OFF_NAME_LEN).read() } as u32;
        if ext::strlen(name) == len && ext::strncmp(name, unsafe { cur.add(OFF_NAME) }, len) == 0 {
            return cur;
        }
        cur = next_segment_header(area, cur);
    }
    cur
}

/// The first segment after `after` named `name` whose body checksum also holds.
pub fn find_segment(area: &FlashArea, name: *const u8, after: *const u8) -> *const u8 {
    let mut cur = find_next_matching_segment(area, name, after);
    while !cur.is_null() && !segment_body_checksum_ok(cur) {
        cur = find_next_matching_segment(area, name, cur);
    }
    cur
}

#[cfg(not(test))]
mod ext {
    pub use crate::libc_string_mem::strlen_046cc4 as strlen;

    pub fn strncmp(a: *const u8, b: *const u8, n: u32) -> i32 {
        crate::libc_string_mem::strncmp(a, b, n as i32)
    }
}

#[cfg(test)]
mod ext {
    pub fn strlen(s: *const u8) -> u32 {
        unsafe { core::ffi::CStr::from_ptr(s.cast()) }.to_bytes().len() as u32
    }
    pub fn strncmp(a: *const u8, b: *const u8, n: u32) -> i32 {
        for i in 0..n as usize {
            let (x, y) = unsafe { (*a.add(i), *b.add(i)) };
            if x != y {
                return i32::from(x) - i32::from(y);
            }
            if x == 0 {
                break;
            }
        }
        0
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[repr(align(256))]
    pub struct Flash(pub [u8; 0x8000]);

    /// A segment as tools/pack/pack.py builds the env one: SGI's header, the
    /// variables as NAME=VALUE strings, zero fill, and both balance words.
    pub fn env_segment(vars: &[&str]) -> Vec<u8> {
        let mut seg = vec![0u8; 0x3f0];
        seg[8..12].copy_from_slice(b"SHDR");
        seg[12..16].copy_from_slice(&0x3f0u32.to_be_bytes());
        seg[16..20].copy_from_slice(&[3, 4, 0, 0]);
        seg[20..23].copy_from_slice(b"env");
        seg[0x34..0x38].copy_from_slice(b"v1.0");
        let mut at = 0x40;
        for v in vars {
            seg[at..at + v.len()].copy_from_slice(v.as_bytes());
            at += v.len() + 1;
        }
        let sum = |b: &[u8]| {
            b.chunks(4).fold(0u32, |s, w| s.wrapping_add(u32::from_be_bytes(w.try_into().unwrap())))
        };
        let body = sum(&seg[0x40..0x3ec]);
        seg[0x3ec..].copy_from_slice(&body.wrapping_neg().to_be_bytes());
        let head = sum(&seg[..0x3c]);
        seg[0x3c..0x40].copy_from_slice(&head.wrapping_neg().to_be_bytes());
        seg
    }

    fn area(flash: &Flash) -> FlashArea {
        let start = flash.0.as_ptr() as usize;
        FlashArea::new(start, start + flash.0.len(), 0x100, flash.0.len())
    }

    #[test]
    fn finds_the_env_segment_the_packer_builds() {
        let mut flash = Flash([0xff; 0x8000]);
        let seg = env_segment(&["AutoLoad=No", "console=d"]);
        flash.0[0x4000 - 0x3000..][..0x3f0].copy_from_slice(&seg);
        let a = area(&flash);
        let found = find_segment(&a, b"env\0".as_ptr(), core::ptr::null());
        assert_eq!(found as usize - a.start, 0x1000);
        assert!(find_segment(&a, b"version\0".as_ptr(), core::ptr::null()).is_null());
        assert!(find_segment(&a, b"en\0".as_ptr(), core::ptr::null()).is_null());
    }

    #[test]
    fn a_bad_body_sum_makes_the_segment_unfindable() {
        let mut flash = Flash([0xff; 0x8000]);
        let mut seg = env_segment(&["console=d"]);
        seg[0x41] ^= 1;
        flash.0[..0x3f0].copy_from_slice(&seg);
        let a = area(&flash);
        assert!(!next_segment_header(&a, core::ptr::null()).is_null());
        assert!(find_segment(&a, b"env\0".as_ptr(), core::ptr::null()).is_null());
    }

    #[test]
    fn a_second_segment_follows_the_first_on_the_next_step() {
        let mut flash = Flash([0xff; 0x8000]);
        flash.0[..0x3f0].copy_from_slice(&env_segment(&[]));
        flash.0[0x400..0x7f0].copy_from_slice(&env_segment(&["a=b"]));
        let a = area(&flash);
        let first = find_segment(&a, b"env\0".as_ptr(), core::ptr::null());
        let second = find_segment(&a, b"env\0".as_ptr(), first);
        assert_eq!(second as usize - first as usize, 0x400);
        assert!(find_segment(&a, b"env\0".as_ptr(), second).is_null());
    }
}
