//! The Dallas/Maxim DS1685 (DS1687 in the Octane) real-time clock on the IOC3's byte bus: a latched
//! address port and a data port, each a byte wide. Registers, bit positions and the update cycle are
//! the datasheet's (Maxim 19-5215, established); the two ports are the IOC3 offsets Linux and OpenBSD
//! use (software expectation). Only the clock is driven; the user RAM is the PROM's.
#![no_std]

use mmio::Io;

/// Byte-bus select 1 (address latch) and select 2 (data), as offsets from the IOC3 memory BAR0.
pub const ADDRESS_PORT: u64 = 0x0a_0000;
pub const DATA_PORT: u64 = 0x0c_0000;

const SECONDS: u8 = 0x00;
const MINUTES: u8 = 0x02;
const HOURS: u8 = 0x04;
const WEEKDAY: u8 = 0x06;
const DAY: u8 = 0x07;
const MONTH: u8 = 0x08;
const YEAR: u8 = 0x09;
const CONTROL_A: u8 = 0x0a;
const CONTROL_B: u8 = 0x0b;
const CONTROL_D: u8 = 0x0d;
/// Bank 1 only.
const CENTURY: u8 = 0x48;

/// Control A: update in progress, and the bank select (DV0) for registers 40h to 7Fh.
const UIP: u8 = 0x80;
const BANK1: u8 = 0x10;
/// Control B: stop the update cycle while the time is written, binary (not BCD) fields, 24-hour mode.
const SET: u8 = 0x80;
const BINARY: u8 = 0x04;
const HOURS_24: u8 = 0x02;
/// Control D: the battery is good.
const VRT: u8 = 0x80;
/// In 12-hour mode the hour byte's bit 7 is PM.
const PM: u8 = 0x80;

/// Reads of control A that may find the update cycle running before the read gives up (the cycle
/// is 244 microseconds long in the datasheet).
const UIP_POLLS: u32 = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// 0 is Sunday.
    pub weekday: u8,
}

struct Bus<'a, B: Io> {
    b: &'a mut B,
    bar0: u64,
}

impl<B: Io> Bus<'_, B> {
    fn read(&mut self, reg: u8) -> u8 {
        self.b.write8(self.bar0 + ADDRESS_PORT, reg);
        self.b.read8(self.bar0 + DATA_PORT)
    }
    fn write(&mut self, reg: u8, v: u8) {
        self.b.write8(self.bar0 + ADDRESS_PORT, reg);
        self.b.write8(self.bar0 + DATA_PORT, v);
    }
}

fn from_bcd(v: u8) -> Option<u8> {
    let (hi, lo) = (v >> 4, v & 15);
    (hi < 10 && lo < 10).then_some(hi * 10 + lo)
}

fn to_bcd(v: u8) -> u8 {
    (v / 10) << 4 | v % 10
}

/// A field in the format Control B selects.
fn decode(v: u8, binary: bool) -> Option<u8> {
    if binary { Some(v) } else { from_bcd(v) }
}

fn encode(v: u8, binary: bool) -> u8 {
    if binary { v } else { to_bcd(v) }
}

/// The hour, 0 to 23, from the register and the 24/12 mode.
fn hour_of(raw: u8, binary: bool, h24: bool) -> Option<u8> {
    if h24 {
        return decode(raw & 0x3f, binary).filter(|&h| h < 24);
    }
    let h = decode(raw & 0x1f, binary).filter(|h| (1..=12).contains(h))? % 12;
    Some(if raw & PM != 0 { h + 12 } else { h })
}

fn hour_reg(h: u8, binary: bool, h24: bool) -> u8 {
    if h24 {
        return encode(h, binary);
    }
    let pm = if h >= 12 { PM } else { 0 };
    pm | encode(if h % 12 == 0 { 12 } else { h % 12 }, binary)
}

fn plausible(t: &Time) -> bool {
    (1..=12).contains(&t.month) && (1..=31).contains(&t.day) && t.hour < 24 && t.minute < 60 && t.second < 60 && t.weekday < 7
}

