//! Address masks and limits of the program loader.

/// Physical part of a KSEG0/KSEG1 address.
pub const PHYSICAL_MASK: u32 = 0x1fff_ffff;
/// Cached view: the bit that makes a physical address a KSEG0 one.
pub const KSEG0_BIT: u32 = 0x8000_0000;
/// Size of a 4 KiB page, in bits of shift.
pub const PAGE_SHIFT: u32 = 12;
pub const PAGE_MASK: u32 = 0xffff_f000;

/// Host tests: where the model keeps the firmware's buffers and the stack frames of the loaders.
pub const SIM_BUFFER_BASE: u32 = 0x81c0_0000;
pub const SIM_FRAME_BASE: u32 = 0x81e0_0000;
