//! What the kernel gives the HAL: structures generated from the DDK headers at build time,
//! the kernel imports the HAL uses, and the processor control region.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code)]

mod ddk {
    #![allow(unused_imports, clippy::all)]
    include!("../gen/ntddk.rs");
}
pub use ddk::*;

use core::ffi::c_void;

// Kernel exports. A data import's symbol is its import slot, which holds the variable's address.
extern "C" {
    pub fn KeSwapIrql(new: u8) -> u8;
    pub fn ExAllocatePool(pool_type: u32, bytes: u32) -> *mut c_void;
    pub fn KeUpdateSystemTime(trap_frame: *mut c_void, increment: u32);
    pub fn KeProfileInterrupt(trap_frame: *mut c_void);
    pub fn KeSetTimeIncrement(max: u32, min: u32);
    pub fn KeChangeColorPage(new: *mut c_void, old: *mut c_void, pfn: u32);
    pub fn KeSetCacheErrorRoutine(routine: unsafe extern "C" fn());
    pub fn MmGetPhysicalAddress(va: *mut c_void) -> LargeInt;
    /// `highest` is the PHYSICAL_ADDRESS argument, passed in a2:a3 like any 64-bit value.
    pub fn MmAllocateContiguousMemory(bytes: u32, highest: u64) -> *mut c_void;
    pub fn MmFreeContiguousMemory(va: *mut c_void);

    pub static KeNumberTbEntries: *mut u32;
    pub static KeNumberProcessIds: *mut u32;
    pub static HalDispatchTable: *mut HAL_DISPATCH;
}

/// Stops the machine. The generated KeBugCheckEx does not say it never returns.
pub fn bug_check(code: u32, a: u32, b: u32, c: u32, d: u32) -> ! {
    unsafe { KeBugCheckEx(code, a, b, c, d) };
    loop {}
}

/// A LARGE_INTEGER returned by value: the caller passes a hidden result pointer, as the
/// Microsoft compiler's callers do.
#[repr(C, align(8))]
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

/// The processor control region sits at a fixed address.
pub const PCR_BASE: usize = 0xffff_f000;

pub fn pcr() -> &'static mut _KPCR {
    unsafe { &mut *(PCR_BASE as *mut _KPCR) }
}

pub const IRQL_HIGH: u8 = 8;

/// Layout checks against the DDK's own KPCR: the offsets the design relies on.
#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::offset_of;
    assert!(offset_of!(_KPCR, InterruptRoutine) == 0x004);
    assert!(offset_of!(_KPCR, FirstLevelDcacheSize) == 0x484);
    assert!(offset_of!(_KPCR, Prcb) == 0x4a4);
    assert!(offset_of!(_KPCR, DcacheFillSize) == 0x4b0);
    assert!(offset_of!(_KPCR, StallScaleFactor) == 0x4cc);
    assert!(offset_of!(_KPCR, DataBusError) == 0x4d4);
    assert!(offset_of!(_KPCR, IrqlMask) == 0x4e0);
    assert!(offset_of!(_KPCR, IrqlTable) == 0x500);
    assert!(offset_of!(_KPCR, AlignedCachePolicy) == 0x518);
    assert!(offset_of!(_KPCR, HalReserved) == 0x560);
};