/// Bank 1 extended registers: control A holds the power-active bit (PAB), control B the kick-start and battery enables.
const X_CONTROL_A: u8 = 0x4a;
const X_CONTROL_B: u8 = 0x4b;
const STATUS_E: u8 = 0x0e;
const PAB: u8 = 0x08;

/// IRIX's `cpu_soft_powerdown` on the Octane: select bank 1 with the oscillator on, keep the two bits of extended control B it keeps
/// and enable kick-start and the auxiliary battery, then set PAB, which switches the supply off. The caller repeats `power_off_pass`.
pub fn power_off<B: Io>(b: &mut B, bar0: u64) {
    let mut bus = Bus { b, bar0 };
    bus.write(CONTROL_A, 0x30);
    let old = bus.read(X_CONTROL_B);
    bus.write(X_CONTROL_B, (old & 0x2a) | 0x81);
    power_off_pass(bus.b, bar0);
}

/// One pass of IRIX's loop: PAB again and a read of status register E. IRIX waits 10 seconds between passes.
pub fn power_off_pass<B: Io>(b: &mut B, bar0: u64) {
    let mut bus = Bus { b, bar0 };
    bus.write(X_CONTROL_A, PAB);
    bus.read(STATUS_E);
}

/// Reads the time, `None` if the battery flag is clear or the registers hold no valid date. The read
/// waits out an update cycle so the fields are one instant.
pub fn read_time<B: Io>(b: &mut B, bar0: u64) -> Option<Time> {
    let mut bus = Bus { b, bar0 };
    if bus.read(CONTROL_D) & VRT == 0 {
        return None;
    }
    let mode = bus.read(CONTROL_B);
    let (binary, h24) = (mode & BINARY != 0, mode & HOURS_24 != 0);
    let mut polls = 0;
    while bus.read(CONTROL_A) & UIP != 0 {
        polls += 1;
        if polls > UIP_POLLS {
            return None;
        }
    }
    let (sec, min, hour, wday, day, month, year) = (
        bus.read(SECONDS),
        bus.read(MINUTES),
        bus.read(HOURS),
        bus.read(WEEKDAY),
        bus.read(DAY),
        bus.read(MONTH),
        bus.read(YEAR),
    );
    let a = bus.read(CONTROL_A);
    bus.write(CONTROL_A, a | BANK1);
    let century = bus.read(CENTURY);
    bus.write(CONTROL_A, a & !BANK1);
    let year = decode(year, binary)? as u16;
    // a clock that holds no century byte gets the pivot Linux's driver uses for the same part
    let century = match decode(century, binary) {
        Some(c) if (19..=21).contains(&c) => c as u16,
        _ => if year >= 70 { 19 } else { 20 },
    };
    let t = Time {
        second: decode(sec & 0x7f, binary)?,
        minute: decode(min & 0x7f, binary)?,
        hour: hour_of(hour, binary, h24)?,
        weekday: wday.wrapping_sub(1) & 7,
        day: decode(day & 0x3f, binary)?,
        month: decode(month & 0x1f, binary)?,
        year: century * 100 + year,
    };
    plausible(&t).then_some(t)
}

