//! Memory controller registers (MC specification, sections 4 and 5). Each is 64 bits wide
//! and answers at two word addresses; a little-endian CPU uses the even one.
#![no_std]

use mmio::Io;

/// The register block and the refresh-period counter, the same on the Indy and the Indigo2.
pub const MC: u32 = 0x1fa0_0000;
pub const MC_RPSS: u32 = MC + 0x1000;

pub const CPUCTRL0: u32 = 0x00;
pub const SYSID: u32 = 0x18;
pub const CPU_ERROR_ADDR: u32 = 0xe0;
pub const CPU_ERROR_STATUS: u32 = 0xe8;
pub const GIO_ERROR_ADDR: u32 = 0xf0;
pub const GIO_ERROR_STATUS: u32 = 0xf8;

pub mod cpuctrl0 {
    /// Must stay set: the MC writes the CPU's Cause bits only while it is.
    pub const INT_EN: u32 = 1 << 13;
    /// Reset the CPU only; refresh continues so RAM stays.
    pub const WR_ST: u32 = 1 << 16;
    /// Same effect as cycling power.
    pub const SIN: u32 = 1 << 9;
    /// Warm reset of the CPU alone.
    pub const WRST: u32 = 1 << 19;
    /// The little-endian register view (MC specification 5.1; NetBSD `IMC_CPUCTRL0_LITTLE`).
    pub const LITTLE: u32 = 1 << 18;
    /// Bits that start a reset when written as one.
    pub const REQUESTS: u32 = SIN | WR_ST | WRST;
}

/// CPUCTRL0 as read, ready to write back with LITTLE set and no reset requested. `WR_ST` leaves
/// LITTLE as the stock flip's whole-register store left it, so a little-endian stage sets it itself.
pub const fn with_little(cpuctrl0: u32) -> u32 {
    cpuctrl0 & !cpuctrl0::REQUESTS | cpuctrl0::LITTLE
}

pub fn set_little<H: Io>(h: &mut H) {
    let v = read(h, CPUCTRL0);
    write(h, CPUCTRL0, with_little(v));
}

/// The even word of the register at `off` (a multiple of 8).
fn even(off: u32) -> u32 {
    MC + (off & !4)
}

pub fn read<H: Io>(h: &mut H, off: u32) -> u32 {
    h.read32(even(off))
}

pub fn write<H: Io>(h: &mut H, off: u32, v: u32) {
    h.write32(even(off), v);
}

/// Read-modify-write: the other control bits (INT_EN, watchdog, endian) stay as they are.
pub fn set_cpuctrl0_bits<H: Io>(h: &mut H, bits: u32) {
    let v = read(h, CPUCTRL0);
    write(h, CPUCTRL0, v | bits);
}

pub fn revision<H: Io>(h: &mut H) -> u32 {
    read(h, SYSID) & 0xf
}

/// What the MC latched for a bus error, as read; `clear` acknowledges it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct BusError {
    pub cpu_addr: u32,
    pub cpu_status: u32,
    pub gio_addr: u32,
    pub gio_status: u32,
}

impl BusError {
    pub fn pending(&self) -> bool {
        self.cpu_status != 0 || self.gio_status != 0
    }
}

pub fn read_bus_error<H: Io>(h: &mut H) -> BusError {
    BusError {
        cpu_addr: read(h, CPU_ERROR_ADDR),
        cpu_status: read(h, CPU_ERROR_STATUS),
        gio_addr: read(h, GIO_ERROR_ADDR),
        gio_status: read(h, GIO_ERROR_STATUS),
    }
}

/// A write of zero to either status register clears it (software expectation: Linux).
pub fn clear_bus_error<H: Io>(h: &mut H) {
    write(h, CPU_ERROR_STATUS, 0);
    write(h, GIO_ERROR_STATUS, 0);
}

/// The refresh-period counter, 100 ns per tick.
pub fn rpss<H: Io>(h: &mut H) -> u32 {
    h.read32(MC_RPSS)
}
