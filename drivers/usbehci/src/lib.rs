//! `usbehci.sys`: finds every EHCI function by its PCI class, takes each over, walks its bus and binds the HID
//! boot keyboards and mice it finds, then lets `ps2port`'s timer carry their events to `kbdclass.sys` and
//! `mouclass.sys`. The controller runs high speed devices and hands every other device to its OpenHCI companions,
//! which `usbohci.sys` drives, so that driver must start first. The controller is polled: nothing here connects
//! its interrupt.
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
use ehci::{take_from_bios, Cfg, Ehci, Pool, POOL_BYTES};
use ps2port::{say, say_hex, Chip, Key, NtStatus, Pointer, NO_SUCH_DEVICE, SUCCESS, UNSUCCESSFUL};
use usb::{Bus, HostController};
use usbhid::Hid;

const NAME: &str = "usbehci";
const PCI_CONFIGURATION: u32 = 4;
const PCI_BUS: u32 = 5;
const PCI_COMMAND_MEMORY_AND_MASTER: u32 = 6;
/// Header type bit 7: the device has functions 1 to 7.
const PCI_MULTIFUNCTION: u32 = 0x80;
/// Devices probed on each bus, as before; 2 buses are the two heads' worth NT numbers.
const DEVICES: u32 = 8;
const BUSES: u32 = 2;
/// EHCI functions bound: a NEC card has one.
const MAX_CONTROLLERS: usize = 2;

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
    hc: Option<Ehci<Mapped, NtPool>>,
    bus: Bus,
    hid: Hid,
    /// BAR0's mapping, and whether `start` made it and `release` must undo it.
    regs: *mut u8,
    mapped: bool,
    /// The work item has something to do: the poll set `ports` and `leds` first, and the work item owns
    /// `hc`, `bus` and `hid` until it clears this; the poll leaves the controller alone meanwhile. Read
    /// and written volatile.
    rescan: bool,
    /// A port changed or a hub is due a look, as opposed to only a keyboard's LEDs to send.
    ports: bool,
    /// Time since the last look at the hubs, by the controller's frame counter.
    hub_wait: usb::Stopwatch,
}

const NO_CONTROLLER: Controller =
    Controller { hc: None, bus: Bus::new(), hid: Hid::new(), regs: null_mut(), mapped: false, rescan: false, ports: false, hub_wait: usb::Stopwatch::new() };

/// All the driver's state in one static with a non-zero first word, so it lands in `.data`: the
/// image check refuses a `.bss` section.
struct Globals {
    #[allow(dead_code)]
    magic: u32,
    ctl: [Controller; MAX_CONTROLLERS],
    /// The one work item that runs the rescans, queued only while `work_active` is clear.
    /// A `WORK_QUEUE_ITEM` of the NT 4.0 DDK, 16 bytes: the list entry, then the routine at 8 and its context at 12.
    work: [usize; 4],
    work_active: bool,
}

static mut G: Globals = Globals { magic: 0x4548_4349, ctl: [NO_CONTROLLER; MAX_CONTROLLERS], work: [0; 4], work_active: false };

fn g() -> &'static mut Globals {
    unsafe { &mut *core::ptr::addr_of_mut!(G) }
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

/// A PCI function the scan wants: its bus, NT slot number (device | function << 5) and BAR0 as a bus address.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Func {
    bus: u32,
    slot: u32,
    bar: u32,
}

const NO_FUNC: Func = Func { bus: 0, slot: 0, bar: 0 };

struct Found {
    ehci: [Func; MAX_CONTROLLERS],
    n: usize,
}

