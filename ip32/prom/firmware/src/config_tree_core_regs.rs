//! Addresses the ARCS modules read: the system parameter block's words, and the model's
//! memory layout for host tests.

/// The system parameter block, uncached view (version and revision halfwords, restart block,
/// firmware vector pointer).
pub const SPB_VERSION: u32 = crate::spb_vectors_regs::SPB_BASE + 8;
pub const SPB_REVISION: u32 = crate::spb_vectors_regs::SPB_BASE + 10;
pub const SPB_RESTART_BLOCK: u32 = crate::spb_vectors_regs::SPB_BASE + 12;
pub const SPB_FIRMWARE_VECTOR: u32 = crate::spb_vectors_regs::SPB_BASE + 32;

/// Host tests: physical-address mask for the RAM model, where the model's heap starts, and
/// where it keeps copies of the firmware's constant strings.
pub const SIM_PHYS_MASK: u32 = 0x1fff_ffff;
pub const SIM_HEAP_BASE: u32 = 0x8140_0000;
pub const SIM_STRING_BASE: u32 = 0x8180_0000;
pub const SIM_FUNCTION_BASE: u32 = 0x8190_0000;
pub const SIM_TEMPLATE: u32 = 0x81a0_0000;
pub const SIM_STATIC_BASE: u32 = 0x81a1_0000;
pub const SIM_STACK: u32 = 0x81a2_0000;
/// Host tests: the ranges of the model's RAM the recorded fixtures compare, and the CRC-32 polynomial
/// of their long change lists.
pub const SIM_WATCHED: [(u32, u32); 4] =
    [(0x8140_0000, 0x8144_0000), (0xa000_1000, 0xa000_1200), (0x81a4_0000, 0x81a4_1000), (0x81a5_0000, 0x81a6_0000)];
pub const CRC32_POLYNOMIAL: u32 = 0xedb8_8320;
