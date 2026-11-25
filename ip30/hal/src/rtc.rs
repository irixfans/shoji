//! The calendar clock (design 6): a DS1687 on the IOC3 byte bus. The clock logic is in the `ds1687`
//! crate; this places it in the IOC3's window.
use mmio::Backend;

pub use ds1687::Time;

pub fn read_time<B: Backend>(b: &mut B, bar0: u64) -> Option<Time> {
    ds1687::read_time(b, bar0)
}

pub fn write_time<B: Backend>(b: &mut B, bar0: u64, t: &Time) {
    ds1687::write_time(b, bar0, t)
}
