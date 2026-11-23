//! Stock addresses the toolkit reads through `assets` or the system parameter block, and the high flag bits
//! of a window's flags: the one place such literals live.

/// The tagline's glyph index list, entry table and bitmaps.
pub const TAGLINE_INDEX: u32 = 0x8105_ffbc;
pub const TAGLINE_ENTRIES: u32 = 0x8105_ff24;
pub const TAGLINE_BITMAPS: u32 = 0x8105_fc90;
/// The icon object of each menu item, in menu order.
pub const MENU_ICONS: [u32; 6] = [0x8105_7498, 0x8105_78a0, 0x8105_7bd4, 0x8105_7f70, 0x8105_8320, 0x8105_8630];
/// The system parameter block's private vector table entry that builds the display device record.
pub const SPB_PRIVATE_VECTOR: u32 = 0xa000_1028;
/// The dialog kinds' icon table, and the return arrow and mark bitmaps.
pub const KIND_ICONS: u32 = 0x8105_f57c;
pub const RETURN_ARROW: u32 = 0x8105_f5b0;
pub const RETURN_MARK: u32 = 0x8105_f5c8;
/// Window flags: the dialog has buttons; a button is pressed.
pub const DF_HAS_BUTTONS: u32 = 0x2000_0000;
pub const DF_PRESSED: u32 = 0x1000_0000;
