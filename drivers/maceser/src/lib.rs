//! `maceser.sys`: the serial port core over the O2's second MACE UART, which becomes COM1. The first UART stays the HAL's console.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::panic::PanicInfo;
use mace::{dev, uart};
use ntglue::{MmMapIoSpace, NtStatus, UNSUCCESSFUL};
use serialport::{Chip, Mapped};

/// The window starts at the first UART; a register's address is its offset from there.
const MAP_LEN: u32 = 0x1_0000;
const PORT: u64 = dev::UART2 - dev::UART1;

struct Mace;

impl Chip for Mace {
    const NAME: &'static str = "maceser";
    const DEVICE_BASE: &'static str = "Serial";
    const BANNER: &'static str = "COM1 is the MACE's second UART";
    // Serial is a Start=2 service: it loads after Win32, so no text on the HAL console.
    const SCREEN: bool = false;

    unsafe fn map() -> Result<*mut u8, NtStatus> {
        let p = MmMapIoSpace(dev::UART1 as i64, MAP_LEN, 0).cast::<u8>();
        if p.is_null() {
            ntglue::dbg(Self::NAME, "cannot map the MACE UARTs");
            return Err(UNSUCCESSFUL);
        }
        Ok(p)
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
    unsafe fn locate() -> Result<serialport::PortNode, NtStatus> {
        Ok(serialport::PortNode { interface: serialport::INTERNAL, bus: 0, start: dev::UART2, len: uart::PORT_LEN, memory: true })
    }
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    serialport::driver_entry::<Mace>(driver)
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
