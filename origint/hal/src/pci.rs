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

/// The virtual pair the kernel leaves to the HAL, in wired entry 4. Entry 3 is the kernel's: its
/// large-page fill for `MmMapVideoDisplay` writes index 3 and would drop the pair.
pub const IO_PAIR_VA: u32 = 0xffff_c000;
pub const IO_ENTRY: u32 = 4;
const PAGE: u32 = 4096;
const ENTRY_G: u64 = 1;
/// Global, valid, dirty, cache algorithm 2 (uncached), and UC = 1 in bits 63:62: the I/O attribute.
const ENTRY_IO: u64 = 0x17 | (1 << 62);

/// Port I/O for stock miniports: two 4 KiB pages of PCI I/O space, wired at `IO_PAIR_VA`.
/// `ScsiPortGetDeviceBase` returns the address `HalTranslateBusAddress` gives when the address
/// space comes back non-zero, so a port is a plain pointer into this pair.
#[derive(Default, Clone, Copy, PartialEq)]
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

    /// Writes the wired entry again, for a processor that started after the pages were set.
    pub fn replay<B: Backend>(&self, b: &mut B, w: &mut Windows) {
        let lo = |pa: u64| ((pa >> 12) << 6) | ENTRY_IO;
        let mut lo_of = [ENTRY_G; 2];
        for (i, page) in self.pages.iter().enumerate() {
            if let Some(page) = page {
                let pa = w.physical(b, *page, Space::Io).expect("a wired page keeps its window");
                lo_of[i] = lo(pa);
            }
        }
        b.tlb_write_indexed(IO_ENTRY, IO_PAIR_VA, lo_of[0], lo_of[1]);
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
/// Bridge small window with the device mark, which the refill extension (`refill`) turns into the
/// I/O attribute: ordinary PTEs cannot reach the window without it.
pub fn translate<B: Backend>(b: &mut B, w: &mut Windows, io: &mut IoPair, interface: u32, bus: u32, addr: u64, space: u32) -> Option<(u64, u32)> {
    match (interface, bus) {
        (INTERNAL, 0) => Some((addr, SPACE_MEMORY)),
        (PCI_BUS, 0) if addr <= u32::MAX as u64 => {
            let addr = addr as u32;
            if space == SPACE_IO {
                io.pointer(b, w, addr).map(|p| (p as u64, SPACE_IO))
            } else {
                w.physical(b, addr, Space::Memory).map(|pa| (pa | crate::refill::DEVICE_MARK, SPACE_MEMORY))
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

// ---- configuration data (HalGetBusData and friends) ----

pub const CONFIG_SIZE: u32 = 256;
const INVALID_VENDOR: u16 = 0xffff;

/// A slot number as NT packs it: device in bits 4:0, function in bits 7:5.
pub fn split_slot(slot: u32) -> (u32, u32) {
    (slot & 31, (slot >> 5) & 7)
}

/// Whether a slot holds a card: the firmware stage's mask says so, and the HAL does not read a
/// slot it did not mark (its configuration read would end in a bus error). Function 0 only: the function stride is not in the
/// Bridge text read (design 4.8), so other functions answer as absent.
fn present<B: Backend>(b: &mut B, p: &Platform, device: u32, function: u32) -> bool {
    if function != 0 || device >= bridge::DEVICES as u32 || p.pci_present & (1 << device) == 0 || (p.board == Board::Origin200 && device == 3) {
        return false;
    }
    rule::cfg32(b, p.bridge_widget, device as u8, 0) as u16 != INVALID_VENDOR
}

/// Reads `buf.len()` bytes of configuration space at `offset`, as `HalGetBusDataByOffset` does:
/// the bytes read, or for a slot with no card 2 bytes of 0xffff when the read starts at offset 0
/// (the "no device here, keep scanning" answer) and otherwise 0. Dword reads only, so the
/// configuration lane rule does not matter.
pub fn config_read<B: Backend>(b: &mut B, p: &Platform, slot: u32, offset: u32, buf: &mut [u8]) -> usize {
    let (device, function) = split_slot(slot);
    if offset >= CONFIG_SIZE {
        return 0;
    }
    if !present(b, p, device, function) {
        if offset == 0 && buf.len() >= 2 {
            buf[..2].copy_from_slice(&INVALID_VENDOR.to_le_bytes());
            return 2;
        }
        return 0;
    }
    let n = buf.len().min((CONFIG_SIZE - offset) as usize);
    let mut at = 0;
    while at < n {
        let pos = offset as usize + at;
        let dword = rule::cfg32(b, p.bridge_widget, device as u8, (pos & !3) as u16).to_le_bytes();
        let from = pos & 3;
        let take = (4 - from).min(n - at);
        buf[at..at + take].copy_from_slice(&dword[from..from + take]);
        at += take;
    }
    n
}

/// Writes configuration space with read-merge-write dwords. The status half of the command
/// dword is written as zero: a one there would clear a status bit.
pub fn config_write<B: Backend>(b: &mut B, p: &Platform, slot: u32, offset: u32, data: &[u8]) -> usize {
    let (device, function) = split_slot(slot);
    if offset >= CONFIG_SIZE || !present(b, p, device, function) {
        return 0;
    }
    let n = data.len().min((CONFIG_SIZE - offset) as usize);
    let mut at = 0;
    while at < n {
        let pos = offset as usize + at;
        let reg = (pos & !3) as u16;
        let from = pos & 3;
        let take = (4 - from).min(n - at);
        let mut dword = rule::cfg32(b, p.bridge_widget, device as u8, reg).to_le_bytes();
        dword[from..from + take].copy_from_slice(&data[at..at + take]);
        let mut v = u32::from_le_bytes(dword);
        if reg == 4 {
            v &= 0xffff;
        }
        rule::set_cfg32(b, p.bridge_widget, device as u8, reg, v);
        at += take;
    }
    n
}

// ---- resource assignment (HalAssignSlotResources) ----

pub const BARS: usize = 6;

/// The bus interrupt level NT sees for a Bridge pin: level 0 means "no interrupt" to stock
/// miniports (ql10wnt refuses an adapter at level 0), so pin n is level n + 1.
pub const fn bus_level(pin: u8) -> u32 {
    pin as u32 + 1
}
const CMD: u16 = 4;
const CMD_IO_MEM_MASTER: u32 = 7;
const INTERRUPT_LINE: u16 = 0x3c;
const COMMAND_ENABLE: u32 = 0x7;

/// The Bridge pin a card's interrupt reaches: INTA at its own device number, INTB at the number
/// with bit 2 flipped (OpenBSD, software expectation); the IOC3's SuperIO pin belongs to it.
/// INTC and INTD are not routed here: `None`.
pub fn interrupt_pin(p: &Platform, device: u8, int_pin: u8) -> Option<u8> {
    if device == p.ioc3_device {
        return Some(p.ioc3_pin);
    }
    match int_pin {
        1 => Some(device),
        2 => Some(device ^ 4),
        _ => None,
    }
}

/// First-fit placement of I/O BARs in the two pages of PCI I/O space the wired pair covers.
pub struct IoPacker {
    base: u32,
    next: [u32; 2],
}

pub const IO_BASE: u32 = 0x0a00_0000;

impl IoPacker {
    pub const fn new(base: u32) -> IoPacker {
        IoPacker { base, next: [base, base + PAGE] }
    }
    pub fn place(&mut self, size: u32) -> Option<u32> {
        if !size.is_power_of_two() || size > PAGE {
            return None;
        }
        (0..2).find_map(|p| {
            let at = self.next[p].div_ceil(size) * size;
            (at + size <= self.base + (p as u32 + 1) * PAGE).then(|| {
                self.next[p] = at + size;
                at
            })
        })
    }
}

/// Bump allocator for PCI memory BARs the firmware did not place, one megabyte window each.
pub struct MemPacker {
    next: u32,
}

pub const MEM_BASE: u32 = 0x0c00_0000;

impl MemPacker {
    pub const fn new() -> MemPacker {
        MemPacker { next: MEM_BASE }
    }
    pub fn place(&mut self, size: u32) -> Option<u32> {
        if !size.is_power_of_two() || size > 1 << 20 {
            return None;
        }
        let at = self.next.div_ceil(size) * size;
        // a range may not straddle a megabyte: it needs one window
        let at = if at >> 20 != (at + size - 1) >> 20 { (at + size) & !(size - 1) } else { at };
        self.next = at + size;
        Some(at)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assigned {
    pub ports: [(u32, u32); BARS],
    pub n_ports: usize,
    pub mems: [(u32, u32); BARS],
    pub n_mems: usize,
    pub pin: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignError {
    NoDevice,
    /// A BAR that does not fit: its index.
    DoesNotFit(usize),
}

/// Sizes the BARs of the card in `slot`, keeps the firmware's memory placements that a window
/// already serves, places the rest, writes the BARs, enables I/O, memory and bus mastering and
/// writes the bus interrupt level (the Bridge pin plus one: miniports read level 0 as "no
/// interrupt") into the Interrupt Line byte so every reader sees one value.
pub fn assign_slot<B: Backend>(b: &mut B, p: &Platform, w: &Windows, io: &mut IoPacker, mem: &mut MemPacker, slot: u32) -> Result<Assigned, AssignError> {
    let (device, function) = split_slot(slot);
    if !present(b, p, device, function) {
        return Err(AssignError::NoDevice);
    }
    let (dev, widget) = (device as u8, p.bridge_widget);
    let cmd = rule::cfg32(b, widget, dev, CMD);
    // decoding off while the BARs are sized
    rule::set_cfg32(b, widget, dev, CMD, cmd & 0xf8);
    let mut out = Assigned { ports: [(0, 0); BARS], n_ports: 0, mems: [(0, 0); BARS], n_mems: 0, pin: None };
    let mut i = 0;
    while i < BARS {
        let reg = 0x10 + 4 * i as u16;
        let orig = rule::cfg32(b, widget, dev, reg);
        rule::set_cfg32(b, widget, dev, reg, 0xffff_ffff);
        let probe = rule::cfg32(b, widget, dev, reg);
        rule::set_cfg32(b, widget, dev, reg, orig);
        let wide = probe & 1 == 0 && (probe >> 1) & 3 == 2;
        if probe == 0 || probe == 0xffff_ffff {
            i += 1;
            continue;
        }
        if probe & 1 != 0 {
            let size = (!(probe & !3 | 0xffff_0000)).wrapping_add(1) & 0xffff;
            let size = if size == 0 { 0x1_0000 } else { size };
            let at = io.place(size).ok_or(AssignError::DoesNotFit(i))?;
            rule::set_cfg32(b, widget, dev, reg, at | 1);
            out.ports[out.n_ports] = (at, size);
            out.n_ports += 1;
        } else {
            let size = (!(probe & !0xf)).wrapping_add(1);
            let old = orig & !0xf;
            let kept = old != 0 && w.find(old, Space::Memory).is_some() && old & (size - 1) == 0 && w.find(old + size - 1, Space::Memory).is_some();
            let at = if kept { old } else { mem.place(size).ok_or(AssignError::DoesNotFit(i))? };
            rule::set_cfg32(b, widget, dev, reg, at | (orig & 0xf));
            if wide {
                rule::set_cfg32(b, widget, dev, reg + 4, 0);
            }
            out.mems[out.n_mems] = (at, size);
            out.n_mems += 1;
        }
        i += if wide { 2 } else { 1 };
    }
    let int_pin = rule::cfg32(b, widget, dev, INTERRUPT_LINE) >> 8 & 0xff;
    out.pin = interrupt_pin(p, dev, int_pin as u8);
    if let Some(pin) = out.pin {
        let v = rule::cfg32(b, widget, dev, INTERRUPT_LINE) & !0xff | bus_level(pin);
        rule::set_cfg32(b, widget, dev, INTERRUPT_LINE, v);
    }
    rule::set_cfg32(b, widget, dev, CMD, (cmd | COMMAND_ENABLE | CMD_IO_MEM_MASTER) & 0xffff);
    Ok(out)
}

/// The `CM_RESOURCE_LIST` for one slot: one full descriptor for the PCI bus, ports, memory and
/// an interrupt (level and vector are the bus level, which `HalGetInterruptVector` translates).
/// Returns the length; `out` must hold [`resource_list_len`] bytes. Addresses are bus relative:
/// the driver translates them.
pub fn encode_resources(a: &Assigned, bus: u32, out: &mut [u8]) -> usize {
    const PCI_BUS: u32 = 5;
    const PORT: u8 = 1;
    const INTERRUPT: u8 = 2;
    const MEMORY: u8 = 3;
    const EXCLUSIVE: u8 = 1;
    const SHARED: u8 = 3;
    let mut words = [0u32; 8 + 4 * (2 * BARS + 1)];
    let mut n = 0;
    let mut put = |v: u32| {
        words[n] = v;
        n += 1;
    };
    put(1); // CM_RESOURCE_LIST.Count
    put(PCI_BUS); // InterfaceType
    put(bus);
    put(0x0001); // PartialResourceList Version 1, Revision 0
    let count = a.n_ports + a.n_mems + a.pin.is_some() as usize;
    put(count as u32);
    // CM_RESOURCE_LIST header above is 5 words; the rest follows as descriptors of 4 words.
    for &(start, len) in &a.ports[..a.n_ports] {
        put(PORT as u32 | (EXCLUSIVE as u32) << 8 | 1 << 16); // flags: CM_RESOURCE_PORT_IO
        put(start);
        put(0);
        put(len);
    }
    for &(start, len) in &a.mems[..a.n_mems] {
        put(MEMORY as u32 | (EXCLUSIVE as u32) << 8); // flags: read/write
        put(start);
        put(0);
        put(len);
    }
    if let Some(pin) = a.pin {
        put(INTERRUPT as u32 | (SHARED as u32) << 8); // level sensitive
        put(bus_level(pin));
        put(bus_level(pin));
        put(1); // affinity: CPU 0
    }
    for (i, w) in words[..n].iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    4 * n
}

pub fn resource_list_len(a: &Assigned) -> usize {
    4 * (5 + 4 * (a.n_ports + a.n_mems + a.pin.is_some() as usize))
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
        assert_eq!((index, hi), (4, 0xffff_c000));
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
        assert_eq!(translate(&mut r, &mut w, &mut io, 5, 0, 0x0860_0000, SPACE_MEMORY), Some((BR + 0x60_0000 + (1 << 35), 0)));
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

    // ---- configuration data and resource assignment ----

    const CFG: u64 = BR + 0x2_0000;

    /// An ISP1040 as the PROM left it at device 0: I/O BAR0 0x08200001 (256 bytes), memory BAR1
    /// 0x08200000 (4 KiB), INTA, command 0.
    fn isp(r: &mut Recorder, device: u64) {
        let c = CFG + device * 0x1000;
        r.regs.insert(c, 0x1020_1077);
        r.regs.insert(c + 4, 0x0200_0000); // status in the upper half
        r.regs.insert(c + 0x10, 0x0820_0001);
        r.masked.insert(c + 0x10, (0xffff_ff00, 1));
        r.regs.insert(c + 0x14, 0x0820_0000);
        r.masked.insert(c + 0x14, (0xffff_f000, 0));
        r.regs.insert(c + 0x3c, 0x0000_0100 | 0x0f);
    }

    #[test]
    fn a_read_returns_the_bytes_of_the_dwords_it_spans() {
        let mut r = prom();
        isp(&mut r, 0);
        let mut b = [0u8; 6];
        assert_eq!(config_read(&mut r, &P, 0, 2, &mut b), 6);
        assert_eq!(b, [0x20, 0x10, 0x00, 0x00, 0x00, 0x02]);
        let mut all = [0u8; 300];
        assert_eq!(config_read(&mut r, &P, 0, 0, &mut all), 256);
        assert_eq!(config_read(&mut r, &P, 0, 256, &mut all), 0);
        assert!(r.io_reads().iter().all(|&(_, bytes)| bytes == 4), "dword reads only");
    }

    #[test]
    fn an_absent_card_answers_vendor_ffff_at_offset_zero_and_nothing_elsewhere() {
        let mut r = prom();
        r.regs.insert(CFG + 0x1000, 0xffff_ffff);
        let mut b = [0u8; 8];
        assert_eq!(config_read(&mut r, &P, 1, 0, &mut b), 2);
        assert_eq!(b[..2], [0xff, 0xff]);
        assert_eq!(config_read(&mut r, &P, 1, 4, &mut b), 0);
        let n = r.ops.len();
        assert_eq!(config_read(&mut r, &P, 3, 0, &mut b), 2, "the placeholder is skipped without a read");
        assert_eq!(config_read(&mut r, &P, 4, 0, &mut b), 2, "so is a slot the firmware did not mark");
        assert_eq!(config_read(&mut r, &P, 9, 0, &mut b), 2);
        assert_eq!(config_read(&mut r, &P, 1 | 1 << 5, 0, &mut b), 2, "function 1 is not read");
        assert_eq!(r.ops.len(), n);
    }

    #[test]
    fn a_write_merges_bytes_and_never_clears_status_bits() {
        let mut r = prom();
        isp(&mut r, 0);
        assert_eq!(config_write(&mut r, &P, 0, 0x3c, &[0x03]), 1);
        assert_eq!(r.regs[&(CFG + 0x3c)], 0x0000_0103);
        assert_eq!(config_write(&mut r, &P, 0, 4, &[0x07]), 1);
        assert_eq!(r.regs[&(CFG + 4)], 0x0000_0007, "status half written as zero");
    }

    #[test]
    fn slots_split_into_device_and_function() {
        assert_eq!(split_slot(2), (2, 0));
        assert_eq!(split_slot(5 | 3 << 5), (5, 3));
    }

    #[test]
    fn interrupt_pins_follow_the_slot_rules() {
        assert_eq!(interrupt_pin(&P, 0, 1), Some(0));
        assert_eq!(interrupt_pin(&P, 1, 1), Some(1));
        assert_eq!(interrupt_pin(&P, 5, 1), Some(5));
        assert_eq!(interrupt_pin(&P, 5, 2), Some(1));
        assert_eq!(interrupt_pin(&P, 6, 2), Some(2));
        assert_eq!(interrupt_pin(&P, 5, 3), None);
        assert_eq!(interrupt_pin(&P, 2, 1), Some(3), "the IOC3 SuperIO pin");
    }

    #[test]
    fn assignment_sizes_places_and_enables_a_scsi_card() {
        let mut r = prom();
        isp(&mut r, 0);
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let a = assign_slot(&mut r, &P, &w, &mut io, &mut mem, 0).unwrap();
        assert_eq!(a.n_ports, 1);
        assert_eq!(a.ports[0], (0x0a00_0000, 0x100));
        assert_eq!(a.n_mems, 1);
        assert_eq!(a.mems[0], (0x0820_0000, 0x1000), "the PROM's memory BAR is in window 0: kept");
        assert_eq!(a.pin, Some(0));
        assert_eq!(r.regs[&(CFG + 0x10)], 0x0a00_0001);
        assert_eq!(r.regs[&(CFG + 0x14)], 0x0820_0000);
        assert_eq!(r.regs[&(CFG + 0x3c)] & 0xff, 1, "the Interrupt Line byte is the bus level, pin 0 plus one");
        assert_eq!(r.regs[&(CFG + 4)] & 7, 7, "I/O, memory and bus master on");
        // decoding was off while the BARs were sized
        let cmd: Vec<u64> = r.io_writes().iter().filter(|w| w.0 == CFG + 4).map(|w| w.2).collect();
        assert_eq!(cmd.first(), Some(&0));
    }

    #[test]
    fn two_cards_share_the_two_io_pages_and_a_nic_still_fits() {
        let mut r = prom();
        isp(&mut r, 0);
        isp(&mut r, 1);
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let a0 = assign_slot(&mut r, &P, &w, &mut io, &mut mem, 0).unwrap();
        let a1 = assign_slot(&mut r, &P, &w, &mut io, &mut mem, 1).unwrap();
        assert_eq!((a0.ports[0].0, a1.ports[0].0), (0x0a00_0000, 0x0a00_0100));
        assert_eq!(io.place(128), Some(0x0a00_0200));
        assert_eq!(a1.pin, Some(1));
    }

    #[test]
    fn a_memory_bar_the_firmware_left_outside_every_window_is_moved() {
        let mut r = prom();
        isp(&mut r, 0);
        r.regs.insert(CFG + 0x14, 0x7000_0000);
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let a = assign_slot(&mut r, &P, &w, &mut io, &mut mem, 0).unwrap();
        assert_eq!(a.mems[0], (MEM_BASE, 0x1000));
    }

    #[test]
    fn an_absent_card_cannot_be_assigned() {
        let mut r = prom();
        r.regs.insert(CFG + 0x4000, 0xffff_ffff);
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        assert_eq!(assign_slot(&mut r, &P, &w, &mut io, &mut mem, 4), Err(AssignError::NoDevice));
    }

    #[test]
    fn the_packers_refuse_what_does_not_fit() {
        let mut io = IoPacker::new(IO_BASE);
        assert_eq!(io.place(4096), Some(IO_BASE));
        assert_eq!(io.place(4096), Some(IO_BASE + 4096));
        assert_eq!(io.place(4), None);
        let mut m = MemPacker::new();
        assert_eq!(m.place(0x1000), Some(MEM_BASE));
        assert_eq!(m.place(1 << 20), Some(MEM_BASE + (1 << 20)));
        assert_eq!(m.place(2 << 20), None);
    }

    #[test]
    fn the_resource_list_has_ports_memory_and_an_interrupt_in_ntdk_layout() {
        let a = Assigned { ports: [(0x0a00_0000, 0x100), (0, 0), (0, 0), (0, 0), (0, 0), (0, 0)], n_ports: 1, mems: [(0x0820_0000, 0x1000), (0, 0), (0, 0), (0, 0), (0, 0), (0, 0)], n_mems: 1, pin: Some(1) };
        let mut out = [0u8; 128];
        let n = encode_resources(&a, 0, &mut out);
        assert_eq!(n, resource_list_len(&a));
        let w: Vec<u32> = out[..n].chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        assert_eq!(&w[..5], &[1, 5, 0, 1, 3], "one full descriptor, PCI bus 0, three partials");
        assert_eq!(&w[5..9], &[0x0001_0101, 0x0a00_0000, 0, 0x100], "port, exclusive, I/O flag");
        assert_eq!(&w[9..13], &[0x0000_0103, 0x0820_0000, 0, 0x1000], "memory");
        assert_eq!(&w[13..17], &[0x0000_0302, 2, 2, 1], "interrupt, shared, level = vector = pin 1 plus one");
    }
}
