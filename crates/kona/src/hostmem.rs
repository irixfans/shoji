//! Host memory the pipe reads and writes: the two forms a packet names it in, the map RAM entries behind the mapped form, and a
//! first-fit allocator of pipe-space pages (kona `platforms/ir/non-irix-driver.md` sections 5 and 8; `alloc_gfx_io_space`,
//! `kona_mapram_map` and the senders of the address pairs, established as the 6.5.30m driver's expectation, no hardware read).
use crate::glctx::Addr;
use crate::lanes::Lanes;
use crate::xg;
use mmio::Io;

/// One map RAM page and the unit of every buffer the pipe is given (the 6.5.30m driver writes code 1 entries only).
pub const PAGE: u64 = 0x4000;
/// The second word's low bits for every address: coherent, page-size code 1 (established as sent, effect inferred).
pub const ATTR: u32 = 0x9000;
/// Bit 28 of the first word of the physical form: a frame number, not a map RAM address (inferred from kpm's field name).
pub const PHYSICAL: u32 = 0x1000_0000;
/// The frame number field of a map RAM entry holds 28 bits of 4 KiB frames, so a physical address must be below 2^40.
pub const PHYS_LIMIT: u64 = 1 << 40;

/// The mapped form: `A >> 12` and `(A & 0xfff) | 0x9000`, `A` a pipe-space address. For `DO_IDMA`, `START_SELECTFEED`, `DMAPOOL_SETUP`,
/// a context's save area and the memory swap buffers.
pub const fn mapped(a: u64) -> Addr {
    Addr { hi: (a >> 12) as u32, lo: (a & 0xfff) as u32 | ATTR }
}

/// The physical form: `(pa >> 12) | 0x10000000` and `(pa & 0xfff) | 0x9000`. For the event page and each context's return page, one
/// 16 KiB page reached from one pair.
pub const fn physical(pa: u64) -> Addr {
    Addr { hi: (pa >> 12) as u32 | PHYSICAL, lo: (pa & 0xfff) as u32 | ATTR }
}

/// The pipe-space address of byte `host & 0x3fff` of the run that starts at map RAM entry `first` (`alloc_gfx_io_space`).
pub const fn pipe_addr(first: u32, host: u64) -> u64 {
    ((first as u64) << 14) + (host & (PAGE - 1))
}

/// The offset into a block at physical address `phys` where a 16 KiB-aligned run starts. A block that is `PAGE - 0x1000` bytes longer
/// than the run always holds one, since NT hands out 4 KiB-aligned contiguous memory.
pub const fn align_offset(phys: u64) -> u64 {
    ((phys + PAGE - 1) & !(PAGE - 1)) - phys
}

/// What a block has to be to hold `bytes` at 16 KiB alignment wherever it lands.
pub const fn block_bytes(bytes: u64) -> u64 {
    bytes + PAGE - 0x1000
}

/// Pipe-space pages in use, a bit each, first fit. Only the first `limit` entries are ever handed out: the attach tested no more.
pub struct IoSpace<const W: usize> {
    used: [u64; W],
    limit: u32,
}

impl<const W: usize> IoSpace<W> {
    pub const fn new(limit: u32) -> Self {
        IoSpace { used: [0; W], limit: if limit as usize > W * 64 { (W * 64) as u32 } else { limit } }
    }

    fn get(&self, i: u32) -> bool {
        self.used[i as usize / 64] >> (i % 64) & 1 != 0
    }

    fn set(&mut self, i: u32, on: bool) {
        let m = 1u64 << (i % 64);
        let w = &mut self.used[i as usize / 64];
        *w = if on { *w | m } else { *w & !m };
    }

    /// The first run of `pages` free pages: its first entry index.
    pub fn alloc(&mut self, pages: u32) -> Option<u32> {
        if pages == 0 || pages > self.limit {
            return None;
        }
        let mut run = 0;
        for i in 0..self.limit {
            run = if self.get(i) { 0 } else { run + 1 };
            if run == pages {
                let first = i + 1 - pages;
                (first..=i).for_each(|p| self.set(p, true));
                return Some(first);
            }
        }
        None
    }

    pub fn free(&mut self, first: u32, pages: u32) {
        (first..first.saturating_add(pages).min(self.limit)).for_each(|p| self.set(p, false));
    }

    pub fn in_use(&self) -> u32 {
        self.used.iter().map(|w| w.count_ones()).sum()
    }
}

/// Writes the code 1 entries of a run: entry `first + i` names the 16 KiB at `phys + i * PAGE`. False for a physical address that is not
/// 16 KiB-aligned or does not fit the frame field, with nothing written.
pub fn map_run<B: Io>(b: &mut B, base: u64, lanes: &Lanes, first: u32, phys: u64, pages: u32) -> bool {
    if phys % PAGE != 0 || phys + pages as u64 * PAGE > PHYS_LIMIT {
        return false;
    }
    for i in 0..pages {
        lanes.wr(b, base + xg::MAP_RAM + 4 * (first + i) as u64, xg::map_page(phys + i as u64 * PAGE));
    }
    b.sync();
    true
}

