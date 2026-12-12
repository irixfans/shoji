//! The VPro board as the HAL's text head: solid quads through the command FIFO, the one path that needs no microcode
//! beyond the firmware's.
use hal_display::{Fault, Head, Rgb};
use mmio::Io;

use crate::fifo::{Fifo, Stage};
use crate::startup::start;
use crate::words::{quad_fill, Sink};
use crate::{setup, Window};
use cmd_core::{Accounting, Stall};

/// Words collected before a send: a glyph is a few dozen quads, so most are one burst.
const STAGE_WORDS: usize = 256;

/// What taking the board back after a video driver needs: its window and the host's widget number.
#[derive(Clone, Copy)]
struct TakeBack {
    win: Window,
    master: u32,
}

pub struct TextHead<B: Io + Stall> {
    bus: B,
    fifo: Fifo,
    takeback: Option<TakeBack>,
    /// The kernel's microcode array, once the miniport has handed it over; the takeback loads it.
    ucode: Option<&'static [[u8; 12]]>,
    stage: [u32; STAGE_WORDS],
    size: (u32, u32),
    back: u32,
    fore: u32,
}

/// The board's pixel word has red in its low byte, as the display driver's mirror does.
fn pixel(c: Rgb) -> u32 {
    (c.2 as u32) << 16 | (c.1 as u32) << 8 | c.0 as u32
}

impl<B: Io + Stall> TextHead<B> {
    pub fn new(bus: B, fifo: Fifo, width: u32, height: u32) -> Self {
        TextHead { bus, fifo, takeback: None, ucode: None, stage: [0; STAGE_WORDS], size: (width, height), back: 0, fore: 0 }
    }

    /// Lets [`Head::driver_ran`] reset and restart the board; `master` is the host's widget number.
    pub fn with_takeback(mut self, win: Window, master: u32) -> Self {
        self.takeback = Some(TakeBack { win, master });
        self
    }

    /// Keeps the checked array ([`crate::ucode::check`]) for [`Head::driver_ran`], which has no file system to read it from.
    pub fn set_microcode(&mut self, records: &'static [[u8; 12]]) {
        self.ucode = Some(records);
    }

    #[cfg(test)]
    pub(crate) fn bus(&self) -> &B {
        &self.bus
    }

    /// Runs `draw` over a stage and sends what it collected. A board that stopped draining stays dead.
    fn paint(&mut self, draw: impl FnOnce(&mut Stage<'_, B>)) -> Result<(), Fault> {
        if self.fifo.acct.is_dead() {
            return Err(Fault);
        }
        let mut out = Stage::new(&mut self.fifo, &mut self.bus, &mut self.stage);
        draw(&mut out);
        out.finish().map_err(|_| Fault)
    }
}

fn quad<S: Sink>(s: &mut S, x: u32, y: u32, w: u32, h: u32, colour: u32) {
    quad_fill(s, x as i32, y as i32, w, h, colour);
}

impl<B: Io + Stall> Head for TextHead<B> {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn reset(&mut self, back: Rgb, fore: Rgb) -> Result<(), Fault> {
        (self.back, self.fore) = (pixel(back), pixel(fore));
        let ((w, h), back) = (self.size, self.back);
        self.paint(|s| quad(s, 0, 0, w, h, back))
    }

    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32) -> Result<(), Fault> {
        let back = self.back;
        self.paint(|s| quad(s, x, y, w, h, back))
    }

    /// The cell's background, then one quad for each run of set bits in a row.
    fn glyph(&mut self, x: u32, y: u32, w: u32, rows: &[u8]) -> Result<(), Fault> {
        let (back, fore) = (self.back, self.fore);
        self.paint(|s| {
            quad(s, x, y, w, rows.len() as u32, back);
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
                    quad(s, x + start, y + r as u32, c - start, 1, fore);
                }
            }
        })
    }

    fn copy_up(&mut self, _y: u32, _w: u32, _h: u32, _by: u32) -> Result<bool, Fault> {
        Ok(false)
    }

    /// A driver may have stopped inside a command, and what the board does with one is unknown, so reset and restart it
    /// (as IRIX's panic path does). The microcode is loaded when the miniport handed it over; the timing tables the HAL never holds.
    fn driver_ran(&mut self) {
        let Some(t) = self.takeback else { return };
        self.fifo.acct = Accounting::new();
        if start(&mut self.bus, &t.win, t.master, self.ucode).is_err() || setup::run(&mut self.bus, &t.win, &mut self.fifo).is_err() {
            self.fifo.acct.dead = 1;
        }
    }
}
