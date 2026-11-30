//! libc subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unsafe_op_in_unsafe_fn, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use core::ptr::{read_volatile, read_volatile as rv, write_volatile as wv};
use crate::hw::{rd32, rd64, wr64, wr8};

/// A pointer-table slot SGI's code loads relative to $gp (the register holds the table's middle).
macro_rules! gp_ld {
    ($off:literal) => {{
        let v: u64;
        core::arch::asm!(concat!("ld {v}, ", $off, "($gp)"), v = out(reg) v, options(readonly, nostack));
        v
    }};
}

macro_rules! pool_b { ($o:expr) => { gp_ld!(-32544) + $o }; } // 0x5dfe8: path words around +31712..+31752, "About to read" at +31520

/// `ld` from SGI's global-pointer table: slot offsets from `$gp`, each commented with the value the
/// image holds there.
macro_rules! got {
    ($slot:expr) => {{
        let v: u64;
        unsafe {
            asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot,
                 options(readonly, nostack, preserves_flags))
        };
        v
    }};
}

/// The PROM's text for a null string argument, read in place from flash (0x65bc0).
const NULL_STRING: u64 = 0xc000_0000_1fc6_5bc0;

// ---- small formatting and record helpers ----

/// The byte at `p`, fetched as an aligned word and shifted down, as SGI's code does.
#[inline(always)]
unsafe fn byte_at(p: u64) -> u8 {
    unsafe {
        let mut p = p;
        asm!("/* {0} */", inout(reg) p, options(nomem, nostack, preserves_flags)); // no induction variable for the shift
        ((rd32(p & !3) << ((p & 3) * 8)) >> 24) as u8
    }
}

#[inline(always)]
unsafe fn st8(p: *mut u8, off: usize, v: u8) {
    wv(p.add(off), v)
}

#[inline(always)]
fn hex_digit(n: u64) -> u8 {
    (n + 0x30 + if n > 9 { 39 } else { 0 }) as u8
}

/// A byte constant the optimiser cannot see through, so a chain of comparisons stays a chain and
/// does not become a jump table in a data section the flash image has no room for.
#[inline(always)]
fn k(c: u8) -> u8 {
    let mut v = c as u32;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack)) };
    v as u8
}

/// A formatted-output sink: the character, then the caller's cookie.
type Putc = unsafe extern "C" fn(u64, u64);

/// The caller's argument array: the next 8-byte slot after `*va`, which moves past it.
#[inline(always)]
unsafe fn arg_slot(va: &mut u64) -> u64 {
    let s = (*va + 7) & !7;
    *va = s + 8;
    s
}

/// A variadic argument slot holds the register as the CPU stores it, so a 32-bit argument is its
/// high-address half on a big-endian CPU and its low-address half on a little-endian one.
#[inline(always)]
unsafe fn va_word(slot: u64) -> u32 {
    unsafe { *((slot + if cfg!(target_endian = "big") { 4 } else { 0 }) as *const u32) }
}
#[inline(always)]
unsafe fn va_half(slot: u64) -> u16 {
    unsafe { *((slot + if cfg!(target_endian = "big") { 6 } else { 0 }) as *const u16) }
}

/// The low 32 bits of `x`, zero-extended (SGI's dsll32/dsrl32 pair).
#[inline(always)]
fn zext32(x: u64) -> u64 {
    let r: u64;
    unsafe { core::arch::asm!("dsll32 {r}, {x}, 0", "dsrl32 {r}, {r}, 0", r = out(reg) r, x = in(reg) x, options(nomem, nostack, preserves_flags, pure)) };
    r
}

/// Byte at `p`, read through the aligned word the way SGI's string loops do.
#[inline(always)]
unsafe fn byte_via_word(p: u64) -> u32 {
    unsafe { (rd32(p & !3) << (((p & 3) << 3) as u32)) >> 24 }
}

/// `x`, opaque to the optimiser, so SGI's two-short-constants way of building an address survives.
#[inline(always)]
fn opaque(x: u64) -> u64 {
    let mut v = x;
    unsafe { asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack, preserves_flags)) };
    v
}

/// The byte at `p`, read as SGI's copy and length routines do: the aligned word, shifted so the
/// byte is on top.
#[inline(always)]
unsafe fn byte_via_word_k(p: u64) -> u8 {
    unsafe { ((rd32(p & !3) << (((p & 3) * 8) as u32)) >> 24) as u8 }
}

/// A byte read through the aligned word that holds it, which is how SGI's string code reads.
#[inline(always)]
unsafe fn byte_via_word_l(p: u64) -> u8 {
    let w = unsafe { rd32(p & !3) } as i32;
    ((w << ((p & 3) * 8)) >> 24) as u8
}

#[inline(always)]
fn digit_value(c: u8) -> i64 {
    match c {
        b'0'..=b'9' => (c - b'0') as i64,
        b'A'..=b'Z' => (c - b'A') as i64 + 10,
        _ => (c - b'a') as i64 + 10,
    }
}

const GOT_SPRINTF_SINK: i32 = -30960; // 0xc00000001fc32728, character sink for formatting into memory



