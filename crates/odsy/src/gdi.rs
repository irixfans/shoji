//! The VPro head of a display driver DLL. Two calls reach the board: a solid fill is a quad, and a push is the PIO pixel
//! write in cells at most 16 pixels wide. Everything else punts, so the platform pushes the mirror's pixels. The mirror is
//! 32-bit, red in bits 7:0, which is the board's own order.
pub use gdi_core::IOCTL_SAY;
use gdi_core::{Chip, Mirror, Rect};
use mmio::Io;

use crate::fifo::{Fifo, Stage, BURST_WORDS};
use crate::words::{pio_cell, quad_fill, Cell, CELL_WIDTH_MAX};
use cmd_core::{Accounting, Stall};

/// Pixel bits 31:24 are zero as the public driver sends them.
const PIXEL_MASK: u32 = 0x00ff_ffff;

pub struct Gdi<B> {
    pub bus: B,
    fifo: Fifo,
    stage: [u32; BURST_WORDS as usize],
}

impl<B: Io + Stall> Gdi<B> {
    pub fn new(bus: B, fifo: Fifo) -> Self {
        Gdi { bus, fifo, stage: [0; BURST_WORDS as usize] }
    }

    /// The words sent so far and the command left open, for the STOP block.
    pub fn accounting(&self) -> &Accounting {
        &self.fifo.acct
    }
}

impl<B: Io + Stall> Chip for Gdi<B> {
    fn push(&mut self, m: &Mirror, r: Rect) {
        // the only mode is 32 bits a pixel; a mirror of another depth is not ours to draw
        if r.is_empty() || m.bytes_per_pixel() != 4 {
            return;
        }
        let mut out = Stage::new(&mut self.fifo, &mut self.bus, &mut self.stage);
        let mut x = r.left;
        while x < r.right {
            let w = ((r.right - x) as u32).min(CELL_WIDTH_MAX);
            let cell = Cell { x, y: r.top, w, h: r.height() };
            pio_cell(&mut out, cell, |row, px| {
                let bytes = m.row(r.top + row as i32, x, x + w as i32);
                for (p, c) in px.iter_mut().zip(bytes.chunks_exact(4)) {
                    *p = u32::from_le_bytes([c[0], c[1], c[2], c[3]]) & PIXEL_MASK;
                }
            });
            x += w as i32;
        }
        // a dead board is the accounting's to report; the push has no error path
        let _ = out.finish();
    }

    fn fill(&mut self, r: Rect, color: u32) -> bool {
        if r.is_empty() {
            return true;
        }
        if self.fifo.acct.is_dead() {
            return false;
        }
        let mut out = Stage::new(&mut self.fifo, &mut self.bus, &mut self.stage);
        quad_fill(&mut out, r.left, r.top, r.width(), r.height(), color);
        out.finish().is_ok()
    }
}
