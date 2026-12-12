//! The PCI buses NT sees: bus 0 is the onboard Bridge's, bus 1 and 2 the PCI module's and a one-slot adapter's, in the order
//! the platform block lists them. Each Bridge has its own PCI address space, device windows and I/O and memory packers.
use crate::platform::{Platform, MAX_BUSES, MAX_EXPANSIONS};
use bridge::pci::{self, Assigned, Big, IoPacker, MemPacker, SmallWindow, Slots, Windows};
use mmio::Io;

/// `PCIBus` of `INTERFACE_TYPE`.
const PCI_BUS: u32 = 5;

struct Bus {
    windows: Windows,
    /// The slots the stage found cards in, for the legacy-VGA test of `translate`.
    slots: Slots,
    /// The Bridge's small window through KSEG1: a device pointer is `0xa0000000 | physical`.
    small: SmallWindow,
    io: IoPacker,
    mem: MemPacker,
    /// A memory BAR too big for a device window, reached through its own wired page (`bigbar`); the onboard Bridge's only.
    big: Option<Big>,
}

impl Bus {
    fn new(widget: u8, windows: Windows, slots: Slots) -> Bus {
        let small_window = bridge::bridge_base(widget);
        Bus { windows, slots, small: SmallWindow { va: 0xa000_0000 | small_window as u32, small_window }, io: IoPacker::new(pci::IO_BASE), mem: MemPacker::new(), big: None }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum AssignError {
    /// The machine has no such PCI bus.
    NoBus,
    Slot(pci::AssignError),
}

pub struct Buses {
    bus: [Option<Bus>; MAX_BUSES],
}

impl Buses {
    pub fn new(p: &Platform, onboard: Windows, expansion: [Option<Windows>; MAX_EXPANSIONS]) -> Buses {
        let mut bus = [const { None }; MAX_BUSES];
        bus[0] = Some(Bus::new(p.bridge_widget, onboard, p.slots()));
        for (i, w) in expansion.into_iter().enumerate() {
            if let (Some(w), Some(widget), Some(slots)) = (w, p.widget_of(i as u8 + 1), p.bus_slots(i as u8 + 1)) {
                bus[i + 1] = Some(Bus::new(widget, w, slots));
            }
        }
        Buses { bus }
    }

    /// Records the BAR the HAL moved out of the device windows, whose wired page starts at `big.va`.
    pub fn set_big(&mut self, big: Option<Big>) {
        if let Some(Some(t)) = self.bus.get_mut(0) {
            t.big = big;
        }
    }

    /// `HalTranslateBusAddress`. The legacy VGA ports and memory are refused on a bus with no VGA card: stock `vga.sys` probes them
    /// on any machine, and the Bridge's read of an address nothing decodes ends in a bus error that bug-checks NT.
    /// A PCI address on bus n is a pointer into that Bridge's own small window; the PCI code is told
    /// bus 0 because each Bridge is bus 0 of its own window. An address in the big BAR is a pointer into its wired page.
    pub fn translate<B: Io>(&mut self, b: &mut B, interface: u32, bus: u32, addr: u64, space: u32) -> Option<(u64, u32)> {
        let pci = interface == PCI_BUS;
        let t = self.bus.get_mut(if pci { bus } else { 0 } as usize)?.as_mut()?;
        if pci::vga_absent(b, &t.slots, interface, addr, space) {
            return None;
        }
        if let Some(g) = t.big.filter(|g| pci && g.va != 0 && space != pci::SPACE_IO && (g.pci as u64..g.pci as u64 + g.size as u64).contains(&addr)) {
            return Some((g.va as u64 + (addr - g.pci as u64), pci::SPACE_IO));
        }
        pci::translate(b, &mut t.windows, Some(t.small), None, interface, if pci { 0 } else { bus }, addr, space)
    }

    /// `HalAssignSlotResources` for `slot` of PCI bus `bus`.
    pub fn assign<B: Io>(&mut self, b: &mut B, p: &Platform, bus: u32, slot: u32) -> Result<Assigned, AssignError> {
        let n = u8::try_from(bus).map_err(|_| AssignError::NoBus)?;
        let slots = p.bus_slots(n).ok_or(AssignError::NoBus)?;
        let t = self.bus.get_mut(bus as usize).and_then(Option::as_mut).ok_or(AssignError::NoBus)?;
        // the module's and the adapter's cards route all four pins; the onboard Bridge's own slots keep the default rule
        let route = if n == 0 { pci::interrupt_pin } else { pci::octane_module_pin };
        pci::assign_slot_routed(b, &slots, &t.windows, t.big, &mut t.io, &mut t.mem, slot, route).map_err(AssignError::Slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Expansion;
    use mmio::rec::Recorder;

    const BOTH: Platform = Platform {
        expansions: [Some(Expansion { widget: 13, present: 0b1110 }), Some(Expansion { widget: 10, present: 0b0010 })],
        ..Platform::OCTANE
    };
    const MODULE: u64 = 0x1d00_0000;
    const ADAPTER: u64 = 0x1a00_0000;
    const SPACE_MEMORY: u32 = 0;
    const SPACE_IO: u32 = 1;

    /// Each Bridge with its Device registers at their reset megabytes, as a Bridge nobody has programmed.
    fn buses(r: &mut Recorder, p: &Platform) -> Buses {
        let windows = |r: &mut Recorder, w: u8| {
            for slot in 0..8 {
                r.regs.insert(bridge::bridge_base(w) + 0x200 + 8 * slot as u64, pci::reset_base(slot) as u64);
            }
            Windows::from_bridge(r, w)
        };
        let on = windows(r, p.bridge_widget);
        let ex = [1, 2].map(|bus| p.expansion(bus).map(|e| windows(r, e.widget)));
        Buses::new(p, on, ex)
    }

    /// A Fibre Channel-style card: a 256 byte I/O BAR and a 4 KiB memory BAR, INTA.
    fn card(r: &mut Recorder, bridge: u64, device: u64) {
        let c = bridge + 0x2_0000 + device * 0x1000;
        r.regs.insert(c, 0x2200_1077);
        r.regs.insert(c + 4, 0x0200_0000);
        r.regs.insert(c + 0x10, 1);
        r.masked.insert(c + 0x10, (0xffff_ff00, 1));
        r.regs.insert(c + 0x14, 0x0820_0000);
        r.masked.insert(c + 0x14, (0xffff_f000, 0));
        r.regs.insert(c + 0x3c, 0x0000_0100 | 0x0f);
    }

    #[test]
    fn a_pci_address_on_a_bus_points_into_that_bridges_own_small_window() {
        let mut r = Recorder::new();
        let mut t = buses(&mut r, &BOTH);
        // the first range on the module takes its window 2: widget offset 0x600000
        let (p, sp) = t.translate(&mut r, PCI_BUS, 1, 0x0a30_0040, SPACE_MEMORY).unwrap();
        assert_eq!((p, sp), (0xa000_0000 | MODULE as u32 as u64 + 0x60_0040, 1));
        assert_eq!(r.regs[&(MODULE + 0x200 + 8 * 2)], 0x1000 | 0x0a3, "the module's Device register, not the onboard Bridge's");
        // the adapter and the onboard Bridge are other windows, each starting at its own first free one
        let (a, _) = t.translate(&mut r, PCI_BUS, 2, 0x0a30_0040, SPACE_IO).unwrap();
        assert_eq!(a, 0xa000_0000 | ADAPTER as u32 as u64 + 0x60_0040);
        let (o, _) = t.translate(&mut r, PCI_BUS, 0, 0x0a30_0040, SPACE_MEMORY).unwrap();
        assert_eq!(o, 0xa000_0000 | 0x1f00_0000u32 as u64 + 0x60_0040);
        assert_eq!(t.translate(&mut r, PCI_BUS, 3, 0x0a30_0040, SPACE_MEMORY), None, "no bus 3");
    }

    /// QEMU's VGA card in slot 5 of the onboard Bridge, moved to the big base: a 16 MiB BAR 0 and a 4 KiB BAR 2.
    fn vga_card(r: &mut Recorder, big: bool) {
        let c = 0x1f00_0000 + 0x2_0000 + 5 * 0x1000;
        r.regs.insert(c, 0x1111_1234);
        r.regs.insert(c + 4, 0x0300_0000);
        r.regs.insert(c + 0x10, if big { 0x3000_0008 } else { 0x0c00_0008 });
        r.masked.insert(c + 0x10, (0xff00_0000, 8));
        r.regs.insert(c + 0x18, 0x0d00_0000);
        r.masked.insert(c + 0x18, (0xffff_f000, 0));
        r.regs.insert(c + 0x3c, 0x0000_0100);
    }

    /// The onboard Bridge with the card in slot 5 marked present, as the stage does for QEMU's VGA card.
    const WITH_VGA: Platform = Platform { pci_present: 0b10_1111, ..BOTH };

    fn big() -> Big {
        Big { slot: 5, va: 0xc200_0000, pci: 0x3000_0000, size: 16 << 20, window: 0, io_page: 0xf_f000_0000 }
    }

    #[test]
    fn an_address_in_the_big_bar_is_a_pointer_into_its_wired_page_and_nothing_else_is() {
        let mut r = Recorder::new();
        let mut t = buses(&mut r, &BOTH);
        t.set_big(Some(big()));
        assert_eq!(t.translate(&mut r, PCI_BUS, 0, 0x3000_0000, SPACE_MEMORY), Some((0xc200_0000, 1)));
        assert_eq!(t.translate(&mut r, PCI_BUS, 0, 0x30ff_ffff, SPACE_MEMORY), Some((0xc2ff_ffff, 1)), "the page's last byte");
        let (p, _) = t.translate(&mut r, PCI_BUS, 0, 0x3100_0000, SPACE_MEMORY).unwrap();
        assert_ne!(p >> 24, 0xc2, "one past the BAR is a device window's, not the wired page");
        let (q, _) = t.translate(&mut r, PCI_BUS, 0, 0x3000_0000, SPACE_IO).unwrap();
        assert_ne!(q, 0xc200_0000, "the same number in I/O space is not the BAR");
        let (m, _) = t.translate(&mut r, PCI_BUS, 1, 0x3000_0000, SPACE_MEMORY).unwrap();
        assert_ne!(m, 0xc200_0000, "the module's bus has no big BAR");
        t.set_big(Some(Big { va: 0, ..big() }));
        let (n, _) = t.translate(&mut r, PCI_BUS, 0, 0x3000_0000, SPACE_MEMORY).unwrap();
        assert!(n < 0xc000_0000, "before the HAL reserved its range the BAR has no pointer");
    }

    #[test]
    fn the_big_bar_is_kept_where_the_planner_put_it_and_the_register_bar_is_placed_by_the_packer() {
        let mut r = Recorder::new();
        let mut t = buses(&mut r, &WITH_VGA);
        vga_card(&mut r, true);
        t.set_big(Some(big()));
        let a = t.assign(&mut r, &WITH_VGA, 0, 5).unwrap();
        assert_eq!(a.mems[0], (0x3000_0000, 16 << 20), "kept");
        assert_eq!(a.mems[1], (0x0c00_0000, 0x1000), "the 4 KiB BAR comes from the packer");
        // without the planner's record the 16 MiB BAR cannot be placed at all
        let mut r2 = Recorder::new();
        let mut t2 = buses(&mut r2, &WITH_VGA);
        vga_card(&mut r2, false);
        assert_eq!(t2.assign(&mut r2, &WITH_VGA, 0, 5), Err(AssignError::Slot(pci::AssignError::DoesNotFit(0))));
    }

    #[test]
    fn the_legacy_vga_ports_are_refused_on_a_bus_with_no_vga_card_and_translated_with_one() {
        let mut r = Recorder::new();
        let mut t = buses(&mut r, &BOTH);
        for (a, sp) in [(0x3b0, SPACE_IO), (0x3ce, SPACE_IO), (0x1ce, SPACE_IO), (0xa_0000, SPACE_MEMORY)] {
            assert_eq!(t.translate(&mut r, PCI_BUS, 0, a, sp), None, "{a:#x} space {sp}");
        }
        assert!(t.translate(&mut r, PCI_BUS, 0, 0x3af, SPACE_IO).is_some(), "the next port down is not the VGA's");
        let mut r = Recorder::new();
        let mut t = buses(&mut r, &WITH_VGA);
        vga_card(&mut r, false);
        r.regs.insert(0x1f00_0000 + 0x2_0000 + 5 * 0x1000 + 8, 0x0300_0000);
        assert!(t.translate(&mut r, PCI_BUS, 0, 0x3ce, SPACE_IO).is_some(), "QEMU's VGA card decodes them");
        assert_eq!(t.translate(&mut r, PCI_BUS, 1, 0x3ce, SPACE_IO), None, "the module's bus has no card");
    }

    #[test]
    fn the_internal_bus_is_the_one_there_is() {
        let mut r = Recorder::new();
        let mut t = buses(&mut r, &BOTH);
        assert_eq!(t.translate(&mut r, 0, 0, 0x1234, SPACE_MEMORY), Some((0x1234, 0)));
        assert_eq!(t.translate(&mut r, 0, 1, 0x1234, SPACE_MEMORY), None);
    }

    #[test]
    fn a_card_on_the_module_is_assigned_from_the_modules_own_space_and_pin() {
        let mut r = Recorder::new();
        let mut t = buses(&mut r, &BOTH);
        card(&mut r, MODULE, 2);
        card(&mut r, ADAPTER, 1);
        let m = t.assign(&mut r, &BOTH, 1, 2).unwrap();
        assert_eq!(m.pin, Some(2), "INTA of device 2 is Bridge pin 2");
        assert_eq!(m.ports[0], (0x0a00_0000, 0x100));
        assert_eq!(r.regs[&(MODULE + 0x2_0000 + 2 * 0x1000 + 0x3c)] & 0xff, 3, "the Interrupt Line byte is pin 2 plus one");
        assert_eq!(r.regs[&(MODULE + 0x2_0000 + 2 * 0x1000 + 4)] & 7, 7);
        // the adapter is another PCI bus: its packer starts again, its card is device 1
        let a = t.assign(&mut r, &BOTH, 2, 1).unwrap();
        assert_eq!((a.pin, a.ports[0]), (Some(1), (0x0a00_0000, 0x100)));
        assert_eq!(r.regs[&(ADAPTER + 0x2_0000 + 0x1000 + 0x3c)] & 0xff, 2);
    }

    #[test]
    fn a_card_on_the_module_with_intc_or_intd_gets_the_pins_of_inta_and_intb() {
        let mut r = Recorder::new();
        let mut t = buses(&mut r, &BOTH);
        for (device, int_pin, pin) in [(2, 3, 2), (2, 4, 6), (3, 3, 3), (1, 2, 5)] {
            card(&mut r, MODULE, device);
            let c = MODULE + 0x2_0000 + device * 0x1000 + 0x3c;
            r.regs.insert(c, int_pin << 8 | 0x0f);
            let a = t.assign(&mut r, &BOTH, 1, device as u32).unwrap();
            assert_eq!(a.pin, Some(pin as u8), "device {device} INT{}", (b'A' + int_pin as u8 - 1) as char);
            assert_eq!(r.regs[&c] & 0xff, pin + 1, "the Interrupt Line byte is the pin's level");
        }
    }

    #[test]
    fn an_empty_slot_a_refused_device_and_a_missing_bus_are_not_assigned() {
        let mut r = Recorder::new();
        let mut t = buses(&mut r, &BOTH);
        card(&mut r, MODULE, 4);
        r.regs.insert(MODULE + 0x2_0000 + 3 * 0x1000, 0xffff_ffff);
        assert_eq!(t.assign(&mut r, &BOTH, 1, 3), Err(AssignError::Slot(pci::AssignError::NoDevice)), "marked present but nothing answers");
        assert_eq!(t.assign(&mut r, &BOTH, 1, 4), Err(AssignError::Slot(pci::AssignError::NoDevice)), "device 4 is refused whatever answers");
        assert_eq!(t.assign(&mut r, &BOTH, 3, 1), Err(AssignError::NoBus));
        assert_eq!(t.assign(&mut r, &Platform::OCTANE, 1, 1), Err(AssignError::NoBus));
        assert_eq!(t.assign(&mut r, &BOTH, 0x100, 1), Err(AssignError::NoBus));
    }
}