/// 0x06220: print `s` through `putc(char, ctx)`, padded with `pad` on the left to `width`, or on
/// the right when `width` is negative. At most `maxlen` bytes when that is positive, else the whole
/// NUL-terminated string. A null `s` prints the PROM's null text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_06220")]
#[unsafe(link_section = ".text.fn_06220")]
pub unsafe extern "C" fn put_padded_string(
    putc: unsafe extern "C" fn(u64, u64),
    ctx: u64,
    s: u64,
    width: i64,
    maxlen: i64,
    pad: u64,
) {
    unsafe {
        let s = if s == 0 { NULL_STRING } else { s };
        let n: i64 = if maxlen > 0 {
            let end = s.wrapping_add(maxlen as u64);
            let mut p = s;
            let mut count: i64 = 0;
            loop {
                if byte_at(p) == 0 {
                    break;
                }
                p = p.wrapping_add(1);
                count += 1;
                if p == end {
                    break;
                }
            }
            count
        } else {
            (names::string_length(s) as i64)
        };
        if width > 0 {
            for _ in 0..(width - n).max(0) {
                putc(pad, ctx);
            }
        }
        if n > 0 {
            let end = s.wrapping_add(n as u64);
            let mut p = s;
            loop {
                putc(byte_at(p) as u64, ctx);
                p = p.wrapping_add(1);
                if p == end {
                    break;
                }
            }
        }
        if width < 0 {
            for _ in 0..(-(n + width)).max(0) {
                putc(pad, ctx);
            }
        }
    }
}

/// 0x063ac: write `value` in `base` as lower-case digits to `dst`, zero padded to `min_digits`
/// and at least one digit, then a NUL. A zero `base` traps in the divide, as SGI's does.
#[inline(never)]
#[unsafe(export_name = "rb_fn_063ac")]
#[unsafe(link_section = ".text.fn_063ac")]
pub unsafe extern "C" fn utoa_base(dst: *mut u8, value: u64, base: u64, min_digits: u64) {
    unsafe {
        core::hint::assert_unchecked(base != 0);
        let mut buf = MaybeUninit::<[u8; 80]>::uninit();
        let first = buf.as_mut_ptr() as *mut u8;
        let mut end = first;
        let mut v = value;
        let mut want = min_digits;
        loop {
            let rem = (v % base) as u32;
            v /= base;
            *end = if (rem as i32) < 10 { rem + 48 } else { rem + 87 } as u8;
            end = end.add(1);
            // decrement unless zero (compiled as a branch-free dsll32/dsrl32 pair otherwise)
            asm!("daddiu {t}, {w}, -1", "movn {w}, {t}, {w}", w = inout(reg) want, t = out(reg) _, options(nomem, nostack, pure));
            if v == 0 && want == 0 {
                break;
            }
        }
        let mut out = dst;
        loop {
            end = end.sub(1);
            *out = *end;
            out = out.add(1);
            if end <= first {
                break;
            }
        }
        *out = 0;
    }
}

/// 0x06430: as `utoa_base` for a signed value, with a leading '-' for a negative one.
#[inline(never)]
#[unsafe(export_name = "rb_fn_06430")]
#[unsafe(link_section = ".text.fn_06430")]
pub unsafe extern "C" fn itoa_base(dst: *mut u8, value: i64, base: u64, min_digits: u64) {
    unsafe {
        let mut dst = dst;
        let mut v = value;
        if v < 0 {
            v = v.wrapping_neg();
            *dst = b'-';
            dst = dst.add(1);
        }
        names::utoa_base(dst, v as u64, base, min_digits);
    }
}

/// 0xadcc: `(buf, x, y)`: calls 0x26310 with a buffer cursor, the format at flash 0x32728, `x` and `y`, then ends the string at the cursor the callee left; returns 0.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0adcc")]
#[unsafe(link_section = ".text.fn_0adcc")]
pub unsafe extern "C" fn format_at_cursor() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $7,$6,$0",
        "daddiu $29,$29,-48",
        "or $1,$5,$0",
        "daddiu $5,$29,16",
        "or $6,$1,$0",
        "lui $2,0xc000",
        "lui $3,%hi(fn_32728)",
        "daddiu $2,$2,0",
        "sd $4,16($29)",
        "daddiu $3,$3,%lo(fn_32728)",
        "dsll32 $2,$2,0x0",
        "sd $31,0($29)",
        "jal fn_26310",
        "dadd $4,$2,$3",
        "ld $31,0($29)",
        "ld $3,16($29)",
        "or $2,$0,$0",
        "daddiu $29,$29,48",
        "jr $31",
        "sb $0,0($3)",
        ".set pop",
    )
}

/// 0x1ac6c: the two lower-case hex digits of a byte, high digit first, stored at `out` (no terminator).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ac6c")]
#[unsafe(link_section = ".text.fn_1ac6c")]
pub unsafe extern "C" fn hex_byte(out: *mut u8, byte: u64) {
    st8(out, 0, hex_digit((byte >> 4) & 0xf));
    st8(out, 1, hex_digit(byte & 0xf));
}

/// 0x1b008: append the hex of `n` bytes to the string at `dst`, and terminate it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b008")]
#[unsafe(link_section = ".text.fn_1b008")]
pub unsafe extern "C" fn append_hex(dst: *mut u8, src: *const u8, n: i64) {
    let mut w = dst.add(names::string_length((dst as u64)) as usize);
    let end = w.offset(2 * n as isize);
    if n > 0 {
        let mut s = src;
        loop {
            hex_byte(w, rv(s) as u64);
            w = w.add(2);
            s = s.add(1);
            if w == end {
                break;
            }
        }
    }
    wv(end, 0);
}

