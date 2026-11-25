//! DMA addresses (design 4.7). The Origin is cache coherent, so there is no cache work here
//! (see `cache::DMA_COHERENCY`); Bridge maps PCI 0x8000_0000 and up to RAM through the 32-bit
//! direct map, whose offset the firmware set.
use mmio::Backend;

/// Direct map register fields (Bridge spec Table 36): bit 17 adds 512 MiB when the offset is
/// zero (it resets set); bits 16:0 are the RAM offset in 2 GiB units.
const DIRECT_ADD_512MB: u32 = 1 << 17;
const DIRECT_OFFSET: u32 = 0x1ffff;
const GIB2_SHIFT: u32 = 31;

/// RAM address that PCI address 0x8000_0000 reaches.
pub fn direct_base(reg: u32) -> u64 {
    let off = ((reg & DIRECT_OFFSET) as u64) << GIB2_SHIFT;
    if reg & DIRECT_OFFSET == 0 && reg & DIRECT_ADD_512MB != 0 { off + (512 << 20) } else { off }
}

/// A bus-master address for RAM at physical `p`, or `None` if it is below the direct map's
/// base or more than 2 GiB above it. Scatter/gather and common buffers must stay inside.
pub fn logical(p: u64, direct_reg: u32) -> Option<u32> {
    let rel = p.checked_sub(direct_base(direct_reg))?;
    (rel < 1 << 31).then(|| bridge::PCI_DIRECT_BASE + rel as u32)
}

pub fn read_direct_map<B: Backend>(b: &mut B, widget: u8) -> u32 {
    bridge::bridge32(b, widget, bridge::DIRECT_MAP)
}

/// Writes the entries a translated mapping needs: page `k0 + j` of the MDL into entry `first + j`.
pub fn write_entries<B: mmio::Io>(b: &mut B, bridge_widget: u8, hub_widget: u8, m: &Mdl, mapped: &Mapped) {
    if let Some((first, k0)) = mapped.entries {
        for j in 0..mapped.pages as usize {
            bridge::set_ate(b, bridge_widget, first + j as u32, bridge::ate((m.pages[k0 + j] as u64) << 12, hub_widget));
        }
    }
}

pub fn clear_entries<B: mmio::Io>(b: &mut B, bridge_widget: u8, base: u32, n: u32) {
    for i in base..base + n {
        bridge::set_ate(b, bridge_widget, i, 0);
    }
}

pub use hal_common::dma::{map_registers, map_run, Mdl, PAGE};

/// Map registers are translation entries (`bridge::ATE_ENTRIES`). One request may hold at most this many;
/// an adapter reports no more than this to a driver, which then limits its transfers.
pub const MAX_REQUEST: u32 = 64;

/// Which translation entries are handed out.
pub struct Pool {
    used: [bool; bridge::ATE_ENTRIES as usize],
}

impl Pool {
    pub const fn new() -> Pool {
        Pool { used: [false; bridge::ATE_ENTRIES as usize] }
    }

    /// The first run of `n` free entries, marked used.
    pub fn alloc(&mut self, n: u32) -> Option<u32> {
        let n = n as usize;
        if n == 0 || n > self.used.len() {
            return None;
        }
        let at = (0..=self.used.len() - n).find(|&i| !self.used[i..i + n].iter().any(|&u| u))?;
        self.used[at..at + n].fill(true);
        Some(at as u32)
    }

    pub fn free(&mut self, base: u32, n: u32) {
        let (b, e) = (base as usize, (base + n) as usize);
        if e <= self.used.len() {
            self.used[b..e].fill(false);
        }
    }
}

/// Map registers and the requests waiting for them, oldest first. `T` is what a waiting request needs
/// to start later.
pub struct Registers<T: Copy> {
    pool: Pool,
    waiting: [Option<T>; WAITING],
}

pub const WAITING: usize = 32;

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// A run of entries starting here is the request's.
    Granted(u32),
    Queued,
    /// The queue is full.
    Full,
}

impl<T: Copy> Registers<T> {
    pub const fn new() -> Registers<T> {
        Registers { pool: Pool::new(), waiting: [None; WAITING] }
    }

