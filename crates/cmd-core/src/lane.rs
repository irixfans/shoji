use mmio::Io;

/// How a 32-bit store reaches the board from a little-endian CPU. The head's open-time probe picks the
/// rule; `mmio` is meant to own the type (design: command layer), so this trait is the hook it will implement.
pub trait LaneRule {
    fn store32<B: Io>(&self, b: &mut B, pa: u64, v: u32);
}

/// The store goes to `pa` as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PassThrough;

/// The store goes to `pa` with bit 2 flipped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AddrXor4;

impl LaneRule for PassThrough {
    #[inline]
    fn store32<B: Io>(&self, b: &mut B, pa: u64, v: u32) {
        b.io_write(pa, 4, v as u64)
    }
}

impl LaneRule for AddrXor4 {
    #[inline]
    fn store32<B: Io>(&self, b: &mut B, pa: u64, v: u32) {
        b.io_write(pa ^ 4, 4, v as u64)
    }
}
