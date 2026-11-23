//! DS1685 calendar clock (design 3.11). Registers are one per 256 bytes in byte lane 7.
use o2hw::map::RTC;
use o2hw::rule::{dev_byte, read8, write8};
use o2hw::Backend;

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
/// Bank select (DV0).
const A_BANK: u8 = 0x10;
const B_SET: u8 = 0x80;
/// Data mode: binary when set.
const B_DM: u8 = 0x04;
/// 24-hour mode when set.
const B_24H: u8 = 0x02;

/// Upper bound on polls of the update-in-progress flag before giving up.
const UIP_POLLS: u32 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Time {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// 1 = Sunday as the chip keeps it; NT's Weekday counts from 0 = Sunday.
    pub weekday: u8,
}

pub fn bcd_to_bin(v: u8) -> u8 {
    (v >> 4) * 10 + (v & 15)
}

pub fn bin_to_bcd(v: u8) -> u8 {
    (v / 10) << 4 | (v % 10)
}

fn reg<B: Backend>(b: &mut B, n: u32) -> u8 {
    read8(b, dev_byte(RTC, n))
}

fn put<B: Backend>(b: &mut B, n: u32, v: u8) {
    write8(b, dev_byte(RTC, n), v)
}

/// Reads the century from bank 1, leaving the bank bit as it was.
fn century<B: Backend>(b: &mut B) -> u8 {
    let a = reg(b, REG_A);
    put(b, REG_A, a | A_BANK);
    let c = reg(b, CENTURY);
    put(b, REG_A, a);
    c
}

/// Returns `None` if the update flag never clears.
pub fn read_time<B: Backend>(b: &mut B) -> Option<Time> {
    let mut polls = 0;
    while reg(b, REG_A) & A_UIP != 0 {
        polls += 1;
        if polls > UIP_POLLS {
            return None;
        }
    }
    let rb = reg(b, REG_B);
    let conv = |v: u8| if rb & B_DM != 0 { v } else { bcd_to_bin(v) };
    let second = conv(reg(b, SEC));
    let minute = conv(reg(b, MIN));
    let raw_hour = reg(b, HOUR);
    let hour = if rb & B_24H != 0 {
        conv(raw_hour)
    } else {
        // 12-hour: bit 7 is PM, 12 is the first hour of its half
        let h = conv(raw_hour & 0x7f) % 12;
        if raw_hour & 0x80 != 0 { h + 12 } else { h }
    };
    let weekday = conv(reg(b, WEEKDAY));
    let day = conv(reg(b, DATE));
    let month = conv(reg(b, MONTH));
    let yy = conv(reg(b, YEAR));
    let c = century(b);
    let c = conv(c);
    let year = if (19..=99).contains(&c) { c as u16 * 100 + yy as u16 } else if yy >= 70 { 1900 + yy as u16 } else { 2000 + yy as u16 };
    Some(Time { year, month, day, hour, minute, second, weekday: weekday.wrapping_sub(1) % 7 })
}

/// Sets the clock: updates stop (SET), the fields go in the chip's own data mode, SET clears.
pub fn write_time<B: Backend>(b: &mut B, t: &Time) {
    let rb = reg(b, REG_B);
    put(b, REG_B, rb | B_SET);
    let conv = |v: u8| if rb & B_DM != 0 { v } else { bin_to_bcd(v) };
    put(b, SEC, conv(t.second));
    put(b, MIN, conv(t.minute));
    let hour = if rb & B_24H != 0 {
        conv(t.hour)
    } else {
        let pm = t.hour >= 12;
        let h12 = if t.hour % 12 == 0 { 12 } else { t.hour % 12 };
        conv(h12) | if pm { 0x80 } else { 0 }
    };
    put(b, HOUR, hour);
    put(b, WEEKDAY, conv(t.weekday % 7 + 1));
    put(b, DATE, conv(t.day));
    put(b, MONTH, conv(t.month));
    put(b, YEAR, conv((t.year % 100) as u8));
    let a = reg(b, REG_A);
    put(b, REG_A, a | A_BANK);
    put(b, CENTURY, conv((t.year / 100) as u8));
    put(b, REG_A, a);
    put(b, REG_B, rb & !B_SET);
}

#[cfg(test)]
mod tests {
    use super::*;
    use o2hw::rec::{Op, Recorder};

    #[test]
    fn bcd_round_trips() {
        for v in 0..100u8 {
            assert_eq!(bcd_to_bin(bin_to_bcd(v)), v);
        }
        assert_eq!(bin_to_bcd(59), 0x59);
        assert_eq!(bcd_to_bin(0x23), 23);
    }

    fn chip(r: &mut Recorder, rb: u8, regs: &[(u32, u8)], century: u8) {
        r.set_reg8(dev_byte(RTC, REG_A), 0);
        r.set_reg8(dev_byte(RTC, REG_B), rb);
        for &(n, v) in regs {
            r.set_reg8(dev_byte(RTC, n), v);
        }
        r.set_reg8(dev_byte(RTC, CENTURY), century);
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
        r.queue_raw(8, dev_byte(RTC, REG_A), A_UIP as u64);
        r.queue_raw(8, dev_byte(RTC, REG_A), A_UIP as u64);
        read_time(&mut r).unwrap();
        let polls = r.ops.iter().filter(|o| matches!(o, Op::Load8(a, _) if *a == dev_byte(RTC, REG_A))).count();
        assert!(polls >= 3);
    }

    #[test]
    fn reading_the_century_restores_the_bank_bit() {
        let mut r = Recorder::new();
        chip(&mut r, B_DM | B_24H, &[], 20);
        r.set_reg8(dev_byte(RTC, REG_A), 0x20);
        read_time(&mut r).unwrap();
        let a_writes: std::vec::Vec<u8> =
            r.stores8().iter().filter(|(a, _)| *a == dev_byte(RTC, REG_A)).map(|&(_, v)| v).collect();
        assert_eq!(a_writes, [0x30, 0x20]);
    }

    #[test]
    fn writing_stops_updates_and_uses_the_chips_mode() {
        let mut r = Recorder::new();
        chip(&mut r, B_24H, &[], 0); // BCD, 24-hour
        let t = Time { year: 2026, month: 11, day: 23, hour: 13, minute: 34, second: 56, weekday: 3 };
        write_time(&mut r, &t);
        let w = r.stores8();
        let at = |n: u32| w.iter().find(|(a, _)| *a == dev_byte(RTC, n)).map(|&(_, v)| v);
        assert_eq!(w.first(), Some(&(dev_byte(RTC, REG_B), B_24H | B_SET)));
        assert_eq!(w.last(), Some(&(dev_byte(RTC, REG_B), B_24H)));
        assert_eq!(at(SEC), Some(0x56));
        assert_eq!(at(HOUR), Some(0x13));
        assert_eq!(at(YEAR), Some(0x26));
        assert_eq!(at(CENTURY), Some(0x20));
        assert_eq!(at(WEEKDAY), Some(0x04));
    }
}
