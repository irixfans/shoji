//! `usbohci.sys`: finds every OpenHCI function by its PCI class, takes each over, walks its bus and
//! binds the HID boot keyboards and mice it finds, then lets `ps2port`'s timer carry their events
//! to `kbdclass.sys` and `mouclass.sys`. An EHCI function found beside them (the NEC uPD720101's third
//! function) gives its ports back first. The first controller's interrupt, when its Interrupt Line is set,
//! wakes that poll; the timer is the fallback and the only path for the others.
#![no_std]
#![no_builtins]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(target_arch = "mips")]
use core::arch::asm;
use core::ffi::c_void;
#[cfg(not(test))]
use core::panic::PanicInfo;
use core::ptr::{null_mut, read_volatile, write_volatile};
use mmio::Block;
use ohci::{Ohci, Pool, POOL_BYTES};
use ps2port::{say, say_hex, Chip, IrqSource, Key, NtStatus, Pointer, NO_SUCH_DEVICE, SUCCESS, UNSUCCESSFUL};
use usb::{Bus, HostController};
use usbhid::Hid;

const NAME: &str = "usbohci";
/// PCI class 0c (serial bus), subclass 03 (USB), programming interface 10 (OpenHCI).
const CLASS_OHCI: u32 = 0x000c_0310;
const PCI_CONFIGURATION: u32 = 4;
const PCI_BUS: u32 = 5;
const PCI_COMMAND_MEMORY: u32 = 2;
const PCI_COMMAND_MEMORY_AND_MASTER: u32 = 6;
/// Header type bit 7: the device has functions 1 to 7.
const PCI_MULTIFUNCTION: u32 = 0x80;
/// Status bit 4 (the high half of dword 1): a capability list starts at the pointer in dword 13.
const PCI_STATUS_CAP_LIST: u32 = 0x10;
const PCI_CAP_PCI_X: u32 = 0x07;
/// Devices probed on each bus, as before; 2 buses are the two heads' worth NT numbers.
const DEVICES: u32 = 8;
const BUSES: u32 = 2;
/// OpenHCI functions bound, and EHCI functions looked at: a NEC card has two and one.
const MAX_CONTROLLERS: usize = 4;
const MAX_EHCI: usize = 2;

extern "C" {
    fn HalGetAdapter(desc: *const DeviceDescription, map_registers: *mut u32) -> *mut c_void;
    fn HalAllocateCommonBuffer(adapter: *mut c_void, len: u32, logical: *mut i64, cached: u8) -> *mut c_void;
    fn HalSetBusData(ty: u32, bus: u32, slot: u32, buf: *mut c_void, len: u32) -> u32;
    fn HalFreeCommonBuffer(adapter: *mut c_void, len: u32, logical: u64, va: *mut c_void, cached: u8);
    fn ExQueueWorkItem(item: *mut c_void, queue: u32);
}

/// `DelayedWorkQueue` of `WORK_QUEUE_TYPE`.
const DELAYED_WORK_QUEUE: u32 = 1;
/// How long the hubs are left alone between looks.
const HUB_POLL_MS: u32 = 1000;

/// `DEVICE_DESCRIPTION` of the NT 4.0 DDK, 40 bytes.
#[repr(C)]
struct DeviceDescription {
    version: u32,
    master: u8,
    scatter_gather: u8,
    demand_mode: u8,
    auto_initialize: u8,
    dma_32_bit: u8,
    ignore_count: u8,
    reserved: [u8; 2],
    bus_number: u32,
    dma_channel: u32,
    interface_type: u32,
    dma_width: u32,
    dma_speed: u32,
    maximum_length: u32,
    dma_port: u32,
}

/// One function's mapped registers.
struct Mapped(*mut u8);

impl Block for Mapped {
    fn read8(&mut self, off: u32) -> u8 {
        unsafe { read_volatile(self.0.add(off as usize)) }
    }
    fn write8(&mut self, off: u32, v: u8) {
        unsafe { write_volatile(self.0.add(off as usize), v) }
    }
    fn read32(&mut self, off: u32) -> u32 {
        unsafe { read_volatile(self.0.add(off as usize).cast::<u32>()) }
    }
    fn write32(&mut self, off: u32, v: u32) {
        unsafe { write_volatile(self.0.add(off as usize).cast::<u32>(), v) }
    }
    fn sync(&mut self) {
        barrier();
    }
    fn stall_us(&mut self, us: u32) {
        let mut left = us;
        unsafe {
            while left > 0 {
                let n = left.min(1000);
                ps2port::KeStallExecutionProcessor(n);
                left -= n;
            }
        }
    }
}

