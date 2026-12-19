//! HEART interrupts (design 6). Device interrupts all arrive on Cause IP2 from HEART's level 0: a
//! pin of the onboard Bridge raises HEART vector `8 + pin`, a pin of an expansion's Bridge a vector below 8
//! (`Platform::expansion_vector`), NT vector `0x20 + vector`. The kernel dispatches on
//! Cause bits, so an IRQL is a property of the CPU line.
use crate::platform::Platform;
use heart::pi::{self, imr};
use heart::{bus_error_vector, debugger_vector, ipi_vector};
use mmio::Backend;

/// IRQL of Cause line IP0..IP7 (NTDDK.H: `IPI_LEVEL` 7, `SYNCH_LEVEL` 6; the clock level is a
/// choice). It must not decrease with the line number; `IrqlTable` follows as `ff fe fc f8 f8 f8 f8 00 00`.
pub const LINE_IRQL: [u8; 8] = [1, 2, 3, 7, 7, 7, 7, 7];
pub const IRQL_DEVICE: u8 = 3;
pub const IRQL_HIGH: u8 = 7;
pub const VECTOR_BASE: u32 = 0x20;

pub fn irql_mask() -> [u8; 32] {
    hal_common::irql_mask(&LINE_IRQL)
}

pub fn irql_table() -> [u8; 9] {
    hal_common::irql_table(&LINE_IRQL)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Interrupt pin 0 to 7 of the onboard Bridge, PCI bus 0.
    Pin(u8),
    /// Pin 0 to 7 of the Bridge of PCI bus 1 or 2, an expansion's.
    Expansion(u8, u8),
    /// A level 0 HEART vector a widget raises itself, with no Bridge between (the VPro board's flags source): the stage chose it
    /// and wrote it in the display node.
    Direct(u8),
}

impl Source {
    /// The PCI bus whose Bridge raises it, and the pin.
    fn bus_pin(self) -> Option<(u8, u8)> {
        match self {
            Source::Pin(pin) => Some((0, pin)),
            Source::Expansion(bus, pin) => Some((bus, pin)),
            Source::Direct(_) => None,
        }
    }
}

/// The HEART vector of a source; `None` for an expansion pin no card can raise.
fn heart_vector(p: &Platform, s: Source) -> Option<u8> {
    match s {
        Source::Pin(pin) => Some(heart::pin_vector(pin)),
        Source::Expansion(bus, pin) => p.expansion_vector(bus, pin),
        Source::Direct(v) => p.direct_vector(v).then_some(v),
    }
}

pub fn vector(p: &Platform, s: Source) -> Option<u32> {
    heart_vector(p, s).map(|v| VECTOR_BASE + v as u32)
}

pub fn source_of_vector(p: &Platform, v: u32) -> Option<Source> {
    let heart_vector = u8::try_from(v.checked_sub(VECTOR_BASE)?).ok()?;
    match heart::vector_pin(heart_vector) {
        Some(pin) => Some(Source::Pin(pin)),
        None => p
            .expansion_source(heart_vector)
            .map(|(bus, pin)| Source::Expansion(bus, pin))
            .or_else(|| p.direct_vector(heart_vector).then_some(Source::Direct(heart_vector))),
    }
}

/// The processor a source's interrupts go to once both run: the IOC3's console, keyboard and serial lines and the widgets' own
/// vectors stay on processor 0, the cards' pins go to processor 1. Each vector is in one mask only, as IRIX arms them (chips
/// `platforms/ip30/dual-processor.md` G5).
fn home_cpu(p: &Platform, s: Source) -> u8 {
    match s {
        Source::Pin(pin) if pin != p.ioc3_pin => 1,
        Source::Expansion(..) => 1,
        Source::Pin(_) | Source::Direct(_) => 0,
    }
}

/// `HalGetInterruptVector`'s affinity for an NT vector: its home processor once the second runs, else processor 0.
pub fn affinity(p: &Platform, vector: u32, second_runs: bool) -> u32 {
    match source_of_vector(p, vector) {
        Some(s) if second_runs => 1 << home_cpu(p, s),
        _ => 1,
    }
}

pub fn irql(s: Source) -> u8 {
    match s {
        Source::Pin(_) | Source::Expansion(..) | Source::Direct(_) => IRQL_DEVICE,
    }
}

/// `HalGetInterruptVector` for an Internal interface: the driver passes the HEART vector the stage wrote in its display node as the
/// vector. `None` for a vector that is not a free level 0 one.
pub fn from_direct(p: &Platform, vector: u32) -> Option<(u32, u8)> {
    let v = u8::try_from(vector).ok()?;
    self::vector(p, Source::Direct(v)).map(|nt| (nt, IRQL_DEVICE))
}

/// `HalGetInterruptVector` takes the bus and the bus level, which `HalAssignSlotResources` made the card's
/// Interrupt Line byte: the Bridge pin plus one (level 0 is "no interrupt" to stock miniports). `None` for a bus the
/// machine lacks or a pin no card on it can raise.
pub fn from_bus_level(p: &Platform, bus: u32, level: u32) -> Option<(u32, u8)> {
    if !(1..=bridge::PINS as u32).contains(&level) || bus >= p.buses() as u32 {
        return None;
    }
    let pin = level as u8 - 1;
    let source = if bus == 0 { Source::Pin(pin) } else { Source::Expansion(bus as u8, pin) };
    vector(p, source).map(|v| (v, IRQL_DEVICE))
}

