//! The monitor's `dump`, `fill`, `get`, `put` and `checksum` commands and the access and number
//! routines under them. The `mem()` device is in `device`; behaviour is in the module's spec.

use crate::memory_commands_regs::*;
use crate::rt::Global;

pub mod device;
pub use device::*;

// 0x8104a690
const MSG_SET_ILLEGAL_SWITCH: &[u8] = b"set_memory: Illegal switch\0";
// 0x8104a6ac
const NAME_FILL: &[u8] = b"fill\0";
// 0x8104ac40
const MSG_GET_ILLEGAL_WIDTH: &[u8] = b"get_memory: Illegal width\0";
// 0x8104ac5c, 0x8104ac60, 0x8104ac68: the gap between values, the repeat marker and the address prefix
const COLUMN_GAP: &[u8] = b"   \0";
const SAME_LINE: &[u8] = b"SAME\n\0";
const HEX_PREFIX: &[u8] = b"0x\0";
// 0x8104ac6c, 0x8104ac70, 0x8104ac74: the three digit-count errors name the same text
const NAME_BC: &[u8] = b"bc\0";
// 0x8104ac78
const DIGITS: &[u8; 16] = b"0123456789abcdef";
// 0x8104ac8c
const MSG_ERROR_IN_COMMAND: &[u8] = b"Error in memory command: %s\n\0";
// 0x8104fec0, 0x8104fed4
const GET_FORMAT: &[u8] = b"0x%x:\t%Ld\t0x%Lx\t'\0";
const GET_TAIL: &[u8] = b"'\n\0";
// 0x81052c30
const CHECKSUM_FORMAT: &[u8] = b"\t%u\n\0";

/// `dump`'s display formats: positive numbers are the radix; the negative one is signed decimal
/// and 1 shows each byte as a character.
const FORMAT_CHARS: i32 = 1;
const FORMAT_BINARY: i32 = 2;
const FORMAT_OCTAL: i32 = 8;
const FORMAT_DECIMAL: i32 = 10;
const FORMAT_SIGNED: i32 = -10;
const FORMAT_HEX: i32 = 16;
/// Characters per line `dump` aims for, before the gaps are added.
const LINE_COLUMNS: u32 = 0x44;
const LINE_CAPACITY: usize = 16;

/// `dump`'s settings, which later runs keep: format (0 until first used), width in bytes, the
/// address to continue from, the start of the line being shown, and the default count of values.
static DUMP_FORMAT: Global<i32> = Global::new(0);
static DUMP_WIDTH: Global<u32> = Global::new(0);
static DUMP_ADDRESS: Global<u32> = Global::new(0);
static DUMP_LINE_ADDRESS: Global<u32> = Global::new(0);
static DUMP_COUNT: Global<i32> = Global::new(0);

fn arg(argv: *mut *mut u8, i: usize) -> *const u8 {
    unsafe { (*argv.add(i)).cast_const() }
}

fn byte_at(s: *const u8, i: usize) -> u8 {
    unsafe { *s.add(i) }
}

/// Whether an access from `start` to `end` touches the flash window.
pub fn flash_range_hit(start: u32, end: u32) -> bool {
    end >= FLASH_BASE && start < FLASH_LIMIT
}

/// Prints "Error in memory command: NAME".
pub fn print_error(name: &[u8]) {
    ext::print_error(MSG_ERROR_IN_COMMAND, name);
}

/// Stores one value of 1, 2, 4 or 8 bytes (8 sign-extends) unless it touches the flash. Other
/// widths print an error; the cache lines are written back either way.
pub fn set_memory(addr: u32, width: u32, value: u32) {
    if flash_range_hit(addr, addr.wrapping_add(width)) {
        return;
    }
    match width {
        1 => ext::w8(addr, value as u8),
        2 => ext::w16(addr, value as u16),
        4 => ext::w32(addr, value),
        8 => {
            ext::w32(addr, ((value as i32) >> 31) as u32);
            ext::w32(addr.wrapping_add(4), value);
        }
        _ => print_error(MSG_SET_ILLEGAL_SWITCH),
    }
    ext::flush(addr, width);
}

/// Loads one value of `width` bytes, high word first in the result; 0 after an error message
/// for any other width.
pub fn get_memory(addr: u32, width: u32) -> u64 {
    match width {
        1 => u64::from(ext::r8(addr)),
        2 => u64::from(ext::r16(addr)),
        4 => u64::from(ext::r32(addr)),
        8 => ext::r64(addr),
        _ => {
            print_error(MSG_GET_ILLEGAL_WIDTH);
            0
        }
    }
}