/// Orders the cached stores into descriptor memory before the uncached store that starts the controller.
fn barrier() {
    #[cfg(target_arch = "mips")]
    unsafe {
        asm!(".set push", ".set mips2", "sync", ".set pop", options(nostack))
    }
    #[cfg(not(target_arch = "mips"))]
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
}

/// The one common buffer: `va` is where the CPU sees it, `bus` what the controller is given.
struct NtPool {
    va: *mut u8,
    bus: u32,
    adapter: *mut c_void,
    len: u32,
    logical: i64,
}

impl Pool for NtPool {
    fn read32(&self, off: u32) -> u32 {
        unsafe { read_volatile(self.va.add(off as usize).cast::<u32>()) }
    }
    fn write32(&mut self, off: u32, v: u32) {
        unsafe { write_volatile(self.va.add(off as usize).cast::<u32>(), v) }
    }
    fn read(&self, off: u32, out: &mut [u8]) {
        for (i, o) in out.iter_mut().enumerate() {
            *o = unsafe { read_volatile(self.va.add(off as usize + i)) };
        }
    }
    fn write(&mut self, off: u32, data: &[u8]) {
        for (i, &b) in data.iter().enumerate() {
            unsafe { write_volatile(self.va.add(off as usize + i), b) };
        }
    }
    fn bus_base(&self) -> u32 {
        self.bus
    }
}

/// One started controller with its own bus and bound devices.
struct Controller {
    hc: Option<Ohci<Mapped, NtPool>>,
    bus: Bus,
    hid: Hid,
    irq: Option<IrqSource>,
    /// BAR0's mapping, and whether `start` made it and `release` must undo it.
    regs: *mut u8,
    mapped: bool,
    /// The work item has something to do: the poll set `ports` and `leds` first, and the work item owns
    /// `hc`, `bus` and `hid` until it clears this; meanwhile the poll only acknowledges its done queue.
    /// Read and written volatile.
    rescan: bool,
    /// A port changed or a hub is due a look, as opposed to only a keyboard's LEDs to send.
    ports: bool,
    /// Time since the last look at the hubs, by the controller's frame counter.
    hub_wait: usb::Stopwatch,
}

const NO_CONTROLLER: Controller =
    Controller { hc: None, bus: Bus::new(), hid: Hid::new(), irq: None, regs: null_mut(), mapped: false, rescan: false, ports: false, hub_wait: usb::Stopwatch::new() };

/// All the driver's state in one static with a non-zero first word, so it lands in `.data`: the
/// image check refuses a `.bss` section.
struct Globals {
    #[allow(dead_code)]
    magic: u32,
    ctl: [Controller; MAX_CONTROLLERS],
    /// The one interrupt `ps2port` connects; only controllers on it are unmasked.
    irq: Option<IrqSource>,
    /// The one work item that runs the rescans, queued only while `work_active` is clear.
    /// A `WORK_QUEUE_ITEM` of the NT 4.0 DDK, 16 bytes: the list entry, then the routine at 8 and its context at 12.
    work: [usize; 4],
    work_active: bool,
}

static mut G: Globals = Globals { magic: 0x4f48_4349, ctl: [NO_CONTROLLER; MAX_CONTROLLERS], irq: None, work: [0; 4], work_active: false };

fn g() -> &'static mut Globals {
    unsafe { &mut *core::ptr::addr_of_mut!(G) }
}

/// The interrupt a controller on `bus` asks for in its Interrupt Line byte (configuration dword 0x3c). The
/// HAL's level and vector are both that byte; 0 and 0xff mean nothing routed it (unknown: whether any
/// HAL here uses level 0).
fn irq_source_of(bus: u32, cfg_3c: u32) -> Option<IrqSource> {
    match cfg_3c & 0xff {
        0 | 0xff => None,
        line => Some(IrqSource { interface: PCI_BUS, bus, level: line, vector: line }),
    }
}

