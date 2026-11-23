//! R4000 family cache maintenance (design 4.4). The kernel has no CACHE instructions, so all of it
//! is here. iris has no caches, so a missing flush passes every guest test: the tests below are
//! the defence.
//!
//! Class A is direct-mapped. Class C (R4600, R4700, R5000) has two-way primaries whose index
//! operations pick the way with address bit log2(way size): bit 13 on the R4600's 8 KiB ways (the
//! shipped R4600 HAL sweeps at +0x2000) and bit 14 on the R5000's 16 KiB ways (the VR5000 manual
//! gives 32 KiB two-way caches; NetBSD strides by the way size). Class B has a combined
//! secondary cache that CACHE reaches.
use ip22hw::cpu::{Class, Cpu};
use ip22hw::hw::{cacheop::*, BoardCache, Hw, STATUS_QUIET};
use ip22hw::map::KSEG0;

pub const PAGE: u32 = 4096;
/// Virtual window the page routines map the target page into; bits 15:12 carry its colour.
const TEMP_VA: u32 = 0xfffe_0000;
/// EntryLo: valid and dirty. The cache attribute comes from the kernel's policy.
const PTE_VALID_DIRTY: u32 = 6;
const PTE_CACHED_NONCOHERENT: u32 = 3 << 3;
/// Virtual address bits 14:12, the secondary cache's PIdx (R4000 manual, secondary cache tag).
const PIDX_MASK: u32 = 0x7fff;
/// The board cache's line, and the step of its wipe.
const BOARD_LINE: u32 = 32;

/// Cache sizes as the kernel copied them from the loader block. `ways` is 1 for a direct-mapped
/// cache; the sizes are totals over all ways. `s_line` is 0 when there is no secondary cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub d_size: u32,
    pub d_line: u32,
    pub d_ways: u32,
    pub i_size: u32,
    pub i_line: u32,
    pub i_ways: u32,
    pub s_size: u32,
    pub s_line: u32,
    /// EntryLo cache-attribute bits (the kernel's aligned cache policy).
    pub pte_cache: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GeometryError {
    /// An R4000SC or R4400SC whose loader gave no secondary cache size (Config has only the line).
    NoSecondarySize,
}

impl Geometry {
    /// From the part's Config. `pte_cache` is the kernel's aligned cache policy, zero until the
    /// kernel has set it; `s_size` is the secondary cache size from the loader, class B only.
    pub fn of(cpu: &Cpu, pte_cache: u32, s_size: u32) -> Result<Geometry, GeometryError> {
        let s_size = if cpu.class == Class::B { s_size } else { 0 };
        if cpu.class == Class::B && s_size == 0 {
            return Err(GeometryError::NoSecondarySize);
        }
        Ok(Geometry {
            d_size: cpu.dcache.size,
            d_line: cpu.dcache.line,
            d_ways: cpu.dcache.ways,
            i_size: cpu.icache.size,
            i_line: cpu.icache.line,
            i_ways: cpu.icache.ways,
            s_size,
            s_line: cpu.scache_line,
            pte_cache: if pte_cache == 0 { PTE_CACHED_NONCOHERENT } else { pte_cache },
        })
    }

    /// As `of`, but a class B part without a secondary size is taken as primary-only: the cache
    /// routines run before phase 0, when the kernel may not have the size yet, and must not stop.
    pub fn of_or_primary(cpu: &Cpu, pte_cache: u32, s_size: u32) -> Geometry {
        match Geometry::of(cpu, pte_cache, s_size) {
            Ok(g) => g,
            Err(_) => Geometry { s_size: 0, s_line: 0, ..Geometry::of(&Cpu { class: Class::A, ..*cpu }, pte_cache, 0).unwrap() },
        }
    }

    /// The primary sizes the kernel copied from the loader block, once it has them.
    pub fn with_kernel_sizes(self, d_size: u32, d_line: u32, i_size: u32, i_line: u32) -> Geometry {
        if d_size == 0 || d_line == 0 || i_size == 0 || i_line == 0 {
            return self;
        }
        Geometry { d_size, d_line, i_size, i_line, ..self }
    }

    fn d_way(&self) -> u32 {
        self.d_size / self.d_ways
    }

    fn i_way(&self) -> u32 {
        self.i_size / self.i_ways
    }

    /// Page colour: the virtual address bits that index the cache above the page offset, and at
    /// least bits 14:12. A secondary cache records those as PIdx and raises a virtual coherency
    /// exception when another mapping of the line differs in them, even if the primary index
    /// does not use bit 14.
    fn color_mask(&self) -> u32 {
        ((self.d_way().max(self.i_way()) - 1) | PIDX_MASK) & !(PAGE - 1)
    }
}

