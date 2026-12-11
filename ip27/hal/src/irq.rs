//! Hub interrupts (design 4.4). Device interrupts all arrive on Cause IP2 from the first pending
//! bank of the Hub; a pin of the primary Bridge raises Hub level `16 + pin` and a pin of the carrier's
//! Bridge level `24 + pin`, vector `0x20 + level`. IPIs use
//! the second bank on IP3. Any free Hub level serves a carrier pin if its host register, the destination and the mask agree,
//! so 24 to 31 is a choice (established: IRIX allocates levels the same way); a card's INTB and INTD go to the pin with bit 2
//! of its slot flipped (established: the IP27 kernel's `pcibr_intr_bits`, chips be3fea7e `platforms/ip27/pci-discovery.md`; which
//! carrier trace reaches a slot's INTB is unknown, `bridge::pci::interrupt_pin`).
//! Both slices of the Bridges' node unmask levels in their own Hub masks and share each Bridge's
//! enable; the pins are spread over the slices by `device_cpu`. The kernel dispatches on Cause bits, so an IRQL is a property of the CPU line.
use crate::cpus::{Cpus, Place};
use crate::platform::Platform;
use hub::pi;
use mmio::Backend;

/// IRQL of Cause line IP0..IP7 (NTDDK.H: `IPI_LEVEL` 7, `SYNCH_LEVEL` 6; the clock level is a
/// choice). It must not decrease with the line number; `IrqlTable` follows as `ff fe fc f8 f8 f8 f8 00 00`.
pub const LINE_IRQL: [u8; 8] = [1, 2, 3, 7, 7, 7, 7, 7];
pub const IRQL_DEVICE: u8 = 3;
pub const IRQL_IPI: u8 = 7;
pub const VECTOR_BASE: u32 = 0x20;
pub const IPI_LEVEL_BASE: u8 = 64;

pub fn irql_mask() -> [u8; 32] {
    hal_common::irql_mask(&LINE_IRQL)
}

pub fn irql_table() -> [u8; 9] {
    hal_common::irql_table(&LINE_IRQL)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Primary Bridge interrupt pin 0 to 7.
    Pin(u8),
    /// Interrupt pin 0 to 7 of the carrier's Bridge (PCI bus 1).
    CarrierPin(u8),
    /// Interprocessor interrupt to CPU slice 0 or 1.
    Ipi(u8),
}

pub const fn pin_level(pin: u8) -> u8 {
    pi::FIRST_PIN_LEVEL + pin
}

pub const fn carrier_pin_level(pin: u8) -> u8 {
    pi::FIRST_PIN_LEVEL + bridge::PINS + pin
}

pub fn vector(s: Source) -> u32 {
    VECTOR_BASE
        + match s {
            Source::Pin(p) => pin_level(p) as u32,
            Source::CarrierPin(p) => carrier_pin_level(p) as u32,
            Source::Ipi(c) => (IPI_LEVEL_BASE + c) as u32,
        }
}

pub fn source_of_vector(v: u32) -> Option<Source> {
    let level = v.checked_sub(VECTOR_BASE)?;
    match level {
        16..=23 => Some(Source::Pin((level - 16) as u8)),
        24..=31 => Some(Source::CarrierPin((level - 24) as u8)),
        64 | 65 => Some(Source::Ipi((level - 64) as u8)),
        _ => None,
    }
}

/// `source_of_vector` on this platform: a carrier level names nothing without a carrier, so the HAL
/// never writes a Bridge that is not there.
pub fn source_on(p: &Platform, v: u32) -> Option<Source> {
    match source_of_vector(v)? {
        Source::CarrierPin(_) if p.carrier.is_none() => None,
        s => Some(s),
    }
}

pub fn irql(s: Source) -> u8 {
    match s {
        Source::Pin(_) | Source::CarrierPin(_) => IRQL_DEVICE,
        Source::Ipi(_) => IRQL_IPI,
    }
}

/// `HalGetInterruptVector` takes the bus level, which `HalAssignSlotResources` made the card's
/// Interrupt Line byte: the Bridge pin plus one (level 0 is "no interrupt" to stock miniports).
/// Bus 1 is the carrier's Bridge, whose pins have levels of their own; `None` when the platform has no such bus.
pub fn from_bus_level(p: &Platform, bus: u32, level: u32) -> Option<(u32, u8)> {
    if !(1..=bridge::PINS as u32).contains(&level) || (bus == 1 && p.carrier.is_none()) {
        return None;
    }
    let pin = level as u8 - 1;
    let source = if bus == 1 { Source::CarrierPin(pin) } else { Source::Pin(pin) };
    Some((vector(source), IRQL_DEVICE))
}

/// The device behind each pin, for the Bridge's read-buffer flushing: pins 0 to 2 and 5 to 7 are
/// the cards' INTA at their own device number; the IOC3's SuperIO pin belongs to its device.
pub fn pin_device(p: &Platform, pin: u8) -> u8 {
    if pin == p.ioc3_pin { p.ioc3_device } else { pin }
}

/// What one CPU enabled in its Hub's mask registers (the HAL keeps its own copy: nothing is read back).
#[derive(Default, Clone, Copy)]
pub struct Enables {
    /// First-bank mask of this CPU.
    pub hub0: u64,
    /// Second-bank mask of this CPU (IPIs).
    pub hub1: u64,
}

