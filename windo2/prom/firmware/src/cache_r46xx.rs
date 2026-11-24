//! R4600, R4700 and the other 0x20 to 0x22 implementations: the primary caches only, and the R5000's flush-all
//! and probe routines.

use crate::cache_config_decode::{decode_config_cache_sizes, fill_nop, load_cache_stub_table};
use crate::cache_select::{Hw, Routine, SLOT_FLUSH_ALL, SLOT_PROBE, Word};

pub fn init<H: Hw>(h: &mut H) {
    let config = h.read_config();
    decode_config_cache_sizes(h, config);
    h.set(Word::DHalf, h.get(Word::DSize) >> 1);
    h.set(Word::IHalf, h.get(Word::ISize) >> 1);
    load_cache_stub_table(h, 20);
    fill_nop(h, 20, 10);
    h.slot(SLOT_FLUSH_ALL, Routine::R5000FlushAll);
    h.slot(SLOT_PROBE, Routine::R5000Probe);
    h.set(Word::Kind, 0);
}
