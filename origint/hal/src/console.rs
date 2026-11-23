//! The IOC3 UART as the HAL's console and debugger port (design 4.10): polled byte registers at
//! stride 1 in the SuperIO window, used by `HalDisplayString` and the `KdPort*` routines. The
//! divisor is not programmed: the UART clock is not known, so the firmware's rate stands.
use crate::pci::{Space, Windows};
use ip27hw::map::ioc3;
use ip27hw::rule::{self, SUPERIO_BYTE_XOR};
use ip27hw::Backend;

/// Register offsets as the model places them ([`SUPERIO_BYTE_XOR`]).
const THR_RBR: u64 = 0 ^ SUPERIO_BYTE_XOR;
const LSR: u64 = 5 ^ SUPERIO_BYTE_XOR;
const LCR: u64 = 3 ^ SUPERIO_BYTE_XOR;
const LSR_DATA_READY: u8 = 0x01;
const LSR_THR_EMPTY: u8 = 0x20;
const LCR_8N1: u8 = 0x03;
/// A transmitter that never empties must not hang the HAL: give up on the byte.
const SPIN_LIMIT: u32 = 100_000;

/// Physical address of UART port A: the IOC3's memory BAR0 through the window that serves it.
pub fn uart_a<B: Backend>(b: &mut B, w: &mut Windows, bar0: u32) -> Option<u64> {
    w.physical(b, bar0.wrapping_add(ioc3::UART_A as u32), Space::Memory)
}

pub fn init<B: Backend>(b: &mut B, uart: u64) {
    rule::write8(b, uart + LCR, LCR_8N1);
}

pub fn put_byte<B: Backend>(b: &mut B, uart: u64, c: u8) {
    for _ in 0..SPIN_LIMIT {
        if rule::read8(b, uart + LSR) & LSR_THR_EMPTY != 0 {
            break;
        }
    }
    rule::write8(b, uart + THR_RBR, c);
}

pub fn poll_byte<B: Backend>(b: &mut B, uart: u64) -> Option<u8> {
    (rule::read8(b, uart + LSR) & LSR_DATA_READY != 0).then(|| rule::read8(b, uart + THR_RBR))
}

/// Text for `HalDisplayString`: a line feed becomes CR LF.
pub fn put_str<B: Backend>(b: &mut B, uart: u64, s: &[u8]) {
    for &c in s {
        if c == b'\n' {
            put_byte(b, uart, b'\r');
        }
        put_byte(b, uart, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;
    use ip27hw::rec::Recorder;

    const U: u64 = 0x0860_0000 + 0x2_0178;

    fn reg(n: u64) -> u64 {
        U + (n ^ SUPERIO_BYTE_XOR)
    }

    #[test]
    fn a_byte_waits_for_the_transmitter_then_writes_register_zero() {
        let mut r = Recorder::new();
        r.queue(reg(5), 0x00);
        r.queue(reg(5), 0x20);
        put_byte(&mut r, U, b'A');
        assert_eq!(r.io_reads(), [(reg(5), 1), (reg(5), 1)]);
        assert_eq!(r.io_writes(), [(reg(0), 1, b'A' as u64)]);
    }

    #[test]
    fn a_dead_transmitter_does_not_hang_the_hal() {
        let mut r = Recorder::new(); // LSR reads 0 forever
        put_byte(&mut r, U, b'x');
        assert_eq!(r.io_reads().len(), SPIN_LIMIT as usize);
        assert_eq!(r.io_writes().len(), 1);
    }

    #[test]
    fn a_line_feed_is_sent_as_cr_lf() {
        let mut r = Recorder::new();
        r.regs.insert(reg(5), 0x20);
        put_str(&mut r, U, b"ok\n");
        let sent: Vec<u8> = r.io_writes().iter().map(|&(_, _, v)| v as u8).collect();
        assert_eq!(sent, b"ok\r\n");
    }

    #[test]
    fn polling_returns_nothing_until_data_is_ready() {
        let mut r = Recorder::new();
        assert_eq!(poll_byte(&mut r, U), None);
        r.queue(reg(5), 0x01);
        r.queue(reg(0), 0x41);
        assert_eq!(poll_byte(&mut r, U), Some(0x41));
    }

    #[test]
    fn init_sets_eight_data_bits_and_leaves_the_divisor() {
        let mut r = Recorder::new();
        init(&mut r, U);
        assert_eq!(r.io_writes(), [(reg(3), 1, 3)]);
    }
}
