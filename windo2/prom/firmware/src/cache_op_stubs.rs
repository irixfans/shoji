//! The default cache-operation table entries: one `cache` instruction each, on the address masked to the line
//! of the instruction, data or secondary cache. The R10000's own routines replace some.

unsafe extern "C" {
    pub fn cache_op_nop(a: u32);
    pub fn cache_op_index_invalidate_i(a: u32);
    pub fn cache_op_index_load_tag_i(a: u32);
    pub fn cache_op_index_store_tag_i(a: u32);
    pub fn cache_op_hit_invalidate_i(a: u32);
    pub fn cache_op_fill_i(a: u32);
    pub fn cache_op_fill_i_second(a: u32);
    pub fn cache_op_index_wb_inval_d(a: u32);
    pub fn cache_op_index_load_tag_d(a: u32);
    pub fn cache_op_index_store_tag_d(a: u32);
    pub fn cache_op_create_dirty_exclusive_d(a: u32);
    pub fn cache_op_hit_invalidate_d(a: u32);
    pub fn cache_op_hit_wb_inval_d(a: u32);
    pub fn cache_op_hit_wb_inval_d_second(a: u32);
    pub fn cache_op_index_wb_inval_s(a: u32);
    pub fn cache_op_index_load_tag_s(a: u32);
    pub fn cache_op_index_store_tag_s(a: u32);
    pub fn cache_op_create_dirty_exclusive_s(a: u32);
    pub fn cache_op_hit_invalidate_s(a: u32);
    pub fn cache_op_hit_wb_inval_s(a: u32);
    pub fn cache_op_hit_wb_inval_s_second(a: u32);
    pub fn cache_op_hit_set_virtual_sd(a: u32);
}

core::arch::global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3
    .section .text.cache_op_stubs, "ax"

    .macro CACHE_STUB name, mask, op
    .globl \name
\name:
            addiu $sp,$sp,-0xb0
            sd $t0,0x80($sp)
            lui $t0,%hi(\mask)
            lw $t0,%lo(\mask)($t0)
            nor $t0,$t0,$zero
            and $t0,$t0,$a0
            cache \op,0($t0)
            ld $t0,0x80($sp)
            jr $ra
            addiu $sp,$sp,0xb0
    .endm

    .globl cache_op_nop
cache_op_nop:
            jr $ra
            add $zero,$zero,$zero

    CACHE_STUB cache_op_index_invalidate_i, ICACHE_MASK, 0x00
    CACHE_STUB cache_op_index_load_tag_i, ICACHE_MASK, 0x04
    CACHE_STUB cache_op_index_store_tag_i, ICACHE_MASK, 0x08
    CACHE_STUB cache_op_hit_invalidate_i, ICACHE_MASK, 0x10
    CACHE_STUB cache_op_fill_i, ICACHE_MASK, 0x14
    CACHE_STUB cache_op_fill_i_second, ICACHE_MASK, 0x14
    CACHE_STUB cache_op_index_wb_inval_d, DCACHE_MASK, 0x01
    CACHE_STUB cache_op_index_load_tag_d, DCACHE_MASK, 0x05
    CACHE_STUB cache_op_index_store_tag_d, DCACHE_MASK, 0x09
    CACHE_STUB cache_op_create_dirty_exclusive_d, DCACHE_MASK, 0x0d
    CACHE_STUB cache_op_hit_invalidate_d, DCACHE_MASK, 0x11
    CACHE_STUB cache_op_hit_wb_inval_d, DCACHE_MASK, 0x15
    CACHE_STUB cache_op_hit_wb_inval_d_second, DCACHE_MASK, 0x15
    CACHE_STUB cache_op_index_wb_inval_s, SCACHE_MASK, 0x03
    CACHE_STUB cache_op_index_load_tag_s, SCACHE_MASK, 0x07
    CACHE_STUB cache_op_index_store_tag_s, SCACHE_MASK, 0x0b
    CACHE_STUB cache_op_create_dirty_exclusive_s, SCACHE_MASK, 0x0f
    CACHE_STUB cache_op_hit_invalidate_s, SCACHE_MASK, 0x13
    CACHE_STUB cache_op_hit_wb_inval_s, SCACHE_MASK, 0x17
    CACHE_STUB cache_op_hit_wb_inval_s_second, SCACHE_MASK, 0x17
    CACHE_STUB cache_op_hit_set_virtual_sd, SCACHE_MASK, 0x1f
    "#
);
