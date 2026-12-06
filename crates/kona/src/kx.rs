//! The board through the KX window, the access path the HAL and the firmware stage use for every device: the miniport
//! and the display driver reach the widget's I/O-space window directly, since the HAL maps no XIO widget for a driver.
use cmd_core::Stall;
use mmio::{Io, Mmio};

/// `mmio::Mmio` with the wait a bounded poll stalls on.
pub struct Kx {
    /// Waits this many microseconds; the display driver has no clock and passes a no-op, leaving each wait bounded by its poll count.
    pub stall: fn(u32),
    /// A microsecond clock if the caller has one; without it a long wait counts its stalls.
    pub now_us: Option<fn() -> u64>,
}

impl Io for Kx {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        Mmio.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        Mmio.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        Mmio.sync()
    }
}

impl Stall for Kx {
    fn stall_us(&mut self, us: u32) {
        (self.stall)(us)
    }

    fn now_us(&mut self) -> Option<u64> {
        self.now_us.map(|f| f())
    }
}
