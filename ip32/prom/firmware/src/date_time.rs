//! The clock and the date command: the clock read into an ARC time structure, its set path, the
//! seconds and weekday arithmetic, the date text parser and the monitor's `date` command.
//!
//! A time structure is seven halfwords: year, month, day, hour, minute, second and milliseconds (always 0).
//! Addresses are the firmware's own, so every structure and text is read and written through `ext`.

use crate::date_time_regs::*;
use crate::rt::Global;

const YEAR: u32 = 0;
const MONTH: u32 = 2;
const DAY: u32 = 4;
const HOUR: u32 = 6;
const MINUTE: u32 = 8;
const SECOND: u32 = 10;
const MILLISECOND: u32 = 12;

const SECONDS_PER_DAY: u32 = 86_400;
const SECONDS_PER_YEAR: u32 = 31_536_000;
const FIRST_YEAR: u32 = 1970;
/// Days in each month of a common year.
const MONTH_DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
/// Month names by month number; 0 is the empty name.
const MONTH_NAMES: [&[u8]; 13] = [
    b"\0", b"January\0", b"February\0", b"March\0", b"April\0", b"May\0", b"June\0", b"July\0", b"August\0",
    b"September\0", b"October\0", b"November\0", b"December\0",
];
#[cfg(not(test))]
const TIME_FORMAT: &[u8] = b"%s %u %u, %02u:%02u:%02u GMT\n\0";
#[cfg(not(test))]
const DECIMAL_FORMAT: &[u8] = b"Decimal date: %u %u %u %u %u %u %u.\n\0";
const SWITCH_DECIMAL: &[u8] = b"-d\0";
const EPOCH_TEXT: &[u8] = b"0101000090\0";
const MSG_TIME_INVALID: &[u8] = b"Warning: time invalid, resetting clock to epoch.\n\0";
const MSG_INITIALIZED: &[u8] = b"\nInitialized tod clock.\n\0";
/// The clock's reset value in its own registers, in the order `CLOCK_ORDER` names them.
const EPOCH_REGISTERS: [u8; 8] = [0x00, 0x00, 0x00, 0x01, 0x01, 0x96, 0x19, 0x02];
/// The clock's registers in buffer order: seconds, minutes, hours, day, month, year, century, day of week.
const CLOCK_ORDER: [u32; 8] = [REG_SECONDS, REG_MINUTES, REG_HOURS, REG_DAY, REG_MONTH, REG_YEAR, REG_CENTURY, REG_DAY_OF_WEEK];
const UPDATE_TRIES: u32 = 1_000_000;
/// Bad reads and bad times are counted; the clock is reset while the count before one is under this.
const RESET_LIMIT: u32 = 6;
/// The BCD a number of 100 or more is written as.
const BCD_CLAMP: u32 = 0x99;

static BAD_CLOCK_COUNT: Global<u32> = Global::new(0);
#[cfg(not(test))]
static CLOCK_BUF: Global<[u8; 8]> = Global::new([0; 8]);
#[cfg(not(test))]
static SCRATCH: Global<[u16; 7]> = Global::new([0; 7]);

/// BCD to binary: tens times ten plus units.
pub fn rtc_read_byte_wrapper(bcd: u32) -> u32 {
    ((bcd >> 4) * 10 + (bcd & 0xf)) & 0xffff
}

/// Binary to BCD; 0x99 for 100 and over.
pub fn bcd_from_binary(n: u32) -> u32 {
    if n < 100 { ((n / 10) << 4 | n % 10) & 0xffff } else { BCD_CLAMP }
}

