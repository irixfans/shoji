//! Addresses the CRM display driver reads: the CRIME identifier and the render engine block the
//! driver names to the display operations as the device handle.

use crate::regs::CRIME_BASE;

/// The CRIME identification word's low half: 0xa0 is CRIME 1.0, 0xa1 the later part.
pub const CRIME_ID: u32 = CRIME_BASE + 4;
pub const CRIME_ID_REV_1_0: u32 = 0xa0;
pub const CRIME_ID_REV_1_1: u32 = 0xa1;

/// The render engine's registers; its address is the handle the driver passes to every display operation.
pub const RENDER_ENGINE_BASE: u32 = 0xb500_0000;
/// Bit 0 of this word tells Rev B from Rev C.
pub const RENDER_ENGINE_REVISION: u32 = RENDER_ENGINE_BASE + 0x400;
