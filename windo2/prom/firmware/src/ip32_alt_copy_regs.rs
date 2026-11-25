//! Constants of the older platform-file copy: the real-time clock bytes it touches, the CRIME bank
//! registers, the clock-rate table and the component templates.

/// Register A (divider and bank select) and the extended registers of the clock chip, as indexes into the
/// ISA window; register 0x0c carries the interrupt request flag.
pub const RTC_STATUS: u32 = 0x0c;
pub const REQUEST_FLAG: u8 = 0x80;
pub const BANK_SELECT: u8 = 0x10;

/// Power-key flags in extended control A, and the bit that drops the supply.
pub const POWER_FLAGS: u8 = 0x03;
pub const POWER_KEY: u8 = 0x01;
pub const POWER_PIN_OFF: u8 = 0x08;

/// How long the power-off path waits between its steps, in microseconds.
pub const POWER_WAIT_US: u32 = 1_000_000;

/// Bit 0 of the MACE ISA ring's miscellaneous word, and its two lamp bits.
pub const MISC_BIT0: u32 = 1;
pub const MISC_LAMPS: u32 = 0x30;

/// Bytes the flash takes before it must be given time to finish a program cycle, and the spin count
/// before the read-back (SGI's older copy spins for 4, the table-driven writer for 0x800).
pub const PAGE_BYTES: u32 = 0x100;
pub const PAGE_SPIN: u32 = 4;

/// CRIME's timer rate in Hz, truncated: scales Count per tick to Count per second.
pub const TIMER_HZ: u32 = 66_666_500;
/// A measured rate this far above the table's last entry is returned unrounded.
pub const BEYOND_TABLE: i32 = 3_999_745;

/// The Count rates of known CPU clocks in Hz: the shorter table of this copy.
pub const KNOWN_RATES: [i32; 29] = [
    1_000_000, 2_000_000, 4_000_000, 8_000_000, 12_000_000, 16_000_000, 20_000_000, 25_000_000, 30_000_000,
    33_000_000, 36_000_000, 40_000_000, 50_000_000, 66_666_000, 75_000_000, 87_370_000, 90_000_000, 97_500_000,
    100_000_000, 112_500_000, 120_000_000, 125_000_000, 137_500_000, 150_000_000, 162_500_000, 175_000_000,
    200_000_000, 212_500_000, 225_000_000,
];

/// PRId family numbers (bits 15:8) the identifier tables know.
pub const FAMILY_R4400: u32 = 0x04;
pub const FAMILY_R10000: u32 = 0x09;
pub const FAMILY_R12000: u32 = 0x0e;
pub const FAMILY_R4600: u32 = 0x20;
pub const FAMILY_R4700: u32 = 0x21;
pub const FAMILY_R5000: u32 = 0x23;
pub const FAMILY_RM7000: u32 = 0x27;

/// Component classes and types of the nodes this copy builds, and the version word every template carries.
pub const CLASS_SYSTEM: u32 = 0;
pub const CLASS_PROCESSOR: u32 = 1;
pub const CLASS_CACHE: u32 = 2;
pub const CLASS_MEMORY: u32 = 3;
pub const TYPE_SYSTEM: u32 = 0;
pub const TYPE_CPU: u32 = 1;
pub const TYPE_FPU: u32 = 2;
pub const TYPE_PRIMARY_ICACHE: u32 = 3;
pub const TYPE_PRIMARY_DCACHE: u32 = 4;
pub const TYPE_SECONDARY_CACHE: u32 = 7;
pub const TYPE_MEMORY: u32 = 9;
pub const VERSION_REVISION: u32 = 1 << 16 | 10;

/// Pages and bytes: the first free range starts at page 2, memory is limited to 256 MB, a bank of 128 MB parts
/// has bit 8 of its register set.
pub const PAGE_SHIFT: u32 = 12;
pub const FREE_MEMORY_LIMIT: i32 = 0x1000_0000;
pub const BANK_128MB: u32 = 0x100;
pub const MB: u32 = 1 << 20;

/// The firmware's own ranges in physical memory: permanent (type 7) where this copy puts it when the PROM started
/// cold, and the temporary range (type 6) above it. A first start marks a zero-length permanent range instead.
pub const FIRMWARE_PERMANENT_BASE: u32 = 0x40_0000;
pub const FIRMWARE_PERMANENT_PAGES: u32 = 0x80;
pub const FIRMWARE_TEMPORARY_BASE: u32 = 0x48_0000;
pub const FIRMWARE_TEMPORARY_PAGES: u32 = 0xf80;
pub const FREE_MEMORY: u32 = 3;
pub const FIRMWARE_PERMANENT: u32 = 7;
pub const FIRMWARE_TEMPORARY: u32 = 6;

/// A segment header's name and body, and how far the version body is searched for its marker.
pub const SEGMENT_NAME: u32 = 0x14;
pub const SEGMENT_BODY: u32 = 0x40;
pub const MARKER_SEARCH: u32 = 0x400;
pub const MARKER_PAYLOAD: u32 = 8;
