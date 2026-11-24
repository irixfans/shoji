//! Work package e: flash 0x1878c to 0x1bb4c. The Dallas 1-wire part reader that builds the module's
//! NIC string (search, match-ROM, page reads, text formatting) and the console log ring that precedes
//! the banner. Spec: docs/research/specs/spec-ip27prom-e.md.
#![allow(unsafe_op_in_unsafe_fn)]

use crate::hw::rd64;
use core::mem::MaybeUninit;
use core::ptr::{read_volatile as rv, write_volatile as wv};

const SCRATCH_BIT22: u64 = 1 << 22;
/// Set by the first processor of the comparator rendezvous (the "alive" signal).
const SCRATCH_ALIVE: u64 = 1 << 23;

// SGI reaches its string pools and the hub register pointer through slots addressed from gp. The
// message constants are offsets into the pool at gp-32688 (flash 0x6dfe8) and the format ones into
// the pool at gp-32744 (flash 0x65fe8); both are SGI's bytes, read in place.
const MSG_NO_PRESENCE: u64 = 17464;
const MSG_REDIRECT_LOOP: u64 = 17536;
const MSG_BAD_CRC16: u64 = 17584;
const MSG_DATA_UNAVAILABLE: u64 = 17904;
const MSG_PAGE_A_UNAVAILABLE: u64 = 17936;
const MSG_PART: u64 = 17968;
const MSG_NAME: u64 = 17976;
const MSG_SERIAL: u64 = 17984;
const MSG_REVISION: u64 = 18000;
const MSG_GROUP: u64 = 18016;
const MSG_CAPABILITY: u64 = 18024;
const MSG_VARIETY: u64 = 18040;
const MSG_LASER: u64 = 18056;
const MSG_SEMI: u64 = 18064;
const MSG_NOT_PRESENT: u64 = 18072;
const MSG_READ_FAILED: u64 = 18120;
const MSG_CRC_FAILED: u64 = 18168;
const MSG_REDIRECT_PART: u64 = 18224;
const MSG_BAD_PARAM: u64 = 18280;
const MSG_CANT_ACCESS: u64 = 18336;
const FMT_LOG_PREFIX: u64 = 26200;
const FMT_ACP: u64 = 26216;

macro_rules! gp_slot {
    ($off:literal) => {{
        let v: u64;
        unsafe { core::arch::asm!(concat!("ld {v}, ", $off, "($gp)"), v = out(reg) v, options(pure, readonly, nostack)) };
        v
    }};
}
/// Address of message `off` in SGI's string pool.
macro_rules! msg {
    ($off:expr) => {
        gp_slot!("-32688") + $off
    };
}
macro_rules! fmt {
    ($off:expr) => {
        gp_slot!("-32744") + $off
    };
}

// Bus-driver record (NIC): the first two words are the bit-level operation and its context.
const BUS_OP: usize = 0x00;
const BUS_CTX: usize = 0x08;
// 1-wire ROM search state.
const SRCH_LAST_DISCREPANCY: usize = 0x10;
const SRCH_DONE: usize = 0x14;
const SRCH_BIT_NUMBER: usize = 0x18;
const SRCH_LAST_ZERO: usize = 0x1c;
/// Byte per ROM bit, indexed by bit number from 1.
const SRCH_BITS: usize = 0x1f;

// Console log record.
const LOG_ID: usize = 0x00;
const LOG_RING: usize = 0x8c;
const LOG_HEAD: usize = 0x10c;
const LOG_TAIL: usize = 0x110;
const LOG_LINE_START: usize = 0x1b4;
const LOG_PREFIX: usize = 0x1b8;
const LOG_CHUNK: usize = 0x1be;
const RING_MASK: i32 = 0x7f;

/// Reserves `N` doublewords in the caller's frame without storing to them, so the frame is as large as
/// SGI's and the routines below it sit at the same stack addresses.
macro_rules! pad_frame {
    ($n:literal) => {
        let mut pad = MaybeUninit::<[u64; $n]>::uninit();
        core::hint::black_box(pad.as_mut_ptr());
    };
}