/// 0x1b088: append `n` bytes of text to the string at `dst`: ':' and ';' become '?' and 0xff a space
/// (in the source too), visible characters are copied, control and high bytes become '.', spaces are
/// dropped, and a lone ' ' is written when nothing was appended.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b088")]
#[unsafe(link_section = ".text.fn_1b088")]
pub unsafe extern "C" fn append_text(dst: *mut u8, src: *mut u8, n: i64) {
    let start = dst.add(names::string_length((dst as u64)) as usize);
    let mut w = start;
    if n > 0 {
        let end = src.offset(n as isize);
        let mut p = src;
        loop {
            let mut c = rv(p);
            if c == b':' || c == b';' {
                wv(p, b'?');
                c = b'?';
            }
            if c == 0xff {
                wv(p, b' ');
                c = b' ';
            }
            if c < 32 || c >= 128 {
                wv(w, b'.');
                w = w.add(1);
            } else if c != 32 {
                wv(w, c);
                w = w.add(1);
            }
            p = p.add(1);
            if p == end {
                break;
            }
        }
    }
    if w == start {
        wv(w, b' ');
        w = w.add(1);
    }
    wv(w, 0);
}

/// 0x1ea64: `(a, b)`: formats `a` and `b` into a 208-byte buffer in its frame with 0x581b4, then prints the buffer through 0x57844 with a fixed format string.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1ea64")]
#[unsafe(link_section = ".text.fn_1ea64")]
pub unsafe extern "C" fn format_two_values() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $6,$5,$0",
        "daddiu $29,$29,-208",
        "or $1,$4,$0",
        "daddiu $4,$29,0",
        "sd $31,200($29)",
        "jal fn_581b4",
        "or $5,$1,$0",
        "ld $4,-32720($28)",
        "daddiu $5,$29,0",
        "jal fn_57844",
        "daddiu $4,$4,30408",
        "ld $31,200($29)",
        "jr $31",
        "daddiu $29,$29,208",
        ".set pop",
    )
}

/// 0x26310: the formatted-output core. Writes each output character through `putc(c, parg)`.
/// `va` points at the 8-byte argument slots. Understands `%` with the flags `#`, `-`, `0`, a width or
/// `*`, `.precision` or `.*`, the length letters `h`, `l`, `L`, and the conversions
/// `% C H M P S X b c d i o s u x y`; any other conversion character is swallowed.
#[unsafe(export_name = "rb_fn_26310")]
#[unsafe(link_section = ".text.fn_26310")]
#[inline(never)]
pub unsafe extern "C" fn doprnt(putc: Putc, parg: u64, fmt: *const u8, va: u64) {
    unsafe {
        let mut va = va;
        let mut f = fmt;
        let mut buf = MaybeUninit::<[u8; 72]>::uninit();
        let b = buf.as_mut_ptr() as *mut u8;
        macro_rules! next {
            () => {{
                let c = *f;
                f = f.add(1);
                c
            }};
        }
        loop {
            let mut c = next!();
            if c == 0 {
                return;
            }
            if c != b'%' {
                putc(c as u64, parg);
                continue;
            }
            c = next!();
            let mut alt = c == b'#';
            if alt {
                c = next!();
            }
            let left = c == b'-';
            if left {
                c = next!();
            }
            let mut pad = b' ';
            if c == b'0' {
                pad = b'0';
                c = next!();
            }
            let mut width: i32 = 0;
            if c == b'*' {
                width = va_word(arg_slot(&mut va)) as i32;
                c = next!();
            } else {
                while c >= b'0' && c < b':' {
                    width = width.wrapping_mul(10).wrapping_add(c as i32).wrapping_sub(48);
                    c = next!();
                }
            }
            let mut prec: i32 = 0;
            if c == b'.' {
                c = next!();
                if c == b'*' {
                    prec = va_word(arg_slot(&mut va)) as i32;
                    c = next!();
                } else {
                    while c >= b'0' && c < b':' {
                        prec = prec.wrapping_mul(10).wrapping_add(c as i32).wrapping_sub(48);
                        c = next!();
                    }
                }
            }
            if left {
                width = width.wrapping_neg();
            }
            let mut h = false;
            if c == b'l' || c == b'L' {
                c = next!();
                if c == b'l' || c == b'L' {
                    c = next!();
                }
            } else if c == b'h' {
                c = next!();
                h = true;
            }
            if c == b'y' {
                c = b'x';
                pad = b'0';
                width = 16;
                alt = true;
            }
            let s: *const u8 = match c {
                x if x == k(b'%') => {
                    putc(c as u64, parg);
                    continue;
                }
                x if x == k(b'C') => {
                    putc(((names::cpu_number() as i64) as i32).wrapping_add(65) as i64 as u64, parg);
                    continue;
                }
                x if x == k(b'H') => {
                    names::copy_cstr((b as u64), pool_b!(31752));
                    let v = *(arg_slot(&mut va) as *const u64);
                    names::itoa_base(b.add(7), v as i64, 10, 0);
                    b
                }
                x if x == k(b'S') => {
                    names::copy_cstr((b as u64), pool_b!(31712));
                    let v = *(arg_slot(&mut va) as *const u64);
                    names::itoa_base(b.add(11), v as i64, 10, 0);
                    names::strcat_bytes(b, pool_b!(31728));
                    if rd32(gp_ld!(-30880)) == 0 {
                        let n = names::string_length(b as u64) as i32 as i64;
                        *b.offset(n as isize) = b'n';
                        let v = *(arg_slot(&mut va) as *const u64);
                        names::itoa_base(b.offset(n as isize + 1), v as i64, 10, 0);
                    } else {
                        names::strcat_bytes(b, pool_b!(31736));
                    }
                    b
                }
                x if x == k(b'P') => {
                    names::report_address(*(arg_slot(&mut va) as *const u64), b);
                    b
                }
                x if x == k(b's') => *(arg_slot(&mut va) as *const *const u8),
                x if x == k(b'c') => {
                    *b.add(1) = 0;
                    *b = va_word(arg_slot(&mut va)) as u8;
                    b
                }
                x if x == k(b'd') || x == k(b'i') => {
                    let slot = arg_slot(&mut va);
                    let v = if h { va_half(slot) as i16 as i64 } else { *(slot as *const i64) };
                    names::itoa_base(b, v, 10, 0);
                    b
                }
                x if x == k(b'x') || x == k(b'X') || x == k(b'o') || x == k(b'u') || x == k(b'b') || x == k(b'M') => {
                    let base = if c == b'o' {
                        8
                    } else if c == b'u' || c == b'b' || c == b'M' {
                        10
                    } else {
                        16
                    };
                    if alt && c != b'u' && c != b'M' {
                        putc(48, parg);
                        if c != b'o' {
                            putc(c as u64, parg);
                        }
                    }
                    let slot = arg_slot(&mut va);
                    let v = if h { va_half(slot) as u64 } else { *(slot as *const u64) };
                    names::utoa_base(b, v, base, 0);
                    b
                }
                _ => continue,
            };
            names::put_padded_string(putc, parg, s, width as i64, prec as i64, pad as u64);
        }
    }
}

