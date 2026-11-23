//! Dallas DS1386 (Indy) and DS1286 (Indigo2) real-time clock: the same 14 registers, BCD, one
//! register per word, byte access (DS1386 datasheet; design 4.8).

use crate::hw::Hw;
use crate::map::RTC;

const SECONDS: u32 = 1;
const MINUTES: u32 = 2;
const HOURS: u32 = 4;
const DAY: u32 = 6;
const DATE: u32 = 8;
const MONTH: u32 = 9;
const YEAR: u32 = 10;
const COMMAND: u32 = 11;

/// Command bit 7 holds the user copies of the clock still while they are read or written.
const CMD_FREEZE: u8 = 0x80;
const HOURS_12: u8 = 0x40;
const HOURS_PM: u8 = 0x20;

/// The year register holds two BCD digits. The PROM writes `year - 1940` (observed in iris), so
/// the representable years are 1940 to 2039. Unknown on hardware.
pub const YEAR_PIVOT: u16 = 1940;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

fn reg(n: u32) -> u32 {
    RTC + 4 * n
}

pub fn bcd(v: u8) -> u8 {
    (v / 10) << 4 | (v % 10)
}

pub fn unbcd(v: u8) -> Option<u8> {
    if v & 0xf > 9 || v >> 4 > 9 {
        None
    } else {
        Some((v >> 4) * 10 + (v & 0xf))
    }
}

pub fn decode_year(r: u8) -> Option<u16> {
    unbcd(r).map(|y| YEAR_PIVOT + y as u16)
}

pub fn encode_year(year: u16) -> Option<u8> {
    if (YEAR_PIVOT..YEAR_PIVOT + 100).contains(&year) {
        Some(bcd((year - YEAR_PIVOT) as u8))
    } else {
        None
    }
}

fn decode_hours(r: u8) -> Option<u8> {
    if r & HOURS_12 != 0 {
        let h = unbcd(r & 0x1f)?;
        if !(1..=12).contains(&h) {
            return None;
        }
        Some(h % 12 + if r & HOURS_PM != 0 { 12 } else { 0 })
    } else {
        unbcd(r & 0x3f)
    }
}

