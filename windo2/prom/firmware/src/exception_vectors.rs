//! The exception vectors' handlers: the four entries the vector stubs jump to, the code that saves the
//! interrupted context into the CPU's record and register frame, calls the handler the cause selects and
//! restores the context. All of it is assembly because it runs with no usable stack and every register live.
//!
//! The record and frame layouts are the ones `trap_vectors` sets up and `exception_report` prints.

use core::arch::global_asm;

use crate::exception_report::decode_exception_cause;
use crate::trap_vectors::EXCEPTION_RECORD;
use crate::traps::exception_save;

global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3
    .set hardfloat

    # Words of the CPU's record: what the entry saved, then the frame and stack the handler works on.
    .equ R_EPC, 0x04
    .equ R_AT, 0x08
    .equ R_V0, 0x0c
    .equ R_BADV, 0x10
    .equ R_CAUSE, 0x14
    .equ R_SP, 0x18
    .equ R_STATUS, 0x1c
    .equ R_KIND, 0x20
    .equ R_ACTIVE, 0x24
    .equ R_ACTIVE_WAS, 0x28
    .equ R_RA, 0x3c
    .equ R_STACK, 0x44
    .equ R_FRAME, 0x48
    .equ R_CACHEERR, 0x50
    .equ R_ERROREPC, 0x54

    .globl exception_general, exception_utlb, exception_xtlb_miss, exception_cache_error, exception_context_restore
    .text

    # Entry for the general vector. A BREAK 1 at the exception address goes to the debug hook the system
    # parameter block names, when it names one.
    exception_general:
        move    $1, $31
        la      $26, {rec}
        sw      $1, R_RA($26)
        la      $27, {save}
        lw      $1, 0($27)
        sw      $1, R_AT($26)
        sw      $2, R_V0($26)
        mfc0    $2, $13
        nop
        andi    $27, $2, 0x7c
        li      $1, 0x24
        bne     $27, $1, 2f
        nop
        dmfc0   $27, $14
        lui     $1, 0x8000
        and     $2, $2, $1
        beqz    $2, 1f
        nop
        addiu   $27, $27, 4
    1:  lw      $27, 0($27)
        li      $2, 0x1000d
        bne     $2, $27, 2f
        lui     $1, 0x8000
        ori     $1, $1, 0x1010
        lw      $1, 0($1)
        beqz    $1, 2f
        nop
        lw      $1, 4($1)
        beqz    $1, 2f
        nop
        jr      $1
        lw      $2, R_V0($26)
    2:  la      $27, 5f
        jr      $27
        li      $2, 1

    # Entry for the extended-address TLB vector.
    exception_xtlb_miss:
        move    $1, $31
        la      $26, {rec}
        la      $27, {save}
        sw      $1, R_RA($26)
        lw      $1, 0($27)
        sw      $2, R_V0($26)
        li      $2, 4
        j       5f
        sw      $1, R_AT($26)

    # Entry for the cache-error vector, which runs uncached.
    exception_cache_error:
        move    $1, $31
        la      $26, {rec}
        la      $27, {save}
        sw      $1, R_RA($26)
        lw      $1, 0($27)
        sw      $2, R_V0($26)
        li      $2, 5
        j       5f
        sw      $1, R_AT($26)

    # Entry for the user TLB-miss vector.
    exception_utlb:
        move    $1, $31
        la      $26, {rec}
        la      $27, {save}
        sw      $1, R_RA($26)
        lw      $1, 0($27)
        sw      $2, R_V0($26)
        li      $2, 2
        sw      $1, R_AT($26)

    # The shared part: $2 is the kind of exception. Save what the CPU left in CP0, switch to the exception
    # stack, save the whole context into the frame unless one exception is already being handled, then call
    # the handler and restore.
    5:  sw      $2, R_KIND($26)
        dmfc0   $2, $14
        nop
        sw      $2, R_EPC($26)
        mfc0    $2, $12
        nop
        sw      $2, R_STATUS($26)
        dmfc0   $2, $8
        nop
        sw      $2, R_BADV($26)
        mfc0    $2, $13
        nop
        sw      $2, R_CAUSE($26)
        lw      $2, R_KIND($26)
        li      $1, 5
        sw      $29, R_SP($26)
        bne     $2, $1, 6f
        nop
        mfc0    $2, $12
        nop
        nop
        lui     $1, 1
        or      $2, $2, $1
        mtc0    $2, $12
        nop
        nop
    6:  mfc0    $2, $27
        nop
        sw      $2, R_CACHEERR($26)
        dmfc0   $2, $30
        nop
        lw      $29, R_STACK($26)
        sw      $2, R_ERROREPC($26)
        bnez    $29, 7f
        nop
        la      $29, {default_stack}
        lw      $29, 0($29)
    7:  lw      $2, R_ACTIVE($26)
        srl     $29, $29, 4
        li      $1, 1
        sll     $29, $29, 4
        beq     $2, $1, 12f
        sw      $2, R_ACTIVE_WAS($26)
        lw      $27, R_FRAME($26)
        li      $2, 1
        sw      $2, R_ACTIVE($26)
        bnez    $27, 8f
        nop
        la      $27, {rec}
        addiu   $27, $27, 0x200
    8:  lw      $2, R_EPC($26)
        sw      $2, 0x100($27)
        lw      $2, R_ERROREPC($26)
        sw      $2, 0x168($27)
        lw      $2, R_CACHEERR($26)
        sw      $2, 0x15c($27)
        lw      $2, R_STATUS($26)
        sw      $2, 0x10c($27)
        lw      $2, R_AT($26)
        sw      $2, 0x04($27)
        lw      $2, R_V0($26)
        sw      $2, 0x08($27)
        lw      $2, R_KIND($26)
        sw      $2, 0x12c($27)
        lw      $2, R_BADV($26)
        sw      $2, 0x11c($27)
        lw      $2, R_CAUSE($26)
        sw      $2, 0x110($27)
        lw      $2, R_SP($26)
        sw      $25, 0x64($27)
        move    $25, $26
        lui     $26, 0xbad0
        ori     $26, $26, 0x0bad
        sw      $26, 0x68($27)
        sw      $2, 0x74($27)
        lui     $26, 0xbad1
        mflo    $2
        ori     $26, $26, 0x1bad
        sw      $2, 0x108($27)
        sw      $26, 0x6c($27)
        mfhi    $2
        move    $26, $25
        sw      $0, 0($27)
        sw      $3, 0xc($27)
        sw      $4, 0x10($27)
        sw      $5, 0x14($27)
        sw      $6, 0x18($27)
        sw      $7, 0x1c($27)
        sw      $8, 0x20($27)
        sw      $9, 0x24($27)
        sw      $10, 0x28($27)
        sw      $11, 0x2c($27)
        sw      $12, 0x30($27)
        sw      $13, 0x34($27)
        sw      $14, 0x38($27)
        sw      $15, 0x3c($27)
        sw      $16, 0x40($27)
        sw      $17, 0x44($27)
        sw      $18, 0x48($27)
        sw      $19, 0x4c($27)
        sw      $20, 0x50($27)
        sw      $21, 0x54($27)
        sw      $22, 0x58($27)
        sw      $23, 0x5c($27)
        sw      $24, 0x60($27)
        lw      $25, 0x64($27)
        sw      $30, 0x78($27)
        sw      $28, 0x70($27)
        sw      $31, 0x7c($27)
        sw      $2, 0x104($27)
        mfc0    $2, $0
        nop
        sw      $2, 0x120($27)
        mfc0    $2, $1
        nop
        sw      $2, 0x124($27)
        dmfc0   $2, $4
        nop
        sw      $2, 0x128($27)
        dmfc0   $2, $2
        nop
        sw      $2, 0x118($27)
        dmfc0   $2, $10
        nop
        sw      $2, 0x114($27)
        dmfc0   $2, $3
        nop
        sw      $2, 0x138($27)
        dmfc0   $2, $5
        nop
        sw      $2, 0x13c($27)
        mfc0    $2, $6
        nop
        sw      $2, 0x140($27)
        mfc0    $2, $9
        nop
        sw      $2, 0x144($27)
        mfc0    $2, $11
        nop
        sw      $2, 0x148($27)
        mfc0    $2, $17
        nop
        sw      $2, 0x14c($27)
        # The R4600, R4700, R5000, RM7000 and RM5200 have no watch registers or extended context: stock stores
        # their two watch words as zero into the record, not the frame.
        mfc0    $2, $15
        nop
        nop
        nop
        nop
        andi    $2, $2, 0xff00
        addi    $2, $2, -0x2000
        beqz    $2, 9f
        nop
        addi    $2, $2, -0x100
        beqz    $2, 9f
        nop
        addi    $2, $2, -0x200
        beqz    $2, 9f
        nop
        addi    $2, $2, -0x400
        beqz    $2, 9f
        nop
        addi    $2, $2, -0x100
        bnez    $2, 10f
        nop
    9:  sw      $0, 0x150($26)
        sw      $0, 0x154($26)
        b       11f
        nop
    10: mfc0    $2, $18
        nop
        sw      $2, 0x150($27)
        mfc0    $2, $19
        nop
        sw      $2, 0x154($27)
        dmfc0   $2, $20
        nop
        sw      $2, 0x170($27)
    11: mfc0    $2, $26
        nop
        sw      $2, 0x158($27)
        mfc0    $2, $28
        nop
        sw      $2, 0x160($27)
        mfc0    $2, $29
        nop
        sw      $2, 0x164($27)
        mfc0    $2, $16
        nop
        sw      $2, 0x16c($27)
        lw      $2, R_STATUS($26)
        lui     $1, 0x2000
        and     $2, $2, $1
        beqz    $2, 12f
        nop
        cfc1    $2, $30
        swc1    $f0, 0x80($27)
        swc1    $f1, 0x84($27)
        sw      $2, 0x130($27)
        cfc1    $2, $31
        swc1    $f2, 0x88($27)
        swc1    $f3, 0x8c($27)
        swc1    $f4, 0x90($27)
        swc1    $f5, 0x94($27)
        swc1    $f6, 0x98($27)
        swc1    $f7, 0x9c($27)
        swc1    $f8, 0xa0($27)
        swc1    $f9, 0xa4($27)
        swc1    $f10, 0xa8($27)
        swc1    $f11, 0xac($27)
        swc1    $f12, 0xb0($27)
        swc1    $f13, 0xb4($27)
        swc1    $f14, 0xb8($27)
        swc1    $f15, 0xbc($27)
        swc1    $f16, 0xc0($27)
        swc1    $f17, 0xc4($27)
        swc1    $f18, 0xc8($27)
        swc1    $f19, 0xcc($27)
        swc1    $f20, 0xd0($27)
        swc1    $f21, 0xd4($27)
        swc1    $f22, 0xd8($27)
        swc1    $f23, 0xdc($27)
        swc1    $f24, 0xe0($27)
        swc1    $f25, 0xe4($27)
        swc1    $f26, 0xe8($27)
        swc1    $f27, 0xec($27)
        swc1    $f28, 0xf0($27)
        swc1    $f29, 0xf4($27)
        swc1    $f30, 0xf8($27)
        swc1    $f31, 0xfc($27)
        sw      $2, 0x134($27)
    # Interrupts off and out of exception level, then the handler.
    12: mfc0    $26, $12
        nop
        nop
        li      $1, -4
        and     $26, $26, $1
        mtc0    $26, $12
        nop
        nop
        jal     {decode}
        nop
        jal     exception_context_restore
        nop

    # Reload the context from the frame and go back to the address the entry saved.
    exception_context_restore:
        la      $26, {rec}
        lw      $27, R_FRAME($26)
        lw      $2, 0x10c($27)
        lui     $1, 0x2000
        and     $2, $2, $1
        beqz    $2, 13f
        mfc0    $2, $12
        nop
        nop
        lui     $1, 0x2000
        or      $2, $2, $1
        mtc0    $2, $12
        nop
        nop
        lw      $2, 0x130($27)
        lwc1    $f0, 0x80($27)
        lwc1    $f1, 0x84($27)
        ctc1    $2, $30
        lw      $2, 0x134($27)
        lwc1    $f2, 0x88($27)
        lwc1    $f3, 0x8c($27)
        ctc1    $2, $31
        lwc1    $f4, 0x90($27)
        lwc1    $f5, 0x94($27)
        lwc1    $f6, 0x98($27)
        lwc1    $f7, 0x9c($27)
        lwc1    $f8, 0xa0($27)
        lwc1    $f9, 0xa4($27)
        lwc1    $f10, 0xa8($27)
        lwc1    $f11, 0xac($27)
        lwc1    $f12, 0xb0($27)
        lwc1    $f13, 0xb4($27)
        lwc1    $f14, 0xb8($27)
        lwc1    $f15, 0xbc($27)
        lwc1    $f16, 0xc0($27)
        lwc1    $f17, 0xc4($27)
        lwc1    $f18, 0xc8($27)
        lwc1    $f19, 0xcc($27)
        lwc1    $f20, 0xd0($27)
        lwc1    $f21, 0xd4($27)
        lwc1    $f22, 0xd8($27)
        lwc1    $f23, 0xdc($27)
        lwc1    $f24, 0xe0($27)
        lwc1    $f25, 0xe4($27)
        lwc1    $f26, 0xe8($27)
        lwc1    $f27, 0xec($27)
        lwc1    $f28, 0xf0($27)
        lwc1    $f29, 0xf4($27)
        lwc1    $f30, 0xf8($27)
        lwc1    $f31, 0xfc($27)
    13: lw      $2, 0x108($27)
        lw      $3, 0x104($27)
        lw      $4, 0x10($27)
        mtlo    $2
        lw      $5, 0x14($27)
        lw      $6, 0x18($27)
        lw      $7, 0x1c($27)
        lw      $8, 0x20($27)
        lw      $9, 0x24($27)
        lw      $10, 0x28($27)
        lw      $11, 0x2c($27)
        lw      $12, 0x30($27)
        lw      $13, 0x34($27)
        lw      $14, 0x38($27)
        lw      $15, 0x3c($27)
        lw      $16, 0x40($27)
        lw      $17, 0x44($27)
        lw      $18, 0x48($27)
        lw      $19, 0x4c($27)
        lw      $20, 0x50($27)
        lw      $21, 0x54($27)
        lw      $22, 0x58($27)
        lw      $23, 0x5c($27)
        lw      $24, 0x60($27)
        lw      $25, 0x64($27)
        lw      $28, 0x70($27)
        lw      $30, 0x78($27)
        lw      $31, 0x7c($27)
        lw      $2, 0x120($27)
        mthi    $3
        mtc0    $2, $0
        lw      $3, 0x128($27)
        nop
        dmtc0   $3, $4
        lw      $3, 0x118($27)
        nop
        mtc0    $3, $2
        lw      $2, 0x114($27)
        nop
        dmtc0   $2, $10
        lw      $2, 0x110($27)
        nop
        mtc0    $2, $13
        lw      $3, 0x10c($27)
        nop
        nop
        mtc0    $3, $12
        nop
        nop
        nop
        nop
        lw      $2, 0x138($27)
        nop
        dmtc0   $2, $3
        lw      $2, 0x13c($27)
        nop
        dmtc0   $2, $5
        lw      $2, 0x140($27)
        nop
        mtc0    $2, $6
        lw      $2, 0x148($27)
        nop
        mtc0    $2, $11
        nop
        mfc0    $2, $15
        nop
        nop
        nop
        nop
        andi    $2, $2, 0xff00
        addi    $2, $2, -0x2000
        beqz    $2, 14f
        nop
        addi    $2, $2, -0x100
        beqz    $2, 14f
        nop
        addi    $2, $2, -0x200
        beqz    $2, 14f
        nop
        addi    $2, $2, -0x400
        beqz    $2, 14f
        nop
        addi    $2, $2, -0x100
        beqz    $2, 14f
        nop
        lw      $2, 0x150($27)
        nop
        mtc0    $2, $18
        lw      $2, 0x154($27)
        nop
        mtc0    $2, $19
    14: lw      $2, 0x160($27)
        nop
        mtc0    $2, $28
        lw      $29, 0x74($27)
        lw      $3, 0x0c($27)
        li      $2, 0
        sw      $2, R_ACTIVE($26)
        lw      $1, 0x04($27)
        lw      $2, 0x08($27)
        lw      $27, 0x100($27)
        dmtc0   $27, $14
        nop
        lw      $27, R_RA($26)
        jr      $27
        nop
    "#,
    rec = sym EXCEPTION_RECORD,
    save = sym exception_save,
    decode = sym decode_exception_cause,
    default_stack = sym DEFAULT_STACK,
);

/// The stack top the entry falls back on when the record names none; the boot sets the record's, so this is
/// stock's second copy of the same top.
#[unsafe(no_mangle)]
pub static DEFAULT_STACK: crate::rt::Global<u32> = crate::rt::Global::new(crate::regs::HEAP_END);

unsafe extern "C" {
    pub fn exception_general();
    pub fn exception_utlb();
    pub fn exception_xtlb_miss();
    pub fn exception_cache_error();
}
