//! DS1685 calendar clock (design 3.11). The registers sit one per 256 bytes in byte lane 7; the decode, the update-cycle wait
//! and the writes are `arcfw::ds1685`, the same code the ARC stage reads the clock with.
use crate::Backend;
use arcfw::ds1685::{self, Regs};
use arcfw::stage;
use mace::dev::{self, RTC};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Time {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// NT's Weekday, 0 = Sunday (the chip's register counts from 1).
    pub weekday: u8,
}

pub fn bcd_to_bin(v: u8) -> u8 {
    (v >> 4) * 10 + (v & 15)
}

pub fn bin_to_bcd(v: u8) -> u8 {
    (v / 10) << 4 | (v % 10)
}

/// The chip's registers through the HAL's device backend.
struct Chip<'a, B: Backend>(&'a mut B);

impl<B: Backend> Regs for Chip<'_, B> {
    fn read(&mut self, n: u8) -> u8 {
        dev::read(self.0, RTC, u32::from(n))
    }
    fn write(&mut self, n: u8, v: u8) {
        dev::write(self.0, RTC, u32::from(n), v)
    }
}

/// Returns `None` if the update flag never clears or the chip holds no valid date (a flat battery).
pub fn read_time<B: Backend>(b: &mut B) -> Option<Time> {
    let c = ds1685::read(&mut Chip(b))?;
    let t = c.time;
    Some(Time { year: t.year, month: t.month as u8, day: t.day as u8, hour: t.hour as u8, minute: t.minute as u8, second: t.second as u8, weekday: c.weekday })
}

