//! PCI through the Bridge device windows (design 4.3 and 4.8). A device window is an address
//! selector inside the 16 MiB small window at `widget << 24`: no Hub big window is involved. The
//! HAL keeps a table of the eight windows, and reaches port I/O through two wired TLB pages.
use crate::platform::{Board, Platform};
use ip27hw::map::{self, bridge};
use ip27hw::{rule, Backend};

pub const WINDOWS: usize = 8;
/// Window `n` of a Bridge resets to this PCI megabyte (the PROM's sanity check asserts it).
pub const fn reset_base(slot: usize) -> u16 {
    if slot < 2 { 2 * slot as u16 } else { slot as u16 + 2 }
}
/// Windows 0 and 1 span 2 MiB, the rest 1 MiB.
pub const fn size_mib(slot: usize) -> u16 {
    if slot < 2 { 2 } else { 1 }
}
/// Offset of window `slot` inside the Bridge small window.
pub const fn window_offset(slot: usize) -> u32 {
    let large = if slot < 2 { slot } else { 2 };
    (bridge::WINDOW_BASE as u32) + large as u32 * (2 << 20) + (slot - large) as u32 * (1 << 20)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// PCI address bits 31:20 the window starts at.
    pub base_mib: u16,
    pub memory: bool,
    /// In use: programmed by the firmware or handed out by the allocator.
    pub claimed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Memory,
    Io,
}

pub struct Windows {
    pub widget: u8,
    pub w: [Window; WINDOWS],
}

impl Windows {
    /// Reads the eight Device registers. A window the firmware moved off its reset base is in
    /// use and stays until `HalAssignSlotResources` moves the BARs behind it.
    pub fn from_bridge<B: Backend>(b: &mut B, widget: u8) -> Windows {
        let mut w = [Window { base_mib: 0, memory: true, claimed: false }; WINDOWS];
        for (slot, win) in w.iter_mut().enumerate() {
            let reg = rule::bridge32(b, widget, bridge::device(slot as u8));
            win.base_mib = (reg & bridge::DEV_WINDOW_BASE) as u16;
            win.memory = reg & bridge::DEV_MEMORY_SPACE != 0;
            win.claimed = win.base_mib != reset_base(slot);
        }
        Windows { widget, w }
    }

    pub fn find(&self, addr: u32, space: Space) -> Option<usize> {
        let mib = (addr >> 20) as u16;
        (0..WINDOWS).find(|&s| {
            let w = self.w[s];
            w.claimed && w.memory == (space == Space::Memory) && mib >= w.base_mib && mib < w.base_mib + size_mib(s)
        })
    }

    /// Points a free 1 MiB window at the megabyte holding `addr` and programs it. Windows 0 and
    /// 1 span 2 MiB and are left to the firmware's own use.
    pub fn alloc<B: Backend>(&mut self, b: &mut B, addr: u32, space: Space) -> Option<usize> {
        let slot = (2..WINDOWS).find(|&s| !self.w[s].claimed)?;
        let base = (addr >> 20) as u16;
        self.w[slot] = Window { base_mib: base, memory: space == Space::Memory, claimed: true };
        let reg = bridge::device(slot as u8);
        let old = rule::bridge32(b, self.widget, reg);
        let keep = old & !(bridge::DEV_WINDOW_BASE | bridge::DEV_MEMORY_SPACE);
        let new = keep | base as u32 | if space == Space::Memory { bridge::DEV_MEMORY_SPACE } else { 0 };
        rule::set_bridge32(b, self.widget, reg, new);
        Some(slot)
    }

    /// The window serving `addr`, allocated if need be, and the physical address of `addr` in it.
    pub fn physical<B: Backend>(&mut self, b: &mut B, addr: u32, space: Space) -> Option<u64> {
        let slot = match self.find(addr, space) {
            Some(s) => s,
            None => self.alloc(b, addr, space)?,
        };
        let within = addr - ((self.w[slot].base_mib as u32) << 20);
        Some(map::widget_base(self.widget) + window_offset(slot) as u64 + within as u64)
    }
}

