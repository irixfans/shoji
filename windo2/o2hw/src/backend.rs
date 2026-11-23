//! The raw operations the HAL needs from the CPU and the bus.

/// CACHE operation codes used on the R5000 primary caches (NEC VR5000 manual, CACHE table).
pub mod cacheop {
    pub const INDEX_INVALIDATE_I: u8 = 0x00;
    pub const INDEX_WRITEBACK_INVALIDATE_D: u8 = 0x01;
    pub const CREATE_DIRTY_EXCLUSIVE_D: u8 = 0x0d;
    pub const HIT_INVALIDATE_I: u8 = 0x10;
    pub const HIT_INVALIDATE_D: u8 = 0x11;
    pub const HIT_WRITEBACK_INVALIDATE_D: u8 = 0x15;
}

/// Status value the HAL runs cache and TLB loops under: CU1 only, interrupts off.
pub const STATUS_QUIET: u32 = 0x2000_0000;

pub trait Backend {
    /// Device register loads, in the CPU's own byte order. `addr` is a KSEG1 address.
    fn load8(&mut self, addr: u32) -> u8;
    fn load32(&mut self, addr: u32) -> u32;
    fn load64(&mut self, addr: u32) -> u64;
    fn store8(&mut self, addr: u32, v: u8);
    fn store32(&mut self, addr: u32, v: u32);
    fn store64(&mut self, addr: u32, v: u64);
    /// Completes earlier uncached stores.
    fn sync(&mut self);

    /// A plain cached store to RAM, not a device register: no byte-order rule applies.
    fn ram_store32(&mut self, addr: u32, v: u32);
    fn cache(&mut self, op: u8, addr: u32);

    fn status(&mut self) -> u32;
    fn set_status(&mut self, v: u32);
    fn wired(&mut self) -> u32;
    fn entry_hi(&mut self) -> u32;
    /// Writes one TLB entry (4 KiB pages, PageMask 0).
    fn tlb_write_indexed(&mut self, index: u32, hi: u32, lo0: u32, lo1: u32);
    fn count(&mut self) -> u32;
    fn set_compare(&mut self, v: u32);
}