/// Sets the clock: updates stop (SET), the fields go in the chip's own data mode, SET clears.
pub fn write_time<B: Backend>(b: &mut B, t: &Time) {
    let when = stage::Time {
        year: t.year,
        month: t.month.into(),
        day: t.day.into(),
        hour: t.hour.into(),
        minute: t.minute.into(),
        second: t.second.into(),
    };
    ds1685::write(&mut Chip(b), &when, t.weekday);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    const SEC: u32 = 0;
    const MIN: u32 = 2;
    const HOUR: u32 = 4;
    const WEEKDAY: u32 = 6;
    const DATE: u32 = 7;
    const MONTH: u32 = 8;
    const YEAR: u32 = 9;
    const REG_A: u32 = 0x0a;
    const REG_B: u32 = 0x0b;
    /// Bank 1 only.
    const CENTURY: u32 = 0x48;
    const A_UIP: u8 = 0x80;
    const B_SET: u8 = 0x80;
    /// Data mode: binary when set.
    const B_DM: u8 = 0x04;
    /// 24-hour mode when set.
    const B_24H: u8 = 0x02;

    fn at_reg(n: u32) -> u64 {
        dev::reg(RTC, n)
    }

    #[test]
    fn bcd_round_trips() {
        for v in 0..100u8 {
            assert_eq!(bcd_to_bin(bin_to_bcd(v)), v);
        }
        assert_eq!(bin_to_bcd(59), 0x59);
        assert_eq!(bcd_to_bin(0x23), 23);
    }

    fn chip(r: &mut Recorder, rb: u8, regs: &[(u32, u8)], century: u8) {
        set8(r, at_reg(REG_A), 0);
        set8(r, at_reg(REG_B), rb);
        // a calendar that has never been set reads as no time, so every test starts on the 1st of January
        set8(r, at_reg(DATE), 1);
        set8(r, at_reg(MONTH), 1);
        for &(n, v) in regs {
            set8(r, at_reg(n), v);
        }
        set8(r, at_reg(CENTURY), century);
    }

    #[test]
    fn reads_a_bcd_24_hour_clock() {
        let mut r = Recorder::new();
        chip(&mut r, B_24H, &[(SEC, 0x56), (MIN, 0x34), (HOUR, 0x13), (WEEKDAY, 0x04), (DATE, 0x23), (MONTH, 0x11), (YEAR, 0x26)], 0x20);
        let t = read_time(&mut r).unwrap();
        assert_eq!(t, Time { year: 2026, month: 11, day: 23, hour: 13, minute: 34, second: 56, weekday: 3 });
    }

    #[test]
    fn reads_a_binary_clock() {
        let mut r = Recorder::new();
        chip(&mut r, B_DM | B_24H, &[(SEC, 56), (MIN, 34), (HOUR, 13), (WEEKDAY, 4), (DATE, 23), (MONTH, 11), (YEAR, 26)], 20);
        assert_eq!(read_time(&mut r).unwrap().year, 2026);
    }

    #[test]
    fn reads_a_12_hour_clock() {
        let mut r = Recorder::new();
        chip(&mut r, B_DM, &[(HOUR, 12 | 0x80)], 20); // 12 PM is noon
        assert_eq!(read_time(&mut r).unwrap().hour, 12);
        chip(&mut r, B_DM, &[(HOUR, 12)], 20); // 12 AM is midnight
        assert_eq!(read_time(&mut r).unwrap().hour, 0);
        chip(&mut r, B_DM, &[(HOUR, 3 | 0x80)], 20);
        assert_eq!(read_time(&mut r).unwrap().hour, 15);
    }

    #[test]
    fn a_missing_century_falls_back_to_a_window() {
        let mut r = Recorder::new();
        chip(&mut r, B_DM | B_24H, &[(YEAR, 98)], 0);
        assert_eq!(read_time(&mut r).unwrap().year, 1998);
        chip(&mut r, B_DM | B_24H, &[(YEAR, 5)], 0);
        assert_eq!(read_time(&mut r).unwrap().year, 2005);
    }

    #[test]
    fn waits_out_the_update_in_progress_flag() {
        let mut r = Recorder::new();
        chip(&mut r, B_DM | B_24H, &[], 20);
        r.queue(at_reg(REG_A), A_UIP as u64);
        r.queue(at_reg(REG_A), A_UIP as u64);
        read_time(&mut r).unwrap();
        let polls = r.io_reads().iter().filter(|(a, _)| *a == at_reg(REG_A)).count();
        assert!(polls >= 3);
    }

    #[test]
    fn reading_the_century_restores_the_bank_bit() {
        let mut r = Recorder::new();
        chip(&mut r, B_DM | B_24H, &[], 20);
        set8(&mut r, at_reg(REG_A), 0x20);
        read_time(&mut r).unwrap();
        let a_writes: std::vec::Vec<u64> =
            writes(&r, 1).iter().filter(|(a, _)| *a == at_reg(REG_A)).map(|&(_, v)| v).collect();
        assert_eq!(a_writes, [0x30, 0x20]);
    }

    #[test]
    fn writing_stops_updates_and_uses_the_chips_mode() {
        let mut r = Recorder::new();
        chip(&mut r, B_24H, &[], 0); // BCD, 24-hour
        let t = Time { year: 2026, month: 11, day: 23, hour: 13, minute: 34, second: 56, weekday: 3 };
        write_time(&mut r, &t);
        let w = writes(&r, 1);
        let at = |n: u32| w.iter().find(|(a, _)| *a == at_reg(n)).map(|&(_, v)| v as u8);
        assert_eq!(w.first(), Some(&(at_reg(REG_B), (B_24H | B_SET) as u64)));
        assert_eq!(w.last(), Some(&(at_reg(REG_B), B_24H as u64)));
        assert_eq!(at(SEC), Some(0x56));
        assert_eq!(at(HOUR), Some(0x13));
        assert_eq!(at(YEAR), Some(0x26));
        assert_eq!(at(CENTURY), Some(0x20));
        assert_eq!(at(WEEKDAY), Some(0x04));
    }

    #[test]
    fn a_calendar_that_was_never_set_is_no_time() {
        let mut r = Recorder::new();
        set8(&mut r, at_reg(REG_A), 0);
        set8(&mut r, at_reg(REG_B), B_DM | B_24H);
        assert_eq!(read_time(&mut r), None, "month 0 and day 0");
    }
}
