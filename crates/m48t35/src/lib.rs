//! The ST M48T35 timekeeper (design 4.10). The clock is the top eight bytes of its 32 KiB: BCD, byte
//! accesses, no century byte, so years 70 to 99 are 19xx and 0 to 69 are 20xx (the PROM's own rule is
//! **unknown**). The part and window are established (chips, prom-environment); the register layout
//! is a software expectation. Functions take the address of the clock's eight bytes.
#![no_std]

use mmio::Io;

const CONTROL: u64 = 0;
const SECONDS: u64 = 1;
const MINUTES: u64 = 2;
const HOURS: u64 = 3;
const DAY: u64 = 4;
const DATE: u64 = 5;
const MONTH: u64 = 6;
const YEAR: u64 = 7;
/// Control: W freezes the registers for writing, R freezes the read-out copy.
const WRITE: u8 = 0x80;
const READ: u8 = 0x40;
const STOP: u8 = 0x80;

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

pub fn from_bcd(v: u8) -> Option<u8> {
    let (hi, lo) = (v >> 4, v & 15);
    (hi < 10 && lo < 10).then_some(hi * 10 + lo)
}

pub fn to_bcd(v: u8) -> u8 {
    (v / 10) << 4 | v % 10
}

pub fn year_from_two_digits(y: u8) -> u16 {
    if y >= 70 { 1900 + y as u16 } else { 2000 + y as u16 }
}

/// What the year cell counts: two-digit years with a pivot at 70, or cell years from a base year
/// (the IP35 machines' IRIX and OpenBSD use 1968, so 2026 is cell 58; the IP27 machines' OpenBSD 1970).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Years {
    Pivot70,
    Base(u16),
}

impl Years {
    fn year(self, cell: u8) -> u16 {
        match self {
            Years::Pivot70 => year_from_two_digits(cell),
            Years::Base(b) => b + cell as u16,
        }
    }
    fn cell(self, year: u16) -> u8 {
        match self {
            Years::Pivot70 => (year % 100) as u8,
            Years::Base(b) => (year.wrapping_sub(b) % 100) as u8,
        }
    }

    /// The IP27 IRIX leap-cycle marker (2 while the part's four-year leap rule runs a day ahead of the calendar, else 1) for a date
    /// written with this cell count (chips `platforms/ip27/prom-environment.md`, "The leap-cycle cell at 0x3883").
    pub fn leap_cycle(self, year: u16, month: u8) -> u8 {
        match (self.cell(year) % 4, month) {
            (2, 3..) | (3, _) | (0, ..3) => 2,
            _ => 1,
        }
    }
}

/// Byte accesses land at the address XOR `xor` (3 in QEMU's model once the Bridge or XBridge is in little-endian
/// system mode, as the IOC3's UARTs do; observed in a trace of the model's clock reads). Wrap the bus in this
/// so the register functions can name the registers by offset.
pub struct Lanes<'a, B>(pub &'a mut B, pub u64);

impl<B: Io> Io for Lanes<'_, B> {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.0.io_read(if bytes == 1 { pa ^ self.1 } else { pa }, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.0.io_write(if bytes == 1 { pa ^ self.1 } else { pa }, bytes, v)
    }
    fn sync(&mut self) {
        self.0.sync()
    }
}

fn plausible(t: &Time) -> bool {
    (1..=12).contains(&t.month) && (1..=31).contains(&t.day) && t.hour < 24 && t.minute < 60 && t.second < 60
}

/// Reads the time, `None` if the registers hold no valid date (a dead battery reads zeros).
pub fn read_time<B: Io>(b: &mut B, base: u64) -> Option<Time> {
    read_time_with(b, base, Years::Pivot70)
}

/// [`read_time`] with the year cell read as `years` says.
pub fn read_time_with<B: Io>(b: &mut B, base: u64, years: Years) -> Option<Time> {
    let at = |n: u64| base + n;
    let control = b.read8(at(CONTROL));
    b.write8(at(CONTROL), control | READ);
    let mut r = [0u8; 8];
    for (n, v) in r.iter_mut().enumerate().skip(1) {
        *v = b.read8(at(n as u64));
    }
    b.write8(at(CONTROL), control & !READ);
    let t = Time {
        second: from_bcd(r[SECONDS as usize] & 0x7f)?,
        minute: from_bcd(r[MINUTES as usize] & 0x7f)?,
        hour: from_bcd(r[HOURS as usize] & 0x3f)?,
        // NT ignores the weekday, and QEMU's model leaves the cell at 0 until a guest writes it
        weekday: match (r[DAY as usize] & 7).wrapping_sub(1) {
            w @ 0..=6 => w,
            _ => 0,
        },
        day: from_bcd(r[DATE as usize] & 0x3f)?,
        month: from_bcd(r[MONTH as usize] & 0x1f)?,
        year: years.year(from_bcd(r[YEAR as usize])?),
    };
    plausible(&t).then_some(t)
}

/// Sets the time: the registers are frozen with W while they are written, and the oscillator
/// is left running.
pub fn write_time<B: Io>(b: &mut B, base: u64, t: &Time) {
    write_time_with(b, base, t, Years::Pivot70)
}

