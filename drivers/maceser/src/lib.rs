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

/// The chip's ports in `Chip::locate` order, as register offsets; this driver offers the one.
const PORTS_AT: [u64; 1] = [dev::UART2 - dev::UART1];

fn at(io: &Mapped) -> u64 {
    PORTS_AT.get(io.port()).copied().unwrap_or(PORTS_AT[0])
}

struct Mace;

impl Chip for Mace {
    const NAME: &'static str = "maceser";
    const DEVICE_BASE: &'static str = "Serial";
    const BANNER: &'static str = "COM1 is the MACE's second UART";
    // Serial is a Start=2 service: it loads after Win32, so no text on the HAL console.
    const SCREEN: bool = false;
    const INTERRUPTS: bool = true;
    const RECORD: bool = true;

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
        let port = at(io);
        uart::set_baud(io, port, divisor, lcr)
    }
    fn reset(io: &mut Mapped, mcr: u8) {
        let port = at(io);
        uart::reset(io, port, mcr)
    }
    fn set_modem_control(io: &mut Mapped, mcr: u8) {
        let port = at(io);
        uart::set_modem_control(io, port, mcr)
    }
    fn modem_status(io: &mut Mapped) -> u8 {
        let port = at(io);
        uart::modem_status(io, port)
    }
    fn line_status(io: &mut Mapped) -> u8 {
        let port = at(io);
        uart::line_status(io, port)
    }
    fn put(io: &mut Mapped, c: u8) {
        let port = at(io);
        uart::put(io, port, c)
    }
    fn get(io: &mut Mapped) -> u8 {
        let port = at(io);
        uart::get(io, port)
    }
    fn interrupt_pending(io: &mut Mapped) -> bool {
        let port = at(io);
        uart::interrupt_pending(io, port)
    }
    fn mask_interrupt(io: &mut Mapped) {
        let port = at(io);
        uart::disable_interrupts(io, port)
    }
    fn enable_interrupt(io: &mut Mapped) {
        let port = at(io);
        uart::enable_rx_interrupt(io, port)
    }
    unsafe fn locate(_port: usize) -> Result<serialport::PortNode, NtStatus> {
        Ok(serialport::PortNode { interface: serialport::INTERNAL, bus: 0, start: dev::UART2, len: uart::PORT_LEN, memory: true, irq: None })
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
