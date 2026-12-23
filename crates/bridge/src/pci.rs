//! PCI through the Bridge device windows (design 4.3 and 4.8). A device window is an address
//! selector inside the 16 MiB small window at `widget << 24`: no Hub big window is involved. The
//! HAL keeps a table of the eight windows; drivers reach them through one wired 16 MiB page
//! ([`mips_cpu::wired`]).
use mips_cpu::wired;
use mmio::Io;

pub use pic::window::Space;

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
    (crate::WINDOW_BASE as u32) + large as u32 * (2 << 20) + (slot - large) as u32 * (1 << 20)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// PCI address bits 31:20 the window starts at.
    pub base_mib: u16,
    pub memory: bool,
    /// In use: programmed by the firmware or handed out by the allocator.
    pub claimed: bool,
}

/// The XBridge's eight windows.
pub struct BridgeWindows {
    pub widget: u8,
    pub w: [Window; WINDOWS],
}

/// One head's device windows: an XBridge's eight or a PIC head's four.
pub enum Windows {
    Bridge(BridgeWindows),
    Pic(pic::window::Windows),
}

impl Windows {
    pub fn from_bridge<B: Io>(b: &mut B, widget: u8) -> Windows {
        Windows::Bridge(BridgeWindows::from_bridge(b, widget))
    }

    pub const fn pic(head: pic::Head) -> Windows {
        Windows::Pic(pic::window::Windows::new(head))
    }

    pub fn find(&self, addr: u32, space: Space) -> Option<usize> {
        match self {
            Windows::Bridge(w) => w.find(addr, space),
            Windows::Pic(w) => w.find(addr, space),
        }
    }

    /// The physical address of `addr` in the window serving it, allocating one if need be.
    pub fn physical<B: Io>(&mut self, b: &mut B, addr: u32, space: Space) -> Option<u64> {
        match self {
            Windows::Bridge(w) => w.physical(b, addr, space),
            Windows::Pic(w) => w.physical(b, addr, space),
        }
    }
}

impl BridgeWindows {
    /// Reads the eight Device registers. A window the firmware moved off its reset base is in
    /// use and stays until `HalAssignSlotResources` moves the BARs behind it.
    pub fn from_bridge<B: Io>(b: &mut B, widget: u8) -> BridgeWindows {
        let mut w = [Window { base_mib: 0, memory: true, claimed: false }; WINDOWS];
        for (slot, win) in w.iter_mut().enumerate() {
            let reg = crate::bridge32(b, widget, crate::device(slot as u8));
            win.base_mib = (reg & crate::DEV_WINDOW_BASE) as u16;
            win.memory = reg & crate::DEV_MEMORY_SPACE != 0;
            win.claimed = win.base_mib != reset_base(slot);
        }
        BridgeWindows { widget, w }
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
    pub fn alloc<B: Io>(&mut self, b: &mut B, addr: u32, space: Space) -> Option<usize> {
        let slot = (2..WINDOWS).find(|&s| !self.w[s].claimed)?;
        let base = (addr >> 20) as u16;
        self.w[slot] = Window { base_mib: base, memory: space == Space::Memory, claimed: true };
        let reg = crate::device(slot as u8);
        let old = crate::bridge32(b, self.widget, reg);
        let keep = old & !(crate::DEV_WINDOW_BASE | crate::DEV_MEMORY_SPACE);
        let new = keep | base as u32 | if space == Space::Memory { crate::DEV_MEMORY_SPACE } else { 0 };
        crate::set_bridge32(b, self.widget, reg, new);
        Some(slot)
    }

    /// The window serving `addr`, allocated if need be, and the physical address of `addr` in it.
    pub fn physical<B: Io>(&mut self, b: &mut B, addr: u32, space: Space) -> Option<u64> {
        let slot = match self.find(addr, space) {
            Some(s) => s,
            None => self.alloc(b, addr, space)?,
        };
        let within = addr - ((self.w[slot].base_mib as u32) << 20);
        Some(crate::bridge_base(self.widget) + window_offset(slot) as u64 + within as u64)
    }
}

/// What the firmware stage found on a Bridge: the widget, which device slots hold a card, and
/// where the IOC3 sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slots {
    pub widget: u8,
    /// `Some`: a head of the PIC at `widget`, whose configuration devices 1 to 4 answer, or the bus behind a bridge on one; `None`: an XBridge.
    pub head: Option<PicBus>,
    /// Bit n set: a card sits in device slot n. The firmware stage probes; the HAL must not, since
    /// an empty slot's configuration read ends in a bus error that NT 4.0's R10000 kernel path
    /// turns into a bug check.
    pub present: u8,
    /// A slot that holds a placeholder, not a card: never read.
    pub skip: Option<u8>,
    pub ioc3_device: u8,
    /// Bridge pin of the IOC3 SuperIO interrupt: 3 on an Origin 200, 4 on a BaseIO.
    pub ioc3_pin: u8,
}

/// Where a PIC board's slots are: a head, and when they are the bus behind a PCI-to-PCI bridge on it, that bridge. Those devices are reached
/// by type-1 cycles through the head and answer by the bridge's mask (devices 0 to 15), not `Slots::present`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PicBus {
    pub head: u8,
    pub behind: Option<pic::behind::Behind>,
    /// The functions 1 to 7 the stage saw answer, byte n for device n + 1 (`pic::block`): the HAL reads no other function, since an
    /// absent one takes a bus error.
    pub functions: u32,
}

impl PicBus {
    pub const fn head(head: u8) -> PicBus {
        PicBus { head, behind: None, functions: 0 }
    }
}

impl Slots {
    /// PCI bus `bus` of a PIC board, `present` marking its occupied devices. No device is the IOC4: it is on bus 0 and an interrupt on a
    /// PIC head never takes the IOC3 rule.
    pub fn pic_bus(pics: &pic::Pics, bus: u8, present: u8, functions: u32) -> Option<Slots> {
        let h = pics.head(bus)?;
        let head = Some(PicBus { functions, ..PicBus::head(h.head) });
        Some(Slots { widget: h.widget, head, present, skip: None, ioc3_device: NO_DEVICE, ioc3_pin: 0 })
    }

    /// The bus behind `behind`'s bridge on head `head` of the PIC board.
    pub fn pic_behind(pics: &pic::Pics, head: u8, behind: pic::behind::Behind) -> Option<Slots> {
        let h = pics.head(head)?;
        let bus = Some(PicBus { head: h.head, behind: Some(behind), functions: 0 });
        Some(Slots { widget: h.widget, head: bus, present: 0, skip: None, ioc3_device: NO_DEVICE, ioc3_pin: 0 })
    }

    /// Whether `device` of an XBridge holds an IOC3: the onboard one, or a card, known by its ID word. Only slots said
    /// to hold a card are read.
    pub fn is_ioc3<B: Io>(&self, b: &mut B, device: u8) -> bool {
        device == self.ioc3_device || self.present >> device & 1 != 0 && self.skip != Some(device) && self.cfg32(b, device, 0) == IOC3_ID
    }

    /// A configuration dword of `device`, function 0.
    pub fn cfg32<B: Io>(&self, b: &mut B, device: u8, reg: u16) -> u32 {
        self.cfg32_fn(b, device, 0, reg)
    }

    pub fn set_cfg32<B: Io>(&self, b: &mut B, device: u8, reg: u16, v: u32) {
        self.set_cfg32_fn(b, device, 0, reg, v)
    }

