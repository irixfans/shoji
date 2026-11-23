//! The raw operations the HAL needs from the CPU and the bus. Device registers are reached by
//! physical address; the hardware backend uses KSEG1. There is no 64-bit access and no byte
//! swap: word registers keep their value and 8-bit registers are byte accesses at word
//! offset +0 (design section 3).

/// CACHE operation codes (R4000/R4400/R4600/R5000 primary caches).
pub mod cacheop {
    pub const INDEX_INVALIDATE_I: u8 = 0x00;
    pub const INDEX_WRITEBACK_INVALIDATE_D: u8 = 0x01;
    pub const CREATE_DIRTY_EXCLUSIVE_D: u8 = 0x0d;
    pub const HIT_INVALIDATE_I: u8 = 0x10;
    pub const HIT_INVALIDATE_D: u8 = 0x11;
    pub const HIT_WRITEBACK_INVALIDATE_D: u8 = 0x15;
    /// Secondary data cache, which on an R4000SC or R4400SC is the combined instruction and
    /// data cache (R4000 manual, CACHE): index by physical address, hit by address.
    pub const INDEX_WRITEBACK_INVALIDATE_SD: u8 = 0x03;
    pub const HIT_INVALIDATE_SD: u8 = 0x13;
    pub const HIT_WRITEBACK_INVALIDATE_SD: u8 = 0x17;
}

/// What the HAL asks of the board-level secondary cache on R4600, R4700 and R5000 modules, which
/// is not controlled by CACHE operations (software expectation: Linux `sc-ip22.c`). The HAL wipes
/// and disables it and never enables it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardCache {
    /// Writes every line from `first` to `last` (cache indexes, 32-byte steps), emptying it.
    Wipe { first: u32, last: u32 },
    Disable,
}

/// Status the HAL runs cache and TLB loops under: CU1 only, interrupts off.
pub const STATUS_QUIET: u32 = 0x2000_0000;

pub trait Hw {
    /// 8-bit device register: `lbu` at word offset +0.
    fn read8(&mut self, phys: u32) -> u8;
    fn write8(&mut self, phys: u32, v: u8);
    /// Word register: `lw`/`sw`, value as is.
    fn read32(&mut self, phys: u32) -> u32;
    fn write32(&mut self, phys: u32, v: u32);
    /// Completes earlier uncached stores.
    fn sync(&mut self);
    /// A plain cached store to RAM, not a device register.
    fn ram_store32(&mut self, va: u32, v: u32);
    fn cache(&mut self, op: u8, va: u32);
    fn board_cache(&mut self, op: BoardCache);

    fn status(&mut self) -> u32;
    fn set_status(&mut self, v: u32);
    fn config(&mut self) -> u32;
    fn prid(&mut self) -> u32;
    fn wired(&mut self) -> u32;
    /// Writes Wired: entries below it are never chosen by `tlbwr`.
    fn set_wired(&mut self, v: u32);
    fn entry_hi(&mut self) -> u32;
    /// Writes one TLB entry (4 KiB pages, PageMask 0).
    fn tlb_write_indexed(&mut self, index: u32, hi: u32, lo0: u32, lo1: u32);
    fn count(&mut self) -> u32;
    /// Writing Compare also clears a pending IP7.
    fn set_compare(&mut self, v: u32);
}
