//! Bedrock interrupts (design 4.4). Device interrupts all arrive on Cause IP2 from the first pending
//! bank of the Bedrock; a pin of the option head (E, PCI bus 0) raises level `16 + pin` and a pin of the
//! onboard head (F, PCI bus 1) level `24 + pin`, vector `0x20 + level`; a Tezro's second PIC adds its two heads, buses 2 and 3,
//! at levels 32 to 47. IPIs use the second bank on IP3.
//! The kernel dispatches on Cause bits, so an IRQL is a property of the CPU line.
use crate::platform::Platform;
use bedrock::pi;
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
    /// Interrupt pin 0 to 7 of the option head (E).
    Pin(u8),
    /// Interrupt pin 0 to 7 of the onboard head (F).
    IoPin(u8),
    /// Interrupt pin 0 to 7 of PCI bus 2 or 3, the second PIC's heads.
    LaterPin(u8, u8),
    /// One of the VPro's five crossbar interrupts, Bedrock level 10 to 14 (the stage's allocation, `odsy::intr::bedrock_levels`).
    Vpro(u8),
    /// Interprocessor interrupt to CPU slice 0 or 1.
    Ipi(u8),
}

/// The Bedrock level of the VPro's first source: the allocator gives levels from 0 and the kernel reserves 0 to 9, so the board
/// that is allocated first gets 10 to 14 (software expectation). No pin level (16 and up) is among them.
pub const VPRO_FIRST_LEVEL: u8 = 10;
pub const VPRO_SOURCES: u8 = 5;

pub const fn pin_level(pin: u8) -> u8 {
    pi::FIRST_PIN_LEVEL + pin
}

pub const fn io_pin_level(pin: u8) -> u8 {
    pi::FIRST_PIN_LEVEL + bridge::PINS + pin
}

/// The level of a pin of PCI bus `bus`: 16 + pin on bus 0, 8 more on each later bus.
pub const fn bus_pin_level(bus: u8, pin: u8) -> u8 {
    pi::FIRST_PIN_LEVEL + bridge::PINS * bus + pin
}

pub fn vector(s: Source) -> u32 {
    VECTOR_BASE
        + match s {
            Source::Pin(p) => pin_level(p) as u32,
            Source::IoPin(p) => io_pin_level(p) as u32,
            Source::LaterPin(bus, p) => bus_pin_level(bus, p) as u32,
            Source::Vpro(k) => (VPRO_FIRST_LEVEL + k) as u32,
            Source::Ipi(c) => (IPI_LEVEL_BASE + c) as u32,
        }
}

/// `source_of_vector` on a board whose second PIC adds levels 32 to 47; without it those vectors name nothing.
pub fn source_on(p: &Platform, v: u32) -> Option<Source> {
    if let Some(vp) = vpro_source(v) {
        return Some(vp);
    }
    let n = v.checked_sub(VECTOR_BASE + pi::FIRST_PIN_LEVEL as u32)?;
    let bus = (n / bridge::PINS as u32) as u8;
    if (2..p.buses()).contains(&bus) {
        return Some(Source::LaterPin(bus, (n % bridge::PINS as u32) as u8));
    }
    source_of_vector(v)
}

/// The VPro source a vector names, if it is one of its five.
fn vpro_source(v: u32) -> Option<Source> {
    let k = v.checked_sub(VECTOR_BASE + VPRO_FIRST_LEVEL as u32).filter(|k| *k < VPRO_SOURCES as u32)?;
    Some(Source::Vpro(k as u8))
}

pub fn source_of_vector(v: u32) -> Option<Source> {
    if let Some(vp) = vpro_source(v) {
        return Some(vp);
    }
    let level = v.checked_sub(VECTOR_BASE)?;
    match level {
        16..=23 => Some(Source::Pin((level - 16) as u8)),
        24..=31 => Some(Source::IoPin((level - 24) as u8)),
        64 | 65 => Some(Source::Ipi((level - 64) as u8)),
        _ => None,
    }
}

pub fn irql(s: Source) -> u8 {
    match s {
        Source::Pin(_) | Source::IoPin(_) | Source::LaterPin(..) | Source::Vpro(_) => IRQL_DEVICE,
        Source::Ipi(_) => IRQL_IPI,
    }
}

/// `HalGetInterruptVector` takes the bus level, which `HalAssignSlotResources` made the card's
/// Interrupt Line byte: the Bridge pin plus one (level 0 is "no interrupt" to stock miniports). Bus 1
/// is the onboard head, whose devices name their pin the same way, and buses 2 and 3 the second PIC's. The caller checks the bus exists.
pub fn from_bus_level(bus: u32, level: u32) -> Option<(u32, u8)> {
    // the display node names the VPro's flags source by its Bedrock level, which no PCI pin level (1 to 8) can equal
    if let Some(k) = level.checked_sub(VPRO_FIRST_LEVEL as u32).filter(|k| *k < VPRO_SOURCES as u32) {
        return Some((vector(Source::Vpro(k as u8)), IRQL_DEVICE));
    }
    if !(1..=bridge::PINS as u32).contains(&level) {
        return None;
    }
    let pin = level as u8 - 1;
    let source = match bus {
        1 => Source::IoPin(pin),
        2 | 3 => Source::LaterPin(bus as u8, pin),
        _ => Source::Pin(pin),
    };
    Some((vector(source), IRQL_DEVICE))
}

/// The device behind each pin of the PCI head, for the bridge's read-buffer flushing: a card's
/// INTA is at its own device number. The IOC3 is on the other head and has no pin here.
pub fn pin_device(pin: u8) -> u8 {
    pin
}

/// The pin-enable words of the heads. A head has one, whichever processor takes its pins, so the HAL keeps one too.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heads {
    pub bridge: u32,
    /// The onboard head's.
    pub io: u32,
    /// The second PIC's heads, buses 2 and 3.
    pub later: [u32; 2],
}

/// The HAL's copy of what it enabled for one processor: neither the Bridge nor the Hub mask is read back.
#[derive(Default, Clone, Copy)]
pub struct Enables {
    /// First-bank mask of this CPU.
    pub hub0: u64,
    /// Second-bank mask of this CPU (IPIs).
    pub hub1: u64,
}

