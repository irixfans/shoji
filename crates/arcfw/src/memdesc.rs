//! The ARC memory descriptor list, with ARC 1.2 type numbers (not SGI's, whose "free" is NT's "bad").
pub const EXCEPTION_BLOCK: u32 = 0;
pub const SYSTEM_PARAMETER_BLOCK: u32 = 1;
pub const FREE_MEMORY: u32 = 2;
pub const LOADED_PROGRAM: u32 = 4;
pub const FIRMWARE_TEMPORARY: u32 = 5;
pub const FIRMWARE_PERMANENT: u32 = 6;

/// SGI's type numbers for firmware, as a PROM's own list reports them (its free types sit where NT's bad type does).
pub const PROM_FIRMWARE_TEMPORARY: u32 = 6;
pub const PROM_FIRMWARE_PERMANENT: u32 = 7;

/// What a machine offers by default: the first 256 MiB of RAM.
pub const RAM_CAP_PAGES: u32 = 256 << 8;
/// The pages KSEG0 reaches (512 MiB). A machine that describes more passes its whole RAM as the cap; a free block is
/// still cut here.
pub const KSEG0_CAP_PAGES: u32 = 512 << 8;
const MAX: usize = 24;

/// The most RAM described to NT, wherever it sits. NT sizes its first nonpaged pool from the total, and from 4092 MiB on that is
/// the pool's whole 128 MiB: with no room to expand, kernel start stops 0x0A.
pub const NT_RAM_BYTES: u64 = 4080 << 20;
/// The most NT is given once the HAL has bounded that pool: at 8192 MiB `kernel32.dll`'s 32-bit byte counts read 0.
pub const NT_RAM_GROWN_BYTES: u64 = 8188 << 20;

/// `(end page, pages)` of the RAM left out after the run [`NT_RAM_BYTES`] cut short (`saved` from zero, else one of `banks`).
/// None below 8176 MiB in all: programs count modulo 4 GiB and would see less than the 4080 MiB they had.
pub fn ram_following(saved: u64, described: u64, banks: impl Iterator<Item = (u32, u32)>) -> (u32, u32) {
    let limit = (NT_RAM_BYTES >> 12) as u32;
    let most = ((NT_RAM_GROWN_BYTES - NT_RAM_BYTES) >> 12) as u32;
    let least = ((4096u64 << 20) >> 12) as u32;
    let follow = |end: u32, pages: u64| if pages >= u64::from(least) { (end, pages.min(u64::from(most)) as u32) } else { (0, 0) };
    if described == NT_RAM_BYTES && saved >> 12 > u64::from(limit) {
        return follow(limit, (saved >> 12) - u64::from(limit));
    }
    let mut left = limit - (described >> 12) as u32;
    for (first, pages) in banks {
        if pages > left {
            return if left == 0 { (0, 0) } else { follow(first + left, u64::from(pages - left)) };
        }
        left -= pages;
    }
    (0, 0)
}

/// The largest dump taken to fit the one view NT's savedump.exe tries first. The real limit is its largest free address range, which
/// what else is loaded there can shrink; 1 GiB is the size a check has seen it copy whole.
const DUMP_ONE_VIEW_PAGES: u32 = 1 << 18;
/// The views, 4 MiB each, savedump.exe copies a larger dump in.
const DUMP_VIEW_PAGES: u32 = 1 << 10;
/// The largest dump NT 4.0 can save, 0x7FFFF000 bytes: its kernel refuses a section of 2 GiB for savedump.exe.
const DUMP_MAX_PAGES: u32 = (1 << 19) - 1;

/// The RAM a stage describes: the size a PROM's memory configuration gives (`saved`, in bytes, cut to `limit` and to whole pages) when
/// the last word of it reads back (`top_answers`), else `fallback`. A size that does not answer is never offered.
pub fn described_ram(saved: u64, limit: u64, fallback: u64, top_answers: impl FnOnce(u64) -> bool) -> u64 {
    let saved = saved.min(limit) & !0xfff;
    if saved != 0 && top_answers(saved) { saved } else { fallback }
}

