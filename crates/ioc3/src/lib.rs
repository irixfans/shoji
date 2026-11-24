//! The IOC3 (device 2 on the Origin 200 Bridge): its byte-wide SuperIO window and interrupt registers,
//! relative to the card's memory BAR0, and the polled UART the HAL uses as console and debugger port
//! (design 4.10). The divisor is not programmed: the UART clock is not known, so the firmware's rate stands.
#![no_std]

use mmio::Io;

pub const SIO_IR: u64 = 0x1c;
pub const SIO_IES: u64 = 0x20;
pub const SIO_IEC: u64 = 0x24;
pub const UART_A: u64 = 0x2_0178;
pub const UART_B: u64 = 0x2_0170;
pub const DEVICE: u8 = 2;

/// Matches `bridge::SPIKE_MODEL`: the QEMU spike branch's big-endian lanes need no XOR below.
pub const SPIKE_MODEL: bool = cfg!(feature = "spike-model");

/// The model's IOC3 SuperIO byte registers sit at the address XOR 3 once the Bridge is in
/// little-endian system mode (measured on QEMU's Bridge little-endian branch: a byte store at
/// UART+3 reached register 0); the spike branch's big-endian lanes need none. Whether hardware
/// does is unknown.
pub const SUPERIO_BYTE_XOR: u64 = if SPIKE_MODEL { 0 } else { 3 };

/// Register offsets as the model places them ([`SUPERIO_BYTE_XOR`]).
const THR_RBR: u64 = 0 ^ SUPERIO_BYTE_XOR;
const LSR: u64 = 5 ^ SUPERIO_BYTE_XOR;
const LCR: u64 = 3 ^ SUPERIO_BYTE_XOR;
const LSR_DATA_READY: u8 = 0x01;
const LSR_THR_EMPTY: u8 = 0x20;
const LCR_8N1: u8 = 0x03;
/// A transmitter that never empties must not hang the HAL: give up on the byte.
const SPIN_LIMIT: u32 = 100_000;

pub fn init<B: Io>(b: &mut B, uart: u64) {
    b.write8(uart + LCR, LCR_8N1);
}

pub fn put_byte<B: Io>(b: &mut B, uart: u64, c: u8) {
    for _ in 0..SPIN_LIMIT {
        if b.read8(uart + LSR) & LSR_THR_EMPTY != 0 {
            break;
        }
    }
    b.write8(uart + THR_RBR, c);
}

pub fn poll_byte<B: Io>(b: &mut B, uart: u64) -> Option<u8> {
    (b.read8(uart + LSR) & LSR_DATA_READY != 0).then(|| b.read8(uart + THR_RBR))
}

/// Text for `HalDisplayString`: a line feed becomes CR LF.
pub fn put_str<B: Io>(b: &mut B, uart: u64, s: &[u8]) {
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
    extern crate std;
    use std::vec::Vec;
    use mmio::rec::Recorder;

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
