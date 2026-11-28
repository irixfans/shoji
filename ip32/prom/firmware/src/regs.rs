//! Every hardware address the firmware names, the one file with address literals.

pub const CRIME_BASE: u32 = 0xb400_0000;

/// Cached and uncached views of low physical memory.
pub const KSEG0: u32 = 0x8000_0000;
pub const KSEG1: u32 = 0xa000_0000;

/// What `cache_wb_inval` keeps of an address before it forces the cached view.
pub const CACHE_ADDR_MASK: u32 = 0x5fff_ffff;

/// PRId bits 15:8 and the R5000's second part number.
pub const PRID_RM5200: u32 = 0x2800;
pub const PRID_R5000: u32 = 0x2300;
pub const FAMILY_R10000: u32 = 0x09;
pub const FAMILY_R12000: u32 = 0x0e;

/// CRIME control and the first memory-bank register, read to push earlier
/// writes out to the chips (`sync_bus`).
pub const CRIME_CONTROL: u32 = CRIME_BASE + 0x008;
pub const CRIME_MC_CONTROL: u32 = CRIME_BASE + 0x200;

/// MACE ISA ring: the miscellaneous register holds the two lamps (bits 5:4).
pub const MACE_ISA_RING_BASE: u32 = 0xbf31_0000;
pub const MACE_ISA_MISC: u32 = MACE_ISA_RING_BASE + 8;
pub const ISA_MISC_LAMPS: u32 = 0x30;

/// The ISA window's registers sit one byte per 0x100 bytes on the last byte
/// lane: register n of the real-time clock chip and the chips beside it.
pub const ISA_WINDOW: u32 = 0xbf3a_0007;
pub const ISA_REG_STRIDE: u32 = 0x100;
/// The registers `isa_setup` changes, as indexes into the window.
pub const ISA_REG_A: u32 = 0x0a;
pub const ISA_REG_B: u32 = 0x4a;
pub const ISA_REG_C: u32 = 0x4b;

/// The zeroed range at entry (uncached alias) and the stack top.
pub const ZERO_START: u32 = 0xa105_ffe0;
pub const ZERO_END: u32 = 0xa13f_ffc0;
pub const STACK_TOP: u32 = 0xa13f_c000;
pub const HEAP_END: u32 = 0xa140_0000;

/// Status bit 22: boot exception vectors.
pub const STATUS_BEV: u32 = 1 << 22;

/// MACE universal system timer.
pub const MACE_UST: u32 = 0xbf34_0000;

/// The four exception vectors in low memory, the words of the system
/// parameter block that name the firmware's handlers, and the span of vector
/// code that is flushed out of the data cache after it is written.
pub const VECTOR_UTLB: u32 = 0x8000_0000;
pub const VECTOR_XTLB: u32 = 0x8000_0080;
pub const VECTOR_CACHE_ERROR: u32 = 0x8000_0100;
pub const VECTOR_GENERAL: u32 = 0x8000_0180;
pub const VECTOR_FLUSH_LEN: u32 = 0x1c0;
/// The system parameter block's general-exception and TLB-miss handler words.
pub const SPB_GE_VECTOR: u32 = 0x8000_1014;
pub const SPB_UTLB_VECTOR: u32 = 0x8000_1018;
pub const SPB_VECTORS_LEN: u32 = 0x80;

/// The system parameter block's pointer to the firmware vector, and the vector entries the first
/// stage's flash routines replace once the firmware is up. Each routine passes its own reason
/// code to the first stage: slot 3 (Halt) is 0xbfc0161c with reason 3, slot 7 (EnterInteractiveMode)
/// is 0xbfc015f0 with reason 2.
pub const SPB_FIRMWARE_VECTOR: u32 = 0xa000_1020;
pub const FWV_HALT: u32 = 0x0c;
pub const FWV_POWER_DOWN: u32 = 0x10;
pub const FWV_RESTART: u32 = 0x14;
pub const FWV_REBOOT: u32 = 0x18;
pub const FWV_ENTER_INTERACTIVE: u32 = 0x1c;
/// How far up the flash the first stage sits: 0, but for the little-endian loader of the dual-order image.
pub const FLASH_SHIFT: u32 = match u32::from_str_radix(env!("FLASH_SHIFT"), 10) {
    Ok(v) => v,
    Err(_) => panic!("FLASH_SHIFT is not a number"),
};
pub const FLASH_ROUTINE_2: u32 = 0xbfc0_15f0 + FLASH_SHIFT;
pub const FLASH_ROUTINE_3: u32 = 0xbfc0_161c + FLASH_SHIFT;
pub const FLASH_ROUTINE_4: u32 = 0xbfc0_1648 + FLASH_SHIFT;
pub const FLASH_ROUTINE_5: u32 = 0xbfc0_1674 + FLASH_SHIFT;
pub const FLASH_ROUTINE_6: u32 = 0xbfc0_16a0 + FLASH_SHIFT;

/// MACE audio block: bit 1 of the first doubleword says a codec is present.
pub const MACE_AUDIO: u32 = 0xbf30_0000;
pub const AUDIO_PRESENT: u64 = 2;

/// The memory the clear loop starts at, and what it leaves alone at the top
/// of the first 256 MB.
pub const CLEAR_START: u32 = 0x4140_0000;
pub const CLEAR_RESERVE: u32 = 0x0140_0000;
