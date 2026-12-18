//! The O2's registers and tile memory as a Windows NT driver reaches them: through addresses a video miniport mapped
//! uncached. The doubleword accesses the engine's tables and vertex pairs need are single `ld` and `sd` instructions, as
//! the MACE drivers issue them.
use core::arch::asm;

use mmio::Io;

use crate::gdi::TileMem;

/// A mapped block of device registers: physical address `pa_base` is at kernel address `va`.
pub struct Window {
    pub va: *mut u8,
    pub pa_base: u64,
}

impl Io for Window {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let p = unsafe { self.va.add((pa - self.pa_base) as usize) };
        unsafe {
            match bytes {
                1 => p.read_volatile() as u64,
                2 => p.cast::<u16>().read_volatile() as u64,
                4 => p.cast::<u32>().read_volatile() as u64,
                _ => ld(p),
            }
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let p = unsafe { self.va.add((pa - self.pa_base) as usize) };
        unsafe { store(p, bytes as usize, v) }
    }
    fn sync(&mut self) {
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    }
}

/// The tile pool the miniport mapped uncached.
pub struct Pool(pub *mut u8);

impl TileMem for Pool {
    fn store(&mut self, off: usize, bytes: usize, v: u64) {
        unsafe { store(self.0.add(off), bytes, v) }
    }
    fn load(&mut self, off: usize, bytes: usize) -> u64 {
        let p = unsafe { self.0.add(off) };
        unsafe {
            match bytes {
                1 => p.read_volatile() as u64,
                2 => p.cast::<u16>().read_volatile() as u64,
                4 => p.cast::<u32>().read_volatile() as u64,
                _ => ld(p),
            }
        }
    }
}

unsafe fn store(p: *mut u8, bytes: usize, v: u64) {
    match bytes {
        1 => p.write_volatile(v as u8),
        2 => p.cast::<u16>().write_volatile(v as u16),
        4 => p.cast::<u32>().write_volatile(v as u32),
        _ => sd(p, v),
    }
}

unsafe fn ld(p: *mut u8) -> u64 {
    let (hi, lo): (u32, u32);
    asm!(
        ".set push", ".set noat", ".set mips3",
        "ld {t}, 0({a})",
        "dsra32 {hi}, {t}, 0",
        "sll {lo}, {t}, 0",
        ".set pop",
        a = in(reg) p, t = out(reg) _, hi = out(reg) hi, lo = out(reg) lo,
        options(nostack),
    );
    (u64::from(hi) << 32) | u64::from(lo)
}

unsafe fn sd(p: *mut u8, v: u64) {
    let (hi, lo) = ((v >> 32) as u32, v as u32);
    asm!(
        ".set push", ".set noat", ".set mips3",
        "dsll32 {t}, {hi}, 0",
        "dsll32 {u}, {lo}, 0",
        "dsrl32 {u}, {u}, 0",
        "or {t}, {t}, {u}",
        "sd {t}, 0({a})",
        ".set pop",
        a = in(reg) p, hi = in(reg) hi, lo = in(reg) lo, t = out(reg) _, u = out(reg) _,
        options(nostack),
    );
}
