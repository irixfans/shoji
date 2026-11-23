//! The single register-access layer. All hardware access goes through
//! [`Regs`]; a port supplies a [`Backend`] window onto the HPC3 I/O block.

/// 8-bit devices behind the HPC3 sit in bits 7:0 of a word. A little-endian
/// byte access at word offset +0 reaches them (big-endian code uses +3).
pub const LANE: u32 = 0;

/// Word registers keep their value for a little-endian CPU on these chips
/// (HPC3 specification: word-oriented code is not endian sensitive).
pub const WORD_SWAP: bool = false;

/// A window onto the HPC3 I/O block (first HPC3 chip, physical 0x1fb80000).
/// Offsets are from its start.
pub trait Backend {
    fn read8(&mut self, off: u32) -> u8;
    fn write8(&mut self, off: u32, v: u8);
    fn read32(&mut self, off: u32) -> u32;
    fn write32(&mut self, off: u32, v: u32);
    /// Order earlier stores before later ones (`sync`).
    fn sync(&mut self);
    fn stall_us(&mut self, us: u32);
}

#[inline]
fn word(v: u32) -> u32 {
    if WORD_SWAP {
        v.swap_bytes()
    } else {
        v
    }
}

/// Where one SCSI channel's registers sit in the HPC3 block.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// Channel DMA registers (channel 0 `+0x10000`, channel 1 `+0x12000`).
    pub dma: u32,
    /// WD33C93A: address/status register at +0, data/command at +4.
    pub wd: u32,
}

impl Layout {
    pub const SCSI0: Layout = Layout { dma: 0x10000, wd: 0x44000 };
    pub const SCSI1: Layout = Layout { dma: 0x12000, wd: 0x4c000 };
    /// Ethernet: `dma` is the receive channel (transmit is 0x2000 on), `wd` the Seeq.
    pub const ENET: Layout = Layout { dma: 0x14000, wd: 0x54000 };
}

pub struct Regs<B: Backend> {
    pub b: B,
    pub layout: Layout,
}

impl<B: Backend> Regs<B> {
    pub fn new(b: B, layout: Layout) -> Self {
        Regs { b, layout }
    }

    #[inline]
    pub fn read32(&mut self, off: u32) -> u32 {
        word(self.b.read32(off))
    }

    #[inline]
    pub fn write32(&mut self, off: u32, v: u32) {
        self.b.write32(off, word(v));
    }

    #[inline]
    pub fn dev8_read(&mut self, off: u32) -> u8 {
        self.b.read8(off + LANE)
    }

    #[inline]
    pub fn dev8_write(&mut self, off: u32, v: u8) {
        self.b.write8(off + LANE, v);
    }

    #[inline]
    pub fn sync(&mut self) {
        self.b.sync();
    }

    #[inline]
    pub fn stall_us(&mut self, us: u32) {
        self.b.stall_us(us);
    }
}
