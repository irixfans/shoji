//! The O2's MACE ISA-side peripherals. Only the PS/2 ports are here so far; the interrupt, PCI and UART
//! code is still in `o2hw` and moves in when the O2 HAL's register layer does.
#![no_std]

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
    const TX_EMPTY: u64 = 1 << 3;
    const RX_FULL: u64 = 1 << 4;
    /// Transmit enable and clock enable; the other bits stay clear.
    const CTRL_RUN: u64 = 1 << 1 | 1 << 4;
    /// Polls of the transmit-empty bit, 10 us apart, before the byte goes out anyway.
    const TX_WAIT: u32 = 1000;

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

    pub fn send<B: Io>(b: &mut B, base: u64, i: usize, byte: u8, mut stall_us: impl FnMut(u32)) {
        let p = port(base, i);
        for _ in 0..TX_WAIT {
            if rd(b, p + STATUS) & TX_EMPTY != 0 {
                break;
            }
            stall_us(10);
        }
        wr(b, p + CTRL, 0);
        stall_us(100);
        wr(b, p + TX, byte as u64);
        wr(b, p + CTRL, CTRL_RUN);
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
        fn a_byte_goes_out_after_the_buffer_empties_with_control_cleared_around_it() {
            let mut r = Recorder::new();
            r.queue(BASE + 0x38, be(0));
            r.queue(BASE + 0x38, be(TX_EMPTY));
            let mut waits = Vec::new();
            send(&mut r, BASE, 1, 0xf4, |us| waits.push(us));
            assert_eq!(waits, [10, 100]);
            assert_eq!(
                r.io_writes(),
                [(BASE + 0x30, 8, be(0)), (BASE + 0x20, 8, be(0xf4)), (BASE + 0x30, 8, be(0x12))]
            );
        }

        #[test]
        fn a_stuck_buffer_does_not_hang_the_driver() {
            let mut r = Recorder::new();
            let mut n = 0;
            send(&mut r, BASE, 0, 0xff, |_| n += 1);
            assert_eq!(n, TX_WAIT as usize + 1);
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
