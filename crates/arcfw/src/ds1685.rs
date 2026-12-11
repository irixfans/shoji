//! The DS1685 calendar clock's time of day, for a platform whose clock sits directly in its address
//! space (the O2's MACE ISA window). Registers and the update cycle are the datasheet's (established).
use crate::stage::Time;

/// One register of the chip, 0 to 0x7f; the bank bit in control A selects 0x40 and up.
pub trait Regs {
    fn read(&mut self, n: u8) -> u8;
    fn write(&mut self, n: u8, v: u8);
}

const SECONDS: u8 = 0x00;
const MINUTES: u8 = 0x02;
const HOURS: u8 = 0x04;
const DAY: u8 = 0x07;
const MONTH: u8 = 0x08;
const YEAR: u8 = 0x09;
const CONTROL_A: u8 = 0x0a;
const CONTROL_B: u8 = 0x0b;
/// Bank 1 only.
const CENTURY: u8 = 0x48;
const UIP: u8 = 0x80;
const BANK1: u8 = 0x10;
const BINARY: u8 = 0x04;
const HOURS_24: u8 = 0x02;
const PM: u8 = 0x80;
/// Polls of the update-in-progress flag before giving up; the cycle is 244 microseconds.
const UIP_POLLS: u32 = 100_000;

fn field(v: u8, binary: bool) -> Option<u16> {
    if binary {
        return Some(u16::from(v));
    }
    (v >> 4 < 10 && v & 15 < 10).then(|| u16::from(v >> 4) * 10 + u16::from(v & 15))
}

fn hour(raw: u8, binary: bool, h24: bool) -> Option<u16> {
    if h24 {
        return field(raw & 0x3f, binary).filter(|&h| h < 24);
    }
    let h = field(raw & 0x1f, binary).filter(|h| (1..=12).contains(h))? % 12;
    Some(if raw & PM != 0 { h + 12 } else { h })
}

/// The time, or `None` when the update cycle never ends or the registers hold no valid date. The
/// battery flag is not required: a flat clock reads as an invalid date.
pub fn read_time<R: Regs>(r: &mut R) -> Option<Time> {
    let mode = r.read(CONTROL_B);
    let (binary, h24) = (mode & BINARY != 0, mode & HOURS_24 != 0);
    let mut polls = 0;
    while r.read(CONTROL_A) & UIP != 0 {
        polls += 1;
        if polls > UIP_POLLS {
            return None;
        }
    }
    let (sec, min, hr, day, month, year) = (r.read(SECONDS), r.read(MINUTES), r.read(HOURS), r.read(DAY), r.read(MONTH), r.read(YEAR));
    let a = r.read(CONTROL_A);
    r.write(CONTROL_A, a | BANK1);
    let century = r.read(CENTURY);
    r.write(CONTROL_A, a & !BANK1);
    let year = field(year, binary)?;
    // no century byte: the two-digit pivot Linux's driver uses for the same part
    let century = match field(century, binary) {
        Some(c) if (19..=21).contains(&c) => c,
        _ => if year >= 70 { 19 } else { 20 },
    };
    let t = Time {
        year: century * 100 + year,
        month: field(month & 0x1f, binary)?,
        day: field(day & 0x3f, binary)?,
        hour: hour(hr, binary, h24)?,
        minute: field(min & 0x7f, binary)?,
        second: field(sec & 0x7f, binary)?,
    };
    ((1..=12).contains(&t.month) && (1..=31).contains(&t.day) && t.minute < 60 && t.second < 60).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct Chip {
        regs: BTreeMap<(bool, u8), u8>,
        uip_reads: u32,
        banked: bool,
        log: Vec<(u8, u8)>,
    }

    impl Chip {
        fn new(bcd: bool, t: [u8; 6], century: u8) -> Chip {
            let f = |v: u8| if bcd { (v / 10) << 4 | v % 10 } else { v };
            let mut c = Chip { regs: BTreeMap::new(), uip_reads: 0, banked: false, log: Vec::new() };
            c.regs.insert((false, CONTROL_B), if bcd { 0x02 } else { 0x06 });
            for (r, v) in [SECONDS, MINUTES, HOURS, DAY, MONTH, YEAR].into_iter().zip(t) {
                c.regs.insert((false, r), f(v));
            }
            c.regs.insert((true, CENTURY), f(century));
            c
        }
    }

    impl Regs for Chip {
        fn read(&mut self, n: u8) -> u8 {
            if n == CONTROL_A {
                if self.uip_reads > 0 {
                    self.uip_reads -= 1;
                    return UIP;
                }
                return if self.banked { BANK1 } else { 0 };
            }
            self.regs.get(&(n >= 0x40 && self.banked, n)).copied().unwrap_or(0)
        }
        fn write(&mut self, n: u8, v: u8) {
            self.log.push((n, v));
            if n == CONTROL_A {
                self.banked = v & BANK1 != 0;
            }
        }
    }

    fn t(year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16) -> Time {
        Time { year, month, day, hour, minute, second }
    }

    #[test]
    fn a_binary_clock_reads_back_its_fields() {
        let mut c = Chip::new(false, [45, 30, 13, 23, 11, 26], 20);
        assert_eq!(read_time(&mut c), Some(t(2026, 11, 23, 13, 30, 45)));
    }

    #[test]
    fn a_bcd_clock_reads_the_same_way() {
        let mut c = Chip::new(true, [59, 59, 23, 31, 12, 99], 19);
        assert_eq!(read_time(&mut c), Some(t(1999, 12, 31, 23, 59, 59)));
    }

    #[test]
    fn twelve_hour_mode_carries_pm_in_bit_7() {
        let mut c = Chip::new(false, [0, 0, 0, 1, 1, 26], 20);
        c.regs.insert((false, CONTROL_B), BINARY);
        for (raw, want) in [(12, 0), (PM | 12, 12), (PM | 3, 15), (1, 1)] {
            c.regs.insert((false, HOURS), raw);
            assert_eq!(read_time(&mut c).unwrap().hour, want, "raw {raw:#x}");
        }
    }

    #[test]
    fn a_missing_century_follows_the_two_digit_pivot() {
        let mut c = Chip::new(false, [0, 0, 0, 1, 1, 26], 0);
        assert_eq!(read_time(&mut c).unwrap().year, 2026);
        c.regs.insert((false, YEAR), 99);
        assert_eq!(read_time(&mut c).unwrap().year, 1999);
    }

    #[test]
    fn the_read_waits_out_an_update_and_gives_up_on_a_stuck_one() {
        let mut c = Chip::new(false, [1, 2, 3, 4, 5, 26], 20);
        c.uip_reads = 5;
        assert_eq!(read_time(&mut c).unwrap().second, 1);
        c.uip_reads = u32::MAX;
        assert_eq!(read_time(&mut c), None);
    }

    #[test]
    fn an_empty_or_malformed_calendar_is_no_time() {
        let mut c = Chip::new(false, [0; 6], 0);
        assert_eq!(read_time(&mut c), None, "month 0, day 0");
        let mut c = Chip::new(true, [0, 0, 0, 1, 1, 26], 20);
        c.regs.insert((false, SECONDS), 0x7a);
        assert_eq!(read_time(&mut c), None, "a digit above 9 in a BCD field");
    }

    #[test]
    fn the_century_bank_is_put_back() {
        let mut c = Chip::new(false, [1, 2, 3, 4, 5, 26], 20);
        read_time(&mut c);
        assert_eq!(c.log, [(CONTROL_A, BANK1), (CONTROL_A, 0)]);
    }
}
