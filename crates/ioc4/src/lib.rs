//! The IOC4 (configuration device 1 on the IO9's head, PCI `10a9:100a`): its four 16550 UARTs, relative to the
//! memory BAR0, and the polled UART 0 the HAL uses as console and debugger port. Layouts follow the chips
//! repository's `devices/ioc4` pages; the byte lane is rule R's, an inference. The console keeps the divisor
//! the firmware set, so no clock is read here.
#![no_std]

use mmio::Io;

pub const DEVICE: u8 = 1;
/// UART *n* is at `0x380 + 8n`.
pub const fn uart(n: u8) -> u64 {
    0x380 + 8 * n as u64
}
pub const UART_0: u64 = uart(0);

/// A little-endian CPU reaches a byte register of the UART and byte-bus blocks at the address xor 3 (the
/// IOC4 numbers its bytes big-endian across the lanes). Inferred from SGI's Linux on a little-endian
/// Itanium, whose layout is IRIX's with each group of four reversed; the 32-bit registers keep their offsets.
pub const BYTE_LANE: u64 = 3;

const THR_RBR: u64 = 0 ^ BYTE_LANE;
const IER_DLM: u64 = 1 ^ BYTE_LANE;
const LCR: u64 = 3 ^ BYTE_LANE;
const LSR: u64 = 5 ^ BYTE_LANE;
const LSR_DATA_READY: u8 = 0x01;
const LSR_THR_EMPTY: u8 = 0x20;
const LCR_8N1: u8 = 0x03;
const LCR_DLAB: u8 = 0x80;
/// A transmitter that never empties must not hang the HAL: give up on the byte.
const SPIN_LIMIT: u32 = 100_000;

/// Eight data bits, no parity, one stop bit; the divisor stays as the firmware left it.
pub fn init<B: Io>(b: &mut B, uart: u64) {
    b.write8(uart + LCR, LCR_8N1);
}

/// 8N1 at `baud` from an input clock of `clock_hz` (33.33 or 66.67 MHz, by the PIC's bus speed), the divisor
/// formula of SGI's Linux driver.
pub fn set_baud<B: Io>(b: &mut B, uart: u64, clock_hz: u32, baud: u32) {
    let div = (clock_hz + 8 * baud) / (16 * baud);
    b.write8(uart + LCR, LCR_DLAB);
    b.write8(uart + THR_RBR, div as u8);
    b.write8(uart + IER_DLM, (div >> 8) as u8);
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
    use mmio::rec::Recorder;
    use std::vec::Vec;

    const U: u64 = 0x0f00_0000 + 0x20_0000 + UART_0;

    /// 16550 register `n` as a little-endian CPU addresses it.
    fn reg(n: u64) -> u64 {
        U + (n ^ BYTE_LANE)
    }

    #[test]
    fn the_uarts_are_8_bytes_apart_from_380() {
        assert_eq!([uart(0), uart(1), uart(2), uart(3)], [0x380, 0x388, 0x390, 0x398]);
    }

    #[test]
    fn the_lane_mirrors_irixs_register_order_in_each_group_of_four() {
        // SGI's Linux on a little-endian host: lcr at +0, iir at +1, ier at +2, rbr at +3, scr at +4, msr at +5, lsr at +6, mcr at +7
        let linux = [(0, 3), (1, 2), (2, 1), (3, 0), (4, 7), (5, 6), (6, 5), (7, 4)];
        for (irix, at) in linux {
            assert_eq!(irix ^ BYTE_LANE, at);
        }
    }

    #[test]
    fn a_byte_waits_for_the_transmitter_then_writes_register_zero() {
        let mut r = Recorder::new();
        r.queue(reg(5), 0x00);
        r.queue(reg(5), 0x20);
        put_byte(&mut r, U, b'A');
        assert_eq!(r.io_reads(), [(reg(5), 1), (reg(5), 1)]);
        assert_eq!(r.io_writes(), [(reg(0), 1, b'A' as u64)]);
        assert_eq!(reg(0), U + 3);
    }

    #[test]
    fn a_dead_transmitter_does_not_hang_the_hal() {
        let mut r = Recorder::new();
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
    fn a_baud_rate_is_a_divisor_latch_write_at_the_pci_clock() {
        let mut r = Recorder::new();
        set_baud(&mut r, U, 66_666_667, 9600);
        // (66.67 MHz + 8 x 9600) / (16 x 9600) = 434
        assert_eq!(r.io_writes(), [(reg(3), 1, 0x80), (reg(0), 1, 434 & 0xff), (reg(1), 1, 434 >> 8), (reg(3), 1, 3)]);
    }

    #[test]
    fn init_sets_eight_data_bits_and_leaves_the_divisor() {
        let mut r = Recorder::new();
        init(&mut r, U);
        assert_eq!(r.io_writes(), [(reg(3), 1, 3)]);
        assert_eq!(reg(3), U);
    }
}