fn mask_regs(cpu: u8) -> (u64, u64) {
    if cpu == 0 { (pi::INT_MASK0_A, pi::INT_MASK1_A) } else { (pi::INT_MASK0_B, pi::INT_MASK1_B) }
}

/// A processor's two mask registers by name, so any processor can set any other's.
fn named_masks(p: &Platform, at: Position) -> (u64, u64) {
    let (m0, m1) = mask_regs(at.slot());
    (bedrock::named(p.nasid, at.interface(), m0), bedrock::named(p.nasid, at.interface(), m1))
}

/// Writes the pin-enable word of the head that is PCI bus `head`.
fn set_head_enable<B: Backend>(b: &mut B, p: &Platform, head: u8, mask: u32) {
    if p.board.is_pic() {
        if let Some(h) = p.pics().head(head) {
            h.set_enable(b, mask as u64);
        }
    } else {
        let widget = if head == 0 { p.bridge_widget } else { p.io_widget };
        bridge::set_bridge32(b, widget, bridge::INT_ENABLE, mask);
    }
}

/// Phase 0, before Status.IE is ever set: everything the firmware stage may have left armed is
/// masked and cleared. IOC3 sources are masked at the card (`SIO_IEC`).
pub fn quiesce<B: Backend>(b: &mut B, p: &Platform, ioc3_bar: Option<u64>) {
    // the boot processor is on interface 0, whose window is also the local one
    for pi_base in [bedrock::PI, bedrock::PI + pi::PI1_OFFSET] {
        for cpu in 0..2u8 {
            let (m0, m1) = mask_regs(cpu);
            bedrock::set_bedrock64(b, pi_base + m0, 0);
            bedrock::set_bedrock64(b, pi_base + m1, 0);
        }
        for (en, pend) in [(pi::RT_ENABLE_A, pi::RT_PEND_A), (pi::RT_ENABLE_B, pi::RT_PEND_B)] {
            bedrock::set_bedrock64(b, pi_base + en, 0);
            bedrock::set_bedrock64(b, pi_base + pend, 0);
        }
    }
    for bus in 0..p.buses() {
        set_head_enable(b, p, bus, 0);
    }
    if let Some(bar) = ioc3_bar {
        mmio::write32(b, bar + ioc3::SIO_IEC, 0xffff_ffff);
    }
    // a level we own that is already pending is stale
    for pin in 0..bridge::PINS {
        bedrock::set_bedrock64(b, bedrock::PI + pi::INT_PEND_MOD, pin_level(pin) as u64);
        bedrock::set_bedrock64(b, bedrock::PI + pi::INT_PEND_MOD, io_pin_level(pin) as u64);
    }
    for bus in 2..p.buses() {
        for pin in 0..bridge::PINS {
            bedrock::set_bedrock64(b, bedrock::PI + pi::INT_PEND_MOD, bus_pin_level(bus, pin) as u64);
        }
    }
    for k in 0..VPRO_SOURCES {
        bedrock::set_bedrock64(b, bedrock::PI + pi::INT_PEND_MOD, (VPRO_FIRST_LEVEL + k) as u64);
    }
}

/// The bridge's interrupt destination: the Bedrock's widget and the XIO address of `PI_INT_PEND_MOD`
/// split as the widget pair holds it (upper: widget in 19:16, address 47:32 in 15:0; lower:
/// address 31:0) and the 10-bit compression the per-pin host register carries (address 47:38).
pub fn destination(p: &Platform) -> (u32, u32, u32) {
    let a = bedrock::int_pend_mod_xio(p.nasid);
    ((p.bedrock_widget as u32) << 16 | (a >> 32) as u32 & 0xffff, a as u32, (a >> 38) as u32 & 0x3ff)
}

/// Routes every pin of both heads to its Hub level and its device, in clear-packet mode so the Hub bit drops
/// when the pin does. The HAL programs the whole destination itself: the firmware that came
/// before it may not have (devarc does not), and it knows its node.
pub fn program_pins<B: Backend>(b: &mut B, p: &Platform) {
    if p.board.is_pic() {
        let addr = pic::irq::packet_address(p.nasid, 0);
        for bus in 0..p.buses() {
            if let Some(head) = p.pics().head(bus) {
                head.route_pins(b, p.bedrock_widget, bus, addr);
            }
        }
        return;
    }
    let (upper, lower, compressed) = destination(p);
    for (widget, level) in [(p.bridge_widget, pin_level as fn(u8) -> u8), (p.io_widget, io_pin_level)] {
        bridge::set_bridge32(b, widget, bridge::INT_DEST_UPPER, upper);
        bridge::set_bridge32(b, widget, bridge::INT_DEST_LOWER, lower);
        let mut devices = 0u32;
        for pin in 0..bridge::PINS {
            let host = compressed << 8 | level(pin) as u32;
            bridge::set_bridge32(b, widget, bridge::int_host(pin), host);
            devices |= (pin_device(pin) as u32 & 7) << (3 * pin);
        }
        bridge::set_bridge32(b, widget, bridge::INT_DEVICE, devices);
        bridge::set_bridge32(b, widget, bridge::INT_MODE, 0xff);
    }
}

impl Enables {
    /// Enables the interprocessor interrupt of the processor at `at`, whose level is its slot's.
    pub fn enable_ipi<B: Backend>(&mut self, heads: &mut Heads, b: &mut B, p: &Platform, at: Position) {
        self.enable(heads, b, p, at, Source::Ipi(at.slot()));
    }

    pub fn enable<B: Backend>(&mut self, heads: &mut Heads, b: &mut B, p: &Platform, at: Position, s: Source) {
        let (m0, m1) = named_masks(p, at);
        match s {
            Source::Pin(pin) => {
                heads.bridge |= 1 << pin;
                set_head_enable(b, p, 0, heads.bridge);
                self.hub0 |= 1 << pin_level(pin);
                bedrock::set_bedrock64(b, m0, self.hub0);
            }
            Source::IoPin(pin) => {
                heads.io |= 1 << pin;
                set_head_enable(b, p, 1, heads.io);
                self.hub0 |= 1 << io_pin_level(pin);
                bedrock::set_bedrock64(b, m0, self.hub0);
            }
            Source::LaterPin(bus, pin) => {
                let mask = &mut heads.later[bus as usize & 1];
                *mask |= 1 << pin;
                set_head_enable(b, p, bus, *mask);
                self.hub0 |= 1 << bus_pin_level(bus, pin);
                bedrock::set_bedrock64(b, m0, self.hub0);
            }
            Source::Vpro(k) => {
                self.hub0 |= 1 << (VPRO_FIRST_LEVEL + k);
                bedrock::set_bedrock64(b, m0, self.hub0);
            }
            Source::Ipi(c) => {
                self.hub1 |= 1 << c;
                bedrock::set_bedrock64(b, m1, self.hub1);
            }
        }
    }