/// Reads the clock's eight registers into the buffer at `buf`, or writes them from it when `write`,
/// after the update in progress ends. 1 when the divider is stopped or the update never ends.
pub fn rtc_read_all(write: bool, buf: u32) -> u32 {
    if ext::rtc_read(REG_A) & A_DIVIDER_MASK != A_DIVIDER_RUNNING {
        return 1;
    }
    let a = ext::rtc_read(REG_A);
    let last = if a & A_BANK_SELECT != 0 {
        ext::rtc_read(REG_A)
    } else {
        let before = ext::rtc_read(REG_A);
        ext::rtc_write(REG_A, before | A_BANK_SELECT);
        ext::rtc_read(REG_A)
    };
    if last & A_UPDATE_IN_PROGRESS != 0 {
        let mut tries = UPDATE_TRIES;
        loop {
            tries -= 1;
            if tries == 0 {
                return 1;
            }
            if ext::rtc_read(REG_A) & A_UPDATE_IN_PROGRESS == 0 {
                break;
            }
        }
    }
    for (i, reg) in CLOCK_ORDER.iter().enumerate() {
        let at = buf + i as u32;
        if write {
            ext::rtc_write(*reg, ext::r8(at));
        } else {
            ext::w8(at, ext::rtc_read(*reg));
        }
    }
    0
}

/// Resets the clock to its epoch, starts it running and reports the reset.
pub fn rtc_init_clock() {
    ext::rtc_write(REG_B, (ext::rtc_read(REG_B) | B_SET_BITS) & !B_BINARY_MODE);
    ext::rtc_write(REG_A, (ext::rtc_read(REG_A) | A_SET_DIVIDER) & !A_CLEAR_BIT_6);
    ext::rtc_write(REG_B, ext::rtc_read(REG_B) & !B_FREEZE);
    let buf = ext::clock_buf();
    for (i, v) in EPOCH_REGISTERS.iter().enumerate() {
        ext::w8(buf + i as u32, *v);
    }
    rtc_read_all(true, buf);
    ext::print0(MSG_INITIALIZED);
}

/// Counts a bad read or time. True while the count before it is under the reset limit.
fn count_bad_clock() -> bool {
    let n = *BAD_CLOCK_COUNT.get();
    *BAD_CLOCK_COUNT.get() = n.wrapping_add(1);
    n < RESET_LIMIT
}

/// Reads the clock into the time structure at `out`. A clock that will not read, or a time out of range,
/// is reset and read again, but not more than six times over the life of the firmware.
pub fn rtc_get_time(out: u32) {
    let buf = ext::clock_buf();
    while rtc_read_all(false, buf) != 0 {
        if !count_bad_clock() {
            return;
        }
        rtc_init_clock();
    }
    let raw = |i: u32| rtc_read_byte_wrapper(u32::from(ext::r8(buf + i)));
    ext::w16(out + MILLISECOND, 0);
    ext::w16(out + SECOND, raw(0) as u16);
    ext::w16(out + MINUTE, raw(1) as u16);
    ext::w16(out + HOUR, raw(2) as u16);
    ext::w16(out + DAY, raw(3) as u16);
    ext::w16(out + MONTH, raw(4) as u16);
    ext::w16(out + YEAR, (raw(6) * 100 + raw(5)) as u16);
    let field = |o: u32| u32::from(ext::r16(out + o));
    let valid = field(SECOND) < 60
        && field(MINUTE) < 60
        && field(HOUR) < 24
        && (1..32).contains(&field(DAY))
        && (1..13).contains(&field(MONTH));
    if !valid && count_bad_clock() {
        ext::print0(MSG_TIME_INVALID);
        rtc_init_clock();
    }
}

