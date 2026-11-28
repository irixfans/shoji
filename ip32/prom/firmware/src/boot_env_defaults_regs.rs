//! Numbers of the boot-variable check: the device type it searches for, the volume header fields it reads beyond
//! the ones the volume header module names, the frame it keeps on the stack, and where the host model places the
//! path text its stand-in returns.

/// The configuration-tree type of a raw disk: the `rdisk` row of the ARC device table.
pub const TYPE_RDISK: u32 = 27;
/// Partition entries in a volume header.
pub const PARTITION_COUNT: u32 = 16;
/// The signed halfword at this offset of a volume header names the load partition.
pub const ROOT_PARTITION: u32 = 4;
/// The name at this offset of a volume header is the default boot file.
pub const BOOT_FILE: u32 = 8;

/// The frame, from the descriptor word: the value text, the device path and the volume header, 904 bytes. Stock keeps
/// the same four at its stack offsets 56, 60, 188 and 448.
pub const FRAME_DESCRIPTOR: u32 = 0;
pub const FRAME_VALUE: u32 = 4;
pub const FRAME_PATH: u32 = 132;
pub const FRAME_HEADER: u32 = 392;
pub const FRAME_WORDS: usize = 226;

/// The descriptor the host model's open returns.
pub const SIM_DESCRIPTOR: u32 = 2;
/// Where the host model's path builder puts its text.
pub const SIM_HINV_PATH: u32 = 0x81a5_0000;
/// Where the host model's environment values go, 0x100 apiece.
pub const SIM_ENV_VALUES: u32 = 0x81a5_1000;
