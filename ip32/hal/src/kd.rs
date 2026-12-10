//! Kernel debugger port: MACE serial 1, polled (design 3.11). A 16550 with its registers
//! 256 bytes apart in byte lane 7.
use crate::Backend;
use mace::dev::{self, UART1};

/// The UART the debugger drives, by physical address.
pub const PORT: u64 = UART1;

/// UART clock (software expectation: Linux's IP32 platform data; not re-checked here).
pub const UART_CLOCK_HZ: u32 = 1_843_200;

const RBR_THR: u32 = 0;
const IER: u32 = 1;
const FCR: u32 = 2;
const LCR: u32 = 3;
const LSR: u32 = 5;
const LCR_DLAB: u8 = 0x80;
const LCR_8N1: u8 = 0x03;
const LSR_DATA_READY: u8 = 0x01;
const LSR_THR_EMPTY: u8 = 0x20;
/// Enable and clear both FIFOs.
const FCR_RESET: u8 = 0x07;
const SPIN: u32 = 1_000_000;

pub fn divisor(baud: u32) -> u16 {
    (UART_CLOCK_HZ / 16 / baud.max(1)).max(1) as u16
}

pub fn init<B: Backend>(b: &mut B, baud: u32) {
    let d = divisor(baud);
    dev::write(b, UART1, IER, 0);
    dev::write(b, UART1, LCR, LCR_DLAB);
    dev::write(b, UART1, RBR_THR, d as u8);
    dev::write(b, UART1, IER, (d >> 8) as u8);
    dev::write(b, UART1, LCR, LCR_8N1);
    dev::write(b, UART1, FCR, FCR_RESET);
}

/// Sends one byte; false if the transmitter never became ready.
pub fn put_byte<B: Backend>(b: &mut B, c: u8) -> bool {
    for _ in 0..SPIN {
        if dev::read(b, UART1, LSR) & LSR_THR_EMPTY != 0 {
            dev::write(b, UART1, RBR_THR, c);
            return true;
        }
    }
    false
}

pub fn poll_byte<B: Backend>(b: &mut B) -> Option<u8> {
    if dev::read(b, UART1, LSR) & LSR_DATA_READY != 0 {
        Some(dev::read(b, UART1, RBR_THR))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    fn reg(n: u32) -> u64 {
        dev::reg(UART1, n)
    }

    #[test]
    fn divisors_for_the_usual_rates() {
        assert_eq!(divisor(9600), 12);
        assert_eq!(divisor(19200), 6);
        assert_eq!(divisor(115200), 1);
    }

    #[test]
    fn init_programs_the_divisor_behind_dlab() {
        let mut r = Recorder::new();
        init(&mut r, 9600);
        let w = writes(&r, 1);
        assert_eq!(w[1], (reg(LCR), LCR_DLAB as u64));
        assert_eq!(w[2], (reg(RBR_THR), 12));
        assert_eq!(w[3], (reg(IER), 0));
        assert_eq!(w[4], (reg(LCR), LCR_8N1 as u64));
        assert_eq!(w[0], (reg(IER), 0));
    }

    #[test]
    fn put_byte_waits_for_the_transmitter() {
        let mut r = Recorder::new();
        r.queue(reg(LSR), 0);
        r.queue(reg(LSR), 0);
        set8(&mut r, reg(LSR), LSR_THR_EMPTY);
        assert!(put_byte(&mut r, b'x'));
        assert_eq!(writes(&r, 1), [(reg(RBR_THR), b'x' as u64)]);
    }

    #[test]
    fn put_byte_gives_up_on_a_dead_transmitter() {
        let mut r = Recorder::new();
        assert!(!put_byte(&mut r, b'x'));
        assert!(writes(&r, 1).is_empty());
    }

    #[test]
    fn poll_returns_a_byte_only_when_one_is_ready() {
        let mut r = Recorder::new();
        assert_eq!(poll_byte(&mut r), None);
        set8(&mut r, reg(LSR), LSR_DATA_READY);
        set8(&mut r, reg(RBR_THR), 0x41);
        assert_eq!(poll_byte(&mut r), Some(0x41));
    }
}