/// Sets the clock from the time structure at `t`: each field as BCD, and the day-of-week byte as the
/// BCD of the seconds since the epoch. Returns the write's status.
pub fn set_clock(t: u32) -> u32 {
    let field = |o: u32| u32::from(ext::r16(t + o));
    let seconds = field(SECOND)
        .wrapping_add(field(MINUTE) * 60)
        .wrapping_add(field(HOUR) * 3600)
        .wrapping_add((field(DAY) * SECONDS_PER_DAY).wrapping_sub(SECONDS_PER_DAY));
    let year = field(YEAR);
    let bytes = [
        bcd_from_binary(field(SECOND)),
        bcd_from_binary(field(MINUTE)),
        bcd_from_binary(field(HOUR)),
        bcd_from_binary(field(DAY)),
        bcd_from_binary(field(MONTH)),
        bcd_from_binary(year % 100),
        bcd_from_binary(year / 100),
        bcd_from_binary(seconds_since_epoch(seconds, year, field(MONTH))),
    ];
    let buf = ext::clock_buf();
    for (i, b) in bytes.iter().enumerate() {
        ext::w8(buf + i as u32, *b as u8);
    }
    rtc_read_all(true, buf)
}

/// Seconds since 1970-01-01 for a time of day and a date: `seconds` plus the days of the months before
/// `month` and of the years before `year`, counting 29 February in every year divisible by four.
pub fn seconds_since_epoch(seconds: u32, year: u32, month: u32) -> u32 {
    let before = month.wrapping_sub(1) as i32;
    let mut s = seconds;
    for days in MONTH_DAYS.iter().take(before.max(0) as usize) {
        s = s.wrapping_add(days * SECONDS_PER_DAY);
    }
    if year & 3 == 0 && before >= 2 {
        s = s.wrapping_add(SECONDS_PER_DAY);
    }
    let mut y = year.wrapping_sub(1) as i32;
    while y >= FIRST_YEAR as i32 {
        s = s.wrapping_add(SECONDS_PER_YEAR);
        if y & 3 == 0 {
            s = s.wrapping_add(SECONDS_PER_DAY);
        }
        y -= 1;
    }
    s
}

/// The day of the week for a count of seconds since 1970. The first four days come out as 5 to 8, as
/// stock does; the rest run 1 to 7.
pub fn weekday(seconds: i32) -> u32 {
    let mut left = seconds;
    let mut days = 0i32;
    let mut year_seconds = SECONDS_PER_YEAR as i32;
    let mut year = FIRST_YEAR;
    loop {
        if year & 3 == 0 {
            year_seconds = (SECONDS_PER_YEAR + SECONDS_PER_DAY) as i32;
        }
        year += 1;
        days += (left.min(year_seconds) as u32 / SECONDS_PER_DAY) as i32;
        if left < year_seconds {
            break;
        }
        left -= year_seconds;
        year_seconds = SECONDS_PER_YEAR as i32;
    }
    if days < 4 { (days + 5) as u32 } else { ((days - 3) % 7 + 1) as u32 }
}

/// Seconds since 1970 of the time the clock reads, with the months and years counted as
/// `seconds_since_epoch` does (for a month of 13 or less).
pub fn time_to_seconds() -> u32 {
    let t = ext::get_time();
    let field = |o: u32| u32::from(ext::r16(t + o));
    let mut s = field(SECOND).wrapping_add(field(MINUTE) * 60).wrapping_add(field(HOUR) * 3600);
    if field(DAY) > 0 {
        s = s.wrapping_add((field(DAY) * SECONDS_PER_DAY).wrapping_sub(SECONDS_PER_DAY));
    }
    if field(MONTH) > 1 {
        for days in MONTH_DAYS.iter().take((field(MONTH) - 1) as usize) {
            s = s.wrapping_add(days * SECONDS_PER_DAY);
        }
    }
    s.wrapping_add(field(YEAR).wrapping_mul(SECONDS_PER_YEAR))
}

/// Two decimal digits at `at` as a number; None unless both are digits.
fn pair(at: u32) -> Option<u16> {
    let (hi, lo) = (ext::r8(at), ext::r8(at + 1));
    (ext::is_digit(hi) && ext::is_digit(lo)).then(|| u16::from(hi - b'0') * 10 + u16::from(lo - b'0'))
}

