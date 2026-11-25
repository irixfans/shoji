//! The IOC3 UART as the HAL's console and debugger port (design 4.10), used by `HalDisplayString`
//! and the `KdPort*` routines. The register logic is in the `ioc3` crate; this finds the UART.
use bridge::pci::{Space, Windows};
use mmio::Backend;

pub use ioc3::{init, poll_byte, put_byte, put_str};

/// Physical address of UART port A: the IOC3's memory BAR0 through the window that serves it.
pub fn uart_a<B: Backend>(b: &mut B, w: &mut Windows, bar0: u32) -> Option<u64> {
    w.physical(b, bar0.wrapping_add(ioc3::UART_A as u32), Space::Memory)
}
