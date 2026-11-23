//! Hub interrupts (design 4.4). Device interrupts all arrive on Cause IP2 from the first pending
//! bank of the Hub; a Bridge pin raises Hub level `16 + pin`, vector `0x20 + level`. IPIs use
//! the second bank on IP3. The kernel dispatches on Cause bits, so an IRQL is a property of the CPU line.
use crate::platform::Platform;
use ip27hw::map::{self, bridge, ioc3, pi};
use ip27hw::{rule, Backend};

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
    /// Bridge interrupt pin 0 to 7.
    Pin(u8),
    /// Interprocessor interrupt to CPU slice 0 or 1.
    Ipi(u8),
}

pub const fn pin_level(pin: u8) -> u8 {
    pi::FIRST_PIN_LEVEL + pin
}

pub fn vector(s: Source) -> u32 {
    VECTOR_BASE
        + match s {
            Source::Pin(p) => pin_level(p) as u32,
            Source::Ipi(c) => (IPI_LEVEL_BASE + c) as u32,
        }
}

pub fn source_of_vector(v: u32) -> Option<Source> {
    let level = v.checked_sub(VECTOR_BASE)?;
    match level {
        16..=23 => Some(Source::Pin((level - 16) as u8)),
        64 | 65 => Some(Source::Ipi((level - 64) as u8)),
        _ => None,
    }
}

pub fn irql(s: Source) -> u8 {
    match s {
        Source::Pin(_) => IRQL_DEVICE,
        Source::Ipi(_) => IRQL_IPI,
    }
}

/// `HalGetInterruptVector` takes the bus level, which `HalAssignSlotResources` made the
/// card's Interrupt Line byte: the Bridge pin.
pub fn from_bus_level(level: u32) -> Option<(u32, u8)> {
    (level < bridge::PINS as u32).then(|| (vector(Source::Pin(level as u8)), IRQL_DEVICE))
}

/// The device behind each pin, for the Bridge's read-buffer flushing: pins 0 to 2 and 5 to 7 are
/// the cards' INTA at their own device number; the IOC3's SuperIO pin belongs to its device.
pub fn pin_device(p: &Platform, pin: u8) -> u8 {
    if pin == p.ioc3_pin { p.ioc3_device } else { pin }
}

/// The HAL's copy of what it enabled: neither the Bridge nor the Hub mask is read back.
#[derive(Default)]
pub struct Enables {
    pub bridge: u32,
    /// First-bank mask of this CPU.
    pub hub0: u64,
    /// Second-bank mask of this CPU (IPIs).
    pub hub1: u64,
}

fn mask_regs(cpu: u8) -> (u64, u64) {
    if cpu == 0 { (pi::INT_MASK0_A, pi::INT_MASK1_A) } else { (pi::INT_MASK0_B, pi::INT_MASK1_B) }
}

/// Phase 0, before Status.IE is ever set: everything the firmware stage may have left armed is
/// masked and cleared. IOC3 sources are masked at the card (`SIO_IEC`).
pub fn quiesce<B: Backend>(b: &mut B, p: &Platform, ioc3_bar: Option<u64>) {
    for cpu in 0..2u8 {
        let (m0, m1) = mask_regs(cpu);
        rule::set_hub64(b, map::HUB_PI + m0, 0);
        rule::set_hub64(b, map::HUB_PI + m1, 0);
    }
    for (en, pend) in [(pi::RT_ENABLE_A, pi::RT_PEND_A), (pi::RT_ENABLE_B, pi::RT_PEND_B)] {
        rule::set_hub64(b, map::HUB_PI + en, 0);
        rule::set_hub64(b, map::HUB_PI + pend, 0);
    }
    rule::set_bridge32(b, p.bridge_widget, bridge::INT_ENABLE, 0);
    if let Some(bar) = ioc3_bar {
        rule::write32(b, bar + ioc3::SIO_IEC, 0xffff_ffff);
    }
    // a level we own that is already pending is stale
    for pin in 0..bridge::PINS {
        rule::set_hub64(b, map::HUB_PI + pi::INT_PEND_MOD, pin_level(pin) as u64);
    }
}

