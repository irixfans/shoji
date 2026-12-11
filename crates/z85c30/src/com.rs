//! One channel seen as a COM port's register set, for a polled NT serial driver that is written for a 16550: the line
//! status, modem status and modem control bytes of the 16550 (their values are the ones NT's serial IOCTLs return), a
//! divisor that is the baud time constant, and a line control that encodes NT's stop, parity and word length.
use crate::regs::*;
use crate::{cmd, time_constant, Channel, Parity, Port, Stop};
use mmio::Io;

pub const LSR_DATA_READY: u8 = 0x01;
pub const LSR_OVERRUN: u8 = 0x02;
pub const LSR_PARITY: u8 = 0x04;
pub const LSR_FRAMING: u8 = 0x08;
pub const LSR_BREAK: u8 = 0x10;
pub const LSR_THR_EMPTY: u8 = 0x20;
pub const LSR_TX_EMPTY: u8 = 0x40;
pub const MCR_DTR: u8 = 0x01;
pub const MCR_RTS: u8 = 0x02;
pub const MCR_LOOP: u8 = 0x10;
pub const MSR_CTS: u8 = 0x10;
pub const MSR_DCD: u8 = 0x80;

/// The receive FIFO is three characters deep (data sheet, receive data path), so no more than this is read to empty it.
const RX_DEPTH: usize = 3;
/// The most a generated rate may differ from the one asked for. Unknown: the chip's own limit and the Indy's peers';
/// 3% is the usual asynchronous budget and stops a rate the generator cannot make from being run silently.
const BAUD_TOLERANCE_PERCENT: u64 = 3;

/// The time constant for `baud`, or `None` when the generator cannot make it within `BAUD_TOLERANCE_PERCENT`.
pub fn divisor(pclk_hz: u32, baud: u32) -> Option<u16> {
    let tc = time_constant(pclk_hz, baud).ok()?;
    let got = crate::baud_for(pclk_hz, tc) as u64;
    let want = baud as u64;
    (got.abs_diff(want) * 100 <= want * BAUD_TOLERANCE_PERCENT).then_some(tc)
}

/// Line control for NT's stop bits (0 one, 1 one and a half, 2 two), parity (0 none, 1 odd, 2 even) and word length
/// (5 to 8), packed as word - 5 in bits 1:0, stop in 3:2, parity in 5:4. `None` for mark and space parity, which the
/// SCC has no mode for, and for any other mix. One and a half stop bits is allowed at every word length; unknown
/// whether the SCC's 1.5 setting is meant for 5-bit words only, as a 16550's is.
pub fn line_control(stop: u8, parity: u8, word: u8) -> Option<u8> {
    let w = word.checked_sub(5).filter(|&w| w < 4)?;
    (stop <= 2 && parity <= 2).then_some(w | stop << 2 | parity << 4)
}

fn unpack(lcr: u8) -> (u8, Parity, Stop) {
    let parity = match lcr >> 4 & 3 {
        1 => Parity::Odd,
        2 => Parity::Even,
        _ => Parity::None,
    };
    let stop = match lcr >> 2 & 3 {
        1 => Stop::OneAndHalf,
        2 => Stop::Two,
        _ => Stop::One,
    };
    ((lcr & 3) + 5, parity, stop)
}

/// A channel and what it cannot be asked: the write-only registers, in `Port`, and the receive error bits that
/// `line_status` reported for the character `get` will read next.
pub struct Com {
    port: Port,
    err: u8,
}

impl Com {
    pub fn new(ch: Channel, pclk_hz: u32) -> Com {
        Com { port: Port::new(ch, pclk_hz), err: 0 }
    }

    pub fn pclk_hz(&self) -> u32 {
        self.port.pclk_hz()
    }

    /// Programs the whole channel for `tc` and `lcr`, as the PROM and IRIX do for a change of rate or format; the modem
    /// outputs and loopback stay as last set and no interrupt is enabled.
    pub fn set_baud<H: Io>(&mut self, h: &mut H, tc: u16, lcr: u8) {
        let (bits, parity, stop) = unpack(lcr);
        // the format was checked by `line_control`
        let _ = self.port.configure_tc(h, bits, parity, stop, tc);
    }

