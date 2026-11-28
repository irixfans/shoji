//! SGI's formatter: the conversion engine behind every printf-style call and
//! the number and padding helpers it uses. No device or console state, so it
//! runs on the host.

use crate::print_lock::{self, PRINT_LOCK, PRINT_LOCK_SAVED};
use crate::rt::Global;

/// `I` in a conversion means a 64-bit argument when this is non-zero.
pub static LONG_IS_64: Global<u32> = Global::new(0);

// 0x81053670, 0x81053638: what a null string prints as.
const NULL_TEXT: &[u8] = b"<NULL>\0";
// 0x81053640, 0x81053644: the prefix of %R and the name of an unmatched value.
const HEX_PREFIX: &[u8] = b"0x\0";
const UNKNOWN_VALUE: &[u8] = b"???\0";
// 0x8105365c: SGI keeps a second copy at 0x81053648 for the 64-bit routine.
const DIGITS: &[u8; 16] = b"0123456789abcdef";

/// The argument list of a call: SGI walks a pointer through the caller's
/// stack words, rounding up to the size of what it takes.
pub trait Args {
    /// The next 32-bit argument.
    fn word(&mut self) -> u32;
    /// The next 64-bit argument, from an 8-byte aligned slot.
    fn dword(&mut self) -> u64;
    /// The next argument as a pointer: one word on the firmware's 32-bit target.
    fn pointer(&mut self) -> usize {
        self.word() as usize
    }
}

/// Arguments read from memory the way SGI's `va_list` pointer does.
pub struct RawArgs(usize);

impl RawArgs {
    /// `ap` points at the first argument word; the words must stay readable.
    pub unsafe fn new(ap: *const u32) -> Self {
        RawArgs(ap as usize)
    }
}

impl Args for RawArgs {
    fn word(&mut self) -> u32 {
        self.0 = (self.0 + 3) & !3;
        let v = unsafe { *(self.0 as *const u32) };
        self.0 += 4;
        v
    }

    fn dword(&mut self) -> u64 {
        self.0 = (self.0 + 7) & !7;
        let hi = unsafe { *(self.0 as *const u32) };
        let lo = unsafe { *((self.0 + 4) as *const u32) };
        self.0 += 8;
        (u64::from(hi) << 32) | u64::from(lo)
    }
}

fn is_digit(c: u8) -> bool {
    c.is_ascii_digit()
}

/// The length of a C string.
unsafe fn cstr_len(s: *const u8) -> i32 {
    let mut n = 0;
    while unsafe { *s.add(n) } != 0 {
        n += 1;
    }
    n as i32
}

/// Digits of `value` in `base` into `buf`, NUL-terminated. A negative base
/// means signed: the sign is written and the magnitude printed in `-base`.
pub fn number_to_string(buf: *mut u8, value: u32, base: i32) {
    let mut out = buf;
    let mut value = value;
    let mut base = base;
    if base < 0 {
        base = -base;
        if (value as i32) < 0 {
            unsafe { *out = b'-' };
            out = unsafe { out.add(1) };
            value = value.wrapping_neg();
        }
    }
    let base = base as u32;
    let mut tmp = [0u8; 36];
    let mut n = 0;
    loop {
        tmp[n] = DIGITS.get((value % base) as usize).copied().unwrap_or(0);
        n += 1;
        value /= base;
        if value == 0 {
            break;
        }
    }
    while n > 0 {
        n -= 1;
        unsafe { *out = tmp[n] };
        out = unsafe { out.add(1) };
    }
    unsafe { *out = 0 };
}

/// The 64-bit form of `number_to_string`, used for `%ll` and `%I` conversions.
pub fn number_to_string_64(buf: *mut u8, value: u64, base: i32) {
    let mut out = buf;
    let mut value = value;
    let mut base = base;
    if base < 0 {
        base = -base;
        if (value as i64) < 0 {
            unsafe { *out = b'-' };
            out = unsafe { out.add(1) };
            value = value.wrapping_neg();
        }
    }
    let base = base as u64;
    let mut tmp = [0u8; 68];
    let mut n = 0;
    loop {
        tmp[n] = DIGITS.get((value % base) as usize).copied().unwrap_or(0);
        n += 1;
        value /= base;
        if value == 0 {
            break;
        }
    }
    while n > 0 {
        n -= 1;
        unsafe { *out = tmp[n] };
        out = unsafe { out.add(1) };
    }
    unsafe { *out = 0 };
}