/// 0x26d94: `(s)`: skips the PROM's text at gp-32544+31752 when `s` starts with it (0x41e5c finds it at `s`), then reads decimal digits to the end of the string
/// and gives the value modulo 65,536; -1 at the first byte that is not a digit.
#[unsafe(export_name = "rb_fn_26d94")]
#[unsafe(link_section = ".text.fn_26d94")]
#[unsafe(naked)]
pub unsafe extern "C" fn parse_decimal_after_prefix() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sd $s0, 16($sp)",
        "ld $a1, -32544($gp)",
        "or $s0, $a0, $zero",
        "sd $ra, 8($sp)",
        "daddiu $a1, $a1, 31752",
        "jal fn_41e5c",
        "sd $a1, 0($sp)",
        "beq $v0, $s0, 5f",
        "nop",
        "1:",
        "lbu $v0, 0($s0)",
        "or $a0, $zero, $zero",
        "ld $ra, 8($sp)",
        "beq $v0, $zero, 6f",
        "daddiu $s0, $s0, 1",
        "or $a0, $zero, $zero",
        "2:",
        "slti $a2, $v0, 48",
        "slti $a3, $v0, 58",
        "sll $a1, $a0, 0x2",
        "bne $a2, $zero, 4f",
        "addu $a0, $a1, $a0",
        "beq $a3, $zero, 4f",
        "sll $a0, $a0, 0x1",
        "addu $a0, $v0, $a0",
        "lbu $v0, 0($s0)",
        "daddiu $s0, $s0, 1",
        "bne $v0, $zero, 2b",
        "addiu $a0, $a0, -48",
        "andi $v0, $a0, 0xffff",
        "3:",
        "ld $s0, 16($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
        "4:",
        "beq $zero, $zero, 3b",
        "addiu $v0, $zero, -1",
        "5:",
        "jal fn_54e20",
        "ld $a0, 0($sp)",
        "beq $zero, $zero, 1b",
        "daddu $s0, $v0, $s0",
        "6:",
        "beq $zero, $zero, 3b",
        "andi $v0, $a0, 0xffff",
        ".set pop",
    )
}

/// strncmp that loads whole words; returns -1, 0 or 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3726c")]
#[unsafe(link_section = ".text.fn_3726c")]
pub unsafe extern "C" fn strncmp_words(a: u64, b: u64, n: u64) -> i64 {
    unsafe {
        if n == 0 {
            return 0;
        }
        let end = a + n;
        let (mut a, mut b) = (a, b);
        loop {
            let ca = byte_via_word(a);
            let cb = byte_via_word(b);
            a += 1;
            b += 1;
            if ca == 0 && cb == 0 {
                return 0;
            }
            if ca < cb {
                return -1;
            }
            if cb < ca {
                return 1;
            }
            if a == end {
                return 0;
            }
        }
    }
}

/// strcat: appends `src` to `dst` and returns `dst`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3aaf0")]
#[unsafe(link_section = ".text.fn_3aaf0")]
pub unsafe extern "C" fn strcat_bytes(dst: u64, src: u64) -> u64 {
    unsafe {
        let keep = dst;
        let mut end = dst;
        if read_volatile(end as *const u8) != 0 {
            loop {
                let c = read_volatile((end + 1) as *const u8);
                end += 1;
                if c == 0 {
                    break;
                }
            }
        }
        names::copy_cstr(end, src);
        read_volatile(&keep)
    }
}

/// Copies `len` bytes of `src` starting at index `start` into `dst` one at a time with a
/// 200-unit pause after each; refuses ranges ending at or above 32759.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c674")]
#[unsafe(link_section = ".text.ovf.fn_3c674")]
pub unsafe extern "C" fn copy_substring(src: u64, start: i32, len: i32, dst: u64) -> u64 {
    unsafe {
        let end = start.wrapping_add(len);
        if end >= 32759 {
            wr8(dst, 0);
            return 0;
        }
        if len != 0 {
            let mut i = start;
            let mut d = dst;
            loop {
                let b = crate::util::byte_at(src, i as i64 as u64);
                wr8(d, b as u8);
                names::spin_delay(200);
                i = i.wrapping_add(1);
                d += 1;
                if end == i {
                    break;
                }
            }
        }
        let term = dst + zext32(len as i64 as u64);
        wr8(term, 0);
        term
    }
}

