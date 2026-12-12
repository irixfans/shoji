//! The hardware backend.
use core::ptr::{read_volatile, write_volatile};
use mips_cpu::{cacheop::*, Cache, Cp0, RamStore32, Tlb64};

extern "C" {
    fn o2hw_ld64(addr: u32) -> u64;
    fn o2hw_sd64(addr: u32, lo: u32, hi: u32);
    fn o2hw_sync();
    fn o2hw_mfc0_status() -> u32;
    fn o2hw_mtc0_status(v: u32);
    fn o2hw_mfc0_prid() -> u32;
    fn o2hw_mfc0_config() -> u32;
    fn o2hw_mfc0_wired() -> u32;
    fn o2hw_mtc0_wired(v: u32);
    fn o2hw_mfc0_entryhi() -> u32;
    fn o2hw_mfc0_count() -> u32;
    fn o2hw_mtc0_compare(v: u32);
    fn o2hw_tlbwi(index: u32, hi: u32, lo0: u32, lo1: u32);
    fn o2hw_cache_00(a: u32);
    fn o2hw_cache_01(a: u32);
    fn o2hw_cache_0d(a: u32);
    fn o2hw_cache_10(a: u32);
    fn o2hw_cache_11(a: u32);
    fn o2hw_cache_15(a: u32);
    fn o2hw_cache_03(a: u32);
    fn o2hw_cache_13(a: u32);
    fn o2hw_cache_17(a: u32);
}

pub struct Mmio;

/// The KSEG1 address of a physical address below 512 MiB.
fn kseg1(pa: u64) -> u32 {
    0xa000_0000 | pa as u32
}

impl Mmio {
    /// CP0 Config: the secondary cache's presence, enable and size.
    pub fn config(&mut self) -> u32 {
        unsafe { o2hw_mfc0_config() }
    }
}

impl mmio::Io for Mmio {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let va = kseg1(pa);
        unsafe {
            match bytes {
                1 => read_volatile(va as *const u8) as u64,
                4 => read_volatile(va as *const u32) as u64,
                8 => o2hw_ld64(va),
                _ => panic!("device access width"),
            }
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let va = kseg1(pa);
        unsafe {
            match bytes {
                1 => write_volatile(va as *mut u8, v as u8),
                4 => write_volatile(va as *mut u32, v as u32),
                8 => o2hw_sd64(va, v as u32, (v >> 32) as u32),
                _ => panic!("device access width"),
            }
        }
    }
    fn sync(&mut self) {
        unsafe { o2hw_sync() }
    }
}

impl RamStore32 for Mmio {
    fn ram_store32(&mut self, addr: u32, v: u32) {
        unsafe { write_volatile(addr as *mut u32, v) }
    }
}

impl Cache for Mmio {
    fn cache(&mut self, op: u8, addr: u32) {
        unsafe {
            match op {
                INDEX_INVALIDATE_I => o2hw_cache_00(addr),
                INDEX_WRITEBACK_INVALIDATE_D => o2hw_cache_01(addr),
                CREATE_DIRTY_EXCLUSIVE_D => o2hw_cache_0d(addr),
                HIT_INVALIDATE_I => o2hw_cache_10(addr),
                HIT_INVALIDATE_D => o2hw_cache_11(addr),
                HIT_WRITEBACK_INVALIDATE_D => o2hw_cache_15(addr),
                INDEX_WRITEBACK_INVALIDATE_S => o2hw_cache_03(addr),
                HIT_INVALIDATE_S => o2hw_cache_13(addr),
                HIT_WRITEBACK_INVALIDATE_S => o2hw_cache_17(addr),
                _ => panic!("unsupported CACHE operation"),
            }
        }
    }
}

impl Cp0 for Mmio {
    fn status(&mut self) -> u32 {
        unsafe { o2hw_mfc0_status() }
    }
    fn set_status(&mut self, v: u32) {
        unsafe { o2hw_mtc0_status(v) }
    }
    fn prid(&mut self) -> u32 {
        unsafe { o2hw_mfc0_prid() }
    }
    fn wired(&mut self) -> u32 {
        unsafe { o2hw_mfc0_wired() }
    }
    fn set_wired(&mut self, v: u32) {
        unsafe { o2hw_mtc0_wired(v) }
    }
    fn entry_hi(&mut self) -> u32 {
        unsafe { o2hw_mfc0_entryhi() }
    }
    fn count(&mut self) -> u32 {
        unsafe { o2hw_mfc0_count() }
    }
    fn set_compare(&mut self, v: u32) {
        unsafe { o2hw_mtc0_compare(v) }
    }
}

/// The R5000 entry takes 32-bit EntryLo values and leaves PageMask as the kernel set it.
impl Tlb64 for Mmio {
    fn tlb_write_sized(&mut self, index: u32, hi: u32, mask: u32, lo0: u64, lo1: u64) {
        if mask != 0 || (lo0 | lo1) >> 32 != 0 {
            panic!("TLB entry the R5000 backend cannot write");
        }
        unsafe { o2hw_tlbwi(index, hi, lo0 as u32, lo1 as u32) }
    }
}