/// [`write_time`] with the year cell written as `years` says.
pub fn write_time_with<B: Io>(b: &mut B, base: u64, t: &Time, years: Years) {
    let at = |n: u64| base + n;
    let control = b.read8(at(CONTROL));
    b.write8(at(CONTROL), control | WRITE);
    let regs = [
        (SECONDS, to_bcd(t.second) & !STOP),
        (MINUTES, to_bcd(t.minute)),
        (HOURS, to_bcd(t.hour)),
        (DAY, t.weekday + 1),
        (DATE, to_bcd(t.day)),
        (MONTH, to_bcd(t.month)),
        (YEAR, to_bcd(years.cell(t.year))),
    ];
    for (n, v) in regs {
        b.write8(at(n), v);
    }
    b.write8(at(CONTROL), control & !WRITE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;
    extern crate std;
    use std::vec::Vec;

    const C: u64 = 0x0868_7ff8;

    #[test]
    fn bcd_round_trips_and_rejects_bad_digits() {
        for v in 0..100 {
            assert_eq!(from_bcd(to_bcd(v)), Some(v));
        }
        assert_eq!(from_bcd(0x1a), None);
        assert_eq!(from_bcd(0xa0), None);
    }

    #[test]
    fn the_year_pivots_at_70() {
        assert_eq!(year_from_two_digits(69), 2069);
        assert_eq!(year_from_two_digits(70), 1970);
        assert_eq!(year_from_two_digits(99), 1999);
        assert_eq!(year_from_two_digits(0), 2000);
        assert_eq!(year_from_two_digits(26), 2026);
    }

    #[test]
    fn an_unset_weekday_cell_is_not_a_bad_clock() {
        let mut r = Recorder::new();
        for (n, v) in [(1, 0x08), (2, 0x11), (3, 0x07), (4, 0x00), (5, 0x25), (6, 0x11), (7, 0x26)] {
            r.regs.insert(C + n, v);
        }
        assert_eq!(read_time(&mut r, C).map(|t| (t.day, t.weekday)), Some((25, 0)));
    }

    #[test]
    fn a_year_base_counts_cell_years_from_it() {
        assert_eq!(Years::Base(1968).year(58), 2026);
        assert_eq!(Years::Base(1968).cell(2026), 58);
        assert_eq!(Years::Base(1968).cell(2067), 99);
        assert_eq!(Years::Base(1968).cell(2068), 0);
    }

    #[test]
    fn the_leap_cycle_is_2_from_march_of_cell_2_mod_4_to_february_of_cell_0_mod_4() {
        let b = Years::Base(1970);
        // cell 54 is 2024: March 2024 to February 2026 is the part's skewed stretch
        let m = |y, mo| b.leap_cycle(y, mo);
        assert_eq!([m(2024, 2), m(2024, 3), m(2025, 1), m(2025, 12), m(2026, 1), m(2026, 2), m(2026, 3), m(2027, 12), m(2028, 2), m(2028, 3)], [1, 2, 2, 2, 2, 2, 1, 1, 1, 2]);
    }

    #[test]
    fn a_time_is_read_with_the_registers_frozen() {
        let mut r = Recorder::new();
        for (n, v) in [(1, 0x45), (2, 0x30), (3, 0x13), (4, 0x02), (5, 0x23), (6, 0x11), (7, 0x26)] {
            r.regs.insert(C + n, v);
        }
        let t = read_time(&mut r, C).unwrap();
        assert_eq!(t, Time { year: 2026, month: 11, day: 23, hour: 13, minute: 30, second: 45, weekday: 1 });
        let w = r.io_writes();
        assert_eq!(w.first(), Some(&(C, 1, 0x40)), "R set before the read-out");
        assert_eq!(w.last(), Some(&(C, 1, 0x00)), "and cleared after");
    }

    #[test]
    fn lanes_put_each_byte_register_at_its_address_xor_3() {
        let mut r = Recorder::new();
        for (n, v) in [(1, 0x45), (2, 0x30), (3, 0x13), (4, 0x02), (5, 0x23), (6, 0x11), (7, 0x58)] {
            r.regs.insert((C + n) ^ 3, v);
        }
        let t = read_time_with(&mut Lanes(&mut r, 3), C, Years::Base(1968)).unwrap();
        assert_eq!((t.year, t.month, t.day, t.hour, t.minute, t.second), (2026, 11, 23, 13, 30, 45));
        assert_eq!(r.io_writes().first(), Some(&(C ^ 3, 1, 0x40)), "R goes to the control register's lane");
    }

    #[test]
    fn a_dead_battery_is_no_time() {
        let mut r = Recorder::new();
        assert_eq!(read_time(&mut r, C), None);
        r.regs.insert(C + 6, 0x13);
        assert_eq!(read_time(&mut r, C), None);
    }

    #[test]
    fn a_time_is_written_in_bcd_with_the_oscillator_left_running() {
        let mut r = Recorder::new();
        let t = Time { year: 1999, month: 12, day: 31, hour: 23, minute: 59, second: 58, weekday: 5 };
        write_time(&mut r, C, &t);
        let w: Vec<(u64, u64)> = r.io_writes().iter().map(|&(pa, _, v)| (pa - C, v)).collect();
        assert_eq!(w, [(0, 0x80), (1, 0x58), (2, 0x59), (3, 0x23), (4, 6), (5, 0x31), (6, 0x12), (7, 0x99), (0, 0)]);
        r.regs.insert(C + 1, 0x58);
        for (n, v) in [(2, 0x59), (3, 0x23), (4, 6), (5, 0x31), (6, 0x12), (7, 0x99)] {
            r.regs.insert(C + n, v);
        }
        assert_eq!(read_time(&mut r, C), Some(t));
    }
}
