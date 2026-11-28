//! What the family initialisers share: primary cache sizes and lines from a Config word, and the copy of the
//! default routines into the table.

use crate::cache_select::{DEFAULT_SLOTS, Hw, Routine, Word};

/// Config bit 5 and bit 4: the instruction and data cache lines are 32 bytes when set, else 16.
const CONFIG_IB: u32 = 0x20;
const CONFIG_DB: u32 = 0x10;

/// Primary cache sizes (`0x1000 << field`; instruction field in Config bits 11:9, data in 8:6), line sizes and
/// masks. The data cache's mask is also the DMA alignment mask until a secondary cache replaces it.
pub fn decode_config_cache_sizes<H: Hw>(h: &mut H, config: u32) {
    h.set(Word::ISize, 0x1000 << ((config & 0xe00) >> 9));
    let iline = if config & CONFIG_IB != 0 { 0x20 } else { 0x10 };
    h.set(Word::ILine, iline);
    h.set(Word::IMask, iline - 1);
    h.set(Word::DSize, 0x1000 << ((config & 0x1c0) >> 6));
    let dline = if config & CONFIG_DB != 0 { 0x20 } else { 0x10 };
    h.set(Word::DLine, dline);
    h.set(Word::DMask, dline - 1);
    h.set(Word::DmaMask, dline - 1);
}

/// Copy the first `n` slots of SGI's table of default routines (one-instruction cache stubs) into the table.
pub fn load_cache_stub_table<H: Hw>(h: &mut H, n: usize) {
    for (i, r) in DEFAULT_SLOTS.iter().take(n).enumerate() {
        h.slot(i, *r);
    }
}

/// Point `count` slots from `first` at the no-operation stub.
pub fn fill_nop<H: Hw>(h: &mut H, first: usize, count: usize) {
    for i in first..first + count {
        h.slot(i, Routine::Nop);
    }
}