/// Every EHCI function with a memory BAR on buses 0 and 1. Functions 1 to 7 are read only when function 0 says the
/// device has them. `read` fills the 256-byte configuration space of a bus and slot and returns the bytes it had, 0
/// for none.
fn find_functions(read: &mut dyn FnMut(u32, u32, &mut [u32; 64]) -> u32) -> Found {
    let mut found = Found { ehci: [NO_FUNC; MAX_CONTROLLERS], n: 0 };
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
                if cfg[4] & 1 != 0 || cfg[2] >> 8 != ehci::CLASS_EHCI || found.n == MAX_CONTROLLERS {
                    continue;
                }
                found.ehci[found.n] = Func { bus, slot, bar: cfg[4] & !0xf };
                found.n += 1;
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

/// The device's configuration space for the legacy support capability. `HalSetBusData` of NT 4.0 writes from offset 0,
/// so a dword is changed by reading the space, patching it and writing back the bytes up to it, with the status word
/// (whose bits clear when written as ones) zero.
struct PciConfig {
    bus: u32,
    slot: u32,
}

impl Cfg for PciConfig {
    fn read32(&mut self, off: u32) -> u32 {
        let mut cfg = [0u32; 64];
        unsafe { ps2port::HalGetBusData(PCI_CONFIGURATION, self.bus, self.slot, cfg.as_mut_ptr().cast(), 256) };
        cfg.get(off as usize / 4).copied().unwrap_or(0xffff_ffff)
    }
    fn write32(&mut self, off: u32, v: u32) {
        let mut cfg = [0u32; 64];
        let i = off as usize / 4;
        if i < 2 || i >= 64 {
            return;
        }
        unsafe {
            ps2port::HalGetBusData(PCI_CONFIGURATION, self.bus, self.slot, cfg.as_mut_ptr().cast(), 256);
            cfg[1] &= 0xffff;
            cfg[i] = v;
            HalSetBusData(PCI_CONFIGURATION, self.bus, self.slot, cfg.as_mut_ptr().cast(), (off + 4).min(256));
        }
    }
}

/// Controller memory below the Bridge's direct map, as a bus master with scatter/gather: the frame list is
/// one page, the descriptors and buffers another.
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
        maximum_length: POOL_BYTES,
        dma_port: 0,
    };
    let mut regs = 0u32;
    let adapter = HalGetAdapter(&desc, &mut regs);
    if adapter.is_null() {
        say(NAME, "no DMA adapter");
        return None;
    }
    let mut logical = 0i64;
    let len = POOL_BYTES;
    let va = HalAllocateCommonBuffer(adapter, len, &mut logical, 0);
    if va.is_null() {
        say(NAME, "no common buffer");
        return None;
    }
    Some(NtPool { va: va.cast(), bus: logical as u32, adapter, len, logical })
}

