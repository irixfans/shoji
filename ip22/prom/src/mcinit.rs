//! The memory controller from reset to usable RAM, in the order and with the values of chips `platforms/ip22/prom-memory-bringup.md`
//! at 1fdaf620 ("row N" is its table). No RAM or stack exists yet, so state lives in registers and the board is reached through `Hw`.
#![allow(dead_code)]

/// MC registers at the even word a little-endian CPU uses: the page's offset (the big-endian view) less 4.
pub mod reg {
    pub const CPUCTRL0: u32 = 0x00;
    pub const CPUCTRL1: u32 = 0x08;
    pub const SYSID: u32 = 0x18;
    pub const RPSS_DIVIDER: u32 = 0x28;
    pub const GIO64_ARB: u32 = 0x80;
    pub const MEMCFG0: u32 = 0xc0;
    pub const MEMCFG1: u32 = 0xc8;
    pub const CPU_MEMACC: u32 = 0xd0;
    pub const GIO_MEMACC: u32 = 0xd8;
    pub const CPU_ERROR_STAT: u32 = 0xe8;
    pub const GIO_ERROR_STAT: u32 = 0xf8;
    pub const DMA_CAUSE: u32 = 0x160;
    pub const DMA_CTL: u32 = 0x168;
    pub const RPSS_CTR: u32 = 0x1000;
    pub const DMA_MEMADR: u32 = 0x2000;
    pub const DMA_SIZE: u32 = 0x2010;
    pub const DMA_STRIDE: u32 = 0x2018;
    pub const DMA_GIO_ADRS: u32 = 0x2028;
    pub const DMA_MODE: u32 = 0x2030;
    pub const DMA_RUN: u32 = 0x2048;
}

/// CPUCTRL0 `little` (bit 18): the stock store clears it, a little-endian CPU needs the HPC3's byte registers steered.
pub const LITTLE: u32 = 1 << 18;
const CPUCTRL0_BASE: u32 = 0x3c00_2014;
const CPUCTRL1: u32 = 0x16;
const GIO64_ARB_INDY: u32 = 0x0000_0401;
const GIO64_ARB_FULL_HOUSE_REV0: u32 = 0x0000_6521;
const GIO64_ARB_FULL_HOUSE: u32 = 0x0000_c621;
const CPU_MEMACC: u32 = 0x1145_3433;
const GIO_MEMACC: u32 = 0x0003_4322;
const RPSS_DIVIDER: u32 = 0x0104;
/// RPSS ticks of 100 ns: 62.5 us.
const RPSS_TICKS: i32 = 625;
const DMA_MODE_FILL: u32 = 0x5a;
const DMA_STRIDE: u32 = 0x0001_0000;
const DMA_RUNNING: u32 = 0x40;
const DMA_ABORT: u32 = 0x37;
/// The low and high RAM windows of the physical map, and the 256 MiB the address test stops at.
const LOW_BASE: u32 = 0x0800_0000;
const LOW_END: u32 = 0x1800_0000;
const HIGH_BASE: u32 = 0x2000_0000;
const ADDRESS_TEST_MAX: u32 = 0x1000_0000;

/// The four patterns of the lane, wrap and data tests: one bit per SIMM's word of a 16-byte line.
const fn pattern(i: u32) -> u32 {
    0x1111_1111 << i
}

/// Row 10: the reset-time GIO64_ARB from the IOC's system ID byte (bit 0 set is an Indigo2, board revision in bits 4:1). The IP22 image
/// writes this at reset and its main routine later replaces it with `gio64_arb_settled`.
pub const fn gio64_arb(sysid: u8) -> u32 {
    match (sysid & 1, sysid >> 1 & 0xf) {
        (0, _) => GIO64_ARB_INDY,
        (_, 0) => GIO64_ARB_FULL_HOUSE_REV0,
        _ => GIO64_ARB_FULL_HOUSE,
    }
}

/// What the main routine leaves (the page's "After RAM is usable" table): `0x6521` below board revision 2, which differs from row 10 at revision 1.
pub const fn gio64_arb_settled(sysid: u8) -> u32 {
    match (sysid & 1, sysid >> 1 & 0xf) {
        (1, 0 | 1) => GIO64_ARB_FULL_HOUSE_REV0,
        _ => gio64_arb(sysid),
    }
}

/// The line size from CP0 Config (row 6): `1 << (SB + 4)` with a secondary cache, else 32 when either primary line bit is set.
pub const fn hwm(config: u32) -> u32 {
    let line = if config & (1 << 17) == 0 {
        1 << (((config >> 22) & 3) + 4)
    } else if config & 0x30 != 0 {
        32
    } else {
        16
    };
    line / 8 + 4
}

pub const fn cpuctrl0(config: u32) -> u32 {
    CPUCTRL0_BASE | hwm(config) << 20 | LITTLE
}

/// What one bank's address decode looks like at a MC revision: bank units of 4 MiB below 5, 16 MiB from 5 (row 19).
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Geometry {
    pub shift: u32,
    /// The first wrap distance tried, the span of the bank window and the half-word that points a bank at it.
    pub first: u32,
    pub span: u32,
    pub probe: u32,
}