/// Sets the time: the update cycle is stopped with SET while the fields are written in the format
/// the chip is in, then released; the oscillator control is left as found.
pub fn write_time<B: Io>(b: &mut B, bar0: u64, t: &Time) {
    let mut bus = Bus { b, bar0 };
    let mode = bus.read(CONTROL_B);
    let (binary, h24) = (mode & BINARY != 0, mode & HOURS_24 != 0);
    bus.write(CONTROL_B, mode | SET);
    bus.write(SECONDS, encode(t.second, binary));
    bus.write(MINUTES, encode(t.minute, binary));
    bus.write(HOURS, hour_reg(t.hour, binary, h24));
    bus.write(WEEKDAY, t.weekday + 1);
    bus.write(DAY, encode(t.day, binary));
    bus.write(MONTH, encode(t.month, binary));
    bus.write(YEAR, encode((t.year % 100) as u8, binary));
    let a = bus.read(CONTROL_A);
    bus.write(CONTROL_A, a | BANK1);
    bus.write(CENTURY, encode((t.year / 100) as u8, binary));
    bus.write(CONTROL_A, a & !BANK1);
    bus.write(CONTROL_B, mode & !SET);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    extern crate std;
    use std::vec::Vec;

    /// The chip behind the two ports: a latched register number, 128 bytes, the bank bit routing 40h to
    /// 7Fh, and control A's UIP computed from a count of reads (set for the first `uip_reads` of them).
    struct Chip {
        bar0: u64,
        latch: u8,
        regs: BTreeMap<(bool, u8), u8>,
        uip_reads: u32,
        log: Vec<(u8, bool, u8)>,
    }

    impl Chip {
        fn new(bar0: u64) -> Chip {
            let mut c = Chip { bar0, latch: 0, regs: BTreeMap::new(), uip_reads: 0, log: Vec::new() };
            c.regs.insert((false, CONTROL_D), VRT);
            c.regs.insert((false, CONTROL_A), 0x20);
            c.regs.insert((false, CONTROL_B), 0x06);
            c
        }
        fn bank(&self) -> bool {
            self.regs[&(false, CONTROL_A)] & BANK1 != 0
        }
        fn key(&self) -> (bool, u8) {
            (if self.latch >= 0x40 { self.bank() } else { false }, self.latch)
        }
        fn set(&mut self, reg: u8, v: u8) {
            self.regs.insert((false, reg), v);
        }
    }

    impl Io for Chip {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            assert_eq!((pa, bytes), (self.bar0 + DATA_PORT, 1), "reads go to the data port, a byte at a time");
            if self.latch == CONTROL_A && self.uip_reads > 0 {
                self.uip_reads -= 1;
                return (self.regs[&(false, CONTROL_A)] | UIP) as u64;
            }
            self.regs.get(&self.key()).copied().unwrap_or(0) as u64
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            assert_eq!(bytes, 1);
            if pa == self.bar0 + ADDRESS_PORT {
                self.latch = v as u8 & 0x7f;
            } else {
                assert_eq!(pa, self.bar0 + DATA_PORT);
                self.log.push((self.latch, self.bank(), v as u8));
                let k = self.key();
                self.regs.insert(k, v as u8);
            }
        }
        fn sync(&mut self) {}
    }

    const BAR0: u64 = 0x1f60_0000;

    fn fill(c: &mut Chip, bcd: bool, regs: [u8; 7], century: u8) {
        let f = |v: u8| if bcd { to_bcd(v) } else { v };
        c.set(CONTROL_B, if bcd { 0x02 } else { 0x06 });
        for (r, v) in [SECONDS, MINUTES, HOURS, WEEKDAY, DAY, MONTH, YEAR].into_iter().zip(regs) {
            c.set(r, if r == WEEKDAY { v } else { f(v) });
        }
        c.regs.insert((true, CENTURY), f(century));
    }

    #[test]
    fn powering_off_selects_bank_1_keeps_two_battery_bits_and_then_sets_pab() {
        let mut c = Chip::new(BAR0);
        c.regs.insert((true, 0x4b), 0xff);
        power_off(&mut c, BAR0);
        assert_eq!(c.log, [(0x0a, false, 0x30), (0x4b, true, 0xab), (0x4a, true, 0x08)]);
    }

    #[test]
    fn a_power_off_pass_sets_pab_again_and_reads_the_status_register() {
        let mut c = Chip::new(BAR0);
        c.set(CONTROL_A, 0x30);
        power_off_pass(&mut c, BAR0);
        assert_eq!(c.log, [(0x4a, true, 0x08)]);
    }

    #[test]
    fn a_binary_clock_reads_back_what_the_fields_say() {
        let mut c = Chip::new(BAR0);
        fill(&mut c, false, [45, 30, 13, 2, 23, 11, 26], 20);
        assert_eq!(read_time(&mut c, BAR0), Some(Time { year: 2026, month: 11, day: 23, hour: 13, minute: 30, second: 45, weekday: 1 }));
    }

    #[test]
    fn a_bcd_clock_is_decoded_the_same_way() {
        let mut c = Chip::new(BAR0);
        fill(&mut c, true, [59, 59, 23, 7, 31, 12, 99], 19);
        assert_eq!(read_time(&mut c, BAR0), Some(Time { year: 1999, month: 12, day: 31, hour: 23, minute: 59, second: 59, weekday: 6 }));
    }

    #[test]
    fn twelve_hour_mode_carries_pm_in_bit_7() {
        let mut c = Chip::new(BAR0);
        fill(&mut c, false, [0, 0, 0, 1, 1, 1, 26], 20);
        c.set(CONTROL_B, 0x04); // binary, 12-hour
        c.set(HOURS, 12); // 12 am
        assert_eq!(read_time(&mut c, BAR0).unwrap().hour, 0);
        c.set(HOURS, PM | 12);
        assert_eq!(read_time(&mut c, BAR0).unwrap().hour, 12);
        c.set(HOURS, PM | 3);
        assert_eq!(read_time(&mut c, BAR0).unwrap().hour, 15);
    }

    #[test]
    fn a_missing_century_byte_follows_the_two_digit_pivot() {
        let mut c = Chip::new(BAR0);
        fill(&mut c, false, [0, 0, 0, 1, 1, 1, 26], 0);
        assert_eq!(read_time(&mut c, BAR0).unwrap().year, 2026);
        c.set(YEAR, 99);
        assert_eq!(read_time(&mut c, BAR0).unwrap().year, 1999);
    }

    #[test]
    fn the_read_waits_for_the_update_cycle_and_gives_up_on_a_stuck_one() {
        let mut c = Chip::new(BAR0);
        fill(&mut c, false, [1, 2, 3, 4, 5, 6, 26], 20);
        c.uip_reads = 5;
        assert_eq!(read_time(&mut c, BAR0).unwrap().second, 1);
        assert_eq!(c.uip_reads, 0);
        c.uip_reads = u32::MAX;
        assert_eq!(read_time(&mut c, BAR0), None);
    }

    #[test]
    fn a_dead_battery_or_an_empty_calendar_is_no_time() {
        let mut c = Chip::new(BAR0);
        assert_eq!(read_time(&mut c, BAR0), None, "all zeros: month 0");
        fill(&mut c, false, [1, 2, 3, 4, 5, 6, 26], 20);
        c.set(CONTROL_D, 0);
        assert_eq!(read_time(&mut c, BAR0), None);
    }

    #[test]
    fn writing_stops_the_update_cycle_and_round_trips_in_either_format() {
        for mode in [0x06u8, 0x02, 0x04, 0x00] {
            let mut c = Chip::new(BAR0);
            c.set(CONTROL_B, mode);
            let t = Time { year: 2026, month: 11, day: 24, hour: 21, minute: 5, second: 9, weekday: 2 };
            write_time(&mut c, BAR0, &t);
            assert_eq!(c.log.first(), Some(&(CONTROL_B, false, mode | SET)), "SET goes first, mode {mode:#x}");
            assert_eq!(c.log.last(), Some(&(CONTROL_B, false, mode)), "and is cleared last");
            assert_eq!(c.regs[&(false, CONTROL_A)] & BANK1, 0, "the bank is put back");
            assert_eq!(read_time(&mut c, BAR0), Some(t), "mode {mode:#x}");
        }
    }

    #[test]
    fn the_century_is_written_in_bank_1() {
        let mut c = Chip::new(BAR0);
        write_time(&mut c, BAR0, &Time { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0, weekday: 0 });
        assert!(c.log.contains(&(CENTURY, true, 20)));
    }
}