/// Routes every pin to its Hub level and its device, in clear-packet mode so the Hub bit drops
/// when the pin does. The destination address bits the firmware left in each host register
/// are kept: only the level field changes (design 4.9).
pub fn program_pins<B: Backend>(b: &mut B, p: &Platform) {
    let mut devices = 0u32;
    for pin in 0..bridge::PINS {
        let old = rule::bridge32(b, p.bridge_widget, bridge::int_host(pin));
        let new = (old & !bridge::INT_HOST_LEVEL) | pin_level(pin) as u32;
        rule::set_bridge32(b, p.bridge_widget, bridge::int_host(pin), new);
        devices |= (pin_device(p, pin) as u32 & 7) << (3 * pin);
    }
    rule::set_bridge32(b, p.bridge_widget, bridge::INT_DEVICE, devices);
    rule::set_bridge32(b, p.bridge_widget, bridge::INT_MODE, 0xff);
}

impl Enables {
    pub fn enable<B: Backend>(&mut self, b: &mut B, p: &Platform, cpu: u8, s: Source) {
        let (m0, m1) = mask_regs(cpu);
        match s {
            Source::Pin(pin) => {
                self.bridge |= 1 << pin;
                rule::set_bridge32(b, p.bridge_widget, bridge::INT_ENABLE, self.bridge);
                self.hub0 |= 1 << pin_level(pin);
                rule::set_hub64(b, map::HUB_PI + m0, self.hub0);
            }
            Source::Ipi(c) => {
                self.hub1 |= 1 << c;
                rule::set_hub64(b, map::HUB_PI + m1, self.hub1);
            }
        }
    }

    pub fn disable<B: Backend>(&mut self, b: &mut B, p: &Platform, cpu: u8, s: Source) {
        let (m0, m1) = mask_regs(cpu);
        match s {
            Source::Pin(pin) => {
                self.hub0 &= !(1 << pin_level(pin));
                rule::set_hub64(b, map::HUB_PI + m0, self.hub0);
                self.bridge &= !(1 << pin);
                rule::set_bridge32(b, p.bridge_widget, bridge::INT_ENABLE, self.bridge);
            }
            Source::Ipi(c) => {
                self.hub1 &= !(1 << c);
                rule::set_hub64(b, map::HUB_PI + m1, self.hub1);
            }
        }
    }
}

/// Bound on one dispatch, so a source that never clears cannot hold the CPU at IRQL 3 forever.
pub const MAX_ROUNDS: u32 = 16;