    pub fn disable<B: Backend>(&mut self, heads: &mut Heads, b: &mut B, p: &Platform, at: Position, s: Source) {
        let (m0, m1) = named_masks(p, at);
        match s {
            Source::Pin(pin) => {
                self.hub0 &= !(1 << pin_level(pin));
                bedrock::set_bedrock64(b, m0, self.hub0);
                heads.bridge &= !(1 << pin);
                set_head_enable(b, p, 0, heads.bridge);
            }
            Source::IoPin(pin) => {
                self.hub0 &= !(1 << io_pin_level(pin));
                bedrock::set_bedrock64(b, m0, self.hub0);
                heads.io &= !(1 << pin);
                set_head_enable(b, p, 1, heads.io);
            }
            Source::LaterPin(bus, pin) => {
                self.hub0 &= !(1 << bus_pin_level(bus, pin));
                bedrock::set_bedrock64(b, m0, self.hub0);
                let mask = &mut heads.later[bus as usize & 1];
                *mask &= !(1 << pin);
                set_head_enable(b, p, bus, *mask);
            }
            Source::Vpro(k) => {
                self.hub0 &= !(1 << (VPRO_FIRST_LEVEL + k));
                bedrock::set_bedrock64(b, m0, self.hub0);
            }
            Source::Ipi(c) => {
                self.hub1 &= !(1 << c);
                bedrock::set_bedrock64(b, m1, self.hub1);
            }
        }
    }
}

/// The processor interface whose pending bank the pins' packets reach (`destination`, `pic::irq::packet_address`).
/// Unknown: whether a head's packets to the second interface's pending-modify register pend in that bank, so a
/// processor of another interface is never given a device interrupt.
pub const DEVICE_INTERFACE: u8 = 0;

/// Levels a pin can raise: 16 to 47, the four heads of a two-PIC board.
const PIN_LEVELS: usize = 32;
const NOT_ASSIGNED: u8 = 0xff;

/// The level a device source raises, none for an IPI.
pub fn device_level(s: Source) -> Option<u8> {
    match s {
        Source::Ipi(_) => None,
        _ => Some((vector(s) - VECTOR_BASE) as u8),
    }
}

/// Whether NT processor `cpu` may take a device interrupt: the boot processor always (as before), and a later one
/// only on the interface the pins' packets reach. `at` holds only this node's positions, so a processor of
/// another node is never named.
fn takes_device_levels(at: &[Position], cpu: usize) -> bool {
    cpu == 0 || at.get(cpu).is_some_and(|p| p.interface() == DEVICE_INTERFACE)
}

/// Which processor serves each pin level. A level is given one processor and keeps it, since a pin enabled on
/// two processors would run its handlers twice.
#[derive(Clone, Copy)]
pub struct Spread {
    cpu: [u8; PIN_LEVELS],
}

impl Default for Spread {
    fn default() -> Self {
        Spread { cpu: [NOT_ASSIGNED; PIN_LEVELS] }
    }
}

impl Spread {
    fn slot(level: u8) -> Option<usize> {
        (level as usize).checked_sub(pi::FIRST_PIN_LEVEL as usize).filter(|&i| i < PIN_LEVELS)
    }

    fn load(&self, cpu: u8) -> usize {
        self.cpu.iter().filter(|&&c| c == cpu).count()
    }

    /// `HalGetInterruptVector`'s affinity for `level`: its processor if it has one, else the started processor
    /// serving the fewest levels (the lowest on a tie). `started` has bit n set once processor n takes interrupts.
    pub fn affinity(&mut self, level: u8, at: &[Position], started: u8) -> u32 {
        let Some(i) = Self::slot(level) else { return 1 };
        if self.cpu[i] == NOT_ASSIGNED {
            let cpu = (0..MAX_CPUS as u8)
                .filter(|&n| started >> n & 1 != 0 && takes_device_levels(at, n as usize))
                .min_by_key(|&n| self.load(n))
                .unwrap_or(0);
            self.cpu[i] = cpu;
        }
        1 << self.cpu[i]
    }

    /// Whether processor `cpu` may enable `level`: a level nobody has yet becomes `cpu`'s, one that has a processor
    /// is enabled there only.
    pub fn admit(&mut self, level: u8, at: &[Position], cpu: usize) -> bool {
        if !takes_device_levels(at, cpu) {
            return false;
        }
        match Self::slot(level) {
            Some(i) if self.cpu[i] == NOT_ASSIGNED => {
                self.cpu[i] = cpu as u8;
                true
            }
            Some(i) => self.cpu[i] as usize == cpu,
            None => true,
        }
    }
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

/// Processors NT can run on one node: two interfaces of two slots each.
pub const MAX_CPUS: usize = 4;

/// Where a processor sits on the node: the value of its CPU number register, bit 0 the slot (A or
/// B) within its processor interface and bit 1 the interface (software expectation: `hubpi.h`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position(pub u8);

impl Position {
    pub const fn slot(self) -> u8 {
        self.0 & 1
    }
    pub const fn interface(self) -> u8 {
        (self.0 >> 1) & 1
    }

