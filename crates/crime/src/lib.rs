//! CRIME, the O2's system controller (CRIME and MACE share one bus rule, see [`rule`]).
#![no_std]

use mmio::Io;

pub const BASE: u64 = 0x1400_0000;
pub const ID: u64 = BASE;
pub const CONTROL: u64 = BASE + 0x08;
pub const INT_STATUS: u64 = BASE + 0x10;
pub const INT_MASK: u64 = BASE + 0x18;
pub const TIMER: u64 = BASE + 0x38;
/// CPU interface control: bit 11 is the cold reset.
pub const CONTROL_COLD_RESET: u64 = 1 << 11;

/// The byte-order rule: address invariance, so wide registers read back swapped and byte
/// registers do not. Each constant is a hardware unknown that one line settles.
pub mod rule {
    use mmio::Io;

    /// Whether a 32- or 64-bit register arrives byte-swapped. True is the design's rule. The spike
    /// QEMU model keeps the register pattern instead, so for it build with `wide-native`.
    pub const WIDE_SWAPPED: bool = !cfg!(feature = "wide-native");

    /// A wide register value as the CPU sees it on the bus (the same conversion both ways).
    pub const fn wire32(v: u32) -> u32 {
        if WIDE_SWAPPED { v.swap_bytes() } else { v }
    }
    pub const fn wire64(v: u64) -> u64 {
        if WIDE_SWAPPED { v.swap_bytes() } else { v }
    }

    pub fn read32<B: Io>(b: &mut B, pa: u64) -> u32 {
        wire32(b.read32(pa))
    }
    pub fn write32<B: Io>(b: &mut B, pa: u64, v: u32) {
        b.write32(pa, wire32(v))
    }
    pub fn read64<B: Io>(b: &mut B, pa: u64) -> u64 {
        wire64(b.read64(pa))
    }
    pub fn write64<B: Io>(b: &mut B, pa: u64, v: u64) {
        b.write64(pa, wire64(v))
    }

    /// A field of a descriptor in RAM that a device reads: big-endian by byte address.
    pub fn be32(v: u32) -> u32 {
        v.to_be()
    }
    pub fn be64(v: u64) -> u64 {
        v.to_be()
    }
}

pub fn id<B: Io>(b: &mut B) -> u64 {
    rule::read64(b, ID)
}

pub fn control<B: Io>(b: &mut B) -> u64 {
    rule::read64(b, CONTROL)
}

pub fn set_control<B: Io>(b: &mut B, v: u64) {
    rule::write64(b, CONTROL, v)
}

pub fn int_status<B: Io>(b: &mut B) -> u64 {
    rule::read64(b, INT_STATUS)
}

pub fn set_int_mask<B: Io>(b: &mut B, v: u64) {
    rule::write64(b, INT_MASK, v)
}

/// The 64-bit free-running counter the clock calibration reads.
pub fn timer<B: Io>(b: &mut B) -> u64 {
    rule::read64(b, TIMER)
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::{Op, Recorder};

    #[test]
    fn wide_registers_swap_and_the_conversion_is_its_own_inverse() {
        let mut r = Recorder::new();
        r.regs.insert(ID, rule::wire64(0x0102_0304_0506_0708));
        assert_eq!(id(&mut r), 0x0102_0304_0506_0708);
        set_int_mask(&mut r, 0x0102_0304_0506_0708);
        assert_eq!(r.ops[1], Op::IoWrite { pa: INT_MASK, bytes: 8, v: rule::wire64(0x0102_0304_0506_0708) });
    }

    #[test]
    fn descriptor_fields_are_big_endian_by_byte_address() {
        assert_eq!(rule::be32(0x1122_3344).to_le_bytes(), [0x11, 0x22, 0x33, 0x44]);
        assert_eq!(rule::be64(1).to_le_bytes(), [0, 0, 0, 0, 0, 0, 0, 1]);
    }
}
