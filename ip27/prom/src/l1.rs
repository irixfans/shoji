//! l1 subsystem. Offsets of every function: subsystems.tsv.

#![allow(clippy::missing_safety_doc, dead_code, unsafe_op_in_unsafe_fn, unused_assignments, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use core::ptr::{read_volatile, read_volatile as rv, write_volatile as wv};
use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr64, wr8};

macro_rules! fmt {
    ($off:expr) => {
        gp_slot!("-32744") + $off
    };
}

/// Reserves `N` doublewords in the caller's frame without storing to them, so the frame is as large as
/// SGI's and the routines below it sit at the same stack addresses.
macro_rules! pad_frame {
    ($n:literal) => {
        let mut pad = MaybeUninit::<[u64; $n]>::uninit();
        core::hint::black_box(pad.as_mut_ptr());
    };
}

macro_rules! gp_slot {
    ($off:literal) => {{
        let v: u64;
        unsafe { core::arch::asm!(concat!("ld {v}, ", $off, "($gp)"), v = out(reg) v, options(pure, readonly, nostack)) };
        v
    }};
}

macro_rules! S_DSC { () => { pool_b(0x6c5b8) }; }

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// A constant loaded where it is used, so the compiler holds no callee-saved register for it across a call.
macro_rules! k {
    ($v:expr) => {{
        let r: u64;
        unsafe { asm!("dli {r}, {v}", r = out(reg) r, v = const (($v) as u64 as i64), options(nostack, preserves_flags)) };
        r
    }};
}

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

const FMT_LOG_PREFIX: u64 = 26200;

const FMT_ACP: u64 = 26216;

// Console log record.
const LOG_ID: usize = 0x00;

const LOG_RING: usize = 0x8c;

const LOG_HEAD: usize = 0x10c;

const LOG_TAIL: usize = 0x110;

const LOG_LINE_START: usize = 0x1b4;

const LOG_PREFIX: usize = 0x1b8;

const LOG_CHUNK: usize = 0x1be;

#[inline(always)]
unsafe fn st8(p: *mut u8, off: usize, v: u8) {
    wv(p.add(off), v)
}

#[inline(always)]
unsafe fn ld32(p: *const u8, off: usize) -> i32 {
    rv(p.add(off) as *const i32)
}

#[inline(always)]
unsafe fn st32(p: *mut u8, off: usize, v: i32) {
    wv(p.add(off) as *mut i32, v)
}

/// SGI takes the signed remainder by 128; every operand here is a ring index plus one, never negative,
/// so the mask gives the same result.
#[inline(always)]
fn srem128(x: i32) -> i32 {
    x & RING_MASK
}

#[inline(always)]
unsafe fn ring_put(log: *mut u8, at: i32, c: u8) {
    st8(log, at as usize + LOG_RING, c);
}

/// Moves the head of the ring one on and stores it.
#[inline(always)]
unsafe fn ring_advance(log: *mut u8) -> i32 {
    let h = srem128(ld32(log, LOG_HEAD) + 1);
    st32(log, LOG_HEAD, h);
    h
}

#[inline(always)]
fn ring_used(head: i32, tail: i32) -> i32 {
    if head < tail { head - tail + 128 } else { head - tail }
}

const RING_MASK: i32 = 0x7f;

#[inline(always)]
unsafe fn pool_b(flash: u64) -> u64 {
    unsafe { gp_ptr::<GP_STRINGS_B>() + (flash - 0x65fe8) }
}

const GP_STRINGS_B: i64 = -31200; // string pool at flash 0x65fe8

// SGI's own strings, read in place from the flash image through the pools above.
/// The doubleword at `gp + OFF`, the way SGI's code loads its pointer-table entries.
#[inline(always)]
unsafe fn gp_ptr<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { core::arch::asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nomem, nostack, preserves_flags, pure)) };
    v
}

const I2C_LOCK_BIT: u64 = 15;

const I2C_LOCK_WAIT_US: u64 = 5_000_000;

const I2C_XFER_TIMEOUT_US: u64 = 1_000_000;

const ELSC_I2C_ADDR: u64 = 8;

const GOT_KEYWORDS: i64 = -31088;

const KW_PREFIX3: u64 = 25976;

const KW_PREFIX2: u64 = 26024;

const KW_A: (u64, u64) = (25984, 4);

const KW_B: (u64, u64) = (25992, 3);

const KW_C: (u64, u64) = (25996, 3);

const KW_D: (u64, u64) = (26000, 4);

const KW_E: (u64, u64) = (26008, 9);

/// One entry of the PROM's pointer table, addressed from SGI's global pointer: a register address
/// or the start of a text block. Read in place, as SGI's code does.
#[inline(always)]
unsafe fn got<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nostack, readonly, pure)) };
    v
}

#[inline(always)]
unsafe fn lbu(p: u64) -> u8 {
    unsafe { core::ptr::read_volatile(p as *const u8) }
}

#[inline(always)]
unsafe fn lw(a: u64) -> i32 {
    unsafe { rd32(a) as i32 }
}

#[inline(always)]
unsafe fn sw(a: u64, v: i32) {
    unsafe { wr32(a, v as u32) }
}

/// Copy one word of the command text to `dst` (a space ends it) and return the byte after it.
/// `p` is left on that byte.
#[inline(always)]
unsafe fn copy_word(dst: &mut u64, p: &mut u64) -> u8 {
    unsafe {
        loop {
            wr8(*dst, lbu(*p));
            let next = lbu(*p + 1);
            *dst += 1;
            *p += 1;
            if next == 0 || next == b' ' {
                return next;
            }
        }
    }
}

/// The ring's next index, by SGI's sign-folding arithmetic (128 slots).
#[inline(always)]
fn next_slot(head: i32) -> i32 {
    let a = head.wrapping_add(1);
    let s = a >> 31;
    ((((a ^ s).wrapping_sub(s)) & 0x7f) ^ s).wrapping_sub(s)
}

#[inline(always)]
fn sx32(v: u32) -> u64 {
    v as i32 as i64 as u64
}

/// The text `n` past the first string pool.
#[inline(always)]
unsafe fn s1(n: u64) -> u64 {
    g!(-32744) + n
}

const GOT_STR2: i32 = -31000; // 0xc00000001fc65fe8, second string table base

/// The "dsp " prefix of the display-name string, in the second string table.
const STR2_DSP: u64 = 26080;



