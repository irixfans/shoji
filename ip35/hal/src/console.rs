//! The HAL's console and debugger port (design 4.10), used by `HalDisplayString` and the `KdPort*`
//! routines: the IOC3's UART A on the XBridge boards, the IOC4's UART 0 on the PIC boards. The
//! register logic is in the `ioc3` and `ioc4` crates; this finds the UART.
use bridge::pci::{Space, Windows};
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
