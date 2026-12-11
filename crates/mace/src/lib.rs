//! The O2's MACE: the PCI bridge, the ISA-side interrupt block and the byte-wide devices behind it
//! (serial ports, real-time clock, boot flash), and the PS/2 ports. Wide registers follow CRIME's
//! byte-order rule ([`crime::rule`]).
#![no_std]

use crime::rule::{read32, read64, write32, write64};
use mmio::Io;

/// MACE ISA block: miscellaneous control and the ISA interrupt status and mask.
pub mod isa {
    use super::*;

    pub const BASE: u64 = 0x1f31_0000;
    pub const MISC: u64 = BASE + 0x08;
    pub const INT_STATUS: u64 = BASE + 0x10;
    pub const INT_MASK: u64 = BASE + 0x18;
    /// Miscellaneous control bit 0: boot flash write enable.
    pub const MISC_FLASH_WRITE: u64 = 1;

    pub fn misc<B: Io>(b: &mut B) -> u64 {
        read64(b, MISC)
    }
    pub fn set_misc<B: Io>(b: &mut B, v: u64) {
        write64(b, MISC, v)
    }
    pub fn int_status<B: Io>(b: &mut B) -> u64 {
        read64(b, INT_STATUS)
    }
    pub fn set_int_mask<B: Io>(b: &mut B, v: u64) {
        write64(b, INT_MASK, v)
    }
}

/// MACE PCI bridge: revision, control and the configuration-cycle address and data registers.
pub mod pci {
    use super::*;

    pub const BASE: u64 = 0x1f08_0000;
    /// PCI I/O window: 32 MiB at physical 0x1800_0000. The model reverses bytes within each aligned
    /// word (port a^3), so stock miniports' natural-address port reads need its little-endian lane mode.
    pub const IO_BASE: u64 = 0x1800_0000;
    pub const IO_SIZE: u64 = 32 << 20;
    /// PCI memory above 0x8000_0000 is reached through the high window: CPU = PCI + 2^33.
    pub const MEM_HIGH_BASE: u64 = 0x2_0000_0000;
    pub const REVISION: u64 = BASE + 0x0c;
    /// Control: bits 0..7 let PCI interrupt pins 0..7 through to CRIME causes 8..15.
    pub const CONTROL: u64 = BASE + 0x08;
    pub const CONFIG_ADDRESS: u64 = BASE + 0xcf8;
    pub const CONFIG_DATA: u64 = BASE + 0xcfc;
    /// Bus-master addresses reach RAM through two views, `0` and `0x4000_0000`. The model's view 0
    /// keeps byte addresses for byte accesses and its `0x4000_0000` view reverses them (the spec says
    /// the opposite); on hardware it is unknown (approximation: the model's view 0).
    pub const DMA_VIEW_BASE: u32 = 0;

    pub fn revision<B: Io>(b: &mut B) -> u32 {
        read32(b, REVISION)
    }
    pub fn control<B: Io>(b: &mut B) -> u32 {
        read32(b, CONTROL)
    }
    pub fn set_control<B: Io>(b: &mut B, v: u32) {
        write32(b, CONTROL, v)
    }
    pub fn set_config_address<B: Io>(b: &mut B, v: u32) {
        write32(b, CONFIG_ADDRESS, v)
    }
    pub fn config_data<B: Io>(b: &mut B) -> u32 {
        read32(b, CONFIG_DATA)
    }
    pub fn set_config_data<B: Io>(b: &mut B, v: u32) {
        write32(b, CONFIG_DATA, v)
    }
}

/// Byte-wide devices in the ISA window (the serial ports, the clock): register `n` of a device sits
/// in one lane of its own doubleword, 256 bytes apart.
pub mod dev {
    use super::*;

    /// Where a byte-wide device's register sits inside its doubleword (unknown on hardware;
    /// software expectation: MACE reading, the byte is lane 7).
    pub const BYTE_POS: u64 = 7;
    /// Spacing of byte-wide devices in the MACE ISA window.
    pub const BYTE_STRIDE: u64 = 0x100;

    pub const UART1: u64 = 0x1f39_0000;
    pub const UART2: u64 = 0x1f39_8000;
    pub const RTC: u64 = 0x1f3a_0000;

    /// Address of register `n` of the device at `base`.
    pub const fn reg(base: u64, n: u32) -> u64 {
        base + BYTE_STRIDE * n as u64 + BYTE_POS
    }