    /// A dword of function `function`. An XBridge's window has no function stride the HAL knows, so it serves function 0 whatever is asked.
    pub fn cfg32_fn<B: Io>(&self, b: &mut B, device: u8, function: u8, reg: u16) -> u32 {
        match self.head {
            None => crate::cfg32(b, self.widget, device, reg),
            Some(PicBus { head, behind: None, .. }) => pic::Head::new(self.widget, head).cfg_read32(b, device, function, reg),
            Some(PicBus { head, behind: Some(x), .. }) => pic::Head::new(self.widget, head).cfg1_read32(b, x.bus, device, function, reg),
        }
    }

    pub fn set_cfg32_fn<B: Io>(&self, b: &mut B, device: u8, function: u8, reg: u16, v: u32) {
        match self.head {
            None => crate::set_cfg32(b, self.widget, device, reg, v),
            Some(PicBus { head, behind: None, .. }) => pic::Head::new(self.widget, head).cfg_write32(b, device, function, reg, v),
            Some(PicBus { head, behind: Some(x), .. }) => pic::Head::new(self.widget, head).cfg1_write32(b, x.bus, device, function, reg, v),
        }
    }
}

/// Vendor 0x10a9, device 0x0003.
const IOC3_ID: u32 = 0x0003_10a9;
/// A device number no slot has.
const NO_DEVICE: u8 = 0xff;
const PAGE: u32 = 4096;
pub const PCI_BUS: u32 = 5;
const INTERNAL: u32 = 0;
pub const SPACE_MEMORY: u32 = 0;
pub const SPACE_IO: u32 = 1;

/// A memory BAR too big for a Bridge device window, placed in the Bridge's large PCI memory range and reached through a
/// Hub big window (design 4.8): one at most, in a 16 MiB page the HAL wires (`va`, which the planner leaves 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Big {
    pub slot: u32,
    /// The virtual address of the wired page that maps the BAR, for the HAL to fill in.
    pub va: u32,
    /// The BAR's PCI address and size.
    pub pci: u32,
    pub size: u32,
    /// Hub big window entry used, and the physical address of the 16 MiB page that maps the BAR.
    pub window: u32,
    pub io_page: u64,
}

/// BARs from this size up do not fit a device window (1 MiB, 2 MiB for devices 0 and 1).
pub const BIG_MIN: u32 = 2 << 20;
/// The first 16 MiB-aligned PCI address of the large range the HAL places a big BAR at; 16 MiB is the wired page.
pub const BIG_BASE: u32 = 0x3000_0000;
pub const BIG_MAX: u32 = 16 << 20;

/// Where the HAL's wired entry maps the Bridge small window: `va` is the 16 MiB page's virtual address and
/// `small_window` its physical one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SmallWindow {
    pub va: u32,
    pub small_window: u64,
}

impl SmallWindow {
    /// The small window of the PIC that PCI bus `bus` is a head of, given the first PIC's: the second PIC's follows it in the wired
    /// pair, one page on.
    pub fn of_bus(self, pics: &pic::Pics, bus: u8) -> Option<SmallWindow> {
        match (bus / pic::HEADS, pics.head(bus)?) {
            (0, _) => Some(self),
            (_, head) => Some(SmallWindow { va: self.va + wired::PAGE, small_window: pic::Head::new(head.widget, 0).base() }),
        }
    }
}

/// The physical pages of the HAL's wired pair on a PIC board: each PIC's 16 MiB widget window, first PIC first.
pub fn wired_pages(pics: &pic::Pics) -> [Option<u64>; 2] {
    [0, 1].map(|i| pics.widget(i).map(|w| pic::Head::new(w, 0).base()))
}

/// `HalTranslateBusAddress` for PCI bus 0 and the internal bus. A PCI port or memory address becomes a pointer into
/// the wired small window with address space 1: `ScsiPortGetDeviceBase`, `NdisMapIoSpace` and
/// `VideoPortGetDeviceBase` return such a pointer without calling `MmMapIoSpace`. `None` before the HAL has its
/// range.
pub fn translate<B: Io>(b: &mut B, w: &mut Windows, small: Option<SmallWindow>, big: Option<Big>, interface: u32, bus: u32, addr: u64, space: u32) -> Option<(u64, u32)> {
    match (interface, bus) {
        (INTERNAL, 0) => Some((addr, SPACE_MEMORY)),
        (PCI_BUS, 0) if addr <= u32::MAX as u64 => {
            let small = small?;
            if let Some(g) = big.filter(|g| space != SPACE_IO && (g.pci as u64..g.pci as u64 + g.size as u64).contains(&addr)) {
                // the HAL's wired page for the big window
                let pa = g.io_page + (addr as u32 - g.pci) as u64;
                return wired::pointer(small.va, 1, g.io_page, pa).map(|p| (p as u64, SPACE_IO));
            }
            let kind = if space == SPACE_IO { Space::Io } else { Space::Memory };
            let pa = w.physical(b, addr as u32, kind)?;
            wired::pointer(small.va, 0, small.small_window, pa).map(|p| (p as u64, SPACE_IO))
        }
        _ => None,
    }
}

/// Whether `HalTranslateBusAddress` must refuse a PCI address because it is the legacy VGA decode (ports 0x3b0 to 0x3df and
/// 0x1ce, memory 0xa0000 to 0xbffff) and no card on the bus is a VGA controller. Stock `vga.sys` probes those ports on any
/// machine; with no card to decode them the Bridge's read ends in a bus error that bug-checks NT, where the Indy and the O2 answer
/// "no such address".
pub fn vga_absent<B: Io>(b: &mut B, s: &Slots, interface: u32, addr: u64, space: u32) -> bool {
    interface == PCI_BUS && legacy_vga(addr, space) && !has_vga(b, s)
}

/// An address the legacy VGA decodes: ports 0x3b0 to 0x3df and 0x1ce, memory 0xa0000 to 0xbffff.
pub fn legacy_vga(addr: u64, space: u32) -> bool {
    if space == SPACE_IO { (0x3b0..0x3e0).contains(&addr) || (0x1ce..0x1d0).contains(&addr) } else { (0xa_0000..0xc_0000).contains(&addr) }
}

/// Whether a card on the bus is a VGA controller: class 0x0300 is VGA-compatible, 0x0001 the pre-class-code VGA.
pub fn has_vga<B: Io>(b: &mut B, s: &Slots) -> bool {
    (0..crate::DEVICES as u32).any(|d| present(b, s, d, 0) && matches!(s.cfg32(b, d as u8, 8) >> 16, 0x0300 | 0x0001))
}

/// The ISA bus interface type: a miniport that asks for legacy ports and memory (the CD's `cirrus.sys` and `vga.sys` do) names it.
pub const ISA: u32 = 1;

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
/// slot it did not mark (its configuration read would end in a bus error). A PIC head's functions sit 0x100 apart and are read only
/// when the stage recorded them (`PicBus::functions`); an XBridge's function stride is not in the Bridge text read (design 4.8), so its
/// other functions answer as absent, and so do the ones behind a bridge.
fn present<B: Io>(b: &mut B, s: &Slots, device: u32, function: u32) -> bool {
    let marked = match s.head {
        Some(PicBus { behind: Some(x), .. }) => device < pic::behind::DEVICES as u32 && x.answers(device as u8),
        _ => device < crate::DEVICES as u32 && s.present & (1 << device) != 0,
    };
    if !marked || s.skip == Some(device as u8) || (function != 0 && s.head.is_none()) {
        return false;
    }
    if s.cfg32(b, device as u8, 0) as u16 == INVALID_VENDOR {
        return false;
    }
    function == 0
        || matches!(s.head, Some(PicBus { behind: None, functions, .. })
            if (1..8).contains(&function) && (1..=4).contains(&device) && functions >> (8 * (device - 1) + function) & 1 != 0)
}

