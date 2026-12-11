//! Register numbers and bit masks. Names and layouts are Zilog's (data sheet figures 15 to 20);
//! grades and the addresses of the shipped-code uses are in chips `devices/z85c30/registers.toml`
//! (commit e6d0131f).

/// Write register numbers (the pointer value written to WR0 first).
pub mod wr {
    pub const CMD: u8 = 0;
    pub const INT_MODE: u8 = 1;
    pub const VECTOR: u8 = 2;
    pub const RX: u8 = 3;
    pub const MODE: u8 = 4;
    pub const TX: u8 = 5;
    pub const TX_BUF: u8 = 8;
    pub const MASTER: u8 = 9;
    pub const MISC: u8 = 10;
    pub const CLOCK: u8 = 11;
    pub const TC_LO: u8 = 12;
    pub const TC_HI: u8 = 13;
    pub const CTRL: u8 = 14;
    pub const EXT_INT: u8 = 15;
    /// WR7' is reached through pointer 7 once WR15 bit 0 is set (inferred: registers.toml wr7p).
    pub const EXT_FEATURE: u8 = 7;
}

/// Read register numbers (the pointer value written to WR0 before the read).
pub mod rr {
    pub const STATUS: u8 = 0;
    pub const SPECIAL: u8 = 1;
    pub const VECTOR: u8 = 2;
    pub const PENDING: u8 = 3;
    pub const RX_BUF: u8 = 8;
    pub const TC_LO: u8 = 12;
    pub const TC_HI: u8 = 13;
    pub const EXT_INT: u8 = 15;
}

/// WR0 command codes (bits 5:3).
pub mod cmd {
    pub const RESET_EXT_STATUS: u8 = 0x10;
    pub const ENABLE_INT_NEXT_RX: u8 = 0x20;
    pub const RESET_TX_INT: u8 = 0x28;
    pub const ERROR_RESET: u8 = 0x30;
    pub const RESET_IUS: u8 = 0x38;
}

/// WR1.
pub const WR1_EXT_INT: u8 = 1 << 0;
pub const WR1_TX_INT: u8 = 1 << 1;
pub const WR1_RX_ALL: u8 = 2 << 3;

/// WR3 and WR5 bit-count fields are the same two bits at different positions.
pub const WR3_RX_ENABLE: u8 = 1 << 0;
pub const WR5_RTS: u8 = 1 << 1;
pub const WR5_TX_ENABLE: u8 = 1 << 3;
pub const WR5_BREAK: u8 = 1 << 4;
pub const WR5_DTR: u8 = 1 << 7;

/// WR4 clock mode x16, the only mode the IRIX driver and the PROM use.
pub const WR4_X16: u8 = 1 << 6;

/// WR9.
pub const WR9_RESET_B: u8 = 0x40;
pub const WR9_RESET_A: u8 = 0x80;
pub const WR9_RESET_HW: u8 = 0xc0;
pub const WR9_MIE: u8 = 1 << 3;

/// WR11: receive and transmit clocks from the baud rate generator, TRxC an input (PROM and IRIX).
pub const WR11_BRG: u8 = 0x50;

/// WR14.
pub const WR14_BRG_ENABLE: u8 = 1 << 0;
/// Baud generator source: set takes PCLK, clear takes RTxC. The Indy's shipped code leaves it clear (inferred, chips
/// `devices/z85c30`), so this is never written.
pub const WR14_BRG_PCLK: u8 = 1 << 1;
/// Local loopback: the receiver takes the transmitter's output (data sheet figure 18).
pub const WR14_LOOPBACK: u8 = 1 << 4;

/// WR15 bit 0 selects WR7' on the 85C30 (inferred), and the status interrupt enables.
pub const WR15_WR7P: u8 = 1 << 0;

/// RR0.
pub const RR0_RX_AVAIL: u8 = 1 << 0;
pub const RR0_TX_EMPTY: u8 = 1 << 2;
pub const RR0_DCD: u8 = 1 << 3;
pub const RR0_CTS: u8 = 1 << 5;
pub const RR0_BREAK: u8 = 1 << 7;

/// RR1.
pub const RR1_ALL_SENT: u8 = 1 << 0;
pub const RR1_PARITY: u8 = 1 << 4;
pub const RR1_OVERRUN: u8 = 1 << 5;
pub const RR1_FRAMING: u8 = 1 << 6;

/// RR3 (channel A only).
pub const RR3_B_EXT: u8 = 1 << 0;
pub const RR3_B_TX: u8 = 1 << 1;
pub const RR3_B_RX: u8 = 1 << 2;
pub const RR3_A_EXT: u8 = 1 << 3;
pub const RR3_A_TX: u8 = 1 << 4;
pub const RR3_A_RX: u8 = 1 << 5;