/// `dump` in signed decimal: a byte stays unsigned, a halfword is sign-extended, anything wider
/// is its low word.
fn signed_value(value: u32, width: u32) -> u32 {
    match width {
        1 => value & 0xff,
        2 => i32::from(value as u16 as i16) as u32,
        _ => value,
    }
}

/// How many characters a value of `width` bytes takes in `format`.
fn digit_count(format: i32, width: u32) -> u32 {
    let decimal = |width| match width {
        1 => Some(3),
        2 => Some(5),
        4 => Some(10),
        8 => Some(20),
        _ => None,
    };
    let octal = |width: u32| ((width.wrapping_mul(8).wrapping_add(2)) as i32 / 3) as u32;
    match format {
        FORMAT_HEX => {
            let v = width.wrapping_mul(8).wrapping_add(3) as i32;
            (if v >= 0 { v } else { v.wrapping_add(3) } >> 2) as u32
        }
        FORMAT_SIGNED => match width {
            1 => 4,
            2 => 6,
            4 => 11,
            8 => 21,
            _ => {
                print_error(NAME_BC);
                decimal(width).unwrap_or_else(|| {
                    print_error(NAME_BC);
                    octal(width)
                })
            }
        },
        FORMAT_DECIMAL => decimal(width).unwrap_or_else(|| {
            print_error(NAME_BC);
            octal(width)
        }),
        FORMAT_OCTAL => octal(width),
        FORMAT_CHARS => width << 2,
        FORMAT_BINARY => width << 3,
        _ => {
            print_error(NAME_BC);
            0
        }
    }
}

/// floor(log2(v)); 0 for 0.
fn log2_floor(v: u32) -> u32 {
    if v == 0 { 0 } else { 31 - v.leading_zeros() }
}

/// Prints `hi:lo` in `format`, right-aligned in `width` columns; the character format shows
/// `width / 4` bytes, escaped.
pub fn print_number(hi: u32, lo: u32, format: i32, width: i32, zero_pad: bool) {
    let (mut hi, mut lo, mut format) = (hi, lo, format);
    let mut negative = false;
    if format < 0 {
        format = -format;
        if (lo as i32) < 0 {
            negative = true;
            hi = (!hi).wrapping_add(u32::from(lo == 0));
            lo = lo.wrapping_neg();
        }
    }
    // Digits and escapes are built last first.
    let mut buf = [0u8; 80];
    let mut n = 0usize;
    if format == FORMAT_CHARS {
        let bytes = if width >= 0 { width >> 2 } else { (width + 3) >> 2 };
        for i in 0..bytes.max(0) {
            let value = (u64::from(hi) << 32) | u64::from(lo);
            let c = crate::libgcc_helpers::shift_right_64(value, (i as u32) * 8) as u8;
            if crate::libc_string_mem::ctype_flags(i32::from(c)) & 0x57 != 0 {
                buf[n] = c;
                n += 1;
            } else if c == b'\\' {
                buf[n] = b'\\';
                buf[n + 1] = b'\\';
                n += 2;
            } else if c < 0x21 && (8..=32).contains(&c) && escape_letter(c).is_some() {
                buf[n] = escape_letter(c).unwrap_or(0);
                buf[n + 1] = b'\\';
                n += 2;
            } else {
                buf[n] = (c & 7) + b'0';
                buf[n + 1] = ((c >> 3) & 7) + b'0';
                buf[n + 2] = ((c >> 6) & 3) + b'0';
                buf[n + 3] = b'\\';
                n += 4;
            }
        }
    } else {
        let radix = u64::from(format as u32);
        let mut value = (u64::from(hi) << 32) | u64::from(lo);
        loop {
            let digit = crate::libgcc_helpers::remainder_64_unsigned(value, radix) as u32;
            buf[n] = DIGITS[(digit & 15) as usize];
            n += 1;
            value = crate::libgcc_helpers::remainder_64_signed(value, radix);
            if value == 0 {
                break;
            }
        }
    }
    let mut pad = width - n as i32 - i32::from(negative) - 1;
    while pad >= 0 {
        ext::putchar(if zero_pad { u32::from(b'0') } else { u32::from(b' ') });
        pad -= 1;
    }
    if negative {
        ext::putchar(u32::from(b'-'));
    }
    for &c in buf[..n].iter().rev() {
        ext::putchar(u32::from(c));
    }
}

