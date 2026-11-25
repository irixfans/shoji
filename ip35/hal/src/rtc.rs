//! The calendar clock (design 4.10): an M48T35 on the IOC3 byte bus, select 0. The clock logic is in
//! the `m48t35` crate; this places it in the IOC3's window.
use mmio::{Backend, Io};

pub use m48t35::Time;
use m48t35::Years;

/// The IO-8's year cell counts from 1968, as the IRIX 6.5.30 kernel and OpenBSD read it on the IP35 machines (the PROM reads it from 1970).
const YEARS: Years = Years::Base(1968);

/// Offset of the clock's eight bytes from the IOC3 memory BAR0.
pub const CLOCK: u64 = 0x8_0000 + 0x7ff8;

/// Byte accesses to the IOC3 behind a little-endian XBridge land at the address XOR 3, as the UARTs' do.
struct Lanes<'a, B>(&'a mut B);

impl<B: Io> Io for Lanes<'_, B> {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.0.io_read(if bytes == 1 { pa ^ 3 } else { pa }, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.0.io_write(if bytes == 1 { pa ^ 3 } else { pa }, bytes, v)
    }
    fn sync(&mut self) {
        self.0.sync()
    }
}

pub fn read_time<B: Backend>(b: &mut B, bar0: u64) -> Option<Time> {
    m48t35::read_time_with(&mut Lanes(b), bar0 + CLOCK, YEARS)
}

pub fn write_time<B: Backend>(b: &mut B, bar0: u64, t: &Time) {
    m48t35::write_time_with(&mut Lanes(b), bar0 + CLOCK, t, YEARS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    #[test]
    fn the_clock_is_read_at_the_lanes_a_little_endian_xbridge_gives_its_bytes() {
        let mut r = Recorder::new();
        let base = 0x1000_0000 + CLOCK;
        // 2026-11-24 23:59:58, a Tuesday (year cell 58 from 1968); each byte sits at its address XOR 3
        for (n, v) in [0u8, 0x58, 0x59, 0x23, 0x03, 0x24, 0x11, 0x58].into_iter().enumerate() {
            r.regs.insert((base + n as u64) ^ 3, v as u64);
        }
        let t = read_time(&mut r, 0x1000_0000).expect("a valid time");
        assert_eq!((t.year, t.month, t.day, t.hour, t.minute, t.second), (2026, 11, 24, 23, 59, 58));
    }
}