/// The virtual pair the kernel leaves to the HAL, wired entry 3 (entry 4 stays free).
pub const IO_PAIR_VA: u32 = 0xffff_c000;
pub const IO_ENTRY: u32 = 3;
const PAGE: u32 = 4096;
const ENTRY_G: u64 = 1;
/// Global, valid, dirty, cache algorithm 2 (uncached), and UC = 1 in bits 63:62: the I/O attribute.
const ENTRY_IO: u64 = 0x17 | (1 << 62);

/// Port I/O for stock miniports: two 4 KiB pages of PCI I/O space, wired at `IO_PAIR_VA`.
/// `ScsiPortGetDeviceBase` returns the address `HalTranslateBusAddress` gives when the address
/// space comes back non-zero, so a port is a plain pointer into this pair.
#[derive(Default)]
pub struct IoPair {
    pages: [Option<u32>; 2],
}

impl IoPair {
    /// A pointer for PCI I/O address `addr`, wiring a page for it if needed. `None` when both
    /// pages are taken by other 4 KiB pages or no window is free.
    pub fn pointer<B: Backend>(&mut self, b: &mut B, w: &mut Windows, addr: u32) -> Option<u32> {
        let page = addr & !(PAGE - 1);
        let i = match self.pages.iter().position(|p| *p == Some(page)) {
            Some(i) => i,
            None => {
                let i = self.pages.iter().position(|p| p.is_none())?;
                let pa = w.physical(b, page, Space::Io)?;
                self.pages[i] = Some(page);
                self.write(b, w, i, pa);
                i
            }
        };
        Some(IO_PAIR_VA + i as u32 * PAGE + (addr & (PAGE - 1)))
    }

    fn write<B: Backend>(&self, b: &mut B, w: &mut Windows, new: usize, new_pa: u64) {
        let lo = |pa: u64| ((pa >> 12) << 6) | ENTRY_IO;
        let mut lo_of = [ENTRY_G; 2];
        for i in 0..2 {
            if i == new {
                lo_of[i] = lo(new_pa);
            } else if let Some(page) = self.pages[i] {
                let pa = w.physical(b, page, Space::Io).expect("a wired page keeps its window");
                lo_of[i] = lo(pa);
            }
        }
        b.tlb_write_indexed(IO_ENTRY, IO_PAIR_VA, lo_of[0], lo_of[1]);
    }
}

const INTERNAL: u32 = 0;
const PCI_BUS: u32 = 5;
pub const SPACE_MEMORY: u32 = 0;
pub const SPACE_IO: u32 = 1;

/// `HalTranslateBusAddress` for PCI bus 0 and the internal bus. A port address becomes a
/// pointer into the wired pair with address space 1: `ScsiPortGetDeviceBase` returns such a
/// pointer without calling `MmMapIoSpace`. A memory address becomes its physical address in the
/// Bridge small window, which `MmMapIoSpace` cannot reach (attribute 0) until the refill
/// extension of design 4.3(c) exists.
pub fn translate<B: Backend>(b: &mut B, w: &mut Windows, io: &mut IoPair, interface: u32, bus: u32, addr: u64, space: u32) -> Option<(u64, u32)> {
    match (interface, bus) {
        (INTERNAL, 0) => Some((addr, SPACE_MEMORY)),
        (PCI_BUS, 0) if addr <= u32::MAX as u64 => {
            let addr = addr as u32;
            if space == SPACE_IO {
                io.pointer(b, w, addr).map(|p| (p as u64, SPACE_IO))
            } else {
                w.physical(b, addr, Space::Memory).map(|pa| (pa, SPACE_MEMORY))
            }
        }
        _ => None,
    }
}

