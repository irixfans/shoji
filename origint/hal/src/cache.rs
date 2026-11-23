//! R10000 cache maintenance (design 4.6; NEC's HAL is the structure, see halr98b-reading). The
//! kernel has no CACHE instructions, so all of it is here. QEMU models no caches, so the tests
//! below, against a recording backend, are the only check before hardware.
use ip27hw::backend::{cacheop::*, STATUS_QUIET};
use ip27hw::Backend;

pub const PAGE: u32 = 4096;
pub const KSEG0: u32 = 0x8000_0000;
/// Both ways of an index are visited unconditionally: the way is address bit 0 on the primary
/// and secondary caches (R10000 manual p.189). NEC tests PRId implementation 9 and misses
/// the R12000 (0x0e).
const WAYS: u32 = 2;
/// NEC's HAL pads each index operation with five nops and gives no reason (**unknown**).
pub const INDEX_OP_NOPS: u32 = 5;
/// Virtual window the page routines map the target page into (bits 14:12 carry its colour).
const TEMP_VA: u32 = 0xfffe_0000;
/// EntryLo: valid and dirty. The cache attribute comes from the kernel's policy.
const PTE_VALID_DIRTY: u64 = 6;
const COLOR_MASK: u32 = 0x7000;

/// Cache sizes as the kernel copied them from the loader block. A secondary size of zero
/// (the firmware reports a `SecondaryDcache` node only when there is one) skips the level. The
/// unified secondary cache has no separate instruction side, so there is no `s_i` pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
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
    /// R10000: 32 KiB two-way primaries, lines of 32 (D) and 64 (I) bytes, a 128-byte-line
    /// secondary of `s_size`, cached coherent (K0 = 5).
    pub const fn r10000(s_size: u32) -> Geometry {
        Geometry { d_size: 32 << 10, d_line: 32, i_size: 32 << 10, i_line: 64, s_size, s_line: if s_size == 0 { 0 } else { 128 }, pte_cache: 5 << 3 }
    }
}

/// Runs `f` with interrupts off and Status as the cache loops need it.
fn quiet<B: Backend, R>(b: &mut B, f: impl FnOnce(&mut B) -> R) -> R {
    let saved = b.status();
    b.set_status(STATUS_QUIET);
    let r = f(b);
    b.set_status(saved);
    r
}

/// An index operation at `a` on every way, each followed by the padding.
fn index_op<B: Backend>(b: &mut B, op: u8, a: u32) {
    for way in 0..WAYS {
        b.cache(op, a + way);
        b.nops(INDEX_OP_NOPS);
    }
}

/// Index operations over `len` bytes of one way, in `line` steps.
fn sweep<B: Backend>(b: &mut B, op: u8, start: u32, len: u32, line: u32) {
    let mut a = start;
    while a < start + len {
        index_op(b, op, a);
        a += line;
    }
}

/// One way of the primary data cache, then, if there is one, of the secondary.
pub fn sweep_dcache<B: Backend>(b: &mut B, g: &Geometry) {
    quiet(b, |b| {
        sweep(b, INDEX_WRITEBACK_INVALIDATE_D, KSEG0, g.d_size / WAYS, g.d_line);
        if g.s_size != 0 {
            sweep(b, INDEX_WRITEBACK_INVALIDATE_S, KSEG0, g.s_size / WAYS, g.s_line);
        }
    });
}

/// The unified secondary cache holds no stale code once the data cache is written back, so only
/// the primary instruction cache is swept.
pub fn sweep_icache<B: Backend>(b: &mut B, g: &Geometry) {
    quiet(b, |b| sweep(b, INDEX_INVALIDATE_I, KSEG0, g.i_size / WAYS, g.i_line));
}

pub fn sweep_dcache_range<B: Backend>(b: &mut B, g: &Geometry, start: u32, len: u32) {
    let start = KSEG0 | (start & (g.d_size / WAYS - 1));
    quiet(b, |b| sweep(b, INDEX_WRITEBACK_INVALIDATE_D, start, len, g.d_line));
}

pub fn sweep_icache_range<B: Backend>(b: &mut B, g: &Geometry, start: u32, len: u32) {
    let start = KSEG0 | (start & (g.i_size / WAYS - 1));
    quiet(b, |b| sweep(b, INDEX_INVALIDATE_I, start, len, g.i_line));
}

