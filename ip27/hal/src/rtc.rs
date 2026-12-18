//! The calendar clock (design 4.10): an M48T35 on the IOC3 byte bus, select 0. The clock logic is in
//! the `m48t35` crate; this places it in the IOC3's window.
use mmio::Backend;

pub use m48t35::Time;
use m48t35::{Lanes, Years};

/// The year cell counts from 1970 with no pivot (IRIX IP27 kernel and IO6 PROM; chips `platforms/ip27/prom-environment.md`).
const YEARS: Years = Years::Base(1970);

/// Offset of the NVRAM's 32 KiB from the IOC3 memory BAR0, and of the clock's eight bytes at its end.
pub const NVRAM: u64 = 0x8_0000;
pub const CLOCK: u64 = NVRAM + 0x7ff8;
/// The leap-cycle marker's offset in the NVRAM. Only written: reading it back to shift the date by a day would put NT a day off against the
/// model, which counts calendar days and does not run the part's four-year leap rule.
const LEAP_CYCLE: u32 = 0x3883;

pub fn read_time<B: Backend>(b: &mut B, bar0: u64) -> Option<Time> {
    m48t35::read_time_with(&mut Lanes(b, ioc3::SUPERIO_BYTE_XOR), bar0 + CLOCK, YEARS)
}

pub fn write_time<B: Backend>(b: &mut B, bar0: u64, t: &Time) {
    // IRIX's wtodc order: the marker, then the checksum it is under, then the clock cells
    crate::bootvars::store_byte(b, bar0 + NVRAM, LEAP_CYCLE, YEARS.leap_cycle(t.year, t.month));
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

    const BAR0: u64 = 0x0800_0000;
    /// The store as a big-endian PROM sees it: logical byte `n` sits at the window's address XOR the lane.
    struct Prom<'a>(&'a mut Recorder);
    impl arcfw::env::ByteMem for Prom<'_> {
        fn rd(&mut self, off: u32) -> u8 {
            self.0.regs.get(&((BAR0 + NVRAM + off as u64) ^ ioc3::SUPERIO_BYTE_XOR)).copied().unwrap_or(0) as u8
        }
        fn wr(&mut self, off: u32, v: u8) {
            self.0.regs.insert((BAR0 + NVRAM + off as u64) ^ ioc3::SUPERIO_BYTE_XOR, v as u64);
        }
    }
    fn valid(r: &mut Recorder) -> bool {
        arcfw::env::Ip27Nvram { m: Prom(r) }.valid()
    }
    fn byte(r: &mut Recorder, off: u64) -> u8 {
        arcfw::env::ByteMem::rd(&mut Prom(r), off as u32)
    }
    fn started_table() -> Recorder {
        let mut r = Recorder::new();
        arcfw::env::Ip27Nvram { m: Prom(&mut r) }.reinit();
        r
    }
    fn march_15_2024() -> Time {
        Time { year: 2024, month: 3, day: 15, hour: 12, minute: 0, second: 0, weekday: 5 }
    }

    #[test]
    fn setting_the_clock_records_the_leap_cycle_and_keeps_the_table_valid() {
        let mut r = started_table();
        write_time(&mut r, BAR0, &march_15_2024());
        // year cell 54, month 3: the part runs a day ahead of the calendar until its leap day in cell 56 (IRIX rtodc/wtodc)
        assert_eq!(byte(&mut r, LEAP_CYCLE as u64), 2);
        assert!(valid(&mut r), "the checksum covers the marker, so wtodc's checksum update must follow it");
    }

    #[test]
    fn the_marker_and_checksum_are_stored_before_the_clock_cells() {
        let mut r = started_table();
        r.ops.clear();
        write_time(&mut r, BAR0, &march_15_2024());
        let at = |off: u64| r.io_writes().iter().position(|w| w.0 ^ 3 == BAR0 + NVRAM + off).unwrap_or_else(|| panic!("{off:#x} is not stored"));
        let first_clock = at(CLOCK - NVRAM);
        assert!(at(LEAP_CYCLE as u64) < at(0x04bc) && at(0x04bc) < first_clock, "a reset between them leaves a marker that matches the old clock");
    }

    #[test]
    fn a_table_that_is_not_valid_is_not_made_valid_by_a_clock_write() {
        let mut r = Recorder::new();
        write_time(&mut r, BAR0, &march_15_2024());
        assert!(!valid(&mut r), "the PROM must still reinitialise a store it never started");
    }

    #[test]
    fn setting_the_clock_counts_the_year_from_1970_and_writes_only_the_clock_marker_and_checksum() {
        let mut r = Recorder::new();
        let bar = BAR0;
        let t = Time { year: 2026, month: 11, day: 25, hour: 11, minute: 30, second: 14, weekday: 2 };
        write_time(&mut r, bar, &t);
        let clock = bar + CLOCK;
        let writes = r.io_writes();
        let own = |w: &(u64, u8, u64)| (clock..clock + 8).contains(&(w.0 ^ 3)) || [bar + NVRAM + LEAP_CYCLE as u64, bar + NVRAM + 0x04bc].contains(&(w.0 ^ 3));
        assert!(writes.iter().all(|w| own(w)), "no NVRAM cell besides the marker and its checksum is written");
        assert!(writes.contains(&((clock + 7) ^ 3, 1, 0x56)), "2026 is cell 0x56 from 1970, not 0x26");
    }
}
