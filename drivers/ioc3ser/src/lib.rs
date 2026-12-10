//! `ioc3ser.sys`: the serial port core over the IOC3's port B, which becomes COM1. Port A stays the HAL's console.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::panic::PanicInfo;
use ioc3::uart;
use ntglue::{find_ioc3, map_ioc3, say, NtStatus, NO_SUCH_DEVICE};
use serialport::{Chip, Mapped};

/// The UART registers are at 0x20170 and 0x20178 from the BAR.
const MAP_LEN: u32 = 0x21000;
const PORT: u64 = uart::PORT_B;

struct Ioc3;

impl Chip for Ioc3 {
    const NAME: &'static str = "ioc3ser";
    const DEVICE_BASE: &'static str = "Serial";
    const BANNER: &'static str = "COM1 is the IOC3's port B";
    const SCREEN: bool = true;

    unsafe fn locate() -> Result<serialport::PortNode, NtStatus> {
        let Some((bus, bar)) = find_ioc3() else {
            say(Self::NAME, "no IOC3");
            return Err(NO_SUCH_DEVICE);
        };
        Ok(serialport::PortNode { interface: serialport::PCI_BUS, bus, start: u64::from(bar) + PORT, len: uart::PORT_LEN, memory: true })
    }
    unsafe fn map() -> Result<*mut u8, NtStatus> {
        map_ioc3(Self::NAME, MAP_LEN)
    }
    fn divisor(baud: u32) -> Option<u16> {
        uart::divisor(baud)
    }
    fn line_control(stop: u8, parity: u8, word: u8) -> Option<u8> {
        uart::line_control(stop, parity, word)
    }
    fn set_baud(io: &mut Mapped, divisor: u16, lcr: u8) {
        uart::set_baud(io, PORT, divisor, lcr)
    }
    fn reset(io: &mut Mapped, mcr: u8) {
        uart::reset(io, PORT, mcr)
    }
    fn set_modem_control(io: &mut Mapped, mcr: u8) {
        uart::set_modem_control(io, PORT, mcr)
    }
    fn modem_status(io: &mut Mapped) -> u8 {
        uart::modem_status(io, PORT)
    }
    fn line_status(io: &mut Mapped) -> u8 {
        uart::line_status(io, PORT)
    }
    fn put(io: &mut Mapped, c: u8) {
        uart::put(io, PORT, c)
    }
    fn get(io: &mut Mapped) -> u8 {
        uart::get(io, PORT)
    }
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    serialport::driver_entry::<Ioc3>(driver)
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