/// Runs `f` with interrupts off and Status as the cache loops need it.
fn quiet<H: Hw, R>(h: &mut H, f: impl FnOnce(&mut H) -> R) -> R {
    let saved = h.status();
    h.set_status(STATUS_QUIET);
    let r = f(h);
    h.set_status(saved);
    r
}

fn sweep<H: Hw>(h: &mut H, op: u8, start: u32, len: u32, line: u32) {
    let mut a = start;
    let end = start + len;
    while a < end {
        h.cache(op, a);
        a += line;
    }
}

/// An index operation on every line of `len` bytes from the index in `start`, in every way. The
/// index wraps within a way, so a range never spills into the way bit; the way bit is then set
/// in turn, as the CACHE instruction selects the way with it.
fn sweep_ways<H: Hw>(h: &mut H, op: u8, start: u32, len: u32, line: u32, way: u32, ways: u32) {
    let first = start & (way - 1) & !(line - 1);
    let lines = (len + (start & (line - 1)) + line - 1) / line;
    for n in 0..lines {
        let index = (first + n * line) & (way - 1);
        for w in 0..ways {
            h.cache(op, KSEG0 | (w * way) | index);
        }
    }
}

/// One pass over the whole cache in KSEG0 with the index operation: the addresses cover every
/// way. The secondary cache, if any, follows the primary so its writeback sees the primary's.
pub fn sweep_dcache<H: Hw>(h: &mut H, g: &Geometry) {
    quiet(h, |h| {
        sweep(h, INDEX_WRITEBACK_INVALIDATE_D, KSEG0, g.d_size, g.d_line);
        if g.s_line != 0 {
            sweep(h, INDEX_WRITEBACK_INVALIDATE_SD, KSEG0, g.s_size, g.s_line);
        }
    });
}

pub fn sweep_icache<H: Hw>(h: &mut H, g: &Geometry) {
    quiet(h, |h| sweep(h, INDEX_INVALIDATE_I, KSEG0, g.i_size, g.i_line));
}

pub fn sweep_dcache_range<H: Hw>(h: &mut H, g: &Geometry, start: u32, len: u32) {
    quiet(h, |h| {
        sweep_ways(h, INDEX_WRITEBACK_INVALIDATE_D, start, len, g.d_line, g.d_way(), g.d_ways);
        if g.s_line != 0 {
            sweep_ways(h, INDEX_WRITEBACK_INVALIDATE_SD, start, len, g.s_line, g.s_size, 1);
        }
    });
}

pub fn sweep_icache_range<H: Hw>(h: &mut H, g: &Geometry, start: u32, len: u32) {
    quiet(h, |h| sweep_ways(h, INDEX_INVALIDATE_I, start, len, g.i_line, g.i_way(), g.i_ways));
}

/// Maps frame `pfn` at a window address of the same colour as `color`, at the current Wired
/// index (a hit operation indexes by virtual address), and runs `f` on that address. Wired is raised
/// past that index meanwhile: it is the first one `tlbwr` can pick, and a refill inside `f` would evict it.
fn with_page<H: Hw, R>(h: &mut H, g: &Geometry, color: u32, pfn: u32, f: impl FnOnce(&mut H, u32) -> R) -> R {
    quiet(h, |h| {
        let lo = (pfn << 6) | PTE_VALID_DIRTY | g.pte_cache;
        let (lo0, lo1) = if color & 0x1000 != 0 { (0, lo) } else { (lo, 0) };
        let va = TEMP_VA | color;
        let asid = h.entry_hi() & 0xff;
        let index = h.wired();
        h.set_wired(index + 1);
        h.tlb_write_indexed(index, ((va >> 13) << 13) | asid, lo0, lo1);
        let r = f(h, va);
        h.set_wired(index);
        r
    })
}

fn hit_range<H: Hw>(h: &mut H, op: u8, va: u32, len: u32, line: u32) {
    let start = va & !(line - 1);
    let end = (va + len + line - 1) & !(line - 1);
    sweep(h, op, start, end - start, line);
}

/// The primary operation, then the secondary one over the same bytes if there is a secondary
/// cache: the primary's writeback lands in the secondary before the secondary writes to memory.
fn hit_page<H: Hw>(h: &mut H, g: &Geometry, color: u32, pfn: u32, len: u32, primary: u8, line: u32, secondary: u8) {
    with_page(h, g, color & (g.color_mask() | 0xfff), pfn, |h, va| {
        hit_range(h, primary, va, len, line);
        if g.s_line != 0 {
            hit_range(h, secondary, va, len, g.s_line);
        }
    });
}

