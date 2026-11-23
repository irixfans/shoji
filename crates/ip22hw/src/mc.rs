//! Memory controller registers (MC specification, sections 4 and 5). Each is 64 bits wide
//! and answers at two word addresses; a little-endian CPU uses the even one.

use crate::hw::Hw;
use crate::map::{MC, MC_RPSS};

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
}

/// The even word of the register at `off` (a multiple of 8).
fn even(off: u32) -> u32 {
    MC + (off & !4)
}

pub fn read<H: Hw>(h: &mut H, off: u32) -> u32 {
    h.read32(even(off))
}

pub fn write<H: Hw>(h: &mut H, off: u32, v: u32) {
    h.write32(even(off), v);
}

/// Read-modify-write: the other control bits (INT_EN, watchdog, endian) stay as they are.
pub fn set_cpuctrl0_bits<H: Hw>(h: &mut H, bits: u32) {
    let v = read(h, CPUCTRL0);
    write(h, CPUCTRL0, v | bits);
}

pub fn revision<H: Hw>(h: &mut H) -> u32 {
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

pub fn read_bus_error<H: Hw>(h: &mut H) -> BusError {
    BusError {
        cpu_addr: read(h, CPU_ERROR_ADDR),
        cpu_status: read(h, CPU_ERROR_STATUS),
        gio_addr: read(h, GIO_ERROR_ADDR),
        gio_status: read(h, GIO_ERROR_STATUS),
    }
}

/// A write of zero to either status register clears it (software expectation: Linux).
pub fn clear_bus_error<H: Hw>(h: &mut H) {
    write(h, CPU_ERROR_STATUS, 0);
    write(h, GIO_ERROR_STATUS, 0);
}

/// The refresh-period counter, 100 ns per tick.
pub fn rpss<H: Hw>(h: &mut H) -> u32 {
    h.read32(MC_RPSS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MC;
    use crate::rec::{Op, Recorder};

    #[test]
    fn mc_registers_use_the_even_word() {
        let mut r = Recorder::new();
        r.set(32, MC + 0x18, 0x0000_0005);
        assert_eq!(revision(&mut r), 5);
        // asking for the big-endian word address reaches the same register
        read(&mut r, SYSID + 4);
        assert_eq!(r.ops, [Op::Read32(MC + 0x18, 5), Op::Read32(MC + 0x18, 5)]);
    }


    #[test]
    fn a_cpuctrl0_update_keeps_the_other_bits() {
        let mut r = Recorder::new();
        r.set(32, MC, cpuctrl0::INT_EN | 0x40);
        set_cpuctrl0_bits(&mut r, cpuctrl0::WR_ST);
        assert_eq!(r.writes32(), [(MC, cpuctrl0::INT_EN | 0x40 | cpuctrl0::WR_ST)]);
    }

    #[test]
    fn a_bus_error_is_read_then_cleared_by_writing_zero() {
        let mut r = Recorder::new();
        r.set(32, MC + 0xe0, 0x1234_5678);
        r.set(32, MC + 0xe8, 0x40);
        let e = read_bus_error(&mut r);
        assert!(e.pending());
        assert_eq!((e.cpu_addr, e.cpu_status), (0x1234_5678, 0x40));
        clear_bus_error(&mut r);
        assert_eq!(r.writes32(), [(MC + 0xe8, 0), (MC + 0xf8, 0)]);
    }
}