/// The letter of a backslash escape for the control characters that have one, and the space.
fn escape_letter(c: u8) -> Option<u8> {
    match c {
        8 => Some(b'b'),
        9 => Some(b't'),
        10 => Some(b'n'),
        12 => Some(b'f'),
        13 => Some(b'r'),
        32 => Some(b' '),
        _ => None,
    }
}

/// `fill [-b|-h|-w|-d] [-v VALUE] RANGE`: stores VALUE (0 without -v) in each unit of the
/// range. A doubleword unit stores one word and steps by eight, as the stock code does.
pub fn fill_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    let mut left = argc as i32;
    let (mut base, mut count, mut width, mut pattern) = (0u32, 0i32, 4u32, 0u32);
    if left < 2 {
        return 1;
    }
    left -= 1;
    let mut i = 1usize;
    while left > 0 {
        let a = arg(argv, i);
        i += 1;
        if byte_at(a, 0) == b'-' {
            match byte_at(a, 1) {
                b'b' => width = 1,
                b'h' => width = 2,
                b'w' => width = 4,
                b'd' => width = 8,
                b'v' => {
                    left -= 1;
                    if left <= 0 {
                        return 1;
                    }
                    let value = arg(argv, i);
                    i += 1;
                    let end = ext::strtoul(value, &mut pattern);
                    if byte_at(end, 0) != 0 {
                        return 1;
                    }
                }
                _ => return 1,
            }
        } else {
            let mut range = [0u32; 3];
            if !ext::parse_range(a, width, &mut range) {
                return 1;
            }
            base = range[0];
            count = range[1] as i32;
        }
        left -= 1;
    }
    match width {
        1 | 2 | 4 | 8 => {
            for _ in 0..count.max(0) {
                match width {
                    1 => ext::w8(base, pattern as u8),
                    2 => ext::w16(base, pattern as u16),
                    _ => ext::w32(base, pattern),
                }
                base = base.wrapping_add(width);
            }
        }
        _ => print_error(NAME_FILL),
    }
    0
}

/// `dump [-b|-h|-w|-d] [-c|-B|-o|-t|-u|-x] [RANGE]`; the settings stay for the next run.
pub fn dump_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    let mut format = *DUMP_FORMAT.get();
    if format == 0 {
        *DUMP_WIDTH.get() = 4;
        *DUMP_COUNT.get() = 0x14;
        *DUMP_ADDRESS.get() = DUMP_DEFAULT_ADDRESS;
        format = FORMAT_HEX;
    }
    let mut count = *DUMP_COUNT.get();
    let mut left = argc as i32 - 1;
    let mut i = 1usize;
    while left > 0 {
        let a = arg(argv, i);
        i += 1;
        if byte_at(a, 0) == b'-' {
            let c = byte_at(a, 1);
            *DUMP_FORMAT.get() = format;
            if c < 0x43 {
                if c != b'B' {
                    return 1;
                }
                format = FORMAT_BINARY;
            } else {
                match c {
                    b'b' => *DUMP_WIDTH.get() = 1,
                    b'c' => format = FORMAT_CHARS,
                    b'd' => *DUMP_WIDTH.get() = 8,
                    b'h' => *DUMP_WIDTH.get() = 2,
                    b'o' => format = FORMAT_OCTAL,
                    b't' => format = FORMAT_SIGNED,
                    b'u' => format = FORMAT_DECIMAL,
                    b'w' => *DUMP_WIDTH.get() = 4,
                    b'x' => format = FORMAT_HEX,
                    _ => return 1,
                }
            }
            *DUMP_FORMAT.get() = format;
            left -= 1;
        } else {
            *DUMP_FORMAT.get() = format;
            let mut range = [0u32; 3];
            if !ext::parse_range(a, *DUMP_WIDTH.get(), &mut range) {
                return 1;
            }
            count = range[1] as i32;
            *DUMP_ADDRESS.get() = range[0];
            if count == 1 && ext::strchr(a, b'#').is_null() {
                count = *DUMP_COUNT.get();
            }
            left -= 1;
        }
        format = *DUMP_FORMAT.get();
    }
    *DUMP_COUNT.get() = count;
    *DUMP_FORMAT.get() = format;
    let width = *DUMP_WIDTH.get();
    let digits = digit_count(format, width);
    let per_line = 1usize << log2_floor(LINE_COLUMNS / (digits + 4));
    let mut shown_same = false;
    if count <= 0 {
        return 0;
    }
    let mut changed = true;
    let mut addr = *DUMP_ADDRESS.get();
    let mut previous = [(0u32, 0u32); LINE_CAPACITY];
    loop {
        *DUMP_LINE_ADDRESS.get() = addr;
        let mut i = 0usize;
        if per_line != 0 && count > 0 {
            loop {
                *DUMP_ADDRESS.get() = addr;
                let value = get_memory(addr, width);
                let (mut hi, mut lo) = ((value >> 32) as u32, value as u32);
                if format < 0 {
                    lo = signed_value(lo, width);
                    hi = ((lo as i32) >> 31) as u32;
                }
                if (hi, lo) != previous[i] {
                    changed = true;
                    previous[i] = (hi, lo);
                }
                addr = (*DUMP_ADDRESS.get()).wrapping_add(width);
                i += 1;
                if i >= per_line || i as i32 >= count {
                    break;
                }
            }
        }
        *DUMP_ADDRESS.get() = addr;
        let show = changed;
        changed = false;
        if !show && (per_line as i32) < count {
            if !shown_same {
                ext::print(SAME_LINE);
                shown_same = true;
            }
        } else {
            shown_same = false;
            ext::puts(HEX_PREFIX);
            print_number(0, *DUMP_LINE_ADDRESS.get(), FORMAT_HEX, 8, true);
            ext::putchar(u32::from(b':'));
            let mut i = 0usize;
            if per_line != 0 && count > 0 {
                loop {
                    ext::puts(COLUMN_GAP);
                    print_number(previous[i].0, previous[i].1, format, digits as i32, false);
                    i += 1;
                    if i >= per_line || i as i32 >= count {
                        break;
                    }
                }
            }
            ext::putchar(u32::from(b'\n'));
        }
        addr = *DUMP_ADDRESS.get();
        count -= per_line as i32;
        if count <= 0 {
            break;
        }
    }
    0
}