/// Writes back and invalidates `len` bytes at the page's colour address `color`.
pub fn flush_dcache_page<H: Hw>(h: &mut H, g: &Geometry, color: u32, pfn: u32, len: u32) {
    hit_page(h, g, color, pfn, len, HIT_WRITEBACK_INVALIDATE_D, g.d_line, HIT_WRITEBACK_INVALIDATE_SD);
}

pub fn purge_dcache_page<H: Hw>(h: &mut H, g: &Geometry, color: u32, pfn: u32, len: u32) {
    hit_page(h, g, color, pfn, len, HIT_INVALIDATE_D, g.d_line, HIT_INVALIDATE_SD);
}

pub fn purge_icache_page<H: Hw>(h: &mut H, g: &Geometry, color: u32, pfn: u32, len: u32) {
    hit_page(h, g, color, pfn, len, HIT_INVALIDATE_I, g.i_line, HIT_INVALIDATE_SD);
}

/// A page moves to another colour: its stale lines are at the old colour.
pub fn change_color_page<H: Hw>(h: &mut H, g: &Geometry, new_color: u32, old_color: u32, pfn: u32) {
    if (new_color & g.color_mask()) != (old_color & g.color_mask()) {
        purge_icache_page(h, g, old_color, pfn, PAGE);
        flush_dcache_page(h, g, old_color, pfn, PAGE);
    }
}

/// Zeroes a page. Without a secondary cache each line is claimed dirty-exclusive first, so it is
/// not fetched to be overwritten; with one the stores are plain and the caches fetch as usual.
/// `change_color` is the kernel's KeChangeColorPage, called first when the colours differ.
pub fn zero_page<H: Hw>(h: &mut H, g: &Geometry, new_color: u32, old_color: u32, pfn: u32, change_color: impl FnOnce()) {
    if (new_color & g.color_mask()) != (old_color & g.color_mask()) {
        change_color();
    }
    with_page(h, g, new_color & g.color_mask(), pfn, |h, va| {
        let mut a = va;
        while a < va + PAGE {
            if g.s_line == 0 {
                h.cache(CREATE_DIRTY_EXCLUSIVE_D, a);
            }
            for w in 0..g.d_line / 4 {
                h.ram_store32(a + 4 * w, 0);
            }
            a += g.d_line;
        }
    });
}

