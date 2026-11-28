//! VC2 video controller (VC2 specification 3.1). The firmware loads the video
//! timing and display-ID tables; this switches the functions on and drives the hardware cursor.
//! The cursor follows the newport repository's `devices/vc2/README.md` at `8c9cb56`.

use mmio::Block;
use crate::rex3::{dcb, reg, Rex3, Timeout};

pub mod ireg {
    pub const CURSOR_ENTRY: u8 = 1;
    pub const CURSOR_X: u8 = 2;
    pub const CURSOR_Y: u8 = 3;
    pub const RAM_ADDR: u8 = 7;
    pub const CONTROL: u8 = 0x10;
}

pub mod ctrl {
    pub const DISPLAY_ENABLE: u16 = 1 << 1;
    pub const VIDEO_TIMING: u16 = 1 << 2;
    pub const DID: u16 = 1 << 3;
    pub const CURSOR_FUNC: u16 = 1 << 4;
    pub const CURSOR_ENABLE: u16 = 1 << 7;
}

const PROTOCOL: u32 = dcb::ASYNC_ACK | dcb::cycles(1, 1, 0);
const INDEX: u32 = dcb::mode(dcb::VC2, 0, PROTOCOL | dcb::CRS_INC);

/// Index byte, then the 16-bit value, in one three-byte transfer.
pub fn write_ireg<B: Block>(r: &mut Rex3<B>, idx: u8, val: u16) {
    r.dcb_write(INDEX | dcb::W3, (idx as u32) << 24 | (val as u32) << 8);
}

pub fn read_ireg<B: Block>(r: &mut Rex3<B>, idx: u8) -> u16 {
    r.dcb_write(INDEX | dcb::W1, (idx as u32) << 24);
    // the register's two bytes are CRS 1 and 2
    let v = r.dcb_read(dcb::mode(dcb::VC2, 1, PROTOCOL | dcb::CRS_INC | dcb::W2));
    (v >> 16) as u16
}

/// Turn the timing, display-ID and cursor functions and the display on, and
/// the cursor display off until a driver loads a glyph.
pub fn enable_video<B: Block>(r: &mut Rex3<B>) {
    let v = read_ireg(r, ireg::CONTROL);
    let on = v | ctrl::DISPLAY_ENABLE | ctrl::VIDEO_TIMING | ctrl::DID | ctrl::CURSOR_FUNC;
    write_ireg(r, ireg::CONTROL, on & !ctrl::CURSOR_ENABLE);
}

/// The cursor glyph's word address in VC2 RAM, and its size: 32 x 32 pixels in two bit planes, 64 words each.
pub const GLYPH_ADDR: u16 = 0x500;
pub const GLYPH_WORDS: usize = 128;
/// Added to a glyph's top left for the position registers. IRIX uses 29 on every board; the true X origin on board
/// revision 3 is unknown (Linux: 21).
pub const ORIGIN_X: i32 = 29;
pub const ORIGIN_Y: i32 = 31;

/// One halfword of RAM a store: CRS 3, no auto-increment.
const RAM: u32 = dcb::mode(dcb::VC2, 3, PROTOCOL | dcb::W2);
/// The display bus is checked for room every this many RAM words.
const WORDS_PER_WAIT: usize = 16;

/// Writes `glyph` (plane 0 then plane 1, row `r` of a plane at words `2r` and `2r + 1`, column 0 in bit 15) to RAM
/// at [`GLYPH_ADDR`] and points the cursor at it. The cursor should be off.
pub fn load_glyph<B: Block>(r: &mut Rex3<B>, glyph: &[u16; GLYPH_WORDS]) -> Result<(), Timeout> {
    write_ireg(r, ireg::RAM_ADDR, GLYPH_ADDR);
    r.wait_backend_idle()?;
    r.set(reg::DCBMODE, RAM);
    for (i, &w) in glyph.iter().enumerate() {
        if i != 0 && i % WORDS_PER_WAIT == 0 {
            r.wait_backend_idle()?;
        }
        r.set(reg::DCBDATA0, r.lanes.word((w as u32) << 16));
    }
    r.wait_backend_idle()?;
    write_ireg(r, ireg::CURSOR_ENTRY, GLYPH_ADDR);
    Ok(())
}

/// The glyph's top left, in position-register units. Written X then Y: the pair takes effect at the next vertical blank.
pub fn set_position<B: Block>(r: &mut Rex3<B>, x: u16, y: u16) {
    write_ireg(r, ireg::CURSOR_X, x);
    write_ireg(r, ireg::CURSOR_Y, y);
}

/// Switches the cursor function and display together, as the IRIX X server does, leaving the other control bits.
pub fn set_cursor<B: Block>(r: &mut Rex3<B>, on: bool) -> Result<(), Timeout> {
    r.wait_backend_idle()?;
    let v = read_ireg(r, ireg::CONTROL);
    let on_bits = ctrl::CURSOR_FUNC | ctrl::CURSOR_ENABLE;
    write_ireg(r, ireg::CONTROL, if on { v | on_bits } else { v & !on_bits });
    Ok(())
}
