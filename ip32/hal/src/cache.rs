//! Cache maintenance for the O2's two processors (design 3.6, 3.7). The kernel has no CACHE instructions, so all of it
//! is here. QEMU is cache coherent, so a missing flush passes every guest test; the tests below are the defence.
//!
//! R5000: the way of a primary index is address bit 14 and the secondary cache, when Config.SE is set, is direct-mapped,
//! write-through and cleared by page. R10000 family: the way is address bit 0, and the secondary cache is two-way, holds
//! both primaries and has its own index and hit operations. Sources: chips `devices/r5000/README.md`,
//! `devices/r10000_identity/registers.md`; Linux `sc-r5k.c` (page operation 0x17) and `c-r4k.c`.
use crate::cpu::is_r10000_family;
use crate::Backend;
use mips_cpu::{cacheop::*, hit_range, quiet, sweep, wired};

const KSEG0: u32 = 0x8000_0000;
/// The page-frame bits of a KSEG0 address: its 512 MiB window less the page offset.
const KSEG_PAGE_MASK: u32 = (1 << 29) - PAGE;

pub const PAGE: u32 = 4096;
/// Virtual window the page routines map the target page into (bits 14:12 carry its colour).
const TEMP_VA: u32 = 0xfffe_0000;
/// EntryLo: valid and dirty. The cache attribute comes from the kernel's policy.
const PTE_VALID_DIRTY: u32 = 6;
const COLOR_MASK: u32 = 0x7000;
/// R5000 secondary "Page Invalidate": 128 lines of 4 KiB (chips r5000 page). The code is the one Linux's `sc-r5k.c` uses
/// and shares its value with the R4000's secondary hit writeback-invalidate.
const R5000_PAGE_INVALIDATE_S: u8 = 0x17;
/// R5000 Config: SE (software enable), SC (set: no secondary cache) and the SS size code (chips r5000_cp0).
const R5K_SE: u32 = 1 << 12;
const R5K_SC_ABSENT: u32 = 1 << 17;
const R5K_SS_SHIFT: u32 = 20;
/// SS code 3: no secondary cache.
const R5K_SS_NONE: u32 = 3;
/// R10000 Config: SS size code and SB line bit (chips r10000_identity, from Linux).
const R10K_SS_SHIFT: u32 = 16;
const R10K_SB: u32 = 1 << 13;
/// The R10000 secondary and both primaries are two-way and the way is index bit 0.
const R10K_WAYS: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cpu {
    R5000,
    R10000,
}

/// Cache sizes as the kernel copied them from the loader block, plus the secondary cache the processor's Config reports.
/// `s_size` is zero when there is no secondary cache to maintain (absent, or on an R5000 with SE clear).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub cpu: Cpu,
    pub d_size: u32,
    pub d_line: u32,
    pub i_size: u32,
    pub i_line: u32,
    pub s_size: u32,
    pub s_line: u32,
    /// EntryLo cache-attribute bits (the kernel's aligned cache policy).
    pub pte_cache: u32,
}

impl Geometry {
    /// R5000: 32 KiB two-way primary caches with 32-byte lines, cached noncoherent (K0 = 3), no secondary cache in use.
    pub const R5000: Geometry =
        Geometry { cpu: Cpu::R5000, d_size: 32 * 1024, d_line: 32, i_size: 32 * 1024, i_line: 32, s_size: 0, s_line: 0, pte_cache: 3 << 3 };

    /// R10000 family: 32 KiB two-way primaries with 32-byte data and 64-byte instruction lines, and a secondary cache.
    /// K0 stays 3 as the PROM leaves it on every CPU; only IRIX writes 5 (chips `prom-r5000.md`, crime `r5000.md`), so the
    /// mapped pages the HAL flushes through take the same attribute.
    pub const fn r10000(s_size: u32, s_line: u32) -> Geometry {
        Geometry { cpu: Cpu::R10000, d_size: 32 * 1024, d_line: 32, i_size: 32 * 1024, i_line: 64, s_size, s_line, pte_cache: 3 << 3 }
    }

    /// What PRId and Config say. An R5000's secondary cache counts only while Config.SE is set; Config.SS code 3 is
    /// "none" (NEC VR5000 manual table 6-12, established).
    pub fn probe(prid: u32, config: u32) -> Geometry {
        if is_r10000_family(prid) {
            Geometry::r10000(512 * 1024 << ((config >> R10K_SS_SHIFT) & 7), if config & R10K_SB != 0 { 128 } else { 64 })
        } else if config & R5K_SC_ABSENT == 0 && config & R5K_SE != 0 && (config >> R5K_SS_SHIFT) & 3 != R5K_SS_NONE {
            let code = (config >> R5K_SS_SHIFT) & 3;
            Geometry { s_size: 512 * 1024 << code, s_line: 32, ..Geometry::R5000 }
        } else {
            Geometry::R5000
        }
    }

    /// Bytes a buffer must reach before sweeping beats operating on its lines: one operation per line of the buffer
    /// against one per line of the cache. On the R10000 the secondary cache sets the bar; its sweep is the costly one.
    fn sweep_threshold(&self) -> u32 {
        if self.cpu == Cpu::R10000 && self.s_size != 0 {
            self.s_size
        } else {
            self.d_size
        }
    }