    /// The position of the processor that runs this, from the CPU number register of its own window.
    pub fn of_this_cpu<B: Backend>(b: &mut B) -> Position {
        Position(bedrock::bedrock64(b, bedrock::PI + pi::CPU_NUM) as u8 & 3)
    }
}

/// Gives NT processor `number` the lowest fitted position that processors `0..number` do not
/// hold, and returns it. `at[0]` is the boot processor's, read from its register.
pub fn assign_position<B: Backend>(b: &mut B, nasid: u8, at: &mut [Position], number: usize) -> Option<Position> {
    let taken = at[..number].iter().fold(0u8, |m, p| m | 1 << p.0);
    let pos = (0..MAX_CPUS as u8).filter(|&n| taken >> n & 1 == 0).find(|&n| {
        let reg = bedrock::named(nasid, n >> 1, pi::CPU_PRESENT_A + 8 * u64::from(n & 1));
        bedrock::bedrock64(b, reg) & 1 != 0
    })?;
    at[number] = Position(pos);
    Some(at[number])
}

/// Raises the IPI level of each NT processor in `mask` (bit n is the processor at `at[n]`). A
/// processor can name any interface only through the node-named registers: the local window
/// reaches the sender's own interface.
pub fn send_ipi<B: Backend>(b: &mut B, mask: u32, at: impl AsRef<[Position]>, nasid: u8) {
    for (cpu, pos) in at.as_ref().iter().enumerate() {
        if mask & (1 << cpu) != 0 {
            let reg = bedrock::named(nasid, pos.interface(), pi::INT_PEND_MOD);
            bedrock::set_bedrock64(b, reg, (IPI_LEVEL_BASE + pos.slot()) as u64 | PEND_MOD_SET);
        }
    }
}

/// Takes this CPU's IPI: true if its level was pending, and then drops it.
pub fn take_ipi<B: Backend>(b: &mut B, cpu: u8) -> bool {
    let pending = bedrock::bedrock64(b, bedrock::PI + pi::INT_PEND1);
    if pending & (1 << cpu) == 0 {
        return false;
    }
    bedrock::set_bedrock64(b, bedrock::PI + pi::INT_PEND_MOD, (IPI_LEVEL_BASE + cpu) as u64);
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
        let mut pending = bedrock::bedrock64(b, bedrock::PI + pi::INT_PEND0) & enabled();
        if pending == 0 {
            break;
        }
        while pending != 0 {
            let level = pending.trailing_zeros();
            pending &= pending - 1;
            // IRIX's dispatcher stores the level (bit 8 clear, bit 6 the bank) to PI_INT_PEND_MOD before it calls the handler, and the
            // board's handlers never ack at the Hub (chips 9afdf344, graphics-widget-attach.md step 7). Bank 0 only: levels 10 to 14.
            if vpro_source(VECTOR_BASE + level).is_some() {
                bedrock::set_bedrock64(b, bedrock::PI + pi::INT_PEND_MOD, level as u64);
            }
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

    const P: Platform = Platform::ORIGIN300;
    const E: u64 = 0x0e00_0000;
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
        assert_eq!(vector(Source::IoPin(1)), 0x39);
        assert_eq!(source_of_vector(0x39), Some(Source::IoPin(1)));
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
        assert_eq!(from_bus_level(0, 1), Some((0x30, 3)));
        assert_eq!(from_bus_level(0, 8), Some((0x37, 3)));
        assert_eq!(from_bus_level(0, 0), None, "level 0 is no interrupt");
        assert_eq!(from_bus_level(0, 9), None);
        assert_eq!(from_bus_level(1, 2), Some((0x39, 3)), "bus 1's device 1 is the onboard head's pin 1");
    }

    #[test]
    fn a_pin_belongs_to_the_device_of_the_same_number() {
        for pin in 0..8 {
            assert_eq!(pin_device(pin), pin);
        }
    }

    #[test]
    fn the_destination_names_the_bedrock_and_its_interrupt_register() {
        let (upper, lower, host) = destination(&P);
        assert_eq!((upper, lower, host), (0x000a_8000, 0x0180_0090, 0x200));
        let n5 = Platform { nasid: 5, bedrock_widget: 3, ..P };
        let (upper, lower, host) = destination(&n5);
        assert_eq!((upper, lower, host), (0x0003_8280, 0x0180_0090, 0x20a));
    }

    #[test]
    fn program_pins_writes_the_destination_level_device_and_mode() {
        let mut r = Recorder::new();
        let host = |pin: u8| E + 0x130 + 8 * pin as u64;
        r.regs.insert(host(0), 0x55); // a stale level and no destination, as devarc leaves it
        program_pins(&mut r, &P);
        let w = r.io_writes();
        assert_eq!(w[0], (E + 0x30, 4, 0xa_8000));
        assert_eq!(w[1], (E + 0x38, 4, 0x0180_0090));
        assert_eq!(w[2], (host(0), 4, 0x2_0000 | 16));
        assert_eq!(w[7], (host(5), 4, 0x2_0000 | 21));
        // device field: three bits per pin, each naming the device of its number
        let devs = (0 | 1 << 3 | 2 << 6 | 3 << 9 | 4 << 12 | 5 << 15 | 6 << 18 | 7 << 21) as u64;
        assert_eq!(w[10], (E + 0x120, 4, devs));
        assert_eq!(w[11], (E + 0x118, 4, 0xff));
        // the onboard head gets the same destination with its pins on levels 24 to 31
        let f = |off: u64| 0x0f00_0000 + off;
        assert_eq!(w[12], (f(0x30), 4, 0xa_8000));
        assert_eq!(w[14], (f(0x130), 4, 0x2_0000 | 24));
        assert_eq!(w[21], (f(0x130 + 8 * 7), 4, 0x2_0000 | 31));
        assert_eq!((w[22], w[23]), ((f(0x120), 4, devs), (f(0x118), 4, 0xff)));
    }

    const PIC: Platform = Platform {
        board: crate::platform::Board::Origin350,
        bridge_widget: 15,
        io_widget: 15,
        ioc3_device: 1,
        pci_present: 0x1a,
        io_present: 0,
        ..Platform::ORIGIN300
    };
    const HEAD0: u64 = 0x0f00_0000;
    const HEAD1: u64 = 0x0f80_0000;

    #[test]
    fn a_pic_routes_each_heads_pins_to_the_same_levels_the_xbridge_heads_use() {
        let mut r = Recorder::new();
        program_pins(&mut r, &PIC);
        let addr = (1u64 << 47) | 0x0180_0090;
        for (head, first) in [(HEAD0, 16u64), (HEAD1, 24)] {
            for pin in 0..8u64 {
                assert_eq!(r.regs[&(head + 0x130 + 8 * pin)], (first + pin) << 48 | addr);
            }
            assert_eq!(r.regs[&(head + 0x38)] >> 48 & 0xf, 0xa, "the Bedrock's widget");
            assert_eq!(r.regs[&(head + 0x118)], 0xff, "a clear packet on the falling edge");
        }
        assert!(r.io_writes().iter().all(|&(_, bytes, _)| bytes == 8), "only doubleword stores reach a PIC");
    }

    #[test]
    fn a_pics_enables_are_doubleword_writes_to_its_own_head() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        let mut h = Heads::default();
        e.enable(&mut h, &mut r, &PIC, Position(0), Source::Pin(2));
        e.enable(&mut h, &mut r, &PIC, Position(0), Source::IoPin(1));
        let w = r.io_writes();
        assert_eq!(w[0], (HEAD0 + 0x108, 8, 0b100));
        assert_eq!(w[2], (HEAD1 + 0x108, 8, 0b10));
        e.disable(&mut h, &mut r, &PIC, Position(0), Source::Pin(2));
        assert_eq!(r.io_writes()[5], (HEAD0 + 0x108, 8, 0));
    }