/// The interrupt to connect: the first started controller that has one. Another controller's own line is
/// not connected, so it stays masked and the timer polls it.
fn connected_line(lines: impl Iterator<Item = Option<IrqSource>>) -> Option<IrqSource> {
    lines.flatten().next()
}

fn on_line(controller: Option<IrqSource>, line: Option<IrqSource>) -> bool {
    line.is_some() && controller == line
}

/// A controller needs the work item when a root port changed, or every [`HUB_POLL_MS`] when a hub sits on
/// its bus (a hub's port changes are only seen by asking it).
fn wants_rescan(root_changed: bool, hub_wait_ms: u32, has_hub: bool) -> bool {
    root_changed || (has_hub && hub_wait_ms >= HUB_POLL_MS)
}

fn flag(f: &bool) -> bool {
    unsafe { read_volatile(f) }
}

fn set_flag(f: &mut bool, v: bool) {
    unsafe { write_volatile(f, v) }
}

/// Runs at PASSIVE_LEVEL in a system thread: the rescans block for descriptor reads and port resets, which
/// a deferred routine must not.
unsafe extern "C" fn rescan_worker(_ctx: *mut c_void) {
    for c in g().ctl.iter_mut() {
        if !flag(&c.rescan) {
            continue;
        }
        if let Some(hc) = c.hc.as_mut() {
            if flag(&c.ports) {
                let r = c.hid.rescan(hc, &mut c.bus);
                if !r.is_empty() {
                    say_hex(NAME, "devices removed ", Some(r.removed));
                    say_hex(NAME, "devices added ", Some(r.added));
                }
                c.hub_wait.restart();
                set_flag(&mut c.ports, false);
            }
            c.hid.sync_leds(hc);
        }
        // the bus and HID state must be written before the poll may touch them again
        barrier();
        set_flag(&mut c.rescan, false);
    }
    barrier();
    set_flag(&mut g().work_active, false);
}

/// From the deferred routine: hands the marked controllers to the work item, unless it is already queued.
unsafe fn queue_rescan() {
    let gl = g();
    if flag(&gl.work_active) {
        return;
    }
    set_flag(&mut gl.work_active, true);
    gl.work = [0, 0, rescan_worker as *const () as usize, 0];
    ExQueueWorkItem(gl.work.as_mut_ptr().cast(), DELAYED_WORK_QUEUE);
}

/// A PCI function the scan wants: its bus, NT slot number (device | function << 5), BAR0 as a bus address and
/// configuration dword 0x3c.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Func {
    bus: u32,
    slot: u32,
    bar: u32,
    cfg_3c: u32,
}

const NO_FUNC: Func = Func { bus: 0, slot: 0, bar: 0, cfg_3c: 0 };

struct Found {
    ohci: [Func; MAX_CONTROLLERS],
    n_ohci: usize,
    ehci: [Func; MAX_EHCI],
    n_ehci: usize,
    /// OpenHCI functions left out for carrying a PCI-X capability.
    n_pci_x: usize,
}

/// Whether the function lists a PCI-X capability. A PCI-X head has no 32-bit DMA window and a driver cannot read
/// the head's mode, so such a function is refused on any bus.
fn has_pci_x_capability(cfg: &[u32; 64], bytes: u32) -> bool {
    if cfg[1] >> 16 & PCI_STATUS_CAP_LIST == 0 {
        return false;
    }
    let mut at = cfg[13] & 0xfc;
    // the walk's bound stops a list that loops
    for _ in 0..48 {
        if at < 0x40 || at + 4 > bytes.min(256) {
            return false;
        }
        let d = cfg[at as usize / 4];
        if d & 0xff == PCI_CAP_PCI_X {
            return true;
        }
        at = d >> 8 & 0xfc;
    }
    false
}

