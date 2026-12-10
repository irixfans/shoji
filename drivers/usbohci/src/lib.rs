//! `usbohci.sys`: finds an OpenHCI controller by its PCI class, takes it over, walks the bus and
//! binds the HID boot keyboards and mice it finds, then lets `ps2port`'s timer carry their events
//! to `kbdclass.sys` and `mouclass.sys`. Polled, no interrupt connected.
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
use ps2port::{say, say_hex, Chip, Key, NtStatus, Pointer, NO_SUCH_DEVICE, SUCCESS, UNSUCCESSFUL};
use usb::{Bus, HostController};
use usbhid::Hid;

const NAME: &str = "usbohci";
/// PCI class 0c (serial bus), subclass 03 (USB), programming interface 10 (OpenHCI).
const CLASS_OHCI: u32 = 0x000c_0310;
const PCI_CONFIGURATION: u32 = 4;
const PCI_BUS: u32 = 5;
const PCI_COMMAND_MEMORY_AND_MASTER: u32 = 6;

extern "C" {
    fn HalGetAdapter(desc: *const DeviceDescription, map_registers: *mut u32) -> *mut c_void;
    fn HalAllocateCommonBuffer(adapter: *mut c_void, len: u32, logical: *mut i64, cached: u8) -> *mut c_void;
    fn HalSetBusData(ty: u32, bus: u32, slot: u32, buf: *mut c_void, len: u32) -> u32;
}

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

/// The controller's mapped registers, `ps2port::regs()`.
struct Mapped;

impl Block for Mapped {
    fn read8(&mut self, off: u32) -> u8 {
        unsafe { read_volatile(ps2port::regs().add(off as usize)) }
    }
    fn write8(&mut self, off: u32, v: u8) {
        unsafe { write_volatile(ps2port::regs().add(off as usize), v) }
    }
    fn read32(&mut self, off: u32) -> u32 {
        unsafe { read_volatile(ps2port::regs().add(off as usize).cast::<u32>()) }
    }
    fn write32(&mut self, off: u32, v: u32) {
        unsafe { write_volatile(ps2port::regs().add(off as usize).cast::<u32>(), v) }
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

/// All the driver's state in one static with a non-zero first word, so it lands in `.data`: the
/// image check refuses a `.bss` section.
struct Globals {
    #[allow(dead_code)]
    magic: u32,
    hc: Option<Ohci<Mapped, NtPool>>,
    bus: Bus,
    hid: Hid,
}

static mut G: Globals = Globals { magic: 0x4f48_4349, hc: None, bus: Bus::new(), hid: Hid::new() };

fn g() -> &'static mut Globals {
    unsafe { &mut *core::ptr::addr_of_mut!(G) }
}

/// The first OpenHCI controller on PCI bus 0 or 1: its bus, slot and BAR0 as a bus address.
unsafe fn find() -> Option<(u32, u32, u32)> {
    let mut cfg = [0u32; 64];
    for bus in 0..2 {
        for slot in 0..8 {
            let n = ps2port::HalGetBusData(PCI_CONFIGURATION, bus, slot, cfg.as_mut_ptr().cast(), 256);
            if n >= 0x14 && cfg[2] >> 8 == CLASS_OHCI && cfg[4] & 1 == 0 {
                return Some((bus, slot, cfg[4] & !0xf));
            }
        }
    }
    None
}

unsafe fn map_controller() -> Result<(u32, u32), NtStatus> {
    let Some((bus, slot, bar)) = find() else {
        say(NAME, "no OpenHCI controller");
        return Err(NO_SUCH_DEVICE);
    };
    if bar == 0 {
        say(NAME, "the controller has no BAR0");
        return Err(NO_SUCH_DEVICE);
    }
    // memory decode and bus mastering; the vendor and device words are read-only, the status word writes 0
    let mut cfg = [0u32; 2];
    ps2port::HalGetBusData(PCI_CONFIGURATION, bus, slot, cfg.as_mut_ptr().cast(), 8);
    cfg[1] = (cfg[1] & 0xffff) | PCI_COMMAND_MEMORY_AND_MASTER;
    HalSetBusData(PCI_CONFIGURATION, bus, slot, cfg.as_mut_ptr().cast(), 8);
    let mut space = 0u32;
    let mut pa = 0i64;
    if ps2port::HalTranslateBusAddress(PCI_BUS, bus, bar as i64, &mut space, &mut pa) == 0 {
        say(NAME, "cannot translate the controller's BAR");
        return Err(UNSUCCESSFUL);
    }
    // address space 1: the HAL's pointer is already mapped
    let p = if space != 0 { pa as u32 as *mut u8 } else { ps2port::MmMapIoSpace(pa, 0x1000, 0).cast::<u8>() };
    if p.is_null() {
        say(NAME, "cannot map the controller");
        return Err(UNSUCCESSFUL);
    }
    ps2port::set_regs(p);
    say_hex(NAME, "controller at bus address ", Some(bar));
    Ok((bus, slot))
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
    let va = HalAllocateCommonBuffer(adapter, 0x1000.max(POOL_BYTES), &mut logical, 0);
    if va.is_null() {
        say(NAME, "no common buffer");
        return None;
    }
    Some(NtPool { va: va.cast(), bus: logical as u32 })
}

struct Usb;

impl Chip for Usb {
    const NAME: &'static str = NAME;
    const SERVICE: &'static str = NAME;
    const PS2: bool = false;
    const SHUTDOWN: bool = true;

    unsafe fn map() -> NtStatus {
        let (bus, _slot) = match map_controller() {
            Ok(v) => v,
            Err(e) => return e,
        };
        let Some(pool) = alloc_pool(bus) else { return UNSUCCESSFUL };
        say_hex(NAME, "pool at bus address ", Some(pool.bus));
        let gl = g();
        gl.hc = Some(Ohci::new(Mapped, pool));
        let hc = gl.hc.as_mut().unwrap_or_else(|| loop {});
        if let Err(e) = hc.init() {
            say(NAME, match e {
                ohci::InitError::Revision(_) => "not an OpenHCI 1.0 controller",
                ohci::InitError::Ownership => "the firmware keeps the controller",
                ohci::InitError::Reset => "the controller does not reset",
            });
            gl.hc = None;
            return UNSUCCESSFUL;
        }
        let ports = hc.root_ports();
        say_hex(NAME, "root hub ports ", Some(ports as u32));
        let n = gl.bus.scan_root(hc);
        say_hex(NAME, "devices on the bus ", Some(n as u32));
        for d in gl.bus.devices() {
            say_hex(NAME, "device vendor/product ", Some((d.desc.vendor as u32) << 16 | d.desc.product as u32));
        }
        let bound = gl.hid.bind(hc, &gl.bus);
        say_hex(NAME, "HID boot interfaces ", Some(bound as u32));
        SUCCESS
    }

    unsafe fn events(key: &mut dyn FnMut(Key), mouse: &mut dyn FnMut(Pointer)) {
        let gl = g();
        if let Some(hc) = gl.hc.as_mut() {
            gl.hid.poll(
                hc,
                &mut |e| key(Key { code: e.code, extended: e.extended, released: e.released }),
                &mut |e| mouse(Pointer { buttons: e.buttons, dx: e.dx, dy: e.dy }),
            );
        }
    }

    unsafe fn shutdown() {
        if let Some(hc) = g().hc.as_mut() {
            hc.stop();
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
    use std::vec::Vec;

    #[test]
    fn the_device_map_names_the_service() {
        let want: Vec<u16> = "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\usbohci".encode_utf16().collect();
        assert_eq!(ps2port::device_map_data::<super::Usb>().units(), want);
    }
}
