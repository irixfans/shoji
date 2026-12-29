//! The parts of `post1` with no device or CP0 access, so host tests run them.

use crate::regs::*;

/// What the sizing probe found in one bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    Empty,
    Mb32,
    Mb128,
}

/// The doubleword written at `a` by the probe and the first-page test's
/// address fill: the address's complement above its own value.
pub const fn probe_pattern(a: u32) -> u64 {
    ((!a as u64) << 32) | a as u64
}

/// The four addresses probed in a bank, in the order they are written and read.
pub const PROBES: [u32; 4] = [0, PROBE_MID, PROBE_WRAP, PROBE_FAR];

/// Classify a bank from the four probe reads, reading only while the checks
/// pass as SGI's code does. A 32 MB part wraps onto the lower addresses.
pub fn classify(mut read: impl FnMut(usize) -> u64) -> Bank {
    let p = probe_pattern;
    let matches = |read: &mut dyn FnMut(usize) -> u64, want: [u32; 4]| {
        (0..4).all(|i| read(i) == p(want[i]))
    };
    if matches(&mut read, [PROBES[2], PROBES[3], PROBES[2], PROBES[3]]) {
        Bank::Mb32
    } else if matches(&mut read, PROBES) {
        Bank::Mb128
    } else {
        Bank::Empty
    }
}

/// The bank-control value for a bank starting at `base` of the combined
/// address space; 128 MB parts carry bit 8.
pub fn bank_control(base: u32, big: bool) -> u64 {
    let v = u64::from((base >> 25) & 0x1f);
    if big { v | 0x100 } else { v }
}

/// Whether a load-map chunk is refused. SGI's overlap test looks at where the
/// previous chunk ended (for the first, the type byte, 3), not this chunk's end.
pub fn refused(addr: u32, len: u32, prev_end: u32, stack_lo: u32, stack_hi: u32) -> bool {
    if addr & 3 != 0 || len & 3 != 0 {
        return true;
    }
    let end = prev_end & PHYS_MASK;
    let start = addr & PHYS_MASK;
    if end < stack_lo && stack_hi < start {
        return true;
    }
    end < (LOOP_LO & PHYS_MASK) && (LOOP_HI & PHYS_MASK) < start
}

/// Memory as the load-map copy sees it.
pub trait Bus {
    fn r8(&mut self, a: u32) -> u8;
    fn r32(&mut self, a: u32) -> u32;
    fn w8(&mut self, a: u32, v: u8);
    fn w32(&mut self, a: u32, v: u32);
}

pub const TYPE_OFFSET: u32 = 0x12;
pub const TYPE_LOAD_MAP: u8 = 3;
pub const FIRST_RECORD: u32 = 0x40;

/// A segment whose body is a load-map segment's length, its LZ4 block's length and the block.
pub const TYPE_PACKED: u8 = 4;

/// Unpack a `TYPE_PACKED` segment to `dst`; false when the block does not give what the lengths say.
pub fn unpack(b: &mut impl Bus, seg: u32, dst: u32) -> bool {
    let len = b.r32(seg + FIRST_RECORD);
    let mut src = seg + FIRST_RECORD + 8;
    let end = src + b.r32(seg + FIRST_RECORD + 4);
    let mut out = 0;
    while src < end {
        let token = u32::from(b.r8(src));
        src += 1;
        let literals = length(b, &mut src, end, token >> 4);
        if literals > end - src || literals > len - out {
            return false;
        }
        for _ in 0..literals {
            let v = b.r8(src);
            b.w8(dst + out, v);
            (src, out) = (src + 1, out + 1);
        }
        // the last sequence is literals only
        if src == end {
            break;
        }
        if end - src < 2 {
            return false;
        }
        let back = u32::from(b.r8(src)) | u32::from(b.r8(src + 1)) << 8;
        src += 2;
        let run = length(b, &mut src, end, token & 15) + 4;
        if back == 0 || back > out || run > len - out {
            return false;
        }
        for _ in 0..run {
            let v = b.r8(dst + out - back);
            b.w8(dst + out, v);
            out += 1;
        }
    }
    out == len
}

/// An LZ4 length: 15 in the token goes on in bytes, up to the first that is not 255.
fn length(b: &mut impl Bus, src: &mut u32, end: u32, mut n: u32) -> u32 {
    let mut more = n == 15;
    while more && *src < end {
        let v = b.r8(*src);
        *src += 1;
        n += u32::from(v);
        more = v == 255;
    }
    n
}

/// Copy the firmware's load map to RAM; the entry address, or `None` when the
/// type, a chunk or the word sum is wrong. `start` runs once the type is
/// accepted (SGI zeroes a CRIME register there).
pub fn load_map(b: &mut impl Bus, seg: u32, stack_lo: u32, stack_hi: u32, start: impl FnOnce()) -> Option<u32> {
    if b.r8(seg + TYPE_OFFSET) != TYPE_LOAD_MAP {
        return None;
    }
    start();
    let mut sum = 0u32;
    let mut at = seg;
    let mut record = seg + FIRST_RECORD;
    let mut skip = 0u32;
    let mut prev_end = u32::from(TYPE_LOAD_MAP);
    loop {
        let addr = b.r32(record);
        let len = b.r32(record + 4);
        if skip != 0 {
            sum = sum.wrapping_add(addr).wrapping_add(len);
        }
        if len == 0 {
            let balance = b.r32(at + 8);
            return if sum.wrapping_add(balance) == 0 { Some(addr) } else { None };
        }
        if refused(addr, len, prev_end, stack_lo, stack_hi) {
            return None;
        }
        let mut src = at + skip;
        let mut dst = addr | KSEG1;
        let mut n = len;
        loop {
            let (w0, w1, w2, w3) = (b.r32(src), b.r32(src + 4), b.r32(src + 8), b.r32(src + 12));
            sum = sum.wrapping_add(w0).wrapping_add(w1).wrapping_add(w2).wrapping_add(w3);
            b.w32(dst, w0);
            b.w32(dst + 4, w1);
            b.w32(dst + 8, w2);
            b.w32(dst + 12, w3);
            n = n.wrapping_sub(16);
            src += 16;
            dst += 16;
            if n == 0 {
                break;
            }
        }
        prev_end = dst;
        at = src;
        record = at;
        skip = 8;
    }
}