/// The device behind each pin, for the Bridge's read-buffer flushing: pins 0 to 2 and 5 to 7 are
/// the cards' INTA at their own device number; the IOC3's SuperIO pin belongs to its device.
pub fn pin_device(p: &Platform, pin: u8) -> u8 {
    if pin == p.ioc3_pin { p.ioc3_device } else { pin }
}

/// An expansion's pin `d` and `d ^ 4` both belong to device `d`, which is 1 to 3 there.
fn expansion_pin_device(pin: u8) -> u8 {
    pin & 3
}

/// The HAL's copy of what it enabled: neither the Bridge nor HEART's mask is read back.
#[derive(Default, Clone, Copy)]
pub struct Enables {
    /// Interrupt Enable of each PCI bus's Bridge. The register is shared, so one copy serves both processors.
    pub bridge: [u32; crate::platform::MAX_BUSES],
    /// The enabled vectors of widgets that raise their own, whose HEART bit nothing clears but the HAL.
    pub direct: u64,
    /// The device vectors in each processor's mask, as the HAL set them (the IRQL 3 demultiplexer serves only these).
    pub heart: [u64; MAX_CPUS as usize],
    /// Each processor's own vectors: its IPI, debugger stop and bus error.
    pub own: [u64; MAX_CPUS as usize],
}

/// Processors the HAL starts: the Octane has two at most.
pub const MAX_CPUS: u8 = 2;

fn heart_pi(reg: u64) -> u64 {
    heart::PI + reg
}

/// Phase 0, before Status.IE is ever set: everything the firmware stage may have left armed is
/// masked and cleared. IOC3 sources are masked at the card (`SIO_IEC`).
pub fn quiesce<B: Backend>(b: &mut B, p: &Platform, ioc3_bar: Option<u64>) {
    for cpu in 0..MAX_CPUS {
        heart::set_heart64(b, heart_pi(imr(cpu)), 0);
    }
    for bus in 0..p.buses() {
        bridge::set_bridge32(b, p.widget_of(bus).unwrap_or(p.bridge_widget), bridge::INT_ENABLE, 0);
    }
    if let Some(bar) = ioc3_bar {
        mmio::write32(b, bar + ioc3::SIO_IEC, 0xffff_ffff);
    }
    // a vector we own that is already pending is stale
    heart::set_heart64(b, heart_pi(pi::CLR_ISR), p.owned_vectors());
    // a guarded probe in the stage may have latched a bus error, which would bug-check the moment its vector is armed
    heart::set_heart64(b, heart_pi(pi::CLR_ISR), (0..MAX_CPUS).fold(0, |bits, c| bits | own_bits(c)));
    // so do the widget errors an empty-widget probe latched (CAUSE bit 16, WID_ERR_TYPE bit 3)
    heart::clear_widget_errors(b);
}

/// Processor `cpu`'s vectors the HAL arms in its mask: the IRIX kernel arms these and the exception vector 63 in each processor
/// (established, chips `platforms/ip30/dual-processor.md` G5); the HAL leaves 63 and the widget errors alone.
pub const fn own_bits(cpu: u8) -> u64 {
    heart::bit(ipi_vector(cpu)) | heart::bit(debugger_vector(cpu)) | heart::bit(bus_error_vector(cpu))
}

/// The pending bits of the IPIs to the processors in `mask` (bit n is processor n).
fn ipi_bits(mask: u32) -> u64 {
    (0..MAX_CPUS).filter(|c| mask & (1 << c) != 0).fold(0, |bits, c| bits | heart::bit(ipi_vector(c)))
}

/// Raises the IPI of each processor in `mask`: one store sets every bit.
pub fn send_ipi<B: Backend>(b: &mut B, mask: u32) {
    let bits = ipi_bits(mask);
    if bits != 0 {
        heart::set_heart64(b, heart_pi(pi::SET_ISR), bits);
    }
}

/// What a level-2 interrupt (Cause IP4) on a processor was: its IPI, its debugger stop, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Level2 {
    pub ipi: bool,
    pub debugger: bool,
}

/// Takes processor `cpu`'s level-2 vectors: each pending one is cleared before it is served, so a request that arrives
/// meanwhile raises the line again. NT has no debugger stop, so the caller only drops the line for that one.
pub fn take_level2<B: Backend>(b: &mut B, cpu: u8) -> Level2 {
    let (ipi, debugger) = (heart::bit(ipi_vector(cpu)), heart::bit(debugger_vector(cpu)));
    let hit = heart::heart64(b, heart_pi(pi::ISR)) & (ipi | debugger);
    if hit != 0 {
        heart::set_heart64(b, heart_pi(pi::CLR_ISR), hit);
    }
    Level2 { ipi: hit & ipi != 0, debugger: hit & debugger != 0 }
}

/// The Bridge's interrupt destination: HEART's widget and the address of its interrupt packet
/// register, split as the widget pair holds it (upper: widget in 19:16, address 47:32 in 15:0;
/// lower: address 31:0).
pub fn destination(p: &Platform) -> (u32, u32) {
    let (upper, lower) = heart::int_destination();
    (upper & !0xf_0000 | (p.heart_widget as u32) << 16, lower)
}