/// 0x6674: `(ctx, a, b, c)`: formats a name into `ctx` + 440 (0x581b4), opens it (0x541c0), reads its record (0x53f34) and clears 16 bytes (0x57afc).
#[unsafe(export_name = "rb_fn_06674")]
#[unsafe(link_section = ".text.fn_06674")]
#[unsafe(naked)]
pub unsafe extern "C" fn open_l1_record() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $8, $7, $0",
        "daddiu $29, $29, -112",
        "sd $16, 96($29)",
        "or $16, $4, $0",
        "or $1, $6, $0",
        "daddiu $4, $4, 440",
        "or $7, $1, $0",
        "or $2, $5, $0",
        "lui $5, 0xc000",
        "lui $6, 0x1fc6",
        "daddiu $5, $5, 0",
        "daddiu $6, $6, 24552",
        "dsll32 $5, $5, 0x0",
        "dadd $5, $5, $6",
        "or $6, $2, $0",
        "sd $31, 104($29)",
        "jal fn_581b4",
        "daddiu $5, $5, 26152",
        "or $4, $16, $0",
        "jal fn_541c0",
        "or $5, $0, $0",
        "bltz $2, 2f",
        "or $4, $2, $0",
        "or $4, $16, $0",
        "daddiu $5, $29, 0",
        "or $6, $0, $0",
        "jal fn_53f34",
        "or $7, $0, $0",
        "bgez $2, 1f",
        "or $4, $2, $0",
        "beq $0, $0, 3f",
        "ld $31, 104($29)",
        "1:",
        "addiu $6, $0, 16",
        "or $5, $0, $0",
        "jal fn_57afc",
        "daddiu $4, $29, 0",
        "sll $4, $2, 0x0",
        "2:",
        "ld $31, 104($29)",
        "3:",
        "or $2, $4, $0",
        "ld $16, 96($29)",
        "jr $31",
        "daddiu $29, $29, 112",
        ".set pop",
    )
}

/// 0x671c: `(reg, a, b, delay)`: writes a command word to `reg`, waits for reply bit 1, waits `delay` and returns bit 0.
#[unsafe(export_name = "rb_fn_0671c")]
#[unsafe(link_section = ".text.fn_0671c")]
#[unsafe(naked)]
pub unsafe extern "C" fn command_poll() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -48",
        "sd $23, 0($29)",
        "sd $16, 8($29)",
        "or $16, $4, $0",
        "sd $17, 32($29)",
        "or $17, $5, $0",
        "or $23, $6, $0",
        "sd $30, 24($29)",
        "sd $31, 16($29)",
        "jal fn_5a908",
        "or $30, $7, $0",
        "sll $3, $23, 0x2",
        "sll $1, $17, 0xa",
        "or $1, $1, $3",
        "or $1, $2, $1",
        "sd $1, 0($16)",
        "1:",
        "ld $17, 0($16)",
        "andi $4, $17, 0x2",
        "beq $4, $0, 1b",
        "ld $23, 0($29)",
        "jal fn_5ad88",
        "or $4, $30, $0",
        "ld $31, 16($29)",
        "ld $16, 8($29)",
        "ld $30, 24($29)",
        "andi $2, $17, 0x1",
        "ld $17, 32($29)",
        "jr $31",
        "daddiu $29, $29, 48",
        ".set pop",
    )
}

/// 0x97ec: `(dev)`: clears bit 1 of the word at +732.
#[inline(never)]
#[unsafe(export_name = "rb_fn_097ec")]
#[unsafe(link_section = ".text.fn_097ec")]
pub unsafe extern "C" fn lock_release(dev: u64) {
    unsafe { wr32(dev + 732, rd32(dev + 732) & !2) }
}

/// 0x9824: `(dev, verbose, v)`: sets bit 1 of the word at +732 once clear (500 polls); 1 on success, else 0 with a text.
#[unsafe(export_name = "rb_fn_09824")]
#[unsafe(link_section = ".text.fn_09824")]
#[unsafe(naked)]
pub unsafe extern "C" fn lock_acquire() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -48",
        "sd $6, 0($29)",
        "sd $16, 32($29)",
        "sd $31, 8($29)",
        "sd $19, 16($29)",
        "or $19, $5, $0",
        "sd $18, 24($29)",
        "or $18, $4, $0",
        "addiu $4, $0, 50",
        "jal fn_5ad88",
        "sd $17, 40($29)",
        "addiu $17, $0, -1",
        "or $16, $0, $0",
        "addiu $17, $17, 1",
        "1:",
        "lw $1, 732($18)",
        "andi $1, $1, 0x2",
        "beq $1, $0, 2f",
        "slti $2, $17, 500",
        "beq $2, $0, 2f",
        "addiu $16, $16, 1",
        "jal fn_5ad88",
        "addiu $4, $0, 50",
        "beq $0, $0, 1b",
        "addiu $17, $17, 1",
        "2:",
        "slti $3, $16, 500",
        "beq $3, $0, 4f",
        "addiu $2, $0, 1",
        "lw $5, 732($18)",
        "ori $5, $5, 0x2",
        "sw $5, 732($18)",
        "lw $4, 732($18)",
        "andi $4, $4, 0x2",
        "bne $4, $0, 8f",
        "nop",
        "beq $19, $0, 3f",
        "lui $4, 0xc000",
        "lui $5, 0x1fc7",
        "daddiu $4, $4, 0",
        "daddiu $5, $5, -8216",
        "dsll32 $4, $4, 0x0",
        "dadd $4, $4, $5",
        "ld $5, 0($29)",
        "jal fn_57844",
        "daddiu $4, $4, 25984",
        "3:",
        "beq $0, $0, 6f",
        "or $2, $0, $0",
        "4:",
        "beq $19, $0, 5f",
        "lui $4, 0xc000",
        "lui $5, 0x1fc7",
        "daddiu $4, $4, 0",
        "daddiu $5, $5, -8216",
        "dsll32 $4, $4, 0x0",
        "dadd $4, $4, $5",
        "ld $5, 0($29)",
        "jal fn_57844",
        "daddiu $4, $4, 26016",
        "5:",
        "or $2, $0, $0",
        "6:",
        "ld $19, 16($29)",
        "7:",
        "ld $31, 8($29)",
        "ld $16, 32($29)",
        "ld $17, 40($29)",
        "ld $18, 24($29)",
        "jr $31",
        "daddiu $29, $29, 48",
        "8:",
        "beq $0, $0, 7b",
        "ld $19, 16($29)",
        ".set pop",
    )
}