    pub fn read<B: Io>(b: &mut B, base: u64, n: u32) -> u8 {
        b.read8(reg(base, n))
    }
    pub fn write<B: Io>(b: &mut B, base: u64, n: u32, v: u8) {
        b.write8(reg(base, n), v)
    }
}

/// The 16550s in the ISA window as a little-endian CPU reaches them: register `n` is at base + 0x100 * n, the big-endian
/// lane's address XOR 7 (observed on QEMU's O2, which devarc's console uses; unknown on hardware).
pub mod uart {
    use super::dev;
    use mmio::Io;

    const RBR_THR_DLL: u32 = 0;
    const IER_DLM: u32 = 1;
    const IIR_FCR: u32 = 2;
    const LCR: u32 = 3;
    const MCR: u32 = 4;
    const LSR: u32 = 5;
    const MSR: u32 = 6;
    /// With the divisor latch open, the scratch position holds the clock prescaler and the infrared select (bit 7).
    const SCR_PRESCALER: u32 = 7;

    pub const LSR_DATA_READY: u8 = 0x01;
    pub const LSR_OVERRUN: u8 = 0x02;
    pub const LSR_PARITY: u8 = 0x04;
    pub const LSR_FRAMING: u8 = 0x08;
    pub const LSR_BREAK: u8 = 0x10;
    pub const LSR_THR_EMPTY: u8 = 0x20;
    pub const LSR_TX_EMPTY: u8 = 0x40;
    pub const LCR_DLAB: u8 = 0x80;
    pub const FCR_ENABLE_CLEAR: u8 = 0x07;
    /// The chip's clock input to the UART prescaler (MACE specification, printed page 126: "a 22 MHz input").
    pub const INPUT_HZ: u32 = 22_000_000;
    /// The prescaler value the driver writes: twice the divide wanted, in steps of a half (page 126). 0x18, a divide of 12, is
    /// what the PROM leaves there (inferred), giving 1.833 MHz; infrared select, bit 7, stays clear.
    pub const PRESCALER: u8 = 0x18;
    /// The baud rate a divisor of 1 gives: the input over the prescaler's divide and the 16x sampling clock.
    pub const BASE_BAUD: u32 = INPUT_HZ / (PRESCALER as u32 / 2) / 16;
    /// IER: received data available (which includes the 16550's character timeout) and receiver line status.
    pub const IER_RX: u8 = 0x05;
    pub const FIFO_DEPTH: usize = 16;
    /// The span of one UART's eight registers, 0x100 apart, which `maceser` claims.
    pub const PORT_LEN: u32 = 0x800;

    pub const fn reg(base: u64, n: u32) -> u64 {
        base + dev::BYTE_STRIDE * n as u64
    }

    /// The divisor for `baud`, rounded to nearest; `None` outside what the latch holds or more than 3 percent from the request
    /// (the base rate itself is 0.5 percent under 115200, so a bound of the base rate would refuse the usual top rate).
    pub fn divisor(baud: u32) -> Option<u16> {
        if baud == 0 {
            return None;
        }
        let d = u16::try_from((BASE_BAUD + baud / 2) / baud).ok().filter(|&d| d != 0)?;
        let got = BASE_BAUD / u32::from(d);
        (got.abs_diff(baud) * 100 <= baud * 3).then_some(d)
    }

    /// The line control register for NT's stop bits (0 one, 1 one and a half, 2 two), parity (0 none, 1 odd, 2 even,
    /// 3 mark, 4 space) and word length (5 to 8); `None` for an invalid mix.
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

    /// Opens the latch, sets the prescaler and the divisor, and closes it on `lcr`. The prescaler is set here because the
    /// divisor only means something against a known clock.
    pub fn set_baud<B: Io>(b: &mut B, base: u64, divisor: u16, lcr: u8) {
        b.write8(reg(base, LCR), lcr | LCR_DLAB);
        b.write8(reg(base, SCR_PRESCALER), PRESCALER);
        b.write8(reg(base, RBR_THR_DLL), divisor as u8);
        b.write8(reg(base, IER_DLM), (divisor >> 8) as u8);
        b.write8(reg(base, LCR), lcr);
    }

