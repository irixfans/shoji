//! Every hardware address `post1` names, the one file with address literals.
//! Names follow the chips repository's CRIME and MACE register censuses.

pub const CRIME_BASE: u32 = 0xb400_0000;
/// CRIME identification: the low four bits are the revision.
pub const CRIME_ID: u32 = CRIME_BASE;
/// CRIME control (`CRM_CONTROL`); bit 0 is ECC checking.
pub const CRIME_CONTROL: u32 = CRIME_BASE + 0x008;
/// CRIME free-running timer.
pub const CRIME_TIMER: u32 = CRIME_BASE + 0x038;
/// Registers the diagnostic set-up clears (CPU error address and enables).
pub const CRIME_CPU_ERROR_ADDR: u32 = CRIME_BASE + 0x018;
pub const CRIME_CPU_ERROR_STAT: u32 = CRIME_BASE + 0x020;
pub const CRIME_CPU_ERROR_ENA: u32 = CRIME_BASE + 0x028;
pub const CRIME_MEM_ERROR_STAT: u32 = CRIME_BASE + 0x050;
/// CRIME memory controller control.
pub const CRIME_MC_CONTROL: u32 = CRIME_BASE + 0x200;
/// CRIME bank control, eight doublewords.
pub const CRIME_BANK_CONTROL: u32 = CRIME_BASE + 0x208;

/// The memory transfer engine's register window.
pub const MTE_BASE: u32 = 0xb500_0000;

/// MACE ISA ring base; the diagnostic writes zero to take the ISA bus out
/// of reset.
pub const MACE_ISA_RING_BASE: u32 = 0xbf31_0000;
/// MACE ISA miscellaneous register: bits 5:4 are the two lamps.
pub const MACE_ISA_MISC: u32 = MACE_ISA_RING_BASE + 8;
pub const ISA_MISC_LAMPS: u32 = 0x30;
/// MACE universal system timer.
pub const MACE_UST: u32 = 0xbf34_0000;

/// MACE UART ports: one byte per register, registers 0x100 apart, on the
/// last byte lane of each doubleword.
pub const UART_A_BASE: u32 = 0xbf39_0000;
pub const UART_B_BASE: u32 = 0xbf39_8000;

/// Cached and uncached views of low physical memory, and the part of an
/// address that is physical.
pub const KSEG0: u32 = 0x8000_0000;
pub const KSEG1: u32 = 0xa000_0000;
pub const PHYS_MASK: u32 = 0x1fff_ffff;

/// Physical address of the first memory bank, and the span the sizing probe
/// leaves 128 MB apart; 32 MB parts wrap inside the same window.
pub const BANK_PHYS: u32 = 0x4000_0000;
pub const BANK_STEP: u32 = 0x0800_0000;
pub const PROBE_FAR: u32 = 0x07ff_fff8;
pub const PROBE_MID: u32 = 0x01ff_fff8;
pub const PROBE_WRAP: u32 = 0x0200_0000;
/// TLB page mask for 16 MB pages.
pub const PAGE_MASK_16M: u32 = 0x01ff_e000;

/// Where the diagnostic runs and the flash range it is copied from.
pub const DIAG_RAM: u32 = 0xa000_4000;
pub const FLASH_SHIFT: u32 = match u32::from_str_radix(env!("FLASH_SHIFT"), 10) {
    Ok(v) => v,
    Err(_) => panic!("FLASH_SHIFT is not a number"),
};
pub const DIAG_FLASH: u32 = 0xbfc0_6fd0 + FLASH_SHIFT;
pub const DIAG_FLASH_END: u32 = 0xbfc0_9120 + FLASH_SHIFT;
/// The copy stub is written through the uncached alias and run cached.
pub const STUB_RAM: u32 = 0xa001_0000;
/// Where a compressed load map is unpacked: DRAM at 8 MB, below every address one loads.
pub const UNPACK_RAM: u32 = 0xa080_0000;
pub const STUB_RUN: u32 = 0x8001_0000;
/// The code range the loader's overlap test protects (SGI's copy loop).
pub const LOOP_LO: u32 = 0xbfc0_456c;
pub const LOOP_HI: u32 = 0xbfc0_4780;
/// The region the engine clears before the first-page test.
pub const CLEAR_ADDR: u32 = BANK_PHYS;

/// Data words, not addresses, kept here with the other literals.
pub const WORD_PATTERN: u32 = 0x5a5a_5a5a;
pub const ALL_ONES: u32 = 0xffff_ffff;