/// 0x18dcc: `(dev, v)`: after 0x3d2a8 on `dev` writes the byte `v` to its register 1802 (0x3a64c); the first negative answer is returned, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18dcc")]
#[unsafe(link_section = ".text.fn_18dcc")]
pub unsafe extern "C" fn write_device_byte(dev: u64, v: u64) -> i64 {
    let mut b = v as u8;
    unsafe {
        let r = names::check_id(dev);
        if r < 0 {
            return r;
        }
        let r = names::eeprom_write(dev, 1802, &mut b as *mut u8 as u64, 1);
        if r < 0 {
            return r;
        }
    }
    0
}

/// 0x1957c: `(rec, buf)`: 0x3d2a8's answer for `rec` when negative; else zeroes `buf[4]` and reads four characters at 0x701 into `buf` through 0x3d138.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1957c")]
#[unsafe(link_section = ".text.fn_1957c")]
pub unsafe extern "C" fn read_id_string() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -32",
        "sd $4, 0($29)",
        "sd $31, 16($29)",
        "jal fn_3d2a8",
        "sd $5, 8($29)",
        "bltz $2, .Lbc_195b8",
        "or $4, $2, $0",
        "ld $1, 8($29)",
        "addiu $7, $0, 4",
        "addiu $5, $0, 1793",
        "ld $4, 0($29)",
        "or $6, $1, $0",
        "jal fn_3d138",
        "sb $0, 4($1)",
        "or $4, $2, $0",
        ".Lbc_195b8:",
        "ld $31, 16($29)",
        "or $2, $4, $0",
        "jr $31",
        "daddiu $29, $29, 32",
        ".set pop",
    )
}

/// 0x195c8: `(dev, s)`: after 0x3d2a8 copies up to four bytes of the string `s`, padded with spaces, to the device's register 1793 (0x3a64c).
#[inline(never)]
#[unsafe(export_name = "rb_fn_195c8")]
#[unsafe(link_section = ".text.fn_195c8")]
pub unsafe extern "C" fn write_name(dev: u64, s: u64) -> i64 {
    unsafe {
        let r = names::check_id(dev);
        if r < 0 {
            return r;
        }
        let mut buf = [0u8; 4];
        let mut p = s;
        for slot in buf.iter_mut() {
            let c = rd8(p);
            if c == 0 {
                *slot = 32;
            } else {
                *slot = c;
                p += 1;
            }
        }
        names::eeprom_write(dev, 1793, buf.as_mut_ptr() as u64, 4)
    }
}

/// 0x19724: `(dev, a, b)`: after 0x3d2a8 writes the bytes `a` and `b` to the device's registers 1797 and 1798; the first negative answer is returned, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19724")]
#[unsafe(link_section = ".text.fn_19724")]
pub unsafe extern "C" fn write_two_bytes(dev: u64, a: u64, b: u64) -> i64 {
    let mut a = a as u8;
    let mut b = b as u8;
    unsafe {
        let r = names::check_id(dev);
        if r < 0 {
            return r;
        }
        let r = names::eeprom_write(dev, 1797, &mut a as *mut u8 as u64, 1);
        if r < 0 {
            return r;
        }
        let r = names::eeprom_write(dev, 1798, &mut b as *mut u8 as u64, 1);
        if r < 0 {
            return r;
        }
    }
    0
}

/// 0x19e08: send what the ring holds, up to 86 bytes at a time, to the remote console and drop the
/// bytes it acknowledges. Returns 0, or the error of a failed step.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19e08")]
#[unsafe(link_section = ".text.fn_19e08")]
pub unsafe extern "C" fn console_ring_flush(log: *mut u8) -> i64 {
    pad_frame!(10);
    let mut ack = MaybeUninit::<[u8; 16]>::uninit();
    let ack = ack.as_mut_ptr() as *mut u8;
    let mut pending = ring_used(ld32(log, LOG_HEAD), ld32(log, LOG_TAIL));
    while pending > 0 {
        let stamp = names::processor_index();
        (names::format_string((log.add(LOG_PREFIX) as u64), fmt!(FMT_ACP), stamp) as i64);
        let n = if 86 < pending { 86 } else { pending };
        let tail = ld32(log, LOG_TAIL);
        let to_end = 128 - tail;
        let src = log.add(tail as usize + LOG_RING);
        if to_end < n {
            names::move_bytes(log.add(LOG_CHUNK) as u64, src as u64, to_end as u64);
            names::move_bytes(log.add(to_end as usize + LOG_CHUNK) as u64, log.add(LOG_RING) as u64, (n - to_end) as u64);
        } else {
            names::move_bytes(log.add(LOG_CHUNK) as u64, src as u64, n as u64);
        }
        st8(log, n as usize + LOG_CHUNK, 0);
        let r = names::l1_exchange((log as u64), 0);
        if r < 0 {
            return r;
        }
        let r = names::parse_command_words((log as u64), ack, 0, 0);
        if r < 0 {
            return r;
        }
        let taken = (names::strtoul((ack as u64), 0, 16) as i64) as i32;
        let tail = if taken < 0 {
            ld32(log, LOG_TAIL)
        } else {
            let t = ld32(log, LOG_TAIL);
            if n < taken {
                t
            } else {
                let t = srem128(taken + t);
                st32(log, LOG_TAIL, t);
                t
            }
        };
        pending = ring_used(ld32(log, LOG_HEAD), tail);
    }
    0
}

