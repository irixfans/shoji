//! Device register access, and for the Origins the CPU operations beside it. [`Io`] is a read or a
//! write of 1 to 8 bytes at a physical address, and is all a chip crate needs; any machine can implement
//! it. [`Backend`] adds the R10000's CACHE, coprocessor 0 and TLB operations, the hardware implementation
//! ([`Mmio`], MIPS only, feature `kx`: device space through the KX window) and the recording double
//! for host tests ([`rec::Recorder`], feature `rec`). No HAL issues a device load or store, a CACHE
//! operation or a coprocessor 0 access itself.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(any(test, feature = "rec"))]
extern crate std;

#[cfg(all(target_arch = "mips", feature = "kx"))]
mod asm;
#[cfg(all(target_arch = "mips", feature = "kx"))]
mod hw;
#[cfg(all(target_arch = "mips", feature = "kx"))]
pub use hw::Mmio;
mod lane;
pub use lane::Lane;
pub mod launch;
pub mod mapped;
#[cfg(any(test, feature = "rec"))]
pub mod rec;

/// Set in a physical address, it selects Hub special space (plain uncached memory space, `0x9000...`) in place of the
/// I/O window (`0x9200...`). Only the Bedrock's L1 UART lives there; the access must be 64 bits wide.
pub const SPECIAL_SPACE: u64 = 1 << 63;

/// Set in a physical address, it selects uncached node memory (`0x9600...`), where an Origin PROM keeps its directory and launch
/// blocks. The access must be 64 bits wide and is a read.
pub const UNCACHED_MEMORY: u64 = 1 << 62;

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

/// A block of device registers addressed by offset from its start: a window a port or a driver
/// opens onto a chip (the HPC3, REX3), so the chip code does not know where the block sits or
/// how it is reached. Accesses are 8 or 32 bits, as these chips take them.
pub trait Block {
    fn read8(&mut self, off: u32) -> u8;
    fn write8(&mut self, off: u32, v: u8);
    fn read32(&mut self, off: u32) -> u32;
    fn write32(&mut self, off: u32, v: u32);
    /// Order earlier stores before later ones (`sync`).
    fn sync(&mut self);
    fn stall_us(&mut self, us: u32);
}

/// What an Origin HAL asks of the CPU besides device registers: coprocessor 0 and CACHE are
/// [`mips_cpu`]'s, the rest is the R10000's.
pub trait Backend: Io + mips_cpu::Cp0 + mips_cpu::Cache + mips_cpu::Tlb64 {
    /// A plain cached 64-bit store to RAM through a mapped or KSEG0 address.
    fn ram_store64(&mut self, addr: u32, v: u64);
    /// A plain cached 32-bit load from RAM through a mapped or KSEG0 address.
    fn ram_load32(&mut self, addr: u32) -> u32;
    /// Pads after an index operation (the NEC HAL's unexplained gap, see `cache::INDEX_OP_NOPS`).
    fn nops(&mut self, n: u32);

    fn cause(&mut self) -> u32;
    /// Calls the Origin PROM's reset-vector table entry at `0xbfc0_0000 + slot` with six 64-bit arguments, in the KX window's Status,
    /// and gives its result.
    fn prom_call(&mut self, slot: u32, args: [u64; 6]) -> u64;
    /// Writes FrameMask (CP0 register 21), which only the R10000 family has.
    fn set_frame_mask(&mut self, v: u32);
    fn set_count(&mut self, v: u32);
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