/// Maps frame `pfn` at a window address of the same colour as `color`, at the current Wired
/// index (a hit operation indexes by virtual address), and runs `f` on that address. Wired is raised
/// past that index meanwhile: it is the first `tlbwr` can pick, and a refill inside `f` would evict it.
fn with_page<B: Backend, R>(b: &mut B, g: &Geometry, color: u32, pfn: u32, f: impl FnOnce(&mut B, u32) -> R) -> R {
    quiet(b, |b| {
        let lo = ((pfn as u64) << 6) | PTE_VALID_DIRTY | g.pte_cache as u64;
        let (lo0, lo1) = if color & 0x1000 != 0 { (0, lo) } else { (lo, 0) };
        let va = TEMP_VA | color;
        let asid = b.entry_hi() & 0xff;
        let index = b.wired();
        b.set_wired(index + 1);
        b.tlb_write_indexed(index, ((va >> 13) << 13) | asid, lo0, lo1);
        let r = f(b, va);
        b.set_wired(index);
        r
    })
}

fn hit_range<B: Backend>(b: &mut B, op: u8, va: u32, len: u32, line: u32) {
    let mut a = va & !(line - 1);
    let end = (va + len + line - 1) & !(line - 1);
    while a < end {
        b.cache(op, a);
        a += line;
    }
}

/// Writes back and invalidates `len` bytes at the page's colour address `color`: through the
/// secondary cache when there is one (it covers the primary), else the primary.
pub fn flush_dcache_page<B: Backend>(b: &mut B, g: &Geometry, color: u32, pfn: u32, len: u32) {
    with_page(b, g, color & 0x7fff, pfn, |b, va| {
        if g.s_size != 0 {
            hit_range(b, HIT_WRITEBACK_INVALIDATE_S, va, len, g.s_line)
        } else {
            hit_range(b, HIT_WRITEBACK_INVALIDATE_D, va, len, g.d_line)
        }
    });
}

pub fn purge_dcache_page<B: Backend>(b: &mut B, g: &Geometry, color: u32, pfn: u32, len: u32) {
    with_page(b, g, color & 0x7fff, pfn, |b, va| {
        if g.s_size != 0 {
            hit_range(b, HIT_INVALIDATE_S, va, len, g.s_line)
        } else {
            hit_range(b, HIT_INVALIDATE_D, va, len, g.d_line)
        }
    });
}

pub fn purge_icache_page<B: Backend>(b: &mut B, g: &Geometry, color: u32, pfn: u32, len: u32) {
    with_page(b, g, color & 0x7fff, pfn, |b, va| hit_range(b, HIT_INVALIDATE_I, va, len, g.i_line));
}

/// A page moves to another colour: its stale lines are at the old colour.
pub fn change_color_page<B: Backend>(b: &mut B, g: &Geometry, new_color: u32, old_color: u32, pfn: u32) {
    if (new_color & COLOR_MASK) != (old_color & COLOR_MASK) {
        purge_icache_page(b, g, old_color, pfn, PAGE);
        flush_dcache_page(b, g, old_color, pfn, PAGE);
    }
}

