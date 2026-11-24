//! Finds the flash segment named `version` and the text after its `VSEGOK` marker.

use crate::flash_segment_find::{FLASH_AREA, FlashArea, next_segment_header};

// 0x810499d8, 0x810499e0, 0x810499e8, 0x810499f4
const SEGMENT_NAME: &[u8] = b"version\0";
const MARKER: &[u8] = b"VSEGOK\0";
const IMPOSSIBLE: &[u8] = b"IMPOSSIBLE\0";
const SOURCE_FILE: &[u8] = b"IP32k.c\0";

/// Flash bytes after a segment's header the marker may start in.
const SCAN_BYTES: usize = 0x400;
const HEADER_LEN: usize = 0x40;
const NAME_AT: usize = 0x14;
/// The text starts this many bytes after the marker: the marker, its zero byte and a pad byte.
const TEXT_AFTER_MARKER: usize = 8;

/// The address of the version text, 8 bytes past the marker. An assertion stops it when there
/// is no version segment or no marker in its first 0x400 bytes.
pub fn fw_version_segment_fn_003fa4() -> u32 {
    find_in(&FLASH_AREA) as usize as u32
}

fn find_in(area: &FlashArea) -> *const u8 {
    let mut seg = next_segment_header(area, core::ptr::null());
    while !seg.is_null() {
        if strcmp(unsafe { seg.add(NAME_AT) }, SEGMENT_NAME.as_ptr()) == 0 {
            for i in 0..SCAN_BYTES {
                let at = unsafe { seg.add(HEADER_LEN + i) };
                if strcmp(at, MARKER.as_ptr()) == 0 {
                    return unsafe { at.add(TEXT_AFTER_MARKER) };
                }
            }
            assert_fail(IMPOSSIBLE.as_ptr(), SOURCE_FILE.as_ptr(), 0x5c6);
        }
        seg = next_segment_header(area, seg);
    }
    assert_fail(IMPOSSIBLE.as_ptr(), SOURCE_FILE.as_ptr(), 0x5c9)
}

#[cfg(not(test))]
use crate::libc_string_mem::strcmp;

#[cfg(not(test))]
fn assert_fail(expr: *const u8, file: *const u8, line: u32) -> ! {
    crate::assert_panic::assert_fail(expr, file, line);
    crate::halt()
}

#[cfg(test)]
fn strcmp(a: *const u8, b: *const u8) -> i32 {
    let (mut a, mut b) = (a, b);
    loop {
        let (x, y) = unsafe { (*a, *b) };
        if x != y {
            return i32::from(x) - i32::from(y);
        }
        if x == 0 {
            return 0;
        }
        a = unsafe { a.add(1) };
        b = unsafe { b.add(1) };
    }
}

#[cfg(test)]
fn assert_fail(_expr: *const u8, _file: *const u8, line: u32) -> ! {
    panic!("assertion at line {line:#x}");
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/version_segment_stock.txt");

    #[repr(align(256))]
    struct Flash([u8; 0x800]);

    /// The finder on each image SGI's was run on: where the text starts, or the assertion line.
    #[test]
    fn finds_what_the_stock_finder_finds() {
        let mut cases = 0;
        let (mut name, mut image) = ("", vec![]);
        for line in FIXTURE.lines() {
            let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
            match key {
                "CASE" => name = rest,
                "IMAGE" => image = (0..rest.len() / 2).map(|i| u8::from_str_radix(&rest[2 * i..2 * i + 2], 16).unwrap()).collect(),
                "RESULT" => {
                    let mut flash = Flash([0; 0x800]);
                    flash.0.copy_from_slice(&image);
                    let start = flash.0.as_ptr() as usize;
                    let area = FlashArea::new(start, start + 0x800, 0x100, 0x800);
                    let got = match std::panic::catch_unwind(|| find_in(&area) as usize - start) {
                        Ok(offset) => format!("at {offset:#x}"),
                        Err(e) => format!("assert {}", e.downcast_ref::<String>().unwrap().rsplit(' ').next().unwrap()),
                    };
                    assert_eq!(got, rest, "case {name}");
                    cases += 1;
                }
                _ => {}
            }
        }
        assert_eq!(cases, 14);
    }
}