/// The `(first page, pages)` banks in turn until `left` pages are taken, the last one cut to fit; where a bank sits does not count.
pub fn banks_within(banks: impl Iterator<Item = (u32, u32)>, mut left: u32) -> impl Iterator<Item = (u32, u32)> {
    banks.map_while(move |(first, pages)| {
        let taken = pages.min(left);
        left -= taken;
        (taken != 0).then_some((first, taken))
    })
}

/// MEMORY_DESCRIPTOR: type, base page, page count (4 KiB pages).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Desc {
    pub typ: u32,
    pub base: u32,
    pub pages: u32,
}

/// Where a stage's firmware-temporary pages begin. At the reset vector (`ram_page` 0) they would include other processors'
/// uncached low memory (under 128 KiB, see `sn_low_pages`), which NT writes after it reclaims them.
pub const fn sn_kept_end(ram_page: u32, permanent_end: u32) -> u32 {
    if ram_page == 0 { 0x20 } else { permanent_end }
}

/// The low pages an IP27 or IP35 node keeps from NT without the PROM's range (`prom`), so NT's stores at 0x400 miss its own.
/// chips `platforms/`: IP35's remap is inferred; IP27's Ualias page swap is established, KSEG1 reaching Ualias inferred.
pub fn sn_low_pages(prom: Option<(u32, u32)>) -> (u32, u32) {
    prom.unwrap_or((2, 0x20))
}

/// The page runs `(first, end)` a PROM's list (sorted by base page, SGI's type numbers) gives its firmware, then `own`, the pages after
/// them that the layer keeps for itself; adjacent runs join, so a gap of other types stays a gap.
pub fn firmware_runs(prom: impl IntoIterator<Item = Desc>, own: (u32, u32), mut run: impl FnMut(u32, u32)) {
    let firmware = prom.into_iter().filter(|d| matches!(d.typ, PROM_FIRMWARE_TEMPORARY | PROM_FIRMWARE_PERMANENT));
    let mut open: Option<(u32, u32)> = None;
    for (lo, hi) in firmware.map(|d| (d.base, d.base + d.pages)).chain([own]) {
        open = match open {
            Some((first, end)) if lo <= end => Some((first, end.max(hi))),
            Some((first, end)) => {
                run(first, end);
                Some((lo, hi))
            }
            None => Some((lo, hi)),
        };
    }
    if let Some((first, end)) = open {
        run(first, end);
    }
}

const EMPTY: Desc = Desc { typ: 0, base: 0, pages: 0 };

/// The machine's fixed regions (sorted, not overlapping, first page 0) and RAM size; everything
/// between them is free.
pub struct MemMap {
    list: [Desc; MAX],
    n: usize,
    /// Guest address of `list`, set by `link`.
    base: u32,
}

impl MemMap {
    pub const fn new() -> MemMap {
        MemMap { list: [EMPTY; MAX], n: 0, base: 0 }
    }

    /// Fix the guest address of this structure, for the pointers `next` returns.
    pub fn link(&mut self, self_addr: u32) {
        self.base = self_addr + core::mem::offset_of!(MemMap, list) as u32;
    }

    /// Rebuild: RAM past `cap_pages` is not offered; `fixed` is `(first page, end page, type)`; `loaded` the pages a program was loaded
    /// into, which carve out of free memory; `extra` is `(first page, pages)` of RAM far above the
    /// rest (another node's), all free.
    pub fn rebuild(&mut self, ram_pages: u32, cap_pages: u32, fixed: &[(u32, u32, u32)], loaded: Option<(u32, u32)>, extra: (u32, u32)) {
        self.n = 0;
        let end = ram_pages.min(cap_pages);
        let mut at = 0;
        for &(lo, hi, typ) in fixed {
            if lo > at {
                self.free(at, lo, loaded);
            }
            self.push(typ, lo, hi);
            at = hi;
        }
        if end > at {
            self.free(at, end, loaded);
        }
        if extra.1 > 0 && extra.0 >= end {
            self.free(extra.0, extra.0 + extra.1, None);
        }
    }

