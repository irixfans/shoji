//! Addresses and bit masks of the two MACE PS/2 ports.

use crate::regs::MACE_ISA_RING_BASE;

/// Port 0 (keyboard) and port 1 (mouse): four 64-bit registers each, 0x20 apart.
pub const PS2_BASE: u32 = 0xbf32_0000;
pub const PORT_STRIDE: u32 = 0x20;
pub const REG_TX: u32 = 0x00;
pub const REG_RX: u32 = 0x08;
pub const REG_CONTROL: u32 = 0x10;
pub const REG_STATUS: u32 = 0x18;

/// Status bits. The receive register's bits 15:8 repeat the status.
pub const ST_TX_EMPTY: u32 = 0x08;
pub const ST_RX_FULL: u32 = 0x10;
pub const ST_PARITY_ERROR: u32 = 0x40;
pub const ST_FRAMING_ERROR: u32 = 0x80;
pub const ST_ERRORS: u32 = ST_PARITY_ERROR | ST_FRAMING_ERROR;

/// Control bits written with every transmitted byte.
pub const CTL_TX_ENABLE: u32 = 0x02;
pub const CTL_CLOCK_ENABLE: u32 = 0x10;

/// The ISA ring-base register's two words, and the bit of the low one that picks how a received byte
/// is read.
pub const ISA_RING_HIGH_WORD: u32 = MACE_ISA_RING_BASE;
pub const ISA_RING_LOW_WORD: u32 = MACE_ISA_RING_BASE + 4;
pub const ISA_RING_SHIFT_BIT: u32 = 0x10;