    #[test]
    fn quiescing_a_pic_masks_both_heads() {
        let mut r = Recorder::new();
        quiesce(&mut r, &PIC, None);
        let w = r.io_writes();
        assert!(w.contains(&(HEAD0 + 0x108, 8, 0)) && w.contains(&(HEAD1 + 0x108, 8, 0)));
        assert!(w.iter().all(|&(pa, _, _)| pa & 0xff00_0000 != 0x0e00_0000), "no XBridge register is touched");
    }

    const TWO: Platform = Platform { second_widget: 11, second_present: [0x06, 0x02], ..PIC };
    const HEAD2: u64 = 0x0b00_0000;
    const HEAD3: u64 = 0x0b80_0000;

    #[test]
    fn the_second_pics_pins_follow_the_first_pics_levels() {
        assert_eq!([0, 1, 2, 3].map(|b| bus_pin_level(b, 0)), [16, 24, 32, 40]);
        assert_eq!(vector(Source::LaterPin(2, 0)), 0x40);
        assert_eq!(vector(Source::LaterPin(3, 7)), 0x4f);
        assert_eq!(irql(Source::LaterPin(2, 3)), 3);
        assert_eq!((source_on(&TWO, 0x40), source_on(&TWO, 0x4f)), (Some(Source::LaterPin(2, 0)), Some(Source::LaterPin(3, 7))));
        assert_eq!((source_on(&TWO, 0x30), source_on(&TWO, 0x39), source_on(&TWO, 0x50)), (Some(Source::Pin(0)), Some(Source::IoPin(1)), None));
        assert_eq!(source_on(&PIC, 0x40), None, "no second PIC, no such source");
        assert_eq!(from_bus_level(2, 1), Some((0x40, IRQL_DEVICE)));
        assert_eq!(from_bus_level(3, 8), Some((0x4f, IRQL_DEVICE)));
    }

    #[test]
    fn a_two_pic_board_routes_the_second_pics_pins_to_levels_32_to_47() {
        let mut r = Recorder::new();
        program_pins(&mut r, &TWO);
        let addr = (1u64 << 47) | 0x0180_0090;
        for (head, first) in [(HEAD0, 16u64), (HEAD1, 24), (HEAD2, 32), (HEAD3, 40)] {
            for pin in 0..8u64 {
                assert_eq!(r.regs[&(head + 0x130 + 8 * pin)], (first + pin) << 48 | addr);
            }
            assert_eq!(r.regs[&(head + 0x38)] >> 48 & 0xf, 0xa);
            assert_eq!(r.regs[&(head + 0x118)], 0xff);
        }
        assert!(r.io_writes().iter().all(|&(_, bytes, _)| bytes == 8));
        let mut one = Recorder::new();
        program_pins(&mut one, &PIC);
        assert!(one.io_writes().iter().all(|&(pa, _, _)| pa < 0x1000_0000), "one PIC touches no second widget");
    }

    #[test]
    fn quiescing_two_pics_masks_all_four_heads_and_drops_their_stale_levels() {
        let mut r = Recorder::new();
        quiesce(&mut r, &TWO, None);
        let w = r.io_writes();
        for head in [HEAD0, HEAD1, HEAD2, HEAD3] {
            assert!(w.contains(&(head + 0x108, 8, 0)));
        }
        let cleared = |level: u64| w.iter().any(|&(_, _, v)| v == level.swap_bytes());
        assert!(cleared(32) && cleared(47), "the second PIC's levels are dropped");
        let mut one = Recorder::new();
        quiesce(&mut one, &PIC, None);
        assert!(!one.io_writes().iter().any(|&(_, _, v)| v == 47u64.swap_bytes()));
    }

