//! `ioc4kbd.sys`: the port driver core over the IOC4's PS/2 block, found by its PCI IDs on bus 0 or 1. The IO9's
//! IOC4 is configuration device 1 of head 0, which NT numbers as bus 0. Controller port 0 is taken as the keyboard.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
#[cfg(not(test))]
use core::panic::PanicInfo;
use core::ptr::{read_volatile, write_volatile};
use mmio::Io;
use ps2port::{say, say_hex, Chip, NtStatus, NO_SUCH_DEVICE, SUCCESS, UNSUCCESSFUL};

const NAME: &str = "ioc4kbd";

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

/// The first IOC4 in bus order, as its PCI bus and memory BAR0 as a bus address.
unsafe fn find_bar() -> Option<(u32, u32)> {
    let mut cfg = [0u32; 64];
    for bus in 0..2 {
        for slot in 0..8 {
            let n = ps2port::HalGetBusData(4, bus, slot, cfg.as_mut_ptr().cast(), 256);
            if n >= 0x14 && cfg[0] as u16 == ioc4::VENDOR && (cfg[0] >> 16) as u16 == ioc4::DEVICE_ID {
                return Some((bus, cfg[4] & !0xf));
            }
        }
    }
    None
}

struct Ioc4;

impl Chip for Ioc4 {
    const NAME: &'static str = NAME;
    const SERVICE: &'static str = NAME;
    // HOST_COMMANDS stays false: unknown how the IOC4 PS/2 send path behaves with a keyboard command in flight

    unsafe fn map() -> NtStatus {
        let Some((bus, bar)) = find_bar() else {
            say(NAME, "no IOC4");
            return NO_SUCH_DEVICE;
        };
        let mut space = 0u32;
        let mut pa = 0i64;
        if ps2port::HalTranslateBusAddress(5, bus, bar as i64, &mut space, &mut pa) == 0 {
            say(NAME, "cannot translate the IOC4 BAR");
            return UNSUCCESSFUL;
        }
        // address space 1: the HAL's pointer is already mapped
        ps2port::set_regs(if space != 0 { (pa as u32 as *mut c_void).cast() } else { ps2port::MmMapIoSpace(pa, 0x1000, 0).cast() });
        if ps2port::regs().is_null() {
            say(NAME, "cannot map the IOC4");
            return UNSUCCESSFUL;
        }
        say_hex(NAME, "IOC4 at bus address ", Some(bar));
        ioc4::ps2::init(&mut Mapped, 0);
        SUCCESS
    }

    unsafe fn send(port: usize, byte: u8) {
        ioc4::ps2::send(&mut Mapped, 0, port, byte);
    }

    unsafe fn recv(port: usize) -> ([u8; 8], usize) {
        let (c, n) = ioc4::ps2::recv(&mut Mapped, 0, port);
        let mut out = [0u8; 8];
        for (o, &b) in out.iter_mut().zip(&c) {
            *o = b;
        }
        (out, n)
    }
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    ps2port::driver_entry::<Ioc4>(driver)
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
        let want: Vec<u16> = "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\ioc4kbd".encode_utf16().collect();
        assert_eq!(ps2port::device_map_data::<super::Ioc4>().units(), want);
    }
}
