//! The hardware backend.
use crate::Backend;
use core::ptr::{read_volatile, write_volatile};

extern "C" {
    fn o2hw_ld64(addr: u32) -> u64;
    fn o2hw_sd64(addr: u32, lo: u32, hi: u32);
    fn o2hw_sync();
    fn o2hw_mfc0_status() -> u32;
    fn o2hw_mtc0_status(v: u32);
    fn o2hw_mfc0_wired() -> u32;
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
}

pub struct Mmio;

impl Backend for Mmio {
    fn load8(&mut self, addr: u32) -> u8 {
        unsafe { read_volatile(addr as *const u8) }
    }
    fn load32(&mut self, addr: u32) -> u32 {
        unsafe { read_volatile(addr as *const u32) }
    }
    fn load64(&mut self, addr: u32) -> u64 {
        unsafe { o2hw_ld64(addr) }
    }
    fn store8(&mut self, addr: u32, v: u8) {
        unsafe { write_volatile(addr as *mut u8, v) }
    }
    fn store32(&mut self, addr: u32, v: u32) {
        unsafe { write_volatile(addr as *mut u32, v) }
    }
    fn store64(&mut self, addr: u32, v: u64) {
        unsafe { o2hw_sd64(addr, v as u32, (v >> 32) as u32) }
    }
    fn sync(&mut self) {
        unsafe { o2hw_sync() }
    }
    fn ram_store32(&mut self, addr: u32, v: u32) {
        unsafe { write_volatile(addr as *mut u32, v) }
    }
    fn cache(&mut self, op: u8, addr: u32) {
        use crate::backend::cacheop::*;
        unsafe {
            match op {
                INDEX_INVALIDATE_I => o2hw_cache_00(addr),
                INDEX_WRITEBACK_INVALIDATE_D => o2hw_cache_01(addr),
                CREATE_DIRTY_EXCLUSIVE_D => o2hw_cache_0d(addr),
                HIT_INVALIDATE_I => o2hw_cache_10(addr),
                HIT_INVALIDATE_D => o2hw_cache_11(addr),
                HIT_WRITEBACK_INVALIDATE_D => o2hw_cache_15(addr),
                _ => panic!("unsupported CACHE operation"),
            }
        }
    }
    fn status(&mut self) -> u32 {
        unsafe { o2hw_mfc0_status() }
    }
    fn set_status(&mut self, v: u32) {
        unsafe { o2hw_mtc0_status(v) }
    }
    fn wired(&mut self) -> u32 {
        unsafe { o2hw_mfc0_wired() }
    }
    fn entry_hi(&mut self) -> u32 {
        unsafe { o2hw_mfc0_entryhi() }
    }
    fn tlb_write_indexed(&mut self, index: u32, hi: u32, lo0: u32, lo1: u32) {
        unsafe { o2hw_tlbwi(index, hi, lo0, lo1) }
    }
    fn count(&mut self) -> u32 {
        unsafe { o2hw_mfc0_count() }
    }
    fn set_compare(&mut self, v: u32) {
        unsafe { o2hw_mtc0_compare(v) }
    }
}