/// Every OpenHCI and EHCI function with a memory BAR on buses 0 and 1. Functions 1 to 7 are read only when
/// function 0 says the device has them. `read` fills the 256-byte configuration space of a bus and slot and
/// returns the bytes it had, 0 for none.
fn find_functions(read: &mut dyn FnMut(u32, u32, &mut [u32; 64]) -> u32) -> Found {
    let mut found = Found { ohci: [NO_FUNC; MAX_CONTROLLERS], n_ohci: 0, ehci: [NO_FUNC; MAX_EHCI], n_ehci: 0, n_pci_x: 0 };
    let mut cfg = [0u32; 64];
    for bus in 0..BUSES {
        for device in 0..DEVICES {
            let mut functions = 1;
            let mut function = 0;
            while function < functions {
                let slot = device | function << 5;
                function += 1;
                let n = read(bus, slot, &mut cfg);
                // an empty function reads vendor 0xffff (or 0 from a HAL that zero-fills)
                if n < 0x14 || cfg[0] & 0xffff == 0xffff || cfg[0] & 0xffff == 0 {
                    continue;
                }
                if slot == device && cfg[3] >> 16 & PCI_MULTIFUNCTION != 0 {
                    functions = 8;
                }
                if cfg[4] & 1 != 0 {
                    continue;
                }
                let f = Func { bus, slot, bar: cfg[4] & !0xf, cfg_3c: if n >= 0x40 { cfg[15] } else { 0 } };
                if cfg[2] >> 8 == CLASS_OHCI && has_pci_x_capability(&cfg, n) {
                    found.n_pci_x += 1;
                } else if cfg[2] >> 8 == CLASS_OHCI && found.n_ohci < MAX_CONTROLLERS {
                    found.ohci[found.n_ohci] = f;
                    found.n_ohci += 1;
                } else if cfg[2] >> 8 == ehci::CLASS_EHCI && found.n_ehci < MAX_EHCI {
                    found.ehci[found.n_ehci] = f;
                    found.n_ehci += 1;
                }
            }
        }
    }
    found
}

/// Turns on the function's decode (`command` bits) and maps its BAR0. Returns the pointer and whether this
/// call mapped it, which the caller must undo.
unsafe fn map_function(f: &Func, command: u32) -> Result<(*mut u8, bool), NtStatus> {
    if f.bar == 0 {
        say_hex(NAME, "function without a BAR0, slot ", Some(f.slot));
        return Err(NO_SUCH_DEVICE);
    }
    // the vendor and device words are read-only, the status word writes 0
    let mut cfg = [0u32; 2];
    ps2port::HalGetBusData(PCI_CONFIGURATION, f.bus, f.slot, cfg.as_mut_ptr().cast(), 8);
    cfg[1] = (cfg[1] & 0xffff) | command;
    HalSetBusData(PCI_CONFIGURATION, f.bus, f.slot, cfg.as_mut_ptr().cast(), 8);
    let mut space = 0u32;
    let mut pa = 0i64;
    if ps2port::HalTranslateBusAddress(PCI_BUS, f.bus, f.bar as i64, &mut space, &mut pa) == 0 {
        say_hex(NAME, "cannot translate the BAR of slot ", Some(f.slot));
        return Err(UNSUCCESSFUL);
    }
    // address space 1: the HAL's pointer is already mapped
    let p = if space != 0 { pa as u32 as *mut u8 } else { ps2port::MmMapIoSpace(pa, 0x1000, 0).cast::<u8>() };
    if p.is_null() {
        say_hex(NAME, "cannot map slot ", Some(f.slot));
        return Err(UNSUCCESSFUL);
    }
    Ok((p, space == 0))
}

/// Gives the root ports of an EHCI function back to its OpenHCI companions.
unsafe fn release_ehci(f: &Func) {
    let Ok((p, mapped)) = map_function(f, PCI_COMMAND_MEMORY) else { return };
    say_hex(NAME, "EHCI function at slot ", Some(f.slot));
    say(NAME, match ehci::release_ports(&mut Mapped(p)) {
        ehci::Release::AlreadyClear => "EHCI leaves the ports to the OpenHCI controllers",
        ehci::Release::Cleared => "EHCI configure flag cleared, ports go to the OpenHCI controllers",
        ehci::Release::NotEhci => "that function is not an EHCI",
        ehci::Release::Stuck => "EHCI configure flag stays set, its ports are out of reach",
    });
    if mapped {
        ps2port::MmUnmapIoSpace(p.cast(), 0x1000);
    }
}

