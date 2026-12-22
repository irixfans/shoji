//! `sccser.sys`: the serial port core over the Indy's and Indigo2's Zilog SCC, the IOC2's two channels. Its own service, not
//! a stand-in for `serial.sys`: it reads the firmware's SerialController nodes, claims the ports before it touches a register
//! and leaves out the one `*KdComPortInUse` names (the HAL's debug port, channel B), as stock `Serial` does.
#![no_std]
#![no_builtins]

#[cfg(test)]
extern crate std;

use core::ffi::c_void;
#[cfg(not(test))]
use core::panic::PanicInfo;
use ntglue::{MmMapIoSpace, NtStatus, UNSUCCESSFUL};
use serialport::{Chip, Mapped, PortNode, INTERNAL};
use z85c30::ioc2 as scc;

/// The baud generator's input, the 3.672 MHz on RTxC the PROM and IRIX compute their time constants from (WR11 0x50 and WR14 1,
/// inferred). The IOC2's clock select moves PCLK, which the generator does not use.
const BAUD_CLOCK_HZ: u32 = z85c30::RTXC_INDIGO_HZ;

struct Scc;

impl Chip for Scc {
    const NAME: &'static str = "sccser";
    const DEVICE_BASE: &'static str = "Serial";
    const PORTS: usize = scc::PORTS;
    // the SCC's transmit buffer holds one character
    const TX_DEPTH: usize = 1;
    const BANNER: &'static str = "SCC channels are COM ports";
    const INTERRUPTS: bool = true;
    // IRIX's serial driver and the PROMs never set the SCC's local loopback (WR14 bit 4)
    const SELF_TEST: bool = false;
    // The service is Start 1 in group Base, which loads before Win32 takes the display.
    const SCREEN: bool = true;

    fn interrupt_pending(io: &mut Mapped) -> bool {
        let port = io.port();
        scc::interrupt_pending(io, port)
    }
    fn mask_interrupt(io: &mut Mapped) {
        let port = io.port();
        scc::disable_interrupts(io, port)
    }
    fn enable_interrupt(io: &mut Mapped) {
        let port = io.port();
        scc::enable_rx_interrupt(io, port)
    }
    unsafe fn locate(port: usize) -> Result<PortNode, NtStatus> {
        Ok(PortNode { interface: INTERNAL, bus: 0, start: scc::port_start(port), len: scc::PORT_LEN, memory: true, irq: None })
    }
    unsafe fn map() -> Result<*mut u8, NtStatus> {
        let p = MmMapIoSpace(scc::WINDOW as i64, scc::WINDOW_LEN, 0).cast::<u8>();
        if p.is_null() {
            ntglue::dbg(Self::NAME, "cannot map the IOC2's SCC");
            return Err(UNSUCCESSFUL);
        }
        scc::init(BAUD_CLOCK_HZ);
        Ok(p)
    }
    fn divisor(baud: u32) -> Option<u16> {
        scc::divisor(baud)
    }
    fn line_control(stop: u8, parity: u8, word: u8) -> Option<u8> {
        scc::line_control(stop, parity, word)
    }
    fn set_baud(io: &mut Mapped, divisor: u16, lcr: u8) {
        let port = io.port();
        scc::set_baud(io, port, divisor, lcr)
    }
    fn reset(io: &mut Mapped, mcr: u8) {
        let port = io.port();
        scc::reset(io, port, mcr)
    }
    fn set_modem_control(io: &mut Mapped, mcr: u8) {
        let port = io.port();
        scc::set_modem_control(io, port, mcr)
    }
    fn modem_status(io: &mut Mapped) -> u8 {
        let port = io.port();
        scc::modem_status(io, port)
    }
    fn line_status(io: &mut Mapped) -> u8 {
        let port = io.port();
        scc::line_status(io, port)
    }
    fn put(io: &mut Mapped, c: u8) {
        let port = io.port();
        scc::put(io, port, c)
    }
    fn get(io: &mut Mapped) -> u8 {
        let port = io.port();
        scc::get(io, port)
    }
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    serialport::driver_entry::<Scc>(driver)
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

#[cfg(test)]
mod tests;