/// Sends `s` through `putc` in a field of `width`: padded on the left with
/// `pad` for a positive width, on the right for a negative one. A positive
/// `precision` cuts the string to that many characters.
pub fn pad_and_emit_string(
    putc: &mut dyn FnMut(u8),
    s: *const u8,
    width: i32,
    precision: i32,
    pad: u8,
) {
    let s = if s.is_null() { NULL_TEXT.as_ptr() } else { s };
    let len = if precision > 0 {
        let mut n = 0;
        while n != precision && unsafe { *s.add(n as usize) } != 0 {
            n += 1;
        }
        n
    } else {
        unsafe { cstr_len(s) }
    };
    if width > 0 {
        for _ in 0..(width - len).max(0) {
            putc(pad);
        }
    }
    for i in 0..len {
        putc(unsafe { *s.add(i as usize) });
    }
    if width < 0 {
        for _ in 0..(-width - len).max(0) {
            putc(pad);
        }
    }
}

/// Sends a C string through `putc`; null prints "<NULL>".
pub fn putstring_callback(putc: &mut dyn FnMut(u8), s: *const u8) {
    let mut s = if s.is_null() { NULL_TEXT.as_ptr() } else { s };
    loop {
        let c = unsafe { *s };
        if c == 0 {
            return;
        }
        s = unsafe { s.add(1) };
        putc(c);
    }
}

pub fn min_signed(a: i32, b: i32) -> i32 {
    if a < b { a } else { b }
}

pub fn max_signed(a: i32, b: i32) -> i32 {
    if b < a { a } else { b }
}

/// Reads a C string byte and moves on.
struct Cursor(*const u8);

impl Cursor {
    fn next(&mut self) -> u8 {
        let c = unsafe { *self.0 };
        self.0 = unsafe { self.0.add(1) };
        c
    }

    fn peek(&self, i: usize) -> u8 {
        unsafe { *self.0.add(i) }
    }
}

/// Runs a format string, sending each output byte through `putc`.
pub fn format_engine(putc: &mut dyn FnMut(u8), fmt: *const u8, args: &mut dyn Args) {
    let mut p = Cursor(fmt);
    loop {
        let lock = *PRINT_LOCK.get();
        if lock != 0 {
            *PRINT_LOCK_SAVED.get() = print_lock::call_with_lock(lock, print_lock::empty_lock_release);
        }
        let mut c = p.next();
        while c != b'%' {
            if c == 0 {
                let lock = *PRINT_LOCK.get();
                if lock != 0 {
                    print_lock::unlock_stub(lock, *PRINT_LOCK_SAVED.get());
                }
                return;
            }
            putc(c);
            c = p.next();
        }
        unsafe { conversion(putc, &mut p, args) };
    }
}

/// One `%` conversion; the cursor is just past the `%`.
unsafe fn conversion(putc: &mut dyn FnMut(u8), p: &mut Cursor, args: &mut dyn Args) {
    let mut pad = b' ';
    let mut precision: i32 = 0;
    let mut width: i32 = 0;
    let mut long_long = false;

    let mut c = p.next();
    let hash = c == b'#';
    if hash {
        c = p.next();
    }
    let left = c == b'-';
    if left {
        c = p.next();
    }
    if is_digit(c) {
        if c == b'0' {
            pad = b'0';
        }
        while is_digit(c) {
            width = width.wrapping_mul(10).wrapping_add(i32::from(c)).wrapping_sub(48);
            c = p.next();
        }
    } else if c == b'*' {
        width = args.word() as i32;
        c = p.next();
    }
    if c == b'.' {
        c = p.next();
        precision = 0;
        if c == b'*' {
            precision = args.word() as i32;
            c = p.next();
        } else {
            while is_digit(c) {
                precision = precision.wrapping_mul(10).wrapping_add(i32::from(c)).wrapping_sub(48);
                c = p.next();
            }
        }
    }
    if left {
        width = width.wrapping_neg();
    }
    match c {
        b'l' => {
            c = p.next();
            if c == b'l' {
                long_long = true;
                c = p.next();
            }
        }
        // "w32" is accepted and changes nothing: SGI reads one word either way.
        b'w' if p.peek(0) == b'3' && p.peek(1) == b'2' => {
            c = p.peek(2);
            p.0 = unsafe { p.0.add(3) };
        }
        b'I' => {
            c = p.next();
            if *LONG_IS_64.get() != 0 {
                long_long = true;
            }
        }
        b'L' => {
            c = p.next();
            long_long = true;
        }
        _ => {}
    }

    match c {
        b'%' => pad_and_emit_string(putc, b"%\0".as_ptr(), width, precision, pad),
        b'X' | b'p' | b'x' | b'd' | b'u' | b'o' => {
            let base = match c {
                b'd' => -10,
                b'u' => 10,
                b'o' => 8,
                _ => 16,
            };
            if hash && base == 16 {
                putc(b'0');
                putc(b'x');
            } else if hash && base == 8 {
                putc(b'0');
            }
            let mut buf = [0u8; 72];
            if long_long {
                number_to_string_64(buf.as_mut_ptr(), args.dword(), base);
            } else {
                number_to_string(buf.as_mut_ptr(), args.word(), base);
            }
            pad_and_emit_string(putc, buf.as_ptr(), width, precision, pad);
        }
        b'c' => {
            let buf = [args.word() as u8, 0];
            pad_and_emit_string(putc, buf.as_ptr(), width, precision, pad);
        }
        b's' => {
            let s = args.pointer() as *const u8;
            pad_and_emit_string(putc, s, width, precision, pad);
        }
        b'b' => unsafe { bit_string(putc, args) },
        b'r' | b'R' => unsafe { register_fields(putc, args, c, long_long) },
        _ => {}
    }
}

