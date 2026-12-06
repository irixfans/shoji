//! The board through the access path a driver has: the KX window, which the HAL and the firmware stage use for every Origin
//! device (the HAL maps no XIO widget for a driver), or on the Octane the pointer the OS mapped for the widget's window.
use cmd_core::Stall;
use mmio::mapped::Mapped;
use mmio::{Io, Mmio};

/// `mmio::Mmio` or a mapped window, with the wait a bounded poll stalls on.
pub struct Kx {
    /// Waits this many microseconds; the display driver has no clock and passes a no-op, leaving each wait bounded by its poll count.
    pub stall: fn(u32),
    /// The mapped window's start, or null for the KX window. A mapped window is addressed by offset, so the board's base is 0.
    pub mapped: *mut u8,
}

impl Kx {
    /// The window of an Octane board is mapped (`cfg.is_octane()`); an Origin's is reached through the KX window.
    pub fn new(stall: fn(u32), mapped: *mut u8) -> Kx {
        Kx { stall, mapped }
    }

    /// Where the chip calls address the board: offsets into a mapped window, the physical address through the KX window.
    pub fn base(&self, cfg: &crate::display::Config) -> u64 {
        if self.mapped.is_null() { cfg.base as u64 } else { 0 }
    }
}

impl Io for Kx {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        if self.mapped.is_null() { Mmio.io_read(pa, bytes) } else { Mapped(self.mapped).io_read(pa, bytes) }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        if self.mapped.is_null() { Mmio.io_write(pa, bytes, v) } else { Mapped(self.mapped).io_write(pa, bytes, v) }
    }
    fn sync(&mut self) {
        Mmio.sync()
    }
}

impl Stall for Kx {
    fn stall_us(&mut self, us: u32) {
        (self.stall)(us)
    }
}
