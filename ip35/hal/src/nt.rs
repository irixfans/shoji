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
    pub fn KeSetDmaIoCoherency(bits: u32);
    pub fn KeChangeColorPage(new: *mut c_void, old: *mut c_void, pfn: u32);
    pub fn KeSetCacheErrorRoutine(routine: unsafe extern "C" fn());
    pub fn KeUpdateSystemTime(trap_frame: *mut c_void, increment: u32);
    pub fn KeUpdateRunTime(trap_frame: *mut c_void);
    pub fn KeIpiInterrupt(trap_frame: *mut c_void);
    pub fn KeProfileInterrupt(trap_frame: *mut c_void);
    pub fn MmAllocateContiguousMemory(bytes: u32, highest_acceptable: u64) -> *mut c_void;
    pub fn MmFreeContiguousMemory(base: *mut c_void);
    pub fn MmUnmapIoSpace(base: *mut c_void, bytes: u32);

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

/// A node of the loader's copy of the ARC configuration tree (`CONFIGURATION_COMPONENT_DATA`,
/// NTDDK.H; the DDK does not declare it for drivers, so it is written out and its size checked).
#[repr(C)]
pub struct ConfigNode {
    pub parent: *mut ConfigNode,
    pub child: *mut ConfigNode,
    pub sibling: *mut ConfigNode,
    pub class: u32,
    pub typ: u32,
    pub flags: u32,
    pub version: u16,
    pub revision: u16,
    pub key: u32,
    pub affinity: u32,
    pub data_length: u32,
    pub identifier_length: u32,
    pub identifier: *mut u8,
    pub data: *mut u8,
}

/// `LoaderBlock->MemoryDescriptorListHead`, `RegistryLength`, `RegistryBase`, `ConfigurationRoot` and `SetupLoaderBlock`.
pub const LOADER_MEMORY_LIST: usize = 0x08;
pub const LOADER_REGISTRY_LENGTH: usize = 0x28;
pub const LOADER_REGISTRY_BASE: usize = 0x2c;
pub const LOADER_CONFIGURATION_ROOT: usize = 0x30;
pub const LOADER_SETUP_BLOCK: usize = 0x54;

#[cfg(target_pointer_width = "32")]
const _: () = assert!(core::mem::size_of::<ConfigNode>() == 4 * 3 + 0x24 + 4);
