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

/// RGB ramp 2 sits at colour-map addresses 0x1F00 to 0x1FFF, where NetBSD loads its 24-bit identity ramp.
pub const RAMP2: u16 = 0x1f00;

/// Colour map 0's revision register: bits 2:0 the map's revision, 6:4 the board revision, 7 an 8-bit board (above board revision 1).
pub fn revision<B: Block>(r: &mut Rex3<B>) -> Result<u8, Timeout> {
    r.wait_backend_idle()?;
    Ok((r.dcb_read(dcb::mode(dcb::CMAP0, CRS_REVISION, PROTOCOL | dcb::W1)) >> 24) as u8)
}

pub fn board_revision(reg: u8) -> u8 {
    reg >> 4 & 7
}

/// The frame buffer's planes, 8 or 24, where the register says; boards of revision 0 and 1 carry no depth bit and are told
/// apart by a write-and-read test of 12-bit pixels, which is not built (None).
pub fn planes(reg: u8) -> Option<u8> {
    (board_revision(reg) > 1).then(|| if reg & 0x80 != 0 { 8 } else { 24 })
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

/// Loads ramp 2 with entry `i` = (i, i, i), so 24-bit pixels reach the DAC unchanged. How the map applies the ramp address
/// to each channel is unknown (no colour map specification is held); NetBSD's expectation is all this rests on.
pub fn load_identity_ramp<B: Block>(r: &mut Rex3<B>) -> Result<(), Timeout> {
    for i in 0..=255u8 {
        set_entry(r, RAMP2 + i as u16, [i; 3])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_depth_bit_counts_only_above_board_revision_1() {
        assert_eq!((board_revision(0x32), planes(0x32)), (3, Some(24)));
        assert_eq!(planes(0xb2), Some(8));
        assert_eq!(planes(0x22), Some(24));
        assert_eq!(planes(0x82), None, "revision 0 carries no bit");
        assert_eq!(planes(0x92), None, "revision 1 carries no bit");
        assert_eq!(planes(0x02), None);
    }
}
