//! RM7000 cache set-up: tag clear, a 256 KB cache recorded in the words beside the secondary cache's, and a
//! secondary cache sized from Config. The routines are assembly, in SGI's order of CP0 and `cache` requests;
//! those that run from the uncached alias need no fixed address.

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
unsafe extern "C" {
    pub fn rm7000_reset_tags() -> u32;
    pub fn rm7000_flush_all(a: u32);
    pub fn rm7000_probe(a: u32) -> u32;
    pub fn rm7000_icache_index_inv(a: u32);
    pub fn rm7000_dcache_index_inv(a: u32);
}

#[cfg(target_arch = "mips")]
core::arch::global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3
    .section .text.cache_rm7000, "ax"

    .globl rm7000_reset_tags
rm7000_reset_tags:
            lui $t0,%hi(.Lrm7000_reset_alias)
            addiu $t0,$t0,%lo(.Lrm7000_reset_alias)
            lui $t1,0xa000
            or $t0,$t0,$t1
            jr $t0
            nop
.Lrm7000_reset_alias:
            mtc0 $zero,$29
            mtc0 $zero,$28
            nop
            nop
            nop
            nop
            mfc0 $t3,$16
            nop
            nop
            nop
            nop
            ori $t3,$t3,0x8
            mtc0 $t3,$16
            nop
            nop
            nop
            nop
            mfc0 $t3,$16
            nop
            nop
            nop
            nop
            lui $t0,0x8000
            lui $at,0x4
            addu $t1,$t0,$at
.Lrm7000_reset_loop:
            addiu $t0,$t0,0x20
            bne $t0,$t1,.Lrm7000_reset_loop
            cache 0xb,-0x20($t0)
            addiu $at,$zero,-0x9
            and $t3,$t3,$at
            mtc0 $t3,$16
            nop
            nop
            nop
            nop
            mfc0 $t3,$16
            nop
            nop
            nop
            nop
            lui $t0,%hi(.Lrm7000_reset_tail)
            addiu $t0,$t0,%lo(.Lrm7000_reset_tail)
            jr $t0
            nop
.Lrm7000_reset_tail:
            addiu $at,$zero,-0x1001
            and $t3,$t3,$at
            mtc0 $t3,$16
            nop
            nop
            nop
            nop
            mfc0 $v0,$16
            nop
            nop
            nop
            nop
            jr $ra
            nop

    .globl rm7000_icache_index_inv
rm7000_icache_index_inv:
            addiu $sp,$sp,-0xb0
            sd $t0,0x80($sp)
            sd $t7,0x70($sp)
            lui $t0,%hi(ICACHE_MASK)
            lui $t7,%hi(ICACHE_SIZE)
            lw $t0,%lo(ICACHE_MASK)($t0)
            lw $t7,%lo(ICACHE_SIZE)($t7)
            sd $t6,0x78($sp)
            nor $t0,$t0,$zero
            srl $t6,$t7,1
            and $t0,$t0,$a0
            srl $t7,$t7,2
            cache 0x0,0($t0)
            xor $t5,$t0,$t7
            cache 0x0,0($t5)
            xor $t5,$t0,$t6
            cache 0x0,0($t5)
            xor $t5,$t5,$t7
            cache 0x0,0($t5)
            ld $t0,0x80($sp)
            ld $t6,0x78($sp)
            ld $t7,0x70($sp)
            jr $ra
            addiu $sp,$sp,0xb0

    .globl rm7000_dcache_index_inv
rm7000_dcache_index_inv:
            addiu $sp,$sp,-0xb0
            sd $t0,0x80($sp)
            sd $t7,0x70($sp)
            lui $t0,%hi(DCACHE_MASK)
            lui $t7,%hi(DCACHE_SIZE)
            lw $t0,%lo(DCACHE_MASK)($t0)
            lw $t7,%lo(DCACHE_SIZE)($t7)
            sd $t6,0x78($sp)
            nor $t0,$t0,$zero
            srl $t6,$t7,1
            and $t0,$t0,$a0
            srl $t7,$t7,2
            cache 0x1,0($t0)
            xor $t5,$t0,$t7
            cache 0x1,0($t5)
            xor $t5,$t0,$t6
            cache 0x1,0($t5)
            xor $t5,$t5,$t7
            cache 0x1,0($t5)
            ld $t0,0x80($sp)
            ld $t6,0x78($sp)
            ld $t7,0x70($sp)
            jr $ra
            addiu $sp,$sp,0xb0

    .globl rm7000_flush_all
rm7000_flush_all:
            addi $sp,$sp,-0xb0
            sd $t0,0x80($sp)
            sd $t1,0x78($sp)
            lui $t0,%hi(.Lrm7000_flush_alias)
            addiu $t0,$t0,%lo(.Lrm7000_flush_alias)
            lui $t1,0xa000
            or $t0,$t0,$t1
            sd $t2,0x70($sp)
            sd $t3,0x68($sp)
            jr $t0
            sd $t4,0x60($sp)
