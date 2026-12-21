//! The hardware backend.
use crate::{Backend, Io};
use mips_cpu::{Cache, Cp0, Tlb64};

extern "C" {
    fn mmio_io_rd8(lo: u32, hi: u32) -> u64;
    fn mmio_io_rd16(lo: u32, hi: u32) -> u64;
    fn mmio_io_rd32(lo: u32, hi: u32) -> u64;
    fn mmio_io_rd64(lo: u32, hi: u32) -> u64;
    fn mmio_io_wr8(lo: u32, hi: u32, v: u32);
    fn mmio_io_wr16(lo: u32, hi: u32, v: u32);
    fn mmio_io_wr32(lo: u32, hi: u32, v: u32);
    fn mmio_io_wr64(lo: u32, hi: u32, vlo: u32, vhi: u32);
    fn mmio_sp_rd64(lo: u32, hi: u32) -> u64;
    fn mmio_sp_wr64(lo: u32, hi: u32, vlo: u32, vhi: u32);
    fn mmio_mem_rd64(lo: u32, hi: u32) -> u64;
    fn mmio_prom_call(args: *const u64, slot: u32) -> u64;
    fn mmio_ram_sd(addr: u32, lo: u32, hi: u32);
    fn mmio_ram_lw(addr: u32) -> u32;
    fn mmio_sync();
    fn mmio_nops(n: u32);
    fn mmio_mfc0_status() -> u32;
    fn mmio_mtc0_status(v: u32);
    fn mmio_mfc0_prid() -> u32;
    fn mmio_mfc0_cause() -> u32;
    fn mmio_mfc0_wired() -> u32;
    fn mmio_mtc0_wired(v: u32);
    fn mmio_mtc0_framemask(v: u32);
    fn mmio_mfc0_entryhi() -> u32;
    fn mmio_mfc0_count() -> u32;
    fn mmio_mtc0_count(v: u32);
    fn mmio_mtc0_compare(v: u32);
    fn mmio_tlbwi(index: u32, hi: u32, lo: *const u64, mask: u32);
    fn mmio_cache_00(a: u32);
    fn mmio_cache_01(a: u32);
    fn mmio_cache_03(a: u32);
    fn mmio_cache_10(a: u32);
    fn mmio_cache_11(a: u32);
    fn mmio_cache_13(a: u32);
    fn mmio_cache_15(a: u32);
    fn mmio_cache_17(a: u32);
}

pub struct Mmio;

impl Io for Mmio {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let (lo, hi) = (pa as u32, (pa >> 32) as u32);
        if pa & crate::SPECIAL_SPACE != 0 {
            assert!(bytes == 8, "Hub special space takes 64-bit accesses");
            return unsafe { mmio_sp_rd64(lo, hi & 0x7fff_ffff) };
        }
        if pa & crate::UNCACHED_MEMORY != 0 {
            assert!(bytes == 8, "uncached node memory takes 64-bit reads");
            return unsafe { mmio_mem_rd64(lo, hi & 0x3fff_ffff) };
        }
        unsafe {
            match bytes {
                1 => mmio_io_rd8(lo, hi),
                2 => mmio_io_rd16(lo, hi),
                4 => mmio_io_rd32(lo, hi),
                8 => mmio_io_rd64(lo, hi),
                _ => panic!("device access width"),
            }
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let (lo, hi) = (pa as u32, (pa >> 32) as u32);
        if pa & crate::SPECIAL_SPACE != 0 {
            assert!(bytes == 8, "Hub special space takes 64-bit accesses");
            return unsafe { mmio_sp_wr64(lo, hi & 0x7fff_ffff, v as u32, (v >> 32) as u32) };
        }
        unsafe {
            match bytes {
                1 => mmio_io_wr8(lo, hi, v as u32),
                2 => mmio_io_wr16(lo, hi, v as u32),
                4 => mmio_io_wr32(lo, hi, v as u32),
                8 => mmio_io_wr64(lo, hi, v as u32, (v >> 32) as u32),
                _ => panic!("device access width"),
            }
        }
    }
    fn sync(&mut self) {
        unsafe { mmio_sync() }
    }
}

impl Backend for Mmio {
    fn ram_store64(&mut self, addr: u32, v: u64) {
        unsafe { mmio_ram_sd(addr, v as u32, (v >> 32) as u32) }
    }
    fn ram_load32(&mut self, addr: u32) -> u32 {
        unsafe { mmio_ram_lw(addr) }
    }
    fn nops(&mut self, n: u32) {
        unsafe { mmio_nops(n) }
    }
    fn cause(&mut self) -> u32 {
        unsafe { mmio_mfc0_cause() }
    }
    fn prom_call(&mut self, slot: u32, args: [u64; 6]) -> u64 {
        unsafe { mmio_prom_call(args.as_ptr(), slot) }
    }
    fn set_count(&mut self, v: u32) {
        unsafe { mmio_mtc0_count(v) }
    }
    fn set_frame_mask(&mut self, v: u32) {
        unsafe { mmio_mtc0_framemask(v) }
    }
}

impl Cache for Mmio {
    fn cache(&mut self, op: u8, addr: u32) {
        use mips_cpu::cacheop::*;
        unsafe {
            match op {
                INDEX_INVALIDATE_I => mmio_cache_00(addr),
                INDEX_WRITEBACK_INVALIDATE_D => mmio_cache_01(addr),
                INDEX_WRITEBACK_INVALIDATE_S => mmio_cache_03(addr),
                HIT_INVALIDATE_I => mmio_cache_10(addr),
                HIT_INVALIDATE_D => mmio_cache_11(addr),
                HIT_INVALIDATE_S => mmio_cache_13(addr),
                HIT_WRITEBACK_INVALIDATE_D => mmio_cache_15(addr),
                HIT_WRITEBACK_INVALIDATE_S => mmio_cache_17(addr),
                _ => panic!("unsupported CACHE operation"),
            }
        }
    }
}

impl Cp0 for Mmio {
    fn status(&mut self) -> u32 {
        unsafe { mmio_mfc0_status() }
    }
    fn set_status(&mut self, v: u32) {
        unsafe { mmio_mtc0_status(v) }
    }
    fn prid(&mut self) -> u32 {
        unsafe { mmio_mfc0_prid() }
    }
    fn wired(&mut self) -> u32 {
        unsafe { mmio_mfc0_wired() }
    }
    fn set_wired(&mut self, v: u32) {
        unsafe { mmio_mtc0_wired(v) }
    }
    fn entry_hi(&mut self) -> u32 {
        unsafe { mmio_mfc0_entryhi() }
    }
    fn count(&mut self) -> u32 {
        unsafe { mmio_mfc0_count() }
    }
    fn set_compare(&mut self, v: u32) {
        unsafe { mmio_mtc0_compare(v) }
    }
}

impl Tlb64 for Mmio {
    fn tlb_write_sized(&mut self, index: u32, hi: u32, mask: u32, lo0: u64, lo1: u64) {
        let lo = [lo0, lo1];
        unsafe { mmio_tlbwi(index, hi, lo.as_ptr(), mask) }
    }
}
