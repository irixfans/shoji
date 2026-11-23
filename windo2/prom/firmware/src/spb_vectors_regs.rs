//! Where the system parameter block and the ARCS vectors live, through the uncached view.

pub const SPB_BASE: u32 = 0xa000_1000;
pub const FIRMWARE_VECTOR_BASE: u32 = 0xa000_1800;
pub const PRIVATE_VECTOR_BASE: u32 = 0xa000_1c00;