/// The pin enables of the two Bridges. One register serves both slices of a node, so the copy is shared by every CPU.
#[derive(Default, Clone, Copy)]
pub struct Bridges {
    pub primary: u32,
    /// The carrier Bridge's pin enables.
    pub carrier: u32,
}

fn mask_regs(cpu: u8) -> (u64, u64) {
    if cpu == 0 { (pi::INT_MASK0_A, pi::INT_MASK1_A) } else { (pi::INT_MASK0_B, pi::INT_MASK1_B) }
}

/// Phase 0, before Status.IE is ever set: everything the firmware stage may have left armed is
/// masked and cleared. IOC3 sources are masked at the card (`SIO_IEC`).
pub fn quiesce<B: Backend>(b: &mut B, p: &Platform, ioc3_bar: Option<u64>) {
    for cpu in 0..2u8 {
        let (m0, m1) = mask_regs(cpu);
        hub::set_hub64(b, hub::HUB_PI + m0, 0);
        hub::set_hub64(b, hub::HUB_PI + m1, 0);
    }
    for (en, pend) in [(pi::RT_ENABLE_A, pi::RT_PEND_A), (pi::RT_ENABLE_B, pi::RT_PEND_B)] {
        hub::set_hub64(b, hub::HUB_PI + en, 0);
        hub::set_hub64(b, hub::HUB_PI + pend, 0);
    }
    bridge::set_bridge32(b, p.bridge_widget, bridge::INT_ENABLE, 0);
    if let Some(c) = p.carrier {
        bridge::set_bridge32(b, c.widget, bridge::INT_ENABLE, 0);
    }
    if let Some(bar) = ioc3_bar {
        mmio::write32(b, bar + ioc3::SIO_IEC, 0xffff_ffff);
    }
    // a level we own that is already pending is stale
    for pin in 0..bridge::PINS {
        hub::set_hub64(b, hub::HUB_PI + pi::INT_PEND_MOD, pin_level(pin) as u64);
        if p.carrier.is_some() {
            hub::set_hub64(b, hub::HUB_PI + pi::INT_PEND_MOD, carrier_pin_level(pin) as u64);
        }
    }
}

/// The Bridge's interrupt destination: the Hub's widget and the XIO address of `PI_INT_PEND_MOD`
/// split as the widget pair holds it (upper: widget in 19:16, address 47:32 in 15:0; lower:
/// address 31:0) and the 10-bit compression the per-pin host register carries (address 47:38).
pub fn destination(p: &Platform) -> (u32, u32, u32) {
    let a = hub::int_pend_mod_xio(p.nasid);
    ((p.hub_widget as u32) << 16 | (a >> 32) as u32 & 0xffff, a as u32, (a >> 38) as u32 & 0x3ff)
}

/// Routes every pin of the primary Bridge, and of the carrier's, to its Hub level and its device, in
/// clear-packet mode so the Hub bit drops when the pin does. The HAL programs the whole destination
/// itself: the firmware that came before it may not have (devarc does not), and it knows its node.
pub fn program_pins<B: Backend>(b: &mut B, p: &Platform) {
    route_bridge(b, p, p.bridge_widget, pin_level, |pin| pin_device(p, pin));
    // a card behind the carrier has its INTA at its own device number and no IOC3 shares a pin
    if let Some(c) = p.carrier {
        route_bridge(b, p, c.widget, carrier_pin_level, |pin| pin);
    }
}

fn route_bridge<B: Backend>(b: &mut B, p: &Platform, widget: u8, level: fn(u8) -> u8, device: impl Fn(u8) -> u8) {
    let (upper, lower, compressed) = destination(p);
    bridge::set_bridge32(b, widget, bridge::INT_DEST_UPPER, upper);
    bridge::set_bridge32(b, widget, bridge::INT_DEST_LOWER, lower);
    let mut devices = 0u32;
    for pin in 0..bridge::PINS {
        bridge::set_bridge32(b, widget, bridge::int_host(pin), compressed << 8 | level(pin) as u32);
        devices |= (device(pin) as u32 & 7) << (3 * pin);
    }
    bridge::set_bridge32(b, widget, bridge::INT_DEVICE, devices);
    bridge::set_bridge32(b, widget, bridge::INT_MODE, 0xff);
}

impl Enables {
    /// Unmasks the IPI level of `slice` in this CPU's second bank.
    pub fn enable_ipi<B: Backend>(&mut self, b: &mut B, slice: u8) {
        self.hub1 |= 1 << slice;
        hub::set_hub64(b, hub::HUB_PI + mask_regs(slice).1, self.hub1);
    }
}

/// The Bridge's enable copy, widget, pin and Hub level of a device source; `None` for an IPI and for a carrier pin
/// on a machine without a carrier.
fn bridge_of<'a>(p: &Platform, bridges: &'a mut Bridges, s: Source) -> Option<(&'a mut u32, u8, u8, u8)> {
    match s {
        Source::Pin(pin) => Some((&mut bridges.primary, p.bridge_widget, pin, pin_level(pin))),
        Source::CarrierPin(pin) => Some((&mut bridges.carrier, p.carrier?.widget, pin, carrier_pin_level(pin))),
        Source::Ipi(_) => None,
    }
}

