//! The calendar clock (design 4.10): an M48T35 on the IOC3 byte bus, select 0. The clock logic is in
//! the `m48t35` crate; this places it in the IOC3's window.
use mmio::Backend;

pub use m48t35::Time;

/// Offset of the clock's eight bytes from the IOC3 memory BAR0.
pub const CLOCK: u64 = 0x8_0000 + 0x7ff8;

pub fn read_time<B: Backend>(b: &mut B, bar0: u64) -> Option<Time> {
    m48t35::read_time(b, bar0 + CLOCK)
}

pub fn write_time<B: Backend>(b: &mut B, bar0: u64, t: &Time) {
    m48t35::write_time(b, bar0 + CLOCK, t)
}