    /// Entries now if none is waiting ahead (so a stream of small requests cannot starve a large one)
    /// and a run is free, else a place in the queue.
    pub fn request(&mut self, registers: u32, waiter: T) -> Request {
        if self.waiting[0].is_none() {
            if let Some(first) = self.pool.alloc(registers) {
                return Request::Granted(first);
            }
        }
        match self.waiting.iter_mut().find(|w| w.is_none()) {
            Some(slot) => {
                *slot = Some(waiter);
                Request::Queued
            }
            None => Request::Full,
        }
    }

    pub fn free(&mut self, first: u32, n: u32) {
        self.pool.free(first, n);
    }

    /// The oldest waiting request if a run of `needs(request)` entries is free for it, with the run.
    pub fn next_ready(&mut self, needs: impl Fn(&T) -> u32) -> Option<(T, u32)> {
        let w = self.waiting[0]?;
        let first = self.pool.alloc(needs(&w))?;
        self.waiting.copy_within(1.., 0);
        self.waiting[WAITING - 1] = None;
        Some((w, first))
    }
}

/// How one `IoMapTransfer` call is satisfied.
#[derive(Debug, PartialEq, Eq)]
pub struct Mapped {
    /// The bus address the device uses and the bytes it covers from there.
    pub pci: u32,
    pub len: u32,
    /// Translation entries to write for it: the first entry, and the MDL page index of the first page.
    pub entries: Option<(u32, usize)>,
    /// How many entries (pages) it takes.
    pub pages: u32,
}

/// Maps the run at `va`: through the direct map when the whole physical run is inside it, otherwise
/// through translation entries from `first_entry`, `entries` of which the request holds. `None` when
/// neither reaches (no entries left for it).
pub fn map(m: &Mdl, va: u32, want: u32, direct_reg: u32, first_entry: u32, entries: u32) -> Option<Mapped> {
    let (phys, run) = map_run(m, va, want)?;
    if let (Some(l), Some(_)) = (logical(phys, direct_reg), logical(phys + run as u64 - 1, direct_reg)) {
        return Some(Mapped { pci: l, len: run, entries: None, pages: 0 });
    }
    let from_start = va.wrapping_sub(m.start_va);
    let (k0, off) = ((from_start / PAGE) as usize, from_start % PAGE);
    let room = entries.checked_sub(k0 as u32).filter(|&r| r > 0)?;
    let len = want.min(m.byte_count - (from_start - m.byte_offset)).min(room * PAGE - off);
    let pages = (off + len).div_ceil(PAGE);
    Some(Mapped { pci: bridge::translated_pci(first_entry + k0 as u32, off), len, entries: Some((first_entry + k0 as u32, k0)), pages })
}

/// A bus-master adapter. Slave DMA does not exist on the Origin.
#[repr(C)]
pub struct Adapter {
    pub magic: u32,
    pub map_registers: u32,
    /// Entries a `KeepObject` routine holds until `IoFreeAdapterChannel`: first entry and count.
    pub held: (u32, u32),
}

