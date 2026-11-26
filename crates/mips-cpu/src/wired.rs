//! The TLB entries a HAL keeps below the random range. Wired is the first index `tlbwr` can pick,
//! so an entry at or above it can be evicted by any refill. [`with_temp_entry`] borrows one for a
//! page operation. The rest is the R10000 family's permanent pair (design 4.3): a 32 MiB pair at a
//! range reserved with `MmMapIoSpace` maps the Bridge small window with the I/O attribute no 32-bit
//! PTE can carry. Entry 4 is the one the kernel leaves.
use crate::{Cp0, Tlb64};

/// Runs `f` with one extra wired entry at the index Wired named, and gives it that index to write.
/// Wired is raised past the index meanwhile and put back after: a refill inside `f` would
/// otherwise evict the entry (9 of 64 Origin 200 boots stopped with bug check 0x50 before this).
pub fn with_temp_entry<C: Cp0, R>(c: &mut C, f: impl FnOnce(&mut C, u32) -> R) -> R {
    let index = c.wired();
    c.set_wired(index + 1);
    let r = f(c, index);
    c.set_wired(index);
    r
}

/// The first index the kernel leaves to the HAL: entries 0 to 3 are the kernel's.
pub const FIRST_ENTRY: u32 = 4;
/// What the kernel sets Wired to on this CPU (observed, build 1381), so the HAL's first entry is the last of them.
pub const KERNEL_WIRED: u32 = 5;
pub const PAGE: u32 = 16 << 20;
pub const PAIR: u32 = 2 * PAGE;
/// PageMask for 16 MiB pages: the pair's span, minus the 8 KiB the register ignores.
pub const MASK_16M: u32 = (PAIR - 1) >> 13 << 13;
/// Global, valid, dirty, cache algorithm 2 (uncached) and UC = 1 in bits 63:62: the I/O attribute.
const ENTRY_IO: u64 = 0x17 | (1 << 62);
const ENTRY_G: u64 = 1;

/// Entries a configuration needs: a Bridge small window is one 16 MiB page and each big-window slice for a BAR
/// larger than a device window (RAD4's BAR2) another, two pages to an entry.
pub const fn pairs(bridges: u32, big_window_bars: u32) -> u32 {
    (bridges + big_window_bars).div_ceil(2)
}

/// Wired after `install`: the kernel's entries and the HAL's pairs.
pub const fn wired_for(bridges: u32, big_window_bars: u32) -> u32 {
    FIRST_ENTRY + pairs(bridges, big_window_bars)
}

/// The pool picks the address, so `reserve` asks for twice the pair, keeps the aligned half and gives the rest back.
pub trait Reserve {
    /// `MmMapIoSpace` of `len` bytes at physical address `pa` (the PTEs it writes are never loaded: the wired
    /// entries cover the range).
    fn map(&mut self, pa: u64, len: u32) -> Option<u32>;
    /// `MmUnmapIoSpace`.
    fn unmap(&mut self, va: u32, len: u32);
}

/// Reserves a pair-aligned range of `PAIR` bytes and frees what it does not keep. `pa` is any 4 KiB-aligned
/// physical address outside RAM.
pub fn reserve<R: Reserve>(r: &mut R, pa: u64) -> Option<u32> {
    reserve_pairs(r, pa, 1)
}

/// The same for `pairs` adjacent pairs, one entry each: the pool is asked for one pair more than is kept.
pub fn reserve_pairs<R: Reserve>(r: &mut R, pa: u64, pairs: u32) -> Option<u32> {
    let len = (pairs + 1) * PAIR - 4096;
    let base = r.map(pa, len)? & !0xfff;
    let aligned = base.next_multiple_of(PAIR);
    if aligned > base {
        r.unmap(base, aligned - base);
    }
    let end = base + len;
    let keep_end = aligned + pairs * PAIR;
    if end > keep_end {
        r.unmap(keep_end, end - keep_end);
    }
    Some(aligned)
}

fn lo(pa: Option<u64>) -> u64 {
    match pa {
        Some(pa) => ((pa >> 12) << 6) | ENTRY_IO,
        None => ENTRY_G,
    }
}

/// Writes this CPU's entries: `pages[i]` is the physical address of the 16 MiB page at `va + i * PAGE`, or
/// none. Wired is raised to cover them if the kernel left less.
pub fn install<B: Cp0 + Tlb64>(b: &mut B, va: u32, pages: &[Option<u64>]) {
    let pairs = pairs(pages.len() as u32, 0) as usize;
    for e in 0..pairs {
        let at = |i: usize| pages.get(i).copied().flatten();
        b.tlb_write_sized(FIRST_ENTRY + e as u32, va + e as u32 * PAIR, MASK_16M, lo(at(2 * e)), lo(at(2 * e + 1)));
    }
    let want = FIRST_ENTRY + pairs as u32;
    if b.wired() < want {
        b.set_wired(want);
    }
}