/// Parses MMDDhhmm[[CC]YY][.SS] into the time structure at `out`, writing each field as it is read. A
/// year of two digits is 20YY below 70 and 19YY otherwise, and the year starts as the clock's. Fields
/// are not range checked. 0, or -1 when the text is too short or has a stray character; the fields
/// read before the fault stay written.
pub fn parse_date(out: u32, text: u32) -> i32 {
    ext::w16(out + YEAR, ext::r16(ext::get_time()));
    ext::w16(out + SECOND, 0);
    ext::w16(out + MILLISECOND, 0);
    if ext::strlen(text) < 8 {
        return -1;
    }
    for (i, field) in [MONTH, DAY, HOUR, MINUTE].into_iter().enumerate() {
        match pair(text + 2 * i as u32) {
            Some(v) => ext::w16(out + field, v),
            None => return -1,
        }
    }
    let mut p = 8u32;
    let mut c = ext::r8(text + p);
    if c != b'.' && c != 0 && ext::r8(text + p + 1) != 0 {
        let Some(yy) = pair(text + p) else { return -1 };
        let mut year = u32::from(yy);
        p += 2;
        c = ext::r8(text + p);
        if c != 0 && c != b'.' && ext::r8(text + p + 1) != 0 {
            let Some(low) = pair(text + p) else { return -1 };
            year = year * 100 + u32::from(low);
            p += 2;
        } else {
            year += if year < 70 { 2000 } else { 1900 };
        }
        ext::w16(out + YEAR, year as u16);
        c = ext::r8(text + p);
    }
    if c == b'.' {
        if ext::r8(text + p + 1) == 0 || ext::r8(text + p + 2) == 0 {
            return -1;
        }
        match pair(text + p + 1) {
            Some(v) => ext::w16(out + SECOND, v),
            None => return -1,
        }
        p += 3;
        c = ext::r8(text + p);
    }
    if c == 0 { 0 } else { -1 }
}

/// The scratch time structure parsed dates and read clocks go through.
fn scratch() -> u32 {
    ext::scratch_time()
}

/// Prints the time the clock reads as "Month D YYYY, hh:mm:ss GMT". Returns what the print returns.
fn print_time() -> u32 {
    let t = ext::get_time();
    let field = |o: u32| u32::from(ext::r16(t + o));
    ext::print_time(field(MONTH) as u16, field(DAY), field(YEAR), field(HOUR), field(MINUTE), field(SECOND))
}

/// `date`: shows the time; `date -d` shows its fields as numbers; `date MMDDhhmm[[CC]YY][.SS]` sets the
/// clock and shows it. Returns 1 for a bad date or another number of arguments.
pub fn date_command(argc: u32, argv: u32, _env: u32, _table: u32) -> u32 {
    match argc {
        1 => {}
        2 => {
            let text = ext::argument(argv + 4);
            if ext::str_is(text, SWITCH_DECIMAL) {
                let t = ext::get_time();
                let field = |o: u32| ext::r16(t + o);
                ext::print_decimal([field(YEAR), field(MONTH), field(DAY), field(HOUR), field(MINUTE), field(SECOND), field(MILLISECOND)]);
                return 0;
            }
            if parse_date(scratch(), text) < 0 {
                return 1;
            }
            set_clock(scratch());
        }
        _ => return 1,
    }
    print_time();
    0
}

/// Sets the clock to the epoch text and shows it. Returns what the print returns.
pub fn epoch_command() -> u32 {
    parse_date(scratch(), ext::static_addr(EPOCH_TEXT));
    set_clock(scratch());
    print_time()
}

/// Reads the clock into a scratch structure and returns 0.
pub fn scratch_read() -> u32 {
    rtc_get_time(scratch());
    0
}

#[cfg(not(test))]
mod ext {
    use crate::regs::{ISA_REG_STRIDE, ISA_WINDOW};