/// One page of controller memory below the Bridge's direct map, as a bus master with scatter/gather.
unsafe fn alloc_pool(bus: u32) -> Option<NtPool> {
    let desc = DeviceDescription {
        version: 0,
        master: 1,
        scatter_gather: 1,
        demand_mode: 0,
        auto_initialize: 0,
        dma_32_bit: 1,
        ignore_count: 0,
        reserved: [0; 2],
        bus_number: bus,
        dma_channel: 0,
        interface_type: PCI_BUS,
        dma_width: 0,
        dma_speed: 0,
        maximum_length: 0x1000,
        dma_port: 0,
    };
    let mut regs = 0u32;
    let adapter = HalGetAdapter(&desc, &mut regs);
    if adapter.is_null() {
        say(NAME, "no DMA adapter");
        return None;
    }
    let mut logical = 0i64;
    let len = 0x1000.max(POOL_BYTES);
    let va = HalAllocateCommonBuffer(adapter, len, &mut logical, 0);
    if va.is_null() {
        say(NAME, "no common buffer");
        return None;
    }
    Some(NtPool { va: va.cast(), bus: logical as u32, adapter, len, logical })
}

/// Starts the controller behind `f` in `c`: maps it, gives it a pool, walks its bus and binds the HID
/// devices on it. False leaves `c` empty.
unsafe fn start(c: &mut Controller, f: &Func) -> bool {
    let Ok((p, mapped)) = map_function(f, PCI_COMMAND_MEMORY_AND_MASTER) else { return false };
    say_hex(NAME, "controller at slot ", Some(f.slot));
    say_hex(NAME, "bus address ", Some(f.bar));
    let Some(pool) = alloc_pool(f.bus) else { return false };
    say_hex(NAME, "pool at bus address ", Some(pool.bus));
    let mut hc = Ohci::new(Mapped(p), pool);
    if let Err(e) = hc.init() {
        say(NAME, match e {
            ohci::InitError::Revision(_) => "not an OpenHCI 1.0 controller",
            ohci::InitError::Ownership => "the firmware keeps the controller",
            ohci::InitError::Reset => "the controller does not reset",
        });
        return false;
    }
    say_hex(NAME, "root hub ports ", Some(hc.root_ports() as u32));
    let n = c.bus.scan_root(&mut hc);
    say_hex(NAME, "devices on the bus ", Some(n as u32));
    for d in c.bus.devices() {
        say_hex(NAME, "device vendor/product ", Some((d.desc.vendor as u32) << 16 | d.desc.product as u32));
    }
    let bound = c.hid.bind(&mut hc, &c.bus);
    say_hex(NAME, "HID boot interfaces ", Some(bound as u32));
    c.irq = irq_source_of(f.bus, f.cfg_3c);
    if c.irq.is_none() {
        say(NAME, "no interrupt line set, polling");
    }
    c.regs = p;
    c.mapped = mapped;
    c.hc = Some(hc);
    true
}

struct Usb;

impl Chip for Usb {
    const NAME: &'static str = NAME;
    const SERVICE: &'static str = NAME;
    const PS2: bool = false;
    const SHUTDOWN: bool = true;
    const UNLOAD: bool = true;

    unsafe fn map() -> NtStatus {
        let found = find_functions(&mut |bus, slot, cfg| ps2port::HalGetBusData(PCI_CONFIGURATION, bus, slot, cfg.as_mut_ptr().cast(), 256));
        if found.n_pci_x != 0 {
            say_hex(NAME, "OpenHCI functions refused for a PCI-X capability ", Some(found.n_pci_x as u32));
        }
        if found.n_ohci == 0 {
            say(NAME, "no OpenHCI controller");
            return NO_SUCH_DEVICE;
        }
        // before any OpenHCI function resets: a set flag keeps every port from them
        for f in &found.ehci[..found.n_ehci] {
            release_ehci(f);
        }
        let gl = g();
        let mut started = 0;
        for f in &found.ohci[..found.n_ohci] {
            if start(&mut gl.ctl[started], f) {
                started += 1;
            }
        }
        if started == 0 {
            return UNSUCCESSFUL;
        }
        SUCCESS
    }

    unsafe fn irq_source() -> Option<IrqSource> {
        // only controllers that started: without one nothing may be unmasked
        let gl = g();
        gl.irq = connected_line(gl.ctl.iter().filter(|c| c.hc.is_some()).map(|c| c.irq));
        gl.irq
    }

