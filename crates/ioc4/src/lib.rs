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

/// The 16550 as NT's serial port driver drives it: the registers at the byte lane, the divisor the way IRIX
/// computes it from the UART clock.
pub mod uart {
    use super::{BYTE_LANE, IER_DLM, LCR, LSR, THR_RBR};
    use mmio::Io;

    /// The pin word that selects UART `n`'s transceiver: pins 4 to 7, 32-bit words from `0x40`; 0 is RS-232, 1 RS-422.
    pub const fn transceiver_pin(n: u8) -> u64 {
        0x40 + 4 * (4 + n as u64)
    }
    /// The span of one UART's byte registers, which `ioc4ser` claims.
    pub const PORT_LEN: u32 = 8;
    /// The UART input clock the driver assumes. IRIX takes it from the PIC's speed field (33.33 or 66.67 MHz) and this driver
    /// does not read that, so 66.67 MHz is an inference from the boards' bus speed; the divisor is wrong by half on a 33.33
    /// MHz board. Unknown.
    pub const CLOCK_66: u32 = 66_666_667;
    #[cfg(test)]
    const CLOCK_33: u32 = 33_333_333;
    pub const FIFO_DEPTH: usize = 16;
    pub const LSR_DATA_READY: u8 = 0x01;
    pub const LSR_OVERRUN: u8 = 0x02;
    pub const LSR_PARITY: u8 = 0x04;
    pub const LSR_FRAMING: u8 = 0x08;
    pub const LSR_BREAK: u8 = 0x10;
    pub const LSR_THR_EMPTY: u8 = 0x20;
    pub const LSR_TX_EMPTY: u8 = 0x40;
    pub const MCR_DTR: u8 = 0x01;
    pub const MCR_RTS: u8 = 0x02;
    pub const MCR_OUT2: u8 = 0x08;
    pub const MCR_LOOP: u8 = 0x10;
    const IIR_FCR: u64 = 2 ^ BYTE_LANE;
    const MCR: u64 = 4 ^ BYTE_LANE;
    const MSR: u64 = 6 ^ BYTE_LANE;
    const LCR_DLAB: u8 = 0x80;
    const FCR_ENABLE_CLEAR: u8 = 0x07;

    /// IRIX's divisor, `(clock + 8 baud) / (16 baud)`; refused, as IRIX does, when the rate it gives is more
    /// than 1 percent from the request.
    pub fn divisor(clock_hz: u32, baud: u32) -> Option<u16> {
        let baud = u64::from(baud);
        let d = (u64::from(clock_hz) + 8 * baud).checked_div(16 * baud)?;
        let d = u16::try_from(d).ok().filter(|&d| d != 0)?;
        let got = u64::from(clock_hz) / 16 / u64::from(d);
        (got.abs_diff(baud) * 100 <= got).then_some(d)
    }

    /// The line control register for NT's stop bits (0 one, 1 one and a half, 2 two), parity (0 none,
    /// 1 odd, 2 even, 3 mark, 4 space) and word length (5 to 8); `None` for an invalid mix.
    pub fn line_control(stop: u8, parity: u8, word: u8) -> Option<u8> {
        let w = word.checked_sub(5).filter(|&w| w < 4)?;
        let s = match (stop, word) {
            (0, _) => 0,
            (1, 5) | (2, 6..=8) => 4,
            _ => return None,
        };
        let p = match parity {
            0 => 0x00,
            1 => 0x08,
            2 => 0x18,
            3 => 0x28,
            4 => 0x38,
            _ => return None,
        };
        Some(w | s | p)
    }

    /// Opens the divisor latch, writes `divisor`, and closes it on `lcr`.
    pub fn set_baud<B: Io>(b: &mut B, uart: u64, divisor: u16, lcr: u8) {
        b.write8(uart + LCR, lcr | LCR_DLAB);
        b.write8(uart + THR_RBR, divisor as u8);
        b.write8(uart + IER_DLM, (divisor >> 8) as u8);
        b.write8(uart + LCR, lcr);
    }

