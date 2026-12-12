//! The pixel formats `kona.dll` offers and the buffer-configuration words each one makes the ICD send the pipe.
//!
//! The ten words are `HP_BUFFER_CONFIG`'s payload in the order IRIX's `kona_writeconfig` stores them: level, the RGB component size (0 for
//! a colour-index visual), the colour-index size (0 for RGB), double-buffer, stereo, multisample count, depth size, stencil size,
//! accumulation size and auxiliary buffer count (kona `devices/ge/GE.h`, `software/opengl/opengl.md`; the order is established, the
//! unit of a size is inferred to be bits). The pipe takes only the sizes of its configuration table (kona `buffer-configuration.md`:
//! RGB 5, 10, 12 or 16; depth 0, 15, 16, 31 or 32; stencil 0, 1 or 8), so 8-bit components say 12 and a 24-bit depth buffer says 32.
//! Which formats a pipe offers is our choice; each is one the words can say.
use gdi_core::glesc::{Backend, PixelFormat, PFD_DOUBLEBUFFER, PFD_DRAW_TO_WINDOW, PFD_SUPPORT_OPENGL};

/// One visual: what the words are made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visual {
    /// The RGB size the pipe is told, which is 12 for the 8-bit components the descriptor reports.
    pub rgb_bits: u8,
    pub double_buffer: bool,
    /// The depth size the pipe is told (0 or 32), and the descriptor's.
    pub depth_bits: u8,
    pub stencil_bits: u8,
}

impl Visual {
    /// `HP_BUFFER_CONFIG`'s ten payload words: base level 0, RGB, no stereo, multisample, accumulation or auxiliary buffers.
    pub const fn words(&self) -> [u32; 10] {
        [0, self.rgb_bits as u32, 0, self.double_buffer as u32, 0, 0, self.depth_bits as u32, self.stencil_bits as u32, 0, 0]
    }

    const fn format(&self) -> PixelFormat {
        PixelFormat {
            flags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | if self.double_buffer { PFD_DOUBLEBUFFER } else { 0 },
            color_bits: 24,
            red: (8, 0),
            green: (8, 8),
            blue: (8, 16),
            alpha: (8, 24),
            depth_bits: self.depth_bits,
            stencil_bits: self.stencil_bits,
            backend: Backend::Board,
        }
    }
}

const fn v(double_buffer: bool, depth_bits: u8, stencil_bits: u8) -> Visual {
    Visual { rgb_bits: 12, double_buffer, depth_bits, stencil_bits }
}

/// The formats, in the order `DrvDescribePixelFormat` numbers them from 1. The first is the one most programs ask for.
pub const VISUALS: [Visual; 4] = [v(true, 32, 0), v(true, 32, 8), v(false, 32, 0), v(true, 0, 0)];

/// The descriptors of [`VISUALS`], for `DrvDescribePixelFormat`.
pub const FORMATS: [PixelFormat; 4] = [VISUALS[0].format(), VISUALS[1].format(), VISUALS[2].format(), VISUALS[3].format()];

/// The words for the pixel format `index` (1-based, as `GetPixelFormat` answers); none for an index outside the list.
pub const fn words(index: i32) -> Option<[u32; 10]> {
    if index < 1 || index as usize > VISUALS.len() {
        return None;
    }
    Some(VISUALS[index as usize - 1].words())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_in_the_order_the_library_stores_them() {
        // level, rsize, isize, db, st, ms, zb, ss, acc, aux
        assert_eq!(words(1), Some([0, 12, 0, 1, 0, 0, 32, 0, 0, 0]));
        assert_eq!(words(2), Some([0, 12, 0, 1, 0, 0, 32, 8, 0, 0]));
        assert_eq!(words(3), Some([0, 12, 0, 0, 0, 0, 32, 0, 0, 0]), "single buffered");
        assert_eq!(words(4).map(|w| w[6]), Some(0), "no depth buffer");
    }

    #[test]
    fn every_size_is_one_the_configuration_table_allows() {
        for i in 1..=VISUALS.len() as i32 {
            let w = words(i).unwrap();
            assert!([5, 10, 12, 16].contains(&w[1]) && [0, 15, 16, 31, 32].contains(&w[6]) && [0, 1, 8].contains(&w[7]), "format {i}: {w:?}");
        }
    }

    #[test]
    fn an_index_outside_the_list_has_no_words() {
        assert_eq!([words(0), words(5), words(-1)], [None, None, None]);
    }

    #[test]
    fn the_descriptors_agree_with_the_words() {
        for (i, f) in FORMATS.iter().enumerate() {
            let w = words(i as i32 + 1).unwrap();
            assert_eq!((f.depth_bits as u32, f.stencil_bits as u32, f.flags & PFD_DOUBLEBUFFER != 0), (w[6], w[7], w[3] == 1));
            assert_eq!(f.backend, Backend::Board);
            assert_eq!(f.flags & 0x24, 0x24, "draws to a window and supports OpenGL");
        }
    }
}