/// Reads the width switch of `get` and `put`: 1, 2, 4 or 8 for -b, -h, -w and -d, or None for an
/// unknown switch letter.
fn width_switch(c: u8) -> Option<u32> {
    match c {
        b'b' => Some(1),
        b'd' => Some(8),
        b'h' => Some(2),
        b'w' => Some(4),
        _ => None,
    }
}

/// `get [-b|-h|-w|-d] ADDRESS`: shows the address, the value in decimal and hex, and the value's
/// low byte as a character. The first number printed is the width, not the address.
pub fn get_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    let mut left = argc as i32 - 1;
    let mut width = 4;
    let mut i = 1usize;
    if left == 2 {
        let a = arg(argv, 1);
        if byte_at(a, 0) == b'-' {
            i = 2;
            left -= 1;
            match width_switch(byte_at(a, 1)) {
                Some(w) => width = w,
                None => return 1,
            }
        }
    }
    if left != 1 {
        return 1;
    }
    let mut address = [0u32; 2];
    let end = ext::parse_number64(arg(argv, i), &mut address);
    if byte_at(end, 0) != 0 {
        return 1;
    }
    let value = get_memory(address[1], width);
    ext::print_get(GET_FORMAT, width, (u64::from(address[0]) << 32) | u64::from(address[1]), value);
    ext::putc_control(value as u32);
    ext::print(GET_TAIL);
    0
}

/// `put [-b|-h|-w|-d] ADDRESS VALUE`.
pub fn put_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    let mut left = argc as i32 - 1;
    let mut width = 4;
    let mut i = 1usize;
    if left == 3 {
        let a = arg(argv, 1);
        if byte_at(a, 0) == b'-' {
            i = 2;
            left -= 1;
            match width_switch(byte_at(a, 1)) {
                Some(w) => width = w,
                None => return 1,
            }
        }
    }
    if left != 2 {
        return 1;
    }
    let mut value = [0u32; 2];
    if byte_at(ext::parse_number64(arg(argv, i + 1), &mut value), 0) != 0 {
        return 1;
    }
    let mut address = [0u32; 2];
    if byte_at(ext::parse_number64(arg(argv, i), &mut address), 0) != 0 {
        return 1;
    }
    set_memory(address[1], width, value[1]);
    0
}