/// A value the optimiser cannot see through, so a constant or address built from it is made where it is
/// used instead of being held in a saved register across calls (SGI's frames save few).
#[inline(always)]
fn opaque(mut x: u64) -> u64 {
    unsafe { core::arch::asm!("# {0}", inout(reg) x, options(nomem, nostack)) };
    x
}

type BusOp = unsafe extern "C" fn(ctx: u64, a: u64, b: u64, c: u64) -> i64;

unsafe extern "C" {
    fn fn_3dd68(byte: u64, crc: *mut u16);
    fn fn_3ddf0(nic: *mut u8) -> i64;
    fn fn_3de5c(nic: *mut u8, byte: u64) -> i64;
    fn fn_3ded8(nic: *mut u8, rom: *mut u8, family: *mut u8, crc: *mut u8) -> i64;
    fn fn_3aaf0(dst: *mut u8, src: u64);
    fn fn_04010() -> u64;
    fn fn_4cf50(dst: *mut u8, src: u64);
    fn fn_541c0(log: *mut u8, a: u64) -> i64;
    fn fn_53f34(log: *mut u8, buf: *mut u8, a: u64, b: u64) -> i64;
    fn fn_549dc(dst: *mut u8, src: *const u8, n: u64);
    fn fn_54e20(s: *const u8) -> u64;
    fn fn_57844(fmt: u64, ...) -> i64;
    fn fn_57afc(s: *const u8, end: u64, base: u64) -> i64;
    fn fn_581b4(buf: *mut u8, fmt: u64, ...) -> i64;
    fn fn_569a8() -> u64;
    fn fn_5aa80() -> u64;
    fn fn_06464() -> u64;
}

#[inline(always)]
unsafe fn ld8(p: *const u8, off: usize) -> u8 {
    rv(p.add(off))
}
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

/// 0x1878c: how many of the two boot-state bits (22 and 23) of IIO_SCRATCH_REG0 are set; one read each.
/// The register's address (hub offset 0x400150, local window, uncached) is the slot at gp-30920.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1878c")]
#[unsafe(link_section = ".text.fn_1878c")]
pub unsafe extern "C" fn scratch_state_count() -> u64 {
    let reg = gp_slot!("-30920");
    let first = rd64(reg);
    let second = rd64(reg);
    ((first & SCRATCH_BIT22 != 0) as u64) + ((second & SCRATCH_ALIVE != 0) as u64)
}

/// 0x18ac8: send one bit through the bus operation (a 1 is a short low pulse, a 0 a long one).
#[inline(never)]
#[unsafe(export_name = "rb_fn_18ac8")]
#[unsafe(link_section = ".text.fn_18ac8")]
pub unsafe extern "C" fn nic_write_bit(nic: *const u8, bit: u64) -> i64 {
    let op: BusOp = core::mem::transmute(rv(nic.add(BUS_OP) as *const u64));
    let ctx = rv(nic.add(BUS_CTX) as *const u64);
    let one = bit != 0;
    op(ctx, if one { 6 } else { 80 }, if one { 110 } else { 30 }, 0)
}