/// Day of week, 0 = Sunday (Sakamoto).
pub fn weekday(year: u16, month: u8, day: u8) -> u8 {
    const T: [u16; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    ((y + y / 4 - y / 100 + y / 400 + T[(month - 1) as usize % 12] + day as u16) % 7) as u8
}

/// The seconds register alone, for a tick log: no freeze, so it can be read from an interrupt.
pub fn seconds<H: Hw>(h: &mut H) -> Option<u8> {
    unbcd(h.read8(reg(SECONDS)))
}

/// Reads the clock; `None` when a register is not valid BCD (a dead battery reads as garbage).
pub fn read_time<H: Hw>(h: &mut H) -> Option<Time> {
    let cmd = h.read8(reg(COMMAND));
    h.write8(reg(COMMAND), cmd | CMD_FREEZE);
    let r = |h: &mut H, n| h.read8(reg(n));
    let (s, mi, ho, da, mo, ye) = (r(h, SECONDS), r(h, MINUTES), r(h, HOURS), r(h, DATE), r(h, MONTH), r(h, YEAR));
    h.write8(reg(COMMAND), cmd);
    let t = Time {
        year: decode_year(ye)?,
        month: unbcd(mo & 0x1f)?,
        day: unbcd(da)?,
        hour: decode_hours(ho)?,
        minute: unbcd(mi)?,
        second: unbcd(s)?,
    };
    ((1..=12).contains(&t.month) && (1..=31).contains(&t.day) && t.minute < 60 && t.second < 60).then_some(t)
}

/// Sets the clock in 24-hour mode; false when the year does not fit the register.
pub fn write_time<H: Hw>(h: &mut H, t: &Time) -> bool {
    let Some(ye) = encode_year(t.year) else { return false };
    let cmd = h.read8(reg(COMMAND));
    h.write8(reg(COMMAND), cmd | CMD_FREEZE);
    h.write8(reg(SECONDS), bcd(t.second));
    h.write8(reg(MINUTES), bcd(t.minute));
    h.write8(reg(HOURS), bcd(t.hour));
    h.write8(reg(DAY), weekday(t.year, t.month, t.day) + 1);
    h.write8(reg(DATE), bcd(t.day));
    h.write8(reg(MONTH), bcd(t.month));
    h.write8(reg(YEAR), ye);
    h.write8(reg(COMMAND), cmd);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rec::Recorder;

    fn rtc_reg(n: u32) -> u32 {
        RTC + 4 * n
    }

    #[test]
    fn the_seconds_register_reads_alone_as_bcd() {
        let mut r = Recorder::new();
        r.set(8, rtc_reg(1), 0x59);
        assert_eq!(seconds(&mut r), Some(59));
        r.set(8, rtc_reg(1), 0x5a);
        assert_eq!(seconds(&mut r), None);
        assert_eq!(r.ops.len(), 2, "no freeze: one read each");
    }

    #[test]
    fn the_year_register_holds_1940_to_2039() {
        assert_eq!(encode_year(1940), Some(0x00));
        assert_eq!(encode_year(1999), Some(0x59));
        assert_eq!(encode_year(2024), Some(0x84));
        assert_eq!(encode_year(2039), Some(0x99));
        assert_eq!(encode_year(2040), None);
        assert_eq!(encode_year(1939), None);
        assert_eq!(decode_year(0x84), Some(2024));
        assert_eq!(decode_year(0x9a), None);
    }

    fn set_clock(r: &mut Recorder, regs: [(u32, u8); 6]) {
        for (n, v) in regs {
            r.set(8, rtc_reg(n), v as u32);
        }
    }

    #[test]
    fn the_clock_is_read_by_byte_with_the_user_copies_frozen() {
        let mut r = Recorder::new();
        set_clock(&mut r, [(1, 0x59), (2, 0x30), (4, 0x23), (8, 0x31), (9, 0x12), (10, 0x84)]);
        r.set(8, rtc_reg(11), 0x01);
        let t = read_time(&mut r).unwrap();
        assert_eq!(t, Time { year: 2024, month: 12, day: 31, hour: 23, minute: 30, second: 59 });
        assert_eq!(r.writes8(), [(rtc_reg(11), 0x81), (rtc_reg(11), 0x01)]);
    }

    #[test]
    fn twelve_hour_mode_and_garbage_are_handled() {
        let mut r = Recorder::new();
        set_clock(&mut r, [(1, 0), (2, 0), (4, 0x40 | 0x20 | 0x12), (8, 1), (9, 1), (10, 0x00)]);
        assert_eq!(read_time(&mut r).unwrap().hour, 12);
        r.set(8, rtc_reg(4), 0x40 | 0x12);
        assert_eq!(read_time(&mut r).unwrap().hour, 0);
        r.set(8, rtc_reg(2), 0xff);
        assert!(read_time(&mut r).is_none());
    }

    #[test]
    fn setting_the_clock_writes_24_hour_bcd_and_refuses_an_unrepresentable_year() {
        let mut r = Recorder::new();
        let t = Time { year: 2024, month: 2, day: 29, hour: 7, minute: 5, second: 9 };
        assert!(write_time(&mut r, &t));
        let w = r.writes8();
        assert!(w.contains(&(rtc_reg(1), 0x09)) && w.contains(&(rtc_reg(4), 0x07)) && w.contains(&(rtc_reg(10), 0x84)));
        // 29 Feb 2024 was a Thursday: day register 5 with Sunday as 1
        assert!(w.contains(&(rtc_reg(6), 5)));
        let mut r = Recorder::new();
        assert!(!write_time(&mut r, &Time { year: 2040, ..t }));
        assert!(r.ops.is_empty());
    }
}