    /// DMA buffers must start and end on a line of the outermost cache, or invalidating it would take a neighbour's data.
    pub fn dma_alignment(&self) -> u32 {
        self.d_line.max(self.s_line)
    }
}

/// An index operation on both ways of the R10000 index at `a`: the way is address bit 0.
fn index_op_both_ways<B: Backend>(b: &mut B, op: u8, a: u32) {
    for way in 0..R10K_WAYS {
        b.cache(op, a + way);
    }
}

fn sweep_both_ways<B: Backend>(b: &mut B, op: u8, start: u32, len: u32, line: u32) {
    let mut a = start;
    while a < start + len {
        index_op_both_ways(b, op, a);
        a += line;
    }
}

/// Index sweep of one primary cache of `size` bytes from `start` for `len` bytes. The R5000 covers both ways in one
/// pass over the whole size (the way is bit 14); the R10000 covers one way's worth and visits both ways of each index.
fn sweep_primary<B: Backend>(b: &mut B, g: &Geometry, op: u8, start: u32, len: u32, size: u32, line: u32) {
    match g.cpu {
        Cpu::R5000 => sweep(b, op, start, len, line),
        Cpu::R10000 => sweep_both_ways(b, op, start, len.min(size / R10K_WAYS), line),
    }
}

/// Invalidates every page of the R5000 secondary cache that `start..start+len` indexes. Writes were already written
/// through, so nothing is lost.
fn sweep_r5000_secondary<B: Backend>(b: &mut B, g: &Geometry, start: u32, len: u32) {
    let first = start & !(PAGE - 1);
    sweep(b, R5000_PAGE_INVALIDATE_S, first, (len + (start - first)).min(g.s_size), PAGE);
}

pub fn sweep_dcache<B: Backend>(b: &mut B, g: &Geometry) {
    quiet(b, |b| {
        sweep_primary(b, g, INDEX_WRITEBACK_INVALIDATE_D, KSEG0, g.d_size, g.d_size, g.d_line);
        if g.s_size != 0 {
            match g.cpu {
                Cpu::R5000 => sweep_r5000_secondary(b, g, KSEG0, g.s_size),
                Cpu::R10000 => sweep_both_ways(b, INDEX_WRITEBACK_INVALIDATE_S, KSEG0, g.s_size / R10K_WAYS, g.s_line),
            }
        }
    });
}

/// The R10000's unified secondary cache holds no stale code once the data cache is written back, so only the primary
/// instruction cache is swept.
pub fn sweep_icache<B: Backend>(b: &mut B, g: &Geometry) {
    quiet(b, |b| sweep_primary(b, g, INDEX_INVALIDATE_I, KSEG0, g.i_size, g.i_size, g.i_line));
}

/// An R10000 index sweep over the lines `start..start+len` falls on, in a cache whose way is `way` bytes: the start is
/// taken into the way and down to a line, so the way bit stays address bit 0, and the length grows by what that dropped.
fn sweep_range_both_ways<B: Backend>(b: &mut B, op: u8, start: u32, len: u32, way: u32, line: u32) {
    let lead = start & (line - 1);
    sweep_both_ways(b, op, KSEG0 | (start & (way - 1) & !(line - 1)), (len + lead).min(way), line);
}

pub fn sweep_dcache_range<B: Backend>(b: &mut B, g: &Geometry, start: u32, len: u32) {
    quiet(b, |b| match g.cpu {
        Cpu::R5000 => {
            sweep(b, INDEX_WRITEBACK_INVALIDATE_D, KSEG0 | (start & 0x7fff), len, g.d_line);
            if g.s_size != 0 {
                sweep_r5000_secondary(b, g, KSEG0 | (start & (g.s_size - 1)), len);
            }
        }
        Cpu::R10000 => {
            sweep_range_both_ways(b, INDEX_WRITEBACK_INVALIDATE_D, start, len, g.d_size / R10K_WAYS, g.d_line);
            if g.s_size != 0 {
                sweep_range_both_ways(b, INDEX_WRITEBACK_INVALIDATE_S, start, len, g.s_size / R10K_WAYS, g.s_line);
            }
        }
    });
}

pub fn sweep_icache_range<B: Backend>(b: &mut B, g: &Geometry, start: u32, len: u32) {
    quiet(b, |b| match g.cpu {
        Cpu::R5000 => sweep(b, INDEX_INVALIDATE_I, KSEG0 | (start & 0x7fff), len, g.i_line),
        Cpu::R10000 => sweep_range_both_ways(b, INDEX_INVALIDATE_I, start, len, g.i_size / R10K_WAYS, g.i_line),
    });
}

/// Maps frame `pfn` at a window address of the same colour as `color`, at the current Wired
/// index (a hit operation indexes by virtual address), and runs `f` on that address. Wired is raised
/// meanwhile: a refill on the kernel stack would otherwise evict the entry (observed on the R10000).
fn with_page<B: Backend, R>(b: &mut B, g: &Geometry, color: u32, pfn: u32, f: impl FnOnce(&mut B, u32) -> R) -> R {
    quiet(b, |b| {
        let lo = (pfn << 6) | PTE_VALID_DIRTY | g.pte_cache;
        let (lo0, lo1) = if color & 0x1000 != 0 { (0, lo) } else { (lo, 0) };
        let va = TEMP_VA | color;
        let asid = b.entry_hi() & 0xff;
        wired::with_temp_entry(b, |b, index| {
            b.tlb_write_indexed(index, ((va >> 13) << 13) | asid, lo0 as u64, lo1 as u64);
            f(b, va)
        })
    })
}

