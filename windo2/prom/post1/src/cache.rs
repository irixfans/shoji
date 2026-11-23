//! Cache and TLB initialisation, the same routine as the first-stage loader's.
//! Assembly, because the order of every CP0 and cache request is the contract.

use core::arch::global_asm;

global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3
    .set hardfloat

    # Zero TagHi, TagLo and the ECC register in the order a sweep wants.
    .macro tags_zero first, second, third
        mtc0    $0, $\first
        mtc0    $0, $\second
        mtc0    $0, $\third
    .endm

    # TLB entries \count down to 1, invalid, in the \space half (0x8000 or 0xa000).
    .macro tlb_fill count, space
        li      $t0, \count
        lui     $t1, 0x1000
    1:
        mtc0    $t0, $0                 # Index
        li      $at, 0x1fff
        nor     $t2, $at, $0
        and     $t2, $t2, $t1
        lui     $at, \space
        or      $t2, $t2, $at
        mtc0    $t2, $10                # EntryHi
        srl     $at, $t1, 12
        sll     $at, $at, 6
        ori     $at, $at, 0x11
        mtc0    $at, $2                 # EntryLo0
        mtc0    $at, $3                 # EntryLo1
        addi    $t0, $t0, -1
        addiu   $t1, $t1, -0x2000
        bgtz    $t0, 1b
        tlbwi
    .endm

    # Cache operation \op at 0x80000000 | offset for offsets \top down to 0,
    # \step apart, and at offset+1 as well when \both is set.
    .macro sweep_down op, top, step, both
        li      $t1, \top
        lui     $t0, 0x8000
    1:
        or      $t2, $t0, $t1
        cache   \op, 0($t2)
        addi    $t1, $t1, -\step
    .if \both
        cache   \op, 1($t2)
    .endif
        bgez    $t1, 1b
        nop
    .endm

    # The same for offsets 0 up to (not including) \limit.
    .macro sweep_up op, limit, step
        move    $t0, $0
    1:
        lui     $t1, 0x8000
        or      $t1, $t1, $t0
        cache   \op, 0($t1)
        addi    $t0, $t0, \step
        cache   \op, 1($t1)
        li      $t2, \limit
        slt     $at, $t0, $t2
        bnez    $at, 1b
        nop
    .endm

    # $t0 := a primary cache's size less one line: 0x1000 << ((Config >> shift) & 7) - 32.
    .macro cache_size shift
        mfc0    $t0, $16
        srl     $t0, $t0, \shift
        li      $t1, 0x1000
        andi    $t0, $t0, 7
        sllv    $t0, $t1, $t0
        addi    $t0, $t0, -32
    .endm

    .section .text.cache_init, "ax"
    # ---- Cache and TLB initialisation ---------------------------------------
    # PRId bits 15:8: 0x23 and 0x28 R5000 and RM52xx, 0x27 RM7000, else R10000.
    .globl cache_init
    cache_init:
        mtc0    $0, $5
        mtc0    $0, $29
        mfc0    $t0, $15
        andi    $t0, $t0, 0xff00
        srl     $t0, $t0, 8
        li      $t1, 0x23
        beq     $t0, $t1, init_r5000
        li      $t1, 0x28
        beq     $t0, $t1, init_r5000
        li      $t1, 0x27
        beq     $t0, $t1, init_rm7000
        nop

        # R10000 family: 63 uncached-half entries, tags, then the fill sweeps.
        tlb_fill 0x3f, 0xa000
        tags_zero 29, 28, 26
        sweep_down 0x8, 0x3fc0, 0x40, 1
        tags_zero 29, 28, 26
        sweep_down 0x9, 0x3fe0, 0x20, 1
        # Secondary size from Config bits 18:16; sizes above 2 MiB hang.
        mfc0    $t0, $16
        lui     $t1, 8
        srl     $t2, $t0, 16
        andi    $t2, $t2, 7
        slti    $at, $t2, 6
    1:
        beqz    $at, 1b
        nop
        sllv    $t0, $t1, $t2
        andi    $at, $t0, 0x2000
        li      $t2, 128
        bgtz    $at, 2f
        nop
        li      $t2, 64
    2:
        mtc0    $0, $29
        mtc0    $0, $28
        srl     $t1, $t0, 1
        mtc0    $0, $26
        sub     $t1, $t1, $t2
        lui     $t3, 0x8000
    3:
        or      $t3, $t3, $t1
        cache   0xb, 0($t3)
        sub     $t1, $t1, $t2
        cache   0xb, 1($t3)
        lui     $t3, 0x8000
        bgez    $t1, 3b
        nop
        tags_zero 26, 29, 28
        nop
        sweep_up 0x1d, 0x4000, 4
        tags_zero 26, 29, 28
        nop
        sweep_up 0x1c, 0x4000, 4
        mfc0    $t0, $16
        lui     $t1, 8
        srl     $t2, $t0, 16
        andi    $t2, $t2, 7
        slti    $at, $t2, 6
    4:
        beqz    $at, 4b
        nop
        sllv    $t0, $t1, $t2
        mtc0    $0, $26
        srl     $t2, $t0, 1
        mtc0    $0, $29
        mtc0    $0, $28
        move    $t0, $0
    5:
        lui     $at, 0x8000
        or      $t1, $t0, $at
        cache   0x1f, 0($t1)
        addi    $t0, $t0, 16
        cache   0x1f, 1($t1)
        slt     $at, $t0, $t2
        bnez    $at, 5b
        nop
        jr      $ra
        nop

    # R5000 and RM52xx: 47 entries, Config.SE cleared, primary caches by index.
    init_r5000:
        tlb_fill 0x2f, 0x8000
        mfc0    $t0, $16
        li      $at, -0x1001
        and     $t0, $t0, $at
        mtc0    $t0, $16
        cache_size 9
        lui     $t1, 0x8000
    1:
        addu    $t2, $t0, $t1
        cache   0x0, 0($t2)
        addi    $t0, $t0, -32
        bgez    $t0, 1b
        addu    $t2, $t0, $t1
        cache_size 6
        lui     $t1, 0x8000
    2:
        lui     $at, 0x1000
        addu    $at, $at, $t0
        srl     $at, $at, 12
        sll     $at, $at, 8
        mtc0    $at, $28
        addu    $t2, $t0, $t1
        addi    $t0, $t0, -32
        cache   0x9, 0($t2)
        bgez    $t0, 2b
        lui     $at, 0x1000
        jr      $ra
        nop

    # RM7000: as the R5000, Config bit 3 cleared too, data tag in TagHi.
    init_rm7000:
        tlb_fill 0x2f, 0x8000
        mfc0    $t0, $16
        li      $at, -0x1001
        and     $t0, $t0, $at
        li      $at, -9
        and     $t0, $t0, $at
        mtc0    $t0, $16
        cache_size 9
        lui     $t1, 0x8000
    1:
        addu    $t2, $t0, $t1
        cache   0x0, 0($t2)
        addi    $t0, $t0, -32
        bgez    $t0, 1b
        addu    $t2, $t0, $t1
        cache_size 6
        lui     $t1, 0x8000
    2:
        lui     $at, 0x1000
        addu    $at, $at, $t0
        srl     $at, $at, 12
        sll     $at, $at, 8
        mtc0    $at, $29
        addu    $t2, $t0, $t1
        addi    $t0, $t0, -32
        cache   0x9, 0($t2)
        bgez    $t0, 2b
        lui     $at, 0x1000
        jr      $ra
        nop
    "#
);