    /// No interrupt enabled, FIFOs on and empty, the modem lines as `mcr` says.
    pub fn reset<B: Io>(b: &mut B, base: u64, mcr: u8) {
        b.write8(reg(base, IER_DLM), 0);
        b.write8(reg(base, IIR_FCR), FCR_ENABLE_CLEAR);
        b.write8(reg(base, MCR), mcr);
    }

    pub fn set_modem_control<B: Io>(b: &mut B, base: u64, mcr: u8) {
        b.write8(reg(base, MCR), mcr);
    }

    pub fn modem_status<B: Io>(b: &mut B, base: u64) -> u8 {
        b.read8(reg(base, MSR))
    }

    pub fn line_status<B: Io>(b: &mut B, base: u64) -> u8 {
        b.read8(reg(base, LSR))
    }

    pub fn put<B: Io>(b: &mut B, base: u64, c: u8) {
        b.write8(reg(base, RBR_THR_DLL), c);
    }

    pub fn get<B: Io>(b: &mut B, base: u64) -> u8 {
        b.read8(reg(base, RBR_THR_DLL))
    }

    /// The port is asking for service: the 16550's IIR bit 0 is clear. Reading it clears nothing for these causes (a line
    /// status interrupt clears on the LSR read, received data when the FIFO drops below its trigger).
    pub fn interrupt_pending<B: Io>(b: &mut B, base: u64) -> bool {
        b.read8(reg(base, IIR_FCR)) & 1 == 0
    }

    /// Takes the receiver's interrupts. MCR bit 3 (OUT2) gates the line on a PC 16550 and is the external interrupt enable on
    /// the TI part this port may be (inferred); whether it gates here is unknown, so `reset`'s MCR keeps it set, as Linux does.
    pub fn enable_rx_interrupt<B: Io>(b: &mut B, base: u64) {
        b.write8(reg(base, IER_DLM), IER_RX);
    }

    pub fn disable_interrupts<B: Io>(b: &mut B, base: u64) {
        b.write8(reg(base, IER_DLM), 0);
    }
}

/// The boot flash, which holds the PROM environment segment.
pub mod flash {
    pub const BASE: u64 = 0x1fc0_0000;
    pub const ENV: u64 = BASE + 0x4000;
}

/// The two PS/2 ports: 64-bit big-endian registers 0x20 apart from physical 0x1f320000, so every access
/// swaps. Layout and transmit sequence are the shipped PROM's (`keyboard_ps2.rs`) and Linux `maceps2.c`'s.
pub mod ps2 {
    use mmio::Io;

    pub const BASE: u64 = 0x1f32_0000;
    const PORT_STRIDE: u64 = 0x20;
    const TX: u64 = 0x00;
    const RX: u64 = 0x08;
    const CTRL: u64 = 0x10;
    const STATUS: u64 = 0x18;
    const RX_FULL: u64 = 1 << 4;
    /// Transmit enable and clock enable; the other bits stay clear.
    const CTRL_RUN: u64 = 1 << 1 | 1 << 4;
    /// Status bits that are set while a stream is moving: reception in progress (5) and transmit in progress (2).
    const BUSY: u64 = 1 << 5 | 1 << 2;
    /// IRIX polls the busy bits every 2 us, at most this many times, before it sends anyway (chips devices/mace_ps2).
    const IDLE_POLLS: u32 = 20834;
    const IDLE_POLL_US: u32 = 2;

    fn port(base: u64, i: usize) -> u64 {
        base + (i & 1) as u64 * PORT_STRIDE
    }

    fn rd<B: Io>(b: &mut B, pa: u64) -> u64 {
        u64::from_be(b.read64(pa))
    }

    fn wr<B: Io>(b: &mut B, pa: u64, v: u64) {
        b.write64(pa, v.to_be());
    }

    pub fn init<B: Io>(b: &mut B, base: u64) {
        for i in 0..2 {
            wr(b, port(base, i) + CTRL, CTRL_RUN);
        }
    }

    /// IRIX's sequence: wait for the line to go idle, hold the control register at zero for the 100 us the device's clock poll needs,
    /// write the byte, and restore the control register with transmit and clock enabled.
    pub fn send<B: Io>(b: &mut B, base: u64, i: usize, byte: u8, mut stall_us: impl FnMut(u32)) {
        let p = port(base, i);
        for _ in 0..IDLE_POLLS {
            if rd(b, p + STATUS) & BUSY == 0 {
                break;
            }
            stall_us(IDLE_POLL_US);
        }
        let saved = rd(b, p + CTRL);
        wr(b, p + CTRL, 0);
        stall_us(100);
        wr(b, p + TX, byte as u64);
        wr(b, p + CTRL, saved | CTRL_RUN);
    }