/// Finds `key:value` in a `;`-separated list; copies up to 31 value bytes into `out` and returns
/// the start of the next entry, or 0 when there is none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3da74")]
#[unsafe(link_section = ".text.ovf.fn_3da74")]
pub unsafe extern "C" fn find_keyed_field(list: u64, key: u64, out: u64) -> u64 {
    unsafe {
        let klen = names::string_length(key) as i32 as i64 as u64;
        if out != 0 {
            wr8(out, 0);
        }
        let mut p = list;
        if read_volatile(p as *const u8) == 0 {
            return 0;
        }
        loop {
            if strncmp_words(p, key, klen) == 0 {
                let q = p.wrapping_add(klen);
                if read_volatile(q as *const u8) == b':' {
                    let mut src = q + 1;
                    let mut n = 0i32;
                    let first = read_volatile(src as *const u8);
                    if first != 0 && first != b';' {
                        let mut dst = out;
                        let limit = out + 31;
                        loop {
                            wr8(dst, read_volatile(src as *const u8));
                            let next = read_volatile((src + 1) as *const u8);
                            n += 1;
                            src += 1;
                            dst += 1;
                            if next == 0 || next == b';' || dst >= limit {
                                break;
                            }
                        }
                    }
                    wr8(out.wrapping_add(n as i64 as u64), 0);
                    return if read_volatile(src as *const u8) == 0 { 0 } else { src + 1 };
                }
            }
            let mut c;
            loop {
                c = read_volatile(p as *const u8);
                if c == 0 {
                    break;
                }
                p += 1;
                if c == b';' {
                    c = read_volatile(p as *const u8);
                    break;
                }
            }
            if c == 0 {
                return 0;
            }
        }
    }
}

/// 0x4667c: zero `len` bytes at `p`.
#[unsafe(export_name = "rb_fn_4667c")]
#[unsafe(link_section = ".text.fn_4667c")]
#[inline(never)]
pub unsafe extern "C" fn bzero(p: u64, len: u64) -> u64 {
    unsafe { names::memset(p, 0, len) }
}

/// 0x47308: compares `len` bytes of 64-bit words of two arrays as unsigned numbers: 0 when equal (or under one word), -1 when
/// the first differs below the second, 1 above.
#[inline(never)]
#[unsafe(export_name = "rb_fn_47308")]
#[unsafe(link_section = ".text.fn_47308")]
pub unsafe extern "C" fn compare_words(a: u64, b: u64, len: u64) -> i64 {
    unsafe {
        if len < 8 {
            return 0;
        }
        let (mut a, mut b, mut n) = (a, b, len);
        loop {
            n -= 8;
            let y = rd64(b);
            let x = rd64(a);
            a += 8;
            b += 8;
            if x < y {
                return -1;
            }
            if y < x {
                return 1;
            }
            if n < 8 {
                return 0;
            }
        }
    }
}

/// 0x47364: fill `len` bytes at `p` with the byte `c`: bytes up to an 8-byte boundary, then 32 bytes
/// (four doublewords, highest first) at a time, then doublewords, then the tail bytes.
#[unsafe(export_name = "rb_fn_47364")]
#[unsafe(link_section = ".text.fn_47364")]
#[inline(never)]
pub unsafe extern "C" fn memset(p: u64, c: u64, len: u64) -> u64 {
    unsafe {
        let ret = p;
        let mut p = p;
        let mut len = len;
        let b = c & 0xff;
        let mut w = opaque(b << 8) | b;
        w |= w << 16;
        w |= w << 32;
        if len >= 8 {
            if p & 7 != 0 {
                loop {
                    len -= 1;
                    core::ptr::write_volatile(p as *mut u8, b as u8);
                    p += 1;
                    if len == 0 || p & 7 == 0 {
                        break;
                    }
                }
            }
            let mut blocks = 0;
            if len >= 32 {
                let mut q = p;
                let mut rest = len;
                loop {
                    q += 32;
                    core::ptr::write_volatile((q - 8) as *mut u64, w);
                    rest -= 32;
                    core::ptr::write_volatile((q - 16) as *mut u64, w);
                    core::ptr::write_volatile((q - 24) as *mut u64, w);
                    blocks += 1;
                    core::ptr::write_volatile((q - 32) as *mut u64, w);
                    if rest < 32 {
                        break;
                    }
                }
            }
            let done = blocks << 5;
            let mut rest = len - done;
            let base = done + p;
            let mut words = 0;
            if rest >= 8 {
                let mut q = base;
                loop {
                    rest -= 8;
                    q += 8;
                    words += 1;
                    core::ptr::write_volatile((q - 8) as *mut u64, w);
                    if rest < 8 {
                        break;
                    }
                }
            }
            p = (words << 3) + base;
            len = rest;
        }
        if len != 0 {
            let end = p + len;
            loop {
                p += 1;
                core::ptr::write_volatile((p - 1) as *mut u8, b as u8);
                if p == end {
                    break;
                }
            }
        }
        opaque(ret)
    }
}

