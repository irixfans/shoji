//! Where the terminal's bitmap data sits in the stock segment (stock run-time addresses; the bytes
//! come from the user's image through `assets`).

/// The four glyph fonts: bitmap base, entry table, line height, descent.
pub const FONT_TABLE: [(u32, u32, u16, u16); 4] = [
    (0x8105_b970, 0x8105_ca0c, 17, 4),
    (0x8105_cffc, 0x8105_d054, 20, 4),
    (0x8105_d08c, 0x8105_dfec, 23, 5),
    (0x8105_e2e4, 0x8105_ea08, 14, 3),
];

/// The logo's run-length data, 494 by 237 pixels.
pub const LOGO_ADDR: u32 = 0x8105_ed10;
pub const LOGO_W: u32 = 494;
pub const LOGO_H: u32 = 237;
