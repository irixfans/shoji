//! The IOC3 (device 2 on the Origin 200 Bridge): its byte-wide SuperIO window and interrupt registers,
//! relative to the card's memory BAR0, and the polled UART the HAL uses as console and debugger port
//! (design 4.10). The console keeps the divisor the firmware set, since the UART clock is not known; `set_baud`
//! programs one for `ioc3ser.sys`.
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

/// The 16550 behind each serial port, by programmed I/O, with its registers at the address XOR 3
/// ([`SUPERIO_BYTE_XOR`]). The 460.8 kbaud base is SGI's manual's rating for these ports.
pub mod uart {
    use super::{SIO_IES, SUPERIO_BYTE_XOR, UART_A, UART_B};
    use mmio::Io;

    /// Port B's UART: the one an operating system can take, port A being the console and debugger port.
    pub const PORT_B: u64 = UART_B;
    pub const PORT_A: u64 = UART_A;
    /// The span of one port's byte registers, which `ioc3ser` claims.
    pub const PORT_LEN: u32 = 8;

    const RBR_THR_DLL: u64 = 0;
    const IER_DLM: u64 = 1;
    const IIR_FCR: u64 = 2;
    const LCR: u64 = 3;
    const MCR: u64 = 4;
    const LSR: u64 = 5;
    const MSR: u64 = 6;
    /// With the divisor latch open, a write here sets the clock pre-divider (twice the divide wanted).
    const SCR_PREDIVIDER: u64 = 7;

    pub const LSR_DATA_READY: u8 = 0x01;
    pub const LSR_OVERRUN: u8 = 0x02;
    pub const LSR_PARITY: u8 = 0x04;
    pub const LSR_FRAMING: u8 = 0x08;
    pub const LSR_BREAK: u8 = 0x10;
    pub const LSR_THR_EMPTY: u8 = 0x20;
    pub const LSR_TX_EMPTY: u8 = 0x40;
    pub const LCR_DLAB: u8 = 0x80;
    pub const MCR_DTR: u8 = 0x01;
    pub const MCR_RTS: u8 = 0x02;
    pub const MCR_OUT2: u8 = 0x08;
    pub const MCR_LOOP: u8 = 0x10;
    /// Enable the FIFOs and clear both.
    pub const FCR_ENABLE_CLEAR: u8 = 0x07;
    /// The reference clock after the pre-divider: 22.1184 MHz / 3 / 16.
    pub const BASE_BAUD: u32 = 460_800;
    /// The pre-divider value both the PROM and IRIX leave: twice a divide of 3.
    pub const PREDIVIDER: u8 = 6;
    pub const FIFO_DEPTH: usize = 16;

    fn r(uart: u64, n: u64) -> u64 {
        uart + (n ^ SUPERIO_BYTE_XOR)
    }

