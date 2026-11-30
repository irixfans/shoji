//! The default cache-operation table entries: one `cache` instruction each, on the address masked to the line
//! of the instruction, data or secondary cache. The R10000's own routines replace some.

use core::arch::asm;

use crate::cpu::{DCACHE_MASK, ICACHE_MASK, SCACHE_MASK, word};

// The `second` entries are SGI's copies of other entries; the marker keeps the compiler from folding them.
macro_rules! stub {
    ($name:ident, $mask:ident, $op:literal $(, $copy:literal)?) => {
        #[unsafe(no_mangle)]
        #[unsafe(link_section = ".text.cache_op_stubs")]
        #[inline(never)]
        pub unsafe extern "C" fn $name(a: u32) {
            let p = a & !word(&$mask);
            unsafe { asm!(concat!("cache ", $op, ", 0({p})" $(, " # ", $copy)?), p = in(reg) p, options(nostack)) }
        }
    };
}

#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.cache_op_stubs")]
#[inline(never)]
pub unsafe extern "C" fn cache_op_nop(_a: u32) {}

stub!(cache_op_index_invalidate_i, ICACHE_MASK, "0x00");
stub!(cache_op_index_load_tag_i, ICACHE_MASK, "0x04");
stub!(cache_op_index_store_tag_i, ICACHE_MASK, "0x08");
stub!(cache_op_hit_invalidate_i, ICACHE_MASK, "0x10");
stub!(cache_op_fill_i, ICACHE_MASK, "0x14");
stub!(cache_op_fill_i_second, ICACHE_MASK, "0x14", "copy");
stub!(cache_op_index_wb_inval_d, DCACHE_MASK, "0x01");
stub!(cache_op_index_load_tag_d, DCACHE_MASK, "0x05");
stub!(cache_op_index_store_tag_d, DCACHE_MASK, "0x09");
stub!(cache_op_create_dirty_exclusive_d, DCACHE_MASK, "0x0d");
stub!(cache_op_hit_invalidate_d, DCACHE_MASK, "0x11");
stub!(cache_op_hit_wb_inval_d, DCACHE_MASK, "0x15");
stub!(cache_op_hit_wb_inval_d_second, DCACHE_MASK, "0x15", "copy");
stub!(cache_op_index_wb_inval_s, SCACHE_MASK, "0x03");
stub!(cache_op_index_load_tag_s, SCACHE_MASK, "0x07");
stub!(cache_op_index_store_tag_s, SCACHE_MASK, "0x0b");
stub!(cache_op_create_dirty_exclusive_s, SCACHE_MASK, "0x0f");
stub!(cache_op_hit_invalidate_s, SCACHE_MASK, "0x13");
stub!(cache_op_hit_wb_inval_s, SCACHE_MASK, "0x17");
stub!(cache_op_hit_wb_inval_s_second, SCACHE_MASK, "0x17", "copy");
stub!(cache_op_hit_set_virtual_sd, SCACHE_MASK, "0x1f");