/// Routes every pin to its HEART vector and its device, in clear-packet mode so HEART's bit drops
/// when the pin does. The HAL programs the whole destination itself: no firmware has to have.
pub fn program_pins<B: Backend>(b: &mut B, p: &Platform) {
    let (upper, lower) = destination(p);
    bridge::set_bridge32(b, p.bridge_widget, bridge::INT_DEST_UPPER, upper);
    bridge::set_bridge32(b, p.bridge_widget, bridge::INT_DEST_LOWER, lower);
    let mut devices = 0u32;
    for pin in 0..bridge::PINS {
        bridge::set_bridge32(b, p.bridge_widget, bridge::int_host(pin), heart::pin_vector(pin) as u32);
        devices |= (pin_device(p, pin) as u32 & 7) << (3 * pin);
    }
    bridge::set_bridge32(b, p.bridge_widget, bridge::INT_DEVICE, devices);
    bridge::set_bridge32(b, p.bridge_widget, bridge::INT_MODE, 0xff);
    for bus in 1..p.buses() {
        program_expansion(b, p, bus, upper, lower);
    }
}

/// The same for an expansion's Bridge, over the pins a card can raise: pins none can raise keep their reset state, since
/// nothing enables them.
fn program_expansion<B: Backend>(b: &mut B, p: &Platform, bus: u8, upper: u32, lower: u32) {
    let widget = p.widget_of(bus).unwrap_or(p.bridge_widget);
    bridge::set_bridge32(b, widget, bridge::INT_DEST_UPPER, upper);
    bridge::set_bridge32(b, widget, bridge::INT_DEST_LOWER, lower);
    let mut devices = 0u32;
    for pin in 0..bridge::PINS {
        if let Some(v) = p.expansion_vector(bus, pin) {
            bridge::set_bridge32(b, widget, bridge::int_host(pin), v as u32);
            devices |= (expansion_pin_device(pin) as u32 & 7) << (3 * pin);
        }
    }
    bridge::set_bridge32(b, widget, bridge::INT_DEVICE, devices);
    bridge::set_bridge32(b, widget, bridge::INT_MODE, 0xff);
}

impl Enables {
    /// Enables a source at its Bridge, then in processor `cpu`'s HEART mask. False, and nothing written, for a pin no card can
    /// raise or a processor the HAL does not start.
    pub fn enable<B: Backend>(&mut self, b: &mut B, p: &Platform, s: Source, cpu: u8) -> bool {
        let Some(v) = heart_vector(p, s) else { return false };
        if cpu >= MAX_CPUS {
            return false;
        }
        if let Some((bus, pin)) = s.bus_pin() {
            let Some(widget) = p.widget_of(bus) else { return false };
            self.bridge[bus as usize] |= 1 << pin;
            bridge::set_bridge32(b, widget, bridge::INT_ENABLE, self.bridge[bus as usize]);
        } else {
            self.direct |= 1 << v;
        }
        let c = cpu as usize;
        self.heart[c] |= 1 << v;
        heart::set_heart64(b, heart_pi(imr(cpu)), self.heart[c] | self.own[c]);
        true
    }

    /// Arms processor `cpu`'s own vectors in its mask, beside the device bits the mask already holds.
    pub fn enable_own<B: Backend>(&mut self, b: &mut B, cpu: u8) {
        let c = cpu as usize;
        self.own[c] = own_bits(cpu);
        heart::set_heart64(b, heart_pi(imr(cpu)), self.heart[c] | self.own[c]);
    }

    /// Takes a source out of processor `cpu`'s mask, and off the Bridge once no processor's mask holds it.
    pub fn disable<B: Backend>(&mut self, b: &mut B, p: &Platform, s: Source, cpu: u8) {
        let Some(v) = heart_vector(p, s) else { return };
        let bridge_side = s.bus_pin().map(|(bus, pin)| (bus, pin, p.widget_of(bus)));
        if cpu >= MAX_CPUS || matches!(bridge_side, Some((_, _, None))) {
            return;
        }
        let c = cpu as usize;
        self.heart[c] &= !(1 << v);
        heart::set_heart64(b, heart_pi(imr(cpu)), self.heart[c] | self.own[c]);
        if self.heart.iter().any(|h| h >> v & 1 != 0) {
            return;
        }
        self.direct &= !(1 << v);
        if let Some((bus, pin, Some(widget))) = bridge_side {
            self.bridge[bus as usize] &= !(1 << pin);
            bridge::set_bridge32(b, widget, bridge::INT_ENABLE, self.bridge[bus as usize]);
        }
    }
}

/// What the IRQL 7 slot serves, by Cause line: the clock on IP7, a HEART error (a bus error among them) on IP6 and an
/// interprocessor interrupt or debugger stop on IP4, in that order (HEART's timer on IP5 and its levels 1 and 3 on IP3 are
/// never enabled).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum High {
    Clock,
    HeartError,
    Ipi,
}

pub fn high_source(cause: u32) -> Option<High> {
    if cause & (1 << 15) != 0 {
        Some(High::Clock)
    } else if cause & heart::cause_bit(4) != 0 {
        Some(High::HeartError)
    } else if cause & heart::cause_bit(2) != 0 {
        Some(High::Ipi)
    } else {
        None
    }
}

/// Bound on one dispatch, so a source that never clears cannot hold the CPU at IRQL 3 forever.
pub const MAX_ROUNDS: u32 = 16;

