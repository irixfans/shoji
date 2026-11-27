//! R5000 cache maintenance (design 3.6, 3.7). The kernel has no CACHE instructions, so
//! all of it is here. The secondary cache is off: no routine touches it. QEMU is cache
//! coherent, so a missing flush passes every guest test; the tests below are the defence.
use crate::Backend;
use mips_cpu::{cacheop::*, hit_range, quiet, sweep, wired};

const KSEG0: u32 = 0x8000_0000;

pub const PAGE: u32 = 4096;
/// Virtual window the page routines map the target page into (bits 14:12 carry its colour).
const TEMP_VA: u32 = 0xfffe_0000;
/// EntryLo: valid and dirty. The cache attribute comes from the kernel's policy.
const PTE_VALID_DIRTY: u32 = 6;
const COLOR_MASK: u32 = 0x7000;

/// Primary cache sizes as the kernel copied them from the loader block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub d_size: u32,
    pub d_line: u32,
    pub i_size: u32,
    pub i_line: u32,
    /// EntryLo cache-attribute bits (the kernel's aligned cache policy).
    pub pte_cache: u32,
}

impl Geometry {
    /// R5000: 32 KiB two-way primary caches with 32-byte lines, cached noncoherent (K0 = 3).
    pub const R5000: Geometry = Geometry { d_size: 32 * 1024, d_line: 32, i_size: 32 * 1024, i_line: 32, pte_cache: 3 << 3 };
}

/// One pass over the cache size in KSEG0 reaches both ways: the way is address bit 14.
pub fn sweep_dcache<B: Backend>(b: &mut B, g: &Geometry) {
    quiet(b, |b| sweep(b, INDEX_WRITEBACK_INVALIDATE_D, KSEG0, g.d_size, g.d_line));
}

pub fn sweep_icache<B: Backend>(b: &mut B, g: &Geometry) {
    quiet(b, |b| sweep(b, INDEX_INVALIDATE_I, KSEG0, g.i_size, g.i_line));
}

pub fn sweep_dcache_range<B: Backend>(b: &mut B, g: &Geometry, start: u32, len: u32) {
    quiet(b, |b| sweep(b, INDEX_WRITEBACK_INVALIDATE_D, KSEG0 | (start & 0x7fff), len, g.d_line));
}

pub fn sweep_icache_range<B: Backend>(b: &mut B, g: &Geometry, start: u32, len: u32) {
    quiet(b, |b| sweep(b, INDEX_INVALIDATE_I, KSEG0 | (start & 0x7fff), len, g.i_line));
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

/// Writes back and invalidates `len` bytes at the page's colour address `color`.
pub fn flush_dcache_page<B: Backend>(b: &mut B, g: &Geometry, color: u32, pfn: u32, len: u32) {
    with_page(b, g, color & 0x7fff, pfn, |b, va| hit_range(b, HIT_WRITEBACK_INVALIDATE_D, va, len, g.d_line));
}

pub fn purge_dcache_page<B: Backend>(b: &mut B, g: &Geometry, color: u32, pfn: u32, len: u32) {
    with_page(b, g, color & 0x7fff, pfn, |b, va| hit_range(b, HIT_INVALIDATE_D, va, len, g.d_line));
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

/// Zeroes a page without fetching it: each line is claimed dirty-exclusive, then written whole.
/// `change_color` is the kernel's KeChangeColorPage, called first when the colours differ.
pub fn zero_page<B: Backend>(b: &mut B, g: &Geometry, new_color: u32, old_color: u32, pfn: u32, change_color: impl FnOnce()) {
    if (new_color & COLOR_MASK) != (old_color & COLOR_MASK) {
        change_color();
    }
    with_page(b, g, new_color & COLOR_MASK, pfn, |b, va| {
        let mut a = va;
        while a < va + PAGE {
            b.cache(CREATE_DIRTY_EXCLUSIVE_D, a);
            for w in 0..g.d_line / 4 {
                b.ram_store32(a + 4 * w, 0);
            }
            a += g.d_line;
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
    if buf.byte_count >= g.d_size {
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
}
