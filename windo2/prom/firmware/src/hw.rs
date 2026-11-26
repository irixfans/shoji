//! Device, CP0, TLB and cache access. Doubleword accesses are assembly
//! because a 64-bit volatile is two word accesses under o32. Everything is
//! `inline(always)` so RAM-resident code never calls into flash.
//!
//! Words and doublewords on the bus are big-endian and a little-endian CPU reaches the same bytes
//! at the same addresses, so these accessors reverse each one: callers see a big-endian CPU's values.

use core::arch::asm;

pub use crate::be::Be;

#[inline(always)]
pub fn r8(a: u32) -> u8 {
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

#[inline(always)]
pub fn w8(a: u32, v: u8) {
    unsafe { core::ptr::write_volatile(a as *mut u8, v) }
}

#[inline(always)]
pub fn r32(a: u32) -> u32 {
    Be::be(unsafe { core::ptr::read_volatile(a as *const u32) })
}

#[inline(always)]
pub fn w32(a: u32, v: u32) {
    unsafe { core::ptr::write_volatile(a as *mut u32, Be::be(v)) }
}

#[inline(always)]
pub fn r64(a: u32) -> u64 {
    let (hi, lo): (u32, u32);
    unsafe {
        asm!(
            ".set push", ".set mips3", ".set noat",
            "ld {t}, 0({a})",
            "dsra32 {h}, {t}, 0",
            "sll {l}, {t}, 0",
            ".set pop",
            a = in(reg) a, t = out(reg) _, h = lateout(reg) hi, l = lateout(reg) lo,
            options(nostack, preserves_flags)
        );
    }
    Be::be((u64::from(hi) << 32) | u64::from(lo))
}

#[inline(always)]
pub fn w64(a: u32, v: u64) {
    let v = Be::be(v);
    unsafe {
        asm!(
            ".set push", ".set mips3", ".set noat",
            "dsll32 {t}, {h}, 0",
            "dsll32 {u}, {l}, 0",
            "dsrl32 {u}, {u}, 0",
            "or {t}, {t}, {u}",
            "sd {t}, 0({a})",
            ".set pop",
            a = in(reg) a, h = in(reg) (v >> 32) as u32, l = in(reg) v as u32,
            t = out(reg) _, u = out(reg) _,
            options(nostack, preserves_flags)
        );
    }
}

macro_rules! cp0_write {
    ($name:ident, $reg:literal) => {
        #[inline(always)]
        pub fn $name(v: u32) {
            unsafe {
                asm!(".set push", ".set noat", concat!("mtc0 {v}, $", $reg), "nop", "nop", ".set pop", v = in(reg) v, options(nostack, preserves_flags));
            }
        }
    };
}

macro_rules! cp0_read {
    ($name:ident, $reg:literal) => {
        #[inline(always)]
        pub fn $name() -> u32 {
            let v: u32;
            unsafe {
                asm!(".set push", ".set noat", concat!("mfc0 {v}, $", $reg), "nop", ".set pop", v = out(reg) v, options(nostack, preserves_flags));
            }
            v
        }
    };
}

cp0_write!(set_index, "0");
cp0_write!(set_entrylo0, "2");
cp0_write!(set_entrylo1, "3");
cp0_write!(set_pagemask, "5");
cp0_write!(set_entryhi, "10");
cp0_write!(set_status, "12");
cp0_write!(set_config, "16");
cp0_write!(set_errctl, "26");
cp0_write!(set_taglo, "28");
cp0_write!(set_taghi, "29");
cp0_write!(set_count, "9");
cp0_write!(set_compare, "11");
cp0_read!(count, "9");
cp0_read!(entrylo0, "2");
cp0_read!(entrylo1, "3");
cp0_read!(entryhi, "10");
cp0_read!(status, "12");
cp0_read!(prid, "15");
cp0_read!(config, "16");
cp0_read!(taglo, "28");

/// Read the TLB entry named by Index into EntryHi, EntryLo0 and EntryLo1.
#[inline(always)]
pub fn tlb_read() {
    unsafe { asm!("nop", "nop", "tlbr", "nop", "nop", options(nostack, preserves_flags)) }
}

/// Write EntryHi, EntryLo0 and EntryLo1 to the TLB entry named by Index.
#[inline(always)]
pub fn tlb_write_indexed() {
    unsafe { asm!("nop", "nop", "tlbwi", "nop", "nop", options(nostack, preserves_flags)) }
}

/// Cache operation `OP` at address `a`.
#[inline(always)]
pub fn cache<const OP: u32>(a: u32) {
    unsafe { asm!(".set push", ".set noat", "cache {op}, 0({a})", ".set pop", op = const OP, a = in(reg) a, options(nostack, preserves_flags)) }
}

/// The CPU family byte: PRId bits 15:8.
#[inline(always)]
pub fn cpu_family() -> u32 {
    (prid() >> 8) & 0xff
}

/// MACE's universal system timer as a doubleword.
#[inline(always)]
pub fn ust() -> u64 {
    r64(crate::regs::MACE_UST)
}

/// Wait for `n` ticks of the system timer: two reads to fix the start, then
/// reads until the target passes.
#[inline(always)]
pub fn wait_ust(n: u64) {
    let start = ust();
    let now = ust();
    let target = start.wrapping_add(n);
    if now < target {
        while ust() < target {}
    }
}

/// A `sync` instruction.
#[inline(always)]
pub fn sync() {
    unsafe { asm!(".set push", ".set mips2", "sync", ".set pop", options(nostack, preserves_flags)) }
}