    pub fn rtc_read(reg: u32) -> u8 {
        crate::hw::r8(ISA_WINDOW + reg * ISA_REG_STRIDE)
    }
    pub fn rtc_write(reg: u32, v: u8) {
        crate::hw::w8(ISA_WINDOW + reg * ISA_REG_STRIDE, v)
    }
    pub fn r8(a: u32) -> u8 {
        crate::hw::r8(a)
    }
    pub fn w8(a: u32, v: u8) {
        crate::hw::w8(a, v)
    }
    pub fn r16(a: u32) -> u16 {
        crate::be::Be::be(unsafe { core::ptr::read_volatile(a as usize as *const u16) })
    }
    pub fn w16(a: u32, v: u16) {
        unsafe { core::ptr::write_volatile(a as usize as *mut u16, crate::be::Be::be(v)) }
    }
    pub fn argument(a: u32) -> u32 {
        crate::libc_string_mem::ram::lw_native(a)
    }
    pub fn get_time() -> u32 {
        crate::arcs_io::GetTime()
    }
    pub fn clock_buf() -> u32 {
        super::clock_buf_addr()
    }
    pub fn scratch_time() -> u32 {
        super::scratch_addr()
    }
    pub fn strlen(s: u32) -> u32 {
        crate::libc_string_mem::strlen_046cc4(s as usize as *const u8)
    }
    pub fn str_is(s: u32, want: &'static [u8]) -> bool {
        crate::libc_string_mem::strcmp(s as usize as *const u8, want.as_ptr()) == 0
    }
    pub fn is_digit(c: u8) -> bool {
        crate::libc_string_mem::ctype_flags(i32::from(c)) & 4 != 0
    }
    pub fn static_addr(bytes: &'static [u8]) -> u32 {
        bytes.as_ptr() as usize as u32
    }
    pub fn print0(fmt: &'static [u8]) -> u32 {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr()) as u32 }
    }
    pub fn print_time(month: u16, day: u32, year: u32, hour: u32, minute: u32, second: u32) -> u32 {
        let name = super::MONTH_NAMES.get(usize::from(month)).map_or(0, |n| n.as_ptr() as usize as u32);
        unsafe {
            crate::libc_stdio::printf_console(super::TIME_FORMAT.as_ptr(), name, day, year, hour, minute, second) as u32
        }
    }
    pub fn print_decimal(t: [u16; 7]) -> u32 {
        let f = |i: usize| u32::from(t[i]);
        unsafe {
            crate::libc_stdio::printf_console(
                super::DECIMAL_FORMAT.as_ptr(),
                f(1),
                f(2),
                f(0),
                f(3),
                f(4),
                f(5),
                f(6),
            ) as u32
        }
    }
}

#[cfg(not(test))]
fn clock_buf_addr() -> u32 {
    CLOCK_BUF.get().as_mut_ptr() as usize as u32
}

#[cfg(not(test))]
fn scratch_addr() -> u32 {
    SCRATCH.get().as_mut_ptr() as usize as u32
}

#[cfg(test)]
fn clock_buf_addr() -> u32 {
    ext::CLOCK_AT
}

#[cfg(test)]
fn scratch_addr() -> u32 {
    ext::SCRATCH_AT
}

/// Resets the bad-clock count for a test's fresh clock.
#[cfg(test)]
pub fn reset_bad_clock_count() {
    *BAD_CLOCK_COUNT.get() = 0;
}

#[cfg(test)]
pub mod ext {
    use super::*;
    use crate::date_time_regs::REG_A;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// Where the fixture's GetTime structure lives, the clock buffer and the scratch structure.
    pub const TIME_AT: u32 = 0x8106_0be0;
    pub const CLOCK_AT: u32 = 0x8040_0a00;
    pub const SCRATCH_AT: u32 = 0x8040_0800;
    /// Where static texts are copied for the parser to read.
    const STATIC_AT: u32 = 0x8050_0000;

    #[derive(Clone, Debug, PartialEq)]
    pub enum Ev {
        Rd(u32, u8),
        Wr(u32, u8),
        Out(String),
    }