/// Starts the controller behind `f` in `c`: takes it from the firmware, maps it, gives it a pool, walks its bus and
/// binds the HID devices on it. False leaves `c` empty.
unsafe fn start(c: &mut Controller, f: &Func) -> bool {
    let Ok((p, mapped)) = map_function(f, PCI_COMMAND_MEMORY_AND_MASTER) else { return false };
    say_hex(NAME, "controller at slot ", Some(f.slot));
    say_hex(NAME, "bus address ", Some(f.bar));
    let handoff = take_from_bios(&mut Mapped(p), &mut PciConfig { bus: f.bus, slot: f.slot });
    if handoff != ehci::Handoff::NoCapability && handoff != ehci::Handoff::NotHeld {
        say(NAME, "the firmware held the controller");
    }
    let Some(pool) = alloc_pool(f.bus) else { return false };
    say_hex(NAME, "pool at bus address ", Some(pool.bus));
    let mut hc = Ehci::new(Mapped(p), pool);
    if let Err(e) = hc.init() {
        say(NAME, match e {
            ehci::InitError::NotEhci => "not an EHCI",
            ehci::InitError::NoPorts => "the controller has no ports",
            ehci::InitError::Halt => "the controller does not stop",
            ehci::InitError::Reset => "the controller does not reset",
            ehci::InitError::Run => "the controller does not start",
        });
        return false;
    }
    say_hex(NAME, "root hub ports ", Some(hc.root_ports() as u32));
    let n = c.bus.scan_root(&mut hc);
    say_hex(NAME, "high speed devices on the bus ", Some(n as u32));
    for d in c.bus.devices() {
        say_hex(NAME, "device vendor/product ", Some((d.desc.vendor as u32) << 16 | d.desc.product as u32));
    }
    let bound = c.hid.bind(&mut hc, &c.bus);
    say_hex(NAME, "HID boot interfaces ", Some(bound as u32));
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
        if found.n == 0 {
            say(NAME, "no EHCI controller");
            return NO_SUCH_DEVICE;
        }
        let gl = g();
        let mut started = 0;
        for f in &found.ehci[..found.n] {
            if start(&mut gl.ctl[started], f) {
                started += 1;
            }
        }
        if started == 0 {
            return UNSUCCESSFUL;
        }
        SUCCESS
    }

    unsafe fn events(key: &mut dyn FnMut(Key), mouse: &mut dyn FnMut(Pointer)) {
        let mut queue = false;
        for c in g().ctl.iter_mut() {
            if flag(&c.rescan) {
                queue = true;
                continue;
            }
            if let Some(hc) = c.hc.as_mut() {
                let (rate, delay) = ps2port::typematic();
                c.hid.set_typematic(rate, delay);
                c.hid.set_leds(ps2port::indicators());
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
    use super::{find_functions, wants_rescan, Func, HUB_POLL_MS, MAX_CONTROLLERS};
    use std::collections::BTreeMap;
    use std::vec::Vec;

    const CLASS_OHCI: u32 = 0x000c_0310;

    /// A configuration space of one function: vendor 0x1033, `class` in dword 2 and BAR0.
    fn cfg(class: u32, bar: u32, multi: bool) -> [u32; 64] {
        let mut c = [0u32; 64];
        c[0] = 0x00e0_1033;
        c[2] = class << 8 | 0x41;
        c[3] = if multi { 0x80 << 16 } else { 0 };
        c[4] = bar;
        c
    }

    /// The NEC uPD720101 shape: two OpenHCI functions and an EHCI function of one device.
    fn nec_card(bus: u32, device: u32) -> BTreeMap<(u32, u32), [u32; 64]> {
        let mut m = BTreeMap::new();
        m.insert((bus, device), cfg(CLASS_OHCI, 0x1000_0000, true));
        m.insert((bus, device | 1 << 5), cfg(CLASS_OHCI, 0x1001_0000, false));
        m.insert((bus, device | 2 << 5), cfg(ehci::CLASS_EHCI, 0x1002_0000, false));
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
    fn only_the_ehci_function_of_a_multifunction_card_is_found_and_by_its_slot_number() {
        let found = scan(&nec_card(1, 2));
        assert_eq!(found.n, 1);
        assert_eq!(found.ehci[0], Func { bus: 1, slot: 2 | 2 << 5, bar: 0x1002_0000 });
    }

    #[test]
    fn functions_above_zero_are_not_read_unless_the_device_says_it_has_them() {
        let mut m = nec_card(1, 2);
        m.get_mut(&(1, 2)).unwrap()[3] = 0;
        assert_eq!(scan(&m).n, 0);
    }

    #[test]
    fn a_single_function_controller_on_either_bus_is_still_found() {
        let mut m = BTreeMap::new();
        m.insert((0, 5), cfg(ehci::CLASS_EHCI, 0x2000_0000, false));
        m.insert((1, 3), cfg(ehci::CLASS_EHCI, 0x3000_0000, false));
        let found = scan(&m);
        assert_eq!(found.n, 2);
        assert_eq!((found.ehci[0].bus, found.ehci[0].slot), (0, 5));
        assert_eq!((found.ehci[1].bus, found.ehci[1].slot), (1, 3));
    }

    #[test]
    fn empty_functions_io_bars_and_other_classes_are_skipped() {
        let mut m = BTreeMap::new();
        let mut gone = cfg(ehci::CLASS_EHCI, 0x1000_0000, false);
        gone[0] = 0xffff_ffff;
        m.insert((0, 1), gone);
        m.insert((0, 2), cfg(ehci::CLASS_EHCI, 0x1001, false));
        m.insert((0, 3), cfg(0x000c_0300, 0x1000_0000, false));
        assert_eq!(scan(&m).n, 0);
    }

    #[test]
    fn more_controllers_than_slots_are_left_unbound() {
        let mut m = BTreeMap::new();
        for d in 0..8 {
            m.insert((1, d), cfg(ehci::CLASS_EHCI, 0x1000_0000 + d * 0x1000, false));
        }
        assert_eq!(scan(&m).n, MAX_CONTROLLERS);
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
        let want: Vec<u16> = "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\usbehci".encode_utf16().collect();
        assert_eq!(ps2port::device_map_data::<super::Usb>().units(), want);
    }
}