/// The pointer for physical address `pa` in the page that maps `page_pa`.
pub fn pointer(va: u32, page: usize, page_pa: u64, pa: u64) -> Option<u32> {
    let off = pa.checked_sub(page_pa).filter(|o| *o < PAGE as u64)?;
    Some(va + page as u32 * PAGE + off as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[derive(Default)]
    struct Cpu {
        wired: u32,
        writes: Vec<(u32, u32, u32, u64, u64)>,
    }
    impl Cp0 for Cpu {
        fn status(&mut self) -> u32 {
            0
        }
        fn set_status(&mut self, _: u32) {}
        fn prid(&mut self) -> u32 {
            0
        }
        fn wired(&mut self) -> u32 {
            self.wired
        }
        fn set_wired(&mut self, v: u32) {
            self.wired = v;
        }
        fn entry_hi(&mut self) -> u32 {
            0
        }
        fn count(&mut self) -> u32 {
            0
        }
        fn set_compare(&mut self, _: u32) {}
    }
    impl Tlb64 for Cpu {
        fn tlb_write_sized(&mut self, index: u32, hi: u32, mask: u32, lo0: u64, lo1: u64) {
            self.writes.push((index, hi, mask, lo0, lo1));
        }
    }
    struct Pool {
        next: u32,
        freed: std::vec::Vec<(u32, u32)>,
    }

    impl Reserve for Pool {
        fn map(&mut self, _pa: u64, len: u32) -> Option<u32> {
            let at = self.next;
            self.next = self.next.checked_add(len)?;
            Some(at + 0x400)
        }
        fn unmap(&mut self, va: u32, len: u32) {
            self.freed.push((va, len));
        }
    }

    #[test]
    fn the_range_is_pair_aligned_and_what_is_left_over_goes_back() {
        let mut p = Pool { next: 0xc300_1000, freed: Default::default() };
        let va = reserve(&mut p, 0x0800_0000).unwrap();
        assert_eq!(va % PAIR, 0);
        assert_eq!(va, 0xc400_0000);
        let kept = va..va + PAIR;
        let got = 0xc300_1000u32..0xc300_1000 + 2 * PAIR - 4096;
        let freed: u32 = p.freed.iter().map(|f| f.1).sum();
        assert_eq!(freed + PAIR, 2 * PAIR - 4096, "everything but the pair is returned");
        assert!(p.freed.iter().all(|f| f.0 >= got.start && f.0 + f.1 <= got.end && (f.0 + f.1 <= kept.start || f.0 >= kept.end)));
    }

    #[test]
    fn two_pairs_are_one_aligned_range_of_64_mib() {
        let mut p = Pool { next: 0xc300_1000, freed: Default::default() };
        let va = reserve_pairs(&mut p, 0x0800_0000, 2).unwrap();
        assert_eq!(va % PAIR, 0);
        let freed: u32 = p.freed.iter().map(|f| f.1).sum();
        assert_eq!(freed + 2 * PAIR, 3 * PAIR - 4096, "everything but the two pairs is returned");
        assert!(p.freed.iter().all(|f| f.0 + f.1 <= va || f.0 >= va + 2 * PAIR));
    }

    #[test]
    fn an_aligned_range_keeps_its_head_and_frees_only_the_tail() {
        let mut p = Pool { next: 0xc200_0000 - 0x400, freed: Default::default() };
        let va = reserve(&mut p, 0).unwrap();
        assert_eq!(va, 0xc200_0000);
        assert_eq!(p.freed, [(0xc200_0000 + PAIR, PAIR - 4096)]);
    }

    #[test]
    fn no_room_in_the_pool_is_no_range() {
        let mut p = Pool { next: u32::MAX - 100, freed: Default::default() };
        assert_eq!(reserve(&mut p, 0), None);
        assert!(p.freed.is_empty());
    }

    #[test]
    fn one_bridge_takes_entry_4_and_leaves_wired_at_what_the_kernel_set() {
        let mut r = Cpu { wired: KERNEL_WIRED, ..Default::default() };
        install(&mut r, 0xc400_0000, &[Some(0x0800_0000)]);
        assert_eq!(r.writes.len(), 1);
        assert_eq!(r.writes[0], (4, 0xc400_0000, MASK_16M, (0x0800_0000u64 >> 12 << 6) | ENTRY_IO, ENTRY_G));
        assert_eq!(r.wired, 5);
        assert_eq!(r.wired, wired_for(1, 0));
    }

    #[test]
    fn the_budget_counts_half_a_pair_per_bridge_and_per_big_window_bar() {
        assert_eq!(wired_for(1, 0), 5, "Origin 200");
        assert_eq!(wired_for(1, 1), 5, "Origin 200 with RAD4: BAR2 is the odd page");
        assert_eq!(wired_for(2, 0), 5, "Origin 2000 with a carrier");
        assert_eq!(wired_for(2, 1), 6, "Origin 2000 with a carrier and RAD4");
    }

    #[test]
    fn two_pairs_raise_wired_and_never_write_below_entry_4() {
        let mut r = Cpu { wired: KERNEL_WIRED, ..Default::default() };
        install(&mut r, 0xc400_0000, &[Some(0x0800_0000), Some(0x0c00_0000), Some(0x2_0000_0000)]);
        let w = &r.writes;
        assert_eq!(w.iter().map(|x| x.0).collect::<Vec<_>>(), [4, 5]);
        assert_eq!(w[1].1, 0xc400_0000 + PAIR);
        assert_eq!(r.wired, 6);
    }

    #[test]
    fn a_pointer_names_the_byte_in_its_page_and_refuses_an_address_outside_it() {
        let va = 0xc400_0000;
        assert_eq!(pointer(va, 0, 0x0800_0000, 0x0800_0000 + 0x2_0178), Some(va + 0x2_0178));
        assert_eq!(pointer(va, 1, 0x0c00_0000, 0x0c00_0010), Some(va + PAGE + 0x10));
        assert_eq!(pointer(va, 0, 0x0800_0000, 0x0800_0000 + PAGE as u64), None);
        assert_eq!(pointer(va, 0, 0x0800_0000, 0x07ff_ffff), None);
    }
}
