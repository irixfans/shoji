//! R5000 (and RM5200/RM5271) cache set-up, flush-all and probe. The routines are Rust around single `cache` and CP0
//! instructions, in SGI's order; the flush runs from the uncached alias.

use crate::cache_config_decode::{decode_config_cache_sizes, fill_nop, load_cache_stub_table};
use crate::cache_select::{Hw, Routine, SLOT_FLUSH_ALL, SLOT_PROBE, Word};

/// Config bit 17 set: no secondary cache; bits 21:20: its size, 512 KB << field (as SGI's code reads them).
const CONFIG_SC_ABSENT: u32 = 0x20000;
const CONFIG_SS_MASK: u32 = 0x300000;
/// The secondary line size, and the largest size field SGI's code accepts.
const SCACHE_LINE: u32 = 0x20;
const SS_MAX: u32 = 2;

pub fn init<H: Hw>(h: &mut H) {
    let config = h.read_config();
    decode_config_cache_sizes(h, config);
    h.set(Word::DHalf, h.get(Word::DSize) >> 1);
    h.set(Word::IHalf, h.get(Word::ISize) >> 1);
    let ss = (config & CONFIG_SS_MASK) >> 20;
    if config & CONFIG_SC_ABSENT == 0 && ss <= SS_MAX {
        let size = 0x80000 << ss;
        h.set(Word::SSize, size);
        h.set(Word::SSizeCopy, size);
        h.set(Word::SLine, SCACHE_LINE);
        h.set(Word::SMask, SCACHE_LINE - 1);
        h.set(Word::DmaMask, SCACHE_LINE - 1);
    }
    load_cache_stub_table(h, 20);
    fill_nop(h, 20, 10);
    h.slot(SLOT_FLUSH_ALL, Routine::R5000FlushAll);
    h.slot(SLOT_PROBE, Routine::R5000Probe);
    h.set(Word::Kind, 0);
}

#[cfg(target_arch = "mips")]
mod routines {
    use crate::cpu::*;
    use crate::r10k_tags::tag_hits;

    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_r5000")]
    #[inline(never)]
    pub unsafe extern "C" fn r5000_flush_all(_a: u32) {
        unsafe { call_uncached(r5000_flush_loops) }
    }

    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_r5000")]
    #[inline(never)]
    unsafe extern "C" fn r5000_flush_loops() {
        sweep_down::<0, false>(word(&ICACHE_SIZE), word(&ICACHE_LINE));
        let (dsize, dline) = (word(&DCACHE_SIZE), word(&DCACHE_LINE));
        // SGI's loads the secondary cache's size and line here too and never uses them.
        let _ = (word(&SCACHE_SIZE), word(&SCACHE_LINE));
        sweep_down::<1, false>(dsize, dline);
    }

    /// 1 when `a`'s line is in either way of the data cache, else 0.
    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".text.cache_r5000")]
    #[inline(never)]
    pub unsafe extern "C" fn r5000_probe(a: u32) -> u32 {
        let p = a & !word(&DCACHE_MASK);
        if tag_hits(a, dcache_tag::<0>(p), 6, 15) {
            return 1;
        }
        tag_hits(a, dcache_tag::<0>(p | word(&DCACHE_HALF)), 6, 15) as u32
    }
}
#[cfg(target_arch = "mips")]
pub use routines::*;
