//! The hardware backend: device registers through KSEG1, CACHE and coprocessor 0 through asm.
use crate::hw::{BoardCache, Hw};
use mips_cpu::{cacheop::*, Cache, Cp0, RamStore32};
use crate::map::KSEG1;
use core::ptr::{read_volatile, write_volatile};

extern "C" {
    fn ip22hw_sync();
    fn ip22hw_mfc0_status() -> u32;
    fn ip22hw_mtc0_status(v: u32);
    fn ip22hw_mfc0_config() -> u32;
    fn ip22hw_mfc0_prid() -> u32;
    fn ip22hw_mfc0_wired() -> u32;
    fn ip22hw_mfc0_entryhi() -> u32;
    fn ip22hw_mfc0_count() -> u32;
    fn ip22hw_mtc0_compare(v: u32);
    fn ip22hw_mtc0_wired(v: u32);
    fn ip22hw_tlbwi(index: u32, hi: u32, lo0: u32, lo1: u32);
    fn ip22hw_cache_00(a: u32);
    fn ip22hw_cache_01(a: u32);
    fn ip22hw_cache_0d(a: u32);
    fn ip22hw_cache_10(a: u32);
    fn ip22hw_cache_11(a: u32);
    fn ip22hw_cache_15(a: u32);
    fn ip22hw_cache_03(a: u32);
    fn ip22hw_cache_13(a: u32);
    fn ip22hw_cache_17(a: u32);
    fn ip22hw_sc_wipe(first: u32, last: u32);
    fn ip22hw_sc_disable();
}

pub struct Mmio;

impl mmio::Io for Mmio {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let va = KSEG1 | pa as u32;
        unsafe {
            match bytes {
                1 => read_volatile(va as *const u8) as u64,
                2 => read_volatile(va as *const u16) as u64,
                4 => read_volatile(va as *const u32) as u64,
                _ => panic!("device access width"),
            }
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let va = KSEG1 | pa as u32;
        unsafe {
            match bytes {
                1 => write_volatile(va as *mut u8, v as u8),
                2 => write_volatile(va as *mut u16, v as u16),
                4 => write_volatile(va as *mut u32, v as u32),
                _ => panic!("device access width"),
            }
        }
    }
    fn sync(&mut self) {
        unsafe { ip22hw_sync() }
    }
}

impl Cache for Mmio {
    fn cache(&mut self, op: u8, va: u32) {
        unsafe {
            match op {
                INDEX_INVALIDATE_I => ip22hw_cache_00(va),
                INDEX_WRITEBACK_INVALIDATE_D => ip22hw_cache_01(va),
                CREATE_DIRTY_EXCLUSIVE_D => ip22hw_cache_0d(va),
                HIT_INVALIDATE_I => ip22hw_cache_10(va),
                HIT_INVALIDATE_D => ip22hw_cache_11(va),
                HIT_WRITEBACK_INVALIDATE_D => ip22hw_cache_15(va),
                INDEX_WRITEBACK_INVALIDATE_S => ip22hw_cache_03(va),
                HIT_INVALIDATE_S => ip22hw_cache_13(va),
                HIT_WRITEBACK_INVALIDATE_S => ip22hw_cache_17(va),
                _ => panic!("unsupported CACHE operation"),
            }
        }
    }
}

impl Cp0 for Mmio {
    fn status(&mut self) -> u32 {
        unsafe { ip22hw_mfc0_status() }
    }
    fn set_status(&mut self, v: u32) {
        unsafe { ip22hw_mtc0_status(v) }
    }
    fn prid(&mut self) -> u32 {
        unsafe { ip22hw_mfc0_prid() }
    }
    fn wired(&mut self) -> u32 {
        unsafe { ip22hw_mfc0_wired() }
    }
    fn set_wired(&mut self, v: u32) {
        unsafe { ip22hw_mtc0_wired(v) }
    }
    fn entry_hi(&mut self) -> u32 {
        unsafe { ip22hw_mfc0_entryhi() }
    }
    fn count(&mut self) -> u32 {
        unsafe { ip22hw_mfc0_count() }
    }
    fn set_compare(&mut self, v: u32) {
        unsafe { ip22hw_mtc0_compare(v) }
    }
}

impl RamStore32 for Mmio {
    fn ram_store32(&mut self, va: u32, v: u32) {
        unsafe { write_volatile(va as *mut u32, v) }
    }
}

impl Hw for Mmio {
    fn board_cache(&mut self, op: BoardCache) {
        unsafe {
            match op {
                BoardCache::Wipe { first, last } => ip22hw_sc_wipe(first, last),
                BoardCache::Disable => ip22hw_sc_disable(),
            }
        }
    }
    fn config(&mut self) -> u32 {
        unsafe { ip22hw_mfc0_config() }
    }
    fn ram_load32(&mut self, addr: u32) -> u32 {
        unsafe { read_volatile(addr as *const u32) }
    }
    fn tlb_write_indexed(&mut self, index: u32, hi: u32, lo0: u32, lo1: u32) {
        unsafe { ip22hw_tlbwi(index, hi, lo0, lo1) }
    }
}