/// The R5000 secondary page holding frame `pfn`, by its KSEG0 address: Linux issues the page operation on KSEG0 and
/// whether the index is virtual or physical is unknown (chips r5000 page), so the address that is both is used. It is an
/// index operation, so only the bits below the cache size matter: a frame above 512 MiB keeps those bits.
fn invalidate_r5000_secondary_page<B: Backend>(b: &mut B, g: &Geometry, pfn: u32, len: u32) {
    if g.cpu == Cpu::R5000 && g.s_size != 0 && len != 0 {
        quiet(b, |b| b.cache(R5000_PAGE_INVALIDATE_S, KSEG0 | ((pfn << 12) & KSEG_PAGE_MASK)));
    }
}

/// Writes back and invalidates `len` bytes at the page's colour address `color`: on the R10000 through the secondary
/// cache when there is one (it covers the primary), else the primary; on an R5000 the primary, then the page of the
/// write-through secondary cache.
pub fn flush_dcache_page<B: Backend>(b: &mut B, g: &Geometry, color: u32, pfn: u32, len: u32) {
    with_page(b, g, color & 0x7fff, pfn, |b, va| match (g.cpu, g.s_size) {
        (Cpu::R10000, s) if s != 0 => hit_range(b, HIT_WRITEBACK_INVALIDATE_S, va, len, g.s_line),
        _ => hit_range(b, HIT_WRITEBACK_INVALIDATE_D, va, len, g.d_line),
    });
    invalidate_r5000_secondary_page(b, g, pfn, len);
}

pub fn purge_dcache_page<B: Backend>(b: &mut B, g: &Geometry, color: u32, pfn: u32, len: u32) {
    with_page(b, g, color & 0x7fff, pfn, |b, va| match (g.cpu, g.s_size) {
        (Cpu::R10000, s) if s != 0 => hit_range(b, HIT_INVALIDATE_S, va, len, g.s_line),
        _ => hit_range(b, HIT_INVALIDATE_D, va, len, g.d_line),
    });
    invalidate_r5000_secondary_page(b, g, pfn, len);
}

pub fn purge_icache_page<B: Backend>(b: &mut B, g: &Geometry, color: u32, pfn: u32, len: u32) {
    with_page(b, g, color & 0x7fff, pfn, |b, va| hit_range(b, HIT_INVALIDATE_I, va, len, g.i_line));
}

/// Writes back a KSEG0 range by its own address, the dump path's flush: a hit operation on KSEG0 needs no translation.
pub fn flush_kseg0<B: Backend>(b: &mut B, g: &Geometry, va: u32, len: u32) {
    quiet(b, |b| match (g.cpu, g.s_size) {
        (Cpu::R10000, s) if s != 0 => hit_range(b, HIT_WRITEBACK_INVALIDATE_S, va, len, g.s_line),
        _ => hit_range(b, HIT_WRITEBACK_INVALIDATE_D, va, len, g.d_line),
    });
    if g.cpu == Cpu::R5000 && g.s_size != 0 && len != 0 {
        let first = va & !(PAGE - 1);
        quiet(b, |b| sweep(b, R5000_PAGE_INVALIDATE_S, first, va + len - first, PAGE));
    }
}

/// A page moves to another colour: its stale lines are at the old colour.
pub fn change_color_page<B: Backend>(b: &mut B, g: &Geometry, new_color: u32, old_color: u32, pfn: u32) {
    if (new_color & COLOR_MASK) != (old_color & COLOR_MASK) {
        purge_icache_page(b, g, old_color, pfn, PAGE);
        flush_dcache_page(b, g, old_color, pfn, PAGE);
    }
}

/// Zeroes a page. The R5000 claims each line dirty-exclusive and writes it whole, so the page is not fetched; the R10000
/// has no Create Dirty Exclusive (0x0d is not in its CACHE table) and takes plain stores. `change_color` is the kernel's
/// KeChangeColorPage, called first when the colours differ.
pub fn zero_page<B: Backend>(b: &mut B, g: &Geometry, new_color: u32, old_color: u32, pfn: u32, change_color: impl FnOnce()) {
    if (new_color & COLOR_MASK) != (old_color & COLOR_MASK) {
        change_color();
    }
    with_page(b, g, new_color & COLOR_MASK, pfn, |b, va| match g.cpu {
        Cpu::R5000 => {
            let mut a = va;
            while a < va + PAGE {
                b.cache(CREATE_DIRTY_EXCLUSIVE_D, a);
                for w in 0..g.d_line / 4 {
                    b.ram_store32(a + 4 * w, 0);
                }
                a += g.d_line;
            }
        }
        Cpu::R10000 => {
            for off in (0..PAGE).step_by(4) {
                b.ram_store32(va + off, 0);
            }
        }
    });
}