    unsafe fn isr() -> bool {
        let gl = g();
        let mut claimed = false;
        for c in gl.ctl.iter_mut() {
            if on_line(c.irq, gl.irq) {
                claimed |= c.hc.as_mut().is_some_and(|hc| hc.irq_claim());
            }
        }
        claimed
    }

    unsafe fn irq_enable() {
        let gl = g();
        for c in gl.ctl.iter_mut() {
            if on_line(c.irq, gl.irq) {
                if let Some(hc) = c.hc.as_mut() {
                    hc.irq_enable();
                }
            }
        }
    }

    unsafe fn events(key: &mut dyn FnMut(Key), mouse: &mut dyn FnMut(Pointer)) {
        let mut queue = false;
        for c in g().ctl.iter_mut() {
            if flag(&c.rescan) {
                // an errored TD raises WDH; left set, the unmask after this poll refires at once
                if let Some(hc) = c.hc.as_mut() {
                    hc.irq_ack();
                }
                queue = true;
                continue;
            }
            if let Some(hc) = c.hc.as_mut() {
                let (rate, delay) = ps2port::typematic();
                c.hid.set_typematic(rate, delay);
                c.hid.set_leds(ps2port::indicators());
                // before the TDs are read, so a completion after this raises the interrupt again
                hc.irq_ack();
                c.hid.poll(
                    hc,
                    &mut |e| key(Key { code: e.code, extended: e.extended, released: e.released }),
                    &mut |e| mouse(Pointer { buttons: e.buttons, dx: e.dx, dy: e.dy, wheel: e.wheel }),
                );
                let waited = c.hub_wait.advance(hc.frame_number());
                let ports = wants_rescan(usb::root_changed(hc), waited, c.bus.devices().any(|d| d.is_hub()));
                // the LED transfer blocks, so it too runs in the work item
                if ports || c.hid.leds_pending() {
                    set_flag(&mut c.ports, ports);
                    barrier();
                    set_flag(&mut c.rescan, true);
                    queue = true;
                }
            }
        }
        if queue {
            queue_rescan();
        }
    }

    unsafe fn shutdown() {
        for c in g().ctl.iter_mut() {
            if let Some(hc) = c.hc.as_mut() {
                hc.stop();
            }
        }
    }

    unsafe fn wait_idle() {
        // every transfer in a rescan has a timeout, so the work item always finishes
        while flag(&g().work_active) {
            ps2port::sleep_ms(10);
        }
    }

    unsafe fn release() {
        for c in g().ctl.iter_mut() {
            if let Some(mut hc) = c.hc.take() {
                let pool = hc.pool();
                HalFreeCommonBuffer(pool.adapter, pool.len, pool.logical as u64, pool.va.cast(), 0);
            }
            if c.mapped {
                ps2port::MmUnmapIoSpace(c.regs.cast(), 0x1000);
            }
            *c = NO_CONTROLLER;
        }
        g().irq = None;
    }
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    let _ = null_mut::<u8>();
    ps2port::driver_entry::<Usb>(driver)
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::vec::Vec;
    use super::{connected_line, find_functions, irq_source_of, on_line, wants_rescan, Func, IrqSource, CLASS_OHCI, HUB_POLL_MS, MAX_CONTROLLERS};
    use std::collections::BTreeMap;

    const CLASS_EHCI: u32 = 0x000c_0320;

    /// A configuration space of one function: vendor 0x1033, `class` in dword 2, BAR0 and the interrupt line.
    fn cfg(class: u32, bar: u32, line: u32, multi: bool) -> [u32; 64] {
        let mut c = [0u32; 64];
        c[0] = 0x0035_1033;
        c[2] = class << 8 | 0x41;
        c[3] = if multi { 0x80 << 16 } else { 0 };
        c[4] = bar;
        c[15] = 0x0100 | line;
        c
    }

    /// The NEC uPD720101 shape: two OpenHCI functions and an EHCI function of one device.
    fn nec_card(bus: u32, device: u32) -> BTreeMap<(u32, u32), [u32; 64]> {
        let mut m = BTreeMap::new();
        m.insert((bus, device), cfg(CLASS_OHCI, 0x1000_0000, 1, true));
        m.insert((bus, device | 1 << 5), cfg(CLASS_OHCI, 0x1001_0000, 5, false));
        m.insert((bus, device | 2 << 5), cfg(CLASS_EHCI, 0x1002_0000, 9, false));
        m
    }

