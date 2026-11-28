//! The CRIME memory transfer engine's register window.

pub const MTE_BASE: u32 = 0xb500_0000;
/// The engine's own page table; the clear loop uses 16 doubleword slots at +0x700.
pub const MTE_TLB: u32 = MTE_BASE + 0x1000;
/// The fill's byte mask (all ones) and the value written (0).
pub const MTE_BYTE_MASK: u32 = MTE_BASE + 0x3008;
pub const MTE_FILL_VALUE: u32 = MTE_BASE + 0x3018;
pub const MTE_DST_START: u32 = MTE_BASE + 0x3030;
pub const MTE_DST_END: u32 = MTE_BASE + 0x3038;
pub const MTE_COMMAND: u32 = MTE_BASE + 0x3800;
pub const MTE_STATUS: u32 = MTE_BASE + 0x4000;
