//! The IOC3 (device 2 on the Origin 200 Bridge): its byte-wide SuperIO window and interrupt registers,
//! relative to the card's memory BAR0.
#![no_std]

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