    /// Every byte waiting, up to eight; each read of the receive buffer frees the next.
    pub fn recv<B: Io>(b: &mut B, base: u64, i: usize) -> ([u8; 8], usize) {
        let p = port(base, i);
        let mut out = [0u8; 8];
        let mut n = 0;
        while rd(b, p + STATUS) & RX_FULL != 0 {
            let Some(o) = out.get_mut(n) else { break };
            *o = rd(b, p + RX) as u8;
            n += 1;
        }
        (out, n)
    }

    #[cfg(test)]
    mod tests {
        extern crate std;
        use super::*;
        use mmio::rec::Recorder;
        use std::vec::Vec;

        fn be(v: u64) -> u64 {
            v.to_be()
        }

        #[test]
        fn init_enables_transmit_and_clock_on_both_ports() {
            let mut r = Recorder::new();
            init(&mut r, BASE);
            assert_eq!(r.io_writes(), [(BASE + 0x10, 8, be(0x12)), (BASE + 0x30, 8, be(0x12))]);
        }

        #[test]
        fn a_byte_goes_out_once_the_line_is_idle_with_control_cleared_around_it() {
            let mut r = Recorder::new();
            r.queue(BASE + 0x38, be(1 << 5));
            r.queue(BASE + 0x38, be(1 << 2));
            r.queue(BASE + 0x38, be(0));
            r.queue(BASE + 0x30, be(0x10));
            let mut waits = Vec::new();
            send(&mut r, BASE, 1, 0xf4, |us| waits.push(us));
            assert_eq!(waits, [2, 2, 100]);
            assert_eq!(
                r.io_writes(),
                [(BASE + 0x30, 8, be(0)), (BASE + 0x20, 8, be(0xf4)), (BASE + 0x30, 8, be(0x12))]
            );
        }

        #[test]
        fn the_control_register_comes_back_with_its_saved_bits_and_transmit_and_clock_enable() {
            let mut r = Recorder::new();
            r.queue(BASE + 0x30, be(0x08));
            send(&mut r, BASE, 1, 0xed, |_| {});
            assert_eq!(r.io_writes()[2], (BASE + 0x30, 8, be(0x1a)));
        }

        #[test]
        fn a_line_that_never_goes_idle_waits_irixs_20834_polls_and_sends_anyway() {
            let mut r = Recorder::new();
            for _ in 0..IDLE_POLLS + 1 {
                r.queue(BASE + 0x18, be(1 << 5));
            }
            let mut n = 0;
            send(&mut r, BASE, 0, 0xff, |_| n += 1);
            assert_eq!(n, IDLE_POLLS as usize + 1);
            assert_eq!(r.io_writes().len(), 3);
        }