/// `checksum RANGE`: the bytes' sum, each step rotating the 16-bit total right one bit first.
pub fn checksum_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    if argc < 2 {
        return 1;
    }
    let mut range = [0u32; 3];
    if !ext::parse_range(arg(argv, 1), 1, &mut range) {
        return 1;
    }
    let (mut at, count) = (range[0], range[1] as i32);
    let mut sum = 0u32;
    for _ in 0..count.max(0) {
        sum = (sum >> 1 | (sum & 1) << 15).wrapping_add(u32::from(ext::r8(at))) & 0xffff;
        at = at.wrapping_add(1);
    }
    ext::print_checksum(CHECKSUM_FORMAT, sum);
    0
}

/// What the commands reach outside the module: memory, the console, the cache and the monitor's
/// parsers. The host tests answer these from `sim`.
#[cfg(not(test))]
mod ext {
    use core::ptr::{read_volatile, write_volatile};

    pub fn r8(a: u32) -> u8 {
        unsafe { read_volatile(a as usize as *const u8) }
    }
    pub fn r16(a: u32) -> u16 {
        crate::be::Be::be(unsafe { read_volatile(a as usize as *const u16) })
    }
    pub fn r32(a: u32) -> u32 {
        crate::be::Be::be(unsafe { read_volatile(a as usize as *const u32) })
    }
    pub fn r64(a: u32) -> u64 {
        crate::hw::r64(a)
    }
    pub fn w8(a: u32, v: u8) {
        unsafe { write_volatile(a as usize as *mut u8, v) }
    }
    pub fn w16(a: u32, v: u16) {
        unsafe { write_volatile(a as usize as *mut u16, crate::be::Be::be(v)) }
    }
    pub fn w32(a: u32, v: u32) {
        unsafe { write_volatile(a as usize as *mut u32, crate::be::Be::be(v)) }
    }
    pub fn flush(addr: u32, len: u32) {
        crate::cpu::cache_wb_inval(addr, len);
    }
    pub fn sync() {
        crate::hw_primitives::io_sync_stub();
    }
    pub fn puts(s: &[u8]) {
        crate::libc_stdio::puts_console(s.as_ptr());
    }
    pub fn print(fmt: &[u8]) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr()) };
    }
    pub fn putchar(c: u32) {
        crate::libc_stdio::putchar_console(c);
    }
    pub fn putc_control(c: u32) {
        crate::libc_stdio::putc_control_chars(c);
    }
    pub fn print_error(fmt: &[u8], name: &[u8]) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr(), name.as_ptr()) };
    }
    pub fn print_get(fmt: &[u8], width: u32, address: u64, value: u64) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr(), width, address, value) };
    }
    pub fn print_checksum(fmt: &[u8], sum: u32) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr(), sum) };
    }
    pub fn strtoul(s: *const u8, out: &mut u32) -> *const u8 {
        crate::libc_strtol::libc_strtol_fn_03e948(s, out)
    }
    pub fn strchr(s: *const u8, c: u8) -> *const u8 {
        crate::libc_string_mem::strchr(s, i32::from(c))
    }
    pub fn free(node: u32) {
        crate::malloc_heap::free(node as usize as *mut u8);
    }
    pub fn alloc_node(bytes: u32) -> u32 {
        let p = crate::malloc_heap::malloc(bytes);
        if !p.is_null() {
            crate::libc_string_mem::memset_zero(p, bytes as i32);
        }
        p as usize as u32
    }
    pub fn parse_key_list(rest: u32) -> crate::arcs_path_resolve::KeyList {
        crate::arcs_path_resolve::parse_key_list(rest, 3)
    }
    /// The monitor's range parser (ADDRESS, ADDRESS:END or ADDRESS#COUNT) into address, count, width.
    pub fn parse_range(s: *const u8, width: u32, out: &mut [u32; 3]) -> bool {
        crate::monitor_commands::monitor_commands_fn_03e4c8(s, width, out.as_mut_ptr()) != 0
    }
    /// The monitor's number parser with size suffixes: the value as high and low words in `out`, and
    /// the first character after it.
    pub fn parse_number64(s: *const u8, out: &mut [u32; 2]) -> *const u8 {
        crate::monitor_commands::monitor_commands_fn_046eb8(s, out.as_mut_ptr())
    }
}

#[cfg(test)]
mod ext {
    pub use super::sim_tests::*;
}

#[cfg(test)]
mod sim_tests;
#[cfg(test)]
mod stock_tests;