/// Writes a run back to the attach's invalid entries. IRIX's unmap does nothing; an entry the pipe can no longer reach is the safer end for
/// memory that goes back to NT.
pub fn unmap_run<B: Io>(b: &mut B, base: u64, lanes: &Lanes, first: u32, pages: u32) {
    for i in 0..pages {
        lanes.wr(b, base + xg::MAP_RAM + 4 * (first + i) as u64, xg::MAP_INVALID | (first + i));
    }
    b.sync();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    const BASE: u64 = 0x2000_b000_000;

    /// Logs the stores of a straight lane.
    #[derive(Default)]
    struct Log(Vec<(u64, u32)>);

    impl Io for Log {
        fn io_read(&mut self, _pa: u64, _bytes: u8) -> u64 {
            0
        }
        fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
            self.0.push((pa - BASE, v as u32));
        }
        fn sync(&mut self) {}
    }

    #[test]
    fn a_page_aligned_pipe_address_names_the_four_kilobyte_frame_of_its_entry() {
        let a = mapped(pipe_addr(3, 0));
        assert_eq!((a.hi, a.lo), (3 * 4, 0x9000));
        let a = mapped(pipe_addr(3, 0x3fff));
        assert_eq!((a.hi, a.lo), (3 * 4 + 3, 0x9fff));
        let a = mapped(pipe_addr(5, 0x4123));
        assert_eq!((a.hi, a.lo), (5 * 4, 0x9123), "the host address keeps only its offset in a 16 KiB page");
    }

    #[test]
    fn the_physical_form_sets_bit_28_and_keeps_the_frame_number() {
        assert_eq!(physical(0x1_2345_c000), Addr { hi: 0x1000_0000 | 0x1_2345_c, lo: 0x9000 });
        assert_eq!(physical(0x8000_0abc), Addr { hi: 0x1000_0000 | 0x8_0000, lo: 0x9abc });
    }

    #[test]
    fn an_aligned_run_is_found_inside_a_block_of_the_stated_size() {
        for phys in [0x10_0000u64, 0x10_1000, 0x10_2000, 0x10_3000] {
            let off = align_offset(phys);
            assert_eq!((phys + off) % PAGE, 0);
            assert!(off + 0x1_0000 <= block_bytes(0x1_0000), "{phys:#x}");
        }
    }

    #[test]
    fn the_allocator_hands_out_the_first_run_that_fits_and_takes_a_freed_one_back() {
        let mut s = IoSpace::<1>::new(64);
        assert_eq!(s.alloc(4), Some(0));
        assert_eq!(s.alloc(4), Some(4));
        assert_eq!(s.alloc(1), Some(8));
        s.free(4, 4);
        assert_eq!(s.alloc(5), Some(9), "a hole of four does not take five");
        assert_eq!(s.alloc(4), Some(4));
        assert_eq!(s.in_use(), 4 + 4 + 1 + 5);
    }

    #[test]
    fn the_allocator_refuses_what_does_not_fit_below_the_limit() {
        let mut s = IoSpace::<4>::new(8);
        assert_eq!(s.alloc(9), None);
        assert_eq!(s.alloc(0), None);
        assert_eq!(s.alloc(8), Some(0));
        assert_eq!(s.alloc(1), None);
        s.free(0, 100);
        assert_eq!(s.in_use(), 0, "a free past the limit stops at it");
        assert_eq!(IoSpace::<1>::new(1000).alloc(65), None, "the limit never passes the bitmap");
    }

    #[test]
    fn a_run_is_mapped_one_code_1_entry_per_sixteen_kilobytes() {
        let mut log = Log::default();
        assert!(map_run(&mut log, BASE, &Lanes::STRAIGHT, 6, 0x1234_c000, 4));
        let want: Vec<(u64, u32)> = (0..4u64).map(|i| (xg::MAP_RAM + 4 * (6 + i), 0x2000_0000 | ((0x1234_c000 + i * PAGE) >> 14 << 2) as u32)).collect();
        assert_eq!(log.0, want);
        assert_eq!(log.0[0].1, 0x2001_234c);
    }

    #[test]
    fn a_run_that_is_not_aligned_or_passes_the_frame_field_is_not_mapped() {
        let mut log = Log::default();
        assert!(!map_run(&mut log, BASE, &Lanes::STRAIGHT, 0, 0x1234_1000, 1));
        assert!(!map_run(&mut log, BASE, &Lanes::STRAIGHT, 0, PHYS_LIMIT - PAGE, 2));
        assert!(log.0.is_empty());
        assert!(map_run(&mut log, BASE, &Lanes::STRAIGHT, 0, PHYS_LIMIT - PAGE, 1));
        assert_eq!(log.0.len(), 1);
    }

    #[test]
    fn an_unmapped_run_reads_as_the_attachs_invalid_entries() {
        let mut log = Log::default();
        unmap_run(&mut log, BASE, &Lanes::STRAIGHT, 2, 2);
        assert_eq!(log.0.iter().map(|w| w.1).collect::<Vec<_>>(), [0x1000_0002, 0x1000_0003]);
    }
}
