//! HEART interrupts (design 6). Device interrupts all arrive on Cause IP2 from HEART's level 0: a
//! Bridge pin raises HEART vector `8 + pin`, NT vector `0x20 + vector`. The kernel dispatches on
//! Cause bits, so an IRQL is a property of the CPU line.
use crate::platform::Platform;
use heart::pi;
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
    /// Bridge interrupt pin 0 to 7.
    Pin(u8),
}

pub fn vector(s: Source) -> u32 {
    match s {
        Source::Pin(p) => VECTOR_BASE + heart::pin_vector(p) as u32,
    }
}

pub fn source_of_vector(v: u32) -> Option<Source> {
    let heart_vector = u8::try_from(v.checked_sub(VECTOR_BASE)?).ok()?;
    heart::vector_pin(heart_vector).map(Source::Pin)
}

pub fn irql(s: Source) -> u8 {
    match s {
        Source::Pin(_) => IRQL_DEVICE,
    }
}

/// `HalGetInterruptVector` takes the bus level, which `HalAssignSlotResources` made the card's
/// Interrupt Line byte: the Bridge pin plus one (level 0 is "no interrupt" to stock miniports).
pub fn from_bus_level(level: u32) -> Option<(u32, u8)> {
    (1..=bridge::PINS as u32).contains(&level).then(|| (vector(Source::Pin(level as u8 - 1)), IRQL_DEVICE))
}

/// The device behind each pin, for the Bridge's read-buffer flushing: pins 0 to 2 and 5 to 7 are
/// the cards' INTA at their own device number; the IOC3's SuperIO pin belongs to its device.
pub fn pin_device(p: &Platform, pin: u8) -> u8 {
    if pin == p.ioc3_pin { p.ioc3_device } else { pin }
}

/// The HAL's copy of what it enabled: neither the Bridge nor HEART's mask is read back.
#[derive(Default, Clone, Copy)]
pub struct Enables {
    pub bridge: u32,
    /// HEART's mask 0 as the HAL set it.
    pub heart: u64,
}

fn heart_pi(reg: u64) -> u64 {
    heart::PI + reg
}

/// Phase 0, before Status.IE is ever set: everything the firmware stage may have left armed is
/// masked and cleared. IOC3 sources are masked at the card (`SIO_IEC`).
pub fn quiesce<B: Backend>(b: &mut B, p: &Platform, ioc3_bar: Option<u64>) {
    heart::set_heart64(b, heart_pi(pi::IMR0), 0);
    bridge::set_bridge32(b, p.bridge_widget, bridge::INT_ENABLE, 0);
    if let Some(bar) = ioc3_bar {
        mmio::write32(b, bar + ioc3::SIO_IEC, 0xffff_ffff);
    }
    // a vector we own that is already pending is stale
    heart::set_heart64(b, heart_pi(pi::CLR_ISR), 0xff << heart::PIN_VECTOR_BASE);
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
}

impl Enables {
    pub fn enable<B: Backend>(&mut self, b: &mut B, p: &Platform, s: Source) {
        let Source::Pin(pin) = s;
        self.bridge |= 1 << pin;
        bridge::set_bridge32(b, p.bridge_widget, bridge::INT_ENABLE, self.bridge);
        self.heart |= 1 << heart::pin_vector(pin);
        heart::set_heart64(b, heart_pi(pi::IMR0), self.heart);
    }

    pub fn disable<B: Backend>(&mut self, b: &mut B, p: &Platform, s: Source) {
        let Source::Pin(pin) = s;
        self.heart &= !(1 << heart::pin_vector(pin));
        heart::set_heart64(b, heart_pi(pi::IMR0), self.heart);
        self.bridge &= !(1 << pin);
        bridge::set_bridge32(b, p.bridge_widget, bridge::INT_ENABLE, self.bridge);
    }
}

/// What the IRQL 7 slot serves, by Cause line: the clock on IP7 and a HEART error on IP6, in that
/// order (HEART's timer on IP5 and its levels 1 and 2 on IP3 and IP4 are never enabled).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum High {
    Clock,
    HeartError,
}

