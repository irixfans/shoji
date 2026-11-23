//! Where the uncached tile pool lives and how big its tiles are.

/// The first tile, in the uncached view of memory (physical 0x01100000).
pub const POOL_BASE: u32 = 0xa110_0000;
/// Every tile is 64 KiB and the first tile's link is stored in the second.
pub const TILE_BYTES: u32 = 0x1_0000;
/// How many tiles `dma_tile_pool_init` chains.
pub const TILE_COUNT: u32 = 21;
/// CRIME's memory-control register, cleared (as a doubleword) whenever a tile is given back.
pub const CRIME_MEM_CONTROL: u32 = crate::regs::CRIME_MC_CONTROL;
