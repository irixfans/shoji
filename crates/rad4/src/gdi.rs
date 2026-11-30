//! The RAD4 as a display driver DLL's head. The board has no drawing engine, so every call is drawn on the mirror and
//! `push` stores the touched pixels to the frame buffer with 32-bit CPU stores: `framebuf.dll`'s writes without its reads.
//! The plane mask ([`crate::open_mask`]) keeps the overlay and window-type byte out of those stores.
pub use gdi_core::IOCTL_SAY;
use gdi_core::{Chip, Mirror, Rect};

use crate::{open_mask, program_mode, Bus, BOOT_MODE, DEFAULT_SYNC, MODES};

/// How a push reaches the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    /// 32-bit stores of the dirty rectangle.
    Push,
    /// Reference for the hash comparison: nothing is ever stored, so the screen is whatever the mirror holds.
    Punt,
}

/// A card's two BARs that counts the BAR2 loads and stores passing through; BAR0 is not counted.
struct Tally<B: Bus> {
    bus: B,
    loads: u32,
    stores: u32,
}

impl<B: Bus> Bus for Tally<B> {
    fn bar0_read(&mut self, off: u32) -> u32 {
        self.bus.bar0_read(off)
    }
    fn bar0_write(&mut self, off: u32, v: u32) {
        self.bus.bar0_write(off, v)
    }
    fn bar2_write(&mut self, off: u32, v: u32) {
        self.stores = self.stores.wrapping_add(1);
        self.bus.bar2_write(off, v)
    }
    fn bar2_read(&mut self, off: u32) -> u32 {
        self.loads = self.loads.wrapping_add(1);
        self.bus.bar2_read(off)
    }
}

pub struct Gdi<B: Bus> {
    bus: Tally<B>,
    /// Index into [`MODES`] of the mode the miniport programmed.
    mode: usize,
    path: Path,
}

impl<B: Bus> Gdi<B> {
    /// `bus` reaches the card with `mode` of [`MODES`] already set by the miniport.
    pub fn new(bus: B, mode: usize, path: Path) -> Self {
        Gdi { bus: Tally { bus, loads: 0, stores: 0 }, mode, path }
    }

    pub fn path(&self) -> Path {
        self.path
    }

    /// One frame buffer word as the board holds it, for reading the screen back. Counted as a load.
    pub fn read_word(&mut self, off: u32) -> u32 {
        self.bus.bar2_read(off)
    }

    /// The hand-back for a bug check: see [`stop`]. The mode afterwards is the boot mode.
    pub fn stop(&mut self) {
        self.mode = stop(&mut self.bus, self.mode);
    }

    pub fn into_bus(self) -> B {
        self.bus.bus
    }
}

/// What a STOP screen needs of the board: the boot mode's registers written again if another mode was set, and the plane
/// mask open. The board is not reset, so the PLX set-up, the RAMDAC tables and the frame buffer stay as they are.
/// Returns the mode now programmed.
pub fn stop<B: Bus>(b: &mut B, mode: usize) -> usize {
    if mode != BOOT_MODE {
        program_mode(b, &MODES[BOOT_MODE], DEFAULT_SYNC);
    }
    open_mask(b);
    BOOT_MODE
}

impl<B: Bus> Chip for Gdi<B> {
    fn push(&mut self, m: &Mirror, r: Rect) {
        if self.path == Path::Punt {
            return;
        }
        let mode = &MODES[self.mode];
        let screen = Rect::new(0, 0, mode.width as i32, mode.height as i32);
        let Some(r) = r.intersect(&m.bounds()).and_then(|r| r.intersect(&screen)) else { return };
        for y in r.top..r.bottom {
            let row = m.row(y, r.left, r.right);
            let at = y as u32 * mode.stride() + 4 * r.left as u32;
            for (i, px) in row.chunks_exact(4).enumerate() {
                self.bus.bar2_write(at + 4 * i as u32, u32::from_le_bytes([px[0], px[1], px[2], px[3]]));
            }
        }
    }

    fn bus(&self) -> (u32, u32) {
        (self.bus.stores, self.bus.loads)
    }

    fn bus_reset(&mut self) {
        self.bus.stores = 0;
        self.bus.loads = 0;
    }
}
