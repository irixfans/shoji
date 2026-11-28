//! The colour maps, one 13-bit-addressed 8-bit-per-channel table behind each
//! XMAP9 column. With the mode's colour map base 0, 8-bit index `n` is entry `n`.

use mmio::Block;
use crate::rex3::{dcb, Rex3, Timeout};

const PROTOCOL: u32 = dcb::cycles(1, 1, 4);

/// Colour map CRS: address low, address high, palette data.
const CRS_ADDR: u32 = 0;
const CRS_PALETTE: u32 = 2;
const CRS_REVISION: u32 = 6;

/// The cursor's four colour-map entries start here ([`crate::xmap9::CURSOR_CMAP_MSB`] shifted left by 5); code 0 is transparent.
pub const CURSOR_BASE: u16 = (crate::xmap9::CURSOR_CMAP_MSB as u16) << 5;

/// The board revision, bits 6:4 of colour map 0's revision register.
pub fn board_revision<B: Block>(r: &mut Rex3<B>) -> Result<u8, Timeout> {
    r.wait_backend_idle()?;
    Ok((r.dcb_read(dcb::mode(dcb::CMAP0, CRS_REVISION, PROTOCOL | dcb::W1)) >> 24) as u8 >> 4 & 7)
}

/// Both maps get the same entry. The address goes out low byte first, which
/// SWAP_ENDIAN does for a halfword held in the top of the word; red, green and
/// blue then go to the palette register in one three-byte transfer.
pub fn set_entry<B: Block>(r: &mut Rex3<B>, index: u16, rgb: [u8; 3]) -> Result<(), Timeout> {
    r.wait_backend_idle()?;
    r.dcb_write(
        dcb::mode(dcb::CMAP_ALL, CRS_ADDR, PROTOCOL | dcb::SWAP_ENDIAN | dcb::CRS_INC | dcb::W2),
        (index as u32) << 16,
    );
    r.dcb_write(
        dcb::mode(dcb::CMAP_ALL, CRS_PALETTE, PROTOCOL | dcb::W3),
        (rgb[0] as u32) << 24 | (rgb[1] as u32) << 16 | (rgb[2] as u32) << 8,
    );
    Ok(())
}