pub const fn geometry(rev: u32) -> Geometry {
    if rev < 5 {
        Geometry { shift: 22, first: 4 << 20, span: 128 << 20, probe: 0x3f80 }
    } else {
        Geometry { shift: 24, first: 16 << 20, span: 512 << 20, probe: 0x3f20 }
    }
}

/// The sized-not-placed word (row 22, step 5): the size less one, the second sub-bank bit for 2, 8 and 32 units, base 0xff to keep it nonzero.
pub const fn size_word(units: u32) -> u32 {
    (units.wrapping_sub(1) << 8) | if units & 0x2a != 0 { 0x4000 } else { 0 } | 0xff
}

/// The half-word the data test runs under: valid, the size and sub-bank of `size_word`, the probe base.
pub const fn test_half(g: Geometry, size_word: u32) -> u32 {
    (g.probe & 0x20ff) | (size_word & 0xff00)
}

/// DMA_SIZE for `bytes` of fill: lines of 32768 bytes in the high half (row 33).
pub const fn dma_size(bytes: u32) -> u32 {
    (bytes << 1) | 0x8000
}

/// Row 39: four-line refresh bursts suffice unless a valid bank has size code 0 or 1 (4 or 8 MiB, or 16 or 32 with the revision 5 unit).
pub const fn small_bank(half: u32) -> bool {
    half & 0x2200 == 0x2000
}

