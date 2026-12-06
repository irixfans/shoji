//! The board's register window as a driver sees it once the OS has mapped it: a pointer to widget offset zero, uncached,
//! so volatile accesses stay in order. Address `pa` of an [`mmio::Io`] call is the offset into the window (use `Window::base = 0`).
use crate::Io;

/// One `ld` or `sd` on the MIPS target: the display FIFO port takes 64-bit stores only, and two word stores would reach it as two.
#[cfg(target_arch = "mips")]
unsafe fn ld(p: *mut u8) -> u64 {
    let (hi, lo): (u32, u32);
    core::arch::asm!(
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

#[cfg(target_arch = "mips")]
unsafe fn sd(p: *mut u8, v: u64) {
    let (hi, lo) = ((v >> 32) as u32, v as u32);
    core::arch::asm!(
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

#[cfg(not(target_arch = "mips"))]
unsafe fn ld(p: *mut u8) -> u64 {
    p.cast::<u64>().read_volatile()
}

#[cfg(not(target_arch = "mips"))]
unsafe fn sd(p: *mut u8, v: u64) {
    p.cast::<u64>().write_volatile(v)
}

pub struct Mapped(pub *mut u8);

impl Io for Mapped {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        // SAFETY: the caller maps the whole register window, and every offset a chip call makes lies inside it
        unsafe {
            let p = self.0.add(pa as usize);
            match bytes {
                1 => p.read_volatile() as u64,
                2 => p.cast::<u16>().read_volatile() as u64,
                4 => p.cast::<u32>().read_volatile() as u64,
                _ => ld(p),
            }
        }
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        // SAFETY: as in `io_read`
        unsafe {
            let p = self.0.add(pa as usize);
            match bytes {
                1 => p.write_volatile(v as u8),
                2 => p.cast::<u16>().write_volatile(v as u16),
                4 => p.cast::<u32>().write_volatile(v as u32),
                _ => sd(p, v),
            }
        }
    }

    fn sync(&mut self) {
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    }
}
