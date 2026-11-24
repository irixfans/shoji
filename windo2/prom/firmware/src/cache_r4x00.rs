//! R4000 and R4400 cache set-up, secondary-cache size probe, flush-all and probe. The routines are assembly,
//! in SGI's order of CP0 and `cache` requests; those that run from the uncached alias need no fixed address.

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
unsafe extern "C" {
    pub fn r4x00_scache_size() -> u32;
    pub fn r4x00_flush_all(a: u32);
    pub fn r4x00_probe(a: u32) -> u32;
}

#[cfg(target_arch = "mips")]
core::arch::global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3
    .section .text.cache_r4x00, "ax"

    .globl r4x00_scache_size
r4x00_scache_size:
            lui $t1,%hi(.Lr4x00_size_alias)
            addiu $t1,$t1,%lo(.Lr4x00_size_alias)
            lui $t2,0xa000
            or $t1,$t1,$t2
            jr $t1
            nop
.Lr4x00_size_alias:
            mtc0 $zero,$29
            lui $t1,0x8000
            cache 0x0,0($t1)
            nop
            cache 0x1,0($t1)
            srl $t2,$t1,12
            cache 0x3,0($t1)
            sll $t2,$t2,8
            mtc0 $t2,$28
            nop
            cache 0xb,0($t1)
            lui $at,0x8
.Lr4x00_size_loop:
            addu $t1,$t1,$at
            nop
            cache 0x1,0($t1)
            srl $t0,$t1,17
            cache 0x3,0($t1)
            sll $t0,$t0,13
            mtc0 $t0,$28
            nop
            nop
            cache 0xb,0($t1)
            nop
            nop
            lui $at,0x8000
            cache 0x7,0($at)
            nop
            nop
            mfc0 $t2,$28
            nop
            sltu $t2,$t2,$t0
            bnez $t2,.Lr4x00_size_loop
            lui $at,0x8
            lui $t2,0x8000
            xor $t1,$t1,$t2
            move $v0,$t1
            jr $ra
            nop

    .globl r4x00_flush_all
r4x00_flush_all:
            addiu $sp,$sp,-0xb0
            sd $t0,0x80($sp)
            sd $t1,0x78($sp)
            lui $t0,%hi(.Lr4x00_flush_alias)
            addiu $t0,$t0,%lo(.Lr4x00_flush_alias)
            lui $t1,0xa000
            or $t0,$t0,$t1
            sd $t2,0x70($sp)
            sd $t3,0x68($sp)
            jr $t0
            sd $t4,0x60($sp)
.Lr4x00_flush_alias:
            lui $t0,%hi(ICACHE_SIZE)
            lui $t1,%hi(ICACHE_LINE)
            lw $t0,%lo(ICACHE_SIZE)($t0)
            lw $t1,%lo(ICACHE_LINE)($t1)
.Lr4x00_flush_i:
            sub $t0,$t0,$t1
            bltz $t0,.Lr4x00_flush_d_start
            nop
            lui $t2,0x8000
            or $t2,$t2,$t0
            b .Lr4x00_flush_i
            cache 0x0,0($t2)
.Lr4x00_flush_d_start:
            lui $t0,%hi(DCACHE_SIZE)
            lui $t1,%hi(DCACHE_LINE)
            lui $t3,%hi(SCACHE_SIZE)
            lui $t4,%hi(SCACHE_LINE)
            lw $t0,%lo(DCACHE_SIZE)($t0)
            lw $t1,%lo(DCACHE_LINE)($t1)
            lw $t3,%lo(SCACHE_SIZE)($t3)
            lw $t4,%lo(SCACHE_LINE)($t4)
.Lr4x00_flush_d:
            sub $t0,$t0,$t1
            bltz $t0,.Lr4x00_flush_s_start
            nop
            lui $t2,0x8000
            or $t2,$t2,$t0
            b .Lr4x00_flush_d
            cache 0x1,0($t2)
.Lr4x00_flush_s_start:
            beqz $t3,.Lr4x00_flush_done
            move $t0,$t3
.Lr4x00_flush_s:
            sub $t0,$t0,$t4
            bltz $t0,.Lr4x00_flush_done
            nop
            lui $t2,0x8000
            or $t2,$t2,$t0
            b .Lr4x00_flush_s
            cache 0x3,0($t2)
.Lr4x00_flush_done:
            ld $t0,0x80($sp)
            ld $t1,0x78($sp)
            ld $t2,0x70($sp)
            ld $t3,0x68($sp)
            ld $t4,0x60($sp)
            jr $ra
            addiu $sp,$sp,0xb0

    .globl r4x00_probe
r4x00_probe:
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
            srl $t0,$t0,6
            andi $t2,$t0,0x3
            beqz $t2,.Lr4x00_probe_second
            nop
            sll $t2,$a0,3
            srl $t0,$t0,2
            srl $t2,$t2,15
            bne $t0,$t2,.Lr4x00_probe_second
            nop
            b .Lr4x00_probe_done
            addiu $v0,$zero,1
.Lr4x00_probe_second:
            lui $t0,%hi(SCACHE_SIZE)
            lw $t0,%lo(SCACHE_SIZE)($t0)
            beqz $t0,.Lr4x00_probe_miss
            nop
            cache 0x5,1($t1)
            nop
            nop
            mfc0 $t0,$28
            srl $t0,$t0,10
            andi $t2,$t0,0x3
            beqz $t2,.Lr4x00_probe_miss
            nop
            sll $t2,$a0,3
            srl $t0,$t0,2
            srl $t2,$t2,20
            bne $t0,$t2,.Lr4x00_probe_miss
            nop
            b .Lr4x00_probe_done
            addiu $v0,$zero,1
.Lr4x00_probe_miss:
            move $v0,$zero
.Lr4x00_probe_done:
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