pub const ADAPTER_MAGIC: u32 = 0x4f52_4144; // "ORAD"

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    #[test]
    fn a_page_below_2_gib_is_at_0x80000000_plus_its_address_when_the_offset_is_zero() {
        assert_eq!(logical(0x0010_0000, 0), Some(0x8010_0000));
        assert_eq!(logical(0x7fff_f000, 0), Some(0xffff_f000));
        assert_eq!(logical(0x8000_0000, 0), None);
    }

    #[test]
    fn the_reset_value_adds_512_mib() {
        assert_eq!(direct_base(1 << 17), 512 << 20);
        assert_eq!(logical(0x2000_0000, 1 << 17), Some(0x8000_0000));
        assert_eq!(logical(0x1fff_f000, 1 << 17), None, "RAM below the base is unreachable");
        assert_eq!(logical(0x0010_0000, 1 << 17), None);
    }

    #[test]
    fn a_nonzero_offset_replaces_the_512_mib() {
        assert_eq!(direct_base((1 << 17) | 1), 1 << 31);
        assert_eq!(logical(0x8000_1000, 1), Some(0x8000_1000));
    }

    fn mdl(offset: u32, count: u32, pages: &[u32]) -> Mdl<'_> {
        Mdl { start_va: 0x0040_0000, byte_offset: offset, byte_count: count, pages }
    }

    #[test]
    fn a_run_inside_the_direct_map_needs_no_entries() {
        let m = mdl(0x10, 0x2000, &[0x100, 0x101, 0x102]);
        let got = map(&m, 0x0040_0010, 0x2000, 0, 0, 0).unwrap();
        assert_eq!(got, Mapped { pci: 0x8010_0010, len: 0x2000, entries: None, pages: 0 });
    }

    #[test]
    fn a_page_on_node_1_goes_through_entries_and_the_pages_after_it_follow_in_one_run() {
        // the second page is at 4 GiB, past the direct map's 2 GiB
        let m = mdl(0x800, 0x2000, &[0x100, 0x10_0007, 0x103]);
        let first = map(&m, 0x0040_0800, 0x2000, 0, 6, 18).unwrap();
        assert_eq!(first, Mapped { pci: 0x8010_0800, len: 0x800, entries: None, pages: 0 });
        let later = map(&m, 0x0040_1000, 0x1800, 0, 6, 18).unwrap();
        assert_eq!(later.entries, Some((7, 1)));
        assert_eq!((later.pci, later.len, later.pages), (bridge::translated_pci(7, 0), 0x1800, 2));
    }

    #[test]
    fn a_transfer_longer_than_its_entries_is_cut_short() {
        let m = mdl(0, 0x3000, &[0x10_0000, 0x10_0001, 0x10_0002]);
        let got = map(&m, 0x0040_0000, 0x3000, 0, 0, 2).unwrap();
        assert_eq!((got.len, got.pages), (0x2000, 2));
        assert_eq!(map(&m, 0x0040_2000, 0x1000, 0, 0, 2), None);
    }

    #[test]
    fn entries_are_handed_out_in_runs_and_come_back() {
        let mut p = Pool::new();
        assert_eq!(p.alloc(18), Some(0));
        assert_eq!(p.alloc(18), Some(18));
        p.free(0, 18);
        assert_eq!(p.alloc(4), Some(0));
        assert_eq!(p.alloc(100), None, "no run that long is left");
        assert_eq!(p.alloc(0), None);
        assert_eq!(p.alloc(129), None);
        assert_eq!(p.alloc(bridge::ATE_ENTRIES - 36 - 4), Some(36));
    }

    #[test]
    fn a_request_that_does_not_fit_waits_and_starts_in_order_when_entries_come_back() {
        let mut r: Registers<(u32, u32)> = Registers::new();
        assert_eq!(r.request(100, (1, 100)), Request::Granted(0));
        assert_eq!(r.request(40, (2, 40)), Request::Queued, "only 28 are left");
        assert_eq!(r.request(4, (3, 4)), Request::Queued, "it fits but the larger request is ahead of it");
        assert_eq!(r.next_ready(|w| w.1), None);
        r.free(0, 100);
        assert_eq!(r.next_ready(|w| w.1), Some(((2, 40), 0)));
        assert_eq!(r.next_ready(|w| w.1), Some(((3, 4), 40)));
        assert_eq!(r.next_ready(|w| w.1), None);
        assert_eq!(r.request(1, (4, 1)), Request::Granted(44));
    }

    #[test]
    fn a_full_queue_refuses() {
        let mut r: Registers<u32> = Registers::new();
        assert_eq!(r.request(128, 0), Request::Granted(0));
        for i in 0..WAITING as u32 {
            assert_eq!(r.request(1, i), Request::Queued);
        }
        assert_eq!(r.request(1, 99), Request::Full);
    }

    #[test]
    fn the_entries_a_mapping_needs_are_written_whole() {
        let m = mdl(0, 0x2000, &[0x10_0000, 0x10_0007]);
        let got = map(&m, 0x0040_0000, 0x2000, 0, 3, 8).unwrap();
        let mut r = Recorder::new();
        write_entries(&mut r, 8, 9, &m, &got);
        let w = r.io_writes();
        assert_eq!(w.len(), 2);
        assert_eq!(w[1].0, 0x0801_0000 + 8 * 4);
        let e = bridge::ate(0x1_0000_7000, 9);
        assert_eq!(w[1].2, if bridge::ATE_STORE_REVERSED { e.swap_bytes() } else { e });
        clear_entries(&mut r, 8, 3, 2);
        assert_eq!(r.io_writes().len(), 4);
    }

    #[test]
    fn the_register_is_read_from_the_bridge() {
        let mut r = Recorder::new();
        r.regs.insert(0x0800_0080, 0x1_0000 | 7);
        assert_eq!(read_direct_map(&mut r, 8), 0x1_0007);
    }

}