    /// No interrupt source, the receive FIFO and its errors emptied, the modem outputs and loopback as `mcr` says.
    pub fn reset<H: Io>(&mut self, h: &mut H, mcr: u8) {
        self.port.set_interrupts(h, false, false, 0);
        self.err = 0;
        for _ in 0..RX_DEPTH {
            if !self.port.ch.rx_ready(h) {
                break;
            }
            let _ = self.get(h);
        }
        self.port.ch.command(h, cmd::ERROR_RESET);
        self.port.ch.command(h, cmd::RESET_EXT_STATUS);
        self.set_modem_control(h, mcr);
    }

    /// The channel has a received character waiting, which is what its interrupt follows. RR0 has no side effects, and
    /// reading the channel's own keeps the shared RR3 and its pointer out of it.
    pub fn interrupt_pending<H: Io>(&mut self, h: &mut H) -> bool {
        self.port.ch.rx_ready(h)
    }

    /// Takes the receiver's interrupts: the master enable (chip-wide, the PROM leaves it off), a reset of the highest
    /// interrupt under service (the last step of an interrupt, software expectation), then every received character.
    pub fn enable_rx_interrupt<H: Io>(&mut self, h: &mut H) {
        self.port.ch.write_reg(h, wr::MASTER, WR9_MIE);
        self.port.ch.command(h, cmd::RESET_IUS);
        self.port.set_interrupts(h, true, false, 0);
    }

    /// Silences the channel's sources, which drops its interrupt; the master enable stays.
    pub fn disable_interrupts<H: Io>(&mut self, h: &mut H) {
        self.port.set_interrupts(h, false, false, 0);
    }

    pub fn set_modem_control<H: Io>(&mut self, h: &mut H, mcr: u8) {
        self.port.set_dtr(h, mcr & MCR_DTR != 0);
        self.port.set_rts(h, mcr & MCR_RTS != 0);
        self.port.set_loopback(h, mcr & MCR_LOOP != 0);
    }

    /// CTS and DCD. Unknown: whether the Indy's connector wires anything to the SCC's other status inputs, so DSR and
    /// the ring indicator read clear, as do the 16550's delta bits.
    pub fn modem_status<H: Io>(&mut self, h: &mut H) -> u8 {
        let m = self.port.modem_in(h);
        (if m.cts { MSR_CTS } else { 0 }) | (if m.dcd { MSR_DCD } else { 0 })
    }

    /// RR0 and RR1 as the 16550's line status. The error bits are those of the character at the head of the FIFO, which
    /// `get` reads next. Errors with nothing to read (a sticky overrun) are cleared here.
    pub fn line_status<H: Io>(&mut self, h: &mut H) -> u8 {
        let ch = self.port.ch;
        let s0 = ch.status(h);
        let s1 = ch.read_reg(h, rr::SPECIAL);
        let err = s1 & (RR1_PARITY | RR1_OVERRUN | RR1_FRAMING);
        let mut lsr = 0;
        if s0 & RR0_RX_AVAIL != 0 {
            lsr |= LSR_DATA_READY;
            self.err = err;
        } else if err != 0 {
            ch.command(h, cmd::ERROR_RESET);
        }
        if err & RR1_OVERRUN != 0 {
            lsr |= LSR_OVERRUN;
        }
        if err & RR1_PARITY != 0 {
            lsr |= LSR_PARITY;
        }
        if err & RR1_FRAMING != 0 {
            lsr |= LSR_FRAMING;
        }
        if s0 & RR0_BREAK != 0 {
            lsr |= LSR_BREAK;
            // the status latch holds the break until it is re-armed
            ch.command(h, cmd::RESET_EXT_STATUS);
        }
        if s0 & RR0_TX_EMPTY != 0 {
            lsr |= LSR_THR_EMPTY;
        }
        if s1 & RR1_ALL_SENT != 0 {
            lsr |= LSR_TX_EMPTY;
        }
        lsr
    }

    /// Writes the transmit buffer; the caller has seen `LSR_THR_EMPTY`, since the buffer holds one character.
    pub fn put<H: Io>(&mut self, h: &mut H, c: u8) {
        h.write8(self.port.ch.data_port(), c);
    }

    /// Reads the receive buffer, then clears the errors `line_status` reported for it.
    pub fn get<H: Io>(&mut self, h: &mut H) -> u8 {
        let c = h.read8(self.port.ch.data_port());
        if core::mem::take(&mut self.err) != 0 {
            self.port.ch.command(h, cmd::ERROR_RESET);
        }
        c
    }
}
