//! Where SGI's heap keeps its state and its blocks, so that the pointers it
//! hands out and the stores it makes match the stock firmware's. Nothing else
//! may be linked over these words or over the block area.

/// First block of the circular list, last block, search start, next unused
/// byte of the bump area, and the alignment mask for DMA buffers.
pub const HEAP_HEAD: u32 = 0x8107_2120;
pub const HEAP_TAIL: u32 = 0x8107_2124;
pub const HEAP_ROVER: u32 = 0x8107_2128;
pub const HEAP_BUMP: u32 = 0x8107_212c;
pub const HEAP_ALIGN_MASK: u32 = 0x8107_2130;

/// The block area: `HEAP_SIZE` bytes from here.
pub const HEAP_BASE: u32 = 0x8107_3040;
