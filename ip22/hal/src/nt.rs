//! What the kernel gives the HAL: structures generated from the DDK headers at build time by
//! `nt-bindings`, the kernel imports the HAL uses, and the processor control region.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code)]

use core::ffi::c_void;

pub use hal_common::target::*;
pub use nt_bindings::hal::*;

// Kernel exports the DDK headers do not declare. Functions import through generated thunks;
// data imports go through the import address table, so the symbol is the slot, which holds the
// variable's address.
extern "C" {
    pub fn KeSwapIrql(new: u8) -> u8;
    pub fn KeSetTimeIncrement(max: u32, min: u32);
    pub fn KeUpdateSystemTime(trap_frame: *mut c_void, increment: u32);
    pub fn KeProfileInterrupt(trap_frame: *mut c_void);
    pub fn KeChangeColorPage(new: *mut c_void, old: *mut c_void, pfn: u32);
    pub fn KeSetCacheErrorRoutine(routine: unsafe extern "C" fn());
    pub fn MmAllocateContiguousMemory(bytes: u32, highest: u64) -> *mut c_void;
    pub fn MmFreeContiguousMemory(va: *mut c_void);

    pub static KeNumberTbEntries: *mut u32;
    pub static KeNumberProcessIds: *mut u32;
    pub static HalDispatchTable: *mut HAL_DISPATCH;
}

pub fn pcr() -> &'static mut _KPCR {
    unsafe { &mut *(PCR_BASE as *mut _KPCR) }
}

/// Layout checks against the DDK's own KPCR: the offsets the design relies on.
#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::offset_of;
    assert!(offset_of!(_KPCR, InterruptRoutine) == 0x004);
    assert!(offset_of!(_KPCR, FirstLevelDcacheSize) == 0x484);
    assert!(offset_of!(_KPCR, SecondLevelDcacheSize) == 0x494);
    assert!(offset_of!(_KPCR, Prcb) == 0x4a4);
    assert!(offset_of!(_KPCR, DcacheFillSize) == 0x4b0);
    assert!(offset_of!(_KPCR, StallScaleFactor) == 0x4cc);
    assert!(offset_of!(_KPCR, DataBusError) == 0x4d4);
    assert!(offset_of!(_KPCR, IrqlMask) == 0x4e0);
    assert!(offset_of!(_KPCR, IrqlTable) == 0x500);
    assert!(offset_of!(_KPCR, AlignedCachePolicy) == 0x518);
    assert!(offset_of!(_KPCR, HalReserved) == 0x560);
};
