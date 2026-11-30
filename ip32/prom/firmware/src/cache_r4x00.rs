//! R4000 and R4400 cache set-up, secondary-cache size probe, flush-all and probe. The routines are Rust around
//! single `cache` and CP0 instructions, in SGI's order; those that run from the uncached alias need no fixed address.

use crate::cache_config_decode::{decode_config_cache_sizes, load_cache_stub_table};
use crate::cache_select::{Hw, Routine, SLOT_FLUSH_ALL, SLOT_PROBE, Word};

/// Config bit 17 set: no secondary cache; bits 23:22: its line size field.
const CONFIG_SC_ABSENT: u32 = 0x20000;

pub fn init<H: Hw>(h: &mut H) {
    let config = h.read_config();
    decode_config_cache_sizes(h, config);
    probe_secondary_cache(h, config);
    load_cache_stub_table(h, 30);
    h.slot(SLOT_FLUSH_ALL, Routine::R4x00FlushAll);
    h.slot(SLOT_PROBE, Routine::R4x00Probe);
    h.set(Word::Kind, 1);
}

/// Line size from Config, size from the tag probe; nothing is touched when Config says no secondary cache.
/// SGI's code stores `4 << field` as the line size, which looks like words where the other sizes are bytes; kept.
fn probe_secondary_cache<H: Hw>(h: &mut H, config: u32) {
    if config & CONFIG_SC_ABSENT != 0 {
        return;
    }
    let line = 4 << ((config >> 22) & 3);
    h.set(Word::SLine, line);
    h.set(Word::SMask, line - 1);
    h.set(Word::DmaMask, line - 1);
    let size = h.r4x00_scache_size();
    h.set(Word::SSize, size);
}

#[cfg(target_arch = "mips")]
mod routines {
    use core::arch::asm;

    use crate::cpu::*;
    use crate::r10k_tags::tag_hits;
    use crate::regs::KSEG0;

    /// The secondary cache's size, found by storing a tag at each 512 KiB step above 0x80000000 until the
    /// first line no longer reads back what was stored.
    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_r4x00")]
    #[inline(never)]
    pub unsafe extern "C" fn r4x00_scache_size() -> u32 {
        unsafe { call_uncached(r4x00_size_probe) }
    }

    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_r4x00")]
    #[inline(never)]
    unsafe extern "C" fn r4x00_size_probe() -> u32 {
        let mut p = 0x8000_0000u32;
        unsafe {
            asm!("mtc0 $0, $29", "cache 0x0, 0({p})", "nop", "cache 0x1, 0({p})", "cache 0x3, 0({p})", p = in(reg) p, options(nostack));
            asm!("mtc0 {t}, $28", "nop", "cache 0xb, 0({p})", t = in(reg) (p >> 12) << 8, p = in(reg) p, options(nostack));
        }
        loop {
            p = p.wrapping_add(0x80000);
            let want = (p >> 17) << 13;
            let got: u32;
            unsafe {
                asm!("nop", "cache 0x1, 0({p})", "cache 0x3, 0({p})", "mtc0 {t}, $28", "nop", "nop", "cache 0xb, 0({p})", "nop", "nop",
                    "cache 0x7, 0({base})", "nop", "nop", "mfc0 {g}, $28", "nop",
                    p = in(reg) p, t = in(reg) want, base = in(reg) 0x8000_0000u32, g = out(reg) got, options(nostack));
            }
            if got >= want {
                break;
            }
        }
        p ^ KSEG0
    }

    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_r4x00")]
    #[inline(never)]
    pub unsafe extern "C" fn r4x00_flush_all(_a: u32) {
        unsafe { call_uncached(r4x00_flush_loops) }
    }

    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_r4x00")]
    #[inline(never)]
    unsafe extern "C" fn r4x00_flush_loops() {
        sweep_down::<0, false>(word(&ICACHE_SIZE), word(&ICACHE_LINE));
        let (dsize, dline) = (word(&DCACHE_SIZE), word(&DCACHE_LINE));
        let (ssize, sline) = (word(&SCACHE_SIZE), word(&SCACHE_LINE));
        sweep_down::<1, false>(dsize, dline);
        if ssize != 0 {
            sweep_down::<3, false>(ssize, sline);
        }
    }

    /// 1 when `a`'s line is in the data cache's first way, or, with a secondary cache, in its second; else 0.
    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_r4x00")]
    #[inline(never)]
    pub unsafe extern "C" fn r4x00_probe(a: u32) -> u32 {
        let p = a & !word(&DCACHE_MASK);
        if tag_hits(a, dcache_tag::<0>(p), 6, 15) {
            return 1;
        }
        (word(&SCACHE_SIZE) != 0 && tag_hits(a, dcache_tag::<1>(p), 10, 20)) as u32
    }
}
#[cfg(target_arch = "mips")]
pub use routines::*;