/// Enables a Bridge pin and unmasks its Hub level in `slice` of `node`, the enables of the interrupt node's slices
/// by slice number. The Bridge enable is shared, so it is the union over the slices.
pub fn enable_pin<B: Backend>(b: &mut B, p: &Platform, bridges: &mut Bridges, node: &mut [Enables], slice: u8, s: Source) {
    let (Some((mask, widget, pin, level)), Some(e)) = (bridge_of(p, bridges, s), node.get_mut(slice as usize)) else { return };
    *mask |= 1 << pin;
    bridge::set_bridge32(b, widget, bridge::INT_ENABLE, *mask);
    e.hub0 |= 1 << level;
    hub::set_hub64(b, hub::HUB_PI + mask_regs(slice).0, e.hub0);
}

/// Masks a Bridge pin's Hub level in every slice of `node`, then disables the pin: the kernel disables on whichever
/// processor it runs on, which need not be the one that enabled.
pub fn disable_pin<B: Backend>(b: &mut B, p: &Platform, bridges: &mut Bridges, node: &mut [Enables], s: Source) {
    let Some((mask, widget, pin, level)) = bridge_of(p, bridges, s) else { return };
    for (slice, e) in node.iter_mut().enumerate() {
        if e.hub0 & (1 << level) != 0 {
            e.hub0 &= !(1 << level);
            hub::set_hub64(b, hub::HUB_PI + mask_regs(slice as u8).0, e.hub0);
        }
    }
    *mask &= !(1 << pin);
    bridge::set_bridge32(b, widget, bridge::INT_ENABLE, *mask);
}

/// What the IRQL 7 slot serves, by Cause line: the clock on IP7, a Hub error on IP6 and an
/// interprocessor interrupt on IP3, in that order (the RT comparators on IP4 and IP5 are never
/// enabled).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum High {
    Clock,
    HubError,
    Ipi,
}

pub fn high_source(cause: u32) -> Option<High> {
    if cause & (1 << 15) != 0 {
        Some(High::Clock)
    } else if cause & (1 << 14) != 0 {
        Some(High::HubError)
    } else if cause & (1 << 11) != 0 {
        Some(High::Ipi)
    } else {
        None
    }
}

/// `PI_INT_PEND_MOD`: number in bits 6:0, bit 8 set to raise and clear to drop.
const PEND_MOD_SET: u64 = 0x100;

/// Processors the HAL holds state for: four nodes of two, the most QEMU's Origin 2000 and Onyx2 take. The stage numbers every
/// node it finds, 0 to 3, by the routes of the PROM manual's Table 6-1.
pub const MAX_CPUS: u8 = 8;

/// The slice of the Bridges' node that NT processor `cpu` is, or `None` on another node: the Bridges
/// are aimed at one Hub, so only that Hub's processors see their levels. A device interrupt for another node is refused
/// (unknown: that the local Hub's I/O interface forwards a Bridge's write to another node's `PI_INT_PEND_MOD` is inferred in
/// chips, and QEMU's Hub and Router pages only describe what the model does, so nothing established says a Hub accepts it).
pub fn device_slice(p: &Platform, cpus: &Cpus, cpu: u8) -> Option<u8> {
    cpus.place(cpu).filter(|at| at.nasid == p.nasid).map(|at| at.slice)
}

/// The NT processor a device source is asked to take interrupts on, spread over the Bridges' node by pin: odd pins go
/// to slice B when the node has one and `running` (bit n: processor n takes interrupts) has it, the rest to slice A.
/// `None` for an IPI.
pub fn device_cpu(p: &Platform, cpus: &Cpus, s: Source, running: u32) -> Option<u8> {
    let (Source::Pin(pin) | Source::CarrierPin(pin)) = s else { return None };
    let b = cpus.cpu_at(p.nasid, 1).filter(|&b| pin & 1 == 1 && running & (1 << b) != 0);
    b.or_else(|| cpus.cpu_at(p.nasid, 0))
}

/// Raises the IPI level of each NT processor in `mask` (bit n is processor n), sent by processor
/// `me`. A processor on another node is reached through that node's Hub registers, named in the address (IRIX and the
/// PROM store `(107 + slice) | 0x100` there, established; that the Hub accepts the store is inferred).
pub fn send_ipi<B: Backend>(b: &mut B, mask: u32, me: u8, cpus: &Cpus) {
    let here = cpus.place(me).map(|at| at.nasid);
    for cpu in 0..cpus.len() {
        let Some(Place { nasid, slice }) = cpus.place(cpu).filter(|_| mask & (1 << cpu) != 0) else { continue };
        let at = if Some(nasid) == here {
            hub::HUB_PI + pi::INT_PEND_MOD
        } else {
            (nasid as u64) << 32 | hub::HUB_NAMED + pi::INT_PEND_MOD
        };
        hub::set_hub64(b, at, (IPI_LEVEL_BASE + slice) as u64 | PEND_MOD_SET);
    }
}

