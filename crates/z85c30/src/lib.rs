//! The Zilog 85C30 SCC as the Indy and Indigo2 IOC2 carries it (a VTI 85CX30: the IOC specification
//! section 2.1 and 4.1, and its appendix, the VTI 85C30 specification). Each channel is a command
//! port and a data port, one byte at a time; every other register takes two command-port accesses
//! (pointer, then value). The two accesses are not atomic: a caller serialises per chip.
#![no_std]

#[cfg(any(test, feature = "sim"))]
extern crate std;

use mmio::Io;

pub mod com;
pub mod ioc2;
pub mod regs;
#[cfg(any(test, feature = "sim"))]
pub mod sim;

use regs::*;

/// Command and data ports of the IOC2's SCC. IOC specification 4.1: address bit 1 selects the
/// channel (high is channel 2, A), bit 0 command (low) or data (high); the ports are one byte
/// per word, and the decoder drops the low two address bits (windy design 5.4, 8).
pub const IOC2_B_CMD: u64 = 0x1fbd_9830;
pub const IOC2_B_DATA: u64 = 0x1fbd_9834;
pub const IOC2_A_CMD: u64 = 0x1fbd_9838;
pub const IOC2_A_DATA: u64 = 0x1fbd_983c;

/// IOC2 DMA_SEL register, serial port clock select in bits 5:4 (IOC specification 4.6).
pub const IOC2_DMA_SEL: u64 = 0x1fbd_9868;

/// IOC2 "10 MHz internal clock", the select default after reset (IOC 4.6).
pub const PCLK_IOC2_INTERNAL_HZ: u32 = 10_000_000;
/// IOC2 "6.67 MHz internal clock", as the specification rounds it.
pub const PCLK_IOC2_INTERNAL_ALT_HZ: u32 = 6_670_000;
/// The baud generator's input, from the Indigo's PROM, the IRIX driver and Linux's IP22 driver (chips
/// `devices/z85c30`). Every one of them leaves WR14 bit 1 clear, which names RTxC as the source, so the 3.672 MHz arrives on
/// RTxC and the IOC2's PCLK select does not set the baud (inferred from the bit's name; nothing was measured).
pub const RTXC_INDIGO_HZ: u32 = 3_672_000;