/// 0x19fd8: put one character in the log ring, writing a line prefix (two letters and a number)
/// at the start of each line and flushing when little room is left. Returns 0 or -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19fd8")]
#[unsafe(link_section = ".text.fn_19fd8")]
pub unsafe extern "C" fn console_ring_putc(log: *mut u8, c: u64) -> i64 {
    let mut tail: i32;
    let mut head: i32;
    let line_start: i32;
    let mut not_wrapped: bool;
    if c == 10 || c == 13 {
        tail = ld32(log, LOG_TAIL);
        head = ld32(log, LOG_HEAD);
        not_wrapped = !(head < tail);
        line_start = ld32(log, LOG_LINE_START);
    } else {
        tail = ld32(log, LOG_TAIL);
        head = ld32(log, LOG_HEAD);
        if ring_used(head, tail) >= 84 {
            ring_put(log, head, 13);
            let h2 = ring_advance(log);
            ring_put(log, h2, 10);
            ring_advance(log);
            console_ring_flush(log);
            tail = ld32(log, LOG_TAIL);
            head = ld32(log, LOG_HEAD);
            st32(log, LOG_LINE_START, 1);
            line_start = 1;
            not_wrapped = !(head < tail);
        } else {
            line_start = ld32(log, LOG_LINE_START);
            not_wrapped = !(head < tail);
        }
    }
    if line_start != 0 && c != 13 {
        let room = if not_wrapped { tail - head + 127 } else { tail - head - 1 };
        if room < 8 && console_ring_flush(log) < 0 {
            return -1;
        }
        // The first result waits in the buffer's first word (the format output overwrites it after
        // use), which keeps the frame at SGI's 48 bytes.
        let mut frame = MaybeUninit::<[u64; 2]>::uninit();
        let buf = frame.as_mut_ptr() as *mut u8;
        wv(buf as *mut u64, names::slot_nibble());
        let b = names::cpu_number();
        let id = rv(log.add(LOG_ID) as *const i16) as i64;
        // SGI adds in 32 bits; the operands are a nibble and a processor number, so 64 bits agree.
        let (a, b) = (rv(buf as *const u64) as i64, b as i64);
        (names::format_string((buf as u64), fmt!(FMT_LOG_PREFIX), a + 48, b + 65, id) as i64);
        if rv(buf) != 0 {
            let mut p = buf;
            loop {
                let h = ld32(log, LOG_HEAD);
                ring_put(log, h, rv(p));
                head = srem128(h + 1);
                st32(log, LOG_HEAD, head);
                p = p.add(1);
                if rv(p) == 0 {
                    break;
                }
            }
        } else {
            head = ld32(log, LOG_HEAD);
        }
        tail = ld32(log, LOG_TAIL);
        st32(log, LOG_LINE_START, 0);
        not_wrapped = !(head < tail);
    }
    // Store the character itself; a line feed stores a carriage return before it, then flushes.
    let room = if not_wrapped { tail - head + 127 } else { tail - head - 1 };
    if room < 2 {
        if console_ring_flush(log) < 0 {
            return -1;
        }
        head = ld32(log, LOG_HEAD);
    }
    if c == 10 {
        ring_put(log, head, 13);
        let h = srem128(ld32(log, LOG_HEAD) + 1);
        st32(log, LOG_LINE_START, 1);
        st32(log, LOG_HEAD, h);
        ring_put(log, h, 10);
        ring_advance(log);
        if console_ring_flush(log) < 0 {
            return -1;
        }
        return 0;
    }
    ring_put(log, head, c as u8);
    ring_advance(log);
    if c == 13 {
        st32(log, LOG_LINE_START, 1);
    }
    0
}

/// 0x1a2d0: `(q)`: takes the next byte from the 128-byte input ring at `q` (read index +136, write index +132, bytes from +4), waiting on 0x1a35c while it is empty;
/// -1 when that fails other than with -10.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a2d0")]
#[unsafe(link_section = ".text.ovf.fn_1a2d0")]
pub unsafe extern "C" fn ring_get(q: u64) -> u64 {
    unsafe {
        let mut idx = sx32(rd32(q + 136));
        let mut head = rd32(q + 132);
        while head == idx as u32 {
            let r = names::read_line_step(q);
            if r < 0 && r != -10 {
                return u64::MAX;
            }
            idx = sx32(rd32(q + 136));
            head = rd32(q + 132);
        }
        let next = (idx as u32).wrapping_add(1) as i32;
        let s = next >> 31;
        let m = (((next ^ s).wrapping_sub(s)) & 0x7f) ^ s;
        let byte = rd8(idx.wrapping_add(q) + 4) as u64;
        wr32(q + 136, m.wrapping_sub(s) as u32);
        byte
    }
}

/// 0x1a35c: `(ctx)`: one step of a console line reader on a record with two 128-byte rings (+132 and +404 indexes), echoing through a callback at +416.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1a35c")]
#[unsafe(link_section = ".text.fn_1a35c")]
pub unsafe extern "C" fn read_line_step() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -32",
        "ld $5, -32744($28)",
        "sd $16, 0($29)",
        "or $16, $4, $0",
        "daddiu $4, $4, 440",
        "sd $31, 8($29)",
        "jal fn_581b4",
        "daddiu $5, $5, 26028",
        "or $4, $16, $0",
        "jal fn_541c0",
        "addiu $5, $0, 1",
        "or $4, $2, $0",
        "bltz $2, .Lbc_1a3d0",
        "sd $17, 16($29)",
        "daddiu $17, $16, 536",
        "ld $5, -32744($28)",
        "addiu $6, $0, 4",
        "or $4, $17, $0",
        "jal fn_3726c",
        "daddiu $5, $5, 26032",
        "beq $2, $0, .Lbc_1a3e8",
        "daddiu $4, $16, 542",
        "ld $2, 416($16)",
        "beq $2, $0, .Lbc_1a43c",
        "nop",
        "ld $4, 424($16)",
        "jalr $2",
        "or $5, $17, $0",
        ".Lbc_1a3cc:",
        "or $4, $0, $0",
        ".Lbc_1a3d0:",
        "ld $31, 8($29)",
        ".Lbc_1a3d4:",
        "or $2, $4, $0",
        "ld $16, 0($29)",
        "ld $17, 16($29)",
        "jr $31",
        "daddiu $29, $29, 32",
        ".Lbc_1a3e8:",
        "lbu $6, 542($16)",
        "beq $6, $0, .Lbc_1a3cc",
        "nop",
        "lw $5, 132($16)",
        "lbu $2, 542($16)",
        ".Lbc_1a3fc:",
        "daddu $6, $5, $16",
        "sb $2, 4($6)",
        "lw $5, 132($16)",
        "addiu $5, $5, 1",
        "sra $6, $5, 0x1f",
        "xor $5, $5, $6",
        "subu $5, $5, $6",
        "andi $5, $5, 0x7f",
        "xor $5, $5, $6",
        "subu $5, $5, $6",
        "sw $5, 132($16)",
        "lbu $2, 1($4)",
        "bne $2, $0, .Lbc_1a3fc",
        "daddiu $4, $4, 1",
        "beq $0, $0, .Lbc_1a3d0",
        "or $4, $0, $0",
        ".Lbc_1a43c:",
        "jal fn_54e20",
        "or $4, $17, $0",
        "lw $8, 408($16)",
        "lw $5, 404($16)",
        "sll $10, $2, 0x0",
        "slt $9, $5, $8",
        "addiu $10, $10, 1",
        "daddu $6, $5, $16",
        "bne $9, $0, .Lbc_1a46c",
        "subu $8, $8, $5",
        "beq $0, $0, .Lbc_1a470",
        "addiu $4, $8, 127",
        ".Lbc_1a46c:",
        "addiu $4, $8, -1",
        ".Lbc_1a470:",
        "slt $10, $4, $10",
        "beq $10, $0, .Lbc_1a484",
        "addiu $4, $0, -120",
        "beq $0, $0, .Lbc_1a3d4",
        "ld $31, 8($29)",
        ".Lbc_1a484:",
        "sb $2, 276($6)",
        "lw $5, 404($16)",
        "addiu $5, $5, 1",
        "sra $6, $5, 0x1f",
        "xor $5, $5, $6",
        "lbu $11, 536($16)",
        "subu $5, $5, $6",
        "andi $5, $5, 0x7f",
        "or $4, $17, $0",
        "xor $5, $5, $6",
        "subu $5, $5, $6",
        "beq $11, $0, .Lbc_1a3cc",
        "sw $5, 404($16)",
        "lbu $2, 0($17)",
        ".Lbc_1a4bc:",
        "daddu $6, $5, $16",
        "sb $2, 276($6)",
        "lw $5, 404($16)",
        "addiu $5, $5, 1",
        "sra $6, $5, 0x1f",
        "xor $5, $5, $6",
        "subu $5, $5, $6",
        "andi $5, $5, 0x7f",
        "xor $5, $5, $6",
        "subu $5, $5, $6",
        "sw $5, 404($16)",
        "lbu $2, 1($4)",
        "bne $2, $0, .Lbc_1a4bc",
        "daddiu $4, $4, 1",
        "beq $0, $0, .Lbc_1a3d0",
        "or $4, $0, $0",
        ".set pop",
    )
}