.Lrm7000_flush_alias:
            lui $t0,%hi(ICACHE_SIZE)
            lui $t1,%hi(ICACHE_LINE)
            lw $t0,%lo(ICACHE_SIZE)($t0)
            lw $t1,%lo(ICACHE_LINE)($t1)
.Lrm7000_flush_i:
            sub $t0,$t0,$t1
            bltz $t0,.Lrm7000_flush_d_start
            nop
            lui $t2,0x8000
            or $t2,$t2,$t0
            sync
            cache 0x0,0($t2)
            b .Lrm7000_flush_i
            nop
.Lrm7000_flush_d_start:
            lui $t0,%hi(DCACHE_SIZE)
            lw $t0,%lo(DCACHE_SIZE)($t0)
            lui $t1,%hi(DCACHE_LINE)
            lw $t1,%lo(DCACHE_LINE)($t1)
.Lrm7000_flush_d:
            sub $t0,$t0,$t1
            bltz $t0,.Lrm7000_flush_done
            lui $t2,0x8000
            or $t2,$t2,$t0
            sync
            cache 0x1,0($t2)
            b .Lrm7000_flush_d
            nop
.Lrm7000_flush_done:
            ld $t0,0x80($sp)
            ld $t1,0x78($sp)
            ld $t2,0x70($sp)
            ld $t3,0x68($sp)
            ld $t4,0x60($sp)
            jr $ra
            addiu $sp,$sp,0xb0

    .globl rm7000_probe
rm7000_probe:
            addiu $sp,$sp,-0xb0
            sd $t0,0x78($sp)
            lui $t7,%hi(DCACHE_SIZE)
            lui $t0,%hi(DCACHE_MASK)
            lw $t7,%lo(DCACHE_SIZE)($t7)
            lw $t0,%lo(DCACHE_MASK)($t0)
            sd $t1,0x70($sp)
            srl $t6,$t7,1
            nor $t0,$t0,$zero
            sd $at,0x88($sp)
            sd $ra,0x80($sp)
            sd $t2,0x68($sp)
            sd $a0,0x60($sp)
            and $t1,$a0,$t0
            srl $t7,$t7,2
            sync
            cache 0x5,0($t1)
            nop
            nop
            mfc0 $t0,$28
            nop
            nop
            srl $t0,$t0,6
            andi $t2,$t0,0x3
            beqz $t2,.Lrm7000_probe_way1
            mfc0 $t0,$29
            nop
            nop
            sll $t2,$a0,3
            srl $t0,$t0,8
            srl $t2,$t2,15
            bne $t0,$t2,.Lrm7000_probe_way1
            nop
            b .Lrm7000_probe_done
            addiu $v0,$zero,1
.Lrm7000_probe_way1:
            xor $t5,$t1,$t7
            sync
            cache 0x5,0($t5)
            nop
            nop
            mfc0 $t0,$28
            nop
            nop
            srl $t0,$t0,6
            andi $t2,$t0,0x3
            beqz $t2,.Lrm7000_probe_way2
            mfc0 $t0,$29
            nop
            nop
            sll $t2,$a0,3
            srl $t0,$t0,8
            srl $t2,$t2,15
            bne $t0,$t2,.Lrm7000_probe_way2
            nop
            b .Lrm7000_probe_done
            addiu $v0,$zero,1
.Lrm7000_probe_way2:
            xor $t5,$t1,$t6
            sync
            cache 0x5,0($t5)
            nop
            nop
            mfc0 $t0,$28
            nop
            nop
            srl $t0,$t0,6
            andi $t2,$t0,0x3
            beqz $t2,.Lrm7000_probe_way3
            mfc0 $t0,$29
            nop
            nop
            sll $t2,$a0,3
            srl $t0,$t0,8
            srl $t2,$t2,15
            bne $t0,$t2,.Lrm7000_probe_way3
            nop
            b .Lrm7000_probe_done
            addiu $v0,$zero,1
.Lrm7000_probe_way3:
            xor $t5,$t5,$t7
            sync
            cache 0x5,0($t5)
            nop
            nop
            mfc0 $t0,$28
            nop
            nop
            srl $t0,$t0,6
            andi $t2,$t0,0x3
            beqz $t2,.Lrm7000_probe_miss
            mfc0 $t0,$29
            nop
            nop
            sll $t2,$a0,3
            srl $t0,$t0,8
            srl $t2,$t2,15
            bne $t0,$t2,.Lrm7000_probe_miss
            nop
            b .Lrm7000_probe_done
            addiu $v0,$zero,1
.Lrm7000_probe_miss:
            move $v0,$zero
.Lrm7000_probe_done:
            ld $ra,0x80($sp)
            ld $at,0x88($sp)
            ld $t0,0x78($sp)
            ld $t1,0x70($sp)
            ld $t2,0x68($sp)
            ld $a0,0x60($sp)
            jr $ra
            addiu $sp,$sp,0xb0
    "#
);
