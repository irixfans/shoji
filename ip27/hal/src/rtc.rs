//! The calendar clock (design 4.10): an M48T35 on the IOC3 byte bus, select 0. The clock logic is in
//! the `m48t35` crate; this places it in the IOC3's window.
use mmio::Backend;

pub use m48t35::Time;
use m48t35::{Lanes, Years};

/// The year cell counts from 1970 with no pivot (IRIX IP27 kernel and IO6 PROM; chips `platforms/ip27/prom-environment.md`). Unknown: the
/// leap-cycle marker at NVRAM 0x3883 (IRIX writes 1 or 2, the PROMs never touch it) is neither read nor written, as its rule is not known.
const YEARS: Years = Years::Base(1970);

/// Offset of the NVRAM's 32 KiB from the IOC3 memory BAR0, and of the clock's eight bytes at its end.
pub const NVRAM: u64 = 0x8_0000;
pub const CLOCK: u64 = NVRAM + 0x7ff8;

pub fn read_time<B: Backend>(b: &mut B, bar0: u64) -> Option<Time> {
    m48t35::read_time_with(&mut Lanes(b, ioc3::SUPERIO_BYTE_XOR), bar0 + CLOCK, YEARS)
}

pub fn write_time<B: Backend>(b: &mut B, bar0: u64, t: &Time) {
    m48t35::write_time_with(&mut Lanes(b, ioc3::SUPERIO_BYTE_XOR), bar0 + CLOCK, t, YEARS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    #[test]
    fn the_clock_is_read_at_the_lanes_the_model_gives_its_bytes_and_counted_from_1970() {
        let mut r = Recorder::new();
        let base = 0x0800_0000 + CLOCK;
        // 2026-11-25 11:30:14, a Wednesday (year cell 56 from 1970); each byte sits at its address XOR 3
        for (n, v) in [0u8, 0x14, 0x30, 0x11, 0x04, 0x25, 0x11, 0x56].into_iter().enumerate() {
            r.regs.insert((base + n as u64) ^ 3, v as u64);
        }
        let t = read_time(&mut r, 0x0800_0000).expect("a valid time");
        assert_eq!((t.year, t.month, t.day, t.hour, t.minute, t.second), (2026, 11, 25, 11, 30, 14));
    }

    #[test]
    fn setting_the_clock_counts_the_year_from_1970_and_writes_only_the_clocks_eight_bytes() {
        let mut r = Recorder::new();
        let bar = 0x0800_0000;
        let t = Time { year: 2026, month: 11, day: 25, hour: 11, minute: 30, second: 14, weekday: 2 };
        write_time(&mut r, bar, &t);
        let clock = bar + CLOCK;
        let writes = r.io_writes();
        assert!(writes.iter().all(|w| (clock..clock + 8).contains(&(w.0 ^ 3))), "no NVRAM cell, 0x3883 included, is written");
        assert!(writes.contains(&((clock + 7) ^ 3, 1, 0x56)), "2026 is cell 0x56 from 1970, not 0x26");
    }
}