/// 0x1a4fc: `(q)`: 1 when the ring at `q` has a byte; when it looks empty asks 0x1a35c to fill it and looks again.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a4fc")]
#[unsafe(link_section = ".text.fn_1a4fc")]
pub unsafe extern "C" fn ring_ready(q: u64) -> u64 {
    unsafe {
        if rd32(q + 132) != rd32(q + 136) {
            return 1;
        }
        names::read_line_step(q);
        (rd32(q + 132) != rd32(q + 136)) as u64
    }
}

/// 0x1a554: 1 when 0x54794 (no arguments) returns a non-negative value.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1a554")]
#[unsafe(link_section = ".text.fn_1a554")]
pub unsafe extern "C" fn ring_string_available() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -16",
        "sd $31, 0($29)",
        "jal fn_54794",
        "nop",
        "ld $31, 0($29)",
        "daddiu $29, $29, 16",
        "slti $2, $2, 0",
        "jr $31",
        "xori $2, $2, 0x1",
        ".set pop",
    )
}

/// 0x1a578: `()`: 0x1a4fc on the current node's ring.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a578")]
#[unsafe(link_section = ".text.fn_1a578")]
pub unsafe extern "C" fn console_ready() -> u64 {
    unsafe { names::ring_ready(names::get_f5()) }
}

/// 0x1a59c: 0x19e08's answer for the result of 0x4010.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1a59c")]
#[unsafe(link_section = ".text.fn_1a59c")]
pub unsafe extern "C" fn flush_current_ring() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -16",
        "sd $31, 0($29)",
        "jal fn_04010",
        "nop",
        "jal fn_19e08",
        "or $4, $2, $0",
        "ld $31, 0($29)",
        "jr $31",
        "daddiu $29, $29, 16",
        ".set pop",
    )
}

/// 0x1a5c0: write one character to the log ring of the current processor's record.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a5c0")]
#[unsafe(link_section = ".text.fn_1a5c0")]
pub unsafe extern "C" fn console_putc(c: u64) -> i64 {
    console_ring_putc(names::get_f5() as *mut u8, c)
}

/// 0x1a5f0: `()`: 0x1a2d0 on the current node's ring.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a5f0")]
#[unsafe(link_section = ".text.fn_1a5f0")]
pub unsafe extern "C" fn console_get() -> u64 {
    unsafe { names::ring_get_1a2d0(names::get_f5()) }
}

/// 0x1a614: `()`: the ELSC console loop: each byte typed (0x1a5f0) is printed, a 3 ends it; between bytes it prints an interrupt note and clears the interrupt word
/// when bit 4 of the doubleword at gp-30872 is set, and prints a pending message (0x1a554), then waits 100,000 (0x5ad88).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a614")]
#[unsafe(link_section = ".text.fn_1a614")]
pub unsafe extern "C" fn l1_console_loop() -> u64 {
    unsafe {
        let mut line = MaybeUninit::<[u8; 80]>::uninit();
        let l = line.as_mut_ptr() as u64;
        loop {
            if names::console_ready() != 0 {
                let c = names::console_get();
                if c == 3 {
                    return c;
                }
                names::console_printf(s1(15592), c);
            }
            if (rd64(g!(-30872)) >> 4) & 1 != 0 {
                names::console_printf(s1(15624));
                wr64(g!(-30864), 4);
            }
            let me = names::get_f5();
            if names::ring_string_available(me, l, 80) != 0 {
                names::console_printf(s1(15664), l);
            }
            names::delay_usec(100000);
        }
    }
}

/// 0x1a6f8: `(arg, set)`: with `set` reads a command line (0x32560), sends it to the controller (0x541c0) when it starts with "mon" and prints the answer; otherwise
/// the console loop. Without `set` echoes typed bytes until a 3 or the abort check (0x4d61c).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a6f8")]
#[unsafe(link_section = ".text.fn_1a6f8")]
pub unsafe extern "C" fn l1_command(arg: u64, set: u64) -> u64 {
    unsafe {
        let me = names::get_f5();
        if set != 0 {
            let buf = me + 440;
            names::pop_bytes_to_buffer(arg, buf);
            if (names::str_compare_unbounded(buf, s1(15688)) as u64) == 0 {
                return names::l1_console_loop();
            }
            let r = names::l1_exchange(me, 0);
            if r < 0 {
                return crate::console::err_line_piece(s1(15696), r as u64);
            }
            return names::console_printf(s1(15720), me + 536);
        }
        loop {
            let c = names::console_get();
            if c == 3 {
                return 3;
            }
            let a = names::poll_link(arg + 1208);
            if a != 0 {
                return a;
            }
            names::console_putc(c);
            names::flush_current_ring();
        }
    }
}

