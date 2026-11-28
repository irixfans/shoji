//! R5000 (and RM5200/RM5271) cache set-up, flush-all and probe. The routines are assembly, in SGI's order of
//! CP0 and `cache` requests; the flush runs from the uncached alias but needs no fixed address.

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
unsafe extern "C" {
    pub fn r5000_flush_all(a: u32);
    pub fn r5000_probe(a: u32) -> u32;
}

#[cfg(target_arch = "mips")]
core::arch::global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3
    .section .text.cache_r5000, "ax"

    .globl r5000_flush_all
r5000_flush_all:
            addi $sp,$sp,-0xb0
            sd $t0,0x80($sp)
            sd $t1,0x78($sp)
            lui $t0,%hi(.Lr5000_flush_alias)
            addiu $t0,$t0,%lo(.Lr5000_flush_alias)
            lui $t1,0xa000
            or $t0,$t0,$t1
            sd $t2,0x70($sp)
            sd $t3,0x68($sp)
            jr $t0
            sd $t4,0x60($sp)
.Lr5000_flush_alias:
            lui $t0,%hi(ICACHE_SIZE)
            lui $t1,%hi(ICACHE_LINE)
            lw $t0,%lo(ICACHE_SIZE)($t0)
            lw $t1,%lo(ICACHE_LINE)($t1)
.Lr5000_flush_i:
            sub $t0,$t0,$t1
            bltz $t0,.Lr5000_flush_d_start
            nop
            lui $t2,0x8000
            or $t2,$t2,$t0
            b .Lr5000_flush_i
            cache 0x0,0($t2)
.Lr5000_flush_d_start:
            lui $t0,%hi(DCACHE_SIZE)
            lui $t1,%hi(DCACHE_LINE)
            lui $t3,%hi(SCACHE_SIZE)
            lui $t4,%hi(SCACHE_LINE)
            lw $t0,%lo(DCACHE_SIZE)($t0)
            lw $t1,%lo(DCACHE_LINE)($t1)
            lw $t3,%lo(SCACHE_SIZE)($t3)
            lw $t4,%lo(SCACHE_LINE)($t4)
.Lr5000_flush_d:
            sub $t0,$t0,$t1
            bltz $t0,.Lr5000_flush_done
            nop
            lui $t2,0x8000
            or $t2,$t2,$t0
            b .Lr5000_flush_d
            cache 0x1,0($t2)
.Lr5000_flush_done:
            ld $t0,0x80($sp)
            ld $t1,0x78($sp)
            ld $t2,0x70($sp)
            ld $t3,0x68($sp)
            ld $t4,0x60($sp)
            jr $ra
            addiu $sp,$sp,0xb0

    .globl r5000_probe
r5000_probe:
            addiu $sp,$sp,-0xb0
            sd $t0,0x78($sp)
            lui $t0,%hi(DCACHE_MASK)
            lw $t0,%lo(DCACHE_MASK)($t0)
            sd $t1,0x70($sp)
            sd $at,0x88($sp)
            nor $t0,$t0,$zero
            sd $ra,0x80($sp)
            sd $t2,0x68($sp)
            sd $a0,0x60($sp)
            and $t1,$a0,$t0
            cache 0x5,0($t1)
            nop
            nop
            mfc0 $t0,$28
            nop
            nop
            srl $t0,$t0,6
            andi $t2,$t0,0x3
            beqz $t2,.Lr5000_probe_second
            nop
            sll $t2,$a0,3
            srl $t0,$t0,2
            srl $t2,$t2,15
            bne $t0,$t2,.Lr5000_probe_second
            nop
            b .Lr5000_probe_done
            addiu $v0,$zero,1
.Lr5000_probe_second:
            lui $t0,%hi(DCACHE_HALF)
            lw $t0,%lo(DCACHE_HALF)($t0)
            or $t1,$t1,$t0
            cache 0x5,0($t1)
            nop
            nop
            mfc0 $t0,$28
            nop
            nop
            srl $t0,$t0,6
            andi $t2,$t0,0x3
            beqz $t2,.Lr5000_probe_miss
            nop
            sll $t2,$a0,3
            srl $t0,$t0,2
            srl $t2,$t2,15
            bne $t0,$t2,.Lr5000_probe_miss
            nop
            b .Lr5000_probe_done
            addiu $v0,$zero,1
.Lr5000_probe_miss:
            move $v0,$zero
.Lr5000_probe_done:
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