    /// The divisor for `baud`, rounded to nearest; `None` outside what the latch holds.
    pub fn divisor(baud: u32) -> Option<u16> {
        if baud == 0 || baud > BASE_BAUD {
            return None;
        }
        let d = (BASE_BAUD + baud / 2) / baud;
        u16::try_from(d).ok().filter(|&d| d != 0)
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

    /// Opens the latch, sets the pre-divider and the divisor, and closes it on `lcr`.
    pub fn set_baud<B: Io>(b: &mut B, uart: u64, divisor: u16, lcr: u8) {
        b.write8(r(uart, LCR), lcr | LCR_DLAB);
        b.write8(r(uart, SCR_PREDIVIDER), PREDIVIDER);
        b.write8(r(uart, RBR_THR_DLL), divisor as u8);
        b.write8(r(uart, IER_DLM), (divisor >> 8) as u8);
        b.write8(r(uart, LCR), lcr);
    }

    pub fn set_line_control<B: Io>(b: &mut B, uart: u64, lcr: u8) {
        b.write8(r(uart, LCR), lcr);
    }

    /// No interrupt enabled, FIFOs on and empty, the modem lines as `mcr` says.
    pub fn reset<B: Io>(b: &mut B, uart: u64, mcr: u8) {
        b.write8(r(uart, IER_DLM), 0);
        b.write8(r(uart, IIR_FCR), FCR_ENABLE_CLEAR);
        b.write8(r(uart, MCR), mcr);
    }

    pub fn set_modem_control<B: Io>(b: &mut B, uart: u64, mcr: u8) {
        b.write8(r(uart, MCR), mcr);
    }

    pub fn modem_status<B: Io>(b: &mut B, uart: u64) -> u8 {
        b.read8(r(uart, MSR))
    }

    pub fn line_status<B: Io>(b: &mut B, uart: u64) -> u8 {
        b.read8(r(uart, LSR))
    }

    pub fn put<B: Io>(b: &mut B, uart: u64, c: u8) {
        b.write8(r(uart, RBR_THR_DLL), c);
    }

    pub fn get<B: Io>(b: &mut B, uart: u64) -> u8 {
        b.read8(r(uart, RBR_THR_DLL))
    }

    /// IER: received data available (with the 16550's character timeout) and receiver line status.
    pub const IER_RX: u8 = 0x05;
    /// SIO_IR bit that follows a port's 16550 interrupt line: a level, so there is nothing to acknowledge in the IOC3.
    const fn line_bit(port: u64) -> u32 {
        if port == UART_A { 1 << 6 } else { 1 << 15 }
    }
    /// The port's SSCR, whose bit 28 makes the port use its DMA ring instead of the 16550's registers.
    const fn sscr(port: u64) -> u64 {
        if port == UART_A { 0xb8 } else { 0xd4 }
    }
    const SSCR_DMA_ENABLE: u32 = 1 << 28;
    /// How long IRIX lets the port settle after dropping its DMA enable.
    pub const DMA_SETTLE_US: u32 = 1000;

    /// Turns the port's DMA ring off, as a driver using the 16550 directly must; true when it was on and the caller should
    /// wait [`DMA_SETTLE_US`]. These take the card's BAR0 in the accessor's space and the port's offset from it.
    pub fn stop_dma<B: Io>(b: &mut B, bar: u64, port: u64) -> bool {
        let at = bar + sscr(port);
        let v = b.read32(at);
        if v & SSCR_DMA_ENABLE == 0 {
            return false;
        }
        b.write32(at, v & !SSCR_DMA_ENABLE);
        true
    }

    /// The port's 16550 is asking for service: IIR bit 0 clear. Reading it clears nothing for the receiver's causes.
    pub fn interrupt_pending<B: Io>(b: &mut B, bar: u64, port: u64) -> bool {
        b.read8(r(bar + port, IIR_FCR)) & 1 == 0
    }

    /// Lets the port's interrupt line through to the card's pin, then takes the receiver's interrupts. SIO_IES only sets bits.
    pub fn enable_rx_interrupt<B: Io>(b: &mut B, bar: u64, port: u64) {
        b.write32(bar + SIO_IES, line_bit(port));
        b.write8(r(bar + port, IER_DLM), IER_RX);
    }

    /// Silences the port at its 16550, which drops the line; the card's enable stays set.
    pub fn disable_interrupts<B: Io>(b: &mut B, bar: u64, port: u64) {
        b.write8(r(bar + port, IER_DLM), 0);
    }

    #[cfg(test)]
    mod tests {
        extern crate std;
        use super::*;
        use mmio::rec::Recorder;

        const U: u64 = 0x0860_0000 + PORT_B;

        fn at(n: u64) -> u64 {
            r(U, n)
        }

        #[test]
        fn the_usual_rates_divide_the_460800_clock_exactly() {
            assert_eq!(divisor(9600), Some(48));
            assert_eq!(divisor(115_200), Some(4));
            assert_eq!(divisor(460_800), Some(1));
            assert_eq!(divisor(300), Some(1536));
        }

        #[test]
        fn rates_the_latch_cannot_hold_are_refused() {
            assert_eq!(divisor(0), None);
            assert_eq!(divisor(921_600), None);
            assert_eq!(divisor(1), None, "460800 does not fit 16 bits");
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
        fn setting_the_baud_opens_the_latch_around_the_predivider_and_divisor() {
            let mut r = Recorder::new();
            set_baud(&mut r, U, 4, 0x03);
            assert_eq!(
                r.io_writes(),
                [(at(3), 1, 0x83), (at(7), 1, 6), (at(0), 1, 4), (at(1), 1, 0), (at(3), 1, 0x03)]
            );
        }

        #[test]
        fn reset_disables_interrupts_and_clears_the_fifos() {
            let mut r = Recorder::new();
            reset(&mut r, U, MCR_DTR | MCR_RTS | MCR_OUT2);
            assert_eq!(r.io_writes(), [(at(1), 1, 0), (at(2), 1, 7), (at(4), 1, 0x0b)]);
        }

        const BAR: u64 = 0x0860_0000;

        #[test]
        fn the_receive_interrupt_opens_the_cards_pass_through_bit_then_the_16550s() {
            let mut r = Recorder::new();
            enable_rx_interrupt(&mut r, BAR, PORT_B);
            enable_rx_interrupt(&mut r, BAR, PORT_A);
            assert_eq!(
                r.io_writes(),
                [(BAR + 0x20, 4, 0x8000), (r_at(PORT_B, 1), 1, 5), (BAR + 0x20, 4, 0x40), (r_at(PORT_A, 1), 1, 5)],
                "port B is SIO_IR bit 15 and port A bit 6, set through SIO_IES; IER takes data and line status"
            );
        }

        fn r_at(port: u64, n: u64) -> u64 {
            r(BAR + port, n)
        }

        #[test]
        fn silencing_the_port_clears_only_its_16550_enable() {
            let mut r = Recorder::new();
            disable_interrupts(&mut r, BAR, PORT_B);
            assert_eq!(r.io_writes(), [(at(1), 1, 0)]);
        }

        #[test]
        fn the_16550_is_pending_when_iir_bit_0_is_clear() {
            let mut r = Recorder::new();
            r.regs.insert(at(2), 0xc1);
            assert!(!interrupt_pending(&mut r, BAR, PORT_B));
            r.regs.insert(at(2), 0xc4);
            assert!(interrupt_pending(&mut r, BAR, PORT_B));
        }

        #[test]
        fn a_port_in_dma_mode_is_taken_out_of_it_and_a_polled_one_is_left_alone() {
            let mut r = Recorder::new();
            r.regs.insert(BAR + 0xd4, 0x1000_0123);
            assert!(stop_dma(&mut r, BAR, PORT_B), "bit 28 was set");
            assert_eq!(r.io_writes(), [(BAR + 0xd4, 4, 0x123)], "only bit 28 changes");
            r.regs.insert(BAR + 0xd4, 0x123);
            let before = r.io_writes().len();
            assert!(!stop_dma(&mut r, BAR, PORT_B));
            assert_eq!(r.io_writes().len(), before, "nothing to write when the bit is already clear");
            r.regs.insert(BAR + 0xb8, 0x1000_0000);
            assert!(stop_dma(&mut r, BAR, PORT_A));
            assert_eq!(r.io_writes().last(), Some(&(BAR + 0xb8, 4, 0)));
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

/// The keyboard and mouse controller, in words from the card's memory BAR0 (offsets and receive
/// slots as Linux's driver has them).
pub mod ps2 {
    use mmio::Io;

    pub const VENDOR: u16 = 0x10a9;
    pub const DEVICE_ID: u16 = 0x0003;

    pub const CTRL: u64 = 0x9c;
    const RX: [u64; 2] = [0xa0, 0xa4];
    const TX: [u64; 2] = [0xa8, 0xac];
    /// Clamp each port's clock after three characters.
    pub const CLAMP_3: u32 = 3 << 22;

    pub fn init<B: Io>(b: &mut B, bar: u64) {
        b.write32(bar + CTRL, CLAMP_3);
    }

    /// Control bit 0 (keyboard) or 1 (mouse): IRIX's `pckm_sendok` waits for it to clear before each transmit write. That it is a
    /// transmit-busy flag is inferred from the routine's name.
    const SEND_FLAG: [u32; 2] = [1, 2];
    /// `pckm_sendok` reads the flag up to 250 times, 50 us apart.
    const SEND_POLLS: u32 = 250;
    const SEND_POLL_US: u32 = 50;

    /// Sends `byte` once the port's send flag is clear. A flag still set after `SEND_POLLS` reads sends nothing and returns false:
    /// IRIX writes anyway, and what the chip does with a write while the flag is set is unknown.
    pub fn send<B: Io>(b: &mut B, bar: u64, port: usize, byte: u8, mut stall_us: impl FnMut(u32)) -> bool {
        for _ in 0..SEND_POLLS {
            if b.read32(bar + CTRL) & SEND_FLAG[port & 1] == 0 {
                b.write32(bar + TX[port & 1], byte as u32);
                return true;
            }
            stall_us(SEND_POLL_US);
        }
        false
    }

    /// The characters a receive register holds, oldest first: three slots, the oldest in the top
    /// byte, each with a valid bit at 29 + slot.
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

        const BAR: u64 = 0x0860_0000;

        #[test]
        fn init_clamps_both_ports_after_three_characters() {
            let mut r = Recorder::new();
            init(&mut r, BAR);
            assert_eq!(r.io_writes(), [(BAR + 0x9c, 4, 3 << 22)]);
        }

        #[test]
        fn each_port_has_its_own_transmit_register() {
            let mut r = Recorder::new();
            send(&mut r, BAR, 0, 0xff, |_| ());
            send(&mut r, BAR, 1, 0xf4, |_| ());
            assert_eq!(r.io_writes(), [(BAR + 0xa8, 4, 0xff), (BAR + 0xac, 4, 0xf4)]);
        }

        #[test]
        fn a_byte_waits_for_its_ports_send_flag_to_clear() {
            let mut r = Recorder::new();
            for v in [1, 1, 0] {
                r.queue(BAR + 0x9c, v);
            }
            let mut stalls = 0;
            assert!(send(&mut r, BAR, 0, 0xed, |us| {
                assert_eq!(us, 50);
                stalls += 1;
            }));
            assert_eq!((r.io_reads().len(), stalls), (3, 2));
            assert_eq!(r.io_writes(), [(BAR + 0xa8, 4, 0xed)]);
        }

        #[test]
        fn the_other_ports_send_flag_does_not_hold_a_byte() {
            let mut r = Recorder::new();
            r.regs.insert(BAR + 0x9c, 1);
            assert!(send(&mut r, BAR, 1, 0xf4, |_| ()));
            assert_eq!(r.io_writes(), [(BAR + 0xac, 4, 0xf4)]);
        }

        #[test]
        fn a_send_flag_that_never_clears_writes_nothing() {
            let mut r = Recorder::new();
            r.regs.insert(BAR + 0x9c, 2);
            assert!(!send(&mut r, BAR, 1, 0xed, |_| ()));
            assert_eq!(r.io_reads().len(), 250);
            assert_eq!(r.io_writes(), []);
        }

        #[test]
        fn the_oldest_slot_comes_out_first() {
            let mut r = Recorder::new();
            // slots 2 and 0 hold characters, slot 1 is empty
            r.regs.insert(BAR + 0xa0, 1 << 31 | 1 << 29 | 0xaa << 16 | 0xfa);
            assert_eq!(recv(&mut r, BAR, 0), ([0xaa, 0xfa, 0], 2));
        }

        #[test]
        fn an_empty_register_gives_nothing() {
            let mut r = Recorder::new();
            r.regs.insert(BAR + 0xa4, 0xdead_beef & !(7 << 29));
            assert_eq!(recv(&mut r, BAR, 1).1, 0);
        }
    }
}
