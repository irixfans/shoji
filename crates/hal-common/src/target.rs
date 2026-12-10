//! Target-only pieces every HAL image needs: the processor control region's address, the
//! kernel's `KeBugCheckEx` and `IoReportHalResourceUsage`, a by-value `LARGE_INTEGER` and the stub macro.

use core::ffi::c_void;

use crate::resources::{self, list_words, Range, MAX_RANGES};

/// The processor control region sits at a fixed address.
pub const PCR_BASE: usize = 0xffff_f000;
pub const IRQL_HIGH: u8 = 8;

extern "C" {
    pub fn KeBugCheckEx(code: u32, a: u32, b: u32, c: u32, d: u32);
    pub fn IoReportHalResourceUsage(name: *mut UnicodeString, raw: *mut c_void, translated: *mut c_void, size: u32);
}

/// The DDK's UNICODE_STRING, for the HAL's name.
#[repr(C)]
pub struct UnicodeString {
    pub length: u16,
    pub maximum_length: u16,
    pub buffer: *mut u16,
}

/// Creates `RESOURCEMAP\Hardware Abstraction Layer\<name>`, which winmsd's System tab reads the
/// HAL's name from, with no resources reported.
pub unsafe fn report_hal_name(name: &str) {
    report_hal_resources(name, &[]);
}

/// As [`report_hal_name`], also reporting the ranges the HAL owns (raw and translated lists alike,
/// as the ranges are CPU addresses). Returns false, reporting the name only, when there are more
/// than [`MAX_RANGES`].
pub unsafe fn report_hal_resources(name: &str, ranges: &[Range]) -> bool {
    let mut units = [0u16; 64];
    let n = crate::utf16_name(name, &mut units);
    let mut hal = UnicodeString { length: (2 * n) as u16, maximum_length: (2 * units.len()) as u16, buffer: units.as_mut_ptr() };
    let mut words = [0u32; list_words(MAX_RANGES)];
    let (used, ok) = match resources::build(ranges, &mut words) {
        Some(used) => (used, true),
        None => (1, false), // too many ranges: the empty list, Count 0
    };
    let list = words.as_mut_ptr() as *mut c_void;
    IoReportHalResourceUsage(&mut hal, list, list, (4 * used) as u32);
    ok
}

/// Stops the machine. The kernel's `KeBugCheckEx` does not say it never returns.
pub fn bug_check(code: u32, a: u32, b: u32, c: u32, d: u32) -> ! {
    unsafe { KeBugCheckEx(code, a, b, c, d) };
    loop {}
}

/// A LARGE_INTEGER returned by value: the caller passes a hidden result pointer, as the
/// Microsoft compiler's callers do.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LargeInt {
    pub low: u32,
    pub high: i32,
}

impl LargeInt {
    pub fn from_u64(v: u64) -> LargeInt {
        LargeInt { low: v as u32, high: (v >> 32) as i32 }
    }
    pub fn as_u64(self) -> u64 {
        (self.high as u32 as u64) << 32 | self.low as u64
    }
}

/// Defines exports that are not built yet. Each stops the machine with `$bugcheck` and its
/// ordinal as parameter 1, so a call is a clear bug check and not silent misbehaviour.
#[macro_export]
macro_rules! stubs {
    ($bugcheck:expr; $($name:ident = $ordinal:literal),* $(,)?) => {
        $(
            #[no_mangle]
            pub unsafe extern "C" fn $name() -> ! {
                $crate::target::bug_check($bugcheck, $ordinal, 0, 0, 0)
            }
        )*
    };
}