/// 0x18b08: next device of the 1-wire ROM search. 0 found, 1 no more, 2 none on the bus, 4 reset
/// reply other than presence, negative from the bus.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18b08")]
#[unsafe(link_section = ".text.fn_18b08")]
pub unsafe extern "C" fn nic_search_next(nic: *mut u8) -> i64 {
    if ld32(nic, SRCH_DONE) != 0 {
        return 1;
    }
    let r = nic_reset(nic);
    if r < 0 {
        return r;
    }
    if r != 0 {
        return 4;
    }
    st32(nic, SRCH_LAST_ZERO, 0);
    st32(nic, SRCH_BIT_NUMBER, 1);
    let r = fn_3de5c(nic, 0xf0);
    if r < 0 {
        return r;
    }
    // The first slot read is kept in the frame across the second; nothing else outlives a call.
    let mut spill = MaybeUninit::<u64>::uninit();
    loop {
        let bit = nic_read_bit(nic);
        if bit < 0 {
            return bit;
        }
        wv(spill.as_mut_ptr(), bit as u64);
        let complement = nic_read_bit(nic);
        if complement < 0 {
            return complement;
        }
        let bit = rv(spill.as_ptr()) as i64;
        if (bit.wrapping_sub(1) | complement.wrapping_sub(1)) == 0 {
            return 2;
        }
        let dir: u8;
        if bit != 0 || complement != 0 {
            let n = ld32(nic, SRCH_BIT_NUMBER) as usize;
            st8(nic, n + SRCH_BITS, bit as u8);
            dir = ld8(nic, ld32(nic, SRCH_BIT_NUMBER) as usize + SRCH_BITS);
        } else {
            let last = ld32(nic, SRCH_LAST_DISCREPANCY);
            let n = ld32(nic, SRCH_BIT_NUMBER);
            if last == n {
                st8(nic, n as usize + SRCH_BITS, 1);
                dir = ld8(nic, ld32(nic, SRCH_BIT_NUMBER) as usize + SRCH_BITS);
            } else if last < n {
                st8(nic, n as usize + SRCH_BITS, 0);
                let m = ld32(nic, SRCH_BIT_NUMBER);
                st32(nic, SRCH_LAST_ZERO, m);
                dir = ld8(nic, m as usize + SRCH_BITS);
            } else {
                let mut d = ld8(nic, n as usize + SRCH_BITS);
                if d == 0 {
                    st32(nic, SRCH_LAST_ZERO, n);
                    d = ld8(nic, n as usize + SRCH_BITS);
                }
                dir = d;
            }
        }
        let r = nic_write_bit(nic, dir as u64);
        if r < 0 {
            return r;
        }
        let n = ld32(nic, SRCH_BIT_NUMBER);
        st32(nic, SRCH_BIT_NUMBER, n + 1);
        if n < 64 {
            continue;
        }
        let z = ld32(nic, SRCH_LAST_ZERO);
        st32(nic, SRCH_LAST_DISCREPANCY, z);
        if z == 0 {
            st32(nic, SRCH_DONE, 1);
        }
        return 0;
    }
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
        let stamp = fn_06464();
        fn_581b4(log.add(LOG_PREFIX), fmt!(FMT_ACP), stamp);
        let n = if 86 < pending { 86 } else { pending };
        let tail = ld32(log, LOG_TAIL);
        let to_end = 128 - tail;
        let src = log.add(tail as usize + LOG_RING);
        if to_end < n {
            fn_549dc(log.add(LOG_CHUNK), src, to_end as u64);
            fn_549dc(log.add(to_end as usize + LOG_CHUNK), log.add(LOG_RING), (n - to_end) as u64);
        } else {
            fn_549dc(log.add(LOG_CHUNK), src, n as u64);
        }
        st8(log, n as usize + LOG_CHUNK, 0);
        let r = fn_541c0(log, 0);
        if r < 0 {
            return r;
        }
        let r = fn_53f34(log, ack, 0, 0);
        if r < 0 {
            return r;
        }
        let taken = fn_57afc(ack, 0, 16) as i32;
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
        wv(buf as *mut u64, fn_569a8());
        let b = fn_5aa80();
        let id = rv(log.add(LOG_ID) as *const i16) as i64;
        // SGI adds in 32 bits; the operands are a nibble and a processor number, so 64 bits agree.
        let (a, b) = (rv(buf as *const u64) as i64, b as i64);
        fn_581b4(buf, fmt!(FMT_LOG_PREFIX), a + 48, b + 65, id);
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

/// Messages for statuses 2 to 6 and for everything else, as 6-bit steps of 8 bytes from the first
/// (a lookup table here would be data in flash).
const STATUS_MSGS: u64 = {
    let offs = [MSG_READ_FAILED, MSG_CRC_FAILED, MSG_NOT_PRESENT, MSG_REDIRECT_PART, MSG_BAD_PARAM, MSG_CANT_ACCESS];
    let mut p = 0u64;
    let mut i = 0;
    while i < 6 {
        p |= ((offs[i] - MSG_NOT_PRESENT) / 8) << (6 * i);
        i += 1;
    }
    p
};

#[inline(always)]
fn status_text(status: u64) -> u64 {
    let i = status.wrapping_sub(2);
    let i = if i < 5 { i } else { 5 };
    MSG_NOT_PRESENT + 8 * ((STATUS_MSGS >> (6 * i)) & 63)
}

/// 0x1a5c0: write one character to the log ring of the current processor's record.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a5c0")]
#[unsafe(link_section = ".text.fn_1a5c0")]
pub unsafe extern "C" fn console_putc(c: u64) -> i64 {
    console_ring_putc(fn_04010() as *mut u8, c)
}

/// 0x1ac6c: the two lower-case hex digits of a byte, high digit first, stored at `out` (no terminator).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ac6c")]
#[unsafe(link_section = ".text.fn_1ac6c")]
pub unsafe extern "C" fn hex_byte(out: *mut u8, byte: u64) {
    st8(out, 0, hex_digit((byte >> 4) & 0xf));
    st8(out, 1, hex_digit(byte & 0xf));
}

#[inline(always)]
fn hex_digit(n: u64) -> u8 {
    (n + 0x30 + if n > 9 { 39 } else { 0 }) as u8
}

/// 0x1acec: read one slot from the 1-wire bus (the bus operation with the read timing).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1acec")]
#[unsafe(link_section = ".text.fn_1acec")]
pub unsafe extern "C" fn nic_read_bit(nic: *const u8) -> i64 {
    let op: BusOp = core::mem::transmute(rv(nic.add(BUS_OP) as *const u64));
    op(rv(nic.add(BUS_CTX) as *const u64), 6, 13, 100)
}

/// 0x1ad18: reset pulse and presence sample (the bus operation with the reset timing). 0 present.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ad18")]
#[unsafe(link_section = ".text.fn_1ad18")]
pub unsafe extern "C" fn nic_reset(nic: *const u8) -> i64 {
    let op: BusOp = core::mem::transmute(rv(nic.add(BUS_OP) as *const u64));
    op(rv(nic.add(BUS_CTX) as *const u64), 520, 65, 500)
}

/// 0x1ad44: reset, then select one part: Match ROM, family code, the six serial bytes from the last
/// to the first, and the CRC byte. 0 done, 4 no presence pulse, negative from the bus.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ad44")]
#[unsafe(link_section = ".text.fn_1ad44")]
pub unsafe extern "C" fn nic_match_rom(nic: *mut u8, family: *const u8, serial: *const u8, crc: *const u8) -> i64 {
    let r = nic_reset(nic);
    if r < 0 {
        return r;
    }
    if r != 0 {
        fn_57844(msg!(MSG_NO_PRESENCE));
        return 4;
    }
    let mut r = fn_3de5c(nic, 0x55);
    if r < 0 {
        return r;
    }
    r = fn_3de5c(nic, rv(family) as u64);
    if r < 0 {
        return r;
    }
    let mut i = 6;
    while i > 0 {
        i -= 1;
        r = fn_3de5c(nic, rv(serial.add(i)) as u64);
        if r < 0 {
            return r;
        }
    }
    r = fn_3de5c(nic, rv(crc) as u64);
    if r < 0 {
        return r;
    }
    0
}

/// 0x1ae84: follow the redirection map from page `first`, match the part and read that page (a Read
/// Memory command, address, then 32 bytes with a CRC16 check). 0 ok, 3 bad CRC, 5 redirection loop.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ae84")]
#[unsafe(link_section = ".text.fn_1ae84")]
pub unsafe extern "C" fn nic_read_page(
    nic: *mut u8,
    family: *const u8,
    serial: *const u8,
    crc: *const u8,
    first: u64,
    map: *const u8,
    out: *mut u8,
) -> i64 {
    pad_frame!(2);
    let mut page = first;
    let mut link = rv(map.add(page as usize));
    if link != 0xff {
        let mut hops = 0u64;
        loop {
            page = (!link) as u64 & 0xff;
            if hops == 63 {
                fn_57844(msg!(MSG_REDIRECT_LOOP));
                return 5;
            }
            link = rv(map.add(page as usize));
            hops += 1;
            if link == 0xff {
                break;
            }
        }
    }
    let r = nic_match_rom(nic, family, serial, crc);
    if r != 0 {
        return r;
    }
    let r = fn_3de5c(nic, 0xf0);
    if r < 0 {
        return r;
    }
    let addr = (page as u32) << 5;
    let r = fn_3de5c(nic, (addr & 0xff) as u64);
    if r < 0 {
        return r;
    }
    let r = fn_3de5c(nic, ((addr >> 8) & 0xff) as u64);
    if r < 0 {
        return r;
    }
    if rv(family) == 9 {
        let r = fn_3ddf0(nic);
        if r < 0 {
            return r;
        }
    }
    let mut i = 0usize;
    loop {
        let r = fn_3ddf0(nic);
        if r < 0 {
            return r;
        }
        i += 1;
        wv(out.add(i - 1), r as u8);
        if i == 32 {
            break;
        }
    }
    let mut crc16 = MaybeUninit::<u16>::uninit();
    let crc16 = crc16.as_mut_ptr();
    wv(crc16, 0);
    let mut i = 0usize;
    loop {
        fn_3dd68(rv(out.add(i)) as u64, crc16);
        i += 1;
        if i == 32 {
            break;
        }
    }
    if rv(crc16) == 0xb001 { 0 } else { 3 }
}

/// 0x1b008: append the hex of `n` bytes to the string at `dst`, and terminate it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b008")]
#[unsafe(link_section = ".text.fn_1b008")]
pub unsafe extern "C" fn append_hex(dst: *mut u8, src: *const u8, n: i64) {
    let mut w = dst.add(fn_54e20(dst) as usize);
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
    let start = dst.add(fn_54e20(dst) as usize);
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

/// 0x1b180: describe the part on the bus as text appended to `out`. 0 ok, 6 no buffer, else the
/// status of the search (1..5) or a read failure.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b180")]
#[unsafe(link_section = ".text.fn_1b180")]
pub unsafe extern "C" fn nic_describe(nic: *mut u8, out: *mut u8) -> i64 {
    if out.is_null() {
        return 6;
    }
    let s0 = out.add(fn_54e20(out) as usize);
    let mut frame = MaybeUninit::<[u8; 72]>::uninit();
    let fp = frame.as_mut_ptr() as u64;
    // Frame layout: ROM bytes 0-5, family 6, CRC 7, first page 8-39, second page 40-71. Each address is
    // rebuilt where used so the routine keeps few saved registers, as SGI's does.
    macro_rules! at {
        ($off:literal) => {
            (opaque(fp) + $off) as *mut u8
        };
    }
    loop {
        let status = fn_3ded8(nic, at!(0), at!(6), at!(7));
        if status != 0 {
            if status == 1 {
                return status;
            }
            fn_4cf50(s0, msg!(status_text(status as u64)));
            return status;
        }
        let f = rv(at!(6)) as u64;
        // Family 9 or 11, written as a mask so no constant stays in a saved register.
        if (f ^ opaque(9)) & 0xfffd != 0 {
            continue;
        }
        let r = nic_read_pages(nic, at!(6), at!(0), at!(7), at!(8), at!(40));
        if r == 0 {
            if rv(at!(8)) != 1 {
                fn_4cf50(s0, msg!(MSG_PAGE_A_UNAVAILABLE));
            } else {
                fn_4cf50(s0, msg!(MSG_PART));
                append_text(s0, at!(19), 19);
                append_text(s0, at!(40), 6);
                fn_3aaf0(s0, msg!(MSG_NAME));
                append_text(s0, at!(56), 14);
                fn_3aaf0(s0, msg!(MSG_SERIAL));
                append_text(s0, at!(9), 10);
                fn_3aaf0(s0, msg!(MSG_REVISION));
                append_text(s0, at!(46), 4);
                fn_3aaf0(s0, msg!(MSG_GROUP));
                append_hex(s0, at!(50), 1);
                fn_3aaf0(s0, msg!(MSG_CAPABILITY));
                append_hex(s0, at!(51), 4);
                fn_3aaf0(s0, msg!(MSG_VARIETY));
                append_hex(s0, at!(55), 1);
            }
        } else if r < 0 {
            return r;
        } else {
            fn_4cf50(s0, msg!(MSG_DATA_UNAVAILABLE));
        }
        fn_3aaf0(s0, msg!(MSG_LASER));
        append_hex(s0, at!(0), 6);
        fn_3aaf0(s0, msg!(MSG_SEMI));
        return 0;
    }
}

/// 0x1b80c: read the part's two 32-byte data pages into `page_a` and `page_b`. A family 9 part has
/// no redirection map (all 0xff); any other reads eight 8-byte pages of it first.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b80c")]
#[unsafe(link_section = ".text.fn_1b80c")]
pub unsafe extern "C" fn nic_read_pages(
    nic: *mut u8,
    family: *mut u8,
    serial: *mut u8,
    crc: *mut u8,
    page_a: *mut u8,
    page_b: *mut u8,
) -> i64 {
    pad_frame!(2);
    let mut map = MaybeUninit::<[u8; 64]>::uninit();
    let map = map.as_mut_ptr() as *mut u8;
    if rv(family) == 9 {
        let mut i = 0;
        while i < 64 {
            wv(map.add(i), 0xff);
            i += 1;
        }
        let r = nic_read_page(nic, family, serial, crc, 0, map, page_a);
        if r != 0 {
            return r;
        }
        return nic_read_page(nic, family, serial, crc, 1, map, page_b);
    }
    let r = nic_match_rom(nic, family, serial, crc);
    if r != 0 {
        return r;
    }
    let r = fn_3de5c(nic, 0xaa);
    if r < 0 {
        return r;
    }
    let r = fn_3de5c(nic, 0);
    if r < 0 {
        return r;
    }
    let r = fn_3de5c(nic, 1);
    if r < 0 {
        return r;
    }
    let mut data = MaybeUninit::<[u8; 10]>::uninit();
    let data = data.as_mut_ptr() as *mut u8;
    let mut crc16 = MaybeUninit::<u16>::uninit();
    let crc16 = crc16.as_mut_ptr();
    let mut page = 0u64;
    let mut dst = map;
    loop {
        let mut j = 0usize;
        loop {
            let r = fn_3ddf0(nic);
            if r < 0 {
                return r;
            }
            j += 1;
            wv(data.add(j - 1), r as u8);
            if j == 10 {
                break;
            }
        }
        wv(crc16, 0);
        if page == 0 {
            fn_3dd68(0xaa, crc16);
            fn_3dd68(0, crc16);
            fn_3dd68(1, crc16);
        }
        let mut k = 0usize;
        loop {
            fn_3dd68(rv(data.add(k)) as u64, crc16);
            k += 1;
            if k == 10 {
                break;
            }
        }
        if rv(crc16) != 0xb001 {
            fn_57844(msg!(MSG_BAD_CRC16), page);
            return 3;
        }
        let mut k = 0usize;
        while k < 8 {
            wv(dst.add(k), rv(data.add(k)));
            k += 1;
        }
        page += 1;
        dst = dst.add(8);
        if page == 8 {
            break;
        }
    }
    let r = nic_read_page(nic, family, serial, crc, 0, map, page_a);
    if r != 0 {
        return r;
    }
    let r = nic_read_page(nic, family, serial, crc, 1, map, page_b);
    if r != 0 {
        return r;
    }
    0
}