/// Reads `buf.len()` bytes of configuration space at `offset`, as `HalGetBusDataByOffset` does:
/// the bytes read, or for a slot with no card 2 bytes of 0xffff when the read starts at offset 0
/// (the "no device here, keep scanning" answer) and otherwise 0. Dword reads only, so the
/// configuration lane rule does not matter.
pub fn config_read<B: Io>(b: &mut B, s: &Slots, slot: u32, offset: u32, buf: &mut [u8]) -> usize {
    let (device, function) = split_slot(slot);
    if offset >= CONFIG_SIZE {
        return 0;
    }
    if !present(b, s, device, function) {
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
        let dword = s.cfg32_fn(b, device as u8, function as u8, (pos & !3) as u16).to_le_bytes();
        let from = pos & 3;
        let take = (4 - from).min(n - at);
        buf[at..at + take].copy_from_slice(&dword[from..from + take]);
        at += take;
    }
    n
}

/// Writes configuration space with read-merge-write dwords. The status half of the command
/// dword is written as zero: a one there would clear a status bit.
pub fn config_write<B: Io>(b: &mut B, s: &Slots, slot: u32, offset: u32, data: &[u8]) -> usize {
    let (device, function) = split_slot(slot);
    if offset >= CONFIG_SIZE || !present(b, s, device, function) {
        return 0;
    }
    let n = data.len().min((CONFIG_SIZE - offset) as usize);
    let mut at = 0;
    while at < n {
        let pos = offset as usize + at;
        let reg = (pos & !3) as u16;
        let from = pos & 3;
        let take = (4 - from).min(n - at);
        let mut dword = s.cfg32_fn(b, device as u8, function as u8, reg).to_le_bytes();
        dword[from..from + take].copy_from_slice(&data[at..at + take]);
        let mut v = u32::from_le_bytes(dword);
        if reg == 4 {
            v &= 0xffff;
        }
        s.set_cfg32_fn(b, device as u8, function as u8, reg, v);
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
pub fn interrupt_pin(s: &Slots, device: u8, int_pin: u8) -> Option<u8> {
    if let Some(PicBus { behind: Some(x), .. }) = s.head {
        // the bridge passes the pin on as INT(x + device) mod 4 of its own device
        return (x.answers(device) && (1..=4).contains(&int_pin)).then(|| pic::behind::pin_of(x.bridge, device, int_pin - 1));
    }
    if s.head.is_some() {
        // a PIC routes all four, and the IOC4 has no pin of its own
        return (pic::cfg::answers(device) && (1..=4).contains(&int_pin)).then(|| pic::irq::pin_of(device, int_pin - 1));
    }
    if device == s.ioc3_device {
        return Some(s.ioc3_pin);
    }
    match int_pin {
        1 => Some(device),
        2 => Some(device ^ 4),
        _ => None,
    }
}

/// The Octane's PCI module and one-slot adapter: INTA and INTC at input d, INTB and INTD at d ^ 4 (the IRIX kernel's
/// `pcibr_intr_bits`, chips `devices/octane-pci-module`; the board's own traces are unknown, so a software expectation).
pub fn octane_module_pin(_: &Slots, device: u8, int_pin: u8) -> Option<u8> {
    match int_pin {
        1 | 3 => Some(device),
        2 | 4 => Some(device ^ 4),
        _ => None,
    }
}

/// The Fuel's head E: devices 1 and 2 only, INTA and INTC at input d, INTB and INTD at d ^ 4 (OpenBSD's xbridge
/// and Linux, a software expectation).
pub fn fuel_head_e_pin(_: &Slots, device: u8, int_pin: u8) -> Option<u8> {
    if !(1..=2).contains(&device) {
        return None;
    }
    match int_pin {
        1 | 3 => Some(device),
        2 | 4 => Some(device ^ 4),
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
    /// The last address it may hand out; a bridge's window ends there.
    limit: u32,
}

pub const MEM_BASE: u32 = 0x0c00_0000;

impl MemPacker {
    pub const fn new() -> MemPacker {
        MemPacker::within(MEM_BASE, u32::MAX)
    }
    /// A packer for the range `base` to `limit` inclusive.
    pub const fn within(base: u32, limit: u32) -> MemPacker {
        MemPacker { next: base, limit }
    }
    pub fn place(&mut self, size: u32) -> Option<u32> {
        if !size.is_power_of_two() || size > 1 << 20 {
            return None;
        }
        let at = self.next.div_ceil(size) * size;
        // a range may not straddle a megabyte: it needs one window
        let at = if at >> 20 != (at + size - 1) >> 20 { (at + size) & !(size - 1) } else { at };
        if at.checked_add(size - 1)? > self.limit {
            return None;
        }
        self.next = at + size;
        Some(at)
    }
}

/// Finds the first memory BAR of a present card that no device window can hold (2 to 16 MiB), writes it at
/// `BIG_BASE` and aims Hub big window `FIRST` at the slice of the Bridge's large range that holds it. The BAR's
/// decode is off while it moves; `assign_slot` turns it on. A VGA-class card is passed over while any other card
/// has such a BAR: the single window is the other card's only way in, the VGA works through legacy ranges.
pub fn plan_big<B: Io>(b: &mut B, s: &Slots) -> Option<Big> {
    if s.head.is_some() {
        return None;
    }
    [false, true].into_iter().find_map(|vga_too| plan_big_pass(b, s, vga_too))
}

fn plan_big_pass<B: Io>(b: &mut B, s: &Slots, vga_too: bool) -> Option<Big> {
    for device in 0..crate::DEVICES as u32 {
        if !present(b, s, device, 0) || (!vga_too && matches!(s.cfg32(b, device as u8, 8) >> 16, 0x0300 | 0x0001)) {
            continue;
        }
        let (dev, widget) = (device as u8, s.widget);
        let cmd = crate::cfg32(b, widget, dev, CMD);
        crate::set_cfg32(b, widget, dev, CMD, cmd & 0xf8);
        let mut i = 0;
        while i < BARS {
            let reg = 0x10 + 4 * i as u16;
            let orig = crate::cfg32(b, widget, dev, reg);
            crate::set_cfg32(b, widget, dev, reg, 0xffff_ffff);
            let probe = crate::cfg32(b, widget, dev, reg);
            crate::set_cfg32(b, widget, dev, reg, orig);
            let wide = probe & 1 == 0 && (probe >> 1) & 3 == 2;
            if probe & 1 == 0 && probe != 0 && probe != 0xffff_ffff {
                let size = (!(probe & !0xf)).wrapping_add(1);
                if (BIG_MIN..=BIG_MAX).contains(&size) && size.is_power_of_two() {
                    crate::set_cfg32(b, widget, dev, reg, BIG_BASE | (orig & 0xf));
                    if wide {
                        crate::set_cfg32(b, widget, dev, reg + 4, 0);
                    }
                    let n = hub::big::FIRST;
                    hub::big::aim(b, n, widget, hub::big::bridge_slice(BIG_BASE));
                    crate::set_cfg32(b, widget, dev, CMD, cmd);
                    return Some(Big { slot: device, va: 0, pci: BIG_BASE, size, window: n, io_page: hub::big::io_address(n, BIG_BASE) });
                }
            }
            i += if wide { 2 } else { 1 };
        }
        crate::set_cfg32(b, widget, dev, CMD, cmd);
    }
    None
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
pub fn assign_slot<B: Io>(b: &mut B, s: &Slots, w: &Windows, big: Option<Big>, io: &mut IoPacker, mem: &mut MemPacker, slot: u32) -> Result<Assigned, AssignError> {
    assign_slot_routed(b, s, w, big, io, mem, slot, interrupt_pin)
}

/// Vendor and device ID of the Cirrus Logic CL-GD5446 (QEMU's `cirrus-vga`).
const CIRRUS_GD5446: u32 = 0x00b8_1013;

/// A BAR the HAL does not assign. The CL-GD5446's BAR1 (config 0x14) holds its VGA registers at offsets 0 to 0x1f (the port minus
/// 0x3c0) and its BitBLT registers from 0x100 (Technical Reference Manual, 9.2.1.3 and 9.2.3), but the CD's `cirrus.sys` on a PCI
/// bus reads them at BAR1 plus the port. With no second range it keeps the legacy ports 0x3b0 to 0x3df, which the card decodes.
fn left_unassigned(id: u32, reg: u16) -> bool {
    id == CIRRUS_GD5446 && reg == 0x14
}

/// `assign_slot` with the board's own rule for the Bridge pin of a card's interrupt.
pub fn assign_slot_routed<B: Io>(
    b: &mut B, s: &Slots, w: &Windows, big: Option<Big>, io: &mut IoPacker, mem: &mut MemPacker, slot: u32, route: fn(&Slots, u8, u8) -> Option<u8>,
) -> Result<Assigned, AssignError> {
    let (device, function) = split_slot(slot);
    if !present(b, s, device, function) {
        return Err(AssignError::NoDevice);
    }
    let (dev, func) = (device as u8, function as u8);
    let cmd = s.cfg32_fn(b, dev, func, CMD);
    // decoding off while the BARs are sized
    s.set_cfg32_fn(b, dev, func, CMD, cmd & 0xf8);
    let mut out = Assigned { ports: [(0, 0); BARS], n_ports: 0, mems: [(0, 0); BARS], n_mems: 0, pin: None };
    let id = s.cfg32_fn(b, dev, func, 0);
    let mut i = 0;
    while i < BARS {
        let reg = 0x10 + 4 * i as u16;
        let orig = s.cfg32_fn(b, dev, func, reg);
        s.set_cfg32_fn(b, dev, func, reg, 0xffff_ffff);
        let probe = s.cfg32_fn(b, dev, func, reg);
        s.set_cfg32_fn(b, dev, func, reg, orig);
        let wide = probe & 1 == 0 && (probe >> 1) & 3 == 2;
        if probe == 0 || probe == 0xffff_ffff || left_unassigned(id, reg) {
            i += 1;
            continue;
        }
        if probe & 1 != 0 {
            let size = (!(probe & !3 | 0xffff_0000)).wrapping_add(1) & 0xffff;
            let size = if size == 0 { 0x1_0000 } else { size };
            let at = io.place(size).ok_or(AssignError::DoesNotFit(i))?;
            s.set_cfg32_fn(b, dev, func, reg, at | 1);
            out.ports[out.n_ports] = (at, size);
            out.n_ports += 1;
        } else {
            let size = (!(probe & !0xf)).wrapping_add(1);
            let old = orig & !0xf;
            let in_big = big.is_some_and(|g| g.slot == slot && g.pci == old && g.size == size);
            // a PIC head's window table starts empty, so a BAR its stage placed is served by a window on first use, not before
            let staged = s.head.is_some() && pic::cfg::onboard_bar(id).is_some_and(|o| o.reg == reg && o.addr == old);
            let kept = in_big || old != 0 && old & (size - 1) == 0 && (staged || w.find(old, Space::Memory).is_some() && w.find(old + size - 1, Space::Memory).is_some());
            let at = if kept { old } else { mem.place(size).ok_or(AssignError::DoesNotFit(i))? };
            s.set_cfg32_fn(b, dev, func, reg, at | (orig & 0xf));
            if wide {
                s.set_cfg32_fn(b, dev, func, reg + 4, 0);
            }
            // a big BAR is served by one wired page: report what a driver can map
            out.mems[out.n_mems] = (at, if in_big { size.min(wired::PAGE) } else { size });
            out.n_mems += 1;
        }
        i += if wide { 2 } else { 1 };
    }
    let int_pin = s.cfg32_fn(b, dev, func, INTERRUPT_LINE) >> 8 & 0xff;
    out.pin = route(s, dev, int_pin as u8);
    if let Some(pin) = out.pin {
        let v = s.cfg32_fn(b, dev, func, INTERRUPT_LINE) & !0xff | bus_level(pin);
        s.set_cfg32_fn(b, dev, func, INTERRUPT_LINE, v);
    }
    s.set_cfg32_fn(b, dev, func, CMD, (cmd | COMMAND_ENABLE | CMD_IO_MEM_MASTER) & 0xffff);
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

/// What firmware does for a card whose driver never asks the HAL for resources (an IOC3 under `ioc3kbd`): BAR0 at `pci`, memory
/// decode and bus mastering on, and the device's window pointed at `pci`'s megabyte, so the HAL finds it already served.
pub fn place_bar0<B: Io>(b: &mut B, widget: u8, device: u8, pci: u32) {
    crate::set_cfg32(b, widget, device, 0x10, pci);
    crate::set_cfg32(b, widget, device, CMD, 0x6);
    let reg = crate::device(device);
    let old = crate::bridge32(b, widget, reg);
    let keep = old & !(crate::DEV_WINDOW_BASE | crate::DEV_MEMORY_SPACE);
    crate::set_bridge32(b, widget, reg, keep | crate::DEV_MEMORY_SPACE | pci >> 20);
}

// The spike model swaps the Bridge's words, which these register values do not expect.
#[cfg(all(test, not(feature = "spike-model")))]
mod tests {
    use super::*;
    use std::vec::Vec;
    use mmio::rec::Recorder;

    /// The Origin 200: cards in slots 0 to 2, a placeholder in slot 3, the IOC3 at device 2 on pin 3.
    const P: Slots = Slots { widget: 8, head: None, present: 0b111, skip: Some(3), ioc3_device: 2, ioc3_pin: 3 };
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
        let w = BridgeWindows::from_bridge(&mut r, 8);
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
    fn a_placed_card_is_reached_through_its_window_with_no_further_writes() {
        // the Origin 2000's carrier, widget 12: an IOC3 at device 2, BAR0 and decode as reset, window 2 at its reset base
        const CR: u64 = 0x0c00_0000;
        let mut r = Recorder::new();
        r.regs.insert(CR + 0x200 + 8 * 2, 0x1800_0004);
        place_bar0(&mut r, 12, 2, 0x1000_0000);
        assert_eq!(r.regs[&(CR + 0x2_0000 + 2 * 0x1000 + 0x10)], 0x1000_0000);
        assert_eq!(r.regs[&(CR + 0x2_0000 + 2 * 0x1000 + 4)], 0x6);
        assert_eq!(r.regs[&(CR + 0x200 + 8 * 2)], 0x1800_1100, "memory space, megabyte 0x100, the other bits kept");
        let mut w = Windows::from_bridge(&mut r, 12);
        let n = r.ops.len();
        assert_eq!(w.physical(&mut r, 0x1000_0000 + 0x8_0000, Space::Memory), Some(CR + 0x60_0000 + 0x8_0000));
        assert_eq!(r.ops.len(), n, "the HAL finds the window the stage programmed");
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

    const SMALL: SmallWindow = SmallWindow { va: 0xc400_0000, small_window: BR };

    #[test]
    fn translation_hands_out_pointers_into_the_wired_window_with_address_space_1() {
        let mut r = prom();
        let mut w = Windows::from_bridge(&mut r, 8);
        let t = |r: &mut Recorder, w: &mut Windows, i, bus, a, sp| translate(r, w, Some(SMALL), None, i, bus, a, sp);
        // a port in a new window 3, a memory address in the PROM's window 2: the same space, the same pointer base
        assert_eq!(t(&mut r, &mut w, 5, 0, 0x0a00_0040, SPACE_IO), Some((0xc400_0000 + 0x70_0040, 1)));
        assert_eq!(t(&mut r, &mut w, 5, 0, 0x0860_0000, SPACE_MEMORY), Some((0xc400_0000 + 0x60_0000, 1)));
        assert_eq!(t(&mut r, &mut w, 0, 0, 0x0100_0000, SPACE_MEMORY), Some((0x0100_0000, 0)), "the internal bus is unchanged");
        assert_eq!(t(&mut r, &mut w, 5, 1, 0, SPACE_IO), None, "one PCI bus");
        assert_eq!(t(&mut r, &mut w, 1, 0, 0, SPACE_IO), None);
        assert_eq!(t(&mut r, &mut w, 5, 0, 1 << 32, SPACE_MEMORY), None);
        assert!(r.tlb_writes().is_empty(), "the entries are written at start-up, never by a translation");
    }

    /// Slot 5 holding a card of PCI class `class` (the dword at offset 8 is class, subclass, interface, revision).
    fn card_5(r: &mut Recorder, class: u32) {
        r.regs.insert(CFG + 5 * 0x1000, 0x0104_12d1);
        r.regs.insert(CFG + 5 * 0x1000 + 8, (class << 8).into());
    }

    #[test]
    fn the_legacy_vga_ranges_are_refused_unless_a_vga_class_card_is_there() {
        let s = Slots { present: 0b10_0111, ..P };
        let refused = |r: &mut Recorder, a, sp| vga_absent(r, &s, 5, a, sp);
        // a RAD4 is class 0x038000, a display controller that is not VGA
        let mut r = prom();
        card_5(&mut r, 0x03_8000);
        for (a, sp) in [(0x3b0, SPACE_IO), (0x3df, SPACE_IO), (0x1ce, SPACE_IO), (0xa_0000, SPACE_MEMORY), (0xb_ffff, SPACE_MEMORY)] {
            assert!(refused(&mut r, a, sp), "{a:#x} space {sp}");
        }
        // other addresses, the same numbers in the other space, and other interfaces are not the VGA's
        assert!(!refused(&mut r, 0x3af, SPACE_IO) && !refused(&mut r, 0x3e0, SPACE_IO) && !refused(&mut r, 0xc_0000, SPACE_MEMORY));
        assert!(!refused(&mut r, 0x3b0, SPACE_MEMORY) && !refused(&mut r, 0xa_0000, SPACE_IO));
        assert!(!vga_absent(&mut r, &s, 1, 0x3b0, SPACE_IO));
        // QEMU's VGA card is class 0x030000
        let mut r = prom();
        card_5(&mut r, 0x03_0000);
        assert!(!refused(&mut r, 0x3b0, SPACE_IO) && !refused(&mut r, 0xa_0000, SPACE_MEMORY));
    }

    #[test]
    fn has_vga_sees_a_vga_class_card_and_not_a_display_that_is_not_vga() {
        let s = Slots { present: 0b10_0111, ..P };
        let mut r = prom();
        assert!(!has_vga(&mut r, &s));
        card_5(&mut r, 0x03_8000);
        assert!(!has_vga(&mut r, &s));
        card_5(&mut r, 0x03_0000);
        assert!(has_vga(&mut r, &s));
        assert!(legacy_vga(0x3c0, SPACE_IO) && !legacy_vga(0x3c0, SPACE_MEMORY) && legacy_vga(0xa_0000, SPACE_MEMORY));
    }

    #[test]
    fn nothing_translates_before_the_wired_range_exists() {
        let mut r = prom();
        let mut w = Windows::from_bridge(&mut r, 8);
        assert_eq!(translate(&mut r, &mut w, None, None, 5, 0, 0x0860_0000, SPACE_MEMORY), None);
        assert_eq!(translate(&mut r, &mut w, None, None, 0, 0, 0x1000, SPACE_MEMORY), Some((0x1000, 0)));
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
    fn the_octane_module_routes_inta_and_intc_to_the_device_and_intb_and_intd_to_its_partner() {
        let pins = |d| [1, 2, 3, 4].map(|p| octane_module_pin(&P, d, p));
        assert_eq!(pins(1), [Some(1), Some(5), Some(1), Some(5)]);
        assert_eq!(pins(3), [Some(3), Some(7), Some(3), Some(7)]);
        assert_eq!([0, 5].map(|p| octane_module_pin(&P, 2, p)), [None, None], "no pin, no interrupt");
    }

    #[test]
    fn assignment_sizes_places_and_enables_a_scsi_card() {
        let mut r = prom();
        isp(&mut r, 0);
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let a = assign_slot(&mut r, &P, &w, None, &mut io, &mut mem, 0).unwrap();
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
    fn assignment_takes_the_pin_from_the_rule_it_is_given() {
        let mut r = prom();
        isp(&mut r, 1);
        let c = CFG + 0x1000;
        r.regs.insert(c + 0x3c, 0x0000_0300 | 0x0f); // INTC
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let a = assign_slot_routed(&mut r, &P, &w, None, &mut io, &mut mem, 1, fuel_head_e_pin).unwrap();
        assert_eq!(a.pin, Some(1), "the rule maps INTC of device 1 to input 1; the default has no INTC");
        assert_eq!(r.regs[&(c + 0x3c)] & 0xff, bus_level(1) as u64, "the Interrupt Line byte is that pin's level");
        assert_eq!(interrupt_pin(&P, 1, 3), None);
    }

    #[test]
    fn two_cards_share_the_two_io_pages_and_a_nic_still_fits() {
        let mut r = prom();
        isp(&mut r, 0);
        isp(&mut r, 1);
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let a0 = assign_slot(&mut r, &P, &w, None, &mut io, &mut mem, 0).unwrap();
        let a1 = assign_slot(&mut r, &P, &w, None, &mut io, &mut mem, 1).unwrap();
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
        let a = assign_slot(&mut r, &P, &w, None, &mut io, &mut mem, 0).unwrap();
        assert_eq!(a.mems[0], (MEM_BASE, 0x1000));
    }

    /// A RAD4's registers: BAR0 128 bytes, BAR2 16 MiB (both sized by their masks), in slot 5.
    fn rad4(r: &mut Recorder) {
        let c = CFG + 5 * 0x1000;
        r.regs.insert(c, 0x0104_12d1);
        r.regs.insert(c + 4, 0);
        r.regs.insert(c + 0x10, 0);
        r.masked.insert(c + 0x10, (0xffff_ff80, 0));
        r.regs.insert(c + 0x18, 0);
        r.masked.insert(c + 0x18, (0xff00_0000, 0));
        r.regs.insert(c + 0x3c, 0x0000_0100);
    }

    fn with_rad4() -> Recorder {
        let mut r = prom();
        rad4(&mut r);
        r
    }

    const WITH_5: Slots = Slots { present: 1 << 5, ..P };

    #[test]
    fn a_cirrus_gd5446s_register_bar_is_left_unassigned_so_the_driver_keeps_the_legacy_ports() {
        let mut r = with_rad4();
        let c = CFG + 5 * 0x1000;
        r.regs.insert(c, 0x00b8_1013);
        r.regs.insert(c + 0x10, 0x3000_0008);
        r.masked.insert(c + 0x10, (0xfe00_0000, 0x3000_0008));
        r.regs.insert(c + 0x14, 0);
        r.masked.insert(c + 0x14, (0xffff_f000, 0));
        r.regs.insert(c + 0x18, 0);
        r.masked.insert(c + 0x18, (0, 0));
        let g = Big { slot: 5, va: 0, pci: 0x3000_0000, size: 32 << 20, window: 1, io_page: 0x5000_0000 };
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let a = assign_slot(&mut r, &WITH_5, &w, Some(g), &mut io, &mut mem, 5).unwrap();
        assert_eq!((a.n_mems, a.mems[0].1), (1, 16 << 20), "BAR0 only");
        assert_eq!(r.regs[&(c + 0x14)], 0, "BAR1 is untouched");
    }

    #[test]
    fn a_16_mib_bar_is_placed_in_the_large_range_and_a_hub_big_window_aimed_at_it() {
        let mut r = with_rad4();
        let g = plan_big(&mut r, &WITH_5).unwrap();
        assert_eq!(g, Big { slot: 5, va: 0, pci: 0x3000_0000, size: 16 << 20, window: 1, io_page: 0x5000_0000 });
        assert_eq!(r.regs[&(CFG + 5 * 0x1000 + 0x18)], 0x3000_0000);
        assert_eq!(r.regs[&(CFG + 5 * 0x1000 + 0x10)], 0, "the 128-byte BAR is the packer's");
        // the entry: slice 3 of widget 8, written byte-swapped as every Hub doubleword
        let wrote: Vec<_> = r.io_writes().into_iter().filter(|w| w.0 == hub::big::itte(1)).collect();
        assert_eq!(wrote, [(hub::big::itte(1), 8, hub::big::entry(8, 3).swap_bytes())]);
        // decoding was off while it moved and is back as it was
        let cmd: Vec<u64> = r.io_writes().iter().filter(|w| w.0 == CFG + 5 * 0x1000 + 4).map(|w| w.2).collect();
        assert_eq!(cmd, [0, 0]);
    }

    /// QEMU's VGA card in slot 4: class 0x030000, a 16 MiB frame buffer in BAR0.
    fn vga_4(r: &mut Recorder) {
        let c = CFG + 4 * 0x1000;
        r.regs.insert(c, 0x1111_1234);
        r.regs.insert(c + 8, 0x0300_0000);
        r.regs.insert(c + 4, 0);
        r.regs.insert(c + 0x10, 0);
        r.masked.insert(c + 0x10, (0xff00_0000, 0));
        r.regs.insert(c + 0x3c, 0x0000_0100);
    }

    const WITH_4_5: Slots = Slots { present: 1 << 4 | 1 << 5, ..P };

    #[test]
    fn a_vga_card_in_a_lower_slot_does_not_take_the_big_window_from_a_board() {
        let mut r = with_rad4();
        vga_4(&mut r);
        let g = plan_big(&mut r, &WITH_4_5).unwrap();
        assert_eq!((g.slot, g.size), (5, 16 << 20), "the RAD4's BAR2");
        assert_eq!(r.regs[&(CFG + 4 * 0x1000 + 0x10)], 0, "the VGA's frame buffer stays where it was");
    }

    #[test]
    fn a_vga_card_alone_still_gets_the_big_window() {
        let mut r = prom();
        vga_4(&mut r);
        let g = plan_big(&mut r, &Slots { present: 1 << 4, ..P }).unwrap();
        assert_eq!((g.slot, g.size), (4, 16 << 20));
    }

    #[test]
    fn no_big_bar_means_no_window() {
        let mut r = prom();
        isp(&mut r, 0);
        assert_eq!(plan_big(&mut r, &Slots { present: 1, ..P }), None);
        assert!(r.io_writes().iter().all(|w| w.0 != hub::big::itte(1)));
    }

    #[test]
    fn a_big_bar_translates_into_its_own_page_and_nothing_else_does() {
        let mut r = with_rad4();
        let g = plan_big(&mut r, &WITH_5).map(|g| Big { va: 0xc400_0000 + (16 << 20), ..g });
        let mut w = Windows::from_bridge(&mut r, 8);
        let t = |r: &mut Recorder, w: &mut Windows, a, sp| translate(r, w, Some(SMALL), g, 5, 0, a, sp);
        assert_eq!(t(&mut r, &mut w, 0x3000_0000, SPACE_MEMORY), Some((0xc400_0000 + (16 << 20) as u64, SPACE_IO)));
        assert_eq!(t(&mut r, &mut w, 0x307f_fffc, SPACE_MEMORY), Some((0xc400_0000 + (16 << 20) as u64 + 0x7f_fffc, SPACE_IO)));
        assert_eq!(t(&mut r, &mut w, 0x30ff_ffff, SPACE_MEMORY), Some((0xc400_0000 + (32 << 20) as u64 - 1, SPACE_IO)));
        // a port address at the same number is not the BAR
        let io = t(&mut r, &mut w, 0x3000_0000, SPACE_IO).unwrap().0;
        assert!(io < 0xc400_0000 + (16 << 20) as u64, "the small page, not the big one");
    }

    #[test]
    fn assignment_keeps_the_big_bar_and_places_the_small_one() {
        let mut r = with_rad4();
        let g = plan_big(&mut r, &WITH_5);
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let a = assign_slot(&mut r, &WITH_5, &w, g, &mut io, &mut mem, 5).unwrap();
        assert_eq!(a.n_mems, 2);
        assert_eq!(a.mems[0].1, 128);
        assert_eq!(a.mems[1], (0x3000_0000, 16 << 20));
        assert_eq!(r.regs[&(CFG + 5 * 0x1000 + 4)] & 7, 7);
    }

    #[test]
    fn a_big_bar_past_the_wired_page_is_reported_as_the_page() {
        let mut r = with_rad4();
        let c = CFG + 5 * 0x1000;
        r.regs.insert(c + 0x18, 0x3000_0000);
        r.masked.insert(c + 0x18, (0xfe00_0000, 0x3000_0000));
        let g = Big { slot: 5, va: 0, pci: 0x3000_0000, size: 32 << 20, window: 1, io_page: 0x5000_0000 };
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let a = assign_slot(&mut r, &WITH_5, &w, Some(g), &mut io, &mut mem, 5).unwrap();
        assert_eq!(a.mems[1], (0x3000_0000, 16 << 20));
    }

    #[test]
    fn without_a_plan_a_big_bar_does_not_fit() {
        let mut r = with_rad4();
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        assert_eq!(assign_slot(&mut r, &WITH_5, &w, None, &mut io, &mut mem, 5), Err(AssignError::DoesNotFit(2)));
    }

    #[test]
    fn an_absent_card_cannot_be_assigned() {
        let mut r = prom();
        r.regs.insert(CFG + 0x4000, 0xffff_ffff);
        let w = Windows::from_bridge(&mut r, 8);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        assert_eq!(assign_slot(&mut r, &P, &w, None, &mut io, &mut mem, 4), Err(AssignError::NoDevice));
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

    // ---- a PIC head (head 1 of the PIC at widget 15) ----

    const HEAD: pic::Head = pic::Head::new(15, 1);
    const HEAD_BASE: u64 = 0x0f00_0000 + 0x80_0000;
    const PIC_P: Slots = Slots { widget: 15, head: Some(PicBus::head(1)), present: 0b0_1010, skip: None, ioc3_device: 0xff, ioc3_pin: 0 };

    /// An ISP12160-like card at configuration device 3: I/O BAR0 (256 bytes), memory BAR1 (4 KiB), INTA.
    fn pic_card(r: &mut Recorder) {
        let c = HEAD_BASE + 0x2_0000 + 3 * 0x1000;
        r.regs.insert(c, 0x1216_1077);
        r.regs.insert(c + 0x10, 1);
        r.masked.insert(c + 0x10, (0xffff_ff00, 1));
        r.masked.insert(c + 0x14, (0xffff_f000, 0));
        r.regs.insert(c + 0x3c, 0x0100);
    }

    #[test]
    fn a_pic_heads_configuration_is_read_at_its_own_base_and_only_for_marked_devices() {
        let mut r = Recorder::new();
        pic_card(&mut r);
        let mut b = [0u8; 4];
        assert_eq!(config_read(&mut r, &PIC_P, 3, 0, &mut b), 4);
        assert_eq!(b, [0x77, 0x10, 0x16, 0x12]);
        assert_eq!(r.io_reads(), [(HEAD_BASE + 0x2_0000 + 3 * 0x1000, 4), (HEAD_BASE + 0x2_0000 + 3 * 0x1000, 4)]);
        let n = r.ops.len();
        assert_eq!(config_read(&mut r, &PIC_P, 2, 0, &mut b), 2, "device 2 is not marked");
        assert_eq!(r.ops.len(), n);
    }

    /// Device 2 as the Onyx 350's USB card: two OpenHCI functions (INTA, INTB) and an EHCI one (INTC), header type bit 7 set on function 0.
    fn nec_card(r: &mut Recorder) {
        let c = HEAD_BASE + 0x2_0000 + 2 * 0x1000;
        for (f, (id, class, pin, bar)) in [(0x0035, 0x0c03_1043, 1, 0xfff), (0x0035, 0x0c03_1043, 2, 0xfff), (0x00e0, 0x0c03_2043, 3, 0xff)].into_iter().enumerate() {
            let at = c + 0x100 * f as u64;
            r.regs.insert(at, 0x1033 | id << 16);
            r.regs.insert(at + 8, class);
            r.regs.insert(at + 0xc, if f == 0 { 0x0080_0000 } else { 0 });
            r.regs.insert(at + 0x10, 0);
            r.masked.insert(at + 0x10, (!bar, 0));
            r.regs.insert(at + 0x3c, pin << 8);
        }
    }

    /// Device 2's functions 1 and 2, as the stage records the NEC card's.
    const NEC_FUNCTIONS: u32 = 0b110 << 8;

    #[test]
    fn a_pic_heads_second_and_third_function_are_read_at_100_hex_strides_only_when_the_stage_recorded_them() {
        let p = Slots { present: 0b0_0110, head: Some(PicBus { functions: NEC_FUNCTIONS, ..PicBus::head(1) }), ..PIC_P };
        let mut r = Recorder::new();
        nec_card(&mut r);
        let mut b = [0u8; 4];
        assert_eq!(config_read(&mut r, &p, 2 | 2 << 5, 0, &mut b), 4);
        assert_eq!(b, [0x33, 0x10, 0xe0, 0x00]);
        // function 3 takes a bus error on the model, so no read of it may be made at all
        let n = r.ops.len();
        assert_eq!(config_read(&mut r, &p, 2 | 3 << 5, 0, &mut b), 2, "no function 3");
        assert_eq!(config_read(&mut r, &p, 2 | 7 << 5, 0, &mut b), 2, "no function 7");
        assert!(r.io_reads()[n.min(r.io_reads().len())..].iter().all(|&(pa, _)| pa < HEAD_BASE + 0x2_0000 + 2 * 0x1000 + 0x300), "function 3 not read");
        // without a record the other functions of a multi-function device are not asked for either
        let unrecorded = Slots { present: 0b0_0110, ..PIC_P };
        let n = r.ops.len();
        assert_eq!(config_read(&mut r, &unrecorded, 2 | 1 << 5, 0, &mut b), 2);
        assert_eq!(r.ops.len(), n + 1, "only function 0's vendor dword is read");
        // a device whose function 0 is single-function is never asked for function 1
        let mut one = Recorder::new();
        pic_card(&mut one);
        let q = Slots { present: 0b0_1000, ..PIC_P };
        let n = one.ops.len();
        assert_eq!(config_read(&mut one, &q, 3 | 1 << 5, 0, &mut b), 2);
        assert!(one.io_reads()[n..].iter().all(|&(pa, _)| pa < HEAD_BASE + 0x2_0000 + 3 * 0x1000 + 0x100), "function 1 not read");
    }

    #[test]
    fn each_usb_function_is_assigned_its_own_bar_and_the_pin_its_own_interrupt_letter_names() {
        let p = Slots { present: 0b0_0110, head: Some(PicBus { functions: NEC_FUNCTIONS, ..PicBus::head(1) }), ..PIC_P };
        let mut r = Recorder::new();
        nec_card(&mut r);
        let w = Windows::pic(HEAD);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let a = [0, 1, 2].map(|f| assign_slot(&mut r, &p, &w, None, &mut io, &mut mem, 2 | f << 5).unwrap());
        assert_eq!(a.map(|a| a.mems[0].1), [0x1000, 0x1000, 0x100], "the EHCI function's BAR is 256 bytes");
        // INTA and INTC of device 2 reach input 1, INTB input 5
        assert_eq!(a.map(|a| a.pin), [Some(1), Some(5), Some(1)]);
        let c = HEAD_BASE + 0x2_0000 + 2 * 0x1000;
        assert_eq!([0, 1, 2].map(|f| r.regs[&(c + 0x100 * f + 0x3c)] & 0xff), [2, 6, 2]);
        assert_eq!([0, 1, 2].map(|f| r.regs[&(c + 0x100 * f + 4)] & 7), [7, 7, 7]);
    }

    #[test]
    fn a_pic_routes_all_four_pins_of_a_device_and_the_ioc3_rule_does_not_apply() {
        assert_eq!([1, 2, 3, 4].map(|p| interrupt_pin(&PIC_P, 3, p)), [Some(2), Some(6), Some(2), Some(6)]);
        assert_eq!(interrupt_pin(&PIC_P, 1, 1), Some(0));
        assert_eq!(interrupt_pin(&PIC_P, 0, 1), None, "device 0 is the PIC");
        assert_eq!(interrupt_pin(&PIC_P, 5, 1), None);
        assert_eq!(interrupt_pin(&PIC_P, 3, 0), None, "no interrupt pin");
    }

    #[test]
    fn assignment_on_a_pic_places_the_bars_and_writes_the_pins_level() {
        let mut r = Recorder::new();
        pic_card(&mut r);
        let w = Windows::pic(HEAD);
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let a = assign_slot(&mut r, &PIC_P, &w, None, &mut io, &mut mem, 3).unwrap();
        assert_eq!((a.ports[0], a.mems[0], a.pin), ((IO_BASE, 0x100), (MEM_BASE, 0x1000), Some(2)));
        let c = HEAD_BASE + 0x2_0000 + 3 * 0x1000;
        assert_eq!(r.regs[&(c + 0x3c)] & 0xff, 3, "the bus level is pin 2 plus one");
        assert_eq!(r.regs[&(c + 4)] & 7, 7);
        assert!(r.io_writes().iter().all(|&(pa, bytes, _)| pa >= c && pa < c + 0x1000 && bytes == 4));
    }

    #[test]
    fn a_bar_the_stage_placed_on_a_pic_head_stays_and_one_it_did_not_is_moved() {
        let c = HEAD_BASE + 0x2_0000 + 3 * 0x1000;
        for (bar, at) in [(pic::cfg::ISP12160_BAR1, pic::cfg::ISP12160_BAR1), (0x7000_0000, MEM_BASE)] {
            let mut r = Recorder::new();
            pic_card(&mut r);
            r.regs.insert(c + 0x14, bar.into());
            let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
            let a = assign_slot(&mut r, &PIC_P, &Windows::pic(HEAD), None, &mut io, &mut mem, 3).unwrap();
            assert_eq!(a.mems[0], (at, 0x1000), "BAR1 was {bar:#x}");
        }
    }

    #[test]
    fn a_pic_head_has_no_big_window_and_translates_through_its_own_windows() {
        let mut r = Recorder::new();
        assert_eq!(plan_big(&mut r, &PIC_P), None);
        assert!(r.ops.is_empty(), "nothing was touched");
        let mut w = Windows::pic(HEAD);
        let small = SmallWindow { va: 0xc400_0000, small_window: 0x0f00_0000 };
        let a = translate(&mut r, &mut w, Some(small), None, 5, 0, 0x0a00_0040, SPACE_IO);
        assert_eq!(a, Some((0xc400_0000 + 0x80_0000 + 0x60_0000 + 0x40, 1)), "a 1 MiB window in the head's own 8 MiB");
        assert_eq!(r.regs[&(HEAD_BASE + 0x200 + 8 * 2)], 0x0a0, "Device(2): the I/O megabyte");
    }
    // ---- the bus behind a PCI-to-PCI bridge on head 0 ----

    const H0: u64 = 0x0f00_0000;
    const ONE: pic::Pics = pic::Pics::new(15, None);

    fn behind() -> Slots {
        Slots::pic_behind(&ONE, 0, pic::behind::Behind::new(2, 16, 0b100).unwrap()).unwrap()
    }

    /// An ICE1724-like card at secondary device 2: four I/O BARs (16, 16, 16 and 64 bytes), INTA.
    fn ice_card(r: &mut Recorder) {
        let c = H0 + pic::cfg::CFG1;
        r.regs.insert(c, 0x1724_1412);
        for reg in [0x10, 0x14, 0x18] {
            r.regs.insert(c + reg, 1);
            r.masked.insert(c + reg, (0xffff_fff0, 1));
        }
        r.regs.insert(c + 0x1c, 1);
        r.masked.insert(c + 0x1c, (0xffff_ffc0, 1));
        r.regs.insert(c + 0x3c, 0x0100);
    }

    #[test]
    fn the_bus_behind_a_bridge_is_read_by_type_1_cycles_and_only_for_the_devices_that_answered() {
        let mut r = Recorder::new();
        ice_card(&mut r);
        let s = behind();
        let mut b = [0u8; 4];
        assert_eq!(config_read(&mut r, &s, 2, 0, &mut b), 4);
        assert_eq!(b, [0x12, 0x14, 0x24, 0x17]);
        assert!(r.io_writes().contains(&(H0 + pic::cfg::CFG1_SELECT, 8, 0x0010_1000)), "bus 16, device 2");
        assert!(r.io_reads().iter().all(|&(pa, bytes)| bytes == 8 || pa >= H0 + pic::cfg::CFG1), "no type-0 cycle");
        assert_eq!(config_read(&mut r, &s, 2 | 1 << 5, 0, &mut b), 2, "the card is single-function");
        let n = r.ops.len();
        assert_eq!(config_read(&mut r, &s, 3, 0, &mut b), 2, "device 3 did not answer");
        assert_eq!(config_read(&mut r, &s, 16, 0, &mut b), 2, "no IDSEL 16");
        assert_eq!(r.ops.len(), n);
    }

    #[test]
    fn assignment_behind_a_bridge_places_the_bars_in_the_bridges_windows_and_swizzles_the_pin() {
        let mut r = Recorder::new();
        ice_card(&mut r);
        let w = Windows::pic(pic::Head::new(15, 0));
        let (mut io, mut mem) = (IoPacker::new(pic::behind::IO_BASE), MemPacker::within(pic::behind::MEM_BASE, pic::behind::MEM_LIMIT));
        let a = assign_slot(&mut r, &behind(), &w, None, &mut io, &mut mem, 2).unwrap();
        let at = pic::behind::IO_BASE;
        assert_eq!(a.ports[..4], [(at, 16), (at + 16, 16), (at + 32, 16), (at + 64, 64)]);
        // INTA of device 2 is INTC of the bridge at device 2: slot 1's pin 1, bus level 2
        assert_eq!(a.pin, Some(1));
        let c = H0 + pic::cfg::CFG1;
        assert_eq!(r.regs[&(c + 0x3c)] & 0xff, 2);
        assert_eq!(r.regs[&(c + 4)] & 7, 7);
        assert!(a.ports[..4].iter().all(|&(p, n)| p >= pic::behind::IO_BASE && p + n - 1 <= pic::behind::IO_LIMIT));
    }

    #[test]
    fn the_bridges_ranges_are_clear_of_the_heads_own_and_the_memory_one_ends_at_its_limit() {
        assert!(pic::behind::IO_BASE >= IO_BASE + 2 * PAGE, "the head's two I/O pages come first");
        assert!(pic::behind::MEM_BASE >= MEM_BASE + ((pic::window::WINDOWS as u32) << 20), "a megabyte for each of the head's windows");
        let mut mem = MemPacker::within(pic::behind::MEM_BASE, pic::behind::MEM_LIMIT);
        assert_eq!(mem.place(0x1000), Some(pic::behind::MEM_BASE));
        assert_eq!(mem.place(1 << 20), None, "the second megabyte is past the bridge's window");
        assert_eq!(MemPacker::new().place(0x1000), Some(MEM_BASE), "the head's packer is as it was");
    }

    // ---- a board with two PICs ----

    const TWO: pic::Pics = pic::Pics::new(15, Some(11));

    #[test]
    fn each_bus_of_a_two_pic_board_is_one_head_and_none_is_the_ioc4() {
        let at = |bus| Slots::pic_bus(&TWO, bus, 0b0_0110, 0).map(|s| (s.widget, s.head.map(|h| h.head), s.ioc3_device));
        assert_eq!([0, 1, 2, 3].map(at), [Some((15, Some(0), 0xff)), Some((15, Some(1), 0xff)), Some((11, Some(0), 0xff)), Some((11, Some(1), 0xff))]);
        assert_eq!(at(4), None);
        assert_eq!(Slots::pic_bus(&pic::Pics::new(15, None), 2, 0, 0), None);
        let later = Slots::pic_bus(&TWO, 2, 0b0_0010, 0).unwrap();
        assert_eq!(interrupt_pin(&later, 1, 1), Some(0), "device 1 on a later head is a card, not the IOC4");
    }

    #[test]
    fn the_second_pics_configuration_is_read_at_widget_11() {
        let mut r = Recorder::new();
        let s = Slots::pic_bus(&TWO, 3, 0b0_0110, 0).unwrap();
        let mut b = [0u8; 4];
        let base = 0x0b00_0000u64 + 0x80_0000 + 0x2_0000;
        r.regs.insert(base + 2 * 0x1000, 0x1234_5678);
        assert_eq!(config_read(&mut r, &s, 2, 0, &mut b), 4);
        assert_eq!(b, [0x78, 0x56, 0x34, 0x12]);
    }

    #[test]
    fn the_wired_pair_holds_each_pics_window_and_a_later_bus_gets_the_second() {
        assert_eq!(wired_pages(&TWO), [Some(0x0f00_0000), Some(0x0b00_0000)]);
        assert_eq!(wired_pages(&pic::Pics::new(15, None)), [Some(0x0f00_0000), None]);
        let first = SmallWindow { va: 0xc400_0000, small_window: 0x0f00_0000 };
        assert_eq!([0, 1].map(|b| first.of_bus(&TWO, b)), [Some(first); 2]);
        let second = SmallWindow { va: 0xc500_0000, small_window: 0x0b00_0000 };
        assert_eq!([2, 3].map(|b| first.of_bus(&TWO, b)), [Some(second); 2]);
        assert_eq!(first.of_bus(&TWO, 4), None);
    }
}