        #[test]
        fn receive_drains_the_port_in_arrival_order() {
            let mut r = Recorder::new();
            for v in [0xfa, 0xaa] {
                r.queue(BASE + 0x18, be(RX_FULL));
                r.queue(BASE + 0x08, be(v));
            }
            r.queue(BASE + 0x18, be(0));
            assert_eq!(recv(&mut r, BASE, 0), ([0xfa, 0xaa, 0, 0, 0, 0, 0, 0], 2));
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use mmio::rec::{Op, Recorder};

    #[test]
    fn byte_device_registers_sit_in_lane_seven() {
        assert_eq!(dev::reg(dev::RTC, 0), 0x1f3a_0007);
        assert_eq!(dev::reg(dev::RTC, 0x0b), 0x1f3a_0b07);
        assert_eq!(dev::reg(dev::UART1, 5), 0x1f39_0507);
    }

    #[test]
    fn uart_registers_sit_in_lane_zero_for_a_little_endian_cpu() {
        // address XOR 7 of the big-endian lane, measured on QEMU's O2 (devarc's console): register n is at base + 0x100 * n
        assert_eq!(uart::reg(dev::UART2, 0), 0x1f39_8000);
        assert_eq!(uart::reg(dev::UART2, 5), 0x1f39_8500);
    }

    #[test]
    fn uart_divisors_come_from_the_22_mhz_input_through_the_prescaler() {
        // 22 MHz / 12 / 16: the PROM's 0x18 prescaler, not a 1.8432 MHz crystal
        assert_eq!(uart::BASE_BAUD, 114_583);
        assert_eq!(uart::divisor(115_200), Some(1));
        assert_eq!(uart::divisor(9600), Some(12));
        assert_eq!(uart::divisor(0), None);
        assert_eq!(uart::divisor(230_400), None);
        assert_eq!(uart::divisor(128_000), None, "10 percent off is not a rate");
        // every rate NT's tools use lands within a percent of the request
        for baud in [1200u32, 2400, 4800, 9600, 19_200, 38_400, 57_600, 115_200] {
            let d = u32::from(uart::divisor(baud).unwrap());
            let got = uart::BASE_BAUD / d;
            assert!(got.abs_diff(baud) * 100 <= baud, "{baud}: {got}");
        }
    }

    #[test]
    fn uart_line_control_matches_nts_stop_parity_and_word_codes() {
        assert_eq!(uart::line_control(0, 0, 8), Some(0x03));
        assert_eq!(uart::line_control(2, 2, 7), Some(0x1e));
        assert_eq!(uart::line_control(1, 0, 8), None);
    }

    #[test]
    fn uart_set_baud_opens_the_latch_and_closes_it_on_the_line_control() {
        let mut r = Recorder::new();
        uart::set_baud(&mut r, dev::UART2, 12, 0x03);
        let w = |n: u64, v: u64| Op::IoWrite { pa: dev::UART2 + 0x100 * n, bytes: 1, v };
        // the prescaler goes to register 7 while the latch is open, before the divisor it scales
        assert_eq!(r.ops.as_slice(), [w(3, 0x83), w(7, 0x18), w(0, 12), w(1, 0), w(3, 0x03)]);
    }

    #[test]
    fn uart_interrupts_use_the_16550s_own_enable_and_identification_registers() {
        let mut r = Recorder::new();
        let at = |n: u64| dev::UART2 + 0x100 * n;
        uart::enable_rx_interrupt(&mut r, dev::UART2);
        uart::disable_interrupts(&mut r, dev::UART2);
        let w = |n: u64, v: u64| Op::IoWrite { pa: at(n), bytes: 1, v };
        assert_eq!(r.ops.as_slice(), [w(1, 0x05), w(1, 0)], "received data and line status; nothing for the transmitter");
        // IIR bit 0 set means nothing is pending
        r.regs.insert(at(2), 0xc1);
        assert!(!uart::interrupt_pending(&mut r, dev::UART2));
        r.regs.insert(at(2), 0xc4);
        assert!(uart::interrupt_pending(&mut r, dev::UART2));
    }

    #[test]
    fn the_drivers_registers_are_inside_the_range_it_claims() {
        let mut r = Recorder::new();
        uart::set_baud(&mut r, dev::UART2, 4, 0x03);
        uart::reset(&mut r, dev::UART2, 0x0b);
        uart::set_modem_control(&mut r, dev::UART2, 0x0b);
        uart::modem_status(&mut r, dev::UART2);
        uart::line_status(&mut r, dev::UART2);
        uart::put(&mut r, dev::UART2, 0);
        uart::get(&mut r, dev::UART2);
        let pas = r.io_reads().iter().map(|a| a.0).chain(r.io_writes().iter().map(|a| a.0)).collect::<std::vec::Vec<_>>();
        assert!(pas.len() > 10 && pas.iter().all(|&pa| (dev::UART2..dev::UART2 + u64::from(uart::PORT_LEN)).contains(&pa)), "{pas:x?}");
    }

    #[test]
    fn the_isa_mask_and_pci_control_follow_the_wide_register_rule() {
        let mut r = Recorder::new();
        isa::set_int_mask(&mut r, 0x0102_0304_0506_0708);
        pci::set_control(&mut r, 0x1122_3344);
        assert_eq!(r.ops[0], Op::IoWrite { pa: isa::INT_MASK, bytes: 8, v: crime::rule::wire64(0x0102_0304_0506_0708) });
        assert_eq!(r.ops[1], Op::IoWrite { pa: pci::CONTROL, bytes: 4, v: crime::rule::wire32(0x1122_3344) as u64 });
        assert_eq!(pci::control(&mut r), 0x1122_3344);
    }
}