/// The PCLK frequency a DMA_SEL value selects, or None for the external clock (values 2 and 3),
/// whose frequency is unknown.
pub fn ioc2_pclk_hz(dma_sel: u8) -> Option<u32> {
    match (dma_sel >> 4) & 3 {
        0 => Some(PCLK_IOC2_INTERNAL_HZ),
        1 => Some(PCLK_IOC2_INTERNAL_ALT_HZ),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Zero baud, or a time constant that does not fit the 16-bit generator register.
    BadBaud,
    /// Character size outside 5 to 8 bits.
    BadFormat,
}

/// Baud rate generator time constant at the x16 clock: `(PCLK + 16 baud) / (32 baud) - 2`, the
/// rounding form the PROM and IRIX use (chips `devices/z85c30/registers.toml` wr12), which is
/// the data sheet's `PCLK / (2 baud 16) - 2` rounded to nearest. Unknown: the generator's
/// smallest legal constant, so only a negative result is refused.
pub fn time_constant(pclk_hz: u32, baud: u32) -> Result<u16, Error> {
    if baud == 0 {
        return Err(Error::BadBaud);
    }
    let div = 32 * baud as u64;
    let tc = (pclk_hz as u64 + 16 * baud as u64) / div;
    let tc = tc.checked_sub(2).ok_or(Error::BadBaud)?;
    u16::try_from(tc).map_err(|_| Error::BadBaud)
}

/// The baud rate a time constant gives at the x16 clock.
pub fn baud_for(pclk_hz: u32, tc: u16) -> u32 {
    (pclk_hz as u64 / (32 * (tc as u64 + 2))) as u32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parity {
    None,
    Odd,
    Even,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    One,
    OneAndHalf,
    Two,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub baud: u32,
    /// 5 to 8.
    pub data_bits: u8,
    pub parity: Parity,
    pub stop: Stop,
}

/// WR3 bits 7:6 and WR5 bits 6:5 take the same code: 0 five, 1 seven, 2 six, 3 eight.
fn bits_code(n: u8) -> Result<u8, Error> {
    match n {
        5 => Ok(0),
        6 => Ok(2),
        7 => Ok(1),
        8 => Ok(3),
        _ => Err(Error::BadFormat),
    }
}

/// One channel's two ports, by physical address.
#[derive(Clone, Copy, Debug)]
pub struct Channel {
    cmd: u64,
    data: u64,
}

impl Channel {
    pub const fn new(cmd: u64, data: u64) -> Channel {
        Channel { cmd, data }
    }

    /// The data port's address.
    pub const fn data_port(&self) -> u64 {
        self.data
    }

    /// Writes register `reg` (0 to 15). WR0 is the command port itself; 8 to 15 go out as they
    /// stand, which is the point-high command plus the low three bits (chips registers.toml).
    /// The pointer must be clear on entry, as it is after every complete access.
    pub fn write_reg<H: Io>(&self, h: &mut H, reg: u8, v: u8) {
        if reg != 0 {
            h.write8(self.cmd, reg);
        }
        h.write8(self.cmd, v);
    }

    pub fn read_reg<H: Io>(&self, h: &mut H, reg: u8) -> u8 {
        if reg != 0 {
            h.write8(self.cmd, reg);
        }
        h.read8(self.cmd)
    }

    pub fn status<H: Io>(&self, h: &mut H) -> u8 {
        self.read_reg(h, rr::STATUS)
    }

    pub fn tx_ready<H: Io>(&self, h: &mut H) -> bool {
        self.status(h) & RR0_TX_EMPTY != 0
    }

    pub fn rx_ready<H: Io>(&self, h: &mut H) -> bool {
        self.status(h) & RR0_RX_AVAIL != 0
    }

    /// Sends one byte if the transmit buffer is empty.
    pub fn try_put<H: Io>(&self, h: &mut H, c: u8) -> bool {
        if !self.tx_ready(h) {
            return false;
        }
        h.write8(self.data, c);
        true
    }

    /// Takes one received byte with its RR1 error bits (`RR1_PARITY`, `RR1_OVERRUN`,
    /// `RR1_FRAMING`). RR1 describes the character at the head of the FIFO, so it is read before
    /// the data; a nonzero error is cleared with the error reset command.
    pub fn try_get<H: Io>(&self, h: &mut H) -> Option<(u8, u8)> {
        if !self.rx_ready(h) {
            return None;
        }
        let err = self.read_reg(h, rr::SPECIAL) & (RR1_PARITY | RR1_OVERRUN | RR1_FRAMING);
        let c = h.read8(self.data);
        if err != 0 {
            self.write_reg(h, wr::CMD, cmd::ERROR_RESET);
        }
        Some((c, err))
    }

    pub fn command<H: Io>(&self, h: &mut H, c: u8) {
        self.write_reg(h, wr::CMD, c);
    }
}

/// The chip: channel A and B. Registers 2, 9 and RR3 are shared and reached through either.
#[derive(Clone, Copy, Debug)]
pub struct Scc {
    pub a: Channel,
    pub b: Channel,
}

/// Interrupt pending bits from RR3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pending(pub u8);

impl Pending {
    pub fn b_rx(self) -> bool {
        self.0 & RR3_B_RX != 0
    }
    pub fn b_tx(self) -> bool {
        self.0 & RR3_B_TX != 0
    }
    pub fn b_ext(self) -> bool {
        self.0 & RR3_B_EXT != 0
    }
    pub fn a_rx(self) -> bool {
        self.0 & RR3_A_RX != 0
    }
    pub fn a_tx(self) -> bool {
        self.0 & RR3_A_TX != 0
    }
    pub fn a_ext(self) -> bool {
        self.0 & RR3_A_EXT != 0
    }
    pub fn any(self) -> bool {
        self.0 & 0x3f != 0
    }
}

impl Scc {
    /// The IOC2's chip. Channel B is Zilog channel B and the PROM console, serial(0) (windy
    /// design 5.4, inferred).
    pub const IOC2: Scc = Scc {
        b: Channel::new(IOC2_B_CMD, IOC2_B_DATA),
        a: Channel::new(IOC2_A_CMD, IOC2_A_DATA),
    };

    /// Hardware reset of both channels (WR9 0xc0). Unknown: every register's reset value, so a
    /// channel is configured completely before use.
    pub fn hardware_reset<H: Io>(&self, h: &mut H) {
        self.b.write_reg(h, wr::MASTER, WR9_RESET_HW);
    }

    /// Master interrupt enable. Vector-include and status-high stay clear, as in the shipped code.
    pub fn set_master_interrupt<H: Io>(&self, h: &mut H, on: bool) {
        self.b.write_reg(h, wr::MASTER, if on { WR9_MIE } else { 0 });
    }

    /// RR3, read through channel A (it is zero from channel B).
    pub fn pending<H: Io>(&self, h: &mut H) -> Pending {
        Pending(self.a.read_reg(h, rr::PENDING))
    }

    /// Reset highest interrupt-under-service, the last step of an interrupt.
    pub fn reset_ius<H: Io>(&self, h: &mut H) {
        self.a.command(h, cmd::RESET_IUS);
    }
}

/// Modem input lines from RR0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModemIn {
    pub dcd: bool,
    pub cts: bool,
}

/// What the channel's write-only registers hold, kept here because they cannot be read back
/// (reading WR7' back is inferred only, so it is not used).
#[derive(Clone, Copy, Debug)]
pub struct Port {
    pub ch: Channel,
    pclk_hz: u32,
    wr1: u8,
    wr5: u8,
    wr14: u8,
    wr15: u8,
}

impl Port {
    pub fn new(ch: Channel, pclk_hz: u32) -> Port {
        Port { ch, pclk_hz, wr1: 0, wr5: 0, wr14: 0, wr15: 0 }
    }

    pub fn pclk_hz(&self) -> u32 {
        self.pclk_hz
    }

    /// Programs a whole channel: x16 clock, character format, baud generator, receiver and
    /// transmitter on, interrupt selects and modem outputs as last set. The order is the PROM's and
    /// IRIX's: generator off, mode, receive and transmit parameters, clocks, time constant,
    /// generator on, then the receiver and transmitter enables (chips registers.toml wr3 to wr14).
    pub fn configure<H: Io>(&mut self, h: &mut H, c: &Config) -> Result<(), Error> {
        let tc = time_constant(self.pclk_hz, c.baud)?;
        self.configure_tc(h, c.data_bits, c.parity, c.stop, tc)
    }

    /// `configure` with the time constant given, for a caller that has already turned the baud rate into one.
    pub fn configure_tc<H: Io>(&mut self, h: &mut H, data_bits: u8, parity: Parity, stop: Stop, tc: u16) -> Result<(), Error> {
        let bits = bits_code(data_bits)?;
        let stop = match stop {
            Stop::One => 1,
            Stop::OneAndHalf => 2,
            Stop::Two => 3,
        } << 2;
        let parity = match parity {
            Parity::None => 0,
            Parity::Odd => 1,
            Parity::Even => 3,
        };
        let ch = self.ch;
        self.wr5 = (self.wr5 & (WR5_DTR | WR5_RTS)) | (bits << 5);
        ch.write_reg(h, wr::CTRL, 0);
        ch.write_reg(h, wr::MODE, WR4_X16 | stop | parity);
        ch.write_reg(h, wr::RX, bits << 6);
        ch.write_reg(h, wr::TX, self.wr5);
        ch.write_reg(h, wr::INT_MODE, self.wr1);
        ch.write_reg(h, wr::EXT_INT, self.wr15);
        ch.write_reg(h, wr::MISC, 0);
        ch.write_reg(h, wr::CLOCK, WR11_BRG);
        ch.write_reg(h, wr::TC_LO, tc as u8);
        ch.write_reg(h, wr::TC_HI, (tc >> 8) as u8);
        ch.write_reg(h, wr::CTRL, WR14_BRG_ENABLE | self.wr14);
        ch.write_reg(h, wr::RX, (bits << 6) | WR3_RX_ENABLE);
        self.wr5 |= WR5_TX_ENABLE;
        ch.write_reg(h, wr::TX, self.wr5);
        ch.command(h, cmd::RESET_EXT_STATUS);
        Ok(())
    }

    /// Changes only the baud rate: generator off, new constant, generator on.
    pub fn set_baud<H: Io>(&mut self, h: &mut H, baud: u32) -> Result<(), Error> {
        let tc = time_constant(self.pclk_hz, baud)?;
        self.ch.write_reg(h, wr::CTRL, 0);
        self.ch.write_reg(h, wr::TC_LO, tc as u8);
        self.ch.write_reg(h, wr::TC_HI, (tc >> 8) as u8);
        self.ch.write_reg(h, wr::CTRL, WR14_BRG_ENABLE | self.wr14);
        Ok(())
    }

    /// Local loopback on or off, the generator left running.
    pub fn set_loopback<H: Io>(&mut self, h: &mut H, on: bool) {
        self.wr14 = if on { WR14_LOOPBACK } else { 0 };
        self.ch.write_reg(h, wr::CTRL, WR14_BRG_ENABLE | self.wr14);
    }

    fn put_wr5<H: Io>(&mut self, h: &mut H, set: u8, clear: u8) {
        self.wr5 = (self.wr5 & !clear) | set;
        self.ch.write_reg(h, wr::TX, self.wr5);
    }

    pub fn set_dtr<H: Io>(&mut self, h: &mut H, on: bool) {
        let (s, c) = if on { (WR5_DTR, 0) } else { (0, WR5_DTR) };
        self.put_wr5(h, s, c);
    }

    pub fn set_rts<H: Io>(&mut self, h: &mut H, on: bool) {
        let (s, c) = if on { (WR5_RTS, 0) } else { (0, WR5_RTS) };
        self.put_wr5(h, s, c);
    }

    pub fn set_break<H: Io>(&mut self, h: &mut H, on: bool) {
        let (s, c) = if on { (WR5_BREAK, 0) } else { (0, WR5_BREAK) };
        self.put_wr5(h, s, c);
    }

    pub fn modem_in<H: Io>(&self, h: &mut H) -> ModemIn {
        let s = self.ch.status(h);
        ModemIn { dcd: s & RR0_DCD != 0, cts: s & RR0_CTS != 0 }
    }

    /// Selects the interrupt sources: received characters (all of them), transmit buffer empty,
    /// and external/status changes from the WR15 sources in `ext_sources`
    /// (DCD 0x08, CTS 0x20, break 0x80 of WR15; bit 0 must stay clear, it selects WR7').
    pub fn set_interrupts<H: Io>(&mut self, h: &mut H, rx: bool, tx: bool, ext_sources: u8) {
        self.wr15 = ext_sources & !WR15_WR7P;
        self.wr1 = (if rx { WR1_RX_ALL } else { 0 })
            | (if tx { WR1_TX_INT } else { 0 })
            | (if self.wr15 != 0 { WR1_EXT_INT } else { 0 });
        self.ch.write_reg(h, wr::EXT_INT, self.wr15);
        self.ch.write_reg(h, wr::INT_MODE, self.wr1);
    }
}

#[cfg(test)]
mod com_tests;
#[cfg(test)]
mod ioc2_tests;
#[cfg(test)]
mod tests;