pub fn high_source(cause: u32) -> Option<High> {
    if cause & (1 << 15) != 0 {
        Some(High::Clock)
    } else if cause & heart::cause_bit(4) != 0 {
        Some(High::HeartError)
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
/// here. Returns the number of vectors serviced.
pub fn dispatch_level0<B: Backend>(b: &mut B, mut enabled: impl FnMut() -> u64, mut service: impl FnMut(u32)) -> u32 {
    let mut n = 0;
    for _ in 0..MAX_ROUNDS {
        let mut pending = heart::heart64(b, heart_pi(pi::ISR)) & enabled();
        if pending == 0 {
            break;
        }
        while pending != 0 {
            let v = pending.trailing_zeros();
            pending &= pending - 1;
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
        assert_eq!(vector(Source::Pin(0)), 0x28);
        assert_eq!(vector(Source::Pin(1)), 0x29);
        assert_eq!(vector(Source::Pin(4)), 0x2c);
        assert_eq!(vector(Source::Pin(7)), 0x2f);
        for pin in 0..8 {
            assert_eq!(source_of_vector(vector(Source::Pin(pin))), Some(Source::Pin(pin)));
        }
        for v in [0x00, 0x1f, 0x20, 0x27, 0x30, 0x60, 0x1_0028, 0xff] {
            assert_eq!(source_of_vector(v), None, "{v:#x}");
        }
        assert_eq!(irql(Source::Pin(2)), 3);
    }

    #[test]
    fn bus_levels_are_pins() {
        assert_eq!(from_bus_level(1), Some((0x28, 3)));
        assert_eq!(from_bus_level(8), Some((0x2f, 3)));
        assert_eq!(from_bus_level(0), None, "level 0 is no interrupt");
        assert_eq!(from_bus_level(9), None);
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
        e.enable(&mut r, &P, Source::Pin(1));
        e.enable(&mut r, &P, Source::Pin(4));
        let w = r.io_writes();
        assert_eq!(w[0], (BR + 0x108, 4, 0b10));
        assert_eq!(w[1], (0x0ff1_0000, 8, (1u64 << 9).swap_bytes()));
        assert_eq!(w[3], (0x0ff1_0000, 8, ((1u64 << 9) | (1 << 12)).swap_bytes()));
        e.disable(&mut r, &P, Source::Pin(1));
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
        let e = Enables { heart: (1 << 9) | (1 << 12), ..Default::default() };
        // vectors 5 (not ours), 9 and 12 pending, then nothing
        r.queue(ISR, ((1u64 << 5) | (1 << 9) | (1 << 12)).swap_bytes());
        r.queue(ISR, 0);
        let mut seen = Vec::new();
        let n = dispatch_level0(&mut r, || e.heart, |v| seen.push(v));
        assert_eq!(seen, [0x29, 0x2c]);
        assert_eq!(n, 2);
    }

    #[test]
    fn dispatch_rereads_until_nothing_is_pending() {
        let mut r = Recorder::new();
        let e = Enables { heart: 1 << 10, ..Default::default() };
        r.queue(ISR, (1u64 << 10).swap_bytes());
        r.queue(ISR, (1u64 << 10).swap_bytes());
        r.queue(ISR, 0);
        let mut n = 0;
        dispatch_level0(&mut r, || e.heart, |_| n += 1);
        assert_eq!(n, 2);
    }

    #[test]
    fn an_interrupt_that_never_clears_cannot_hold_the_cpu() {
        let mut r = Recorder::new();
        let e = Enables { heart: 1 << 8, ..Default::default() };
        r.regs.insert(ISR, (1u64 << 8).swap_bytes()); // stuck
        let mut n = 0;
        dispatch_level0(&mut r, || e.heart, |_| n += 1);
        assert_eq!(n, MAX_ROUNDS);
        assert!(r.io_writes().is_empty(), "nothing is written to HEART to acknowledge");
    }

    #[test]
    fn the_high_slot_serves_the_clock_first_then_heart_errors() {
        assert_eq!(high_source(1 << 15 | 1 << 14), Some(High::Clock));
        assert_eq!(high_source(1 << 14), Some(High::HeartError));
        assert_eq!(high_source(1 << 10 | 1 << 8), None);
        assert_eq!(high_source(1 << 13 | 1 << 12 | 1 << 11), None, "levels 1 to 3 are never enabled");
    }
}
