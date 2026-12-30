//! Bus-master DMA to memory the heads' 2 GiB direct window does not reach: the run is mapped through the translated window
//! (PCI 0x4000_0000 upward), one translation entry per 4 KiB page. The 32-bit masters on these boards (IOC3, OHCI, ICE1724, the
//! ISP12160) cannot address more than 4 GiB, so a 64-bit direct address would not serve them.
//!
//! The HAL does not know which head a device sits behind, so every head's table gets the same entries. Unknown: the XBridge's real
//! table size (its model holds 512 entries, the PIC's 1024), so an XBridge board is held to 512.
use crate::dma::{transfer_run, Mdl};
use crate::platform::Platform;
use mmio::Io;

pub const XBRIDGE_ENTRIES: u32 = 512;
const MAX_ENTRIES: usize = pic::dma::ATE_ENTRIES as usize;
const PAGE: u64 = 4096;

pub fn entries(p: &Platform) -> u32 {
    if p.board.is_pic() { pic::dma::ATE_ENTRIES } else { XBRIDGE_ENTRIES }
}

#[derive(Clone, Copy)]
struct Run {
    phys: u64,
    pages: u16,
}

/// Which entries are in use, and the runs they were handed out for, each kept at its first entry.
pub struct Table {
    entries: u32,
    used: [u64; MAX_ENTRIES / 64],
    /// What was in use when the crash dump began.
    before_dump: [u64; MAX_ENTRIES / 64],
    runs: [Run; MAX_ENTRIES],
}

/// A run mapped through the table: the bus address of its first byte, the bytes covered (at most what was asked for) and the
/// entries used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    pub logical: u32,
    pub bytes: u32,
    pub first: u32,
    pub pages: u32,
}

impl Table {
    pub const fn new(entries: u32) -> Table {
        Table { entries, used: [0; MAX_ENTRIES / 64], before_dump: [0; MAX_ENTRIES / 64], runs: [Run { phys: 0, pages: 0 }; MAX_ENTRIES] }
    }

    /// Sets how many entries the board's table holds.
    pub fn limit(&mut self, entries: u32) {
        self.entries = entries;
    }

    fn is_used(&self, i: u32) -> bool {
        self.used[i as usize / 64] >> (i % 64) & 1 != 0
    }

    fn set(&mut self, i: u32, on: bool) {
        let bit = 1u64 << (i % 64);
        if on { self.used[i as usize / 64] |= bit } else { self.used[i as usize / 64] &= !bit }
    }

    /// The first `pages` consecutive free entries.
    fn find(&self, pages: u32) -> Option<u32> {
        let mut start = 0;
        while start + pages <= self.entries {
            match (start..start + pages).rev().find(|&i| self.is_used(i)) {
                None => return Some(start),
                Some(busy) => start = busy + 1,
            }
        }
        None
    }

    /// Maps the physical run `phys`, `bytes` long, as far as free entries allow (a driver loops on the length it is given). `None`
    /// when no entry is free.
    pub fn map(&mut self, phys: u64, bytes: u32) -> Option<Mapping> {
        let head = (phys % PAGE) as u32;
        let mut pages = ((head as u64 + bytes as u64).div_ceil(PAGE) as u32).min(self.entries);
        let first = loop {
            if pages == 0 {
                return None;
            }
            match self.find(pages) {
                Some(f) => break f,
                None => pages -= 1,
            }
        };
        (first..first + pages).for_each(|i| self.set(i, true));
        self.runs[first as usize] = Run { phys, pages: pages as u16 };
        let covered = (pages as u64 * PAGE - head as u64).min(bytes as u64) as u32;
        Some(Mapping { logical: pic::dma::translated_pci(first, head), bytes: covered, first, pages })
    }

    /// Frees the run that started at `phys`; the entries it held, or `None` if no such run is mapped.
    pub fn unmap(&mut self, phys: u64) -> Option<(u32, u32)> {
        let first = self.runs.iter().position(|r| r.pages != 0 && r.phys == phys)?;
        let pages = self.runs[first].pages as u32;
        self.runs[first].pages = 0;
        let first = first as u32;
        (first..first + pages).for_each(|i| self.set(i, false));
        Some((first, pages))
    }