/// 0x4791c: `str_compare(a, b, 0x7fffffff)`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4791c")]
#[unsafe(link_section = ".text.ovf.fn_4791c")]
pub unsafe extern "C" fn str_compare_unbounded(a: u64, b: u64) -> i64 {
    unsafe { core::hint::black_box(names::strncmp_words(a, b, 0x7fff_ffff)) }
}

/// Copies the C string at `src` to `dst`, one aligned word load per byte, terminator included.
/// Returns `dst`.
#[unsafe(export_name = "fn_4cf50")]
#[unsafe(link_section = ".text.fn_4cf50")]
#[inline(never)]
pub unsafe extern "C" fn copy_cstr(dst: u64, src: u64) -> u64 {
    unsafe {
        let (mut d, mut s) = (dst, src);
        loop {
            let w = rd32(s & !3);
            let b = ((w << ((s & 3) << 3)) >> 24) as u8;
            s += 1;
            wr8(d, b);
            d += 1;
            if b == 0 {
                return dst;
            }
        }
    }
}

/// 0x549dc: memmove. Bytewise when source and destination differ mod 8; otherwise doublewords
/// (64-byte blocks first) between byte-wide head and tail runs. It walks upward unless the ranges
/// overlap with the destination above the source. Source bytes come from aligned word loads.
/// Returns `dst`.
#[unsafe(export_name = "rb_fn_549dc")]
#[unsafe(link_section = ".text.fn_549dc")]
#[inline(never)]
pub unsafe extern "C" fn move_bytes(dst: u64, src: u64, n: u64) -> u64 {
    unsafe {
        let (mut d, mut s, mut n) = (dst, src, n);
        if dst < src || src.wrapping_add(n) < dst {
            if (d ^ s) & 7 == 0 {
                if n != 0 && d & 7 != 0 {
                    loop {
                        wr8(d, byte_via_word_k(s));
                        s += 1;
                        n -= 1;
                        d += 1;
                        if n == 0 || d & 7 == 0 {
                            break;
                        }
                    }
                }
                while n >= 64 {
                    for k in 0..8 {
                        wr64(d + 8 * k, rd64(s + 8 * k));
                    }
                    n -= 64;
                    s += 64;
                    d += 64;
                }
                while n >= 8 {
                    wr64(d, rd64(s));
                    n -= 8;
                    s += 8;
                    d += 8;
                }
            }
            while n != 0 {
                wr8(d, byte_via_word_k(s));
                s += 1;
                d += 1;
                n -= 1;
            }
        } else {
            s += n;
            d += n;
            if (s ^ d) & 7 == 0 {
                if n != 0 && d & 7 != 0 {
                    loop {
                        s -= 1;
                        let b = byte_via_word_k(s);
                        n -= 1;
                        d -= 1;
                        wr8(d, b);
                        if n == 0 || d & 7 == 0 {
                            break;
                        }
                    }
                }
                while n >= 64 {
                    for k in 1..=8 {
                        wr64(d - 8 * k, rd64(s - 8 * k));
                    }
                    n -= 64;
                    s -= 64;
                    d -= 64;
                }
                while n >= 8 {
                    s -= 8;
                    d -= 8;
                    wr64(d, rd64(s));
                    n -= 8;
                }
            }
            while n != 0 {
                s -= 1;
                d -= 1;
                wr8(d, byte_via_word_k(s));
                n -= 1;
            }
        }
        dst
    }
}

/// 0x54e20: strlen, reading each byte through its aligned word.
#[unsafe(export_name = "rb_fn_54e20")]
#[unsafe(link_section = ".text.fn_54e20")]
#[inline(never)]
pub unsafe extern "C" fn string_length(s: u64) -> u64 {
    unsafe {
        let mut n = 0;
        while byte_via_word_k(s + n) != 0 {
            n += 1;
        }
        n
    }
}

/// 0x55590: decimal string to int, with an optional leading '-'. SGI accumulates negatively and
/// negates at the end for a positive number.
#[unsafe(export_name = "rb_fn_55590")]
#[unsafe(link_section = ".text.fn_55590")]
#[inline(never)]
pub unsafe extern "C" fn parse_decimal(s: u64) -> i32 {
    unsafe {
        let mut p = s;
        let mut c = byte_via_word_l(p);
        let mut neg = false;
        if c == b'-' {
            p += 1;
            c = byte_via_word_l(p);
            neg = true;
        }
        let mut acc: i32 = 0;
        while c.is_ascii_digit() {
            p += 1;
            let d = (c - b'0') as i32;
            c = byte_via_word_l(p);
            acc = acc.wrapping_mul(10).wrapping_sub(d);
        }
        if neg { acc } else { acc.wrapping_neg() }
    }
}

/// 0x5566c: address of the first byte equal to `c` in the string, or 0 at the terminator.
#[unsafe(export_name = "rb_fn_5566c")]
#[unsafe(link_section = ".text.fn_5566c")]
#[inline(never)]
pub unsafe extern "C" fn find_char(s: u64, c: u64) -> u64 {
    unsafe {
        let mut p = s;
        loop {
            let b = byte_via_word_l(p);
            if b == 0 {
                return 0;
            }
            if b as u64 == c {
                return p;
            }
            p += 1;
        }
    }
}

