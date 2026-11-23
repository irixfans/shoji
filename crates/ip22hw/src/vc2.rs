//! VC2 video controller (VC2 specification 3.1). The firmware loads the video
//! timing and display-ID tables; this only switches the functions on.

use crate::backend::Backend;
use crate::rex3::{dcb, Rex3};

pub mod ireg {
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
pub fn write_ireg<B: Backend>(r: &mut Rex3<B>, idx: u8, val: u16) {
    r.dcb_write(INDEX | dcb::W3, (idx as u32) << 24 | (val as u32) << 8);
}

pub fn read_ireg<B: Backend>(r: &mut Rex3<B>, idx: u8) -> u16 {
    r.dcb_write(INDEX | dcb::W1, (idx as u32) << 24);
    // the register's two bytes are CRS 1 and 2
    let v = r.dcb_read(dcb::mode(dcb::VC2, 1, PROTOCOL | dcb::CRS_INC | dcb::W2));
    (v >> 16) as u16
}

/// Turn the timing, display-ID and cursor functions and the display on, and
/// the hardware cursor off (the engine draws a software one into the shadow).
pub fn enable_video<B: Backend>(r: &mut Rex3<B>) {
    let v = read_ireg(r, ireg::CONTROL);
    let on = v | ctrl::DISPLAY_ENABLE | ctrl::VIDEO_TIMING | ctrl::DID | ctrl::CURSOR_FUNC;
    write_ireg(r, ireg::CONTROL, on & !ctrl::CURSOR_ENABLE);
}