/// Packs I/O BAR sizes (powers of two up to a page) into the two pages of PCI I/O space starting
/// at `base`, each aligned to its size, first fit. `None` if they do not fit: the caller logs and
/// fails the assignment.
pub fn pack_io_bars(sizes: &[u32], base: u32, out: &mut [u32]) -> Option<()> {
    let mut next = [base, base + PAGE];
    for (k, &size) in sizes.iter().enumerate() {
        if !size.is_power_of_two() || size > PAGE {
            return None;
        }
        let placed = (0..2).find_map(|p| {
            let at = next[p].div_ceil(size) * size;
            (at + size <= base + (p as u32 + 1) * PAGE).then_some((p, at))
        });
        let (p, at) = placed?;
        next[p] = at + size;
        out[k] = at;
    }
    Some(())
}

/// Causes the Bridge raises for an access nobody claims; masked around each probe.
const PCI_ERROR_CAUSES: u32 = 0x3f << 10;
const INT_RESET_PCI_GROUP: u32 = 1;

/// Reads the ID of `device`, or `None` if there is none. Devices 8 to 31 and the Origin 200's
/// placeholder at 3 are not read; an empty slot may raise a PCI error on hardware, so those
/// causes are masked and cleared around the read, as the PROM does (software expectation).
pub fn probe<B: Backend>(b: &mut B, p: &Platform, bridge_enable: u32, device: u32) -> Option<u32> {
    if device >= bridge::DEVICES as u32 || (p.board == Board::Origin200 && device == 3) {
        return None;
    }
    rule::set_bridge32(b, p.bridge_widget, bridge::INT_ENABLE, bridge_enable & !PCI_ERROR_CAUSES);
    let id = rule::cfg32(b, p.bridge_widget, device as u8, 0);
    rule::set_bridge32(b, p.bridge_widget, bridge::INT_RESET, INT_RESET_PCI_GROUP);
    rule::set_bridge32(b, p.bridge_widget, bridge::INT_ENABLE, bridge_enable);
    (id != 0xffff_ffff).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;
    use ip27hw::rec::Recorder;

    const P: Platform = Platform::ORIGIN200;
    const BR: u64 = 0x0800_0000;

    /// The Origin 200 as the PROM leaves it (spike): windows 0 to 2 point at PCI 0x082, 0x084 and
    /// 0x086 megabytes, in memory mode; the rest are at reset.
    fn prom() -> Recorder {
        let mut r = Recorder::new();
        for slot in 0..8usize {
            let base = match slot {
                0 => 0x082,
                1 => 0x084,
                2 => 0x086,
                s => reset_base(s) as u32,
            };
            r.regs.insert(BR + 0x200 + 8 * slot as u64, 0x1000 | base as u64 | 0x1800_0000);
        }
        r
    }

    #[test]
    fn window_offsets_follow_the_two_large_windows() {
        let o: Vec<u32> = (0..8).map(window_offset).collect();
        assert_eq!(o, [0x20_0000, 0x40_0000, 0x60_0000, 0x70_0000, 0x80_0000, 0x90_0000, 0xa0_0000, 0xb0_0000]);
        assert_eq!((0..8).map(reset_base).collect::<Vec<_>>(), [0, 2, 4, 5, 6, 7, 8, 9]);
    }

    #[test]
    fn the_proms_windows_are_in_use_and_the_rest_are_free() {
        let mut r = prom();
        let w = Windows::from_bridge(&mut r, 8);
        assert_eq!(w.w[0], Window { base_mib: 0x82, memory: true, claimed: true });
        assert!(w.w[..3].iter().all(|x| x.claimed));
        assert!(w.w[3..].iter().all(|x| !x.claimed));
        assert_eq!(w.find(0x0820_0100, Space::Memory), Some(0));
        assert_eq!(w.find(0x0860_0000, Space::Memory), Some(2));
        assert_eq!(w.find(0x0830_0000, Space::Memory), Some(0), "window 0 spans 2 MiB");
        assert_eq!(w.find(0x0820_0100, Space::Io), None, "the other space does not match");
    }

    #[test]
    fn an_address_in_a_programmed_window_translates_without_a_write() {
        let mut r = prom();
        let mut w = Windows::from_bridge(&mut r, 8);
        let n = r.ops.len();
        // IOC3 BAR0 0x08600000 is window 2: widget offset 0x600000 (the UART at +0x20178)
        assert_eq!(w.physical(&mut r, 0x0860_0000 + 0x2_0178, Space::Memory), Some(BR + 0x60_0000 + 0x2_0178));
        assert_eq!(r.ops.len(), n);
    }

    #[test]
    fn a_new_range_takes_a_free_window_and_programs_only_its_base_and_space() {
        let mut r = prom();
        let mut w = Windows::from_bridge(&mut r, 8);
        let pa = w.physical(&mut r, 0x0a00_0123, Space::Io).unwrap();
        assert_eq!(pa, BR + 0x70_0000 + 0x123, "window 3");
        let wr = r.io_writes();
        assert_eq!(wr.len(), 1);
        // memory bit cleared, base 0x0a0, the other bits (here the swap and lock bits) untouched
        assert_eq!(wr[0], (BR + 0x200 + 8 * 3, 4, 0x1800_0000 | 0x0a0));
        assert_eq!(w.find(0x0a00_0fff, Space::Io), Some(3));
        assert_eq!(w.find(0x0a00_0fff, Space::Memory), None, "by B7 one card can have a window per space");
        let pa2 = w.physical(&mut r, 0x0a00_0123, Space::Memory).unwrap();
        assert_eq!(pa2, BR + 0x80_0000 + 0x123);
    }

    #[test]
    fn windows_run_out() {
        let mut r = prom();
        let mut w = Windows::from_bridge(&mut r, 8);
        for k in 0..5u32 {
            assert!(w.physical(&mut r, (0x100 + k) << 20, Space::Memory).is_some());
        }
        assert_eq!(w.physical(&mut r, 0x200 << 20, Space::Memory), None);
    }

    #[test]
    fn port_io_goes_through_a_wired_entry_with_the_io_attribute() {
        let mut r = prom();
        let mut w = Windows::from_bridge(&mut r, 8);
        let mut io = IoPair::default();
        let ptr = io.pointer(&mut r, &mut w, 0x0a00_0010).unwrap();
        assert_eq!(ptr, 0xffff_c010);
        let t = r.tlb_writes();
        assert_eq!(t.len(), 1);
        let (index, hi, lo0, lo1) = t[0];
        assert_eq!((index, hi), (3, 0xffff_c000));
        let pa = BR + 0x70_0000;
        assert_eq!(lo0, ((pa >> 12) << 6) | 0x17 | (1 << 62));
        assert_eq!(lo0 >> 62, 1, "UC = 1");
        assert_eq!((lo0 >> 3) & 7, 2, "cache algorithm 2");
        assert_eq!(lo1, 1, "the odd page stays invalid");
        // the same page again: no second TLB write
        assert_eq!(io.pointer(&mut r, &mut w, 0x0a00_0ff0), Some(0xffff_cff0));
        assert_eq!(r.tlb_writes().len(), 1);
    }

    #[test]
    fn a_second_page_takes_the_odd_half_and_keeps_the_first() {
        let mut r = prom();
        let mut w = Windows::from_bridge(&mut r, 8);
        let mut io = IoPair::default();
        io.pointer(&mut r, &mut w, 0x0a00_0000).unwrap();
        assert_eq!(io.pointer(&mut r, &mut w, 0x0a00_1008), Some(0xffff_d008));
        let t = r.tlb_writes();
        assert_eq!(t.len(), 2);
        assert_eq!(t[1].2, t[0].2, "page 0 is rewritten as it was");
        assert_eq!(t[1].3, (((BR + 0x70_1000) >> 12) << 6) | 0x17 | (1 << 62));
        assert_eq!(io.pointer(&mut r, &mut w, 0x0a00_2000), None, "a third page does not fit");
    }

    #[test]
    fn translation_hands_out_pointers_for_ports_and_physical_addresses_for_memory() {
        let mut r = prom();
        let mut w = Windows::from_bridge(&mut r, 8);
        let mut io = IoPair::default();
        assert_eq!(translate(&mut r, &mut w, &mut io, 5, 0, 0x0a00_0040, SPACE_IO), Some((0xffff_c040, 1)));
        assert_eq!(translate(&mut r, &mut w, &mut io, 5, 0, 0x0860_0000, SPACE_MEMORY), Some((BR + 0x60_0000, 0)));
        assert_eq!(translate(&mut r, &mut w, &mut io, 0, 0, 0x0100_0000, SPACE_MEMORY), Some((0x0100_0000, 0)));
        assert_eq!(translate(&mut r, &mut w, &mut io, 5, 1, 0, SPACE_IO), None, "one PCI bus");
        assert_eq!(translate(&mut r, &mut w, &mut io, 1, 0, 0, SPACE_IO), None);
        assert_eq!(translate(&mut r, &mut w, &mut io, 5, 0, 1 << 32, SPACE_MEMORY), None);
    }

    #[test]
    fn the_io_bars_of_two_isps_and_a_nic_pack_into_two_pages() {
        let mut out = [0; 3];
        assert!(pack_io_bars(&[256, 256, 128], 0x0a00_0000, &mut out).is_some());
        assert_eq!(out, [0x0a00_0000, 0x0a00_0100, 0x0a00_0200]);
        let mut out = [0; 3];
        assert!(pack_io_bars(&[4096, 4096, 128], 0x0a00_0000, &mut out).is_none(), "a third page is not there");
        assert!(pack_io_bars(&[8192], 0x0a00_0000, &mut [0]).is_none());
        assert!(pack_io_bars(&[100], 0x0a00_0000, &mut [0]).is_none());
        let mut out = [0; 2];
        assert!(pack_io_bars(&[4096, 128], 0x0a00_0000, &mut out).is_some());
        assert_eq!(out, [0x0a00_0000, 0x0a00_1000]);
    }

    #[test]
    fn a_probe_masks_and_clears_the_pci_errors_around_the_read() {
        let mut r = prom();
        r.regs.insert(BR + 0x2_0000 + 0x1000, 0x1020_1077);
        assert_eq!(probe(&mut r, &P, 0b1011, 1), Some(0x1020_1077));
        let w = r.io_writes();
        assert_eq!(w[0], (BR + 0x108, 4, 0b1011 & !(0x3f << 10)));
        assert_eq!(w[1], (BR + 0x110, 4, 1));
        assert_eq!(w[2], (BR + 0x108, 4, 0b1011));
        assert_eq!(r.io_reads()[0], (BR + 0x2_1000, 4));
    }

    #[test]
    fn an_empty_slot_reads_as_no_device_and_impossible_ones_are_not_touched() {
        let mut r = Recorder::new();
        r.regs.insert(BR + 0x2_0000 + 0x4000, 0xffff_ffff);
        assert_eq!(probe(&mut r, &P, 0, 4), None);
        let n = r.ops.len();
        assert_eq!(probe(&mut r, &P, 0, 3), None, "the placeholder is skipped without a read");
        assert_eq!(probe(&mut r, &P, 0, 9), None);
        assert_eq!(probe(&mut r, &P, 0, 31), None);
        assert_eq!(r.ops.len(), n);
        let o2k = Platform { board: Board::Origin2000, ..P };
        r.regs.insert(BR + 0x2_0000 + 0x3000, 0xffff_ffff);
        assert_eq!(probe(&mut r, &o2k, 0, 3), None);
        assert!(r.ops.len() > n, "only the Origin 200 skips device 3");
    }
}