/// Everything the sequence touches, so the host tests can stand in for it. Offsets are `reg::*`; window offsets are bytes from the
/// bank window at physical 0x20000000, `low_*` offsets bytes from physical 0x08000000, both uncached.
pub trait Hw {
    fn config(&mut self) -> u32;
    /// The IOC's system ID byte (row 10).
    fn sysid(&mut self) -> u8;
    fn mc_read(&mut self, off: u32) -> u32;
    fn mc_write(&mut self, off: u32, v: u32);
    /// Row 4's load from 0x1fbb0000, result discarded.
    fn hpc3_load(&mut self);
    /// Identity-maps `entries` 32 MiB pairs of 16 MiB pages uncached from physical 0x20000000 (row 22), and clears them again.
    fn map_window(&mut self, entries: u32);
    fn unmap_window(&mut self, entries: u32);
    fn win_read(&mut self, off: u32) -> u32;
    fn win_write(&mut self, off: u32, v: u32);
    fn low_read(&mut self, off: u32) -> u32;
    fn low_write(&mut self, off: u32, v: u32);
    /// Row 38: Index Store Tag with zero tags on the primary and secondary caches.
    fn tag_caches(&mut self);
    fn say(&mut self, text: &str);
    fn say_hex(&mut self, v: u32);
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Outcome {
    /// RAM is up: the MC revision and the bytes in the low and high windows.
    Ready { rev: u32, low: u32, high: u32 },
    /// Revision 5 or later with no bank in the low window (row 25), no usable bank (row 26), or the address test failed (row 27).
    NeedLowBank,
    NoMemory,
    AddressTest,
}

/// The bank half-word in the MC, bank 0 being the high half of MEMCFG0.
#[inline(always)]
fn get_half<H: Hw>(h: &mut H, i: u32) -> u32 {
    let w = h.mc_read(if i < 2 { reg::MEMCFG0 } else { reg::MEMCFG1 });
    if i & 1 == 0 { w >> 16 } else { w & 0xffff }
}

/// Writes one bank half-word by read-modify-write of its register and reads CPUCTRL0 after it, as the stock write routine does. The
/// MC's own registers are the state between phases: nothing here may rely on RAM or a stack.
#[inline(always)]
fn set_half<H: Hw>(h: &mut H, i: u32, v: u32) {
    let r = if i < 2 { reg::MEMCFG0 } else { reg::MEMCFG1 };
    let w = h.mc_read(r);
    h.mc_write(r, if i & 1 == 0 { v << 16 | (w & 0xffff) } else { (w & !0xffff) | v });
    h.mc_read(reg::CPUCTRL0);
}

/// Stores the four patterns at `at`, then reads each back and stores a zero 16 bytes on, so an empty SIMM's word cannot return the
/// pattern before it (inferred). The flags are 0x8000 for SIMM 0 down to 0x1000 for SIMM 3.
#[inline(always)]
fn pattern_test<H: Hw>(h: &mut H, at: u32) -> u32 {
    let mut i = 0;
    while i < 4 {
        h.win_write(at + 4 * i, pattern(i));
        i += 1;
    }
    let mut flags = 0;
    i = 0;
    while i < 4 {
        if h.win_read(at + 4 * i) != pattern(i) {
            flags |= 0x8000 >> i;
        }
        h.win_write(at + 16 + 4 * i, 0);
        i += 1;
    }
    flags
}

/// Step 3: the size of one sub-bank is the first distance whose patterns come back at the base; half the window is taken untested.
/// A partly zero read flags the SIMMs that read zero (which ones the page does not say). Returns the distance and the flags.
#[inline(always)]
pub fn wrap<H: Hw>(h: &mut H, rev: u32) -> (u32, u32) {
    let g = geometry(rev);
    let mut i = 0;
    while i < 4 {
        h.win_write(4 * i, 0);
        i += 1;
    }
    let mut dist = g.first;
    let mut flags = 0;
    while dist < g.span / 2 {
        i = 0;
        while i < 4 {
            h.win_write(dist + 4 * i, pattern(i));
            i += 1;
        }
        let (mut seen, mut zero) = (0, 0);
        i = 0;
        while i < 4 {
            if h.win_read(4 * i) != 0 {
                seen += 1;
            } else {
                zero |= 0x8000 >> i;
            }
            i += 1;
        }
        if seen != 0 {
            if seen != 4 {
                flags = zero;
            }
            break;
        }
        dist *= 4;
    }
    (dist, flags)
}

/// Step 6, one background: the first four words and the four at `mid` (half the bank) set to `fill`.
#[inline(always)]
pub fn data_fill<H: Hw>(h: &mut H, fill: u32, mid: u32) {
    let mut i = 0;
    while i < 4 {
        h.win_write(4 * i, fill);
        h.win_write(mid + 4 * i, fill);
        i += 1;
    }
}

/// Step 6, one word: walk word `w` of the group at `at` through every single-bit value over `fill`, checking all eight words after
/// each store, then restore it (unknown: whether the stock test restores). Zero when it passes.
#[inline(always)]
pub fn data_word<H: Hw>(h: &mut H, at: u32, w: u32, fill: u32, mid: u32) -> u32 {
    let word = at + 4 * w;
    let mut bit = 0;
    while bit < 32 {
        let v = (1u32 << bit) ^ fill;
        h.win_write(word, v);
        let mut a = 0;
        while a < 16 {
            if h.win_read(a) != if a == word { v } else { fill } || h.win_read(mid + a) != if mid + a == word { v } else { fill } {
                return 1;
            }
            a += 4;
        }
        bit += 1;
    }
    h.win_write(word, fill);
    0
}

/// Rows 2 to 15: error clears, the control and timing registers, and the wait for a refresh interval.
#[inline(always)]
pub fn init<H: Hw>(h: &mut H) {
    let config = h.config();
    h.mc_write(reg::CPU_ERROR_STAT, 0);
    h.mc_write(reg::GIO_ERROR_STAT, 0);
    // Unknown: the role of this load, and whether the HPC3, INT2 and UART set-up of rows 16 and 17 (not done here) is needed for RAM.
    h.hpc3_load();
    h.mc_read(reg::CPUCTRL0);
    h.mc_write(reg::CPUCTRL0, cpuctrl0(config));
    h.mc_read(reg::CPUCTRL0);
    h.mc_write(reg::CPUCTRL1, CPUCTRL1);
    h.mc_read(reg::CPUCTRL0);
    let sysid = h.sysid();
    h.mc_write(reg::GIO64_ARB, gio64_arb(sysid));
    h.mc_read(reg::CPUCTRL0);
    h.mc_write(reg::CPU_MEMACC, CPU_MEMACC);
    h.mc_write(reg::GIO_MEMACC, GIO_MEMACC);
    h.mc_write(reg::RPSS_DIVIDER, RPSS_DIVIDER);
    // Unknown: whether real DRAM needs the wait; the PROM waits one refresh interval at the reset CTRLD before the first probe.
    let t0 = h.mc_read(reg::RPSS_CTR);
    while (h.mc_read(reg::RPSS_CTR).wrapping_sub(t0) as i32) < RPSS_TICKS {}
}

/// Rows 19 to 22, where a failed DMA clear starts over: reads the revision, invalidates every bank and maps the probe window.
#[inline(always)]
pub fn start<H: Hw>(h: &mut H) -> u32 {
    let rev = h.mc_read(reg::SYSID) & 0xf;
    h.mc_write(reg::MEMCFG0, 0);
    h.mc_write(reg::MEMCFG1, 0);
    h.map_window(geometry(rev).span >> 25);
    rev
}

/// Steps 1 and 2 for bank `b`: points it at the probe window and runs the lane test. Zero flags go on to sizing; any flag drops the
/// bank (its half-word is zeroed). The other banks are as earlier banks left them, valid clear, so only this one answers.
#[inline(always)]
pub fn lane_test<H: Hw>(h: &mut H, b: u32, rev: u32) -> u32 {
    set_half(h, b, geometry(rev).probe);
    let flags = pattern_test(h, 0);
    if flags != 0 {
        set_half(h, b, 0);
    }
    flags
}

/// Steps 4 and 5: the second sub-bank test at half the window with bit 14 set, then the bank left valid at the probe base with its
/// size, ready for the data test. `dist` is the wrap distance. Returns the bank's bytes.
#[inline(always)]
pub fn sub_bank<H: Hw>(h: &mut H, b: u32, rev: u32, dist: u32) -> u32 {
    let g = geometry(rev);
    set_half(h, b, g.probe | 0x4000);
    let units;
    if pattern_test(h, g.span / 2) == 0 {
        units = dist >> (g.shift - 1);
    } else {
        set_half(h, b, g.probe);
        units = dist >> g.shift;
    }
    set_half(h, b, test_half(g, size_word(units)));
    units << g.shift
}

/// Step 7: the sized-not-placed word after a passing data test, or zero (with a message) after a failing one.
#[inline(always)]
pub fn bank_done<H: Hw>(h: &mut H, b: u32, passed: u32) {
    if passed != 0 {
        let half = get_half(h, b);
        set_half(h, b, (half & 0x5f00) | 0xff);
    } else {
        h.say("shoji PROM: memory data test failed, bank dropped\n");
        set_half(h, b, 0);
    }
}

/// Row 24 start: the next free base in the low and the high window, in bank units, packed `low << 8 | high`.
#[inline(always)]
pub const fn place_start(rev: u32) -> u32 {
    let shift = geometry(rev).shift;
    (LOW_BASE >> shift) << 8 | (HIGH_BASE >> shift)
}

/// Row 24 for bank `b` at one unit count: largest first, each at a multiple of its size from 0x08000000, then from 0x20000000
/// (unknown: whether the page's low and high pointers are one; one here). Returns the pointers, packed.
#[inline(always)]
pub fn place_bank<H: Hw>(h: &mut H, b: u32, count: u32, rev: u32, next: u32) -> u32 {
    let shift = geometry(rev).shift;
    let w = get_half(h, b);
    // A sized word is nonzero, has its valid bit clear and the size less one in bits 12:8.
    if w == 0 || w & 0x2000 != 0 || (w >> 8) & 0x1f != count - 1 {
        return next;
    }
    let (low, high) = (next >> 8, next & 0xff);
    if (rev >= 5 && count >= 16) || low >= LOW_END >> shift {
        set_half(h, b, (w & !0xff) | 0x2000 | high);
        low << 8 | (high + count)
    } else {
        set_half(h, b, (w & !0xff) | 0x2000 | low);
        (low + count) << 8 | high
    }
}

/// The bytes in the low and high window, from the pointers `place_bank` ended with.
#[inline(always)]
pub const fn place_totals(rev: u32, next: u32) -> (u32, u32) {
    let shift = geometry(rev).shift;
    (((next >> 8) - (LOW_BASE >> shift)) << shift, ((next & 0xff) - (HIGH_BASE >> shift)) << shift)
}

/// Rows 25 and 26: zero for go on, else what the stock PROM prints before it halts. `lanes` has bank i's flags nibble at bits 4i.
#[inline(always)]
pub fn check<H: Hw>(h: &mut H, rev: u32, low: u32, high: u32, lanes: u32) -> u32 {
    if rev >= 5 && low == 0 {
        h.say("shoji PROM: need at least one bank of memory that is less than or equal to 128M\n");
        return 1;
    }
    if low + high == 0 {
        let mut i = 0;
        while i < 4 {
            let f = lanes >> (4 * i) & 0xf;
            // An empty bank fails all four lanes and is not reported.
            if f != 0 && f != 0xf {
                h.say("shoji PROM: lanes failed, bank ");
                h.say_hex(i);
                h.say(" flags ");
                h.say_hex(f << 12);
                h.say("\n");
            }
            i += 1;
        }
        h.say("shoji PROM: no usable memory found: make sure there is a full bank (4 SIMMs)\n");
        return 2;
    }
    0
}

/// Row 27: each address stored at itself at offsets 4, 8, 16, ... below the size (at most 256 MiB), then read back. Zero when it passes.
#[inline(always)]
pub fn address_test<H: Hw>(h: &mut H, low: u32) -> u32 {
    let limit = if low < ADDRESS_TEST_MAX { low } else { ADDRESS_TEST_MAX };
    let mut off = 4;
    while off < limit {
        h.low_write(off, 0xa000_0000 + LOW_BASE + off);
        off <<= 1;
    }
    off = 4;
    while off < limit {
        if h.low_read(off) != 0xa000_0000 + LOW_BASE + off {
            h.say("shoji PROM: memory diagnostic (address test) FAILED\n");
            return 1;
        }
        off <<= 1;
    }
    0
}

/// Runs the DMA engine in fill mode over `bytes` from `at` and waits (rows 28 to 37). False when it did not start or aborted.
#[inline(always)]
fn dma_run<H: Hw>(h: &mut H, at: u32, bytes: u32, second: bool) -> bool {
    h.mc_write(reg::DMA_MEMADR, at);
    if !second {
        h.mc_write(reg::DMA_MODE, DMA_MODE_FILL);
        h.mc_write(reg::DMA_STRIDE, DMA_STRIDE);
    }
    h.mc_write(reg::DMA_SIZE, dma_size(bytes));
    h.mc_write(reg::DMA_GIO_ADRS, 0);
    // Unknown: a fill that ends before this first read reads as "failed to start" (the page has no timing for it).
    let first = h.mc_read(reg::DMA_RUN);
    let started = if second { first != 0 } else { first & DMA_RUNNING != 0 };
    if !started {
        h.say("shoji PROM: VDMA Clear failed to start\n");
        return false;
    }
    let mut r = h.mc_read(reg::DMA_RUN);
    while r & DMA_RUNNING != 0 {
        r = h.mc_read(reg::DMA_RUN);
    }
    if r & DMA_ABORT != 0 {
        h.say("shoji PROM: VDMA Clear aborted\n");
        return false;
    }
    h.mc_write(reg::DMA_CAUSE, 0);
    true
}

/// Rows 28 to 37: the DMA clear of both windows. Zero when it ran; nonzero after a failure, when the stock PROM runs the probe again.
#[inline(always)]
pub fn clear<H: Hw>(h: &mut H, low: u32, high: u32) -> u32 {
    h.mc_write(reg::DMA_CTL, 0);
    h.mc_write(reg::DMA_CAUSE, 0);
    if !dma_run(h, LOW_BASE, low, false) {
        return 1;
    }
    if high != 0 && !dma_run(h, HIGH_BASE, high, true) {
        return 1;
    }
    0
}

/// Rows 38 and 39: the cache tags and the refresh adjustment, and the end of the probe window.
#[inline(always)]
pub fn finish<H: Hw>(h: &mut H, rev: u32) {
    h.tag_caches();
    let m0 = h.mc_read(reg::MEMCFG0);
    let m1 = h.mc_read(reg::MEMCFG1);
    if !(small_bank(m0 >> 16) || small_bank(m0 & 0xffff) || small_bank(m1 >> 16) || small_bank(m1 & 0xffff)) {
        let c = h.mc_read(reg::CPUCTRL0);
        h.mc_write(reg::CPUCTRL0, (c & !0xf) | 2);
    }
    // The page does not say what clears the TLB entries and PageMask of row 22; the hand-over needs them gone.
    h.unmap_window(geometry(rev).span >> 25);
}

/// All of it in the page's order. The little-endian reset path (`le.rs`) runs the same phases, one call at a time from assembly,
/// because a function that holds the whole state does not fit the registers and there is no stack to spill to.
pub fn bring_up<H: Hw>(h: &mut H) -> Outcome {
    init(h);
    loop {
        let rev = start(h);
        let mut lanes = 0;
        let mut b = 0;
        while b < 4 {
            let mut flags = lane_test(h, b, rev);
            if flags == 0 {
                let (dist, partial) = wrap(h, rev);
                flags = partial;
                let bytes = sub_bank(h, b, rev, dist);
                let mid = bytes / 2;
                let mut passed = 1;
                let mut fill = 0;
                'test: loop {
                    data_fill(h, fill, mid);
                    for at in [mid, 0] {
                        let mut w = 4;
                        while w != 0 {
                            w -= 1;
                            if data_word(h, at, w, fill, mid) != 0 {
                                passed = 0;
                                break 'test;
                            }
                        }
                    }
                    if fill != 0 {
                        break;
                    }
                    fill = !0;
                }
                bank_done(h, b, passed);
            }
            lanes |= (flags >> 12) << (4 * b);
            b += 1;
        }
        let mut next = place_start(rev);
        let mut count = 32;
        while count != 0 {
            let mut b = 0;
            while b < 4 {
                next = place_bank(h, b, count, rev, next);
                b += 1;
            }
            count >>= 1;
        }
        let (low, high) = place_totals(rev, next);
        match check(h, rev, low, high, lanes) {
            1 => return Outcome::NeedLowBank,
            2 => return Outcome::NoMemory,
            _ => {}
        }
        if address_test(h, low) != 0 {
            return Outcome::AddressTest;
        }
        if clear(h, low, high) != 0 {
            continue;
        }
        finish(h, rev);
        return Outcome::Ready { rev, low, high };
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::collections::BTreeMap;
    use std::string::String;
    use std::vec::Vec;

    /// What `place_banks` makes of four sized words: MEMCFG0, MEMCFG1 and the bytes in the low and high windows.
    fn placed(rev: u32, w: [u32; 4]) -> (u32, u32, u32, u32) {
        let mut s = Sim::new(rev, [None; 4]);
        s.regs.insert(reg::MEMCFG0, w[0] << 16 | w[1]);
        s.regs.insert(reg::MEMCFG1, w[2] << 16 | w[3]);
        let mut next = place_start(rev);
        for count in [32, 16, 8, 4, 2, 1] {
            for b in 0..4 {
                next = place_bank(&mut s, b, count, rev, next);
            }
        }
        let (low, high) = place_totals(rev, next);
        (s.regs[&reg::MEMCFG0], s.regs[&reg::MEMCFG1], low, high)
    }

    #[test]
    fn the_line_size_gives_the_high_water_mark_and_the_register_value() {
        // Config SB (bits 23:22) with a secondary cache: 16, 32, 64, 128 bytes.
        assert_eq!([0, 1, 2, 3].map(|sb| hwm(sb << 22)), [6, 8, 12, 20]);
        // No secondary cache (bit 17): 32 when either primary line bit is set, else 16.
        assert_eq!([hwm(1 << 17), hwm(1 << 17 | 0x10), hwm(1 << 17 | 0x20)], [6, 8, 8]);
        assert_eq!(cpuctrl0(3 << 22) & !LITTLE, 0x3d40_2014);
        assert_eq!(cpuctrl0(0) & !LITTLE, 0x3c60_2014);
        assert_eq!(cpuctrl0(1 << 22) & !LITTLE, 0x3c80_2014);
        assert_eq!(cpuctrl0(2 << 22) & !LITTLE, 0x3cc0_2014);
        assert_eq!(cpuctrl0(3 << 22), 0x3d44_2014);
    }

    #[test]
    fn the_size_word_is_the_pages_intermediate_form() {
        let words: Vec<u32> = [1, 2, 4, 8, 16, 32].iter().map(|u| size_word(*u)).collect();
        assert_eq!(words, [0x00ff, 0x41ff, 0x03ff, 0x47ff, 0x0fff, 0x5fff]);
    }

    #[test]
    fn the_data_test_half_keeps_the_probe_base_and_takes_the_size() {
        assert_eq!(test_half(geometry(3), 0x03ff), 0x2380);
        assert_eq!(test_half(geometry(3), 0x47ff), 0x6780);
        assert_eq!(test_half(geometry(5), 0x03ff), 0x2320);
    }

    #[test]
    fn the_pages_worked_example_places_to_memcfg0_23286720() {
        let (m0, m1, low, high) = placed(3, [0x03ff, 0x47ff, 0, 0]);
        assert_eq!((m0, m1, low, high), (0x2328_6720, 0, 0x0300_0000, 0));
        assert_eq!(dma_size(low), 0x0600_8000);
    }

    #[test]
    fn equal_banks_keep_bank_order_and_a_full_low_window_moves_to_0x20000000() {
        // Four 128 MiB banks: two fill 0x08000000..0x17ffffff, two follow at 0x20000000.
        assert_eq!(placed(3, [0x5fff; 4]), (0x7f20_7f40, 0x7f80_7fa0, 0x1000_0000, 0x1000_0000));
        // Smaller banks go after larger ones, whatever their bank number.
        let (m0, m1, ..) = placed(3, [0x00ff, 0x03ff, 0, 0x0fff]);
        assert_eq!((m0 >> 16 & 0xff, m0 & 0xff, m1 & 0xff), (0x34, 0x30, 0x20));
    }

    #[test]
    fn a_bank_of_256_mib_or_more_goes_high_from_revision_5_in_16_mib_units() {
        assert_eq!(placed(5, [0x0fff, 0x03ff, 0x5fff, 0]), (0x2f40_2308, 0x7f20_0000, 0x0400_0000, 0x3000_0000));
        // The same sizes below revision 5 are 4 MiB units: nothing is "big", and the low window fills first.
        let (m0, ..) = placed(3, [0x0fff, 0x03ff, 0, 0]);
        assert_eq!((m0 >> 16 & 0xff, m0 & 0xff), (0x20, 0x30));
    }

    #[test]
    fn a_bank_with_size_code_0_or_1_is_small_and_larger_ones_are_not() {
        assert!([0x20ff, 0x21ff, 0x2080].iter().all(|h| small_bank(*h)));
        assert!([0x23ff, 0x27ff, 0x2fff, 0x3fff, 0x6780, 0x00ff, 0].iter().all(|h| !small_bank(*h)));
    }

    /// SIMMs present (bit i for word i of a 16-byte line), the bytes one sub-bank's address decode wraps at and the sub-banks fitted.
    #[derive(Clone, Copy)]
    struct Fitted {
        simms: u32,
        wrap: u32,
        subs: u32,
    }

    /// An MC and DRAM that answer like the page's banks: a word of an absent SIMM or sub-bank reads what the bus last carried.
    struct Sim {
        rev: u32,
        sysid: u8,
        config: u32,
        fitted: [Option<Fitted>; 4],
        regs: BTreeMap<u32, u32>,
        mem: BTreeMap<(u32, u32, u32), u32>,
        bus: u32,
        rpss: u32,
        dma: Vec<(u32, u32)>,
        dma_reads: u32,
        dma_failures: u32,
        mapped: u32,
        out_of_ram: u32,
        said: String,
        order: Vec<u32>,
    }

    impl Sim {
        fn new(rev: u32, fitted: [Option<Fitted>; 4]) -> Sim {
            Sim { rev, sysid: 0x26, config: 3 << 22, fitted, regs: BTreeMap::new(), mem: BTreeMap::new(), bus: 0, rpss: 0, dma: Vec::new(), dma_reads: 0,
                  dma_failures: 0, mapped: 0, out_of_ram: 0, said: String::new(), order: Vec::new() }
        }
        fn half(&self, i: u32) -> u32 {
            let w = *self.regs.get(&(if i < 2 { reg::MEMCFG0 } else { reg::MEMCFG1 })).unwrap_or(&0);
            if i % 2 == 0 { w >> 16 } else { w & 0xffff }
        }
        /// The (bank, sub-bank, index in sub-bank) a physical address decodes to, or None when no valid bank holds it.
        fn decode(&self, phys: u32) -> Option<(u32, u32, u32)> {
            let shift = geometry(self.rev).shift;
            (0..4).find_map(|i| {
                let h = self.half(i);
                let base = (h & 0xff) << shift;
                let win = ((h >> 8 & 0x1f) + 1) << shift;
                if h & 0x2000 == 0 || phys < base || phys - base >= win {
                    return None;
                }
                let rel = phys - base;
                let (sub, rel) = if h & 0x4000 != 0 && rel >= win / 2 { (1, rel - win / 2) } else { (0, rel) };
                let f = self.fitted[i as usize]?;
                Some((i, sub, rel % f.wrap)).filter(|_| sub < f.subs)
            })
        }
        fn read(&mut self, phys: u32) -> u32 {
            let v = match self.decode(phys) {
                Some((i, sub, idx)) if self.fitted[i as usize].unwrap().simms >> (idx >> 2 & 3) & 1 != 0 => {
                    *self.mem.get(&(i, sub, idx)).unwrap_or(&0xa5a5_a5a5)
                }
                _ => self.bus,
            };
            self.bus = v;
            v
        }
        fn write(&mut self, phys: u32, v: u32) {
            self.bus = v;
            if let Some((i, sub, idx)) = self.decode(phys) {
                if self.fitted[i as usize].unwrap().simms >> (idx >> 2 & 3) & 1 != 0 {
                    self.mem.insert((i, sub, idx), v);
                }
            }
        }
        fn window(&mut self, off: u32) -> u32 {
            assert!(off < self.mapped << 25, "window access {off:#x} past the {} mapped entries", self.mapped);
            HIGH_BASE + off
        }
    }

    impl Hw for Sim {
        fn sysid(&mut self) -> u8 {
            self.sysid
        }
        fn config(&mut self) -> u32 {
            self.config
        }
        fn mc_read(&mut self, off: u32) -> u32 {
            match off {
                reg::SYSID => self.rev,
                reg::RPSS_CTR => {
                    self.rpss += 100;
                    self.rpss
                }
                reg::DMA_RUN => {
                    self.dma_reads += 1;
                    if self.dma_failures != 0 && self.dma_reads == 1 {
                        0
                    } else if self.dma_reads == 1 {
                        0x40
                    } else {
                        0
                    }
                }
                _ => *self.regs.get(&off).unwrap_or(&0),
            }
        }
        fn mc_write(&mut self, off: u32, v: u32) {
            if off == reg::DMA_GIO_ADRS {
                self.dma.push((self.regs[&reg::DMA_MEMADR], self.regs[&reg::DMA_SIZE]));
                self.dma_reads = 0;
                if self.dma_failures != 0 && self.dma.len() == 1 {
                    // the first start fails once
                } else {
                    self.dma_failures = 0;
                }
            }
            self.order.push(off);
            self.regs.insert(off, v);
        }
        fn hpc3_load(&mut self) {}
        fn map_window(&mut self, entries: u32) {
            self.mapped = entries;
        }
        fn unmap_window(&mut self, _entries: u32) {
            self.mapped = 0;
        }
        fn win_read(&mut self, off: u32) -> u32 {
            let p = self.window(off);
            self.read(p)
        }
        fn win_write(&mut self, off: u32, v: u32) {
            let p = self.window(off);
            self.write(p, v)
        }
        fn low_read(&mut self, off: u32) -> u32 {
            if self.decode(LOW_BASE + off).is_none() {
                self.out_of_ram += 1;
            }
            self.read(LOW_BASE + off)
        }
        fn low_write(&mut self, off: u32, v: u32) {
            if self.decode(LOW_BASE + off).is_none() {
                self.out_of_ram += 1;
            }
            self.write(LOW_BASE + off, v)
        }
        fn tag_caches(&mut self) {}
        fn say(&mut self, text: &str) {
            self.said.push_str(text);
        }
        fn say_hex(&mut self, v: u32) {
            self.said.push_str(&std::format!("{v:#x}"));
        }
    }

    const MIB: u32 = 1 << 20;
    fn bank(mib_per_sub: u32, subs: u32) -> Option<Fitted> {
        Some(Fitted { simms: 0xf, wrap: mib_per_sub * MIB, subs })
    }

    #[test]
    fn one_16_mib_bank_is_sized_placed_and_cleared() {
        let mut s = Sim::new(3, [bank(16, 1), None, None, None]);
        assert_eq!(bring_up(&mut s), Outcome::Ready { rev: 3, low: 16 * MIB, high: 0 });
        assert_eq!((s.regs[&reg::MEMCFG0], s.regs[&reg::MEMCFG1]), (0x2320_0000, 0));
        assert_eq!(s.dma, [(0x0800_0000, dma_size(16 * MIB))]);
        assert_eq!(s.regs[&reg::CPUCTRL0], 0x3d44_2012, "no bank of 4 or 8 MiB: four-line refresh bursts");
        assert_eq!(s.out_of_ram, 0);
        assert_eq!(s.mapped, 0);
    }

    #[test]
    fn the_pages_example_of_16_and_32_mib_banks() {
        let mut s = Sim::new(3, [bank(16, 1), bank(16, 2), None, None]);
        assert_eq!(bring_up(&mut s), Outcome::Ready { rev: 3, low: 48 * MIB, high: 0 });
        assert_eq!((s.regs[&reg::MEMCFG0], s.regs[&reg::MEMCFG1]), (0x2328_6720, 0));
        assert_eq!(s.dma, [(0x0800_0000, 0x0600_8000)]);
        assert_eq!(s.regs[&reg::CPUCTRL0], 0x3d44_2012);
    }

    #[test]
    fn a_4_mib_bank_keeps_the_eight_line_burst() {
        let mut s = Sim::new(3, [None, bank(4, 1), None, None]);
        assert_eq!(bring_up(&mut s), Outcome::Ready { rev: 3, low: 4 * MIB, high: 0 });
        assert_eq!(s.regs[&reg::CPUCTRL0], 0x3d44_2014);
        assert_eq!(s.regs[&reg::MEMCFG0], 0x0000_2020);
    }

    #[test]
    fn four_128_mib_banks_put_two_in_each_window() {
        let mut s = Sim::new(3, [bank(64, 2), bank(64, 2), bank(64, 2), bank(64, 2)]);
        assert_eq!(bring_up(&mut s), Outcome::Ready { rev: 3, low: 256 * MIB, high: 256 * MIB });
        assert_eq!((s.regs[&reg::MEMCFG0], s.regs[&reg::MEMCFG1]), (0x7f20_7f40, 0x7f80_7fa0));
        assert_eq!(s.dma, [(0x0800_0000, dma_size(256 * MIB)), (0x2000_0000, dma_size(256 * MIB))]);
    }

    #[test]
    fn revision_5_sizes_in_16_mib_units_and_puts_a_256_mib_bank_in_the_high_window() {
        let mut s = Sim::new(5, [bank(256, 1), bank(64, 1), None, None]);
        assert_eq!(bring_up(&mut s), Outcome::Ready { rev: 5, low: 64 * MIB, high: 256 * MIB });
        assert_eq!((s.regs[&reg::MEMCFG0], s.regs[&reg::MEMCFG1]), (0x2f20_2308, 0));
        assert_eq!(s.dma, [(0x0800_0000, dma_size(64 * MIB)), (0x2000_0000, dma_size(256 * MIB))]);
    }

    #[test]
    fn revision_5_with_nothing_under_256_mib_needs_a_low_bank() {
        let mut s = Sim::new(5, [bank(256, 1), None, None, None]);
        assert_eq!(bring_up(&mut s), Outcome::NeedLowBank);
        assert!(s.said.contains("less than or equal to 128M"));
        assert!(s.dma.is_empty());
    }

    #[test]
    fn no_banks_is_refused_before_any_ram_is_used() {
        let mut s = Sim::new(3, [None, None, None, None]);
        assert_eq!(bring_up(&mut s), Outcome::NoMemory);
        assert!(s.said.contains("no usable memory"));
        assert_eq!((s.regs[&reg::MEMCFG0], s.regs[&reg::MEMCFG1]), (0, 0));
        assert!(s.dma.is_empty());
    }

    #[test]
    fn a_bank_with_one_simm_missing_is_reported_and_dropped() {
        let mut s = Sim::new(3, [Some(Fitted { simms: 0xb, wrap: 16 * MIB, subs: 1 }), None, None, None]);
        assert_eq!(bring_up(&mut s), Outcome::NoMemory);
        assert!(s.said.contains("lanes failed, bank 0x0 flags 0x2000"), "{}", s.said);
    }

    #[test]
    fn the_registers_are_written_in_the_pages_order_before_the_bank_probe() {
        let mut s = Sim::new(3, [bank(16, 1), None, None, None]);
        bring_up(&mut s);
        let head: Vec<u32> = s.order.iter().copied().filter(|o| *o != reg::MEMCFG0 && *o != reg::MEMCFG1).take(8).collect();
        assert_eq!(head, [reg::CPU_ERROR_STAT, reg::GIO_ERROR_STAT, reg::CPUCTRL0, reg::CPUCTRL1, reg::GIO64_ARB, reg::CPU_MEMACC, reg::GIO_MEMACC, reg::RPSS_DIVIDER]);
        assert_eq!(s.regs[&reg::CPUCTRL1], 0x16);
        assert_eq!(s.regs[&reg::GIO64_ARB], 0x401);
        assert_eq!((s.regs[&reg::CPU_MEMACC], s.regs[&reg::GIO_MEMACC], s.regs[&reg::RPSS_DIVIDER]), (0x1145_3433, 0x0003_4322, 0x104));
        assert!(s.rpss >= 100 * 6, "the 625-tick wait read the counter until it advanced");
    }

    #[test]
    fn an_indigo2_writes_the_arbitration_word_its_board_revision_selects() {
        // Bit 0 of the system ID is Full House; revision 0 is `0x6521`, every later one `0xc621` (row 10).
        for (sysid, want) in [(0x01, 0x6521), (0x03, 0xc621), (0x11, 0xc621), (0x1b, 0xc621), (0x26, 0x401), (0x20, 0x401)] {
            let mut s = Sim::new(3, [bank(16, 1), None, None, None]);
            s.sysid = sysid;
            bring_up(&mut s);
            assert_eq!(s.regs[&reg::GIO64_ARB], want, "system ID {sysid:#x}");
        }
    }

    #[test]
    fn the_main_routines_word_differs_from_the_reset_time_one_only_at_board_revision_1() {
        for sysid in 0..=0xffu8 {
            let same = sysid & 1 == 0 || sysid >> 1 & 0xf != 1;
            assert_eq!(gio64_arb(sysid) == gio64_arb_settled(sysid), same, "system ID {sysid:#x}");
        }
        assert_eq!((gio64_arb(0x03), gio64_arb_settled(0x03)), (0xc621, 0x6521));
    }

    #[test]
    fn a_dma_clear_that_does_not_start_runs_the_whole_probe_again() {
        let mut s = Sim::new(3, [bank(16, 1), None, None, None]);
        s.dma_failures = 1;
        assert_eq!(bring_up(&mut s), Outcome::Ready { rev: 3, low: 16 * MIB, high: 0 });
        assert!(s.said.contains("failed to start"));
        assert_eq!(s.dma.len(), 2);
    }
}
