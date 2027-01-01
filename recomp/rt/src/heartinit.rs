//! Sizes the Octane's four memory banks through HEART's bank words, in steps small enough to run with no stack.
//! docs/research/specs/spec-fw-recomp-reset-ip30.md

/// The probe word: valid, 2 GiB, base 0x40, so that a bank alone decodes at physical 0xa0000000.
pub const PROBE: u32 = 0x81bf_0040;
const VALID: u32 = 0x8000_0000;
const PATTERN: u64 = 0x5555_5555_5555_5555;

/// Bank words by what the aliasing tests found; the ones that cannot occur hold no size.
const WORDS: [u32; 16] = [
    0x0000_0040, 0x0001_0040, 0x0043_0040, 0x0047_0040, 0x008f_0040, 0x009f_0040, 0x40, 0x40,
    0x0101_0040, 0x0103_0040, 0x0147_0040, 0x014f_0040, 0x019f_0040, 0x01bf_0040, 0x40, 0x40,
];

/// The machine: a bank's word, HEART's revision, and doublewords at an offset from the probe address.
pub trait Hw {
    fn bank(&mut self, n: u32) -> u32;
    fn set_bank(&mut self, n: u32, word: u32);
    fn revision(&mut self) -> u32;
    fn load(&mut self, offset: u64) -> u64;
    fn store(&mut self, offset: u64, value: u64);
}

/// Size field plus one: the bank's size in units of 32 MiB.
fn units(word: u32) -> u32 {
    (word >> 16 & 0x3f) + 1
}

#[inline(always)]
fn distinct(h: &mut impl Hw, first: u64, second: u64) -> bool {
    h.store(first, PATTERN);
    h.store(second, !PATTERN);
    h.load(first) == PATTERN
}

#[inline(always)]
pub fn geometry(h: &mut impl Hw, addr: u64, revision: u32) -> usize {
    let mut index = 0;
    if distinct(h, addr + 0x100, addr) {
        index |= 8;
    }
    let row14 = distinct(h, addr, addr + 0x800_0000);
    if row14 {
        index |= 4;
    } else if distinct(h, addr, addr + 0x200_0000) {
        index |= 2;
    }
    let column = if revision >= 6 && !row14 { 0x400_0000 } else { 0x4000_0000 };
    if distinct(h, addr, addr + column) {
        index |= 1;
    }
    index
}

#[inline(always)]
fn clear_probe(h: &mut impl Hw) {
    let mut addr = 0;
    while addr < 32 {
        h.store(addr, 0);
        addr += 8;
    }
}

/// Gives bank `n` the probe word and says whether both DIMMs answer.
#[inline(always)]
pub fn present(h: &mut impl Hw, n: u32) -> bool {
    h.set_bank(n, PROBE);
    h.store(0, PATTERN);
    h.store(8, !PATTERN);
    h.store(16, 0);
    h.store(24, 0);
    if h.load(0) == PATTERN && h.load(8) == !PATTERN {
        return true;
    }
    clear_probe(h);
    false
}

/// The word for bank `n` from its two DIMMs' geometry; 0 when they differ or HEART cannot drive them.
#[inline(always)]
pub fn word(h: &mut impl Hw, n: u32, first: usize, second: usize, revision: u32) -> u32 {
    let first = WORDS[first & 15];
    if first != WORDS[second & 15] {
        return 0;
    }
    let mut word = first | VALID;
    h.set_bank(n, word);
    if revision < 6 && word & 1 << 22 != 0 {
        // four-bank 64 Mbit parts, which this HEART cannot drive
        h.store(0x80, 0);
        h.store(0x200_0080, !0);
        if h.load(0x80) == h.load(0x200_0080) {
            return 0;
        }
    }
    if revision >= 6 {
        h.store(0, 0);
        h.store(u64::from(units(word)) << 24, !0);
        if h.load(0) != 0 {
            word = word & !0x003f_0000 | (word >> 16 & 0x3f) >> 1 << 16;
            h.set_bank(n, word);
        }
    }
    word
}

/// Walks a one through the doubleword at `addr`.
#[inline(always)]
pub fn walk(h: &mut impl Hw, addr: u64) -> bool {
    let mut bit = 1u64;
    while bit != 0 {
        h.store(addr, bit);
        h.store(16, !bit);
        if h.load(addr) != bit {
            return false;
        }
        bit <<= 1;
    }
    true
}

/// Parks bank `n`: invalid at base 0x1ff, which keeps a 32 MiB bank apart from an empty one.
#[inline(always)]
pub fn park(h: &mut impl Hw, n: u32, word: u32) {
    h.set_bank(n, if word == 0 { 0 } else { word & !VALID | 0x1ff });
}

/// Places the parked banks largest first from physical 0x20000000 and returns their size in units of 32 MiB.
#[inline(always)]
pub fn place(h: &mut impl Hw) -> u32 {
    let mut next = 0x40;
    let mut size = 64;
    while size > 0 {
        let mut n = 0;
        while n < 4 {
            let word = h.bank(n);
            if word != 0 && word & VALID == 0 && units(word) == size {
                h.set_bank(n, word & !0x1ff | VALID | next);
                next += size;
            }
            n += 1;
        }
        size >>= 1;
    }
    // from the probe base at 2 GiB down to RAM's
    let mut n = 0;
    while n < 4 {
        let word = h.bank(n);
        if word & VALID != 0 {
            h.set_bank(n, word - 0x40);
        }
        n += 1;
    }
    next - 0x40
}