    #[derive(Default)]
    pub struct World {
        pub regs: Vec<u8>,
        pub busy: u32,
        pub mem: HashMap<u32, u8>,
        pub events: Vec<Ev>,
        pub statics: u32,
    }

    thread_local!(pub static WORLD: RefCell<World> = RefCell::new(World::default()));

    /// Clears the clock, memory and the event log for the next scenario.
    pub fn reset() {
        WORLD.with(|w| *w.borrow_mut() = World { regs: vec![0; 256], ..World::default() });
        reset_bad_clock_count();
    }

    pub fn rtc_read(reg: u32) -> u8 {
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            let mut v = w.regs[reg as usize];
            if reg == REG_A && w.busy > 0 {
                w.busy -= 1;
                v |= 0x80;
            }
            w.events.push(Ev::Rd(reg, v));
            v
        })
    }
    pub fn rtc_write(reg: u32, v: u8) {
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            w.events.push(Ev::Wr(reg, v));
            w.regs[reg as usize] = v & if reg == REG_A { 0x7f } else { 0xff };
        })
    }
    pub fn r8(a: u32) -> u8 {
        WORLD.with(|w| w.borrow().mem.get(&a).copied().unwrap_or(0))
    }
    pub fn w8(a: u32, v: u8) {
        WORLD.with(|w| w.borrow_mut().mem.insert(a, v));
    }
    pub fn r16(a: u32) -> u16 {
        u16::from(r8(a)) << 8 | u16::from(r8(a + 1))
    }
    pub fn w16(a: u32, v: u16) {
        w8(a, (v >> 8) as u8);
        w8(a + 1, v as u8);
    }
    pub fn argument(a: u32) -> u32 {
        (0..4).fold(0, |acc, i| acc << 8 | u32::from(r8(a + i)))
    }
    /// GetTime: reads the clock into its structure and returns the structure's address.
    pub fn get_time() -> u32 {
        rtc_get_time(TIME_AT);
        TIME_AT
    }
    pub fn clock_buf() -> u32 {
        clock_buf_addr()
    }
    pub fn scratch_time() -> u32 {
        scratch_addr()
    }
    pub fn strlen(s: u32) -> u32 {
        (0..).take_while(|&i| r8(s + i) != 0).count() as u32
    }
    pub fn str_is(s: u32, want: &'static [u8]) -> bool {
        let got: Vec<u8> = (0..).map(|i| r8(s + i)).take_while(|&c| c != 0).collect();
        got == &want[..want.len() - 1]
    }
    pub fn is_digit(c: u8) -> bool {
        c.is_ascii_digit()
    }
    /// Copies a static text into memory the parser can read, and returns its address.
    pub fn static_addr(bytes: &'static [u8]) -> u32 {
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            let at = STATIC_AT + 0x100 * w.statics;
            w.statics += 1;
            drop(w);
            for (i, b) in bytes.iter().enumerate() {
                w8(at + i as u32, *b);
            }
            at
        })
    }
    fn print(text: String) -> u32 {
        let n = text.chars().count() as u32;
        WORLD.with(|w| w.borrow_mut().events.push(Ev::Out(text)));
        n
    }
    pub fn print0(fmt: &'static [u8]) -> u32 {
        print(String::from_utf8_lossy(&fmt[..fmt.len() - 1]).into_owned())
    }
    pub fn print_time(month: u16, day: u32, year: u32, hour: u32, minute: u32, second: u32) -> u32 {
        let name = MONTH_NAMES.get(usize::from(month)).map_or("(null)".to_string(), |n| {
            String::from_utf8_lossy(&n[..n.len() - 1]).into_owned()
        });
        print(format!("{name} {day} {year}, {hour:02}:{minute:02}:{second:02} GMT\n"))
    }
    pub fn print_decimal(t: [u16; 7]) -> u32 {
        let f = |i: usize| t[i];
        print(format!("Decimal date: {} {} {} {} {} {} {}.\n", f(1), f(2), f(0), f(3), f(4), f(5), f(6)))
    }
}