/// 0x25d0c: `(rec, a, b)`: 0x3d2a8 on `rec`, then 0x3d138 with 1797 and `a` and with 1798 and `b` (count 1 each); the first negative answer ends it with that
/// answer, else 0.
#[unsafe(export_name = "rb_fn_25d0c")]
#[unsafe(link_section = ".text.fn_25d0c")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_device_pair() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sd $a1, 8($sp)",
        "sd $ra, 24($sp)",
        "sd $s0, 16($sp)",
        "or $s0, $a0, $zero",
        "jal fn_3d2a8",
        "sd $a2, 0($sp)",
        "bltz $v0, 1f",
        "or $a0, $s0, $zero",
        "addiu $a3, $zero, 1",
        "ld $a2, 8($sp)",
        "jal fn_3d138",
        "addiu $a1, $zero, 1797",
        "bltz $v0, 3f",
        "or $a0, $s0, $zero",
        "addiu $a3, $zero, 1",
        "ld $a2, 0($sp)",
        "jal fn_3d138",
        "addiu $a1, $zero, 1798",
        "bltz $v0, 4f",
        "nop",
        "or $v0, $zero, $zero",
        "1:",
        "ld $ra, 24($sp)",
        "2:",
        "ld $s0, 16($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
        "3:",
        "beq $zero, $zero, 2b",
        "ld $ra, 24($sp)",
        "4:",
        "beq $zero, $zero, 2b",
        "ld $ra, 24($sp)",
        ".set pop",
    )
}

/// Formats "dsc POS CHAR" into the L1 display buffer at `p + 440` and sends it; returns the first
/// negative status or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_38f24")]
#[unsafe(link_section = ".text.fn_38f24")]
pub unsafe extern "C" fn display_char(p: u64, pos: u64, ch: u64) -> i64 {
    unsafe {
        (names::format_string(p + 440, S_DSC!(), pos, ch) as i64);
        let r = names::l1_exchange(p, 0);
        if r < 0 {
            return r;
        }
        let r = names::parse_command_words(p, (0 as *mut u8), 0, 0);
        if r < 0 {
            return r;
        }
        0
    }
}

/// Displays one hex digit; the case of a-f follows `upper` being zero (A-F) or not (a-f).
#[inline(never)]
#[unsafe(export_name = "rb_fn_38f98")]
#[unsafe(link_section = ".text.fn_38f98")]
pub unsafe extern "C" fn display_hex_digit(p: u64, pos: u64, digit: i32, upper: u64) -> i64 {
    unsafe {
        let ch = if digit < 10 {
            digit.wrapping_add(48)
        } else {
            let base: i32 = if upper == 0 { 65 } else { 97 };
            digit.wrapping_add(base).wrapping_sub(10)
        };
        let r = display_char(p, pos, ch as i64 as u64);
        core::arch::asm!("", options(nostack, preserves_flags)); // no tail call: SGI keeps a 16-byte frame
        r
    }
}

/// Shows `v` as two hex digits at display columns 2n-1 and 2n.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3bc04")]
#[unsafe(link_section = ".text.ovf.fn_3bc04")]
pub unsafe extern "C" fn display_hex_byte(n: i32, v: u64) -> i64 {
    unsafe {
        let (n, v) = (n, v);
        display_hex_digit(
            names::get_f5(),
            read_volatile(&n).wrapping_add(read_volatile(&n)).wrapping_sub(1) as i64 as u64,
            ((read_volatile(&v) >> 4) & 0xf) as i32,
            0,
        );
        display_hex_digit(
            names::get_f5(),
            read_volatile(&n).wrapping_add(read_volatile(&n)) as i64 as u64,
            (read_volatile(&v) & 0xf) as i32,
            0,
        )
    }
}

/// 0x3d138: `(rec, addr, out, count)`: reads bytes of the device at `addr` through 0x5435c, one request each under the lock 15, into `out`: `count` of
/// them when it is not negative, otherwise until the next byte of `out` is zero or -count are read. Gives the last request's answer, which is
/// negative when it failed (the bytes before it are kept). When the byte at +28824 of the PROM's text is 55 and `addr` is 1792 to 1807,
/// copies `count` bytes from the PROM's table at +27032 + `addr` and gives `count`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d138")]
#[unsafe(link_section = ".text.ovf.fn_3d138_ak")]
pub unsafe extern "C" fn read_device_bytes(rec: u64, addr: u64, out: u64, count: i64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 2]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let text = g!(-31152);
        let mut at = addr as i32;
        let mut p = out;
        if rd8(text + 28824) == 55 && (addr as i64) >= 1792 && (addr as i64) < 1808 {
            let mut i = 0;
            while (i as i64) < count {
                wr8(p + i, rd8(text + 27032 + addr + i));
                i += 1;
            }
            return count;
        }
        let neg = (0i32.wrapping_sub(count as i32)) as i64;
        let mut n = 0i64;
        loop {
            wr8(sp, at as u8);
            names::acquire_lock(15, k!(5_000_000u64));
            let r = names::i2c_transfer(rd16(rec) as i16 as i64 as u64, (((at >> 8) & 7) | 0x50) as u64, sp, 1, sp + 4, sp + 8, 1, sp + 12, u64::MAX, k!(1_000_000u64), 0);
            names::clear_perf_cnt0_bit(15);
            let b = rd8(sp + 8);
            p += 1;
            if r < 0 {
                return r;
            }
            n += 1;
            wr8(p - 1, b);
            if count >= 0 {
                if count == n {
                    return r;
                }
            } else if rd8(p) == 0 || neg == n {
                return r;
            }
            at = at.wrapping_add(1);
        }
    }
}

