//! Device register access, and for the Origins the CPU operations beside it. [`Io`] is a read or a
//! write of 1 to 8 bytes at a physical address, and is all a chip crate needs; any machine can implement
//! it. [`Backend`] adds the R10000 CACHE, coprocessor 0 and TLB operations, the hardware implementation
//! ([`Mmio`], MIPS only, feature `kx`: device space through the KX window) and the recording double
//! for host tests ([`rec::Recorder`], feature `rec`). No HAL issues a device load or store, a CACHE
//! operation or a coprocessor 0 access itself.
#![no_std]
#![cfg_attr(all(target_arch = "mips", feature = "kx"), feature(asm_experimental_arch))]

#[cfg(any(test, feature = "rec"))]
extern crate std;

#[cfg(all(target_arch = "mips", feature = "kx"))]
mod asm;
#[cfg(all(target_arch = "mips", feature = "kx"))]
mod hw;
#[cfg(all(target_arch = "mips", feature = "kx"))]
pub use hw::Mmio;
#[cfg(any(test, feature = "rec"))]
pub mod rec;

/// CACHE operation codes the R10000 defines (R10000 manual, table 10-1). The unified secondary
/// cache has no instruction-side variants: 0x02 and 0x12 are undefined and never issued.
pub mod cacheop {
    pub const INDEX_INVALIDATE_I: u8 = 0x00;
    pub const INDEX_WRITEBACK_INVALIDATE_D: u8 = 0x01;
    pub const INDEX_WRITEBACK_INVALIDATE_S: u8 = 0x03;
    pub const HIT_INVALIDATE_I: u8 = 0x10;
    pub const HIT_INVALIDATE_D: u8 = 0x11;
    pub const HIT_INVALIDATE_S: u8 = 0x13;
    pub const HIT_WRITEBACK_INVALIDATE_D: u8 = 0x15;
    pub const HIT_WRITEBACK_INVALIDATE_S: u8 = 0x17;
}

/// Status the HAL runs cache and TLB loops under: CU1 only, interrupts off.
pub const STATUS_QUIET: u32 = 0x2000_0000;
/// Status inside the KX window: CU1 and KX; IE, the interrupt mask, EXL and ERL clear.
pub const STATUS_KX_WINDOW: u32 = 0x2000_0080;

/// Device register access by physical address, in the CPU's byte order. The hardware backend of the
/// Origins saves Status, writes [`STATUS_KX_WINDOW`], does one load at `0x9200_0000_0000_0000 | pa`
/// and restores Status; other machines reach their devices their own way.
pub trait Io {
    /// Reads 1, 2, 4 or 8 bytes of device space at physical address `pa`.
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64;
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64);
    /// Completes earlier uncached stores.
    fn sync(&mut self);

    #[inline]
    fn read8(&mut self, pa: impl Into<u64>) -> u8 {
        self.io_read(pa.into(), 1) as u8
    }
    #[inline]
    fn read16(&mut self, pa: impl Into<u64>) -> u16 {
        self.io_read(pa.into(), 2) as u16
    }
    #[inline]
    fn read32(&mut self, pa: impl Into<u64>) -> u32 {
        self.io_read(pa.into(), 4) as u32
    }
    #[inline]
    fn read64(&mut self, pa: impl Into<u64>) -> u64 {
        self.io_read(pa.into(), 8)
    }
    #[inline]
    fn write8(&mut self, pa: impl Into<u64>, v: u8) {
        self.io_write(pa.into(), 1, v as u64)
    }
    #[inline]
    fn write16(&mut self, pa: impl Into<u64>, v: u16) {
        self.io_write(pa.into(), 2, v as u64)
    }
    #[inline]
    fn write32(&mut self, pa: impl Into<u64>, v: u32) {
        self.io_write(pa.into(), 4, v as u64)
    }
    #[inline]
    fn write64(&mut self, pa: impl Into<u64>, v: u64) {
        self.io_write(pa.into(), 8, v)
    }
}

/// What an Origin HAL asks of the CPU besides device registers.
pub trait Backend: Io {
    /// A plain cached 64-bit store to RAM through a mapped or KSEG0 address.
    fn ram_store64(&mut self, addr: u32, v: u64);
    /// A plain cached 32-bit load from RAM through a mapped or KSEG0 address.
    fn ram_load32(&mut self, addr: u32) -> u32;
    fn cache(&mut self, op: u8, addr: u32);
    /// Pads after an index operation (the NEC HAL's unexplained gap, see `cache::INDEX_OP_NOPS`).
    fn nops(&mut self, n: u32);

    fn status(&mut self) -> u32;
    fn set_status(&mut self, v: u32);
    fn prid(&mut self) -> u32;
    fn cause(&mut self) -> u32;
    fn wired(&mut self) -> u32;
    /// Writes Wired: entries below it are never chosen by `tlbwr`.
    fn set_wired(&mut self, v: u32);
    fn entry_hi(&mut self) -> u32;
    /// Writes one TLB entry (4 KiB pages, PageMask 0) with 64-bit EntryLo values: the I/O
    /// attribute sits in bits 63:62, out of reach of `KeFillFixedEntryTb`'s 32-bit PTE.
    fn tlb_write_indexed(&mut self, index: u32, hi: u32, lo0: u64, lo1: u64) {
        self.tlb_write_sized(index, hi, 0, lo0, lo1)
    }
    /// The same with a PageMask, for the R10000's larger pages.
    fn tlb_write_sized(&mut self, index: u32, hi: u32, mask: u32, lo0: u64, lo1: u64);
    fn count(&mut self) -> u32;
    fn set_count(&mut self, v: u32);
    fn set_compare(&mut self, v: u32);
}

/// Plain device-space accesses at natural lanes (Bridge LE change B1).
pub fn read8<B: Io>(b: &mut B, pa: u64) -> u8 {
    b.io_read(pa, 1) as u8
}
pub fn write8<B: Io>(b: &mut B, pa: u64, v: u8) {
    b.io_write(pa, 1, v as u64)
}
pub fn read32<B: Io>(b: &mut B, pa: u64) -> u32 {
    b.io_read(pa, 4) as u32
}
pub fn write32<B: Io>(b: &mut B, pa: u64, v: u32) {
    b.io_write(pa, 4, v as u64)
}