    fn scan(m: &BTreeMap<(u32, u32), [u32; 64]>) -> super::Found {
        find_functions(&mut |bus, slot, out| match m.get(&(bus, slot)) {
            Some(c) => {
                *out = *c;
                256
            }
            None => 0,
        })
    }

    #[test]
    fn every_function_of_a_multifunction_card_is_found_by_its_slot_number() {
        let found = scan(&nec_card(1, 2));
        assert_eq!(found.n_ohci, 2);
        assert_eq!(found.ohci[0], Func { bus: 1, slot: 2, bar: 0x1000_0000, cfg_3c: 0x0101 });
        assert_eq!(found.ohci[1], Func { bus: 1, slot: 2 | 1 << 5, bar: 0x1001_0000, cfg_3c: 0x0105 });
        assert_eq!((found.n_ehci, found.ehci[0].slot, found.ehci[0].bar), (1, 2 | 2 << 5, 0x1002_0000));
    }

    #[test]
    fn functions_above_zero_are_not_read_unless_the_device_says_it_has_them() {
        let mut m = nec_card(1, 2);
        m.get_mut(&(1, 2)).unwrap()[3] = 0;
        let found = scan(&m);
        assert_eq!((found.n_ohci, found.n_ehci), (1, 0));
    }

    #[test]
    fn a_single_function_controller_on_either_bus_is_still_found() {
        let mut m = BTreeMap::new();
        m.insert((0, 5), cfg(CLASS_OHCI, 0x2000_0000, 0, false));
        m.insert((1, 3), cfg(CLASS_OHCI, 0x3000_0000, 0, false));
        let found = scan(&m);
        assert_eq!(found.n_ohci, 2);
        assert_eq!((found.ohci[0].bus, found.ohci[0].slot), (0, 5));
        assert_eq!((found.ohci[1].bus, found.ohci[1].slot), (1, 3));
    }

    #[test]
    fn empty_functions_and_io_bars_are_skipped() {
        let mut m = BTreeMap::new();
        let mut gone = cfg(CLASS_OHCI, 0x1000_0000, 0, false);
        gone[0] = 0xffff_ffff;
        m.insert((0, 1), gone);
        m.insert((0, 2), cfg(CLASS_OHCI, 0x1001, 0, false));
        m.insert((0, 3), cfg(0x000c_0300, 0x1000_0000, 0, false));
        let found = scan(&m);
        assert_eq!((found.n_ohci, found.n_ehci), (0, 0));
    }

    /// `cfg` with a capability list: status bit 4, the pointer at 0x34 and each (offset, id, next) as a dword.
    fn with_caps(mut c: [u32; 64], caps: &[(usize, u32, u32)]) -> [u32; 64] {
        c[1] |= 0x10 << 16;
        c[13] = caps[0].0 as u32;
        for &(at, id, next) in caps {
            c[at / 4] = next << 8 | id;
        }
        c
    }

    #[test]
    fn a_function_with_a_pci_x_capability_is_refused_wherever_the_list_puts_it() {
        let mut m = BTreeMap::new();
        m.insert((1, 1), with_caps(cfg(CLASS_OHCI, 0x1000_0000, 0, false), &[(0x40, 0x07, 0)]));
        m.insert((1, 2), with_caps(cfg(CLASS_OHCI, 0x1001_0000, 0, false), &[(0x50, 0x01, 0x60), (0x60, 0x07, 0)]));
        m.insert((1, 3), cfg(CLASS_OHCI, 0x1002_0000, 0, false));
        let found = scan(&m);
        assert_eq!((found.n_ohci, found.ohci[0].slot, found.n_pci_x), (1, 3, 2));
    }