/// The board-level secondary cache of an R4600, R4700 or R5000 module: written back and emptied,
/// then turned off and never turned on, so nothing between the primaries and memory can go stale
/// under DMA. Its size is word 17 of the CPU-config EEPROM in pages, 0 for none, and a module with
/// none must not be touched: the control window would bus error. Returns the size wiped.
pub fn retire_board_cache<H: Hw>(h: &mut H, g: &Geometry) -> u32 {
    let pages = ip22hw::eeprom::read_word(h, ip22hw::eeprom::SCACHE_PAGES) as u32;
    // all ones is an unprogrammed EEPROM, as iris's modules have, not a 256 MiB cache
    if pages == 0 || pages == 0xffff {
        return 0;
    }
    let size = pages * PAGE;
    sweep_dcache(h, g);
    h.board_cache(BoardCache::Wipe { first: 0, last: size - BOARD_LINE });
    h.board_cache(BoardCache::Disable);
    size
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

/// Cache work around a transfer, at its start and again at its end. DMA is not snooped, so both
/// directions are writeback-invalidate; programmed I/O needs work only for code pages.
pub fn flush_io_buffers<H: Hw>(h: &mut H, g: &Geometry, buf: &IoBuf, read: bool, dma: bool) {
    let icache = read && buf.code;
    if !dma && !icache {
        return;
    }
    // past the size of the outermost cache, one pass over it costs less than the page walk
    let outer = if g.s_line != 0 { g.s_size } else { g.d_size };
    if buf.byte_count >= outer {
        sweep_dcache(h, g);
        if icache {
            sweep_icache(h, g);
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
        flush_dcache_page(h, g, color, pfn, len);
        if icache {
            purge_icache_page(h, g, color, pfn, len);
        }
        left -= len;
        offset = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ip22hw::rec::{Op, Recorder};

    /// R4400PC: 16 KiB direct-mapped primaries, 32-byte lines.
    const G: Geometry = Geometry { d_size: 16384, d_line: 32, d_ways: 1, i_size: 16384, i_line: 32, i_ways: 1, s_size: 0, s_line: 0, pte_cache: PTE_CACHED_NONCOHERENT };
    /// R4600: two 8 KiB ways per side, 32-byte lines.
    const R4600: Geometry = Geometry { d_size: 16384, d_line: 32, d_ways: 2, i_size: 16384, i_line: 32, i_ways: 2, s_size: 0, s_line: 0, pte_cache: PTE_CACHED_NONCOHERENT };
    /// R5000: two 16 KiB ways per side, 32-byte lines.
    const R5000: Geometry = Geometry { d_size: 32768, d_line: 32, d_ways: 2, i_size: 32768, i_line: 32, i_ways: 2, s_size: 0, s_line: 0, pte_cache: PTE_CACHED_NONCOHERENT };
    /// R4400SC: 16 KiB direct-mapped primaries, 1 MiB secondary with 32-byte lines.
    const R4400SC: Geometry = Geometry { s_size: 1 << 20, s_line: 32, ..G };

    fn ops(r: &Recorder) -> std::vec::Vec<(u8, u32)> {
        r.cache_ops()
    }

    #[test]
    fn the_geometry_comes_from_a_class_a_part_only() {
        let config = (2 << 9) | (2 << 6) | (1 << 5) | (1 << 4) | (1 << 17);
        let cpu = ip22hw::cpu::decode(0x0450, config).unwrap();
        assert_eq!(Geometry::of(&cpu, 0, 0), Ok(G));
        // a loader's secondary size means nothing to a part without one
        assert_eq!(Geometry::of(&cpu, 0, 1 << 20), Ok(G));
    }

    #[test]
    fn a_secondary_cache_part_needs_the_size_from_the_loader() {
        let config = (2 << 9) | (2 << 6) | (1 << 5) | (1 << 4) | (1 << 22);
        let cpu = ip22hw::cpu::decode(0x0450, config).unwrap();
        assert_eq!(Geometry::of(&cpu, 0, 0), Err(GeometryError::NoSecondarySize));
        assert_eq!(Geometry::of(&cpu, 0, 1 << 20), Ok(R4400SC));
    }

    #[test]
    fn before_the_loader_gives_a_secondary_size_the_primaries_are_still_maintained() {
        let config = (2 << 9) | (2 << 6) | (1 << 5) | (1 << 4) | (1 << 22);
        let cpu = ip22hw::cpu::decode(0x0450, config).unwrap();
        assert_eq!(Geometry::of_or_primary(&cpu, 0, 0), G);
        assert_eq!(Geometry::of_or_primary(&cpu, 0, 1 << 20), R4400SC);
    }

    #[test]
    fn the_two_way_parts_keep_their_ways() {
        let r4600 = ip22hw::cpu::decode(0x2012, (2 << 9) | (2 << 6) | (1 << 5) | (1 << 4)).unwrap();
        assert_eq!(Geometry::of(&r4600, 0, 0), Ok(R4600));
        let r5000 = ip22hw::cpu::decode(0x2321, (3 << 9) | (3 << 6) | (1 << 5) | (1 << 4)).unwrap();
        assert_eq!(Geometry::of(&r5000, 0, 0), Ok(R5000));
    }

    #[test]
    fn the_kernels_sizes_win_once_it_has_them() {
        assert_eq!(G.with_kernel_sizes(0, 0, 0, 0), G);
        let g = G.with_kernel_sizes(8192, 16, 8192, 16);
        assert_eq!((g.d_size, g.d_line, g.pte_cache), (8192, 16, PTE_CACHED_NONCOHERENT));
        assert_eq!(R5000.with_kernel_sizes(32768, 32, 32768, 32).d_ways, 2);
    }

    #[test]
    fn dcache_sweep_covers_the_whole_cache_once_with_interrupts_off() {
        let mut r = Recorder::new();
        r.status = 0x1234_5601;
        sweep_dcache(&mut r, &G);
        let c = ops(&r);
        assert_eq!(c.len(), 512);
        assert!(c.iter().all(|&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_D));
        assert_eq!((c[0].1, c[1].1, c[511].1), (0x8000_0000, 0x8000_0020, 0x8000_3fe0));
        assert_eq!(r.ops.first(), Some(&Op::SetStatus(STATUS_QUIET)));
        assert_eq!(r.ops.last(), Some(&Op::SetStatus(0x1234_5601)));
    }

    #[test]
    fn icache_sweep_uses_index_invalidate() {
        let mut r = Recorder::new();
        sweep_icache(&mut r, &G);
        assert!(ops(&r).iter().all(|&(op, _)| op == INDEX_INVALIDATE_I));
        assert_eq!(ops(&r).len(), 512);
    }

    #[test]
    fn range_sweeps_mask_the_address_into_kseg0() {
        let mut r = Recorder::new();
        sweep_dcache_range(&mut r, &G, 0x0012_3460, 0x80);
        assert_eq!(ops(&r), [0x8000_3460u32, 0x8000_3480, 0x8000_34a0, 0x8000_34c0].map(|a| (INDEX_WRITEBACK_INVALIDATE_D, a)));
    }

    #[test]
    fn page_flush_maps_the_frame_at_the_wired_index_and_hits_every_line() {
        let mut r = Recorder::new();
        r.wired = 5;
        r.entry_hi = 0x1234_56ab;
        flush_dcache_page(&mut r, &G, 0x7000_2000, 0x1234, PAGE);
        let tlb: std::vec::Vec<_> = r.ops.iter().filter(|o| matches!(o, Op::Tlb { .. })).collect();
        // colour 0x2000: an even page, so EntryLo0 maps it
        assert_eq!(tlb, [&Op::Tlb { index: 5, hi: 0xfffe_2000 | 0xab, lo0: (0x1234 << 6) | 6 | (3 << 3), lo1: 0 }]);
        let c = ops(&r);
        assert_eq!(c.len(), 128);
        assert!(c.iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_D));
        assert_eq!((c[0].1, c[127].1), (0xfffe_2000, 0xfffe_2fe0));
    }

    #[test]
    fn the_temporary_mapping_is_out_of_reach_of_tlbwr_while_it_is_used() {
        let mut r = Recorder::new();
        r.wired = 5;
        flush_dcache_page(&mut r, &G, 0x1000, 0x2345, 64);
        let ops: std::vec::Vec<&Op> = r.ops.iter().filter(|o| matches!(o, Op::SetWired(_) | Op::Tlb { .. } | Op::Cache(..))).collect();
        assert_eq!(ops[0], &Op::SetWired(6), "Wired passes the index first: {ops:?}");
        assert!(matches!(ops[1], Op::Tlb { index: 5, .. }));
        assert!(ops[2..ops.len() - 1].iter().all(|o| matches!(o, Op::Cache(..))));
        assert_eq!(ops[ops.len() - 1], &Op::SetWired(5), "and goes back after the last operation");
        assert_eq!(r.wired, 5);
    }

    #[test]
    fn the_colour_keeps_bits_14_to_12_and_no_more() {
        let mut r = Recorder::new();
        // bit 15 is neither an index bit nor part of PIdx, so it is dropped; bit 14 is kept
        purge_dcache_page(&mut r, &G, 0x7000_f000, 7, 64);
        assert!(r.ops.contains(&Op::Tlb { index: 0, hi: 0xfffe_6000, lo0: 0, lo1: (7 << 6) | 6 | (3 << 3) }));
        assert_eq!(ops(&r), [(HIT_INVALIDATE_D, 0xfffe_7000), (HIT_INVALIDATE_D, 0xfffe_7020)]);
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
        change_color_page(&mut r, &G, 0x9000, 0x1000, 3);
        assert!(r.ops.is_empty(), "0x9000 and 0x1000 differ only in bit 15");
        change_color_page(&mut r, &G, 0x2000, 0x1000, 3);
        let c = ops(&r);
        // the old colour holds the stale lines: instruction purge first, then the data flush
        assert_eq!(c.len(), 256);
        assert!(c[..128].iter().all(|&(op, a)| op == HIT_INVALIDATE_I && a >> 12 == 0xfffe1));
        assert!(c[128..].iter().all(|&(op, a)| op == HIT_WRITEBACK_INVALIDATE_D && a >> 12 == 0xfffe1));
    }

    #[test]
    fn a_colour_that_differs_in_bit_14_is_a_different_colour_even_on_a_16_kib_cache() {
        // the secondary cache's PIdx covers bit 14, so a virtual coherency exception follows
        // a page used at 0x1000 and then at 0x5000 unless its lines are dealt with
        let mut r = Recorder::new();
        change_color_page(&mut r, &R4400SC, 0x5000, 0x1000, 3);
        assert!(!ops(&r).is_empty());
        let mut r = Recorder::new();
        zero_page(&mut r, &R4400SC, 0x5000, 0x5000, 11, || {});
        assert!(r.ops.contains(&Op::Tlb { index: 0, hi: 0xfffe_4000, lo0: 0, lo1: (11 << 6) | 6 | (3 << 3) }));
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
        assert_eq!(r.ops.iter().filter(|o| matches!(o, Op::RamStore32(_, 0))).count(), 1024);
        let first_cache = r.ops.iter().position(|o| matches!(o, Op::Cache(..))).unwrap();
        let first_store = r.ops.iter().position(|o| matches!(o, Op::RamStore32(..))).unwrap();
        assert!(first_cache < first_store, "a line is claimed before its first word is written");
    }

    #[test]
    fn zero_page_asks_the_kernel_first_when_the_colour_changes() {
        let mut r = Recorder::new();
        let mut called = false;
        zero_page(&mut r, &G, 0x2000, 0x1000, 11, || called = true);
        assert!(called);
    }

    fn buf<'a>(pages: &'a [u32], offset: u32, count: u32, code: bool) -> IoBuf<'a> {
        IoBuf { start_va: 0x0040_0000, byte_offset: offset, byte_count: count, pages, code }
    }

    #[test]
    fn dma_to_a_device_writes_back_each_page_run() {
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &G, &buf(&[0x100, 0x205], 0xf00, 0x300, false), false, true);
        let c = ops(&r);
        // 0x100 bytes at the end of the first page, then 0x200 at the start of the next
        assert_eq!(c.len(), 8 + 16);
        assert!(c.iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_D));
        assert_eq!((c[0].1, c[8].1), (0xfffe_0f00, 0xfffe_1000));
    }

    #[test]
    fn dma_from_a_device_also_writes_back_and_invalidates() {
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &G, &buf(&[0x100], 0, 0x1000, false), true, true);
        assert_eq!(ops(&r).len(), 128);
        assert!(ops(&r).iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_D), "never invalidate alone");
    }

    #[test]
    fn code_pages_purge_the_instruction_cache_too() {
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &G, &buf(&[0x100], 0, 0x40, true), true, true);
        let c = ops(&r);
        assert_eq!(c.iter().filter(|&&(op, _)| op == HIT_INVALIDATE_I).count(), 2);
        assert_eq!(c.iter().filter(|&&(op, _)| op == HIT_WRITEBACK_INVALIDATE_D).count(), 2);
    }

    #[test]
    fn programmed_io_needs_no_cache_work_except_for_code() {
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &G, &buf(&[0x100], 0, 0x40, false), true, false);
        flush_io_buffers(&mut r, &G, &buf(&[0x100], 0, 0x40, false), false, false);
        assert!(r.ops.is_empty());
        flush_io_buffers(&mut r, &G, &buf(&[0x100], 0, 0x40, true), true, false);
        assert!(!ops(&r).is_empty());
    }

    #[test]
    fn a_buffer_the_size_of_the_cache_sweeps_the_whole_cache() {
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &G, &buf(&[0u32; 5], 0, 0x4000, true), true, true);
        let c = ops(&r);
        assert_eq!(c.iter().filter(|&&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_D).count(), 512);
        assert_eq!(c.iter().filter(|&&(op, _)| op == INDEX_INVALIDATE_I).count(), 512);
        assert!(!r.ops.iter().any(|o| matches!(o, Op::Tlb { .. })));
    }

    // ---- class C: two-way primaries, the way selected by address bit log2(way size) ----

    fn index_addrs(r: &Recorder, op: u8) -> std::vec::Vec<u32> {
        ops(r).into_iter().filter(|&(o, _)| o == op).map(|(_, a)| a).collect()
    }

    #[test]
    fn an_r5000_sweep_visits_every_set_in_both_ways_once() {
        let mut r = Recorder::new();
        sweep_dcache(&mut r, &R5000);
        let a = index_addrs(&r, INDEX_WRITEBACK_INVALIDATE_D);
        assert_eq!(a.len(), 1024);
        // 512 sets of 32 bytes in 16 KiB, each reached with way bit 14 clear and set
        for set in 0..512u32 {
            let idx = set * 32;
            assert!(a.contains(&(KSEG0 | idx)) && a.contains(&(KSEG0 | 0x4000 | idx)), "set {set:#x}");
        }
    }

    #[test]
    fn an_r4600_sweep_uses_way_bit_13() {
        let mut r = Recorder::new();
        sweep_icache(&mut r, &R4600);
        let a = index_addrs(&r, INDEX_INVALIDATE_I);
        assert_eq!(a.len(), 512);
        for set in 0..256u32 {
            let idx = set * 32;
            assert!(a.contains(&(KSEG0 | idx)) && a.contains(&(KSEG0 | 0x2000 | idx)), "set {set:#x}");
        }
        assert!(a.iter().all(|&x| x < KSEG0 + 0x4000), "the way bit is 13: nothing above 16 KiB");
    }

    #[test]
    fn an_index_range_reaches_both_ways_of_each_line() {
        let mut r = Recorder::new();
        sweep_dcache_range(&mut r, &R5000, 0x0012_3460, 0x40);
        // index 0x3460 within a 16 KiB way, then the same index with bit 14 set
        assert_eq!(ops(&r), [
            (INDEX_WRITEBACK_INVALIDATE_D, 0x8000_3460), (INDEX_WRITEBACK_INVALIDATE_D, 0x8000_7460),
            (INDEX_WRITEBACK_INVALIDATE_D, 0x8000_3480), (INDEX_WRITEBACK_INVALIDATE_D, 0x8000_7480),
        ]);
    }

    #[test]
    fn an_index_range_that_runs_past_the_end_of_a_way_wraps_inside_it() {
        let mut r = Recorder::new();
        // the last line of way 0's index space, then the first: never into the other way's bit
        sweep_icache_range(&mut r, &R4600, 0x1fe0, 0x40);
        assert_eq!(ops(&r), [
            (INDEX_INVALIDATE_I, 0x8000_1fe0), (INDEX_INVALIDATE_I, 0x8000_3fe0),
            (INDEX_INVALIDATE_I, 0x8000_0000), (INDEX_INVALIDATE_I, 0x8000_2000),
        ]);
    }

    #[test]
    fn the_page_colour_covers_one_way_and_bits_14_to_12() {
        // R5000: way 16 KiB, bits 13:12, plus bit 14 for PIdx. R4600: way 8 KiB, bit 12, plus both.
        for g in [R5000, R4600] {
            let mut r = Recorder::new();
            flush_dcache_page(&mut r, &g, 0x7000_5000, 5, 32);
            assert!(r.ops.contains(&Op::Tlb { index: 0, hi: 0xfffe_4000, lo0: 0, lo1: (5 << 6) | 6 | (3 << 3) }));
            assert_eq!(ops(&r), [(HIT_WRITEBACK_INVALIDATE_D, 0xfffe_5000)]);
        }
    }

    #[test]
    fn dma_on_a_two_way_part_flushes_by_hit_so_both_ways_are_found() {
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &R5000, &buf(&[0x100], 0, 0x1000, false), true, true);
        assert_eq!(ops(&r).len(), 128);
        assert!(ops(&r).iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_D));
    }

    #[test]
    fn a_buffer_the_size_of_a_two_way_cache_sweeps_it_whole() {
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &R5000, &buf(&[0u32; 9], 0, 0x8000, false), false, true);
        assert_eq!(index_addrs(&r, INDEX_WRITEBACK_INVALIDATE_D).len(), 1024);
    }

    // ---- class C board cache ----

    #[test]
    fn a_board_cache_is_flushed_around_then_wiped_whole_and_disabled_never_enabled() {
        let mut r = Recorder::new();
        r.count_step = 1000;
        r.set_eeprom(&[(17, 128)]);
        assert_eq!(retire_board_cache(&mut r, &R5000), 512 * 1024);
        let bc: std::vec::Vec<&Op> = r.ops.iter().filter(|o| matches!(o, Op::BoardCache(_))).collect();
        assert_eq!(bc, [&Op::BoardCache(BoardCache::Wipe { first: 0, last: 0x7ffe0 }), &Op::BoardCache(BoardCache::Disable)]);
        let wipe = r.ops.iter().position(|o| matches!(o, Op::BoardCache(BoardCache::Wipe { .. }))).unwrap();
        let last_index = r.ops.iter().rposition(|o| matches!(o, Op::Cache(..))).unwrap();
        assert!(last_index < wipe, "the primaries are written back first");
    }

    #[test]
    fn a_blank_eeprom_word_is_not_a_board_cache() {
        let mut r = Recorder::new();
        r.count_step = 1000;
        r.set_eeprom(&[(17, 0xffff)]);
        assert_eq!(retire_board_cache(&mut r, &R5000), 0);
        assert!(!r.ops.iter().any(|o| matches!(o, Op::BoardCache(_) | Op::Cache(..))));
    }

    #[test]
    fn a_module_without_a_board_cache_is_not_touched() {
        let mut r = Recorder::new();
        r.count_step = 1000;
        r.set_eeprom(&[]);
        assert_eq!(retire_board_cache(&mut r, &R5000), 0);
        assert!(!r.ops.iter().any(|o| matches!(o, Op::BoardCache(_) | Op::Cache(..))));
    }

    // ---- class B: the combined secondary cache ----

    #[test]
    fn a_secondary_cache_is_swept_after_the_primary_data_cache() {
        let mut r = Recorder::new();
        sweep_dcache(&mut r, &R4400SC);
        let c = ops(&r);
        assert_eq!(c.iter().filter(|&&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_D).count(), 512);
        let sd = index_addrs(&r, INDEX_WRITEBACK_INVALIDATE_SD);
        assert_eq!((sd.len(), sd[0], sd[1], *sd.last().unwrap()), (32768, 0x8000_0000, 0x8000_0020, 0x800f_ffe0));
        let first_sd = c.iter().position(|&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_SD).unwrap();
        assert!(c[..first_sd].iter().all(|&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_D), "primary first");
    }

    #[test]
    fn the_secondary_line_size_sets_the_stride() {
        let mut r = Recorder::new();
        sweep_dcache(&mut r, &Geometry { s_size: 1 << 20, s_line: 128, ..G });
        let sd = index_addrs(&r, INDEX_WRITEBACK_INVALIDATE_SD);
        assert_eq!((sd.len(), sd[1] - sd[0]), (8192, 128));
    }

    #[test]
    fn a_page_flush_writes_back_the_primary_then_the_secondary() {
        let mut r = Recorder::new();
        flush_dcache_page(&mut r, &R4400SC, 0x1000, 3, PAGE);
        let c = ops(&r);
        assert_eq!(c.len(), 128 + 128);
        assert!(c[..128].iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_D));
        assert!(c[128..].iter().all(|&(op, _)| op == HIT_WRITEBACK_INVALIDATE_SD));
        assert_eq!((c[128].1, c[255].1), (0xfffe_1000, 0xfffe_1fe0));
    }

    #[test]
    fn a_secondary_line_of_128_bytes_takes_a_quarter_of_the_hit_operations() {
        let mut r = Recorder::new();
        purge_dcache_page(&mut r, &Geometry { s_size: 1 << 20, s_line: 128, ..G }, 0, 3, PAGE);
        assert_eq!(ops(&r).iter().filter(|&&(op, _)| op == HIT_INVALIDATE_SD).count(), 32);
    }

    #[test]
    fn code_pages_purge_the_secondary_cache_too() {
        let mut r = Recorder::new();
        purge_icache_page(&mut r, &R4400SC, 0, 3, 0x40);
        assert_eq!(ops(&r), [
            (HIT_INVALIDATE_I, 0xfffe_0000), (HIT_INVALIDATE_I, 0xfffe_0020),
            (HIT_INVALIDATE_SD, 0xfffe_0000), (HIT_INVALIDATE_SD, 0xfffe_0020),
        ]);
    }

    #[test]
    fn a_secondary_cache_range_sweep_indexes_it_by_physical_address() {
        let mut r = Recorder::new();
        sweep_dcache_range(&mut r, &R4400SC, 0x0012_3460, 0x20);
        assert_eq!(ops(&r), [(INDEX_WRITEBACK_INVALIDATE_D, 0x8000_3460), (INDEX_WRITEBACK_INVALIDATE_SD, 0x8002_3460)]);
    }

    #[test]
    fn zeroing_a_page_with_a_secondary_cache_uses_plain_stores() {
        let mut r = Recorder::new();
        zero_page(&mut r, &R4400SC, 0x1000, 0x1000, 11, || {});
        assert!(ops(&r).is_empty());
        assert_eq!(r.ops.iter().filter(|o| matches!(o, Op::RamStore32(_, 0))).count(), 1024);
    }

    #[test]
    fn a_transfer_smaller_than_the_secondary_cache_is_flushed_by_page() {
        let mut r = Recorder::new();
        flush_io_buffers(&mut r, &R4400SC, &buf(&[0u32; 5], 0, 0x4000, false), false, true);
        assert!(r.ops.iter().any(|o| matches!(o, Op::Tlb { .. })), "16 KiB is the primary's size but not the secondary's");
        assert!(!ops(&r).iter().any(|&(op, _)| op == INDEX_WRITEBACK_INVALIDATE_SD));
        assert_eq!(ops(&r).iter().filter(|&&(op, _)| op == HIT_WRITEBACK_INVALIDATE_SD).count(), 512);
    }
}
