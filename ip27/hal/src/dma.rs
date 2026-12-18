//! DMA addresses (design 4.7). The Origin is cache coherent, so there is no cache work here
//! (see `cache::DMA_COHERENCY`); Bridge maps PCI 0x8000_0000 and up to RAM through the 32-bit
//! direct map, whose offset the firmware set.
use mmio::Backend;

use crate::cache::KSEG0;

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

/// Unmapped cached memory is physically contiguous from `va` whatever an MDL says.
fn unmapped_run(va: u32, want: u32) -> Option<(u64, u32)> {
    const KSEG0_END: u64 = KSEG0 as u64 + (1 << 29);
    let end = (va as u64 + want as u64).checked_sub(1)?;
    (KSEG0 as u64..KSEG0_END).contains(&(va as u64)).then_some(())?;
    (end < KSEG0_END).then(|| ((va - KSEG0) as u64, want))
}

/// Maps the run at `va`: through the direct map when the whole physical run is inside it, otherwise
/// through translation entries from `first_entry`, `entries` of which the request holds. `None` when
/// neither reaches (no entries left for it, or `va` is not in the MDL).
pub fn map(m: &Mdl, va: u32, want: u32, direct_reg: u32, first_entry: u32, entries: u32) -> Option<Mapped> {
    map_with(m, va, want, direct_reg, first_entry, entries, false)
}

/// `map` for the crash dump path, whose sense request passes an MDL that does not describe `va`: an unmapped cached
/// address outside the MDL is mapped by the address itself. Only a dump may do this; elsewhere it would hide an overrun.
pub fn map_crash_dump(m: &Mdl, va: u32, want: u32, direct_reg: u32, first_entry: u32, entries: u32) -> Option<Mapped> {
    map_with(m, va, want, direct_reg, first_entry, entries, true)
}

fn map_with(m: &Mdl, va: u32, want: u32, direct_reg: u32, first_entry: u32, entries: u32, dump: bool) -> Option<Mapped> {
    let in_mdl = map_run(m, va, want);
    let (phys, run) = in_mdl.or_else(|| unmapped_run(va, want).filter(|_| dump))?;
    if let (Some(l), Some(_)) = (logical(phys, direct_reg), logical(phys + run as u64 - 1, direct_reg)) {
        return Some(Mapped { pci: l, len: run, entries: None, pages: 0 });
    }
    in_mdl?;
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
    /// Entries the crash dump path reserved (first and count), kept for good.
    pub dump: (u32, u32),
}

impl<T: Copy> Registers<T> {
    /// Reserves up to `wanted` entries for the crash dump path, for good, and returns them as (first, count); the same run
    /// again if the adapter already has one. `None` if there is no run left or the adapter allows none.
    pub fn reserve_for_dump(&mut self, adapter: &mut Adapter, wanted: u32) -> Option<(u32, u32)> {
        let n = wanted.min(adapter.map_registers);
        if n == 0 {
            return None;
        }
        if adapter.dump.1 != 0 {
            return Some((adapter.dump.0, n.min(adapter.dump.1)));
        }
        let first = self.pool.alloc(n)?;
        adapter.dump = (first, n);
        Some((first, n))
    }
}