    #[test]
    fn a_conventional_capability_list_does_not_refuse_a_controller() {
        let mut m = BTreeMap::new();
        m.insert((1, 1), with_caps(cfg(CLASS_OHCI, 0x1000_0000, 0, false), &[(0x50, 0x01, 0)]));
        // a list that loops back on itself ends at the walk's bound
        m.insert((1, 2), with_caps(cfg(CLASS_OHCI, 0x1001_0000, 0, false), &[(0x50, 0x01, 0x50)]));
        // without status bit 4 the pointer is not a list, whatever the bytes at 0x50 say
        let mut no_list = with_caps(cfg(CLASS_OHCI, 0x1002_0000, 0, false), &[(0x50, 0x07, 0)]);
        no_list[1] &= 0xffff;
        m.insert((1, 3), no_list);
        let found = scan(&m);
        assert_eq!((found.n_ohci, found.n_pci_x), (3, 0));
    }

    #[test]
    fn more_controllers_than_slots_are_left_unbound() {
        let mut m = BTreeMap::new();
        for d in 0..8 {
            m.insert((1, d), cfg(CLASS_OHCI, 0x1000_0000 + d * 0x1000, 0, false));
        }
        assert_eq!(scan(&m).n_ohci, MAX_CONTROLLERS);
    }

    #[test]
    fn only_controllers_on_the_connected_line_are_unmasked() {
        let a = irq_source_of(1, 1);
        let b = irq_source_of(1, 5);
        let line = connected_line([None, a, b].into_iter());
        assert_eq!(line, a);
        assert!(on_line(a, line));
        assert!(!on_line(b, line));
        assert!(!on_line(None, line));
        assert!(!on_line(None, None));
    }

    #[test]
    fn the_interrupt_line_byte_names_the_hal_level_and_vector() {
        let want = IrqSource { interface: 5, bus: 1, level: 6, vector: 6 };
        assert_eq!(irq_source_of(1, 0x0000_0106), Some(want));
        assert_eq!(irq_source_of(1, 0xabcd_0106), Some(want));
    }

    #[test]
    fn an_unset_interrupt_line_keeps_the_controller_polled() {
        assert_eq!(irq_source_of(1, 0x0000_0100), None);
        assert_eq!(irq_source_of(1, 0x0000_01ff), None);
    }

    // the kernel calls `events` links against
    #[no_mangle]
    extern "C" fn ExQueueWorkItem(_item: *mut core::ffi::c_void, _queue: u32) {}
    #[no_mangle]
    extern "C" fn KeStallExecutionProcessor(_us: u32) {}
    #[no_mangle]
    extern "C" fn HalDisplayString(_s: *const u8) {}

    #[test]
    fn the_poll_acknowledges_the_done_queue_of_a_controller_waiting_for_its_rescan() {
        use ps2port::Chip;
        const STATUS: usize = 3;
        const WDH: u32 = 1 << 1;
        const SF: u32 = 1 << 2;
        // plain memory for registers: HcInterruptStatus keeps the value last written to it
        let mut regs = [0u32; 64];
        let p = regs.as_mut_ptr();
        unsafe { p.add(STATUS).write_volatile(WDH | SF) };
        let pool = super::NtPool { va: core::ptr::null_mut(), bus: 0, adapter: core::ptr::null_mut(), len: 0, logical: 0 };
        let c = &mut super::g().ctl[0];
        c.hc = Some(super::Ohci::new(super::Mapped(p.cast()), pool));
        c.rescan = true;
        unsafe { super::Usb::events(&mut |_| {}, &mut |_| {}) };
        assert_eq!(unsafe { p.add(STATUS).read_volatile() }, WDH, "a 1 to WritebackDoneHead and nothing else");
    }

    #[test]
    fn a_port_change_wants_a_rescan_at_once_and_a_hub_every_second() {
        assert!(wants_rescan(true, 0, false));
        assert!(!wants_rescan(false, HUB_POLL_MS, false), "no hub, nothing to ask");
        assert!(!wants_rescan(false, HUB_POLL_MS - 1, true), "polls that come faster than the timer do not hurry the hubs");
        assert!(wants_rescan(false, HUB_POLL_MS, true));
    }

    #[test]
    fn the_driver_can_be_unloaded_and_stops_its_controller_at_shutdown() {
        use ps2port::Chip;
        assert!(super::Usb::UNLOAD && super::Usb::SHUTDOWN);
    }

    #[test]
    fn the_device_map_names_the_service() {
        let want: Vec<u16> = "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\usbohci".encode_utf16().collect();
        assert_eq!(ps2port::device_map_data::<super::Usb>().units(), want);
    }
}
