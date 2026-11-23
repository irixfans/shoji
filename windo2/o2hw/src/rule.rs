//! The byte-order rule: address invariance, so wide registers read back swapped and byte
//! registers do not. Each constant is a hardware unknown that one line settles.
use crate::Backend;

/// Where a byte-wide device's register sits inside its doubleword (unknown on hardware;
/// software expectation: MACE reading, the byte is lane 7).
pub const BYTE_DEV_POS: u32 = 7;
/// Spacing of byte-wide devices in the MACE ISA window.
pub const BYTE_DEV_STRIDE: u32 = 0x100;

/// How byte accesses to PCI I/O and memory map onto byte lanes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PciByteRule {
    /// The byte at address a is device byte a (address invariance).
    Invariant,
    /// Lanes within a word are reversed.
    Xor3,
}
pub const PCI_BYTE_RULE: PciByteRule = PciByteRule::Invariant;

/// Bus-master addresses reach RAM through two views, `0` and `0x4000_0000`. The model's view 0
/// keeps byte addresses for byte accesses and its `0x4000_0000` view reverses them (the spec says
/// the opposite); on hardware it is unknown (approximation: the model's view 0).
pub const PCI_DMA_VIEW_BASE: u32 = 0;

/// Pixel order inside one GBE fetch (unknown on hardware).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PixelOrder {
    LeftmostAtLowAddress,
    LeftmostAtHighAddress,
}
pub const GBE_PIXEL_ORDER: PixelOrder = PixelOrder::LeftmostAtLowAddress;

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

pub fn pci_byte_addr(a: u32) -> u32 {
    match PCI_BYTE_RULE {
        PciByteRule::Invariant => a,
        PciByteRule::Xor3 => a ^ 3,
    }
}

/// Address of register `n` of a byte-wide device in the MACE ISA window.
pub const fn dev_byte(base: u32, n: u32) -> u32 {
    base + BYTE_DEV_STRIDE * n + BYTE_DEV_POS
}

pub fn read8<B: Backend>(b: &mut B, a: u32) -> u8 {
    b.load8(a)
}
pub fn write8<B: Backend>(b: &mut B, a: u32, v: u8) {
    b.store8(a, v)
}
pub fn read32<B: Backend>(b: &mut B, a: u32) -> u32 {
    wire32(b.load32(a))
}
pub fn write32<B: Backend>(b: &mut B, a: u32, v: u32) {
    b.store32(a, wire32(v))
}
pub fn read64<B: Backend>(b: &mut B, a: u32) -> u64 {
    wire64(b.load64(a))
}
pub fn write64<B: Backend>(b: &mut B, a: u32, v: u64) {
    b.store64(a, wire64(v))
}

/// A field of a descriptor in RAM that a device reads: big-endian by byte address.
pub fn be32(v: u32) -> u32 {
    v.to_be()
}
pub fn be64(v: u64) -> u64 {
    v.to_be()
}
