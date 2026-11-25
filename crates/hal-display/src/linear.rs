//! A head for boards whose pixels the CPU stores directly: 32 bits a pixel, `stride` bytes a row.
use crate::head::{Fault, Head, Rgb};

/// Where the pixels are: 32-bit loads and stores at byte offsets from the first pixel.
pub trait Surface {
    fn read32(&mut self, off: u32) -> u32;
    fn write32(&mut self, off: u32, v: u32);
}

/// Where each 8-bit channel sits in a 32-bit pixel: the number of its lowest bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format32 {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

/// Red in bits 23:16, then green, then blue; the top byte zero.
pub const XRGB8888: Format32 = Format32 { red: 16, green: 8, blue: 0 };

impl Format32 {
    pub const fn pack(&self, c: Rgb) -> u32 {
        (c.0 as u32) << self.red | (c.1 as u32) << self.green | (c.2 as u32) << self.blue
    }
}

pub struct Linear<S: Surface> {
    surface: S,
    width: u32,
    height: u32,
    stride: u32,
    format: Format32,
    back: u32,
    fore: u32,
}

impl<S: Surface> Linear<S> {
    pub fn new(surface: S, width: u32, height: u32, stride: u32, format: Format32) -> Self {
        Linear { surface, width, height, stride, format, back: 0, fore: 0 }
    }

    /// The surface, for a HAL that has to reach the board beside the console.
    pub fn surface(&mut self) -> &mut S {
        &mut self.surface
    }

    fn at(&self, x: u32, y: u32) -> u32 {
        y * self.stride + x * 4
    }
}

impl<S: Surface> Head for Linear<S> {
    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn reset(&mut self, back: Rgb, fore: Rgb) -> Result<(), Fault> {
        self.back = self.format.pack(back);
        self.fore = self.format.pack(fore);
        self.fill(0, 0, self.width, self.height)
    }

    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32) -> Result<(), Fault> {
        for row in y..y + h {
            let base = self.at(x, row);
            for i in 0..w {
                self.surface.write32(base + 4 * i, self.back);
            }
        }
        Ok(())
    }

    fn glyph(&mut self, x: u32, y: u32, w: u32, rows: &[u8]) -> Result<(), Fault> {
        for (r, bits) in rows.iter().enumerate() {
            let base = self.at(x, y + r as u32);
            for i in 0..w {
                let v = if bits & (0x80 >> i) != 0 { self.fore } else { self.back };
                self.surface.write32(base + 4 * i, v);
            }
        }
        Ok(())
    }

    fn copy_up(&mut self, y: u32, w: u32, h: u32, by: u32) -> Result<bool, Fault> {
        for row in y..y + h {
            let (src, dst) = (self.at(0, row), self.at(0, row - by));
            for i in 0..w {
                let v = self.surface.read32(src + 4 * i);
                self.surface.write32(dst + 4 * i, v);
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::head::{BLUE, WHITE};
    use std::vec;
    use std::vec::Vec;

    /// A 16 x 8 screen with a stride of 80 bytes (16 pixels and 4 spare words a row).
    struct Mem(Vec<u32>);

    impl Surface for Mem {
        fn read32(&mut self, off: u32) -> u32 {
            self.0[off as usize / 4]
        }
        fn write32(&mut self, off: u32, v: u32) {
            self.0[off as usize / 4] = v;
        }
    }

    const B: u32 = 0x0000_00aa;
    const W: u32 = 0x00ff_ffff;

    fn screen() -> Linear<Mem> {
        let mut l = Linear::new(Mem(vec![0x5a5a_5a5a; 20 * 8]), 16, 8, 80, XRGB8888);
        l.reset(BLUE, WHITE).unwrap();
        l
    }

    fn pixel(l: &Linear<Mem>, x: u32, y: u32) -> u32 {
        l.surface.0[(y * 20 + x) as usize]
    }

    #[test]
    fn colours_pack_into_the_formats_channels() {
        assert_eq!(XRGB8888.pack(Rgb(1, 2, 3)), 0x0001_0203);
        assert_eq!(Format32 { red: 0, green: 8, blue: 16 }.pack(Rgb(1, 2, 3)), 0x0003_0201);
    }

    #[test]
    fn a_reset_clears_every_pixel_and_leaves_the_stride_padding() {
        let l = screen();
        assert!((0..8).all(|y| (0..16).all(|x| pixel(&l, x, y) == B)));
        assert_eq!(pixel(&l, 16, 0), 0x5a5a_5a5a);
    }

    #[test]
    fn a_glyph_sets_foreground_for_set_bits_and_background_for_the_rest() {
        let mut l = screen();
        l.glyph(8, 2, 8, &[0x81, 0x00]).unwrap();
        assert_eq!([pixel(&l, 8, 2), pixel(&l, 9, 2), pixel(&l, 15, 2)], [W, B, W]);
        assert_eq!(pixel(&l, 8, 3), B);
        assert_eq!(pixel(&l, 7, 2), B);
    }

    #[test]
    fn a_fill_is_background_over_exactly_its_rectangle() {
        let mut l = screen();
        l.glyph(0, 0, 8, &[0xff; 8]).unwrap();
        l.fill(2, 1, 3, 2).unwrap();
        assert_eq!([pixel(&l, 1, 1), pixel(&l, 2, 1), pixel(&l, 4, 2), pixel(&l, 5, 1), pixel(&l, 2, 3)], [W, B, B, W, W]);
    }

    #[test]
    fn copying_up_moves_rows_by_the_stride() {
        let mut l = screen();
        l.glyph(0, 4, 8, &[0xff, 0xff]).unwrap();
        assert!(l.copy_up(2, 16, 6, 2).unwrap());
        assert_eq!([pixel(&l, 0, 2), pixel(&l, 7, 3), pixel(&l, 0, 1)], [W, W, B]);
        assert_eq!(pixel(&l, 16, 2), 0x5a5a_5a5a);
    }
}
