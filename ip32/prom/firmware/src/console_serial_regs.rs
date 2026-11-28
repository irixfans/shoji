//! Addresses of the two MACE ISA 16550 serial ports.

/// Register 0 (data and divisor-low) of port 0 and port 1, on the ISA window's last byte lane.
pub const UART_BASE: [u32; 2] = [0xbf39_0007, 0xbf39_8007];
/// Register n of a port is n * 0x100 above register 0.
pub const UART_REG_STRIDE: u32 = 0x100;