/// 0x3d2a8: `(rec)`: reads one byte at 1792 (0x3d138): 0 for 0x37, -124 for another value, and a negative answer as it is.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d2a8")]
#[unsafe(link_section = ".text.fn_3d2a8")]
pub unsafe extern "C" fn check_id(rec: u64) -> i64 {
    unsafe {
        let mut b = MaybeUninit::<[u64; 1]>::uninit();
        asm!("/* {0} */", in(reg) b.as_mut_ptr(), options(nostack));
        let buf = b.as_mut_ptr() as u64;
        let r = names::read_device_bytes(rec, 1792, buf, 1);
        if r < 0 {
            return r;
        }
        if rd8(buf) == 0x37 { 0 } else { -124 }
    }
}

/// 0x46dc0: `(rec)`: 0x3d2a8 on the record, then 0x3d138 with 1800 for a byte of text it leaves; gives that byte or the first negative answer.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46dc0")]
#[unsafe(link_section = ".text.ovf.fn_46dc0")]
pub unsafe extern "C" fn read_text_byte(rec: u64) -> i64 {
    unsafe {
        let mut out = 0u64;
        let outp = &mut out as *mut u64 as u64;
        let v = names::check_id(rec);
        if v < 0 {
            return v;
        }
        let v = names::read_device_bytes(rec, 1800, outp, 1);
        if v < 0 {
            return v;
        }
        core::ptr::read_volatile(outp as *const u8) as i64
    }
}

/// 0x53f34: split the record's command text (at +536) into up to three words. Returns the number
/// of words stored (0 to 3), or a negative code for a recognised keyword or -112 for an unknown one.
#[unsafe(export_name = "rb_fn_53f34")]
#[unsafe(link_section = ".text.fn_53f34")]
#[inline(never)]
pub unsafe extern "C" fn parse_command_words(rec: u64, w1: u64, w2: u64, w3: u64) -> i32 {
    unsafe {
        if w1 != 0 {
            wr8(w1, 0);
        }
        if w2 != 0 {
            wr8(w2, 0);
        }
        if w3 != 0 {
            wr8(w3, 0);
        }
        let text = got::<GOT_KEYWORDS>();
        let buf = rec + 536;
        if names::strncmp_words(buf, text + KW_PREFIX3, 3) == 0 {
            let p = rec + 540;
            if names::strncmp_words(p, text + KW_A.0, KW_A.1) == 0 {
                return -101;
            }
            if names::strncmp_words(p, text + KW_B.0, KW_B.1) == 0 {
                return -102;
            }
            if names::strncmp_words(p, text + KW_C.0, KW_C.1) == 0 {
                return -103;
            }
            if names::strncmp_words(p, text + KW_D.0, KW_D.1) == 0 {
                return -104;
            }
            return if names::strncmp_words(p, text + KW_E.0, KW_E.1) == 0 { -105 } else { -112 };
        }
        if names::strncmp_words(buf, text + KW_PREFIX2, 2) != 0 {
            return -112;
        }
        let c = lbu(rec + 538);
        if c == 0 {
            return 0;
        }
        if c != b' ' {
            return -112;
        }
        let mut p = rec + 539;
        if lbu(p) == 0 || w1 == 0 {
            return 0;
        }
        let mut dst = w1;
        if lbu(p) != b' ' {
            copy_word(&mut dst, &mut p);
        }
        wr8(dst, 0);
        let mut c = lbu(p);
        if c == b' ' {
            c = lbu(p + 1);
            p += 1;
        }
        if c == 0 || w2 == 0 {
            return 1;
        }
        let mut dst = w2;
        if c != b' ' {
            c = copy_word(&mut dst, &mut p);
        }
        wr8(dst, 0);
        if c == b' ' {
            c = lbu(p + 1);
            p += 1;
        }
        if c == 0 || w3 == 0 {
            return 2;
        }
        let mut dst = w3;
        if c != b' ' {
            copy_word(&mut dst, &mut p);
        }
        wr8(dst, 0);
        3
    }
}

/// 0x541c0: send the record's string (at +440) to the system controller as a length-prefixed,
/// checksummed message and read the reply string into the record at +536. Returns 0, or the
/// transfer's or the framing's negative error code.
#[unsafe(export_name = "rb_fn_541c0")]
#[unsafe(link_section = ".text.ovf.fn_541c0")]
#[inline(never)]
pub unsafe extern "C" fn l1_exchange(rec: u64, flag: i32) -> i32 {
    unsafe {
        let mut tx = MaybeUninit::<[u8; 96]>::uninit();
        let mut rx = MaybeUninit::<[u8; 112]>::uninit();
        let mut tx_count = MaybeUninit::<i32>::uninit();
        let mut rx_count = MaybeUninit::<i32>::uninit();
        let txp = tx.as_mut_ptr() as u64;
        let rxp = rx.as_mut_ptr() as u64;
        let mut sum: i32 = 0;
        let mut src = rec + 440;
        let mut dst = txp + 1;
        loop {
            let b = lbu(src);
            if b == 0 {
                break;
            }
            wr8(dst, b);
            sum = sum.wrapping_add(b as i32);
            src += 1;
            dst += 1;
        }
        let len = src - (rec + 440);
        wr8(txp, len as u8);
        wr8(dst, 0i32.wrapping_sub(len as i32).wrapping_sub(sum) as u8);
        crate::util::acquire_lock(I2C_LOCK_BIT, I2C_LOCK_WAIT_US);
        let total = len as i32 + 2;
        let rc = crate::i2c::i2c_transfer(
            rd16(rec) as i16 as i64 as u64,
            ELSC_I2C_ADDR,
            txp,
            total as i64,
            tx_count.as_mut_ptr(),
            rxp,
            96,
            rx_count.as_mut_ptr(),
            2,
            I2C_XFER_TIMEOUT_US,
            flag,
        );
        names::clear_perf_cnt0_bit(I2C_LOCK_BIT);
        if rc < 0 {
            return rc;
        }
        if rd32(tx_count.as_ptr() as u64) as i32 != total {
            return -100;
        }
        let n = lbu(rxp) as u64;
        // A reply is its length byte, that many bytes, and a checksum; fewer than two bytes cannot
        // satisfy the equality, which is why it is the only count test.
        if (n >= 96) | (rd32(rx_count.as_ptr() as u64) as i32 as i64 != n as i64 + 2) {
            return -112;
        }
        let mut sum = n as i32;
        for k in 0..n {
            let c = lbu(rxp + 1 + k);
            wr8(rec + 536 + k, c);
            sum = sum.wrapping_add(c as i32);
        }
        let chk = lbu(rxp + n + 1) as i32;
        wr8(rec + 536 + n, 0);
        if sum.wrapping_add(chk) & 0xff == 0 { 0 } else { -111 }
    }
}