/// Zeroes a page with plain 64-bit stores: the R10000 has no Create Dirty Exclusive. `change_color`
/// is the kernel's KeChangeColorPage, called first when the colours differ.
pub fn zero_page<B: Backend>(b: &mut B, g: &Geometry, new_color: u32, old_color: u32, pfn: u32, change_color: impl FnOnce()) {
    if (new_color & COLOR_MASK) != (old_color & COLOR_MASK) {
        change_color();
    }
    with_page(b, g, new_color & COLOR_MASK, pfn, |b, va| {
        for off in (0..PAGE).step_by(8) {
            b.ram_store64(va + off, 0);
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

/// The Origin is cache coherent (software expectation), so a DMA transfer needs no cache work and
/// the kernel is told so with `KeSetDmaIoCoherency(DMA_COHERENCY)`; only programmed I/O into
/// code pages is flushed. Bit meanings of 7 are **inferred**: DMA read invalidates the D-cache,
/// DMA read invalidates the I-cache, DMA write snoops the D-cache.
pub const DMA_COHERENCY: u32 = 7;

pub fn flush_io_buffers<B: Backend>(b: &mut B, g: &Geometry, buf: &IoBuf, read: bool, dma: bool) {
    if dma || !(read && buf.code) {
        return;
    }
    if buf.byte_count >= g.d_size {
        sweep_dcache(b, g);
        sweep_icache(b, g);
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
        purge_icache_page(b, g, color, pfn, len);
        left -= len;
        offset = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;
    use ip27hw::rec::{Op, Recorder};

    const G: Geometry = Geometry::r10000(0);
    const G2: Geometry = Geometry::r10000(1 << 20);

    #[test]
    fn dcache_sweep_visits_every_set_of_both_ways_once_with_interrupts_off() {
        let mut r = Recorder::new();
        r.status = 0x1234_5601;
        sweep_dcache(&mut r, &G);
        let c = r.cache_ops();
        assert_eq!(c.len(), 1024, "32 KiB of 32-byte lines");
        assert!(c.iter().all(|&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_D));
        assert_eq!(&c[..4], &[(0x01, 0x8000_0000), (0x01, 0x8000_0001), (0x01, 0x8000_0020), (0x01, 0x8000_0021)]);
        assert_eq!(c[1022], (0x01, 0x8000_3fe0), "one way spans 16 KiB");
        // exactly one op per (set, way)
        let mut seen = std::collections::BTreeSet::new();
        assert!(c.iter().all(|&(_, a)| seen.insert(a)));
        assert_eq!(c.iter().filter(|&&(_, a)| a & 1 == 1).count(), 512);
        assert_eq!(r.ops.first(), Some(&Op::SetStatus(STATUS_QUIET)));
        assert_eq!(r.ops.last(), Some(&Op::SetStatus(0x1234_5601)));
    }

    #[test]
    fn every_index_operation_is_padded() {
        let mut r = Recorder::new();
        sweep_icache(&mut r, &G);
        for (i, op) in r.ops.iter().enumerate() {
            if matches!(op, Op::Cache { .. }) {
                assert_eq!(r.ops[i + 1], Op::Nops(INDEX_OP_NOPS));
            }
        }
    }

    #[test]
    fn a_secondary_cache_adds_its_own_sweep_over_both_ways() {
        let mut r = Recorder::new();
        sweep_dcache(&mut r, &G2);
        let c = r.cache_ops();
        let s: Vec<_> = c.iter().filter(|&&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_S).collect();
        assert_eq!(s.len(), (1 << 20) / 128, "1 MiB of 128-byte lines");
        assert_eq!(*s[0], (0x03, 0x8000_0000));
        assert_eq!(*s[1], (0x03, 0x8000_0001));
        assert_eq!(*s[2], (0x03, 0x8000_0080));
        assert_eq!(*s[s.len() - 1], (0x03, 0x8000_0000 + (1 << 19) - 128 + 1));
    }

    #[test]
    fn the_instruction_sweep_never_issues_a_secondary_instruction_operation() {
        let mut r = Recorder::new();
        sweep_icache(&mut r, &G2);
        sweep_dcache(&mut r, &G2);
        flush_dcache_page(&mut r, &G2, 0, 7, PAGE);
        purge_icache_page(&mut r, &G2, 0, 7, PAGE);
        assert!(r.cache_ops().iter().all(|&(op, _)| op != 0x02 && op != 0x12));
        let i: Vec<_> = r.cache_ops().into_iter().filter(|&(op, _)| op == INDEX_INVALIDATE_I).collect();
        assert_eq!(i.len(), 512, "16 KiB per way in 64-byte lines, both ways");
    }

    #[test]
    fn a_range_sweep_covers_the_range_in_both_ways() {
        let mut r = Recorder::new();
        sweep_dcache_range(&mut r, &G, 0x1_2040, 96);
        let c = r.cache_ops();
        assert_eq!(c, [(0x01, 0x8000_2040), (0x01, 0x8000_2041), (0x01, 0x8000_2060), (0x01, 0x8000_2061), (0x01, 0x8000_2080), (0x01, 0x8000_2081)]);
    }

    #[test]
    fn the_page_routines_map_the_page_at_wired_with_the_kernels_cache_policy() {
        let mut r = Recorder::new();
        r.wired = 5;
        r.entry_hi = 0x1c2;
        flush_dcache_page(&mut r, &G, 0x1000, 0x2345, 64);
        let t = r.tlb_writes();
        assert_eq!(t.len(), 1);
        let (index, hi, lo0, lo1) = t[0];
        assert_eq!(index, 5);
        assert_eq!(hi, 0xfffe_0000 | 0xc2, "VPN2 of the temp window, ASID kept");
        assert_eq!((lo0, lo1), (0, (0x2345 << 6) | 6 | (5 << 3)), "colour bit 12 picks the odd page");
        let c = r.cache_ops();
        assert_eq!(c, [(0x15, 0xfffe_1000), (0x15, 0xfffe_1020)]);
    }

    #[test]
    fn the_temporary_mapping_is_out_of_reach_of_tlbwr_while_it_is_used() {
        use ip27hw::rec::Op;
        let mut r = Recorder::new();
        r.wired = 5;
        flush_dcache_page(&mut r, &G, 0x1000, 0x2345, 64);
        let ops: std::vec::Vec<Op> = r.ops.iter().copied().filter(|o| matches!(o, Op::SetWired(_) | Op::TlbWrite { .. } | Op::Cache { .. })).collect();
        assert!(matches!(ops[0], Op::SetWired(6)), "Wired passes the index first: {ops:?}");
        assert!(matches!(ops[1], Op::TlbWrite { index: 5, .. }));
        assert!(ops[2..4].iter().all(|o| matches!(o, Op::Cache { .. })));
        assert!(matches!(ops[4], Op::SetWired(5)), "and goes back after the last operation");
        assert_eq!(r.wired, 5);
    }

    #[test]
    fn with_a_secondary_cache_page_operations_use_it() {
        let mut r = Recorder::new();
        flush_dcache_page(&mut r, &G2, 0, 1, 256);
        purge_dcache_page(&mut r, &G2, 0, 1, 128);
        assert_eq!(r.cache_ops(), [(0x17, 0xfffe_0000), (0x17, 0xfffe_0080), (0x13, 0xfffe_0000)]);
    }

    #[test]
    fn purging_code_uses_the_primary_instruction_cache_only() {
        let mut r = Recorder::new();
        purge_icache_page(&mut r, &G2, 0, 1, 128);
        assert_eq!(r.cache_ops(), [(0x10, 0xfffe_0000), (0x10, 0xfffe_0040)]);
    }

    #[test]
    fn a_colour_change_purges_and_flushes_the_old_colour_only() {
        let mut r = Recorder::new();
        change_color_page(&mut r, &G, 0x2000, 0x2000, 9);
        assert!(r.ops.is_empty());
        change_color_page(&mut r, &G, 0x3000, 0x1000, 9);
        let c = r.cache_ops();
        assert_eq!(c.first(), Some(&(0x10, 0xfffe_1000)));
        assert_eq!(c.iter().filter(|&&(op, _)| op == 0x10).count(), 64);
        assert_eq!(c.iter().filter(|&&(op, _)| op == 0x15).count(), 128);
    }

    #[test]
    fn zeroing_a_page_uses_plain_stores_and_no_cache_operation() {
        let mut r = Recorder::new();
        let mut called = false;
        zero_page(&mut r, &G, 0x1000, 0x1000, 3, || called = true);
        assert!(!called);
        assert!(r.cache_ops().is_empty());
        let stores: Vec<_> = r.ops.iter().filter(|o| matches!(o, Op::RamStore64 { .. })).collect();
        assert_eq!(stores.len(), 512);
        assert_eq!(*stores[0], Op::RamStore64 { addr: 0xfffe_1000, v: 0 });
        assert_eq!(*stores[511], Op::RamStore64 { addr: 0xfffe_1ff8, v: 0 });
        zero_page(&mut r, &G, 0x2000, 0x1000, 3, || called = true);
        assert!(called);
    }

    #[test]
    fn dma_needs_no_cache_work_but_code_read_by_programmed_io_does() {
        let pages = [10, 11];
        let buf = IoBuf { start_va: 0x40_0000, byte_offset: 0x800, byte_count: 0x1000, pages: &pages, code: true };
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &G, &buf, true, true);
        flush_io_buffers(&mut r, &G, &buf, false, false);
        assert!(r.ops.is_empty());
        flush_io_buffers(&mut r, &G, &buf, true, false);
        let t = r.tlb_writes();
        assert_eq!(t.len(), 4, "flush and purge, two pages");
        let c = r.cache_ops();
        assert_eq!(c.iter().filter(|&&(op, _)| op == 0x15).count(), 128, "2 KiB in each page, 32-byte lines");
        assert_eq!(c.iter().filter(|&&(op, _)| op == 0x10).count(), 64, "2 KiB in each page, 64-byte lines");
    }

    #[test]
    fn a_transfer_larger_than_the_data_cache_sweeps_whole_caches() {
        let buf = IoBuf { start_va: 0x40_0000, byte_offset: 0, byte_count: 64 << 10, pages: &[], code: true };
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &G, &buf, true, false);
        let c = r.cache_ops();
        assert_eq!(c.iter().filter(|&&(op, _)| op == 0x01).count(), 1024);
        assert_eq!(c.iter().filter(|&&(op, _)| op == 0x00).count(), 512);
    }

    #[test]
    fn the_kernel_is_told_dma_is_coherent() {
        assert_eq!(DMA_COHERENCY, 7);
    }
}
