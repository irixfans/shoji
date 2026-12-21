//! Dallas DS1386 (Indy) and DS1286 (Indigo2) real-time clock: the same 14 registers, BCD, one
//! register per word. The CPU reads and writes each as a 32-bit word with the byte in bits 7:0, as the
//! stock PROM and the IRIX kernel do (chips platforms/ip22/prom-environment.md, devices/ds1286).
#![no_std]

use mmio::Io;

/// On the HPC3 byte bus, 0x60000 above the first HPC3 (0x1fb80000).
pub const RTC: u32 = 0x1fbe_0000;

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

/// Base the PROM and IRIX write against: the year register holds `year - 1940` (chips
/// devices/ds1286/README.md, established for the PROM and IRIX 6.5.22).
pub const YEAR_PIVOT: u16 = 1940;
/// IRIX reads a byte below this as `1970 + yy`, the miniroot's base; otherwise `1940 + yy`.
pub const YEAR_SPLIT: u8 = 45;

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

/// IRIX's read rule: below 45 the byte counts from 1970, else from 1940.
pub fn decode_year(r: u8) -> Option<u16> {
    let yy = unbcd(r)?;
    Some(if yy < YEAR_SPLIT { 1970 } else { YEAR_PIVOT } + yy as u16)
}

/// Writes `year - 1940` like IRIX. A year below 1985 would read back 30 years late under the
/// split above and 2040 gives an invalid byte, so those are refused.
pub fn encode_year(year: u16) -> Option<u8> {
    let yy = year.checked_sub(YEAR_PIVOT).filter(|&y| (YEAR_SPLIT as u16..100).contains(&y))?;
    Some(bcd(yy as u8))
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
pub fn seconds<H: Io>(h: &mut H) -> Option<u8> {
    unbcd(get(h, SECONDS))
}

fn get<H: Io>(h: &mut H, n: u32) -> u8 {
    h.read32(reg(n)) as u8
}

fn put<H: Io>(h: &mut H, n: u32, v: u8) {
    h.write32(reg(n), v as u32);
}

/// Reads the clock; `None` when a register is not valid BCD (a dead battery reads as garbage).
pub fn read_time<H: Io>(h: &mut H) -> Option<Time> {
    let cmd = get(h, COMMAND);
    put(h, COMMAND, cmd | CMD_FREEZE);
    let r = |h: &mut H, n| get(h, n);
    let (s, mi, ho, da, mo, ye) = (r(h, SECONDS), r(h, MINUTES), r(h, HOURS), r(h, DATE), r(h, MONTH), r(h, YEAR));
    put(h, COMMAND, cmd);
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
pub fn write_time<H: Io>(h: &mut H, t: &Time) -> bool {
    let Some(ye) = encode_year(t.year) else { return false };
    let cmd = get(h, COMMAND);
    put(h, COMMAND, cmd | CMD_FREEZE);
    put(h, SECONDS, bcd(t.second));
    put(h, MINUTES, bcd(t.minute));
    put(h, HOURS, bcd(t.hour));
    put(h, DAY, weekday(t.year, t.month, t.day) + 1);
    put(h, DATE, bcd(t.day));
    put(h, MONTH, bcd(t.month));
    put(h, YEAR, ye);
    put(h, COMMAND, cmd);
    true
}

const HOUR_ALARM: u32 = 5;
const WATCHDOG_HUNDREDTHS: u32 = 12;
const WATCHDOG_SECONDS: u32 = 13;
/// Command bit 3 masks the watchdog alarm, bit 2 the time-of-day alarm, and bit 0 flags the time-of-day alarm.
const CMD_WATCHDOG_MASK: u8 = 0x08;
const CMD_ALARM_MASK: u8 = 0x04;
const CMD_ALARM_FLAG: u8 = 0x01;

/// What IRIX's `cpu_powerdown` does to the clock first: mask the watchdog alarm and zero the watchdog, so the stop reads as deliberate.
pub fn power_off_setup<H: Io>(h: &mut H) {
    let cmd = get(h, COMMAND);
    put(h, COMMAND, cmd | CMD_WATCHDOG_MASK);
    put(h, WATCHDOG_HUNDREDTHS, 0);
    put(h, WATCHDOG_SECONDS, 0);
}

/// One pass of IRIX's power-off loop on the clock: an alarm that fires while power goes out is masked and cleared by reading the hour alarm.
pub fn power_off_poll<H: Io>(h: &mut H) {
    let cmd = get(h, COMMAND);
    if cmd & CMD_ALARM_FLAG != 0 {
        put(h, COMMAND, cmd | CMD_ALARM_MASK);
        get(h, HOUR_ALARM);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    const CMD: u64 = RTC as u64 + 0x2c;

    #[test]
    fn powering_off_masks_the_watchdog_alarm_and_zeroes_its_registers() {
        let mut r = Recorder::new();
        r.regs.insert(CMD, 0x10);
        power_off_setup(&mut r);
        assert_eq!(r.io_writes(), [(CMD, 4, 0x18), (RTC as u64 + 0x30, 4, 0), (RTC as u64 + 0x34, 4, 0)]);
    }

    #[test]
    fn a_pending_alarm_is_masked_and_cleared_by_reading_the_hour_alarm() {
        let mut r = Recorder::new();
        r.regs.insert(CMD, 0x01);
        power_off_poll(&mut r);
        assert_eq!(r.io_writes(), [(CMD, 4, 0x05)]);
        assert!(r.io_reads().contains(&(RTC as u64 + 0x14, 4)));
    }

    #[test]
    fn no_alarm_pending_leaves_the_clock_alone() {
        let mut r = Recorder::new();
        r.regs.insert(CMD, 0x10);
        power_off_poll(&mut r);
        assert_eq!(r.io_writes(), []);
    }
}
