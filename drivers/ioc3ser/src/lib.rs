//! `ioc3ser.sys`: the serial port core over the IOC3's port B, which becomes COM1. Port A stays the HAL's console.
#![no_std]
#![no_builtins]

#[cfg(test)]
extern crate std;

use core::ffi::c_void;
#[cfg(not(test))]
use core::panic::PanicInfo;
use ioc3::uart;
use ntglue::{find_ioc3, map_ioc3, say, KeStallExecutionProcessor, NtStatus, NO_SUCH_DEVICE};
use serialport::{Chip, Mapped};

/// The UART registers are at 0x20170 and 0x20178 from the BAR.
const MAP_LEN: u32 = 0x21000;

/// The chip's ports in `Chip::locate` order, as register offsets; this driver offers the one.
const PORTS_AT: [u64; 1] = [uart::PORT_B];

fn at(io: &Mapped) -> u64 {
    PORTS_AT.get(io.port()).copied().unwrap_or(PORTS_AT[0])
}

struct Ioc3;

impl Chip for Ioc3 {
    const NAME: &'static str = "ioc3ser";
    const DEVICE_BASE: &'static str = "Serial";
    const BANNER: &'static str = "COM1 is the IOC3's port B";
    const SCREEN: bool = true;
    const INTERRUPTS: bool = true;

    // The tree's level is a Bridge pin plus one on the IOC3's PCI bus, but the Octane files its ports under the IOC3 adapter, which NT reads as Internal.
    fn interrupt_route(node: &serialport::PortNode) -> (u32, u32) {
        (serialport::PCI_BUS, node.bus)
    }
    fn interrupt_pending(io: &mut Mapped) -> bool {
        let port = at(io);
        uart::interrupt_pending(io, 0, port)
    }
    fn mask_interrupt(io: &mut Mapped) {
        let port = at(io);
        uart::disable_interrupts(io, 0, port)
    }
    fn enable_interrupt(io: &mut Mapped) {
        let port = at(io);
        uart::enable_rx_interrupt(io, 0, port)
    }
    unsafe fn locate(port: usize) -> Result<serialport::PortNode, NtStatus> {
        let Some((bus, bar)) = find_ioc3() else {
            say(Self::NAME, "no IOC3");
            return Err(NO_SUCH_DEVICE);
        };
        let Some(&offset) = PORTS_AT.get(port) else { return Err(NO_SUCH_DEVICE) };
        Ok(serialport::PortNode { interface: serialport::PCI_BUS, bus, start: u64::from(bar) + offset, len: uart::PORT_LEN, memory: true, irq: None })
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
        let port = at(io);
        uart::set_baud(io, port, divisor, lcr)
    }
    fn reset(io: &mut Mapped, mcr: u8) {
        let port = at(io);
        // The mapping starts at BAR0. A port the firmware left in DMA mode does not answer its 16550's interrupt.
        if uart::stop_dma(io, 0, port) {
            unsafe { KeStallExecutionProcessor(uart::DMA_SETTLE_US) };
        }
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
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    serialport::driver_entry::<Ioc3>(driver)
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interrupt_level_is_asked_about_on_the_pci_bus_whatever_adapter_the_tree_files_the_node_under() {
        // the Octane's tree files its UARTs under the IOC3 adapter, which NT reads as the Internal bus
        let node = serialport::PortNode { interface: serialport::INTERNAL, bus: 0, start: 0x1002_0170, len: 8, memory: true, irq: None };
        assert_eq!(Ioc3::interrupt_route(&node), (serialport::PCI_BUS, 0));
        let carrier = serialport::PortNode { interface: serialport::PCI_BUS, bus: 1, ..node };
        assert_eq!(Ioc3::interrupt_route(&carrier), (serialport::PCI_BUS, 1));
    }
}