/// The IP2 demultiplexer: reads the first pending bank, keeps what this CPU enabled and calls
/// `service` with each vector, lowest level first, until nothing is left or `MAX_ROUNDS` passes.
/// A source is cleared in its device; the Hub bit drops with the Bridge's clear packet, so
/// nothing is written to the Hub here. Returns the number of vectors serviced.
pub fn dispatch_bank0<B: Backend>(b: &mut B, e: &Enables, mut service: impl FnMut(u32)) -> u32 {
    let mut n = 0;
    for _ in 0..MAX_ROUNDS {
        let mut pending = rule::hub64(b, map::HUB_PI + pi::INT_PEND0) & e.hub0;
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
    use ip27hw::rec::Recorder;

    const P: Platform = Platform::ORIGIN200;
    const PEND0: u64 = 0x0100_0098;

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
        for v in [0x00, 0x1f, 0x20, 0x2f, 0x38, 0x5f, 0x62, 0xff] {
            assert_eq!(source_of_vector(v), None, "{v:#x}");
        }
        assert_eq!(irql(Source::Pin(2)), 3);
        assert_eq!(irql(Source::Ipi(0)), 7);
    }

    #[test]
    fn bus_levels_are_pins() {
        assert_eq!(from_bus_level(0), Some((0x30, 3)));
        assert_eq!(from_bus_level(7), Some((0x37, 3)));
        assert_eq!(from_bus_level(8), None);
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
    fn program_pins_keeps_the_destination_and_sets_level_device_and_mode() {
        let mut r = Recorder::new();
        let host = |pin: u8| 0x0800_0000 + 0x130 + 8 * pin as u64;
        r.regs.insert(host(0), 0x1_2a00 | 0x55); // firmware left address bits and a stale level
        r.regs.insert(host(5), 0x0400);
        program_pins(&mut r, &P);
        let w = r.io_writes();
        assert_eq!(w[0], (host(0), 4, 0x1_2a00 | 16));
        assert_eq!(w[5], (host(5), 4, 0x0400 | 21));
        // device field: three bits per pin; pin 3 is the IOC3 SuperIO pin and names device 2
        let devs = (0 | 1 << 3 | 2 << 6 | 2 << 9 | 4 << 12 | 5 << 15 | 6 << 18 | 7 << 21) as u64;
        assert_eq!(w[8], (0x0800_0120, 4, devs));
        assert_eq!(w[9], (0x0800_0118, 4, 0xff));
    }

    #[test]
    fn enabling_a_pin_sets_the_bridge_and_this_cpus_hub_mask() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        e.enable(&mut r, &P, 0, Source::Pin(1));
        e.enable(&mut r, &P, 0, Source::Pin(3));
        let w = r.io_writes();
        assert_eq!(w[0], (0x0800_0108, 4, 0b10));
        assert_eq!(w[1], (0x0100_00a8, 8, (1u64 << 17).swap_bytes()));
        assert_eq!(w[3], (0x0100_00a8, 8, ((1u64 << 17) | (1 << 19)).swap_bytes()));
        e.disable(&mut r, &P, 0, Source::Pin(1));
        let w = r.io_writes();
        assert_eq!(w[4], (0x0100_00a8, 8, (1u64 << 19).swap_bytes()), "the Hub bit goes first");
        assert_eq!(w[5], (0x0800_0108, 4, 0b1000));
    }

    #[test]
    fn cpu_b_uses_its_own_mask_registers_and_an_ipi_the_second_bank() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        e.enable(&mut r, &P, 1, Source::Pin(0));
        e.enable(&mut r, &P, 1, Source::Ipi(1));
        let w = r.io_writes();
        assert_eq!(w[1].0, 0x0100_00b8);
        assert_eq!(w[2], (0x0100_00c0, 8, 2u64.swap_bytes()));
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
    fn dispatch_services_only_what_this_cpu_enabled_lowest_level_first() {
        let mut r = Recorder::new();
        let e = Enables { hub0: (1 << 17) | (1 << 19), ..Default::default() };
        // levels 5 (not ours), 17 and 19 pending, then nothing
        r.queue(PEND0, ((1u64 << 5) | (1 << 17) | (1 << 19)).swap_bytes());
        r.queue(PEND0, 0);
        let mut seen = Vec::new();
        let n = dispatch_bank0(&mut r, &e, |v| seen.push(v));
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
        dispatch_bank0(&mut r, &e, |_| n += 1);
        assert_eq!(n, 2);
    }

    #[test]
    fn an_interrupt_that_never_clears_cannot_hold_the_cpu() {
        let mut r = Recorder::new();
        let e = Enables { hub0: 1 << 16, ..Default::default() };
        r.regs.insert(PEND0, (1u64 << 16).swap_bytes()); // stuck
        let mut n = 0;
        dispatch_bank0(&mut r, &e, |_| n += 1);
        assert_eq!(n, MAX_ROUNDS);
        assert!(r.io_writes().is_empty(), "nothing is written to the Hub to acknowledge");
    }
}