    /// No interrupt enabled, FIFOs on and empty, the modem lines as `mcr` says.
    pub fn reset<B: Io>(b: &mut B, uart: u64, mcr: u8) {
        b.write8(uart + IER_DLM, 0);
        b.write8(uart + IIR_FCR, FCR_ENABLE_CLEAR);
        b.write8(uart + MCR, mcr);
    }

    pub fn set_modem_control<B: Io>(b: &mut B, uart: u64, mcr: u8) {
        b.write8(uart + MCR, mcr);
    }

    pub fn modem_status<B: Io>(b: &mut B, uart: u64) -> u8 {
        b.read8(uart + MSR)
    }

    pub fn line_status<B: Io>(b: &mut B, uart: u64) -> u8 {
        b.read8(uart + LSR)
    }

    pub fn put<B: Io>(b: &mut B, uart: u64, c: u8) {
        b.write8(uart + THR_RBR, c);
    }

    pub fn get<B: Io>(b: &mut B, uart: u64) -> u8 {
        b.read8(uart + THR_RBR)
    }

    /// Serial interrupt status, enable set and enable clear, from BAR0: the bits are levels, so there is nothing to acknowledge
    /// in the IOC4. A UART's own byte is bits 8n to 8n+7; bit 6 of it follows the 16550's interrupt line (inferred from OpenBSD).
    pub const SIO_IES: u64 = 0x10;
    pub const SIO_IEC: u64 = 0x18;
    const fn line_bit(n: u8) -> u32 {
        0x40 << (8 * n as u32)
    }
    /// IER: received data available (with the character timeout) and receiver line status.
    pub const IER_RX: u8 = 0x05;

    /// The 16550 of UART `n` is asking for service: IIR bit 0 clear. `bar` is BAR0 in the accessor's space.
    pub fn interrupt_pending<B: Io>(b: &mut B, bar: u64, n: u8) -> bool {
        b.read8(bar + super::uart(n) + IIR_FCR) & 1 == 0
    }

    /// Lets the UART's line through the chip, then takes the receiver's interrupts. SIO_IES only sets bits.
    pub fn enable_rx_interrupt<B: Io>(b: &mut B, bar: u64, n: u8) {
        b.write32(bar + SIO_IES, line_bit(n));
        b.write8(bar + super::uart(n) + IER_DLM, IER_RX);
    }

    /// Silences the UART at its 16550, which drops the line; the chip's enable stays set.
    pub fn disable_interrupts<B: Io>(b: &mut B, bar: u64, n: u8) {
        b.write8(bar + super::uart(n) + IER_DLM, 0);
    }

    #[cfg(test)]
    mod tests {
        extern crate std;
        use super::*;
        use mmio::rec::Recorder;

        const U: u64 = 0x0f00_0000 + 0x20_0000 + super::super::uart(1);

        fn at(n: u64) -> u64 {
            U + (n ^ BYTE_LANE)
        }

        #[test]
        fn each_uart_has_its_own_transceiver_pin_word() {
            assert_eq!([0, 1, 2, 3].map(transceiver_pin), [0x50, 0x54, 0x58, 0x5c]);
        }

        #[test]
        fn the_assumed_clock_is_the_66_mhz_one_and_the_chip_is_never_asked() {
            assert_eq!(CLOCK_66, 66_666_667);
            assert_eq!(divisor(CLOCK_66, 115_200), Some(36));
        }

        const BAR: u64 = 0x0f20_0000;

        #[test]
        fn each_uarts_pass_through_bit_is_bit_6_of_its_byte_in_the_serial_enable_set() {
            let mut r = Recorder::new();
            for n in 0..4 {
                enable_rx_interrupt(&mut r, BAR, n);
            }
            let sets: std::vec::Vec<_> = r.io_writes().iter().filter(|w| w.1 == 4).map(|w| (w.0, w.2)).collect();
            assert_eq!(sets, [(BAR + 0x10, 0x40), (BAR + 0x10, 0x4000), (BAR + 0x10, 0x40_0000), (BAR + 0x10, 0x4000_0000)]);
        }

        #[test]
        fn the_receive_interrupt_takes_data_and_line_status_at_the_ier_lane() {
            let mut r = Recorder::new();
            enable_rx_interrupt(&mut r, BAR, 1);
            disable_interrupts(&mut r, BAR, 1);
            let ier = BAR + super::super::uart(1) + (1 ^ BYTE_LANE);
            assert_eq!(r.io_writes(), [(BAR + 0x10, 4, 0x4000), (ier, 1, 5), (ier, 1, 0)]);
        }

