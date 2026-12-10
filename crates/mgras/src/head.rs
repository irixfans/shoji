//! The IMPACT board as the HAL's text head: solid fills through the command FIFO, the one path that needs no microcode.
use cmd_core::{Accounting, Stall};
use hal_display::{Fault, Head, Rgb};
use mmio::{Io, Lane};

use crate::fifo::Fifo;
use crate::layout::Host;
use crate::packet::{fill, Block, Op};

pub struct TextHead<B: Io + Stall> {
    bus: B,
    fifo: Fifo,
    acct: Accounting,
    size: (u32, u32),
    back: u32,
    fore: u32,
}

/// The board's pixel word has red in its low byte, as the display driver's mirror does.
fn pixel(c: Rgb) -> u32 {
    (c.2 as u32) << 16 | (c.1 as u32) << 8 | c.0 as u32
}

impl<B: Io + Stall> TextHead<B> {
    /// `base` is the window's address where `bus` reaches it, `lane` the rule the stage's probe found.
    pub fn new(bus: B, base: u64, lane: Lane, width: u32, height: u32) -> Self {
        Self::for_host(bus, Host::Xio, base, lane, width, height)
    }

    pub fn for_host(bus: B, host: Host, base: u64, lane: Lane, width: u32, height: u32) -> Self {
        TextHead { bus, fifo: Fifo::for_host(host, base, lane), acct: Accounting::new(), size: (width, height), back: 0, fore: 0 }
    }

    #[cfg(test)]
    pub(crate) fn bus(&self) -> &B {
        &self.bus
    }

    fn block(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) -> Result<(), Fault> {
        let ok = |v: u32| u16::try_from(v).ok();
        let b = Block::new(ok(x).ok_or(Fault)?, ok(y).ok_or(Fault)?, ok(w).ok_or(Fault)?, ok(h).ok_or(Fault)?).ok_or(Fault)?;
        self.fifo.send(&mut self.bus, &mut self.acct, &fill(b, color, Op::Copy)).map_err(|_| Fault)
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

    /// The cell's background, then one fill for each run of set bits in a row: no microcode, so no glyph path.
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