/// Entries a transfer starting at `first` may use: to the table's end, but under a crash dump only the run it reserved.
pub fn entries_from(first: u32, dump: Option<(u32, u32)>) -> u32 {
    match dump {
        Some((f, n)) if f == first => n,
        Some(_) => 0,
        None => bridge::ATE_ENTRIES - first,
    }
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
    fn outside_a_dump_an_address_the_mdl_does_not_cover_is_refused_even_in_unmapped_memory() {
        // a driver that overruns its buffer must stop the machine, not DMA to whatever lies there
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map(&m, 0x80a3_b000, 0x12, 0, 0, 0), None);
    }

    #[test]
    fn in_a_dump_an_unmapped_address_the_mdl_does_not_cover_is_mapped_by_the_address_itself() {
        // the dump path's sense request: an MDL left over from another buffer, and an address in another page
        let m = mdl(0x8, 0x12, &[0x100]);
        let got = map_crash_dump(&m, 0x80a3_b000, 0x12, 0, 0, 0).unwrap();
        assert_eq!(got, Mapped { pci: 0x80a3_b000, len: 0x12, entries: None, pages: 0 });
    }

    #[test]
    fn an_address_outside_the_mdl_that_is_not_unmapped_memory_is_refused() {
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map_crash_dump(&m, 0x0050_0000, 0x12, 0, 0, 0), None);
        assert_eq!(map_crash_dump(&m, 0xc000_1000, 0x12, 0, 0, 0), None, "mapped kernel space needs its MDL");
    }

    #[test]
    fn an_unmapped_address_outside_the_direct_map_is_refused() {
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map_crash_dump(&m, 0x80a3_b000, 0x12, (1 << 17) | 1, 0, 0), None);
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

    fn adapter(registers: u32) -> Adapter {
        Adapter { magic: ADAPTER_MAGIC, map_registers: registers, held: (0, 0), dump: (0, 0) }
    }

    #[test]
    fn the_dump_path_gets_a_run_no_request_is_given_afterwards() {
        let mut r: Registers<u32> = Registers::new();
        let mut a = adapter(16);
        assert_eq!(r.reserve_for_dump(&mut a, 8), Some((0, 8)));
        assert_eq!(r.request(4, 0), Request::Granted(8), "the reserved entries are not handed out again");
        r.free(8, 4);
        assert_eq!(r.request(128 - 8, 0), Request::Granted(8));
    }

    #[test]
    fn the_dump_path_is_held_to_what_the_adapter_reported() {
        let mut r: Registers<u32> = Registers::new();
        let mut a = adapter(16);
        assert_eq!(r.reserve_for_dump(&mut a, 64), Some((0, 16)));
    }

    #[test]
    fn asking_again_returns_the_same_run() {
        let mut r: Registers<u32> = Registers::new();
        let mut a = adapter(16);
        let first = r.reserve_for_dump(&mut a, 8);
        assert_eq!(r.reserve_for_dump(&mut a, 8), first);
        assert_eq!(r.reserve_for_dump(&mut a, 4), Some((0, 4)), "a smaller ask gets the front of it");
        assert_eq!(r.request(1, 0), Request::Granted(8), "and nothing more was taken");
    }

    #[test]
    fn the_dump_path_gets_nothing_when_no_run_is_free_or_none_was_asked() {
        let mut r: Registers<u32> = Registers::new();
        assert_eq!(r.request(125, 0), Request::Granted(0));
        let mut a = adapter(16);
        assert_eq!(r.reserve_for_dump(&mut a, 8), None);
        assert_eq!(a.dump, (0, 0));
        assert_eq!(r.reserve_for_dump(&mut a, 0), None);
        assert_eq!(r.reserve_for_dump(&mut adapter(0), 8), None);
    }

    #[test]
    fn a_dump_transfer_on_node_1_goes_through_the_registers_reserved_for_the_dump() {
        let (mut r, mut a): (Registers<u32>, _) = (Registers::new(), adapter(16));
        assert_eq!(r.request(3, 0), Request::Granted(0));
        let (first, n) = r.reserve_for_dump(&mut a, 2).unwrap();
        assert_eq!((first, n), (3, 2));
        // a dump's MDL: two pages on node 1, past the direct map
        let m = mdl(0, 0x2000, &[0x10_0004, 0x10_0005]);
        let got = map_crash_dump(&m, 0x0040_0000, 0x2000, 0, first, entries_from(first, Some((first, n)))).unwrap();
        assert_eq!(got, Mapped { pci: bridge::translated_pci(first, 0), len: 0x2000, entries: Some((first, 0)), pages: 2 });
        let mut rec = Recorder::new();
        write_entries(&mut rec, 8, 9, &m, &got);
        let w = rec.io_writes();
        assert_eq!((w.len(), w[0].0, w[1].0), (2, 0x0801_0000 + first as u64 * 8, 0x0801_0000 + (first as u64 + 1) * 8));
    }

    #[test]
    fn a_dump_transfer_longer_than_its_reservation_stops_at_the_reservation() {
        let (mut r, mut a): (Registers<u32>, _) = (Registers::new(), adapter(16));
        assert_eq!(r.request(3, 0), Request::Granted(0));
        let (first, n) = r.reserve_for_dump(&mut a, 2).unwrap();
        let m = mdl(0, 0x4000, &[0x10_0004, 0x10_0005, 0x10_0006, 0x10_0007]);
        let got = map_crash_dump(&m, 0x0040_0000, 0x4000, 0, first, entries_from(first, Some((first, n)))).unwrap();
        assert_eq!((got.len, got.pages), (0x2000, 2));
        // a run that starts beyond the reservation has no entries at all
        assert_eq!(map_crash_dump(&m, 0x0040_2000, 0x2000, 0, first, entries_from(first, Some((first, n)))), None);
    }

    #[test]
    fn the_register_is_read_from_the_bridge() {
        let mut r = Recorder::new();
        r.regs.insert(0x0800_0080, 0x1_0000 | 7);
        assert_eq!(read_direct_map(&mut r, 8), 0x1_0007);
    }

}
