//! The HAL's console and debugger port (design 4.10), used by `HalDisplayString` and the `KdPort*`
//! routines: the IOC3's UART A on the XBridge boards, the IOC4's UART 0 on the PIC boards. The
//! register logic is in the `ioc3` and `ioc4` crates; this finds the UART.
use bridge::pci::{Space, Windows};
use hal_common::resources::{Range, Space as ResourceSpace};
use mmio::Io;

/// The physical address of the console UART, tagged with the chip whose registers it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uart {
    Ioc3(u64),
    Ioc4(u64),
}

impl Uart {
    /// The IOC3's BAR0, for the interrupt mask; the IOC4 has no code for it yet.
    pub fn ioc3_bar(self) -> Option<u64> {
        match self {
            Uart::Ioc3(u) => Some(u - ioc3::UART_A),
            Uart::Ioc4(_) => None,
        }
    }

    /// Either chip's BAR0, where its byte bus and calendar clock sit.
    pub fn bar0(self) -> u64 {
        match self {
            Uart::Ioc3(u) => u - ioc3::UART_A,
            Uart::Ioc4(u) => u - ioc4::UART_0,
        }
    }
}

/// The console chip as NT's drivers see it: its PCI bus number and the bus address of its BAR0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pci {
    pub bus: u32,
    pub bar0: u32,
}

/// INTERFACE_TYPE PCIBus.
const PCI_BUS: u32 = 5;

/// The console port's offset from BAR0 and the span of its byte registers.
fn console_port(u: Uart) -> (u32, u32) {
    match u {
        Uart::Ioc3(_) => (ioc3::uart::PORT_A as u32, ioc3::uart::PORT_LEN),
        Uart::Ioc4(_) => (ioc4::UART_0 as u32, ioc4::uart::PORT_LEN),
    }
}

/// The range `HalReportResourceUsage` reports: the port the HAL itself drives, in the terms the serial drivers claim theirs (PCI bus,
/// bus address, memory space). Not reported: the port `ioc3ser` or `ioc4ser` takes, which would need their `HAL_REPORTED` set.
/// Unknown: whether stock `Serial`'s conflict test compares those terms (design probe P).
pub fn range(u: Uart, at: Pci) -> Range {
    let (off, length) = console_port(u);
    Range { interface_type: PCI_BUS, bus_number: at.bus, space: ResourceSpace::PortMemory, start: u64::from(at.bar0) + u64::from(off), length }
}

/// What `KdComPortInUse` holds: the console port's bus address, the Port start stock `Serial` compares against.
pub fn debugger_port(u: Uart, at: Pci) -> u32 {
    at.bar0 + console_port(u).0
}

pub fn init<B: Io>(b: &mut B, u: Uart) {
    match u {
        Uart::Ioc3(u) => ioc3::init(b, u),
        Uart::Ioc4(u) => ioc4::init(b, u),
    }
}

pub fn put_byte<B: Io>(b: &mut B, u: Uart, c: u8) {
    match u {
        Uart::Ioc3(u) => ioc3::put_byte(b, u, c),
        Uart::Ioc4(u) => ioc4::put_byte(b, u, c),
    }
}

pub fn poll_byte<B: Io>(b: &mut B, u: Uart) -> Option<u8> {
    match u {
        Uart::Ioc3(u) => ioc3::poll_byte(b, u),
        Uart::Ioc4(u) => ioc4::poll_byte(b, u),
    }
}

pub fn put_str<B: Io>(b: &mut B, u: Uart, s: &[u8]) {
    match u {
        Uart::Ioc3(u) => ioc3::put_str(b, u, s),
        Uart::Ioc4(u) => ioc4::put_str(b, u, s),
    }
}

/// UART A of the IOC3 whose memory BAR0 is `bar0`, through the window that serves it.
pub fn uart_a<B: Io>(b: &mut B, w: &mut Windows, bar0: u32) -> Option<Uart> {
    w.physical(b, bar0.wrapping_add(ioc3::UART_A as u32), Space::Memory).map(Uart::Ioc3)
}

/// UART 0 of the IOC4 whose memory BAR0 is `bar0`.
pub fn uart_0<B: Io>(b: &mut B, w: &mut Windows, bar0: u32) -> Option<Uart> {
    w.physical(b, bar0.wrapping_add(ioc4::UART_0 as u32), Space::Memory).map(Uart::Ioc4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    #[test]
    fn an_ioc3_reports_its_console_port_on_its_pci_bus_and_that_port_is_the_debuggers() {
        let (u, at) = (Uart::Ioc3(0x0f60_0000 + 0x2_0178), Pci { bus: 1, bar0: 0x1000_0000 });
        let r = range(u, at);
        assert_eq!((r.interface_type, r.bus_number, r.space, r.start, r.length), (5, 1, ResourceSpace::PortMemory, 0x1002_0178, 8));
        assert_eq!(debugger_port(u, at), 0x1002_0178, "UART A, which the HAL prints on");
    }

    #[test]
    fn an_ioc4_reports_uart_0() {
        let (u, at) = (Uart::Ioc4(0x0f60_0380), Pci { bus: 0, bar0: 0x1000_0000 });
        let r = range(u, at);
        assert_eq!((r.bus_number, r.start, r.length), (0, 0x1000_0380, 8));
        assert_eq!(debugger_port(u, at), 0x1000_0380);
    }

    #[test]
    fn the_reported_port_is_not_the_one_the_serial_drivers_claim() {
        // ioc3ser claims port B and ioc4ser UART 1; their claims do not override a HAL conflict
        assert_ne!(range(Uart::Ioc3(0), Pci { bus: 1, bar0: 0 }).start, ioc3::uart::PORT_B);
        assert_ne!(range(Uart::Ioc4(0), Pci { bus: 0, bar0: 0 }).start, ioc4::uart(1));
    }

    #[test]
    fn the_ioc4_is_driven_through_its_own_lane_and_only_the_ioc3_has_a_bar_to_hand_on() {
        let mut r = Recorder::new();
        r.regs.insert(0x1000 + (5 ^ 3), 0x20);
        put_byte(&mut r, Uart::Ioc4(0x1000), b'x');
        assert_eq!(r.io_writes(), [(0x1000 + 3, 1, b'x' as u64)], "the IOC4's byte lane");
        assert_eq!(Uart::Ioc3(0x1000 + 0x2_0178).ioc3_bar(), Some(0x1000));
        assert_eq!(Uart::Ioc4(0x1000).ioc3_bar(), None);
        assert_eq!(Uart::Ioc4(0x1000 + 0x380).bar0(), 0x1000);
        assert_eq!(Uart::Ioc3(0x1000 + 0x2_0178).bar0(), 0x1000);
    }
}