/// 0x54794: take one counted string from the 128-byte ring at `ring` +276 (head index at +408, tail
/// at +404): the first byte is the count; up to `cap`-1 bytes are stored and the rest dropped.
/// Returns 0, or -1 when the ring runs dry first.
#[unsafe(export_name = "rb_fn_54794")]
#[unsafe(link_section = ".text.fn_54794")]
#[inline(never)]
pub unsafe extern "C" fn ring_take_string(ring: u64, out: u64, cap: i32) -> i32 {
    unsafe {
        let limit = cap.wrapping_sub(1);
        let head = lw(ring + 408);
        if lw(ring + 404) == head {
            return -1;
        }
        let count = lbu(ring.wrapping_add(head as i64 as u64) + 276) as i32;
        sw(ring + 408, next_slot(head));
        let mut out = out;
        if count != 0 {
            let mut taken: i32 = 0;
            let mut seen: i32 = 0;
            let mut keep = 0 < limit;
            loop {
                let head = lw(ring + 408);
                if lw(ring + 404) == head {
                    return -1;
                }
                let c = lbu(ring.wrapping_add(head as i64 as u64) + 276);
                seen += 1;
                sw(ring + 408, next_slot(head));
                if keep {
                    wr8(out, c);
                    out += 1;
                    taken += 1;
                }
                keep = taken < limit;
                if seen == count {
                    break;
                }
            }
        }
        wr8(out, 0);
        0
    }
}

/// 0x5820c: put "dsp " and the first 8 characters of `name` (padded with spaces) in the context's
/// display-name field at +440, then run the two driver calls that publish it. Returns 0 or the failing
/// call's negative result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5820c")]
#[unsafe(link_section = ".text.fn_5820c")]
pub unsafe extern "C" fn set_display_name(ctx: u64, name: u64) -> i64 {
    unsafe {
        crate::libc::format_string(ctx + 440, got!(GOT_STR2) + STR2_DSP, 0, 0, 0, 0, 0, 0);
        let mut src = name;
        let mut c = rd8(src);
        let mut i = 0;
        loop {
            if c != 0 {
                src += 1;
                wr8(ctx + i + 444, c);
            } else {
                wr8(ctx + i + 444, 32);
            }
            i += 1;
            if i == 8 {
                break;
            }
            c = rd8(src);
        }
        wr8(ctx + 452, 0);
        let r = names::l1_exchange(ctx, 0);
        if r < 0 {
            return r;
        }
        let r = names::parse_command_words(ctx, (0 as *mut u8), 0, 0);
        if r < 0 {
            return r;
        }
        0
    }
}

/// 0x5aa38: `(a0, msg)`: when 0x5aa30 says an interrupt message is waiting, announces it and prints `msg`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5aa38")]
#[unsafe(link_section = ".text.ovf.fn_5aa38")]
pub unsafe extern "C" fn handle_l1_interrupt(a0: u64, msg: u64) {

    unsafe {
        let mut slot = msg;
        core::ptr::write_volatile(&mut slot, msg);
        let found = names::return_zero_a(a0);
        let text = g!(-31024);
        if found != 0 {
            names::return_minus_one(text + 3216);
            names::return_minus_one(core::ptr::read_volatile(&slot));
        }
    }
}

// 0x3ab78: fourteen cases of the error text dispatcher at 0x3ab30, which jumps into them by table. Each loads the text table
// from its gp slot, adds the text offset and leaves through a shared epilogue (SGI's lay in the dispatcher's cleared bytes).
// Assembly because the table fixes their addresses and Rust has no form for jumping to a shared exit.
core::arch::global_asm!(
    ".section .text.fn_3ab78,\"ax\"",
    ".set noreorder",
    ".global rb_fn_3ab78",
    "rb_fn_3ab78:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25568",
    ".global rb_fn_3ab78_at_c",
    "rb_fn_3ab78_at_c:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25592",
    ".global rb_fn_3ab78_at_18",
    "rb_fn_3ab78_at_18:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25624",
    ".global rb_fn_3ab78_at_24",
    "rb_fn_3ab78_at_24:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25640",
    ".global rb_fn_3ab78_at_30",
    "rb_fn_3ab78_at_30:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25672",
    ".global rb_fn_3ab78_at_3c",
    "rb_fn_3ab78_at_3c:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25696",
    ".global rb_fn_3ab78_at_48",
    "rb_fn_3ab78_at_48:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25736",
    ".global rb_fn_3ab78_at_54",
    "rb_fn_3ab78_at_54:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25768",
    ".global rb_fn_3ab78_at_60",
    "rb_fn_3ab78_at_60:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25792",
    ".global rb_fn_3ab78_at_6c",
    "rb_fn_3ab78_at_6c:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25824",
    ".global rb_fn_3ab78_at_78",
    "rb_fn_3ab78_at_78:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25864",
    ".global rb_fn_3ab78_at_84",
    "rb_fn_3ab78_at_84:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25896",
    ".global rb_fn_3ab78_at_90",
    "rb_fn_3ab78_at_90:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25920",
    ".global rb_fn_3ab78_at_9c",
    "rb_fn_3ab78_at_9c:",
    "ld $4, -31200($28)",
    "j rb_fn_3ab78_epilogue",
    "daddiu $4, $4, 25944",
    ".set reorder",
);

// The cases' shared exit: restores the return address the dispatcher stacked and returns the text address.
core::arch::global_asm!(
    ".section .text.ovf.fn_3ab30.epilogue,\"ax\"",
    ".set noreorder",
    ".global rb_fn_3ab78_epilogue",
    "rb_fn_3ab78_epilogue:",
    "ld $31, 0($29)",
    "move $2, $4",
    "jr $31",
    "daddiu $29, $29, 16",
    // The default case for the codes SGI's table leaves without a text: reports the code through 0x18a18 and leaves the same way.
    ".global rb_fn_3ab30_at_2c",
    "rb_fn_3ab30_at_2c:",
    "jal fn_18a18",
    "nop",
    "j rb_fn_3ab78_epilogue",
    "or $4, $2, $0",
    ".set reorder",
);