/// The IP2 demultiplexer: reads HEART's pending bits, keeps what `enabled` says the HAL enabled
/// (asked again each round, since an ISR may disable its own source) and calls `service` with
/// each vector, lowest first, until nothing is left or `MAX_ROUNDS` passes. A source is cleared in
/// its device; the HEART bit drops with the Bridge's clear packet, so nothing is written to HEART
/// here, except for the `direct` vectors of widgets that raise their own: no clear packet is known for them, so HEART's bit is cleared
/// before the service routine runs (unknown: whether the board sends one; clearing first loses nothing either way).
/// Returns the number of vectors serviced.
pub fn dispatch_level0<B: Backend>(b: &mut B, mut enabled: impl FnMut() -> u64, mut direct: impl FnMut() -> u64, mut service: impl FnMut(u32)) -> u32 {
    let mut n = 0;
    for _ in 0..MAX_ROUNDS {
        let mut pending = heart::heart64(b, heart_pi(pi::ISR)) & enabled();
        if pending == 0 {
            break;
        }
        while pending != 0 {
            let v = pending.trailing_zeros();
            pending &= pending - 1;
            if direct() >> v & 1 != 0 {
                heart::set_heart64(b, heart_pi(pi::CLR_ISR), 1 << v);
            }
            service(VECTOR_BASE + v);
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;
    use crate::platform::Expansion;
    use mmio::rec::Recorder;

    const P: Platform = Platform::OCTANE;
    const ISR: u64 = 0x0ff1_0030;
    const BR: u64 = 0x1f00_0000;

    #[test]
    fn the_irql_table_is_the_design_table() {
        assert_eq!(irql_table(), [0xff, 0xfe, 0xfc, 0xf8, 0xf8, 0xf8, 0xf8, 0x00, 0x00]);
        assert!(LINE_IRQL.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn the_mask_picks_the_highest_pending_line() {
        let t = irql_mask();
        assert_eq!(t[0b1000], 7); // IP7 clock
        assert_eq!(t[16 + 0b0100], 3); // IP2 devices
        assert_eq!(t[16 + 0b0110], 3);
        assert_eq!(t[16 + 0b0010], 2);
        assert_eq!(t[16 + 0b0001], 1);
        assert_eq!(t[16 + 0b1000], 7, "the line HEART's level 1 would use is at IRQL 7");
    }

    #[test]
    fn a_device_line_is_masked_at_its_own_irql() {
        let t = irql_table();
        let ip2 = 1 << 2;
        assert_eq!(t[2] & ip2, ip2);
        assert_eq!(t[3] & ip2, 0);
    }

    #[test]
    fn pin_vector_arithmetic() {
        assert_eq!(vector(&P, Source::Pin(0)), Some(0x28));
        assert_eq!(vector(&P, Source::Pin(1)), Some(0x29));
        assert_eq!(vector(&P, Source::Pin(4)), Some(0x2c));
        assert_eq!(vector(&P, Source::Pin(7)), Some(0x2f));
        for pin in 0..8 {
            assert_eq!(source_of_vector(&P, vector(&P, Source::Pin(pin)).unwrap()), Some(Source::Pin(pin)));
        }
        for v in [0x00, 0x1f, 0x30, 0x60, 0x1_0028, 0xff] {
            assert_eq!(source_of_vector(&P, v), None, "{v:#x}");
        }
        assert_eq!(irql(Source::Pin(2)), 3);
    }

    #[test]
    fn a_free_level_0_vector_is_a_direct_source_and_a_bridge_pins_is_not() {
        assert_eq!(vector(&P, Source::Direct(3)), Some(0x23));
        assert_eq!(source_of_vector(&P, 0x23), Some(Source::Direct(3)));
        assert_eq!(vector(&P, Source::Direct(8)), None, "pin 0 of the onboard Bridge");
        assert_eq!(vector(&P, Source::Direct(16)), None, "level 1");
        assert_eq!(vector(&BOTH, Source::Direct(5)), None, "the expansions' pins hold 0 to 7");
        assert_eq!(from_direct(&P, 3), Some((0x23, 3)));
        assert_eq!([from_direct(&P, 8), from_direct(&P, 0x1_0003)], [None, None]);
        assert_eq!(from_direct(&MODULE, 5), None, "the module's six pins hold 0 to 5");
        assert_eq!(from_direct(&MODULE, 6), Some((0x26, 3)));
    }

    #[test]
    fn a_direct_source_enables_only_heart_and_a_pending_one_is_cleared_before_it_is_served() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        assert!(e.enable(&mut r, &P, Source::Direct(4), 0));
        assert_eq!(r.io_writes(), [(0x0ff1_0000, 8, (1u64 << 4).swap_bytes())], "no Bridge register is written");
        assert_eq!((e.heart[0], e.direct), (1 << 4, 1 << 4));
        assert!(!e.enable(&mut r, &P, Source::Direct(9), 0), "a Bridge pin's vector");
        r.queue(ISR, (1u64 << 4).swap_bytes());
        let mut seen = Vec::new();
        let n = dispatch_level0(&mut r, || e.heart[0], || e.direct, |v| seen.push(v));
        assert_eq!((n, seen), (1, std::vec![0x24]));
        assert!(r.io_writes().contains(&(0x0ff1_0028, 8, (1u64 << 4).swap_bytes())), "CLR_ISR before the routine");
        e.disable(&mut r, &P, Source::Direct(4), 0);
        assert_eq!((e.heart[0], e.direct), (0, 0));
    }

    #[test]
    fn bus_levels_are_pins() {
        assert_eq!(from_bus_level(&P, 0, 1), Some((0x28, 3)));
        assert_eq!(from_bus_level(&P, 0, 8), Some((0x2f, 3)));
        assert_eq!(from_bus_level(&P, 0, 0), None, "level 0 is no interrupt");
        assert_eq!(from_bus_level(&P, 0, 9), None);
        assert_eq!(from_bus_level(&P, 1, 2), None, "no bus 1 without an expansion");
    }

    /// The module (widget 13, cards in its three slots) and a one-slot adapter at widget 10.
    const BOTH: Platform = Platform {
        expansions: [Some(Expansion { widget: 13, present: 0b1110 }), Some(Expansion { widget: 10, present: 0b0010 })],
        ..P
    };
    const MODULE: Platform = Platform { expansions: [BOTH.expansions[0], None], ..P };
    const MB: u64 = 0x1d00_0000;
    const AB: u64 = 0x1a00_0000;

    #[test]
    fn an_expansions_pins_take_the_vectors_below_the_onboard_bridges() {
        // the module's devices 1 to 3 reach pins 1 2 3 (INTA) and 5 6 7 (INTB); the adapter's device 1 pins 1 and 5
        let m = [(1, 0x20), (2, 0x21), (3, 0x22), (5, 0x23), (6, 0x24), (7, 0x25)];
        for (pin, v) in m {
            assert_eq!(vector(&BOTH, Source::Expansion(1, pin)), Some(v));
            assert_eq!(source_of_vector(&BOTH, v), Some(Source::Expansion(1, pin)));
        }
        assert_eq!(vector(&BOTH, Source::Expansion(2, 1)), Some(0x26));
        assert_eq!(vector(&BOTH, Source::Expansion(2, 5)), Some(0x27));
        assert_eq!(source_of_vector(&BOTH, 0x27), Some(Source::Expansion(2, 5)));
        for pin in [0, 4] {
            assert_eq!(vector(&BOTH, Source::Expansion(1, pin)), None, "no card at device {pin}");
        }
        assert_eq!(vector(&BOTH, Source::Expansion(3, 1)), None, "no third expansion");
        assert_eq!(vector(&P, Source::Expansion(1, 1)), None);
        assert_eq!(irql(Source::Expansion(1, 1)), 3);
        // the adapter alone is bus 1 and takes the first two vectors
        let adapter = Platform { expansions: [BOTH.expansions[1], None], ..P };
        assert_eq!(vector(&adapter, Source::Expansion(1, 5)), Some(0x21));
    }

    #[test]
    fn a_bus_level_is_a_pin_on_the_bus_that_asked() {
        assert_eq!(from_bus_level(&BOTH, 0, 2), Some((0x29, 3)), "bus 0 is as it was");
        assert_eq!(from_bus_level(&BOTH, 1, 2), Some((0x20, 3)), "the module's INTA of slot 1");
        assert_eq!(from_bus_level(&BOTH, 1, 6), Some((0x23, 3)), "INTB of slot 1");
        assert_eq!(from_bus_level(&BOTH, 2, 2), Some((0x26, 3)));
        assert_eq!(from_bus_level(&BOTH, 1, 1), None, "pin 0: device 0 is refused");
        assert_eq!(from_bus_level(&BOTH, 1, 5), None, "pin 4: device 4 is refused");
        assert_eq!(from_bus_level(&BOTH, 2, 3), None, "the adapter has no device 2");
        assert_eq!(from_bus_level(&BOTH, 3, 2), None);
        assert_eq!(from_bus_level(&MODULE, 2, 2), None);
    }

    #[test]
    fn program_pins_routes_an_expansions_pins_to_its_own_vectors() {
        let mut r = Recorder::new();
        program_pins(&mut r, &MODULE);
        let w = r.io_writes();
        assert_eq!(w.len(), 12 + 2 + 6 + 2, "the onboard Bridge's twelve writes, then the module's");
        let host = |pin: u8| MB + 0x130 + 8 * pin as u64;
        assert_eq!(&w[12..14], [(MB + 0x30, 4, 0x8_0000), (MB + 0x38, 4, 0x80)], "the packet goes to HEART");
        assert_eq!(&w[14..20], [(host(1), 4, 0), (host(2), 4, 1), (host(3), 4, 2), (host(5), 4, 3), (host(6), 4, 4), (host(7), 4, 5)]);
        // pin n and n ^ 4 name device n
        let devs = (1 << 3 | 2 << 6 | 3 << 9 | 1 << 15 | 2 << 18 | 3 << 21) as u64;
        assert_eq!(w[20], (MB + 0x120, 4, devs));
        assert_eq!(w[21], (MB + 0x118, 4, 0xff));
    }

    #[test]
    fn an_expansion_pin_enables_its_own_bridge_and_heart_vector() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        assert!(e.enable(&mut r, &BOTH, Source::Expansion(1, 6), 0));
        assert!(e.enable(&mut r, &BOTH, Source::Expansion(2, 1), 0));
        assert!(e.enable(&mut r, &BOTH, Source::Pin(4), 0));
        let w = r.io_writes();
        assert_eq!(w[0], (MB + 0x108, 4, 1 << 6));
        assert_eq!(w[1], (0x0ff1_0000, 8, (1u64 << 4).swap_bytes()));
        assert_eq!(w[2], (AB + 0x108, 4, 1 << 1));
        assert_eq!(w[3], (0x0ff1_0000, 8, ((1u64 << 4) | (1 << 6)).swap_bytes()));
        assert_eq!(w[4], (BR + 0x108, 4, 1 << 4), "the onboard Bridge's enable is its own");
        e.disable(&mut r, &BOTH, Source::Expansion(1, 6), 0);
        let w = r.io_writes();
        assert_eq!(w[6], (0x0ff1_0000, 8, ((1u64 << 6) | (1 << 12)).swap_bytes()), "HEART's bit goes first");
        assert_eq!(w[7], (MB + 0x108, 4, 0));
        assert_eq!(e.heart[0], (1 << 6) | (1 << 12));
    }

    #[test]
    fn a_pin_no_card_can_raise_is_not_enabled() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        assert!(!e.enable(&mut r, &MODULE, Source::Expansion(1, 0), 0));
        assert!(!e.enable(&mut r, &MODULE, Source::Expansion(2, 1), 0));
        e.disable(&mut r, &MODULE, Source::Expansion(1, 0), 0);
        assert!(r.io_writes().is_empty());
        assert_eq!(e.heart, [0, 0]);
    }

    #[test]
    fn quiesce_silences_the_expansions_and_clears_their_vectors() {
        let mut r = Recorder::new();
        quiesce(&mut r, &BOTH, None);
        let w = r.io_writes();
        assert!(w.contains(&(MB + 0x108, 4, 0)), "the module's pins off");
        assert!(w.contains(&(AB + 0x108, 4, 0)), "the adapter's pins off");
        assert!(w.contains(&(0x0ff1_0028, 8, 0xffffu64.swap_bytes())), "vectors 0 to 15 are the HAL's");
    }

    #[test]
    fn the_ioc3_pin_belongs_to_the_ioc3_device() {
        assert_eq!(pin_device(&P, 4), 2);
        assert_eq!(pin_device(&P, 0), 0);
        assert_eq!(pin_device(&P, 5), 5);
    }

    #[test]
    fn the_destination_names_heart_and_its_interrupt_address() {
        assert_eq!(destination(&P), (0x0008_0000, 0x80));
        assert_eq!(destination(&Platform { heart_widget: 3, ..P }), (0x0003_0000, 0x80));
    }

    #[test]
    fn program_pins_writes_the_destination_vector_device_and_mode() {
        let mut r = Recorder::new();
        let host = |pin: u8| BR + 0x130 + 8 * pin as u64;
        r.regs.insert(host(0), 0x55); // a stale level and no destination
        program_pins(&mut r, &P);
        let w = r.io_writes();
        assert_eq!(w[0], (BR + 0x30, 4, 0x8_0000));
        assert_eq!(w[1], (BR + 0x38, 4, 0x80));
        assert_eq!(w[2], (host(0), 4, 8));
        assert_eq!(w[9], (host(7), 4, 15));
        // device field: three bits per pin; pin 4 is the IOC3 SuperIO pin and names device 2
        let devs = (0 | 1 << 3 | 2 << 6 | 3 << 9 | 2 << 12 | 5 << 15 | 6 << 18 | 7 << 21) as u64;
        assert_eq!(w[10], (BR + 0x120, 4, devs));
        assert_eq!(w[11], (BR + 0x118, 4, 0xff));
    }

    #[test]
    fn enabling_a_pin_sets_the_bridge_and_heart_mask() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        e.enable(&mut r, &P, Source::Pin(1), 0);
        e.enable(&mut r, &P, Source::Pin(4), 0);
        let w = r.io_writes();
        assert_eq!(w[0], (BR + 0x108, 4, 0b10));
        assert_eq!(w[1], (0x0ff1_0000, 8, (1u64 << 9).swap_bytes()));
        assert_eq!(w[3], (0x0ff1_0000, 8, ((1u64 << 9) | (1 << 12)).swap_bytes()));
        e.disable(&mut r, &P, Source::Pin(1), 0);
        let w = r.io_writes();
        assert_eq!(w[4], (0x0ff1_0000, 8, (1u64 << 12).swap_bytes()), "HEART's bit goes first");
        assert_eq!(w[5], (BR + 0x108, 4, 0b10000));
    }

    #[test]
    fn quiesce_masks_every_source_before_anything_can_be_enabled() {
        let mut r = Recorder::new();
        quiesce(&mut r, &P, Some(0x1f60_0000));
        let w = r.io_writes();
        assert!(w.contains(&(0x0ff1_0000, 8, 0)), "HEART mask 0");
        assert!(w.contains(&(BR + 0x108, 4, 0)), "Bridge pins off");
        assert!(w.contains(&(0x1f60_0024, 4, 0xffff_ffff)), "IOC3 SIO_IEC");
        assert!(w.contains(&(0x0ff1_0028, 8, (0xffu64 << 8).swap_bytes())), "the pin vectors' stale bits");
    }

    #[test]
    fn dispatch_services_only_what_the_hal_enabled_lowest_vector_first() {
        let mut r = Recorder::new();
        let e = Enables { heart: [(1 << 9) | (1 << 12), 0], ..Default::default() };
        // vectors 5 (not ours), 9 and 12 pending, then nothing
        r.queue(ISR, ((1u64 << 5) | (1 << 9) | (1 << 12)).swap_bytes());
        r.queue(ISR, 0);
        let mut seen = Vec::new();
        let n = dispatch_level0(&mut r, || e.heart[0], || e.direct, |v| seen.push(v));
        assert_eq!(seen, [0x29, 0x2c]);
        assert_eq!(n, 2);
    }

    #[test]
    fn dispatch_rereads_until_nothing_is_pending() {
        let mut r = Recorder::new();
        let e = Enables { heart: [1 << 10, 0], ..Default::default() };
        r.queue(ISR, (1u64 << 10).swap_bytes());
        r.queue(ISR, (1u64 << 10).swap_bytes());
        r.queue(ISR, 0);
        let mut n = 0;
        dispatch_level0(&mut r, || e.heart[0], || e.direct, |_| n += 1);
        assert_eq!(n, 2);
    }

    #[test]
    fn an_interrupt_that_never_clears_cannot_hold_the_cpu() {
        let mut r = Recorder::new();
        let e = Enables { heart: [1 << 8, 0], ..Default::default() };
        r.regs.insert(ISR, (1u64 << 8).swap_bytes()); // stuck
        let mut n = 0;
        dispatch_level0(&mut r, || e.heart[0], || e.direct, |_| n += 1);
        assert_eq!(n, MAX_ROUNDS);
        assert!(r.io_writes().is_empty(), "nothing is written to HEART to acknowledge");
    }

    #[test]
    fn the_high_slot_serves_the_clock_first_then_heart_errors_then_an_ipi() {
        assert_eq!(high_source(1 << 15 | 1 << 14 | 1 << 12), Some(High::Clock));
        assert_eq!(high_source(1 << 14 | 1 << 12), Some(High::HeartError));
        assert_eq!(high_source(1 << 12), Some(High::Ipi), "level 2 is IP4");
        assert_eq!(high_source(1 << 10 | 1 << 8), None);
        assert_eq!(high_source(1 << 13 | 1 << 11), None, "levels 1 and 3 are never enabled");
    }

    #[test]
    fn each_processor_has_its_own_mask_and_an_ipi_bit_on_level_2() {
        assert_eq!((imr(0), imr(1)), (pi::IMR0, pi::IMR0 + 8));
        assert_eq!((ipi_vector(0), ipi_vector(1)), (46, 47));
        assert_eq!(heart::level_of(ipi_vector(1)), 2, "Cause IP4");
    }

    const IMR1: u64 = 0x0ff1_0008;
    const SET: u64 = 0x0ff1_0020;
    const CLR: u64 = 0x0ff1_0028;

    /// Processor 0's IPI, debugger stop and bus error (46, 42, 59) and processor 1's (47, 43, 60).
    const OWN0: u64 = 1 << 46 | 1 << 42 | 1 << 59;
    const OWN1: u64 = 1 << 47 | 1 << 43 | 1 << 60;

    #[test]
    fn a_processor_arms_its_ipi_debugger_stop_and_bus_error_and_no_other_processors() {
        assert_eq!((own_bits(0), own_bits(1)), (OWN0, OWN1));
        assert_eq!(own_bits(0) & own_bits(1), 0);
        assert_eq!(own_bits(0) & heart::bit(heart::EXC_VECTOR), 0, "vector 63 is left alone");
    }

    #[test]
    fn a_processors_own_vectors_are_armed_in_its_own_mask_beside_its_device_bits() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        e.enable_own(&mut r, 0);
        e.enable(&mut r, &P, Source::Pin(4), 0);
        e.enable_own(&mut r, 1);
        let w = r.io_writes();
        assert_eq!(w[0], (0x0ff1_0000, 8, OWN0.swap_bytes()));
        assert_eq!(w[2], (0x0ff1_0000, 8, (OWN0 | 1 << 12).swap_bytes()), "a device enable keeps the processor's vectors");
        assert_eq!(w[3], (IMR1, 8, OWN1.swap_bytes()));
        assert_eq!(e.heart, [1 << 12, 0], "the demultiplexer's set holds device bits only");
        e.disable(&mut r, &P, Source::Pin(4), 0);
        assert_eq!(r.io_writes()[4], (0x0ff1_0000, 8, OWN0.swap_bytes()), "disabling a device keeps them too");
    }

    #[test]
    fn processor_1s_device_vectors_go_in_its_own_mask_and_not_processor_0s() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        e.enable_own(&mut r, 0);
        e.enable_own(&mut r, 1);
        assert!(e.enable(&mut r, &P, Source::Pin(0), 1));
        let w = r.io_writes();
        assert_eq!(w[2], (BR + 0x108, 4, 1), "the Bridge enables the pin once");
        assert_eq!(w[3], (IMR1, 8, (OWN1 | 1 << 8).swap_bytes()));
        assert_eq!(w.len(), 4, "processor 0's mask is not written");
        assert_eq!(e.heart, [0, 1 << 8]);
        e.disable(&mut r, &P, Source::Pin(0), 1);
        let w = r.io_writes();
        assert_eq!(w[4], (IMR1, 8, OWN1.swap_bytes()));
        assert_eq!(w[5], (BR + 0x108, 4, 0));
        assert_eq!(e.heart, [0, 0]);
    }

    #[test]
    fn a_pin_stays_enabled_at_the_bridge_while_either_processor_holds_it() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        e.enable(&mut r, &P, Source::Pin(1), 0);
        e.enable(&mut r, &P, Source::Pin(1), 1);
        e.disable(&mut r, &P, Source::Pin(1), 1);
        assert!(!r.io_writes().iter().any(|w| w.0 == BR + 0x108 && w.2 == 0), "processor 0 still takes it");
        e.disable(&mut r, &P, Source::Pin(1), 0);
        assert_eq!(*r.io_writes().last().unwrap(), (BR + 0x108, 4, 0));
        let mut d = Enables::default();
        d.enable(&mut r, &P, Source::Direct(4), 0);
        d.enable(&mut r, &P, Source::Direct(4), 1);
        d.disable(&mut r, &P, Source::Direct(4), 0);
        assert_eq!(d.direct, 1 << 4, "the HAL still clears it for processor 1");
    }

    #[test]
    fn a_processor_the_hal_does_not_start_has_no_mask() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        assert!(!e.enable(&mut r, &P, Source::Pin(0), MAX_CPUS));
        assert!(r.io_writes().is_empty());
    }

    #[test]
    fn the_cards_pins_answer_processor_1_once_it_runs_and_the_ioc3_and_widget_sources_stay_on_0() {
        let v = |s| vector(&P, s).unwrap();
        for pin in [0, 1, 2, 3, 5, 6, 7] {
            assert_eq!(affinity(&P, v(Source::Pin(pin)), true), 2, "pin {pin}");
            assert_eq!(affinity(&P, v(Source::Pin(pin)), false), 1, "no second processor yet");
        }
        assert_eq!(affinity(&P, v(Source::Pin(4)), true), 1, "the IOC3's console, keyboard and serial lines");
        assert_eq!(affinity(&P, v(Source::Direct(3)), true), 1, "a widget's own vector");
        assert_eq!(affinity(&BOTH, vector(&BOTH, Source::Expansion(1, 6)).unwrap(), true), 2);
        assert_eq!(affinity(&P, 0x1_0000, true), 1, "not a vector of ours");
    }

    #[test]
    fn an_ipi_request_sets_one_pending_bit_a_processor() {
        let mut r = Recorder::new();
        send_ipi(&mut r, 0b10);
        send_ipi(&mut r, 0b11);
        send_ipi(&mut r, 0b100);
        send_ipi(&mut r, 0);
        assert_eq!(r.io_writes(), [(SET, 8, (1u64 << 47).swap_bytes()), (SET, 8, (3u64 << 46).swap_bytes())]);
    }

    #[test]
    fn taking_level_2_clears_this_processors_pending_bits_only_when_they_are_set() {
        let mut r = Recorder::new();
        r.regs.insert(ISR, (1u64 << 46 | 1 << 43).swap_bytes());
        assert_eq!(take_level2(&mut r, 1), Level2 { ipi: false, debugger: true }, "processor 0's IPI is not processor 1's");
        assert_eq!(r.io_writes(), [(CLR, 8, (1u64 << 43).swap_bytes())]);
        assert_eq!(take_level2(&mut r, 0), Level2 { ipi: true, debugger: false });
        assert_eq!(r.io_writes()[1], (CLR, 8, (1u64 << 46).swap_bytes()));
        let mut idle = Recorder::new();
        assert_eq!(take_level2(&mut idle, 0), Level2::default());
        assert!(idle.io_writes().is_empty(), "nothing pending, nothing cleared");
    }

    #[test]
    fn both_level_2_vectors_pending_are_taken_in_one_clear() {
        let mut r = Recorder::new();
        r.regs.insert(ISR, (1u64 << 46 | 1 << 42 | 1 << 20).swap_bytes());
        assert_eq!(take_level2(&mut r, 0), Level2 { ipi: true, debugger: true });
        assert_eq!(r.io_writes(), [(CLR, 8, (1u64 << 46 | 1 << 42).swap_bytes())], "another level-2 vector is not ours to clear");
    }

    #[test]
    fn quiesce_clears_the_widget_error_a_probe_of_an_empty_widget_latched() {
        let mut r = Recorder::new();
        let (cause, ty) = (heart::PI + heart::pi::CAUSE, heart::widget_err::TYPE);
        r.regs.insert(cause, (1u64 << 16).swap_bytes());
        r.regs.insert(ty, 8u64.swap_bytes());
        quiesce(&mut r, &P, None);
        let w = r.io_writes();
        assert!(w.contains(&(cause, 8, (1u64 << 16).swap_bytes())), "CAUSE bit 16 written back");
        assert!(w.contains(&(ty, 8, 8u64.swap_bytes())), "WID_ERR_TYPE bit 3 written back");
    }

    #[test]
    fn quiesce_masks_and_clears_both_processors() {
        let mut r = Recorder::new();
        quiesce(&mut r, &P, None);
        let w = r.io_writes();
        assert!(w.contains(&(IMR1, 8, 0)), "mask 1");
        assert!(w.contains(&(CLR, 8, (OWN0 | OWN1).swap_bytes())), "stale IPIs, debugger stops and bus errors");
    }
}
