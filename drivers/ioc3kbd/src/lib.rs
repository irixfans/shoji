//! `ioc3kbd.sys`: the port driver core over the IOC3's PS/2 block, found by its PCI IDs on bus 0 or 1; with more than one
//! IOC3 it takes the first whose keyboard port answers.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
#[cfg(not(test))]
use core::panic::PanicInfo;
use core::ptr::{read_volatile, write_volatile};
use mmio::Io;
use ps2port::{say, say_hex, Chip, NtStatus, NO_SUCH_DEVICE, SUCCESS, UNSUCCESSFUL};

const NAME: &str = "ioc3kbd";

/// The mapped BAR, `ps2port::regs()`: a physical address given to the chip code is an offset into it.
struct Mapped;

impl Io for Mapped {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        unsafe {
            let p = ps2port::regs().add(pa as usize);
            match bytes {
                4 => read_volatile(p.cast::<u32>()) as u64,
                _ => 0,
            }
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        unsafe {
            let p = ps2port::regs().add(pa as usize);
            if bytes == 4 {
                write_volatile(p.cast::<u32>(), v as u32);
            }
        }
    }
    fn sync(&mut self) {}
}

/// The `nth` IOC3 in bus order, as its PCI bus and memory BAR0 as a bus address. The Origin 300's
/// own is on bus 1, its second XBridge head, and a Cad Duo in an option slot is on bus 0; a HAL with
/// one bus answers nothing for bus 1.
unsafe fn find_bar(nth: usize) -> Option<(u32, u32)> {
    let mut cfg = [0u32; 64];
    let mut seen = 0;
    for bus in 0..2 {
        for slot in 0..8 {
            let n = ps2port::HalGetBusData(4, bus, slot, cfg.as_mut_ptr().cast(), 256);
            if n >= 0x14 && cfg[0] as u16 == ioc3::ps2::VENDOR && (cfg[0] >> 16) as u16 == ioc3::ps2::DEVICE_ID {
                if seen == nth {
                    return Some((bus, cfg[4] & !0xf));
                }
                seen += 1;
            }
        }
    }
    None
}

/// Whether a configuration space's class dword is an OpenHCI USB controller's.
fn is_ohci(class_rev: u32) -> bool {
    class_rev >> 8 == 0x0c_0310
}

unsafe fn has_ohci() -> bool {
    let mut cfg = [0u32; 64];
    (0..2).any(|bus| (0..8).any(|slot| ps2port::HalGetBusData(4, bus, slot, cfg.as_mut_ptr().cast(), 256) >= 12 && is_ohci(cfg[2])))
}

struct Ioc3;

impl Ioc3 {
    /// Maps one chip's registers and enables its ports.
    unsafe fn map_at(bus: u32, bar: u32) -> NtStatus {
        let mut space = 0u32;
        let mut pa = 0i64;
        if ps2port::HalTranslateBusAddress(5, bus, bar as i64, &mut space, &mut pa) == 0 {
            say(NAME, "cannot translate the IOC3 BAR");
            return UNSUCCESSFUL;
        }
        // address space 1: the HAL's pointer is already mapped
        ps2port::set_regs(if space != 0 { (pa as u32 as *mut c_void).cast() } else { ps2port::MmMapIoSpace(pa, 0x1000, 0).cast() });
        if ps2port::regs().is_null() {
            say(NAME, "cannot map the IOC3");
            return UNSUCCESSFUL;
        }
        say_hex(NAME, "IOC3 at bus address ", Some(bar));
        ioc3::ps2::init(&mut Mapped, 0);
        SUCCESS
    }

    /// Whether the mapped chip's keyboard port answers a reset: the Origin 300's IO-8 carries an IOC3 with no PS/2 ports.
    unsafe fn has_keyboard() -> bool {
        Self::send(0, 0xff);
        for _ in 0..100 {
            ps2port::KeStallExecutionProcessor(1000);
            if Self::recv(0).1 != 0 {
                // let the rest of the reset reply arrive, so the port's own reset starts clean
                ps2port::KeStallExecutionProcessor(20_000);
                for _ in 0..8 {
                    Self::recv(0);
                }
                return true;
            }
        }
        false
    }
}

impl Chip for Ioc3 {
    const NAME: &'static str = NAME;
    const SERVICE: &'static str = NAME;
    // IRIX's IOC3 routine waits for the port's send flag before each byte and reads the acknowledge from the receive path, as `send` does
    const HOST_COMMANDS: bool = true;
    // with the wheel asked for, the model's pointer stopped after its first move; no source covers four-byte packets on the IOC3 yet
    const MOUSE_WHEEL: bool = false;

    /// The first IOC3 whose keyboard port answers, else the first one found on a machine without USB.
    unsafe fn map() -> NtStatus {
        let Some(first) = find_bar(0) else {
            say(NAME, "no IOC3");
            return NO_SUCH_DEVICE;
        };
        let mut n = 0;
        while let Some((bus, bar)) = find_bar(n) {
            let st = Self::map_at(bus, bar);
            if st != SUCCESS || Self::has_keyboard() {
                return st;
            }
            n += 1;
        }
        // NT reads only the first keyboard port, which usbohci.sys must get when no PS/2 keyboard answers
        if has_ohci() {
            say(NAME, "no keyboard answers: leaving input to USB");
            return NO_SUCH_DEVICE;
        }
        Self::map_at(first.0, first.1)
    }

    unsafe fn send(port: usize, byte: u8) {
        ioc3::ps2::send(&mut Mapped, 0, port, byte, |us| unsafe { ps2port::KeStallExecutionProcessor(us) });
    }

    unsafe fn recv(port: usize) -> ([u8; 8], usize) {
        let (c, n) = ioc3::ps2::recv(&mut Mapped, 0, port);
        let mut out = [0u8; 8];
        for (o, &b) in out.iter_mut().zip(&c) {
            *o = b;
        }
        (out, n)
    }
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    ps2port::driver_entry::<Ioc3>(driver)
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
    fn the_keyboard_gets_the_class_drivers_leds_and_typematic() {
        assert!(<super::Ioc3 as ps2port::Chip>::HOST_COMMANDS);
        assert!(!<super::Ioc3 as ps2port::Chip>::MOUSE_WHEEL);
    }

    #[test]
    fn only_an_openhci_function_takes_the_input() {
        assert!(super::is_ohci(0x0c03_1041));
        assert!(!super::is_ohci(0x0c03_2004)); // EHCI
        assert!(!super::is_ohci(0x0200_0001)); // Ethernet, the IOC3's own class
    }

    #[test]
    fn the_device_map_names_the_service() {
        let want: Vec<u16> = "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\ioc3kbd".encode_utf16().collect();
        assert_eq!(ps2port::device_map_data::<super::Ioc3>().units(), want);
    }
}
