//! Kernel debugger port: MACE serial 1, polled (design 3.11). A 16550 with its registers
//! 256 bytes apart in byte lane 7.
use o2hw::map::UART1;
use o2hw::rule::{dev_byte, read8, write8};
use o2hw::Backend;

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

fn reg(n: u32) -> u32 {
    dev_byte(UART1, n)
}

pub fn divisor(baud: u32) -> u16 {
    (UART_CLOCK_HZ / 16 / baud.max(1)).max(1) as u16
}

pub fn init<B: Backend>(b: &mut B, baud: u32) {
    let d = divisor(baud);
    write8(b, reg(IER), 0);
    write8(b, reg(LCR), LCR_DLAB);
    write8(b, reg(RBR_THR), d as u8);
    write8(b, reg(IER), (d >> 8) as u8);
    write8(b, reg(LCR), LCR_8N1);
    write8(b, reg(FCR), FCR_RESET);
}

/// Sends one byte; false if the transmitter never became ready.
pub fn put_byte<B: Backend>(b: &mut B, c: u8) -> bool {
    for _ in 0..SPIN {
        if read8(b, reg(LSR)) & LSR_THR_EMPTY != 0 {
            write8(b, reg(RBR_THR), c);
            return true;
        }
    }
    false
}

pub fn poll_byte<B: Backend>(b: &mut B) -> Option<u8> {
    if read8(b, reg(LSR)) & LSR_DATA_READY != 0 {
        Some(read8(b, reg(RBR_THR)))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use o2hw::rec::Recorder;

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
        let w = r.stores8();
        assert_eq!(w[1], (reg(LCR), LCR_DLAB));
        assert_eq!(w[2], (reg(RBR_THR), 12));
        assert_eq!(w[3], (reg(IER), 0));
        assert_eq!(w[4], (reg(LCR), LCR_8N1));
        assert_eq!(w[0], (reg(IER), 0));
    }

    #[test]
    fn put_byte_waits_for_the_transmitter() {
        let mut r = Recorder::new();
        r.queue_raw(8, reg(LSR), 0);
        r.queue_raw(8, reg(LSR), 0);
        r.set_reg8(reg(LSR), LSR_THR_EMPTY);
        assert!(put_byte(&mut r, b'x'));
        assert_eq!(r.stores8(), [(reg(RBR_THR), b'x')]);
    }

    #[test]
    fn put_byte_gives_up_on_a_dead_transmitter() {
        let mut r = Recorder::new();
        assert!(!put_byte(&mut r, b'x'));
        assert!(r.stores8().is_empty());
    }

    #[test]
    fn poll_returns_a_byte_only_when_one_is_ready() {
        let mut r = Recorder::new();
        assert_eq!(poll_byte(&mut r), None);
        r.set_reg8(reg(LSR), LSR_DATA_READY);
        r.set_reg8(reg(RBR_THR), 0x41);
        assert_eq!(poll_byte(&mut r), Some(0x41));
    }
}
