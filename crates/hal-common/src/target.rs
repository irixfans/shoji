//! Target-only pieces every HAL image needs: the processor control region's address, the
//! kernel's `KeBugCheckEx`, a by-value `LARGE_INTEGER` and the stub macro.

/// The processor control region sits at a fixed address.
pub const PCR_BASE: usize = 0xffff_f000;
pub const IRQL_HIGH: u8 = 8;

extern "C" {
    pub fn KeBugCheckEx(code: u32, a: u32, b: u32, c: u32, d: u32);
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