    /// The crash dump starts: the entries in use are other masters', which may still be running, and stay.
    pub fn begin_dump(&mut self) {
        self.before_dump = self.used;
    }

    /// Frees every run the dump mapped. It makes one transfer at a time, and its flush names no address (diskdump.sys passes 0 for 0 bytes).
    pub fn unmap_dump(&mut self, mut freed: impl FnMut(u32, u32)) {
        for first in 0..MAX_ENTRIES as u32 {
            let run = self.runs[first as usize];
            if run.pages != 0 && self.before_dump[first as usize / 64] >> (first % 64) & 1 == 0 {
                self.runs[first as usize].pages = 0;
                (first..first + run.pages as u32).for_each(|i| self.set(i, false));
                freed(first, run.pages as u32);
            }
        }
    }

    /// Frees every run mapped for `len` bytes at `va`, giving `freed` the entries of each: NT maps a scattered transfer run by
    /// run and flushes it once.
    pub fn unmap_transfer(&mut self, m: &Mdl, va: u32, len: u32, mut freed: impl FnMut(u32, u32)) {
        let mut at = 0;
        while at < len {
            let Some((phys, n)) = transfer_run(m, va + at, len - at, false) else { break };
            let mut off = 0;
            while off < n {
                let p = phys + off as u64;
                let covered = self.unmap(p).map_or(1, |(first, pages)| {
                    freed(first, pages);
                    pages
                });
                off += covered * PAGE as u32 - (p % PAGE) as u32;
            }
            at += n;
        }
    }
}

/// Writes the entries of `m` (the run began at `phys`, aimed at the Bedrock's crossbar widget `bedrock`) into every head's table.
pub fn program<B: Io>(b: &mut B, p: &Platform, m: &Mapping, phys: u64, bedrock: u8) {
    let base = phys & !(PAGE - 1);
    for i in 0..m.pages {
        write_all(b, p, m.first + i, bridge::ate(base + i as u64 * PAGE, bedrock), pic::dma::ate(base + i as u64 * PAGE, bedrock));
    }
}

/// Clears entries `first` to `first + pages`.
pub fn clear<B: Io>(b: &mut B, p: &Platform, first: u32, pages: u32) {
    for i in first..first + pages {
        write_all(b, p, i, 0, 0);
    }
}

