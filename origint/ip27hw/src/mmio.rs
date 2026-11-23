//! The hardware backend.
use crate::Backend;

extern "C" {
    fn ip27hw_io_rd8(lo: u32, hi: u32) -> u64;
    fn ip27hw_io_rd16(lo: u32, hi: u32) -> u64;
    fn ip27hw_io_rd32(lo: u32, hi: u32) -> u64;
    fn ip27hw_io_rd64(lo: u32, hi: u32) -> u64;
    fn ip27hw_io_wr8(lo: u32, hi: u32, v: u32);
    fn ip27hw_io_wr16(lo: u32, hi: u32, v: u32);
    fn ip27hw_io_wr32(lo: u32, hi: u32, v: u32);
    fn ip27hw_io_wr64(lo: u32, hi: u32, vlo: u32, vhi: u32);
    fn ip27hw_ram_sd(addr: u32, lo: u32, hi: u32);
    fn ip27hw_ram_lw(addr: u32) -> u32;
    fn ip27hw_sync();
    fn ip27hw_nops(n: u32);
    fn ip27hw_mfc0_status() -> u32;
    fn ip27hw_mtc0_status(v: u32);
    fn ip27hw_mfc0_prid() -> u32;
    fn ip27hw_mfc0_cause() -> u32;
    fn ip27hw_mfc0_wired() -> u32;
    fn ip27hw_mtc0_wired(v: u32);
    fn ip27hw_mfc0_entryhi() -> u32;
    fn ip27hw_mfc0_count() -> u32;
    fn ip27hw_mtc0_count(v: u32);
    fn ip27hw_mtc0_compare(v: u32);
    fn ip27hw_tlbwi(index: u32, hi: u32, lo: *const u64);
    fn ip27hw_cache_00(a: u32);
    fn ip27hw_cache_01(a: u32);
    fn ip27hw_cache_03(a: u32);
    fn ip27hw_cache_10(a: u32);
    fn ip27hw_cache_11(a: u32);
    fn ip27hw_cache_13(a: u32);
    fn ip27hw_cache_15(a: u32);
    fn ip27hw_cache_17(a: u32);
}

pub struct Mmio;

impl Backend for Mmio {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let (lo, hi) = (pa as u32, (pa >> 32) as u32);
        unsafe {
            match bytes {
                1 => ip27hw_io_rd8(lo, hi),
                2 => ip27hw_io_rd16(lo, hi),
                4 => ip27hw_io_rd32(lo, hi),
                8 => ip27hw_io_rd64(lo, hi),
                _ => panic!("device access width"),
            }
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let (lo, hi) = (pa as u32, (pa >> 32) as u32);
        unsafe {
            match bytes {
                1 => ip27hw_io_wr8(lo, hi, v as u32),
                2 => ip27hw_io_wr16(lo, hi, v as u32),
                4 => ip27hw_io_wr32(lo, hi, v as u32),
                8 => ip27hw_io_wr64(lo, hi, v as u32, (v >> 32) as u32),
                _ => panic!("device access width"),
            }
        }
    }
    fn sync(&mut self) {
        unsafe { ip27hw_sync() }
    }
    fn ram_store64(&mut self, addr: u32, v: u64) {
        unsafe { ip27hw_ram_sd(addr, v as u32, (v >> 32) as u32) }
    }
    fn ram_load32(&mut self, addr: u32) -> u32 {
        unsafe { ip27hw_ram_lw(addr) }
    }
    fn cache(&mut self, op: u8, addr: u32) {
        use crate::backend::cacheop::*;
        unsafe {
            match op {
                INDEX_INVALIDATE_I => ip27hw_cache_00(addr),
                INDEX_WRITEBACK_INVALIDATE_D => ip27hw_cache_01(addr),
                INDEX_WRITEBACK_INVALIDATE_S => ip27hw_cache_03(addr),
                HIT_INVALIDATE_I => ip27hw_cache_10(addr),
                HIT_INVALIDATE_D => ip27hw_cache_11(addr),
                HIT_INVALIDATE_S => ip27hw_cache_13(addr),
                HIT_WRITEBACK_INVALIDATE_D => ip27hw_cache_15(addr),
                HIT_WRITEBACK_INVALIDATE_S => ip27hw_cache_17(addr),
                _ => panic!("unsupported CACHE operation"),
            }
        }
    }
    fn nops(&mut self, n: u32) {
        unsafe { ip27hw_nops(n) }
    }
    fn status(&mut self) -> u32 {
        unsafe { ip27hw_mfc0_status() }
    }
    fn set_status(&mut self, v: u32) {
        unsafe { ip27hw_mtc0_status(v) }
    }
    fn prid(&mut self) -> u32 {
        unsafe { ip27hw_mfc0_prid() }
    }
    fn cause(&mut self) -> u32 {
        unsafe { ip27hw_mfc0_cause() }
    }
    fn wired(&mut self) -> u32 {
        unsafe { ip27hw_mfc0_wired() }
    }
    fn set_wired(&mut self, v: u32) {
        unsafe { ip27hw_mtc0_wired(v) }
    }
    fn entry_hi(&mut self) -> u32 {
        unsafe { ip27hw_mfc0_entryhi() }
    }
    fn tlb_write_indexed(&mut self, index: u32, hi: u32, lo0: u64, lo1: u64) {
        let lo = [lo0, lo1];
        unsafe { ip27hw_tlbwi(index, hi, lo.as_ptr()) }
    }
    fn count(&mut self) -> u32 {
        unsafe { ip27hw_mfc0_count() }
    }
    fn set_count(&mut self, v: u32) {
        unsafe { ip27hw_mtc0_count(v) }
    }
    fn set_compare(&mut self, v: u32) {
        unsafe { ip27hw_mtc0_compare(v) }
    }
}