/// `%b`: the value in the base of the first byte of the descriptor, then,
/// in `<>`, the name of each set bit. After the base byte the descriptor
/// holds a bit number (1 to 32) then that bit's name, up to a zero byte.
unsafe fn bit_string(putc: &mut dyn FnMut(u8), args: &mut dyn Args) {
    let value = args.word();
    let mut bits = args.pointer() as *const u8;
    let mut buf = [0u8; 72];
    let base = unsafe { *bits };
    bits = unsafe { bits.add(1) };
    number_to_string(buf.as_mut_ptr(), value, i32::from(base));
    putstring_callback(putc, buf.as_ptr());
    if value == 0 {
        return;
    }
    putc(b'<');
    let mut comma = false;
    let mut bit_number = unsafe { *bits };
    bits = unsafe { bits.add(1) };
    while bit_number != 0 {
        let set = value & (1u32 << ((u32::from(bit_number) + 31) & 31)) != 0;
        if set {
            if comma {
                putc(b',');
            }
            comma = true;
        }
        while unsafe { *bits } > 32 {
            if set {
                putc(unsafe { *bits });
            }
            bits = unsafe { bits.add(1) };
        }
        // The byte that ended the name is the next bit number, or 0 at the end.
        bit_number = unsafe { *bits };
        bits = unsafe { bits.add(1) };
    }
    putc(b'>');
}

/// `%r` and `%R`: a register value split into named fields by a table of
/// five words per field (mask, shift, name, sub-format, value names), ended
/// by a zero mask. `%R` prints the value in hex first and the fields only
/// when it is non-zero.
unsafe fn register_fields(putc: &mut dyn FnMut(u8), args: &mut dyn Args, conv: u8, long_long: bool) {
    let value = if long_long { args.dword() as u32 } else { args.word() };
    let table = args.pointer() as *const usize;
    if conv == b'R' {
        let mut buf = [0u8; 72];
        putstring_callback(putc, HEX_PREFIX.as_ptr());
        number_to_string(buf.as_mut_ptr(), value, 16);
        putstring_callback(putc, buf.as_ptr());
    }
    if conv != b'r' && value == 0 {
        return;
    }
    putc(b'<');
    let mut comma = false;
    let mut q = table;
    loop {
        let mask = unsafe { *q } as u32;
        if mask == 0 {
            break;
        }
        let shift = unsafe { *q.add(1) } as u32 as i32;
        let name = unsafe { *q.add(2) } as *const u8;
        let sub = unsafe { *q.add(3) } as *const u8;
        let values = unsafe { *q.add(4) } as *const usize;
        let masked = value & mask;
        let field = if shift > 0 { masked << (shift & 31) } else { masked >> ((-shift) & 31) };
        let has_detail = !sub.is_null() || !values.is_null();
        if comma && (has_detail || (!name.is_null() && field != 0)) {
            putc(b',');
        }
        if !name.is_null() {
            if has_detail || field != 0 {
                putstring_callback(putc, name);
                comma = true;
            }
            if has_detail {
                putc(b'=');
                comma = true;
            }
        }
        if !sub.is_null() {
            comma = true;
            let field_word = field;
            let mut sub_args = unsafe { RawArgs::new(&field_word) };
            format_engine(putc, sub, &mut sub_args);
            if !values.is_null() {
                putc(b':');
            }
        }
        if !values.is_null() {
            comma = true;
            let mut e = values;
            let mut found = false;
            while unsafe { *e.add(1) } != 0 {
                if field == unsafe { *e } as u32 {
                    putstring_callback(putc, unsafe { *e.add(1) } as *const u8);
                    found = true;
                    break;
                }
                e = unsafe { e.add(2) };
            }
            if !found {
                putstring_callback(putc, UNKNOWN_VALUE.as_ptr());
            }
        }
        q = unsafe { q.add(5) };
    }
    putc(b'>');
}