/// 0x57afc: strtoul. Spaces and tabs, one sign, "0x"/"0b"/leading-0 base detection; a prefix is
/// skipped only when a digit follows. `endptr` gets the start when nothing parses.
#[unsafe(export_name = "rb_fn_57afc")]
#[unsafe(link_section = ".text.fn_57afc")]
#[inline(never)]
#[inline(never)]
pub unsafe extern "C" fn strtoul(nptr: *const u8, endptr: *mut *const u8, base: i64) -> u64 {
    unsafe {
        if !endptr.is_null() {
            *endptr = nptr;
        }
        let mut p = nptr;
        let mut c = *p;
        let mut neg = false;
        if !c.is_ascii_alphanumeric() {
            if c == b' ' || c == b'\t' {
                loop {
                    c = *p.add(1);
                    p = p.add(1);
                    if c != b' ' && c != b'\t' {
                        break;
                    }
                }
            }
            if c == b'-' || c == b'+' {
                neg = c == b'-';
                p = p.add(1);
                c = *p;
            }
        }
        let mut base = base;
        if base == 0 {
            base = 10;
            if c == b'0' {
                base = match *p.add(1) {
                    b'x' | b'X' => 16,
                    b'b' | b'B' => 2,
                    _ => 8,
                };
            }
        }
        if !c.is_ascii_alphanumeric() || digit_value(c) >= base {
            return 0;
        }
        if c == b'0' && base == 16 && matches!(*p.add(1), b'x' | b'X') && (*p.add(2)).is_ascii_hexdigit() {
            p = p.add(2);
            c = *p;
        } else if c == b'0' && base == 2 && matches!(*p.add(1), b'b' | b'B') && matches!(*p.add(2), b'0' | b'1') {
            p = p.add(2);
            c = *p;
        }
        let mut acc = digit_value(c) as u64;
        p = p.add(1);
        c = *p;
        while c.is_ascii_alphanumeric() && digit_value(c) < base {
            acc = acc.wrapping_mul(base as u64).wrapping_add(digit_value(c) as u64);
            p = p.add(1);
            c = *p;
        }
        if !endptr.is_null() {
            *endptr = p;
        }
        if neg { acc.wrapping_neg() } else { acc }
    }
}

/// 0x581b4: format into the buffer at `buf` (a printf-style `sprintf`); the extra arguments are spilled
/// to the frame where the formatter reads them as a va_list. Returns 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_581b4")]
#[unsafe(link_section = ".text.ovf.fn_581b4")]
pub unsafe extern "C" fn format_string(buf: u64, fmt: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64) -> u64 {
    #[repr(C)]
    struct Frame {
        buf: u64,
        fmt: u64,
        a2: u64,
        a3: u64,
        a4: u64,
        a5: u64,
        a6: u64,
        a7: u64,
    }
    unsafe {
        let mut f = MaybeUninit::<Frame>::uninit();
        let fp = f.as_mut_ptr();
        wr64(&raw mut (*fp).buf as u64, buf);
        core::ptr::write_volatile(&raw mut (*fp).a7, a7);
        core::ptr::write_volatile(&raw mut (*fp).a6, a6);
        core::ptr::write_volatile(&raw mut (*fp).a5, a5);
        core::ptr::write_volatile(&raw mut (*fp).a4, a4);
        core::ptr::write_volatile(&raw mut (*fp).fmt, fmt);
        core::ptr::write_volatile(&raw mut (*fp).a3, a3);
        core::ptr::write_volatile(&raw mut (*fp).a2, a2);
        names::doprnt(got!(GOT_SPRINTF_SINK), &raw mut (*fp).buf as u64, fmt, &raw mut (*fp).a2 as u64);
        wr8(rd64(&raw mut (*fp).buf as u64), 0);
        0
    }
}



/// 0x2f380: `(dst, base, value, width)`: the low `width` digits of `value` in `base` (lower case, zero padded, at least one) and a NUL. Gives `dst`.
/// A zero `base` traps in the divide, as SGI's does.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f380")]
#[unsafe(link_section = ".text.fn_2f380")]
pub unsafe extern "C" fn utoa_fixed_width(dst: *mut u8, base: u64, value: u64, width: u64) -> *mut u8 {
    unsafe {
        core::hint::assert_unchecked(base != 0);
        let width = if width == 0 { 1 } else { width };
        let mut at = dst.add(width as usize);
        wv(at, 0);
        if ((width as u32).wrapping_sub(1) as i32) < 0 {
            return dst;
        }
        let mut v = value;
        loop {
            let c = ((v % base) as u8).wrapping_add(48);
            v /= base;
            // SGI stores the digit, then overwrites it with the letter when it is past '9'.
            wv(at.sub(1), c);
            if c >= 58 {
                wv(at.sub(1), c.wrapping_add(39));
            }
            at = at.sub(1);
            if at == dst {
                return dst;
            }
        }
    }
}

/// The value of a digit in base 36: 0-9, then A-Z or a-z from ten.
#[inline(always)]
fn base36_digit(c: u8) -> Option<u64> {
    match c {
        b'0'..=b'9' => Some((c - b'0') as u64),
        b'A'..=b'Z' => Some((c - b'A') as u64 + 10),
        b'a'..=b'z' => Some((c - b'a') as u64 + 10),
        _ => None,
    }
}