    /// Free RAM on one more node, as `(first page, pages)`: described after `rebuild`'s blocks, so it follows `extra`.
    pub fn add_extra(&mut self, extra: (u32, u32)) {
        self.push(FREE_MEMORY, extra.0, extra.0 + extra.1);
    }

    /// Drops the pages at the top of RAM that would leave a dump too large for `DUMP_ONE_VIEW_PAGES` with a partial last view: NT's
    /// savedump.exe loses that view and the dump's signature. A dump that 4 MiB less would not bring under NT's limit keeps every
    /// page. Call it once the list is complete.
    pub fn fill_last_dump_view(&mut self) {
        // NT lists all but firmware-permanent pages, with pages 0 and 1 twice, and puts a header page before them
        let dump = self.list().iter().filter(|d| d.typ != FIRMWARE_PERMANENT).map(|d| d.pages).sum::<u32>() + 3;
        let over = dump - dump.min(DUMP_MAX_PAGES) / DUMP_VIEW_PAGES * DUMP_VIEW_PAGES;
        if dump > DUMP_ONE_VIEW_PAGES && (1..=DUMP_VIEW_PAGES).contains(&over) {
            if let Some(d) = self.list[..self.n].iter_mut().rev().find(|d| d.typ == FREE_MEMORY && d.pages > over) {
                d.pages -= over;
            }
        }
    }

    /// Free memory, parted at the KSEG0 boundary by a kept page: NT's loader joins adjacent free blocks, and the kernel puts its
    /// PFN database only in a block that ends below 512 MiB.
    fn free(&mut self, lo: u32, hi: u32, loaded: Option<(u32, u32)>) {
        if lo < KSEG0_CAP_PAGES && hi > KSEG0_CAP_PAGES {
            self.free(lo, KSEG0_CAP_PAGES, loaded);
            self.push(FIRMWARE_PERMANENT, KSEG0_CAP_PAGES, KSEG0_CAP_PAGES + 1);
            return self.free(KSEG0_CAP_PAGES + 1, hi, loaded);
        }
        match loaded {
            Some((a, b)) if a < hi && b > lo => {
                let (a, b) = (a.max(lo), b.min(hi));
                self.push(FREE_MEMORY, lo, a);
                self.push(LOADED_PROGRAM, a, b);
                self.push(FREE_MEMORY, b, hi);
            }
            _ => self.push(FREE_MEMORY, lo, hi),
        }
    }

    fn push(&mut self, typ: u32, lo: u32, hi: u32) {
        if hi > lo && self.n < MAX {
            self.list[self.n] = Desc { typ, base: lo, pages: hi - lo };
            self.n += 1;
        }
    }

    pub fn list(&self) -> &[Desc] {
        &self.list[..self.n]
    }

    /// GetMemoryDescriptor: null starts, a descriptor continues, the last returns null.
    pub fn next(&self, cur: u32) -> u32 {
        let size = core::mem::size_of::<Desc>() as u32;
        let i = if cur == 0 {
            0
        } else if cur >= self.base && (cur - self.base) % size == 0 {
            (cur - self.base) / size + 1
        } else {
            return 0;
        };
        if (i as usize) < self.n { self.base + i * size } else { 0 }
    }
}

