use mmio::Block;

/// What a counting register window reports: 32-bit stores and loads since the last reset.
pub trait Counting {
    fn counts(&self) -> (u32, u32);
    fn reset_counts(&mut self);
}

/// A register window that counts its accesses, the bus-write number a speed claim needs.
pub struct Counted<B: Block> {
    pub inner: B,
    writes: u32,
    reads: u32,
}

impl<B: Block> Counted<B> {
    pub fn new(inner: B) -> Self {
        Counted { inner, writes: 0, reads: 0 }
    }
}

impl<B: Block> Counting for Counted<B> {
    fn counts(&self) -> (u32, u32) {
        (self.writes, self.reads)
    }
    fn reset_counts(&mut self) {
        self.writes = 0;
        self.reads = 0;
    }
}

impl<B: Block> Block for Counted<B> {
    fn read8(&mut self, off: u32) -> u8 {
        self.reads = self.reads.wrapping_add(1);
        self.inner.read8(off)
    }
    fn write8(&mut self, off: u32, v: u8) {
        self.writes = self.writes.wrapping_add(1);
        self.inner.write8(off, v)
    }
    fn read32(&mut self, off: u32) -> u32 {
        self.reads = self.reads.wrapping_add(1);
        self.inner.read32(off)
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.writes = self.writes.wrapping_add(1);
        self.inner.write32(off, v)
    }
    fn sync(&mut self) {
        self.inner.sync()
    }
    fn stall_us(&mut self, us: u32) {
        self.inner.stall_us(us)
    }
}