    #[test]
    fn a_later_pins_enable_goes_to_its_own_head_and_its_own_hub_level() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        let mut h = Heads::default();
        e.enable(&mut h, &mut r, &TWO, Position(0), Source::LaterPin(2, 2));
        e.enable(&mut h, &mut r, &TWO, Position(0), Source::LaterPin(3, 1));
        let w = r.io_writes();
        assert_eq!(w[0], (HEAD2 + 0x108, 8, 0b100));
        assert_eq!(w[2], (HEAD3 + 0x108, 8, 0b10));
        assert_eq!(e.hub0, 1 << 34 | 1 << 41);
        e.disable(&mut h, &mut r, &TWO, Position(0), Source::LaterPin(2, 2));
        assert_eq!((e.hub0, h.later), (1 << 41, [0, 0b10]));
        assert_eq!(*r.io_writes().last().unwrap(), (HEAD2 + 0x108, 8, 0));
    }

    #[test]
    fn four_processors_keep_their_own_masks_beside_a_second_pics_levels() {
        let mut r = Recorder::new();
        let mut e = [Enables::default(); MAX_CPUS];
        let mut h = Heads::default();
        for n in 0..MAX_CPUS {
            e[n].enable_ipi(&mut h, &mut r, &TWO, Position(n as u8));
        }
        for bus in 2..4 {
            for pin in 0..8 {
                e[0].enable(&mut h, &mut r, &TWO, Position(0), Source::LaterPin(bus, pin));
            }
        }
        let mut pins = Recorder::new();
        program_pins(&mut pins, &TWO);
        for n in 0..MAX_CPUS {
            let (m0, m1) = named_masks(&TWO, Position(n as u8));
            let hub0 = if n == 0 { 0xffff_u64 << 32 } else { 0 };
            assert_eq!((e[n].hub0, e[n].hub1), (hub0, 1 << (n & 1)), "processor {n}");
            assert_eq!(r.regs[&m1], (1u64 << (n & 1)).swap_bytes(), "processor {n}'s IPI mask is in its own slot");
            assert_eq!(r.regs.get(&m0).copied(), (n == 0).then(|| hub0.swap_bytes()), "only processor 0 takes device levels");
        }
        assert_eq!(h.later, [0xff, 0xff]);
        assert_eq!((r.regs[&(HEAD2 + 0x108)], r.regs[&(HEAD3 + 0x108)]), (0xff, 0xff));
        for (n, head) in [HEAD0, HEAD1, HEAD2, HEAD3].into_iter().enumerate() {
            assert_eq!(pins.regs[&(head + 0x130)] >> 48 & 0xff, 16 + 8 * n as u64, "head {n}'s first level");
        }
    }

    #[test]
    fn two_processors_enabling_pins_of_one_head_keep_each_others_enable_bits() {
        let mut r = Recorder::new();
        let mut h = Heads::default();
        let mut e = [Enables::default(); 2];
        e[0].enable(&mut h, &mut r, &P, Position(0), Source::Pin(1));
        e[1].enable(&mut h, &mut r, &P, Position(1), Source::Pin(3));
        assert_eq!(r.regs[&(E + 0x108)], 0b1010, "the head's word holds both processors' pins");
        assert_eq!((e[0].hub0, e[1].hub0), (1 << 17, 1 << 19));
        e[0].disable(&mut h, &mut r, &P, Position(0), Source::Pin(1));
        assert_eq!(r.regs[&(E + 0x108)], 0b1000, "the other processor's pin stays enabled");
    }

    #[test]
    fn enabling_a_pin_sets_the_bridge_and_this_cpus_hub_mask() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        let mut h = Heads::default();
        e.enable(&mut h, &mut r, &P, Position(0), Source::Pin(1));
        e.enable(&mut h, &mut r, &P, Position(0), Source::Pin(3));
        let w = r.io_writes();
        assert_eq!(w[0], (E + 0x108, 4, 0b10));
        assert_eq!(w[1], (0x0180_00a8, 8, (1u64 << 17).swap_bytes()));
        assert_eq!(w[3], (0x0180_00a8, 8, ((1u64 << 17) | (1 << 19)).swap_bytes()));
        e.disable(&mut h, &mut r, &P, Position(0), Source::Pin(1));
        let w = r.io_writes();
        assert_eq!(w[4], (0x0180_00a8, 8, (1u64 << 19).swap_bytes()), "the Hub bit goes first");
        assert_eq!(w[5], (E + 0x108, 4, 0b1000));
    }

    #[test]
    fn a_head_e_card_on_pin_1_is_enabled_and_dispatched_as_level_17_vector_0x31() {
        // the Interrupt Line byte of a card on pin 1 is the bus level 2; NT asks for its vector, enables it, and the Hub's level 17 reaches it
        let (vector, irql) = from_bus_level(0, bridge::pci::bus_level(1)).unwrap();
        assert_eq!((vector, irql, source_of_vector(vector)), (0x31, IRQL_DEVICE, Some(Source::Pin(1))));
        assert_eq!(device_level(Source::Pin(1)), Some(17));
        let mut r = Recorder::new();
        let mut e = Enables::default();
        e.enable(&mut Heads::default(), &mut r, &P, Position(0), source_of_vector(vector).unwrap());
        assert_eq!(r.io_writes(), [(E + 0x108, 4, 0b10), (0x0180_00a8, 8, (1u64 << 17).swap_bytes())]);
        r.queue(PEND0, (1u64 << 17).swap_bytes());
        r.queue(PEND0, 0);
        let mut seen = Vec::new();
        dispatch_bank0(&mut r, || e.hub0, |v| seen.push(v));
        assert_eq!(seen, [0x31]);
    }

    #[test]
    fn the_vpros_flags_source_is_level_11_vector_0x2b_on_any_bus_and_agrees_with_the_stages_allocator() {
        assert_eq!(odsy::intr::bedrock_levels(0).unwrap().0, [10, 11, 12, 13, 14], "the stage hands out the levels the HAL maps");
        for (bus, level, vector) in [(0, 11, 0x2b), (1, 10, 0x2a), (0, 14, 0x2e)] {
            assert_eq!(from_bus_level(bus, level), Some((vector, IRQL_DEVICE)));
        }
        assert_eq!(from_bus_level(0, 15), None);
        assert_eq!(from_bus_level(0, 9), None);
        assert_eq!((source_of_vector(0x2b), source_on(&P, 0x2e), source_on(&PIC, 0x2a)), (Some(Source::Vpro(1)), Some(Source::Vpro(4)), Some(Source::Vpro(0))));
        assert_eq!(source_of_vector(0x29), None);
        assert_eq!(device_level(Source::Vpro(1)), Some(11));
    }

    #[test]
    fn enabling_a_vpro_source_sets_only_its_hub_level_and_dispatch_drops_the_hub_bit_before_the_handler() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        e.enable(&mut Heads::default(), &mut r, &P, Position(0), Source::Vpro(1));
        assert_eq!(r.io_writes(), [(0x0180_00a8, 8, (1u64 << 11).swap_bytes())], "no bridge enable is written");
        r.queue(PEND0, ((1u64 << 11) | 1 << 17).swap_bytes());
        r.queue(PEND0, 0);
        e.hub0 |= 1 << 17;
        let mut order = Vec::new();
        dispatch_bank0(&mut r, || e.hub0, |v| order.push((v,)));
        assert_eq!(order.iter().map(|o| o.0).collect::<Vec<_>>(), [0x2b, 0x31]);
        let w = r.io_writes();
        assert_eq!(w[1], (0x0100_0090, 8, 11u64.swap_bytes()), "only the VPro's level is cleared by the HAL");
        assert_eq!(w.len(), 2);
        let before = r.io_writes().len();
        e.disable(&mut Heads::default(), &mut r, &P, Position(0), Source::Vpro(1));
        assert_eq!(e.hub0, 1 << 17);
        let w = r.io_writes();
        assert_eq!(w[before..], [(0x0180_00a8, 8, (1u64 << 17).swap_bytes())], "disconnect writes the mask and nothing to PI_INT_PEND_MOD");
    }

    #[test]
    fn every_vpro_level_is_cleared_with_its_bare_level_number_in_bank_0() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        for k in 0..VPRO_SOURCES {
            e.enable(&mut Heads::default(), &mut r, &P, Position(0), Source::Vpro(k));
        }
        let before = r.io_writes().len();
        r.queue(PEND0, (0b1_1111u64 << VPRO_FIRST_LEVEL).swap_bytes());
        r.queue(PEND0, 0);
        let mut seen = Vec::new();
        dispatch_bank0(&mut r, || e.hub0, |v| seen.push(v));
        assert_eq!(seen, [0x2a, 0x2b, 0x2c, 0x2d, 0x2e]);
        let clears: Vec<u64> = r.io_writes()[before..].iter().filter(|w| w.0 == 0x0100_0090).map(|w| w.2.swap_bytes()).collect();
        // value bit 8 clear (a clear, not a raise) and bit 6 clear (the first pending register)
        assert_eq!(clears, [10, 11, 12, 13, 14]);
        assert!(clears.iter().all(|c| c & 0x140 == 0));
    }

    #[test]
    fn quiescing_clears_a_stale_vpro_level() {
        let mut r = Recorder::new();
        quiesce(&mut r, &P, None);
        let cleared: Vec<u64> = r.io_writes().iter().filter(|w| w.0 == 0x0100_0090).map(|w| w.2.swap_bytes()).collect();
        assert!(cleared.windows(5).any(|w| w == [10, 11, 12, 13, 14]));
    }

    #[test]
    fn enabling_an_onboard_pin_sets_the_second_heads_enable_and_its_own_hub_level() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        let mut h = Heads::default();
        e.enable(&mut h, &mut r, &P, Position(0), Source::IoPin(1));
        e.enable(&mut h, &mut r, &P, Position(0), Source::Pin(1));
        let w = r.io_writes();
        assert_eq!(w[0], (0x0f00_0108, 4, 0b10));
        assert_eq!(w[1], (0x0180_00a8, 8, (1u64 << 25).swap_bytes()));
        assert_eq!(w[2], (E + 0x108, 4, 0b10), "the option head keeps its own enable word");
        e.disable(&mut h, &mut r, &P, Position(0), Source::IoPin(1));
        let w = r.io_writes();
        assert_eq!((w[4], w[5]), ((0x0180_00a8, 8, (1u64 << 17).swap_bytes()), (0x0f00_0108, 4, 0)));
    }

    #[test]
    fn a_slot_b_processor_uses_its_own_mask_registers_and_an_ipi_the_second_bank() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        let mut h = Heads::default();
        e.enable(&mut h, &mut r, &P, Position(1), Source::Pin(0));
        e.enable(&mut h, &mut r, &P, Position(1), Source::Ipi(1));
        let w = r.io_writes();
        assert_eq!(w[1].0, 0x0180_00b8);
        assert_eq!(w[2], (0x0180_00c0, 8, 2u64.swap_bytes()));
    }

    #[test]
    fn a_processor_on_the_second_interface_is_set_up_through_that_interfaces_registers() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        let mut h = Heads::default();
        e.enable(&mut h, &mut r, &P, Position(2), Source::Ipi(0));
        assert_eq!(r.io_writes(), [(0x01a0_00b0, 8, 1u64.swap_bytes())]);
    }

    #[test]
    fn quiesce_masks_every_source_before_anything_can_be_enabled() {
        let mut r = Recorder::new();
        quiesce(&mut r, &P, Some(0x0f60_0000));
        let w = r.io_writes();
        for reg in [0xa8, 0xb0, 0xb8, 0xc0] {
            assert!(w.contains(&(0x0100_0000 + reg, 8, 0)), "mask {reg:#x}");
            assert!(w.contains(&(0x0120_0000 + reg, 8, 0)), "interface 1 mask {reg:#x}");
        }
        assert!(w.contains(&(0x0100_0140, 8, 0)) && w.contains(&(0x0100_0148, 8, 0)), "RT comparators off");
        assert!(w.contains(&(E + 0x108, 4, 0)) && w.contains(&(0x0f00_0108, 4, 0)), "both heads' pins off");
        assert!(w.contains(&(0x0f60_0024, 4, 0xffff_ffff)), "IOC3 SIO_IEC");
        let stale: Vec<_> = w.iter().filter(|&&(pa, _, _)| pa == 0x0100_0090).map(|&(_, _, v)| v).collect();
        let expected = (0..8).flat_map(|p: u64| [16 + p, 24 + p]).chain(10..15).map(u64::swap_bytes).collect::<Vec<_>>();
        assert_eq!(stale, expected, "the pin levels, then the VPro's five");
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
    fn an_ipi_is_a_second_bank_level_in_the_target_interface() {
        let mut r = Recorder::new();
        let at = [Position(0), Position(2)];
        send_ipi(&mut r, 0b10, at, 0);
        send_ipi(&mut r, 0b01, at, 0);
        assert_eq!(r.io_writes(), [(0x01a0_0090, 8, 0x140u64.swap_bytes()), (0x0180_0090, 8, 0x140u64.swap_bytes())]);
    }

    #[test]
    fn the_second_slot_of_an_interface_takes_the_next_level() {
        let mut r = Recorder::new();
        send_ipi(&mut r, 0b10, [Position(0), Position(1)], 0);
        assert_eq!(r.io_writes(), [(0x0180_0090, 8, 0x141u64.swap_bytes())]);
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

    #[test]
    fn each_of_four_processors_masks_its_own_ipi_in_its_own_interface_and_slot() {
        let mut r = Recorder::new();
        let mut e = [Enables::default(); MAX_CPUS];
        let mut h = Heads::default();
        for n in 0..MAX_CPUS {
            e[n].enable_ipi(&mut h, &mut r, &P, Position(n as u8));
        }
        let w = r.io_writes();
        let bit = |slot: u64| (1u64 << slot).swap_bytes();
        assert_eq!(w, [(0x0180_00b0, 8, bit(0)), (0x0180_00c0, 8, bit(1)), (0x01a0_00b0, 8, bit(0)), (0x01a0_00c0, 8, bit(1))]);
        assert!(e.iter().all(|e| e.hub0 == 0) && h == Heads::default(), "an IPI mask touches only the second bank");
    }

    #[test]
    fn an_ipi_names_one_of_four_processors_by_interface_and_slot() {
        let mut r = Recorder::new();
        let at = [Position(0), Position(1), Position(2), Position(3)];
        send_ipi(&mut r, 0b1010, at, 0);
        assert_eq!(r.io_writes(), [(0x0180_0090, 8, 0x141u64.swap_bytes()), (0x01a0_0090, 8, 0x141u64.swap_bytes())]);
        let mut r = Recorder::new();
        send_ipi(&mut r, 0b0100, at, 0);
        assert_eq!(r.io_writes(), [(0x01a0_0090, 8, 0x140u64.swap_bytes())]);
    }

    fn fitted(r: &mut Recorder, positions: &[u8]) {
        for &n in positions {
            let reg = bedrock::named(0, n >> 1, pi::CPU_PRESENT_A + 8 * u64::from(n & 1));
            r.regs.insert(reg, 1u64.swap_bytes());
        }
    }

    #[test]
    fn started_processors_take_the_lowest_fitted_positions_not_yet_held() {
        let mut r = Recorder::new();
        fitted(&mut r, &[0, 1, 2, 3]);
        let mut at = [Position(0); MAX_CPUS];
        let got: std::vec::Vec<_> = (1..MAX_CPUS).map(|n| assign_position(&mut r, 0, &mut at, n)).collect();
        assert_eq!(got, [Some(Position(1)), Some(Position(2)), Some(Position(3))]);
        assert_eq!(at, [Position(0), Position(1), Position(2), Position(3)]);
    }

    #[test]
    fn the_boot_processor_in_another_position_is_skipped_and_an_empty_node_gives_none() {
        let mut r = Recorder::new();
        fitted(&mut r, &[0, 2]);
        let mut at = [Position(2), Position(0), Position(0), Position(0)];
        assert_eq!(assign_position(&mut r, 0, &mut at, 1), Some(Position(0)));
        assert_eq!(assign_position(&mut r, 0, &mut at, 2), None, "both fitted positions are held");
        assert_eq!(at[2], Position(0), "nothing is recorded for a processor with no position");
    }

    #[test]
    fn a_processor_reads_its_own_position_from_its_cpu_number_register() {
        for n in 0..4u8 {
            let mut r = Recorder::new();
            r.regs.insert(0x0100_0020, u64::from(n).swap_bytes());
            assert_eq!(Position::of_this_cpu(&mut r), Position(n));
        }
    }

    fn spread_at(positions: [u8; MAX_CPUS]) -> [Position; MAX_CPUS] {
        positions.map(Position)
    }

    #[test]
    fn pin_levels_are_spread_over_the_started_processors_of_the_pins_interface() {
        let at = spread_at([0, 1, 2, 3]);
        let mut s = Spread::default();
        let got: Vec<u32> = (16..22).map(|l| s.affinity(l, &at, 0b1111)).collect();
        assert_eq!(got, [1, 2, 1, 2, 1, 2], "positions 2 and 3 are on the other interface and get none");
    }

    #[test]
    fn a_level_keeps_its_processor_when_another_starts_later() {
        let at = spread_at([0, 1, 2, 3]);
        let mut s = Spread::default();
        assert_eq!(s.affinity(16, &at, 0b0001), 1);
        assert_eq!(s.affinity(17, &at, 0b0001), 1, "one processor started: it takes everything");
        assert_eq!(s.affinity(18, &at, 0b0011), 2, "the second processor has nothing yet");
        assert_eq!(s.affinity(16, &at, 0b0011), 1, "asked again, a level answers as before");
        assert_eq!(s.affinity(18, &at, 0b0001), 2);
    }

    #[test]
    fn an_origin_300s_second_processor_on_the_other_interface_gets_no_device_level() {
        let at = spread_at([0, 2, 0, 0]);
        let mut s = Spread::default();
        for l in 16..24 {
            assert_eq!(s.affinity(l, &at, 0b11), 1, "level {l}");
        }
        assert!(!s.admit(20, &at, 1), "processor 1 is refused a pin even when it asks");
        assert!(s.admit(20, &at, 0));
    }

    #[test]
    fn a_processor_not_started_is_never_chosen_and_an_empty_node_falls_back_to_the_boot_processor() {
        let at = spread_at([0, 1, 2, 3]);
        let mut s = Spread::default();
        assert_eq!(s.affinity(16, &at, 0b0010), 2, "only processor 1 is up");
        assert_eq!(Spread::default().affinity(16, &at, 0), 1);
    }

    #[test]
    fn a_pin_is_enabled_only_on_the_processor_that_serves_it() {
        let at = spread_at([0, 1, 0, 0]);
        let mut s = Spread::default();
        assert_eq!(s.affinity(17, &at, 0b11), 1);
        assert_eq!(s.affinity(18, &at, 0b11), 2);
        assert!(s.admit(17, &at, 0) && !s.admit(17, &at, 1));
        assert!(s.admit(18, &at, 1) && !s.admit(18, &at, 0));
        assert!(s.admit(19, &at, 1), "an unassigned level goes to the first processor that enables it");
        assert!(!s.admit(19, &at, 0));
    }

    #[test]
    fn the_levels_of_a_two_pic_board_are_all_spread() {
        let at = spread_at([0, 1, 2, 3]);
        let mut s = Spread::default();
        for l in 16..48 {
            s.affinity(l, &at, 0b0011);
        }
        assert_eq!((s.load(0), s.load(1)), (16, 16));
        assert_eq!(s.affinity(48, &at, 0b0011), 1, "a level no pin raises is not recorded");
    }

    #[test]
    fn device_sources_have_a_level_and_an_ipi_has_none() {
        assert_eq!(device_level(Source::Pin(3)), Some(19));
        assert_eq!(device_level(Source::IoPin(0)), Some(24));
        assert_eq!(device_level(Source::LaterPin(3, 7)), Some(47));
        assert_eq!(device_level(Source::Ipi(1)), None);
    }

    #[test]
    fn a_node_with_presence_only_on_another_node_gives_no_processor() {
        let mut r = Recorder::new();
        for n in 0..4u8 {
            r.regs.insert(bedrock::named(1, n >> 1, pi::CPU_PRESENT_A + 8 * u64::from(n & 1)), 1u64.swap_bytes());
        }
        let mut at = [Position(0); MAX_CPUS];
        assert_eq!(assign_position(&mut r, 0, &mut at, 1), None, "another node's processors are never started");
    }
}