/// What `HalFlushIoBuffers` needs of an MDL.
pub struct IoBuf<'a> {
    pub start_va: u32,
    pub byte_offset: u32,
    pub byte_count: u32,
    pub pages: &'a [u32],
    /// The transfer pages in code (the MDL's page-read flag): the instruction cache is stale too.
    pub code: bool,
}

/// Cache work at the start and end of a transfer. Writeback-invalidate serves both directions;
/// programmed I/O needs work only for code pages.
pub fn flush_io_buffers<B: Backend>(b: &mut B, g: &Geometry, buf: &IoBuf, read: bool, dma: bool) {
    let icache = read && buf.code;
    if !dma && !icache {
        return;
    }
    if buf.byte_count >= g.sweep_threshold() {
        sweep_dcache(b, g);
        if icache {
            sweep_icache(b, g);
        }
        return;
    }
    let mut left = buf.byte_count;
    let mut offset = buf.byte_offset;
    for (k, &pfn) in buf.pages.iter().enumerate() {
        if left == 0 {
            break;
        }
        let len = left.min(PAGE - offset);
        let color = (buf.start_va & !(PAGE - 1)).wrapping_add(k as u32 * PAGE) | offset;
        flush_dcache_page(b, g, color, pfn, len);
        if icache {
            purge_icache_page(b, g, color, pfn, len);
        }
        left -= len;
        offset = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use mips_cpu::STATUS_QUIET;
    use std::format;

    const G: Geometry = Geometry::R5000;

    fn ops(r: &Recorder) -> std::vec::Vec<(u8, u32)> {
        r.cache_ops()
    }

    #[test]
    fn dcache_sweep_covers_the_whole_cache_once_with_interrupts_off() {
        let mut r = Recorder::new();
        r.status = 0x1234_5601;
        sweep_dcache(&mut r, &G);
        let c = ops(&r);
        assert_eq!(c.len(), 1024);
        assert!(c.iter().all(|&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_D));
        assert_eq!(c[0].1, 0x8000_0000);
        assert_eq!(c[1].1, 0x8000_0020);
        assert_eq!(c[1023].1, 0x8000_7fe0);
        // both ways: bit 14 is set for the second half
        assert!(c.iter().any(|&(_, a)| a & 0x4000 != 0));
        assert_eq!(r.ops.first(), Some(&Op::SetStatus(STATUS_QUIET)));
        assert_eq!(r.ops.last(), Some(&Op::SetStatus(0x1234_5601)));
    }

    #[test]
    fn icache_sweep_uses_index_invalidate() {
        let mut r = Recorder::new();
        sweep_icache(&mut r, &G);
        let c = ops(&r);
        assert_eq!(c.len(), 1024);
        assert!(c.iter().all(|&(op, _)| op == INDEX_INVALIDATE_I));
    }

    #[test]
    fn range_sweeps_mask_the_address_into_kseg0() {
        let mut r = Recorder::new();
        sweep_dcache_range(&mut r, &G, 0x0012_3460, 0x80);
        assert_eq!(ops(&r), [0x8000_3460u32, 0x8000_3480, 0x8000_34a0, 0x8000_34c0]
            .map(|a| (INDEX_WRITEBACK_INVALIDATE_D, a)));
        let mut r = Recorder::new();
        sweep_icache_range(&mut r, &G, 0x1000, 0x40);
        assert_eq!(ops(&r), [(INDEX_INVALIDATE_I, 0x8000_1000), (INDEX_INVALIDATE_I, 0x8000_1020)]);
    }

    #[test]
    fn page_flush_maps_the_frame_at_the_wired_index_and_hits_every_line() {
        let mut r = Recorder::new();
        r.wired = 5;
        r.entry_hi = 0x1234_56ab;
        flush_dcache_page(&mut r, &G, 0x7000_2000, 0x1234, PAGE);
        let tlb: std::vec::Vec<_> = r.ops.iter().filter(|o| matches!(o, Op::TlbWrite { .. })).collect();
        // colour 0x2000: even page, so EntryLo0 maps it
        assert_eq!(tlb, [&Op::TlbWrite { index: 5, hi: 0xfffe_2000 | 0xab, mask: 0, lo0: (0x1234 << 6) | 6 | (3 << 3), lo1: 0 }]);
        let c = ops(&r);
        assert_eq!(c.len(), 128);
        assert!(c.iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_D));
        assert_eq!(c[0].1, 0xfffe_2000);
        assert_eq!(c[127].1, 0xfffe_2fe0);
    }

    #[test]
    fn the_window_entry_is_wired_while_it_is_used() {
        let mut r = Recorder::new();
        r.wired = 5;
        purge_dcache_page(&mut r, &G, 0x2000, 7, 32);
        let at = |want: &Op| r.ops.iter().position(|o| o == want).unwrap();
        assert!(at(&Op::SetWired(6)) < r.ops.iter().position(|o| matches!(o, Op::TlbWrite { .. })).unwrap());
        assert!(r.ops.iter().rposition(|o| matches!(o, Op::Cache { .. })).unwrap() < at(&Op::SetWired(5)));
    }

    #[test]
    fn odd_pages_use_entrylo1() {
        let mut r = Recorder::new();
        purge_dcache_page(&mut r, &G, 0x3000, 7, 64);
        assert!(r.ops.contains(&Op::TlbWrite { index: 5, hi: 0xfffe_2000, mask: 0, lo0: 0, lo1: (7 << 6) | 6 | (3 << 3) }));
        assert_eq!(ops(&r), [(HIT_INVALIDATE_D, 0xfffe_3000), (HIT_INVALIDATE_D, 0xfffe_3020)]);
    }

    #[test]
    fn partial_page_ranges_round_out_to_whole_lines() {
        let mut r = Recorder::new();
        purge_icache_page(&mut r, &G, 0x0000_0010, 9, 0x30);
        assert_eq!(ops(&r), [(HIT_INVALIDATE_I, 0xfffe_0000), (HIT_INVALIDATE_I, 0xfffe_0020)]);
    }

    #[test]
    fn change_color_acts_only_when_the_colour_changes() {
        let mut r = Recorder::new();
        change_color_page(&mut r, &G, 0x1000, 0x1000, 3);
        assert!(r.ops.is_empty());
        change_color_page(&mut r, &G, 0x2000, 0x1000, 3);
        let c = ops(&r);
        // the old colour holds the stale lines: instruction purge first, then the data flush
        assert_eq!(c.len(), 256);
        assert!(c[..128].iter().all(|&(op, a)| op == HIT_INVALIDATE_I && a >> 12 == 0xfffe1));
        assert!(c[128..].iter().all(|&(op, a)| op == HIT_WRITEBACK_INVALIDATE_D && a >> 12 == 0xfffe1));
    }

    #[test]
    fn zero_page_claims_each_line_then_writes_all_eight_words() {
        let mut r = Recorder::new();
        let mut called = false;
        zero_page(&mut r, &G, 0x1000, 0x1000, 11, || called = true);
        assert!(!called);
        let c = ops(&r);
        assert_eq!(c.len(), 128);
        assert!(c.iter().all(|&(op, _)| op == CREATE_DIRTY_EXCLUSIVE_D));
        let stores = r.ops.iter().filter(|o| matches!(o, Op::RamStore32 { v: 0, .. })).count();
        assert_eq!(stores, 1024);
        // a line is claimed before its first word is written
        let first_cache = r.ops.iter().position(|o| matches!(o, Op::Cache { .. })).unwrap();
        let first_store = r.ops.iter().position(|o| matches!(o, Op::RamStore32 { .. })).unwrap();
        assert!(first_cache < first_store);
    }

    #[test]
    fn zero_page_asks_the_kernel_first_when_the_colour_changes() {
        let mut r = Recorder::new();
        let mut called = false;
        zero_page(&mut r, &G, 0x2000, 0x1000, 11, || called = true);
        assert!(called);
    }

    #[test]
    fn dma_write_to_device_writes_back_each_page_run() {
        let mut r = Recorder::new();
        let pages = [0x100, 0x205];
        let buf = IoBuf { start_va: 0x0040_0000, byte_offset: 0xf00, byte_count: 0x300, pages: &pages, code: false };
        flush_io_buffers(&mut r, &G, &buf, false, true);
        let c = ops(&r);
        // 0x100 bytes at the end of the first page, then 0x200 at the start of the next
        assert_eq!(c.len(), 8 + 16);
        assert!(c.iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_D));
        assert_eq!(c[0].1, 0xfffe_0f00);
        assert_eq!(c[8].1, 0xfffe_1000);
    }

    #[test]
    fn dma_read_from_device_also_writes_back_before_and_after() {
        let mut r = Recorder::new();
        let pages = [0x100];
        let buf = IoBuf { start_va: 0x0040_0000, byte_offset: 0, byte_count: 0x1000, pages: &pages, code: false };
        flush_io_buffers(&mut r, &G, &buf, true, true);
        assert!(ops(&r).iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_D));
        assert_eq!(ops(&r).len(), 128);
    }

    #[test]
    fn code_pages_purge_the_instruction_cache_too() {
        let mut r = Recorder::new();
        let pages = [0x100];
        let buf = IoBuf { start_va: 0x0040_0000, byte_offset: 0, byte_count: 0x40, pages: &pages, code: true };
        flush_io_buffers(&mut r, &G, &buf, true, true);
        let c = ops(&r);
        assert_eq!(c.iter().filter(|&&(op, _)| op == HIT_INVALIDATE_I).count(), 2);
        assert_eq!(c.iter().filter(|&&(op, _)| op == HIT_WRITEBACK_INVALIDATE_D).count(), 2);
    }

    #[test]
    fn programmed_io_needs_no_cache_work_except_for_code() {
        let mut r = Recorder::new();
        let pages = [0x100];
        let buf = IoBuf { start_va: 0x0040_0000, byte_offset: 0, byte_count: 0x40, pages: &pages, code: false };
        flush_io_buffers(&mut r, &G, &buf, true, false);
        flush_io_buffers(&mut r, &G, &buf, false, false);
        assert!(r.ops.is_empty());
        let code = IoBuf { code: true, ..buf };
        flush_io_buffers(&mut r, &G, &code, true, false);
        assert!(!ops(&r).is_empty());
    }

    #[test]
    fn a_buffer_larger_than_the_cache_sweeps_the_whole_cache() {
        let mut r = Recorder::new();
        let pages = [0u32; 9];
        let buf = IoBuf { start_va: 0, byte_offset: 0, byte_count: 0x8000, pages: &pages, code: true };
        flush_io_buffers(&mut r, &G, &buf, true, true);
        let c = ops(&r);
        assert_eq!(c.iter().filter(|&&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_D).count(), 1024);
        assert_eq!(c.iter().filter(|&&(op, _)| op == INDEX_INVALIDATE_I).count(), 1024);
        assert!(!r.ops.iter().any(|o| matches!(o, Op::TlbWrite { .. })));
    }

    // ---- R5000 secondary cache ----

    /// Config of an R5000SC with the secondary cache enabled: SC clear, SE set, SS code 1 (1 MiB).
    const R5K_SC_ON: u32 = (1 << 12) | (1 << 20);
    const GS: Geometry = Geometry { s_size: 1 << 20, s_line: 32, ..Geometry::R5000 };

    #[test]
    fn an_r5000_secondary_cache_counts_only_when_present_and_enabled() {
        assert_eq!(Geometry::probe(0x2321, R5K_SC_ON), GS);
        // SE clear: nothing to maintain
        assert_eq!(Geometry::probe(0x2321, R5K_SC_ON & !(1 << 12)), Geometry::R5000);
        // SC set means absent, whatever SE says
        assert_eq!(Geometry::probe(0x2321, R5K_SC_ON | (1 << 17)), Geometry::R5000);
        // size codes 0 and 2 are 512 KiB and 2 MiB; code 3 is no secondary cache, even with SC clear and SE set
        assert_eq!(Geometry::probe(0x2321, 1 << 12).s_size, 512 << 10);
        assert_eq!(Geometry::probe(0x2321, 1 << 12 | 2 << 20).s_size, 2 << 20);
        assert_eq!(Geometry::probe(0x2321, 1 << 12 | 3 << 20), Geometry::R5000);
    }

    #[test]
    fn the_r5000_without_a_secondary_cache_issues_no_secondary_operation() {
        let mut r = Recorder::new();
        sweep_dcache(&mut r, &G);
        flush_dcache_page(&mut r, &G, 0x2000, 7, PAGE);
        purge_dcache_page(&mut r, &G, 0x2000, 7, PAGE);
        sweep_dcache_range(&mut r, &G, 0, 0x1000);
        assert!(ops(&r).iter().all(|&(op, _)| op != 0x17 && op != 0x03 && op != 0x13));
    }

    #[test]
    fn an_r5000_dcache_sweep_then_invalidates_every_page_of_the_secondary_cache() {
        let mut r = Recorder::new();
        sweep_dcache(&mut r, &GS);
        let c = ops(&r);
        let d: std::vec::Vec<_> = c.iter().filter(|&&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_D).collect();
        let s: std::vec::Vec<_> = c.iter().filter(|&&(op, _)| op == 0x17).collect();
        assert_eq!(d.len(), 1024);
        assert_eq!(s.len(), 256, "1 MiB in 4 KiB pages");
        assert_eq!(*s[0], (0x17, 0x8000_0000));
        assert_eq!(*s[255], (0x17, 0x800f_f000));
        // the primary is written back before the secondary is invalidated
        assert_eq!(c[1023].0, INDEX_WRITEBACK_INVALIDATE_D);
        assert_eq!(c[1024].0, 0x17);
    }

    #[test]
    fn an_r5000_page_flush_invalidates_the_secondary_page_by_its_kseg0_address_after_the_primary() {
        let mut r = Recorder::new();
        flush_dcache_page(&mut r, &GS, 0x7000_2000, 0x1234, PAGE);
        let c = ops(&r);
        assert_eq!(c.len(), 128 + 1);
        assert!(c[..128].iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_D));
        assert_eq!(c[128], (0x17, 0x8000_0000 | 0x1234 << 12));
        let mut r = Recorder::new();
        purge_dcache_page(&mut r, &GS, 0x1000, 9, 0x40);
        assert_eq!(ops(&r), [(HIT_INVALIDATE_D, 0xfffe_1000), (HIT_INVALIDATE_D, 0xfffe_1020), (0x17, 0x8000_9000)]);
    }

    #[test]
    fn a_frame_in_the_full_window_gets_the_page_operation_at_its_own_index() {
        // RAM above 256 MiB sits at 0x4000_0000 + offset; the secondary cache index is the low bits, which the address keeps
        let mut r = Recorder::new();
        flush_dcache_page(&mut r, &GS, 0x2000, 0x5_0123, PAGE);
        let (op, addr) = *ops(&r).last().unwrap();
        assert_eq!(op, 0x17);
        assert_eq!(addr & 0xe000_0000, KSEG0);
        assert_eq!(addr & (GS.s_size - 1), 0x5012_3000 & (GS.s_size - 1));
    }

    #[test]
    fn the_instruction_purge_never_touches_the_secondary_cache() {
        let mut r = Recorder::new();
        purge_icache_page(&mut r, &GS, 0, 9, PAGE);
        assert!(ops(&r).iter().all(|&(op, _)| op == HIT_INVALIDATE_I));
    }

    #[test]
    fn an_r5000_range_sweep_covers_the_secondary_pages_of_the_range() {
        let mut r = Recorder::new();
        sweep_dcache_range(&mut r, &GS, 0x0012_3460, 0x1000);
        let s: std::vec::Vec<_> = ops(&r).into_iter().filter(|&(op, _)| op == 0x17).collect();
        // 0x123460 indexes 1 MiB at 0x23460: pages 0x23000 and 0x24000 hold the 0x1000 bytes
        assert_eq!(s, [(0x17, 0x8002_3000), (0x17, 0x8002_4000)]);
    }

    #[test]
    fn a_dump_flush_of_an_r5000_with_a_secondary_cache_invalidates_its_pages() {
        let mut r = Recorder::new();
        flush_kseg0(&mut r, &GS, 0x80a3_bff0, 0x20);
        let s: std::vec::Vec<_> = ops(&r).into_iter().filter(|&(op, _)| op == 0x17).collect();
        assert_eq!(s, [(0x17, 0x80a3_b000), (0x17, 0x80a3_c000)]);
    }

    // ---- R10000 and R12000 ----

    const R10K_SC_1M_128: u32 = (1 << 16) | (1 << 13);
    const G10: Geometry = Geometry::r10000(1 << 20, 128);

    #[test]
    fn the_r10000_maps_pages_with_the_k0_attribute_the_prom_leaves() {
        // K0 = 3, cacheable noncoherent, on both modules; EntryLo carries it in bits 5:3
        assert_eq!(Geometry::r10000(1 << 20, 64).pte_cache, 3 << 3);
        assert_eq!(Geometry::r10000(1 << 20, 64).pte_cache, Geometry::R5000.pte_cache);
    }

    #[test]
    fn the_r10000_secondary_size_and_line_come_from_config() {
        assert_eq!(Geometry::probe(0x0926, R10K_SC_1M_128), G10);
        assert_eq!(Geometry::probe(0x0e11, 0), Geometry::r10000(512 << 10, 64));
        assert_eq!(Geometry::probe(0x0e11, 2 << 16).s_size, 2 << 20);
        // a non-R10000 PRId never takes the R10000 path
        assert_eq!(Geometry::probe(0x2321, R10K_SC_1M_128).cpu, Cpu::R5000);
    }

    #[test]
    fn the_r10000_instruction_line_is_64_bytes() {
        assert_eq!(G10.i_line, 64);
        assert_eq!(Geometry::R5000.i_line, 32);
    }

    #[test]
    fn the_r10000_dcache_sweep_visits_both_ways_of_each_index_then_the_secondary_cache() {
        let mut r = Recorder::new();
        r.status = 0x1234_5601;
        sweep_dcache(&mut r, &G10);
        let c = ops(&r);
        let d: std::vec::Vec<_> = c.iter().filter(|&&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_D).collect();
        let s: std::vec::Vec<_> = c.iter().filter(|&&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_S).collect();
        assert_eq!(d.len(), 1024, "32 KiB of 32-byte lines, two ways");
        assert_eq!(&d[..3], [&(0x01, 0x8000_0000), &(0x01, 0x8000_0001), &(0x01, 0x8000_0020)]);
        assert_eq!(d[1022], &(0x01, 0x8000_3fe0), "one way spans 16 KiB");
        assert_eq!(s.len(), 8192, "512 KiB of 128-byte lines per way, two ways");
        assert_eq!(&s[..3], [&(0x03, 0x8000_0000), &(0x03, 0x8000_0001), &(0x03, 0x8000_0080)]);
        assert_eq!(s[8190], &(0x03, 0x8007_ff80));
        assert!(c.iter().all(|&(op, _)| op != CREATE_DIRTY_EXCLUSIVE_D));
        assert_eq!(r.ops.first(), Some(&Op::SetStatus(STATUS_QUIET)));
        assert_eq!(r.ops.last(), Some(&Op::SetStatus(0x1234_5601)));
    }

    #[test]
    fn the_r10000_icache_sweep_steps_by_the_64_byte_line_on_both_ways() {
        let mut r = Recorder::new();
        sweep_icache(&mut r, &G10);
        let c = ops(&r);
        assert_eq!(c.len(), 512);
        assert!(c.iter().all(|&(op, _)| op == INDEX_INVALIDATE_I));
        assert_eq!(&c[..3], [(0, 0x8000_0000), (0, 0x8000_0001), (0, 0x8000_0040)]);
    }

    #[test]
    fn the_r10000_range_sweep_aligns_to_the_line_and_keeps_the_way_bit() {
        let mut r = Recorder::new();
        // an unaligned start: the range still ends on the line that holds its last byte
        sweep_dcache_range(&mut r, &Geometry::r10000(0, 0), 0x0012_3467, 0x40);
        assert_eq!(ops(&r), [0x8000_3460u32, 0x8000_3461, 0x8000_3480, 0x8000_3481, 0x8000_34a0, 0x8000_34a1].map(|a| (0x01, a)));
        let mut r = Recorder::new();
        sweep_dcache_range(&mut r, &G10, 0x0012_3480, 0x80);
        let s: std::vec::Vec<_> = ops(&r).into_iter().filter(|&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_S).collect();
        // the secondary way is 512 KiB: 0x123480 indexes 0x23480
        assert_eq!(s, [(0x03, 0x8002_3480), (0x03, 0x8002_3481)]);
    }

    #[test]
    fn a_range_longer_than_a_way_is_cut_to_one_pass() {
        let mut r = Recorder::new();
        sweep_dcache_range(&mut r, &Geometry::r10000(0, 0), 0, 0x10_0000);
        assert_eq!(ops(&r).len(), 2 * (16 << 10) / 32);
    }

    #[test]
    fn r10000_page_operations_go_through_the_secondary_cache() {
        let mut r = Recorder::new();
        flush_dcache_page(&mut r, &G10, 0x2000, 7, PAGE);
        let c = ops(&r);
        assert_eq!(c.len(), 32, "4 KiB of 128-byte lines");
        assert!(c.iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_S));
        assert_eq!((c[0].1, c[31].1), (0xfffe_2000, 0xfffe_2f80));
        let mut r = Recorder::new();
        purge_dcache_page(&mut r, &G10, 0x2000, 7, 0x80);
        assert_eq!(ops(&r), [(HIT_INVALIDATE_S, 0xfffe_2000)]);
        // no R5000 page operation on the R10000
        assert!(ops(&r).iter().all(|&(op, _)| op != 0x17));
    }

    #[test]
    fn the_r10000_zeroes_a_page_with_plain_stores_and_no_create_dirty_exclusive() {
        let mut r = Recorder::new();
        zero_page(&mut r, &G10, 0x1000, 0x1000, 11, || {});
        assert!(ops(&r).is_empty());
        let stores: std::vec::Vec<_> = r.ops.iter().filter_map(|o| match o { Op::RamStore32 { addr, v: 0 } => Some(*addr), _ => None }).collect();
        assert_eq!(stores.len(), 1024);
        assert_eq!((stores[0], stores[1023]), (0xfffe_1000, 0xfffe_1ffc));
    }

    #[test]
    fn the_r10000_dump_flush_writes_back_through_the_secondary_cache() {
        let mut r = Recorder::new();
        flush_kseg0(&mut r, &G10, 0x80a3_b010, 0x90);
        assert_eq!(ops(&r), [0x80a3_b000u32, 0x80a3_b080].map(|a| (HIT_WRITEBACK_INVALIDATE_S, a)));
    }

    #[test]
    fn the_r10000_sweeps_a_buffer_only_once_it_exceeds_the_secondary_cache() {
        let pages = [0u32; 9];
        // 32 KiB would sweep an R5000; with a 1 MiB secondary cache the line operations are far cheaper
        let buf = IoBuf { start_va: 0, byte_offset: 0, byte_count: 0x8000, pages: &pages, code: false };
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &G10, &buf, true, true);
        assert!(ops(&r).iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_S));
        let big = IoBuf { byte_count: 1 << 20, ..buf };
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &G10, &big, true, true);
        assert!(ops(&r).iter().all(|&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_D || op == INDEX_WRITEBACK_INVALIDATE_S));
    }

    #[test]
    fn every_cache_op_the_hal_issues_has_a_hardware_backend_arm() {
        let mmio = include_str!("../../o2hw/src/mmio.rs");
        let asm = include_str!("../../o2hw/src/asm.rs");
        let pages = [0u32; 9];
        let buf = IoBuf { start_va: 0, byte_offset: 0, byte_count: 1 << 20, pages: &pages, code: true };
        let mut used = std::collections::BTreeSet::new();
        for g in [Geometry::R5000, GS, G10] {
            let mut r = Recorder::new();
            sweep_dcache(&mut r, &g);
            sweep_icache(&mut r, &g);
            sweep_dcache_range(&mut r, &g, 0x1000, 0x2000);
            sweep_icache_range(&mut r, &g, 0x1000, 0x2000);
            flush_dcache_page(&mut r, &g, 0x2000, 7, PAGE);
            purge_dcache_page(&mut r, &g, 0x2000, 7, PAGE);
            purge_icache_page(&mut r, &g, 0x2000, 7, PAGE);
            flush_kseg0(&mut r, &g, 0x8000_1000, 0x2000);
            zero_page(&mut r, &g, 0x1000, 0x2000, 7, || {});
            flush_io_buffers(&mut r, &g, &buf, true, true);
            used.extend(ops(&r).into_iter().map(|(op, _)| op));
        }
        assert!(used.contains(&INDEX_WRITEBACK_INVALIDATE_S) && used.contains(&HIT_WRITEBACK_INVALIDATE_S));
        for op in used {
            assert!(mmio.contains(&format!("=> o2hw_cache_{op:02x}(addr)")), "mmio.rs has no arm for CACHE op {op:#04x}");
            assert!(asm.contains(&format!("cache_op!(\"o2hw_cache_{op:02x}\", \"{op:#04x}\")")), "asm.rs has no wrapper for {op:#04x}");
        }
    }

    #[test]
    fn dma_alignment_is_the_outermost_line() {
        assert_eq!(Geometry::R5000.dma_alignment(), 32);
        assert_eq!(GS.dma_alignment(), 32);
        assert_eq!(G10.dma_alignment(), 128);
        assert_eq!(Geometry::r10000(1 << 20, 64).dma_alignment(), 64);
    }
}
