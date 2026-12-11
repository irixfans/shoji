//! The pixel formats the display can be set to: the 8-bit colour index the firmware leaves, and on an XL24 board 24-bit RGB.
//! REX3 specification 3.10 for the host pixel; XMAP9 specification table 3f for the mode entry; the choices follow the
//! newport repository's `devices/xmap9/README.md` (the ide diagnostics' `rgb24` visual and NetBSD's 24-bit setup).

use crate::rex3::{drawmode0 as dm0, drawmode1 as dm1};
use crate::{xmap9, HOST_DRAWMODE1};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// 8-bit colour index through colour map 0.
    Ci8,
    /// 24-bit RGB on a 24-plane board, in a 32-bit word per pixel.
    Rgb24,
}

impl Depth {
    /// Bits per pixel as NT's mode table counts them.
    pub const fn bits_per_pixel(self) -> u32 {
        match self {
            Depth::Ci8 => 8,
            Depth::Rgb24 => 32,
        }
    }

    pub const fn from_bits(bits: u32) -> Option<Depth> {
        match bits {
            8 => Some(Depth::Ci8),
            32 => Some(Depth::Rgb24),
            _ => None,
        }
    }

    /// The XMAP9 mode-table entry every display ID gets.
    pub const fn xmap_mode(self) -> u32 {
        match self {
            Depth::Ci8 => xmap9::MODE_CI8,
            Depth::Rgb24 => xmap9::MODE_RGB24,
        }
    }

    pub const fn wrmask(self) -> u32 {
        match self {
            Depth::Ci8 => 0xffff_ffff,
            Depth::Rgb24 => 0x00ff_ffff,
        }
    }

    /// `DRAWMODE1` for host pixel writes. RWPACKED stays off: a 32-bit pixel is one word anyway.
    pub const fn host_drawmode1(self) -> u32 {
        match self {
            Depth::Ci8 => HOST_DRAWMODE1,
            Depth::Rgb24 => {
                dm1::PLANES_RGB_CI | dm1::DRAW_DEPTH_24 | dm1::HOST_DEPTH_32 | dm1::RGBMODE | dm1::COMPARE_ALL | dm1::LOGICOP_SRC
            }
        }
    }

    /// `DRAWMODE0` for a stippled glyph row. At 24 bits it is the shipped X server's `0x9106`, whose transparent background leaves
    /// `COLORBACK` alone; the 8-bit word is the one the engine path has always used (no source held reads what `LENGTH32` adds there).
    pub const fn stipple_drawmode0(self) -> u32 {
        let base = dm0::DRAW | dm0::BLOCK | dm0::STOP_X | dm0::EN_ZPATTERN;
        match self {
            Depth::Ci8 => base,
            Depth::Rgb24 => base | dm0::LENGTH32,
        }
    }

    /// `COLORI` for a fill: the 24-bit packed BGR word a mirror pixel is, with its alpha byte dropped (REX3 specification table 7: packed
    /// BGR or colour index, fractions zeroed, `RGBMODE` set first). A colour index goes through as it is.
    pub const fn fill_color(self, pixel: u32) -> u32 {
        match self {
            Depth::Ci8 => pixel,
            Depth::Rgb24 => pixel & 0x00ff_ffff,
        }
    }

    /// Red, green and blue masks of a pixel word as NT sees it; 0 for a palette mode. A 32-bit host pixel has red in
    /// bits 7:0, so the mirror's words go to HOSTRW0 unchanged.
    pub const fn masks(self) -> [u32; 3] {
        match self {
            Depth::Ci8 => [0; 3],
            Depth::Rgb24 => [0x0000_00ff, 0x0000_ff00, 0x00ff_0000],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_words_and_masks_are_the_documented_ones() {
        assert_eq!(Depth::Ci8.host_drawmode1(), 0x3000_7109);
        // plane group RGB, draw depth 24, host depth 32, RGB mode, depth compare always, logic op copy
        assert_eq!(Depth::Rgb24.host_drawmode1(), 0x3000_f319);
        assert_eq!(Depth::Rgb24.masks(), [0xff, 0xff00, 0xff_0000]);
        assert_eq!(Depth::Rgb24.xmap_mode(), 0xf04);
        assert_eq!(Depth::Rgb24.wrmask(), 0xff_ffff);
    }

    #[test]
    fn a_24_bit_fill_colour_is_the_pixel_without_its_alpha_byte_and_the_draw_word_never_dithers() {
        assert_eq!(Depth::Rgb24.fill_color(0xff30_2010), 0x30_2010);
        assert_eq!(Depth::Ci8.fill_color(0x1c), 0x1c);
        // REX3 specification 3.8.2.1: 24-bit RGB is not dithered, so DITHER (DRAWMODE1 bit 16) stays clear
        assert_eq!(Depth::Rgb24.host_drawmode1() & dm1::DITHER, 0);
    }

    #[test]
    fn a_mode_table_depth_maps_back_to_itself_and_others_to_none() {
        for d in [Depth::Ci8, Depth::Rgb24] {
            assert_eq!(Depth::from_bits(d.bits_per_pixel()), Some(d));
        }
        assert_eq!(Depth::from_bits(24), None);
        assert_eq!(Depth::from_bits(16), None);
    }
}
