//! Fixed addresses the memory commands name.

/// The flash window in the uncached view: an access that touches `FLASH_BASE` or above and starts
/// below `FLASH_LIMIT` is refused by `set_memory`.
pub const FLASH_BASE: u32 = 0xbfc0_0000;
pub const FLASH_LIMIT: u32 = 0xbfc7_0001;

/// Where `dump` starts the first time it runs, with no address given.
pub const DUMP_DEFAULT_ADDRESS: u32 = 0x8000_0000;

/// Where SGI's region table and driver sit. A host pointer does not fit the 32-bit words the file
/// entry and the node keep, so the host tests store these instead.
pub const HOST_REGION_ADDRESS: u32 = 0x8105_8790;
pub const HOST_DRIVER_ADDRESS: u32 = 0x8101_6230;