/// 0x2f3f4: `(s, end)`: the number at `s`: an optional sign, then decimal, `0` and octal, `0x` and hex or `0b` and binary, then a `k`, `m` or `g` that scales it by 2^10, 2^20 or 2^30.
/// A hex digit is any letter (`0xg` is 16), as SGI's. `end`, when not null, gets the address after the number.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f3f4")]
#[unsafe(link_section = ".text.fn_2f3f4")]
pub unsafe extern "C" fn parse_number(s: *const u8, end: *mut *const u8) -> u64 {
    unsafe {
        let mut p = s;
        let mut neg = false;
        if *p == b'-' {
            p = p.add(1);
            neg = true;
        } else if *p == b'+' {
            p = p.add(1);
        }
        let mut v = 0u64;
        if *p == b'0' {
            p = p.add(1);
            if *p == b'x' || *p == b'X' {
                p = p.add(1);
                while let Some(d) = base36_digit(*p) {
                    v = (v << 4) + d;
                    p = p.add(1);
                }
            } else if *p == b'b' || *p == b'B' {
                p = p.add(1);
                while *p == b'0' || *p == b'1' {
                    v = (v << 1) + (*p - b'0') as u64;
                    p = p.add(1);
                }
            } else {
                while (b'0'..=b'7').contains(&*p) {
                    v = (v << 3) + (*p - b'0') as u64;
                    p = p.add(1);
                }
            }
        } else {
            while (*p).is_ascii_digit() {
                v = v * 10 + (*p - b'0') as u64;
                p = p.add(1);
            }
        }
        match *p {
            b'g' => {
                p = p.add(1);
                v <<= 30;
            }
            b'm' => {
                p = p.add(1);
                v <<= 20;
            }
            b'k' => {
                p = p.add(1);
                v <<= 10;
            }
            _ => {}
        }
        if !end.is_null() {
            *end = p;
        }
        if neg { v.wrapping_neg() } else { v }
    }
}

/// 0x2f6a4: `(spec, hi, lo)`: parses a bit range written `<hi:lo>` (the `<` optional; leading zeros skipped so they are not octal) from the first 15 bytes of `spec`
/// into two bytes; with no colon `lo` is `hi`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f6a4")]
#[unsafe(link_section = ".text.fn_2f6a4")]
pub unsafe extern "C" fn parse_bit_range(spec: u64, hi: *mut u8, lo: *mut u8) {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 16]>::uninit();
        let b = buf.as_mut_ptr() as *mut u8;
        names::copy_string_by_words(b as u64, spec, 16);
        *b.add(15) = 0;
        let mut s = if *b == b'<' { b.add(1) } else { b };
        while *s == b'0' {
            s = s.add(1);
        }
        *hi = names::parse_number(s, core::ptr::null_mut()) as u8;
        let colon = names::find_char(s as u64, b':' as u64);
        if colon == 0 {
            *lo = *hi;
            return;
        }
        s = (colon + 1) as *mut u8;
        while *s == b'0' {
            s = s.add(1);
        }
        *lo = names::parse_number(s, core::ptr::null_mut()) as u8;
    }
}

/// 0x2f77c: `(dst, base, value, width, prefix)`: writes `value` to `dst` in base 2, 8, 10 or 16 (anything else gives an empty string), with a `0b`, `0` or `0x` first when `prefix` is set.
/// Binary has `width` digits, octal and hex as many as hold `width` bits, decimal none of the padding.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f77c")]
#[unsafe(link_section = ".text.fn_2f77c")]
pub unsafe extern "C" fn format_number(dst: *mut u8, base: u64, value: u64, width: u64, prefix: u64) {
    unsafe {
        if base == 10 {
            names::utoa_fixed_width(dst, 10, value, 20);
            let mut r = dst as *const u8;
            while *r == b'0' && *r.add(1) != 0 {
                r = r.add(1);
            }
            let mut d = dst;
            loop {
                let c = *r;
                r = r.add(1);
                wv(d, c);
                if c == 0 {
                    break;
                }
                d = d.add(1);
            }
            return;
        }
        if base != 2 && base != 8 && base != 16 {
            return wv(dst, 0);
        }
        let mut at = dst;
        if prefix != 0 {
            at = dst.add(1);
            if base != 8 {
                wv(dst.add(1), if base == 2 { b'b' } else { b'x' });
                at = dst.add(2);
            }
            wv(dst, b'0');
        }
        let digits = match base {
            2 => width,
            8 => ((width as i32).wrapping_add(2) / 3) as i64 as u64,
            _ => ((width as i32).wrapping_add(3) / 4) as i64 as u64,
        };
        names::utoa_fixed_width(at, base, value, digits);
    }
}



/// 0x37ef0: replaces `skip` bytes at `s + at` with the string `ins`, moving the tail (NUL included) to suit; returns `s`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37ef0")]
#[unsafe(link_section = ".text.fn_37ef0")]
pub unsafe extern "C" fn splice_string(s: u64, at: u64, skip: u64, ins: u64) -> u64 {
    let pos = s.wrapping_add(at);
    let tail = pos.wrapping_add(skip);
    let n = names::string_length(ins);
    let tail_len = names::string_length(tail);
    names::move_bytes(pos.wrapping_add(n), tail, tail_len + 1);
    names::move_bytes(pos, ins, names::string_length(ins));
    s
}



/// 0x4669c: `(a, b)`: 0 when the strings have the same length and every byte of `a` occurs in `b`, else 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4669c")]
#[unsafe(link_section = ".text.fn_4669c")]
pub unsafe extern "C" fn letters_differ(a: u64, b: u64) -> u64 {
    unsafe {
        let n = names::string_length(a) as i32 as i64;
        if n != (names::string_length(b) as i64) {
            return 1;
        }
        let mut i = 0;
        while i < n {
            if names::find_char(b, core::ptr::read_volatile((a + i as u64) as *const u8) as u64) == 0 {
                return 1;
            }
            i += 1;
        }
        0
    }
}
