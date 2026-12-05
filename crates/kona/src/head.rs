//! The pipe as the HAL's text head: solid boxes through the display driver's chip, the one path that needs no firmware.
use crate::attach::Pipe;
use crate::gdi::Chip;
use crate::tokens::Mode;
use cmd_core::Stall;
use gdi_core::{Chip as _, Rect};
use hal_display::{Fault, Head, Rgb};
use mmio::Io;

pub struct TextHead<B: Io + Stall> {
    chip: Chip<B>,
    size: (u32, u32),
    back: u32,
    fore: u32,
}

/// The pipe's pixel word is `0x00RRGGBB`, as the display driver's mirror holds it.
fn pixel(c: Rgb) -> u32 {
    (c.0 as u32) << 16 | (c.1 as u32) << 8 | c.2 as u32
}

impl<B: Io + Stall> TextHead<B> {
    /// `pipe` is what the stage found: the window's address where `bus` reaches it and its lane rule.
    pub fn new(bus: B, pipe: &Pipe, width: u32, height: u32) -> Self {
        TextHead { chip: Chip::new(bus, pipe, Mode::Rgb24, width as i32, height as i32), size: (width, height), back: 0, fore: 0 }
    }

    #[cfg(test)]
    pub(crate) fn bus(&self) -> &B {
        &self.chip.io
    }

    fn block(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) -> Result<(), Fault> {
        let ok = |v: u32| i32::try_from(v).ok();
        let r = Rect::new(ok(x).ok_or(Fault)?, ok(y).ok_or(Fault)?, ok(x + w).ok_or(Fault)?, ok(y + h).ok_or(Fault)?);
        if self.chip.fill(r, color) {
            Ok(())
        } else {
            Err(Fault)
        }
    }
}

impl<B: Io + Stall> Head for TextHead<B> {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn reset(&mut self, back: Rgb, fore: Rgb) -> Result<(), Fault> {
        (self.back, self.fore) = (pixel(back), pixel(fore));
        self.block(0, 0, self.size.0, self.size.1, self.back)
    }

    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32) -> Result<(), Fault> {
        self.block(x, y, w, h, self.back)
    }

    /// The cell's background, then one box for each run of set bits in a row.
    fn glyph(&mut self, x: u32, y: u32, w: u32, rows: &[u8]) -> Result<(), Fault> {
        self.block(x, y, w, rows.len() as u32, self.back)?;
        for (r, bits) in rows.iter().enumerate() {
            let mut c = 0;
            while c < w.min(8) {
                if bits & (0x80 >> c) == 0 {
                    c += 1;
                    continue;
                }
                let start = c;
                while c < w.min(8) && bits & (0x80 >> c) != 0 {
                    c += 1;
                }
                self.block(x + start, y + r as u32, c - start, 1, self.fore)?;
            }
        }
        Ok(())
    }

    fn copy_up(&mut self, _y: u32, _w: u32, _h: u32, _by: u32) -> Result<bool, Fault> {
        Ok(false)
    }
}