        #[test]
        fn the_16550_is_pending_when_iir_bit_0_is_clear() {
            let mut r = Recorder::new();
            let iir = BAR + super::super::uart(1) + (2 ^ BYTE_LANE);
            r.regs.insert(iir, 0xc1);
            assert!(!interrupt_pending(&mut r, BAR, 1));
            r.regs.insert(iir, 0xc4);
            assert!(interrupt_pending(&mut r, BAR, 1));
        }

        #[test]
        fn the_divisors_are_irixs_table() {
            for (baud, d33, d66) in [(9600, 217, 434), (19200, 109, 217), (38400, 54, 109), (57600, 36, 72), (115_200, 18, 36)] {
                assert_eq!((divisor(CLOCK_33, baud), divisor(CLOCK_66, baud)), (Some(d33), Some(d66)), "{baud}");
            }
        }

        #[test]
        fn a_rate_the_latch_cannot_reach_within_a_percent_is_refused() {
            assert_eq!(divisor(CLOCK_33, 0), None);
            assert_eq!(divisor(CLOCK_33, 1), None, "the divisor does not fit 16 bits");
            assert_eq!(divisor(CLOCK_33, 2_000_000), None, "a divisor of 1 gives 2.08 Mbaud");
            assert_eq!(divisor(CLOCK_33, 1_000_000), None, "a divisor of 2 gives 1.04 Mbaud");
            assert_eq!(divisor(CLOCK_66, 4_166_667), Some(1));
        }

        #[test]
        fn line_control_encodes_word_stop_and_parity() {
            assert_eq!(line_control(0, 0, 8), Some(0x03));
            assert_eq!(line_control(2, 2, 7), Some(0x1e));
            assert_eq!(line_control(1, 0, 5), Some(0x04));
            assert_eq!(line_control(1, 0, 8), None, "one and a half stop bits need five data bits");
            assert_eq!(line_control(0, 5, 8), None);
            assert_eq!(line_control(0, 0, 9), None);
        }

        #[test]
        fn setting_the_baud_opens_the_latch_around_the_divisor() {
            let mut r = Recorder::new();
            set_baud(&mut r, U, 434, 0x03);
            assert_eq!(r.io_writes(), [(at(3), 1, 0x83), (at(0), 1, 434 & 0xff), (at(1), 1, 434 >> 8), (at(3), 1, 0x03)]);
        }

        #[test]
        fn reset_disables_interrupts_and_clears_the_fifos() {
            let mut r = Recorder::new();
            reset(&mut r, U, MCR_DTR | MCR_RTS | MCR_OUT2);
            assert_eq!(r.io_writes(), [(at(1), 1, 0), (at(2), 1, 7), (at(4), 1, 0x0b)]);
        }

        #[test]
        fn data_and_status_registers_are_at_the_lane() {
            let mut r = Recorder::new();
            r.regs.insert(at(5), 0x61);
            r.regs.insert(at(6), 0x30);
            r.regs.insert(at(0), 0x5a);
            assert_eq!((line_status(&mut r, U), modem_status(&mut r, U), get(&mut r, U)), (0x61, 0x30, 0x5a));
            put(&mut r, U, 0x42);
            assert_eq!(r.io_writes(), [(at(0), 1, 0x42)]);
        }

        #[test]
        fn the_drivers_registers_are_inside_the_range_it_claims() {
            let mut r = Recorder::new();
            set_baud(&mut r, U, 4, 0x03);
            reset(&mut r, U, 0x0b);
            set_modem_control(&mut r, U, 0x0b);
            modem_status(&mut r, U);
            line_status(&mut r, U);
            put(&mut r, U, 0);
            get(&mut r, U);
            let pas = r.io_reads().iter().map(|a| a.0).chain(r.io_writes().iter().map(|a| a.0)).collect::<std::vec::Vec<_>>();
            assert!(pas.len() > 10 && pas.iter().all(|&pa| (U..U + u64::from(PORT_LEN)).contains(&pa)), "{pas:x?}");
        }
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
