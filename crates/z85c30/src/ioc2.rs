//! The IOC2's SCC as a driver's two COM ports, over any `mmio::Io` that maps the window starting at channel B's command
//! port: which channel is which port, the clock, and the 16550-shaped register functions a serial core calls. The core
//! holds each port's lock around every call, so a port's state is touched by one caller at a time.
use crate::com::{self, Com};
use crate::{Channel, IOC2_A_CMD, IOC2_B_CMD, IOC2_DMA_SEL};
use core::cell::UnsafeCell;
use mmio::Io;

/// The window starts at channel B's command port; a register's address is its offset from there.
pub const WINDOW: u64 = IOC2_B_CMD;
/// Through the clock select register at +0x38.
pub const WINDOW_LEN: u32 = 0x40;
pub const PORTS: usize = 2;
/// Command and data port of each channel in `Chip::locate` order. B is first and is COM1 when the debugger does not hold
/// it: it is the PROM's console, serial(0) (windy design 5.4, inferred).
const CHANNELS: [Channel; PORTS] = [Channel::new(0, 4), Channel::new(IOC2_A_CMD - WINDOW, IOC2_A_CMD - WINDOW + 4)];
/// Each channel's own two ports: the command port at +0 and the data port at +4 (IOC specification 4.1).
pub const PORT_LEN: u32 = 8;

/// Where a port starts, as the firmware node gives it.
pub const fn port_start(port: usize) -> u64 {
    if port == 0 { IOC2_B_CMD } else { IOC2_A_CMD }
}

/// The clock select register's offset in the window.
pub const DMA_SEL_AT: usize = (IOC2_DMA_SEL - WINDOW) as usize;

/// What `DriverEntry` shares with the register functions, written before any port exists. The magic is nonzero so the
/// static lands in `.data`: LINK32 2.42 gives a `.bss` a raw size and no file offset, and the driver image check refuses it.
struct Globals {
    #[allow(dead_code)]
    magic: u32,
    pclk_hz: u32,
    ports: [Option<Com>; PORTS],
}
struct Shared(UnsafeCell<Globals>);
// SAFETY: a port's entry is used only under that port's lock, and `init` runs before any port is made.
unsafe impl Sync for Shared {}

#[link_section = ".data"]
static STATE: Shared = Shared(UnsafeCell::new(Globals { magic: 0x5343_4331, pclk_hz: 0, ports: [None, None] }));

/// The PCLK the clock select value names, or `None` for the external clock, whose frequency is unknown. The baud generator
/// does not use it (see `PCLK_INDIGO_HZ`).
pub fn pclk_for(dma_sel: u8) -> Option<u32> {
    crate::ioc2_pclk_hz(dma_sel)
}

/// Sets the clock and makes a port state for each channel.
pub fn init(pclk_hz: u32) {
    // SAFETY: called from `map`, before the ports and their locks exist.
    let g = unsafe { &mut *STATE.0.get() };
    g.pclk_hz = pclk_hz;
    for (slot, ch) in g.ports.iter_mut().zip(CHANNELS) {
        *slot = Some(Com::new(ch, pclk_hz));
    }
}

fn with<R: Default>(port: usize, f: impl FnOnce(&mut Com) -> R) -> R {
    if port >= PORTS {
        return R::default();
    }
    // SAFETY: the caller holds the port's lock, and each port has its own entry, so no two callers share one.
    let slot = unsafe { &mut *(&raw mut (*STATE.0.get()).ports).cast::<Option<Com>>().add(port) };
    slot.as_mut().map(f).unwrap_or_default()
}

pub fn divisor(baud: u32) -> Option<u16> {
    com::divisor(unsafe { (*STATE.0.get()).pclk_hz }, baud)
}

pub fn line_control(stop: u8, parity: u8, word: u8) -> Option<u8> {
    com::line_control(stop, parity, word)
}

pub fn set_baud<H: Io>(h: &mut H, port: usize, tc: u16, lcr: u8) {
    with(port, |c| c.set_baud(h, tc, lcr))
}

pub fn reset<H: Io>(h: &mut H, port: usize, mcr: u8) {
    with(port, |c| c.reset(h, mcr))
}

pub fn interrupt_pending<H: Io>(h: &mut H, port: usize) -> bool {
    with(port, |c| c.interrupt_pending(h))
}

pub fn enable_rx_interrupt<H: Io>(h: &mut H, port: usize) {
    with(port, |c| c.enable_rx_interrupt(h))
}

pub fn disable_interrupts<H: Io>(h: &mut H, port: usize) {
    with(port, |c| c.disable_interrupts(h))
}

pub fn set_modem_control<H: Io>(h: &mut H, port: usize, mcr: u8) {
    with(port, |c| c.set_modem_control(h, mcr))
}

pub fn modem_status<H: Io>(h: &mut H, port: usize) -> u8 {
    with(port, |c| c.modem_status(h))
}

pub fn line_status<H: Io>(h: &mut H, port: usize) -> u8 {
    with(port, |c| c.line_status(h))
}

pub fn put<H: Io>(h: &mut H, port: usize, b: u8) {
    with(port, |c| c.put(h, b))
}

pub fn get<H: Io>(h: &mut H, port: usize) -> u8 {
    with(port, |c| c.get(h))
}