fn write_all<B: Io>(b: &mut B, p: &Platform, index: u32, xbridge: u64, pic_entry: u64) {
    if p.board.is_pic() {
        let pics = p.pics();
        for head in (0..pics.buses()).filter_map(|n| pics.head(n)) {
            head.set_ate(b, index, pic_entry);
            // the read follows the write in order, so the entry is in place before the device is started
            head.read_ate(b, index);
        }
    } else {
        for widget in [p.bridge_widget, p.io_widget] {
            bridge::set_ate(b, widget, index, xbridge);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    #[test]
    fn a_run_takes_one_entry_per_page_it_touches_and_its_address_keeps_the_offset_in_the_page() {
        let mut t = Table::new(512);
        let m = t.map(0x1_8000_0e00, 0x2300).unwrap();
        assert_eq!(m, Mapping { logical: 0x4000_0e00, bytes: 0x2300, first: 0, pages: 4 });
        let n = t.map(0x2_0000_0000, 4096).unwrap();
        assert_eq!((n.first, n.pages, n.logical), (4, 1, 0x4000_4000));
    }

    #[test]
    fn a_run_longer_than_the_free_entries_is_cut_short_not_refused() {
        let mut t = Table::new(8);
        assert_eq!(t.map(0x1_0000_0000, 1 << 20).map(|m| (m.bytes, m.pages)), Some((8 * 4096, 8)));
        assert_eq!(t.map(0x2_0000_0000, 4096), None, "nothing is left");
    }

    #[test]
    fn entries_are_found_again_after_their_run_is_unmapped_and_a_gap_serves_a_smaller_run() {
        let mut t = Table::new(8);
        let a = t.map(0x1_0000_0000, 3 * 4096).unwrap();
        let b = t.map(0x2_0000_0000, 3 * 4096).unwrap();
        assert_eq!((a.first, b.first), (0, 3));
        assert_eq!(t.unmap(0x1_0000_0000), Some((0, 3)));
        assert_eq!(t.unmap(0x1_0000_0000), None, "a run is freed once");
        let c = t.map(0x3_0000_0000, 2 * 4096).unwrap();
        assert_eq!((c.first, c.pages), (0, 2));
        // 1 entry is left in the gap and 2 after b: a 4-page run gets the 2 after b
        let d = t.map(0x4_0000_0000, 4 * 4096).unwrap();
        assert_eq!((d.first, d.pages), (6, 2));
    }

    #[test]
    fn one_flush_gives_back_every_run_of_a_scattered_transfer() {
        let pages: [u32; 40] = core::array::from_fn(|i| 0x9_0000 + 2 * i as u32);
        let m = Mdl { start_va: 0x40_0000, byte_offset: 0x200, byte_count: 39 * 4096, pages: &pages };
        let (mut t, va, len) = (Table::new(64), 0x40_0200, m.byte_count);
        let mut at = 0;
        while at < len {
            let (phys, n) = transfer_run(&m, va + at, len - at, false).unwrap();
            assert_eq!(t.map(phys, n).map(|x| x.bytes), Some(n));
            at += n;
        }
        let mut freed = 0;
        t.unmap_transfer(&m, va, len, |_, n| freed += n);
        assert_eq!(freed, 40);
        assert_eq!(t.find(64), Some(0));
    }

    #[test]
    fn a_dump_past_the_direct_window_never_runs_out_of_entries_and_leaves_the_live_ones() {
        let mut t = Table::new(1024);
        let live = t.map(0x1_0000_0000, 3 * 4096).unwrap();
        t.begin_dump();
        for i in 0..1000 {
            assert_eq!(t.map(0x1_0000_0c00 + i * 0x8000, 0x8000).map(|m| (m.first, m.bytes)), Some((3, 0x8000)), "write {i}");
            let mut freed = std::vec::Vec::new();
            t.unmap_dump(|first, pages| freed.push((first, pages)));
            assert_eq!(freed, [(3, 9)]);
        }
        assert_eq!(t.unmap(0x1_0000_0000), Some((live.first, live.pages)));
    }

    #[test]
    fn an_xbridge_board_writes_each_page_into_both_heads_tables() {
        let p = Platform::ORIGIN300;
        let mut r = Recorder::new();
        let m = Mapping { logical: 0x4000_0000, bytes: 8192, first: 3, pages: 2 };
        program(&mut r, &p, &m, 0x1_8000_0000, 10);
        let w = r.io_writes();
        assert_eq!(w.len(), 4);
        let entry = |page: u64| bridge::ate(page, 10);
        for (k, widget) in [p.bridge_widget, p.io_widget].into_iter().enumerate() {
            let at = |i: u64| bridge::bridge_base(widget) + bridge::ATE_RAM + 8 * i;
            assert!(w.contains(&(at(3), 8, if bridge::ATE_STORE_REVERSED { entry(0x1_8000_0000).swap_bytes() } else { entry(0x1_8000_0000) })), "head {k}");
            assert!(w.iter().any(|&(a, _, _)| a == at(4)), "head {k}");
        }
    }

    #[test]
    fn a_pic_board_writes_every_head_and_reads_the_entry_back() {
        let p = Platform { board: crate::platform::Board::Origin350, bridge_widget: 15, io_widget: 15, ..Platform::ORIGIN300 };
        let mut r = Recorder::new();
        let m = Mapping { logical: 0x4000_0000, bytes: 4096, first: 9, pages: 1 };
        program(&mut r, &p, &m, 0x1_8000_0000, 10);
        let heads = [pic::Head::new(15, 0), pic::Head::new(15, 1)];
        for h in heads {
            assert!(r.io_writes().contains(&(h.base() + pic::dma::ATE_RAM + 72, 8, pic::dma::ate(0x1_8000_0000, 10))));
            assert!(r.io_reads().contains(&(h.base() + pic::dma::ATE_RAM + 72, 8)));
        }
        clear(&mut r, &p, 9, 1);
        assert!(r.io_writes().contains(&(heads[1].base() + pic::dma::ATE_RAM + 72, 8, 0)));
    }
}