impl Default for MemMap {
    fn default() -> Self {
        MemMap::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXED: &[(u32, u32, u32)] = &[(0, 1, EXCEPTION_BLOCK), (1, 2, SYSTEM_PARAMETER_BLOCK), (2, 0x60, FIRMWARE_TEMPORARY), (0x7f00, 0x8000, FIRMWARE_PERMANENT)];

    #[test]
    fn the_ram_past_the_limit_follows_the_run_it_cut_up_to_the_grown_limit() {
        const LIMIT: u32 = 4080 << 8;
        let none = core::iter::empty::<(u32, u32)>;
        // an Onyx 350's 8 GiB from zero, then more than the grown limit
        assert_eq!(ram_following(8 << 30, NT_RAM_BYTES, none()), (LIMIT, 4108 << 8));
        assert_eq!(ram_following(16 << 30, NT_RAM_BYTES, none()), (LIMIT, 4108 << 8));
        // programs count modulo 4 GiB: from 8176 MiB they see at least the 4080 they had, below it less
        assert_eq!(ram_following(8176 << 20, NT_RAM_BYTES, none()), (LIMIT, 4096 << 8));
        assert_eq!(ram_following(8175 << 20, NT_RAM_BYTES, none()), (0, 0));
        assert_eq!(ram_following(6 << 30, NT_RAM_BYTES, none()), (0, 0));
        // 8 GiB with a bank past a gap: it is cut
        assert_eq!(ram_following(2 << 30, 2 << 30, [(4 << 18, 6 << 18)].into_iter()), ((4 << 18) + (2032 << 8), 4108 << 8));
        // a Tezro's 4 GiB has 16 MiB left, and 4096 MiB reads as 0
        assert_eq!(ram_following(2 << 30, 2 << 30, [(4 << 18, 1 << 18), (5 << 18, 1 << 18)].into_iter()), (0, 0));
        assert_eq!(ram_following(4 << 30, NT_RAM_BYTES, none()), (0, 0));
        // nothing was cut: less RAM than the limit, a fallback for a size that did not answer, a limit at a bank's end
        assert_eq!(ram_following(2 << 30, 2 << 30, none()), (0, 0));
        assert_eq!(ram_following(8 << 30, 256 << 20, none()), (0, 0));
        assert_eq!(ram_following(NT_RAM_BYTES, NT_RAM_BYTES, none()), (0, 0));
        assert_eq!(ram_following(2 << 30, 2 << 30, [(4 << 18, 2032 << 8), (8 << 18, 1 << 18)].into_iter()), (0, 0));
    }

    #[test]
    fn every_slices_copy_of_the_cache_error_pointer_is_kept_from_nt() {
        let (lo, hi) = sn_low_pages(None);
        // IP35's four slices, then IP27's second processor
        for at in [0x8400u32, 0x1_0400, 0x1_8400] {
            assert!((lo..hi).contains(&(at >> 12)), "{at:#x}");
        }
        assert_eq!(sn_low_pages(Some((2, 0x40))), (2, 0x40), "the PROM's range already covers them");
    }

    #[test]
    fn a_reset_vector_stages_temporary_pages_start_past_every_slices_low_memory() {
        assert_eq!(sn_kept_end(0, 4), 0x20);
        assert_eq!(sn_kept_end(0x80, 0x84), 0x84, "a chained stage sits above it");
    }

    #[test]
    fn gaps_are_free_memory_in_arc_numbers() {
        let mut m = MemMap::new();
        m.rebuild(0x8000, RAM_CAP_PAGES, FIXED, None, (0, 0));
        assert_eq!(m.list()[3], Desc { typ: FREE_MEMORY, base: 0x60, pages: 0x7f00 - 0x60 });
        assert_eq!(m.list()[4].typ, FIRMWARE_PERMANENT);
    }

    #[test]
    fn a_loaded_program_splits_the_free_block() {
        let mut m = MemMap::new();
        m.rebuild(0x8000, RAM_CAP_PAGES, FIXED, Some((0x600, 0x700)), (0, 0));
        let t: [u32; 7] = core::array::from_fn(|i| m.list()[i].typ);
        assert_eq!(t, [0, 1, 5, 2, 4, 2, 6]);
        assert_eq!(m.list()[4], Desc { typ: LOADED_PROGRAM, base: 0x600, pages: 0x100 });
    }

    #[test]
    fn ram_past_256_mib_is_not_offered() {
        let mut m = MemMap::new();
        m.rebuild(0x10_0000, RAM_CAP_PAGES, &FIXED[..3], None, (0, 0));
        assert_eq!(m.list().last().unwrap().base + m.list().last().unwrap().pages, RAM_CAP_PAGES);
    }

    #[test]
    fn a_far_block_that_crosses_the_kseg0_boundary_is_parted_there() {
        let mut m = MemMap::new();
        m.rebuild(0x1_0000, 0x1_0000, &FIXED[..3], None, (0x1_0000, 0x3_0000));
        let tail: std::vec::Vec<_> = m.list().iter().rev().take(3).copied().collect();
        assert_eq!(tail[0], Desc { typ: FREE_MEMORY, base: KSEG0_CAP_PAGES + 1, pages: 0x4_0000 - KSEG0_CAP_PAGES - 1 });
        assert_eq!(tail[2], Desc { typ: FREE_MEMORY, base: 0x1_0000, pages: KSEG0_CAP_PAGES - 0x1_0000 });
    }

    #[test]
    fn the_cap_is_a_parameter_and_a_larger_one_describes_more_ram() {
        let mut m = MemMap::new();
        m.rebuild(0x10_0000, KSEG0_CAP_PAGES, &FIXED[..3], None, (0, 0));
        let last = m.list().last().unwrap();
        assert_eq!((last.typ, last.base + last.pages), (FREE_MEMORY, KSEG0_CAP_PAGES));
        m.rebuild(0x10_0000, RAM_CAP_PAGES, &FIXED[..3], None, (0, 0));
        let last = m.list().last().unwrap();
        assert_eq!(last.base + last.pages, RAM_CAP_PAGES, "the default cap is unchanged");
    }

    #[test]
    fn nts_first_nonpaged_pool_leaves_room_to_expand_at_the_limit() {
        // the kernel's defaults: 256 KiB, and 32 KiB for each MiB past the first four, up to 128 MiB in all
        let room = |ram: u64| (128u64 << 20).saturating_sub((256 << 10) + ((ram >> 20) - 4) * (32 << 10));
        assert_eq!((room(4091 << 20), room(4092 << 20)), (32 << 10, 0), "4091 MiB boots, 4092 stops");
        assert!(room(NT_RAM_BYTES) >= 256 << 10);
    }

    #[test]
    fn banks_are_limited_by_their_sum_and_not_by_where_they_sit() {
        let mib = |at: u32, size: u32| (at << 8, size << 8);
        // the Tezro's banks past its first 2560 MiB
        let tezro = [mib(3072, 512), mib(4096, 512), mib(5120, 512)];
        let left = (NT_RAM_BYTES >> 12) as u32 - (2560 << 8);
        assert_eq!(banks_within(tezro.into_iter(), left).collect::<std::vec::Vec<_>>(), [tezro[0], tezro[1], mib(5120, 496)]);
        assert_eq!(banks_within(tezro.into_iter(), 0).count(), 0);
    }

    #[test]
    fn a_further_nodes_ram_is_a_free_block_after_the_second_nodes() {
        let mut m = MemMap::new();
        let node = |k: u32| (k << 20, 0x8000);
        m.rebuild(0x8000, RAM_CAP_PAGES, &FIXED[..3], None, node(1));
        m.add_extra(node(2));
        m.add_extra(node(3));
        m.add_extra((0, 0));
        let last: [Desc; 3] = core::array::from_fn(|i| m.list()[m.list().len() - 3 + i]);
        assert_eq!(last.map(|d| (d.typ, d.base, d.pages)), [(FREE_MEMORY, 1 << 20, 0x8000), (FREE_MEMORY, 2 << 20, 0x8000), (FREE_MEMORY, 3 << 20, 0x8000)]);
        assert_eq!(m.list().len(), 7, "an empty block adds nothing");
    }

    #[test]
    fn ram_above_the_kseg0_boundary_is_a_block_the_loader_cannot_join_to_the_one_below() {
        let mut m = MemMap::new();
        // 8 GiB, everything offered
        m.rebuild(8 << 18, 8 << 18, &FIXED[..3], None, (0, 0));
        assert_eq!(m.list().len(), 6);
        assert_eq!(m.list()[3], Desc { typ: FREE_MEMORY, base: 0x60, pages: KSEG0_CAP_PAGES - 0x60 });
        assert_eq!(m.list()[4], Desc { typ: FIRMWARE_PERMANENT, base: KSEG0_CAP_PAGES, pages: 1 });
        assert_eq!(m.list()[5], Desc { typ: FREE_MEMORY, base: KSEG0_CAP_PAGES + 1, pages: (8 << 18) - KSEG0_CAP_PAGES - 1 });
        assert!(m.list().iter().all(|d| d.base >= KSEG0_CAP_PAGES || d.base + d.pages <= KSEG0_CAP_PAGES), "nothing spans the boundary");
    }

    #[test]
    fn a_loaded_program_below_the_boundary_still_splits_its_block_and_the_upper_block_is_whole() {
        let mut m = MemMap::new();
        m.rebuild(1 << 20, 1 << 20, &FIXED[..3], Some((0x600, 0x700)), (0, 0));
        let t: [(u32, u32, u32); 3] = core::array::from_fn(|i| (m.list()[3 + i].typ, m.list()[3 + i].base, m.list()[3 + i].pages));
        assert_eq!(t, [(FREE_MEMORY, 0x60, 0x600 - 0x60), (LOADED_PROGRAM, 0x600, 0x100), (FREE_MEMORY, 0x700, KSEG0_CAP_PAGES - 0x700)]);
        assert_eq!(m.list().len(), 8);
    }

    #[test]
    fn a_fixed_region_ending_at_the_boundary_leaves_the_upper_block_unsplit() {
        let mut m = MemMap::new();
        m.rebuild(1 << 20, 1 << 20, &[(0, 1, EXCEPTION_BLOCK), (KSEG0_CAP_PAGES - 1, KSEG0_CAP_PAGES, FIRMWARE_PERMANENT)], None, (0, 0));
        assert_eq!(m.list().len(), 4);
        assert_eq!(m.list()[3], Desc { typ: FREE_MEMORY, base: KSEG0_CAP_PAGES, pages: (1 << 20) - KSEG0_CAP_PAGES });
    }

    #[test]
    fn the_described_ram_is_the_proms_size_up_to_the_limit_when_its_top_answers() {
        let gib = 1u64 << 30;
        let asked = core::cell::Cell::new(0);
        assert_eq!(described_ram(8 * gib, 8 * gib, 256 << 20, |top| { asked.set(top); true }), 8 * gib);
        assert_eq!(asked.get(), 8 * gib, "the check reads the top of what it would offer");
        assert_eq!(described_ram(16 * gib, 8 * gib, 256 << 20, |_| true), 8 * gib, "past the limit is cut");
        assert_eq!(described_ram(0x1234_5678, 8 * gib, 256 << 20, |_| true), 0x1234_5000, "whole pages");
    }

    #[test]
    fn a_size_whose_top_does_not_answer_or_that_is_zero_gives_the_fallback() {
        assert_eq!(described_ram(2 << 30, 8 << 30, 256 << 20, |_| false), 256 << 20);
        assert_eq!(described_ram(0, 8 << 30, 256 << 20, |_| panic!("nothing to check")), 256 << 20);
    }

    #[test]
    fn ram_below_the_cap_is_all_described() {
        let mut m = MemMap::new();
        m.rebuild(0x8000, KSEG0_CAP_PAGES, &FIXED[..3], None, (0, 0));
        let last = m.list().last().unwrap();
        assert_eq!(last.base + last.pages, 0x8000);
    }

    #[test]
    fn another_nodes_ram_is_free_memory_after_the_first_nodes() {
        let mut m = MemMap::new();
        m.rebuild(0x8000, RAM_CAP_PAGES, FIXED, None, (0x10_0000, 0x8000));
        assert_eq!(*m.list().last().unwrap(), Desc { typ: FREE_MEMORY, base: 0x10_0000, pages: 0x8000 });
        assert_eq!(m.list().len(), 6);
        m.rebuild(0x8000, RAM_CAP_PAGES, FIXED, None, (0x4000, 0x8000));
        assert_eq!(m.list().len(), 5, "a block that overlaps the first is not offered");
    }

    #[test]
    fn next_walks_the_list_and_refuses_a_foreign_pointer() {
        let mut m = MemMap::new();
        m.rebuild(0x8000, RAM_CAP_PAGES, FIXED, None, (0, 0));
        m.link(0x8000_2000);
        let a = m.next(0);
        assert_eq!(a, m.base);
        assert_eq!(m.next(a), m.base + 12);
        assert_eq!(m.next(a + 1), 0);
        let mut c = a;
        let mut k = 0;
        while c != 0 {
            c = m.next(c);
            k += 1;
        }
        assert_eq!(k, m.list().len());
    }

    /// NT's dump of a list, in pages: what it takes, pages 0 and 1 once more, and the header.
    fn dump(m: &MemMap) -> u32 {
        m.list().iter().filter(|d| d.typ != FIRMWARE_PERMANENT).map(|d| d.pages).sum::<u32>() + 3
    }

    fn whole_views(ram: u32, kept: u32, extra: (u32, u32)) -> MemMap {
        let mut m = MemMap::new();
        m.rebuild(ram, ram, &[(0, 1, EXCEPTION_BLOCK), (1, 2, SYSTEM_PARAMETER_BLOCK), (2, 2 + kept, FIRMWARE_PERMANENT)], None, extra);
        m.fill_last_dump_view();
        m
    }

    #[test]
    fn a_dump_too_large_for_one_view_ends_on_a_whole_four_mib_view() {
        // the Origin 350 through SGI's PROM: 2 GiB less 240 pages and the one at 512 MiB, whose dump came out 786 pages short
        let m = whole_views(512 << 10, 240, (0, 0));
        assert_eq!(dump(&m), 511 << 10);
        let last = m.list().last().unwrap();
        assert_eq!((last.typ, last.base + last.pages), (FREE_MEMORY, (512 << 10) - 786));
        // 1536 MiB in two blocks: only the last one shrinks
        let m = whole_views(1024 << 8, 30, (3 << 18, 512 << 8));
        assert_eq!(dump(&m), 383 << 10);
        assert_eq!(m.list()[m.list().len() - 2].base + m.list()[m.list().len() - 2].pages, 1024 << 8);
    }

    #[test]
    fn only_a_dump_nt_can_save_costs_pages() {
        const TWO_GIB: u32 = 1 << 19;
        const SAVED: u32 = TWO_GIB - 1024;
        // dumps of 0x7FFFF000 and 0x80000000 bytes come under 2 GiB for 4 MiB or less; one page more, or a Tezro's 4080 MiB, does not
        for (pages, left) in [(TWO_GIB - 1, SAVED), (TWO_GIB, SAVED), (TWO_GIB + 1, TWO_GIB + 1), (TWO_GIB + 1023, TWO_GIB + 1023), (4080 << 8, 4080 << 8), ((4080 << 8) - 1, (4080 << 8) - 1)] {
            assert_eq!(dump(&whole_views(pages, 2, (0, 0))), left, "{pages} pages");
        }
    }

    #[test]
    fn a_dump_that_fits_one_view_or_already_ends_on_a_whole_one_keeps_every_page() {
        for (pages, left) in [((256 << 10) - 1, (256 << 10) - 1), (256 << 10, 256 << 10), ((256 << 10) + 1, 256 << 10), (257 << 10, 257 << 10)] {
            // two pages kept here and one at 512 MiB make the dump as long as the RAM
            assert_eq!(dump(&whole_views(pages, 2, (0, 0))), left, "{pages} pages");
        }
        for ram in [128u32 << 8, 256 << 8, 512 << 8, 1024 << 8] {
            assert_eq!(whole_views(ram, 30, (0, 0)).list().last().map(|d| d.base + d.pages), Some(ram));
        }
    }
}
