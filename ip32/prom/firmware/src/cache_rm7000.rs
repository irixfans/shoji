//! RM7000 cache set-up: tag clear, a 256 KB cache recorded in the words beside the secondary cache's, and a
//! secondary cache sized from Config. The routines are Rust around single `cache` and CP0
//! instructions, in SGI's order; those that run from the uncached alias need no fixed address.

use crate::cache_config_decode::{decode_config_cache_sizes, fill_nop, load_cache_stub_table};
use crate::cache_select::{Hw, Routine, SLOT_FLUSH_ALL, SLOT_PROBE, Word};

/// Config bit 31 clear: SGI's code records a 256 KB cache of 32-byte lines (the RM7000's on-chip one, inferred).
const CONFIG_NO_ONCHIP: u32 = 1 << 31;
const ONCHIP_SIZE: u32 = 0x40000;
const ONCHIP_LINE: u32 = 0x20;
/// Config bit 17 set: no further cache; bits 21:20: its size, 512 KB << field (all four values are taken).
const CONFIG_SC_ABSENT: u32 = 0x20000;
const CONFIG_SS_MASK: u32 = 0x300000;
const SCACHE_LINE: u32 = 0x20;

pub fn init<H: Hw>(h: &mut H) {
    let config = h.read_config();
    decode_config_cache_sizes(h, config);
    h.set(Word::WayStride, h.get(Word::DSize) >> 2);
    let config = h.rm7000_reset_tags();
    if config & CONFIG_NO_ONCHIP == 0 {
        h.set(Word::TSize, ONCHIP_SIZE);
        h.set(Word::TLine, ONCHIP_LINE);
    }
    if config & CONFIG_SC_ABSENT == 0 {
        let size = 0x80000 << ((config & CONFIG_SS_MASK) >> 20);
        h.set(Word::SSize, size);
        h.set(Word::SSizeCopy, size);
        h.set(Word::SLine, SCACHE_LINE);
        h.set(Word::SMask, SCACHE_LINE - 1);
        h.set(Word::DmaMask, SCACHE_LINE - 1);
        h.set(Word::Kind, 0);
    }
    load_cache_stub_table(h, 20);
    fill_nop(h, 20, 10);
    h.slot(0, Routine::Rm7000IcacheIndexInv);
    h.slot(10, Routine::Rm7000DcacheIndexInv);
    h.slot(SLOT_FLUSH_ALL, Routine::Rm7000FlushAll);
    h.slot(SLOT_PROBE, Routine::Rm7000Probe);
}

#[cfg(target_arch = "mips")]
mod routines {
    use core::arch::asm;

    use crate::cpu::*;
    use crate::hw::sync;
    use crate::regs::KSEG0;

    fn config_read() -> u32 {
        let c: u32;
        unsafe { asm!("mfc0 {c}, $16", "nop", "nop", "nop", "nop", c = out(reg) c, options(nostack)) };
        c
    }

    fn config_write(v: u32) {
        unsafe { asm!("mtc0 {v}, $16", "nop", "nop", "nop", "nop", v = in(reg) v, options(nostack)) };
    }

    /// Clears the tags of the on-chip cache (Config bit 3 set around it) and returns Config with bit 12 clear.
    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_rm7000")]
    #[inline(never)]
    pub unsafe extern "C" fn rm7000_reset_tags() -> u32 {
        // The tail of SGI's routine runs cached, after the uncached part returns.
        let c = unsafe { call_uncached(rm7000_reset_uncached) } & !0x1000;
        config_write(c);
        config_read()
    }

    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_rm7000")]
    #[inline(never)]
    unsafe extern "C" fn rm7000_reset_uncached() -> u32 {
        unsafe { asm!("mtc0 $0, $29", "mtc0 $0, $28", "nop", "nop", "nop", "nop", options(nostack)) };
        config_write(config_read() | 0x8);
        let c = config_read();
        let mut p = KSEG0;
        while p != KSEG0 + 0x4_0000 {
            unsafe { asm!("cache 0xb, 0({p})", p = in(reg) p, options(nostack)) };
            p = p.wrapping_add(0x20);
        }
        config_write(c & !0x8);
        config_read()
    }

    /// Index operation `OP` on `a`'s line and the three lines a quarter and a half of the cache away.
    #[inline(always)]
    fn index_inv<const OP: u32>(mask: &crate::rt::Global<u32>, size: &crate::rt::Global<u32>, a: u32) {
        let m = word(mask);
        let size = word(size);
        let t0 = !m & a;
        let (half, quarter) = (size >> 1, size >> 2);
        unsafe {
            asm!("cache {op}, 0({p})", op = const OP, p = in(reg) t0, options(nostack));
            asm!("cache {op}, 0({p})", op = const OP, p = in(reg) t0 ^ quarter, options(nostack));
            let t5 = t0 ^ half;
            asm!("cache {op}, 0({p})", op = const OP, p = in(reg) t5, options(nostack));
            asm!("cache {op}, 0({p})", op = const OP, p = in(reg) t5 ^ quarter, options(nostack));
        }
    }

    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_rm7000")]
    #[inline(never)]
    pub unsafe extern "C" fn rm7000_icache_index_inv(a: u32) {
        index_inv::<0>(&ICACHE_MASK, &ICACHE_SIZE, a);
    }

    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_rm7000")]
    #[inline(never)]
    pub unsafe extern "C" fn rm7000_dcache_index_inv(a: u32) {
        index_inv::<1>(&DCACHE_MASK, &DCACHE_SIZE, a);
    }

    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_rm7000")]
    #[inline(never)]
    pub unsafe extern "C" fn rm7000_flush_all(_a: u32) {
        unsafe { call_uncached(rm7000_flush_loops) }
    }

    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_rm7000")]
    #[inline(never)]
    unsafe extern "C" fn rm7000_flush_loops() {
        sweep_down::<0, true>(word(&ICACHE_SIZE), word(&ICACHE_LINE));
        let dsize = word(&DCACHE_SIZE);
        sweep_down::<1, true>(dsize, word(&DCACHE_LINE));
    }

    /// Whether `a`'s line is in the way at `p`: state from TagLo, address bits from TagHi (read whatever the state).
    fn way_hits(a: u32, p: u32) -> bool {
        sync();
        let (lo, hi): (u32, u32);
        unsafe {
            asm!("cache 0x5, 0({p})", "nop", "nop", "mfc0 {lo}, $28", "nop", "nop", "mfc0 {hi}, $29",
                p = in(reg) p, lo = out(reg) lo, hi = out(reg) hi, options(nostack));
        }
        lo >> 6 & 3 != 0 && hi >> 8 == (a << 3) >> 15
    }

    /// 1 when `a`'s line is in any of the data cache's four ways, else 0.
    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_rm7000")]
    #[inline(never)]
    pub unsafe extern "C" fn rm7000_probe(a: u32) -> u32 {
        let size = word(&DCACHE_SIZE);
        let t1 = a & !word(&DCACHE_MASK);
        let (half, quarter) = (size >> 1, size >> 2);
        let way2 = t1 ^ half;
        (way_hits(a, t1) || way_hits(a, t1 ^ quarter) || way_hits(a, way2) || way_hits(a, way2 ^ quarter)) as u32
    }
}
#[cfg(target_arch = "mips")]
pub use routines::*;
