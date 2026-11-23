//! The word the console receive handler reads to know a debugger is attached.

/// The system parameter block's debug-block word, through the uncached view.
pub const SPB_DEBUG_BLOCK: u32 = 0xa000_1010;