/// Takes this CPU's IPI: true if its level was pending, and then drops it.
pub fn take_ipi<B: Backend>(b: &mut B, cpu: u8) -> bool {
    let pending = hub::hub64(b, hub::HUB_PI + pi::INT_PEND1);
    if pending & (1 << cpu) == 0 {
        return false;
    }
    hub::set_hub64(b, hub::HUB_PI + pi::INT_PEND_MOD, (IPI_LEVEL_BASE + cpu) as u64);
    true
}

/// Bound on one dispatch, so a source that never clears cannot hold the CPU at IRQL 3 forever.
pub const MAX_ROUNDS: u32 = 16;

/// The IP2 demultiplexer: reads the first pending bank, keeps what `enabled` says this CPU enabled
/// (asked again each round, since an ISR may disable its own source) and calls `service` with
/// each vector, lowest level first, until nothing is left or `MAX_ROUNDS` passes.
/// A source is cleared in its device; the Hub bit drops with the Bridge's clear packet, so
/// nothing is written to the Hub here. Returns the number of vectors serviced.
pub fn dispatch_bank0<B: Backend>(b: &mut B, mut enabled: impl FnMut() -> u64, mut service: impl FnMut(u32)) -> u32 {
    let mut n = 0;
    for _ in 0..MAX_ROUNDS {
        let mut pending = hub::hub64(b, hub::HUB_PI + pi::INT_PEND0) & enabled();
        if pending == 0 {
            break;
        }
        while pending != 0 {
            let level = pending.trailing_zeros();
            pending &= pending - 1;
            service(VECTOR_BASE + level);
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;
    use mmio::rec::Recorder;

    const P: Platform = Platform::ORIGIN200;
    /// An Origin 2000 whose carrier Bridge is widget 12.
    const C: Platform = Platform { board: crate::platform::Board::Origin2000, carrier: Some(crate::platform::Carrier { widget: 12, present: 0b11 }), ..Platform::ORIGIN200 };
    const PEND0: u64 = 0x0100_0098;

    /// Two nodes of two processors, and two of one.
    fn two_by_two() -> Cpus {
        Cpus::from_ids(&[0, 1, 2, 3], 2)
    }

    fn one_each() -> Cpus {
        Cpus::from_ids(&[0, 1], 1)
    }

    #[test]
    fn the_irql_table_is_the_design_table() {
        assert_eq!(irql_table(), [0xff, 0xfe, 0xfc, 0xf8, 0xf8, 0xf8, 0xf8, 0x00, 0x00]);
        assert!(LINE_IRQL.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn the_mask_picks_the_highest_pending_line() {
        let t = irql_mask();
        assert_eq!(t[0b1000], 7); // IP7 clock
        assert_eq!(t[0b0001], 7); // IP4
        assert_eq!(t[0b1111], 7);
        assert_eq!(t[16 + 0b1000], 7); // IP3 is the IPI line
        assert_eq!(t[16 + 0b0100], 3); // IP2 devices
        assert_eq!(t[16 + 0b0110], 3);
        assert_eq!(t[16 + 0b0010], 2);
        assert_eq!(t[16 + 0b0001], 1);
        assert_eq!(t[16 + 0b1100], 7, "an IPI outranks a device");
    }

    #[test]
    fn a_device_line_is_masked_at_its_own_irql_and_an_ipi_still_preempts_synch_level() {
        let t = irql_table();
        let ip2 = 1 << 2;
        let ip3 = 1 << 3;
        assert_eq!(t[2] & ip2, ip2);
        assert_eq!(t[3] & ip2, 0);
        assert_eq!(t[6] & ip3, ip3, "SYNCH_LEVEL leaves IP3 on");
        assert_eq!(t[7] & ip3, 0);
    }

    #[test]
    fn pin_level_and_vector_arithmetic() {
        assert_eq!(pin_level(0), 16);
        assert_eq!(vector(Source::Pin(0)), 0x30);
        assert_eq!(vector(Source::Pin(1)), 0x31);
        assert_eq!(vector(Source::Pin(3)), 0x33);
        assert_eq!(vector(Source::Pin(7)), 0x37);
        assert_eq!(vector(Source::Ipi(0)), 0x60);
        assert_eq!(vector(Source::Ipi(1)), 0x61);
        for pin in 0..8 {
            assert_eq!(source_of_vector(vector(Source::Pin(pin))), Some(Source::Pin(pin)));
        }
        assert_eq!(source_of_vector(0x61), Some(Source::Ipi(1)));
        for v in [0x00, 0x1f, 0x20, 0x2f, 0x40, 0x5f, 0x62, 0xff] {
            assert_eq!(source_of_vector(v), None, "{v:#x}");
        }
        assert_eq!(irql(Source::Pin(2)), 3);
        assert_eq!(irql(Source::Ipi(0)), 7);
    }

    #[test]
    fn bus_levels_are_pins() {
        assert_eq!(from_bus_level(&P, 0, 1), Some((0x30, 3)));
        assert_eq!(from_bus_level(&P, 0, 8), Some((0x37, 3)));
        assert_eq!(from_bus_level(&P, 0, 0), None, "level 0 is no interrupt");
        assert_eq!(from_bus_level(&P, 0, 9), None);
    }

    #[test]
    fn the_carriers_pins_are_hub_levels_24_to_31() {
        assert_eq!(carrier_pin_level(0), 24);
        assert_eq!(vector(Source::CarrierPin(0)), 0x38);
        assert_eq!(vector(Source::CarrierPin(7)), 0x3f);
        for pin in 0..8 {
            assert_eq!(source_of_vector(vector(Source::CarrierPin(pin))), Some(Source::CarrierPin(pin)));
        }
        assert_eq!(irql(Source::CarrierPin(2)), 3);
    }

    #[test]
    fn bus_1_level_n_is_carrier_pin_n_minus_1() {
        assert_eq!(from_bus_level(&C, 1, 1), Some((0x38, 3)));
        assert_eq!(from_bus_level(&C, 1, 8), Some((0x3f, 3)));
        assert_eq!(from_bus_level(&C, 0, 2), Some((0x31, 3)), "bus 0 stays on the primary Bridge");
        assert_eq!(from_bus_level(&C, 1, 0), None);
        assert_eq!(from_bus_level(&C, 1, 9), None);
        assert_eq!(from_bus_level(&P, 1, 1), None, "no carrier, no bus 1");
    }

    #[test]
    fn a_carrier_vector_names_nothing_without_a_carrier() {
        assert_eq!(source_on(&C, 0x3a), Some(Source::CarrierPin(2)));
        assert_eq!(source_on(&P, 0x3a), None);
        assert_eq!(source_on(&P, 0x32), Some(Source::Pin(2)));
        assert_eq!(source_on(&P, 0x60), Some(Source::Ipi(0)));
    }

    #[test]
    fn the_ioc3_pin_belongs_to_the_ioc3_device() {
        assert_eq!(pin_device(&P, 3), 2);
        assert_eq!(pin_device(&P, 0), 0);
        assert_eq!(pin_device(&P, 5), 5);
        let baseio = Platform { ioc3_pin: 4, ..P };
        assert_eq!(pin_device(&baseio, 4), 2);
        assert_eq!(pin_device(&baseio, 3), 3);
    }

    #[test]
    fn the_destination_names_the_hub_and_its_interrupt_register() {
        let (upper, lower, host) = destination(&P);
        assert_eq!((upper, lower, host), (0x0000_8000, 0x0180_0090, 0x200));
        let n5 = Platform { nasid: 5, hub_widget: 3, ..P };
        let (upper, lower, host) = destination(&n5);
        assert_eq!((upper, lower, host), (0x0003_8140, 0x0180_0090, 0x205));
    }

    #[test]
    fn program_pins_writes_the_destination_level_device_and_mode() {
        let mut r = Recorder::new();
        let host = |pin: u8| 0x0800_0130 + 8 * pin as u64;
        r.regs.insert(host(0), 0x55); // a stale level and no destination, as devarc leaves it
        program_pins(&mut r, &P);
        let w = r.io_writes();
        assert_eq!(w[0], (0x0800_0030, 4, 0x8000));
        assert_eq!(w[1], (0x0800_0038, 4, 0x0180_0090));
        assert_eq!(w[2], (host(0), 4, 0x2_0000 | 16));
        assert_eq!(w[7], (host(5), 4, 0x2_0000 | 21));
        // device field: three bits per pin; pin 3 is the IOC3 SuperIO pin and names device 2
        let devs = (0 | 1 << 3 | 2 << 6 | 2 << 9 | 4 << 12 | 5 << 15 | 6 << 18 | 7 << 21) as u64;
        assert_eq!(w[10], (0x0800_0120, 4, devs));
        assert_eq!(w[11], (0x0800_0118, 4, 0xff));
    }

    #[test]
    fn program_pins_routes_the_carrier_to_levels_24_to_31_and_each_pin_to_its_own_device() {
        let mut r = Recorder::new();
        program_pins(&mut r, &C);
        let w = r.io_writes();
        let at = |reg: u64| 0x0c00_0000 + reg;
        let host = |pin: u8| at(0x130 + 8 * pin as u64);
        assert_eq!(w.len(), 24, "12 writes per Bridge");
        assert_eq!(w[0].0, 0x0800_0030, "the primary Bridge first, as without a carrier");
        assert_eq!(w[12], (at(0x30), 4, 0x8000));
        assert_eq!(w[13], (at(0x38), 4, 0x0180_0090));
        assert_eq!(w[14], (host(0), 4, 0x2_0000 | 24));
        assert_eq!(w[21], (host(7), 4, 0x2_0000 | 31));
        let devs = (0..8u64).fold(0, |m, d| m | d << (3 * d));
        assert_eq!(w[22], (at(0x120), 4, devs));
        assert_eq!(w[23], (at(0x118), 4, 0xff));
    }

    #[test]
    fn without_a_carrier_program_pins_touches_only_the_primary_bridge() {
        let mut r = Recorder::new();
        program_pins(&mut r, &P);
        assert_eq!(r.io_writes().len(), 12);
        assert!(r.io_writes().iter().all(|&(pa, _, _)| pa < 0x0c00_0000));
    }

    /// A node of two slices, as the HAL keeps them.
    fn node() -> ([Enables; 2], Bridges) {
        ([Enables::default(); 2], Bridges::default())
    }

    #[test]
    fn enabling_a_carrier_pin_keeps_its_own_bridge_mask_apart_from_the_primarys() {
        let mut r = Recorder::new();
        let (mut n, mut br) = node();
        enable_pin(&mut r, &C, &mut br, &mut n, 0, Source::Pin(1));
        enable_pin(&mut r, &C, &mut br, &mut n, 0, Source::CarrierPin(1));
        enable_pin(&mut r, &C, &mut br, &mut n, 0, Source::CarrierPin(4));
        let w = r.io_writes();
        assert_eq!(w[2], (0x0c00_0108, 4, 0b10), "the carrier Bridge's enable");
        assert_eq!(w[3], (0x0100_00a8, 8, ((1u64 << 17) | (1 << 25)).swap_bytes()));
        assert_eq!(w[4], (0x0c00_0108, 4, 0b1_0010));
        disable_pin(&mut r, &C, &mut br, &mut n, Source::CarrierPin(1));
        let w = r.io_writes();
        assert_eq!(w[6], (0x0100_00a8, 8, ((1u64 << 17) | (1 << 28)).swap_bytes()), "the Hub bit goes first");
        assert_eq!(w[7], (0x0c00_0108, 4, 0b1_0000));
        assert_eq!(br.primary, 0b10, "the primary mask is untouched");
    }

    #[test]
    fn a_carrier_pin_is_ignored_on_a_machine_without_one() {
        let mut r = Recorder::new();
        let (mut n, mut br) = node();
        enable_pin(&mut r, &P, &mut br, &mut n, 0, Source::CarrierPin(0));
        disable_pin(&mut r, &P, &mut br, &mut n, Source::CarrierPin(0));
        assert!(r.io_writes().is_empty());
        assert_eq!((br.carrier, n[0].hub0), (0, 0));
    }

    #[test]
    fn enabling_a_pin_sets_the_bridge_and_this_cpus_hub_mask() {
        let mut r = Recorder::new();
        let (mut n, mut br) = node();
        enable_pin(&mut r, &P, &mut br, &mut n, 0, Source::Pin(1));
        enable_pin(&mut r, &P, &mut br, &mut n, 0, Source::Pin(3));
        let w = r.io_writes();
        assert_eq!(w[0], (0x0800_0108, 4, 0b10));
        assert_eq!(w[1], (0x0100_00a8, 8, (1u64 << 17).swap_bytes()));
        assert_eq!(w[3], (0x0100_00a8, 8, ((1u64 << 17) | (1 << 19)).swap_bytes()));
        disable_pin(&mut r, &P, &mut br, &mut n, Source::Pin(1));
        let w = r.io_writes();
        assert_eq!(w[4], (0x0100_00a8, 8, (1u64 << 19).swap_bytes()), "the Hub bit goes first");
        assert_eq!(w[5], (0x0800_0108, 4, 0b1000));
    }

    #[test]
    fn slice_b_takes_a_pin_in_its_own_mask_and_the_bridge_enable_is_the_union_of_both_slices() {
        let mut r = Recorder::new();
        let (mut n, mut br) = node();
        enable_pin(&mut r, &P, &mut br, &mut n, 0, Source::Pin(0));
        enable_pin(&mut r, &P, &mut br, &mut n, 1, Source::Pin(1));
        let w = r.io_writes();
        assert_eq!(w[0], (0x0800_0108, 4, 0b01));
        assert_eq!(w[1], (0x0100_00a8, 8, (1u64 << 16).swap_bytes()), "slice A's mask register");
        assert_eq!(w[2], (0x0800_0108, 4, 0b11), "slice B keeps slice A's pin enabled");
        assert_eq!(w[3], (0x0100_00b8, 8, (1u64 << 17).swap_bytes()), "slice B's mask register");
        assert_eq!((n[0].hub0, n[1].hub0), (1 << 16, 1 << 17));
    }

    #[test]
    fn disabling_a_pin_masks_it_on_whichever_slice_had_it_and_drops_the_bridge_enable_once() {
        let mut r = Recorder::new();
        let (mut n, mut br) = node();
        enable_pin(&mut r, &P, &mut br, &mut n, 1, Source::Pin(1));
        enable_pin(&mut r, &P, &mut br, &mut n, 0, Source::Pin(2));
        let before = r.io_writes().len();
        disable_pin(&mut r, &P, &mut br, &mut n, Source::Pin(1));
        let w = &r.io_writes()[before..];
        assert_eq!(w, [(0x0100_00b8, 8, 0u64.swap_bytes()), (0x0800_0108, 4, 0b100)]);
        assert_eq!((n[0].hub0, n[1].hub0), (1 << 18, 0));
    }

    #[test]
    fn a_slice_the_node_does_not_have_enables_nothing() {
        let mut r = Recorder::new();
        let (mut n, mut br) = node();
        enable_pin(&mut r, &P, &mut br, &mut n[..1], 1, Source::Pin(1));
        assert!(r.io_writes().is_empty());
        assert_eq!(br.primary, 0, "the Bridge is not enabled for a level no slice unmasks");
    }

    #[test]
    fn cpu_b_uses_its_own_ipi_mask_register_in_the_second_bank() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        e.enable_ipi(&mut r, 1);
        assert_eq!(r.io_writes(), [(0x0100_00c0, 8, 2u64.swap_bytes())]);
    }

    #[test]
    fn odd_pins_go_to_slice_b_once_it_runs_and_even_pins_stay_on_slice_a() {
        for pin in 0..8u8 {
            for src in [Source::Pin(pin), Source::CarrierPin(pin)] {
                assert_eq!(device_cpu(&P, &two_by_two(), src, 0b11), Some(pin & 1), "{src:?}");
                assert_eq!(device_cpu(&P, &two_by_two(), src, 0b01), Some(0), "slice B not yet taking interrupts: {src:?}");
                assert_eq!(device_cpu(&P, &one_each(), src, 0b11), Some(0), "one slice: {src:?}");
            }
        }
        assert_eq!(device_cpu(&P, &two_by_two(), Source::Ipi(0), 0b11), None);
    }

    #[test]
    fn a_pin_never_goes_to_another_nodes_processor() {
        // node 1's processors are 2 and 3 with two slices each; the Bridges are on node 0
        let t = two_by_two();
        assert_eq!(device_slice(&P, &t, 0), Some(0));
        assert_eq!(device_slice(&P, &t, 1), Some(1));
        assert_eq!(device_slice(&P, &t, 2), None);
        assert_eq!(device_slice(&P, &t, 3), None);
        assert_eq!(device_slice(&P, &t, 4), None, "no such processor");
        // one slice per node: processor 1 is node 1's
        assert_eq!(device_slice(&P, &one_each(), 1), None);
        let n1 = Platform { nasid: 1, ..P };
        assert_eq!(device_slice(&n1, &t, 0), None);
        assert_eq!(device_slice(&n1, &t, 3), Some(1));
        assert_eq!(device_cpu(&n1, &t, Source::Pin(1), 0b1111), Some(3));
        assert_eq!(device_cpu(&n1, &t, Source::Pin(1), 0b0111), Some(2));
        assert_eq!(device_cpu(&Platform { nasid: 2, ..P }, &t, Source::Pin(1), 0b1111), None, "a node with no processors");
    }

    #[test]
    fn quiesce_masks_every_source_before_anything_can_be_enabled() {
        let mut r = Recorder::new();
        quiesce(&mut r, &P, Some(0x0860_0000));
        let w = r.io_writes();
        for reg in [0xa8, 0xb0, 0xb8, 0xc0] {
            assert!(w.contains(&(0x0100_0000 + reg, 8, 0)), "mask {reg:#x}");
        }
        assert!(w.contains(&(0x0100_0140, 8, 0)) && w.contains(&(0x0100_0148, 8, 0)), "RT comparators off");
        assert!(w.contains(&(0x0800_0108, 4, 0)), "Bridge pins off");
        assert!(w.contains(&(0x0860_0024, 4, 0xffff_ffff)), "IOC3 SIO_IEC");
        let stale: Vec<_> = w.iter().filter(|&&(pa, _, _)| pa == 0x0100_0090).map(|&(_, _, v)| v).collect();
        assert_eq!(stale, (16..24).map(|l: u64| l.swap_bytes()).collect::<Vec<_>>());
    }

    #[test]
    fn quiesce_masks_and_clears_the_carrier_too() {
        let mut r = Recorder::new();
        quiesce(&mut r, &C, None);
        let w = r.io_writes();
        assert!(w.contains(&(0x0c00_0108, 4, 0)), "carrier pins off");
        let stale: Vec<_> = w.iter().filter(|&&(pa, _, _)| pa == 0x0100_0090).map(|&(_, _, v)| v).collect();
        let want: Vec<_> = (0..8u64).flat_map(|p| [16 + p, 24 + p]).map(u64::swap_bytes).collect();
        assert_eq!(stale, want);
    }

    #[test]
    fn dispatch_services_a_carrier_level_as_its_vector() {
        let mut r = Recorder::new();
        let e = Enables { hub0: 1 << 26, ..Default::default() };
        r.queue(PEND0, (1u64 << 26).swap_bytes());
        r.queue(PEND0, 0);
        let mut seen = Vec::new();
        dispatch_bank0(&mut r, || e.hub0, |v| seen.push(v));
        assert_eq!(seen, [0x3a]);
    }

    #[test]
    fn dispatch_services_only_what_this_cpu_enabled_lowest_level_first() {
        let mut r = Recorder::new();
        let e = Enables { hub0: (1 << 17) | (1 << 19), ..Default::default() };
        // levels 5 (not ours), 17 and 19 pending, then nothing
        r.queue(PEND0, ((1u64 << 5) | (1 << 17) | (1 << 19)).swap_bytes());
        r.queue(PEND0, 0);
        let mut seen = Vec::new();
        let n = dispatch_bank0(&mut r, || e.hub0, |v| seen.push(v));
        assert_eq!(seen, [0x31, 0x33]);
        assert_eq!(n, 2);
    }

    #[test]
    fn dispatch_rereads_until_the_bank_is_empty() {
        let mut r = Recorder::new();
        let e = Enables { hub0: 1 << 18, ..Default::default() };
        r.queue(PEND0, (1u64 << 18).swap_bytes());
        r.queue(PEND0, (1u64 << 18).swap_bytes());
        r.queue(PEND0, 0);
        let mut n = 0;
        dispatch_bank0(&mut r, || e.hub0, |_| n += 1);
        assert_eq!(n, 2);
    }

    #[test]
    fn an_interrupt_that_never_clears_cannot_hold_the_cpu() {
        let mut r = Recorder::new();
        let e = Enables { hub0: 1 << 16, ..Default::default() };
        r.regs.insert(PEND0, (1u64 << 16).swap_bytes()); // stuck
        let mut n = 0;
        dispatch_bank0(&mut r, || e.hub0, |_| n += 1);
        assert_eq!(n, MAX_ROUNDS);
        assert!(r.io_writes().is_empty(), "nothing is written to the Hub to acknowledge");
    }

    #[test]
    fn the_high_slot_serves_the_clock_first_then_hub_errors_then_ipis() {
        assert_eq!(high_source(1 << 15 | 1 << 14 | 1 << 11), Some(High::Clock));
        assert_eq!(high_source(1 << 14 | 1 << 11), Some(High::HubError));
        assert_eq!(high_source(1 << 11 | 1 << 10), Some(High::Ipi));
        assert_eq!(high_source(1 << 10 | 1 << 8), None);
        assert_eq!(high_source(1 << 13 | 1 << 12), None, "the RT comparator lines are never enabled");
    }

    #[test]
    fn an_ipi_is_a_second_bank_level_per_target_cpu() {
        let mut r = Recorder::new();
        send_ipi(&mut r, 0b10, 0, &two_by_two());
        send_ipi(&mut r, 0b01, 0, &two_by_two());
        assert_eq!(r.io_writes(), [(0x0100_0090, 8, 0x141u64.swap_bytes()), (0x0100_0090, 8, 0x140u64.swap_bytes())]);
    }

    #[test]
    fn a_processor_on_another_node_is_that_nodes_slice_a_through_its_named_registers() {
        let mut r = Recorder::new();
        send_ipi(&mut r, 0b10, 0, &one_each());
        send_ipi(&mut r, 0b01, 1, &one_each());
        send_ipi(&mut r, 0b10, 1, &one_each());
        assert_eq!(
            r.io_writes(),
            [
                (0x1_0180_0090, 8, 0x140u64.swap_bytes()),
                (0x0180_0090, 8, 0x140u64.swap_bytes()),
                (0x0100_0090, 8, 0x140u64.swap_bytes()),
            ]
        );
    }

    #[test]
    fn an_ipi_to_every_other_processor_of_two_nodes_of_two_reaches_each_slice_of_each_hub() {
        let mut r = Recorder::new();
        // from processor 3 (node 1, slice B) to all of 0, 1 and 2
        send_ipi(&mut r, 0b0111, 3, &two_by_two());
        assert_eq!(
            r.io_writes(),
            [
                (0x0_0180_0090, 8, 0x140u64.swap_bytes()),
                (0x0_0180_0090, 8, 0x141u64.swap_bytes()),
                (0x0100_0090, 8, 0x140u64.swap_bytes()),
            ]
        );
        // from processor 0 to node 1's two slices
        let mut r = Recorder::new();
        send_ipi(&mut r, 0b1100, 0, &two_by_two());
        assert_eq!(r.io_writes(), [(0x1_0180_0090, 8, 0x140u64.swap_bytes()), (0x1_0180_0090, 8, 0x141u64.swap_bytes())]);
    }

    #[test]
    fn an_ipi_reaches_each_of_eight_processors_on_four_nodes_and_none_beyond() {
        let t = Cpus::from_ids(&[0, 1, 2, 3, 4, 5, 6, 7], 2);
        let mut r = Recorder::new();
        send_ipi(&mut r, 0xff, 0, &t);
        let w = r.io_writes();
        assert_eq!(w.len(), 8);
        assert_eq!(w[0], (0x0100_0090, 8, 0x140u64.swap_bytes()), "the sender's own Hub, slice A");
        assert_eq!(w[1], (0x0100_0090, 8, 0x141u64.swap_bytes()));
        assert_eq!(w[6], (0x3_0180_0090, 8, 0x140u64.swap_bytes()), "node 3 by name");
        assert_eq!(w[7], (0x3_0180_0090, 8, 0x141u64.swap_bytes()));
        let mut r = Recorder::new();
        send_ipi(&mut r, 1 << 5, 0, &Cpus::from_ids(&[0, 1, 2, 3], 2));
        assert!(r.io_writes().is_empty(), "processor 5 does not exist");
    }

    #[test]
    fn taking_an_ipi_clears_only_a_pending_level() {
        let mut r = Recorder::new();
        assert!(!take_ipi(&mut r, 0));
        assert!(r.io_writes().is_empty());
        r.regs.insert(0x0100_00a0, 0b10u64.swap_bytes());
        assert!(!take_ipi(&mut r, 0), "slice B's bit is not slice A's");
        assert!(take_ipi(&mut r, 1));
        assert_eq!(r.io_writes(), [(0x0100_0090, 8, 65u64.swap_bytes())]);
    }
}
