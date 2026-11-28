//! The IOC4 (configuration device 1 on the IO9's head, PCI `10a9:100a`): its four 16550 UARTs, relative to the
//! memory BAR0, and the polled UART 0 the HAL uses as console and debugger port. Layouts follow the chips
//! repository's `devices/ioc4` pages; the byte lane is rule R's, an inference. The console keeps the divisor
//! the firmware set, so no clock is read here.
#![no_std]

use mmio::Io;

pub const DEVICE: u8 = 1;
/// PCI vendor and device IDs.
pub const VENDOR: u16 = 0x10a9;
pub const DEVICE_ID: u16 = 0x100a;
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

/// The keyboard and mouse controller: five 32-bit registers at `0x200` with the IOC3's layout, at their plain
/// offsets and with their values kept (the byte lane does not apply).
pub mod ps2 {
    use mmio::Io;

    pub const CTRL: u64 = 0x200;
    const RX: [u64; 2] = [0x204, 0x208];
    const TX: [u64; 2] = [0x20c, 0x210];
    /// Clamp each port's clock after three characters: the value IRIX stores when it attaches.
    pub const CLAMP_3: u32 = 3 << 22;

    pub fn init<B: Io>(b: &mut B, bar: u64) {
        b.write32(bar + CTRL, CLAMP_3);
    }

    pub fn send<B: Io>(b: &mut B, bar: u64, port: usize, byte: u8) {
        b.write32(bar + TX[port & 1], byte as u32);
    }

    /// The characters a receive register holds, oldest first: three slots, the oldest in the top byte, each
    /// with a valid bit at 29 + slot.
    pub fn recv<B: Io>(b: &mut B, bar: u64, port: usize) -> ([u8; 3], usize) {
        let v = b.read32(bar + RX[port & 1]);
        let mut out = [0u8; 3];
        let mut n = 0;
        for slot in (0..3).rev() {
            if let (true, Some(o)) = (v & 1 << (29 + slot) != 0, out.get_mut(n)) {
                *o = (v >> (8 * slot)) as u8;
                n += 1;
            }
        }
        (out, n)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use mmio::rec::Recorder;

        const BAR: u64 = 0x0f00_0000;

        #[test]
        fn init_clamps_both_ports_after_three_characters() {
            let mut r = Recorder::new();
            init(&mut r, BAR);
            assert_eq!(r.io_writes(), [(BAR + 0x200, 4, 0xc0_0000)]);
        }

        #[test]
        fn each_port_has_its_own_transmit_register() {
            let mut r = Recorder::new();
            send(&mut r, BAR, 0, 0xff);
            send(&mut r, BAR, 1, 0xf4);
            assert_eq!(r.io_writes(), [(BAR + 0x20c, 4, 0xff), (BAR + 0x210, 4, 0xf4)]);
        }

        #[test]
        fn the_oldest_slot_comes_out_first() {
            let mut r = Recorder::new();
            // slots 2 and 0 hold characters, slot 1 is empty
            r.regs.insert(BAR + 0x204, 1 << 31 | 1 << 29 | 0xaa << 16 | 0xfa);
            assert_eq!(recv(&mut r, BAR, 0), ([0xaa, 0xfa, 0], 2));
        }

        #[test]
        fn the_mouse_reads_its_own_register_and_an_empty_word_gives_nothing() {
            let mut r = Recorder::new();
            r.regs.insert(BAR + 0x204, 1 << 29 | 0x55);
            assert_eq!(recv(&mut r, BAR, 1).1, 0);
            r.regs.insert(BAR + 0x208, 1 << 29 | 0x42);
            assert_eq!(recv(&mut r, BAR, 1), ([0x42, 0, 0], 1));
        }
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
