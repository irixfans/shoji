//! Everything that runs before the cache-resident stack exists: the segment
//! header, the boot-exception vectors, the re-entry point the firmware calls,
//! the reset sequence, the warm start, the blink loops, cache and TLB
//! initialisation, and the stack builder.
//!
//! It is assembly because nothing here may touch RAM or the stack, and
//! because the order of every device, CP0 and cache request is the contract
//! the trace comparison checks. Addresses other code depends on are pinned
//! with `.org`: the reset vector, the vectors, the re-entry at 0x100 and the
//! five routines patched into ARCS slots (in `.text.slots`).
//!
//! Register use: `$a0` holds the start reason until it is saved in `$s7`;
//! `$s0` is the base of the cache-resident area and `$sp` its top.
//!
//! With the `prom-4-8` feature the same text builds PROM 4.8's loader, which
//! differs in the warm start (order of its stores, wait) and in telling only
//! the R10000 family from everything else; `.if {prom48}` marks those places.

use core::arch::global_asm;

use crate::regs;

const PROM_4_8: bool = cfg!(feature = "prom-4-8");
/// A little-endian CPU reaches the same bytes at the same addresses as a big-endian one, so every doubleword
/// or word the hardware defines is byte-reversed in the register (see `hw.rs`).
const LE: bool = cfg!(target_endian = "little");
const WARM_WAIT: u32 = if PROM_4_8 { 0x07de_2900 } else { 0x07f2_8008 };

global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3
    .set hardfloat

    # \d := \s byte-reversed as a word. \d, \s, \t differ; $at is scratch.
    .macro bswap32 d, s, t
        srl     \d, \s, 24
        sll     \t, \s, 24
        or      \d, \d, \t
        srl     \t, \s, 8
        andi    \t, \t, 0xff00
        or      \d, \d, \t
        sll     \t, \s, 8
        lui     $at, 0xff
        and     \t, \t, $at
        or      \d, \d, \t
    .endm

    # \d := \s byte-reversed as a doubleword. \d may be \s; \a, \b, \c are scratch.
    .macro bswap64 d, s, a, b, c
        dsra32  \a, \s, 0
        sll     \b, \s, 0
        bswap32 \d, \b, \c
        dsll32  \d, \d, 0
        bswap32 \b, \a, \c
        dsll32  \b, \b, 0
        dsrl32  \b, \b, 0
        or      \d, \d, \b
    .endm

    # \rd := a doubleword whose low word, as a big-endian CPU holds it, is \imm: the constant for a mask
    # or a store to a device register.
    .macro dword rd, imm
    .if {le}
        li      \rd, (((\imm) & 0xff) << 24) | (((\imm) & 0xff00) << 8) | (((\imm) >> 8) & 0xff00) | (((\imm) >> 24) & 0xff)
        dsll32  \rd, \rd, 0
    .else
        li      \rd, \imm
    .endif
    .endm

    # A word of memory in the big-endian layout the firmware reads. The little-endian build uses $t0 to $t2 on
    # the warm start, which the big-endian one does not touch.
    .macro sw_be rt, off
    .if {le}
        bswap32 $t0, \rt, $t1
        sw      $t0, \off
    .else
        sw      \rt, \off
    .endif
    .endm
    .macro lw_be rt, off
        lw      \rt, \off
    .if {le}
        bswap32 $t0, \rt, $t1
        move    \rt, $t0
    .endif
    .endm

    # A segment header word, in the big-endian order SGI's tools and the loader read.
    .macro beword x
    .if {le}
        .byte   ((\x) >> 24) & 0xff, ((\x) >> 16) & 0xff, ((\x) >> 8) & 0xff, (\x) & 0xff
    .else
        .word   \x
    .endif
    .endm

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

    # ---- Segment header and re-entry --------------------------------------
    .section .text.start, "ax"
    .globl _start
    _start:
        b       first_entry
        nop
    .org 0x08
        .ascii  "SHDR"
        beword  {length}                # segment length
        .byte   7, 3, 1, 0              # name length, version length, type
        .ascii  "sloader"
    .org 0x34
        .ascii  "1.0"
    .org 0x3c
        .word   0                       # header balance word, set by the packer
    .org 0x48
    first_entry:
        b       first_stage
        nop

    # Re-entry with a start reason in $a0: the reason goes to LLAddr and to
    # CRIME, and the reset sequence continues at the battery-RAM writes.
    .org 0x100
    .globl reenter
    reenter:
        mtc0    $a0, $17
        lui     $t8, {crime_hi}
    .if {le}
        bswap64 $t0, $a0, $t1, $t2, $t3
        sd      $t0, {ecc_replace_lo}($t8)
    .else
        sd      $a0, {ecc_replace_lo}($t8)
    .endif
        lui     $t8, {crime_hi}
        addiu   $t8, $t8, {mc_control_lo}
        b       battery_ram
        sd      $0, 0($t8)

    # Vectors: with a handler in $s8 jump to it, vector number in $a0; else
    # leave Status, Cause, CacheErr and EPC in $t0 to $t3 and spin.
    .macro vector number
    vector_\number:
        beqz    $s8, exception_dump
        nop
        jr      $s8
        li      $a0, \number
    .endm
    .org 0x200
        vector 0
    .org 0x210
        .word   0xffffffff, 0, 0x55555555, 0xaaaaaaaa
    .org 0x280
        vector 1
    .org 0x300
        vector 2
    .org 0x380
        vector 3
    exception_dump:
        mfc0    $t0, $12
        mfc0    $t1, $13
        mfc0    $t2, $27
        mfc0    $t3, $14
    1:
        b       1b
        nop

    # ---- Reset sequence -----------------------------------------------------
    .section .text.reset, "ax"
    # Status bits 20:19 both set, or CRIME control bits 13:12 equal 3: warm start.
    first_stage:
        mfc0    $k0, $12
        srl     $k0, $k0, 16
        andi    $k0, $k0, 0x18
        addi    $k0, $k0, -0x18
        beqz    $k0, warm_entry
        nop
        lui     $k0, {crime_hi}
        ld      $k0, {control_lo}($k0)
    .if {le}
        dword   $k1, 0x3000
        and     $k0, $k0, $k1
        xor     $k0, $k0, $k1
    .else
        andi    $k0, $k0, 0x3000
        addi    $k0, $k0, -0x3000
    .endif
        beqz    $k0, warm_entry
        nop
    .irp reg, $1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28,$29,$30,$31
        move    \reg, $0
    .endr
        # CU1 and FR must be set to write the FPU; Status is put back after.
        mfc0    $v1, $12
        nop
        nop
        lui     $a1, 0x2400
        mtc0    $a1, $12
        nop
        nop
        nop
    .irp reg, $f0,$f1,$f2,$f3,$f4,$f5,$f6,$f7,$f8,$f9,$f10,$f11,$f12,$f13,$f14,$f15,$f16,$f17,$f18,$f19,$f20,$f21,$f22,$f23,$f24,$f25,$f26,$f27,$f28,$f29,$f30,$f31
        mtc1    $0, \reg
    .endr
        nop
        nop
        ctc1    $0, $31
        nop
        nop
        ctc1    $0, $31
        nop
        nop
        mtc0    $v1, $12
        nop

    # Battery RAM bytes 0x37 to 0x3a take $t9, low byte first; 0x3b to 0x3e are
    # always 0, because the shifts are 32-bit srl.
    battery_ram:
        lui     $t8, {rtc_hi}
        sb      $t9, 0x3707($t8)
        srl     $t9, $t9, 8
        sb      $t9, 0x3807($t8)
        srl     $t9, $t9, 8
        sb      $t9, 0x3907($t8)
        srl     $t9, $t9, 8
        sb      $t9, 0x3a07($t8)
        srl     $t9, $t9, 8
        sb      $t9, 0x3b07($t8)
        srl     $t9, $t9, 8
        sb      $t9, 0x3c07($t8)
        srl     $t9, $t9, 8
        sb      $t9, 0x3d07($t8)
        srl     $t9, $t9, 8
        addiu   $t8, $t8, 7
        sb      $t9, 0x3e00($t8)

        # Clear the two lamp bits of the ISA miscellaneous register.
        lui     $t8, {mace_hi}
        ld      $t9, 8($t8)
        dword   $t8, 0x30
        nor     $t8, $t8, $0
        and     $t9, $t9, $t8
        lui     $t8, {mace_hi}
        sd      $t9, 8($t8)

        # Status.BEV set: a power-on or a firmware re-entry. Count it in
        # battery byte 0x3f.
        mfc0    $t8, $12
        lui     $t9, 0x40
        and     $t8, $t8, $t9
        bnez    $t8, counted
        nop
        # Re-entry: reasons 2 to 7 go on, 1 blinks slowly, anything else fast.
        lui     $t8, 0x40
        mtc0    $t8, $12
        li      $t9, 1
        beq     $a0, $t9, blink_slow
        nop
        beqz    $a0, blink_fast
        nop
        sltiu   $t9, $a0, 8
        beqz    $t9, blink_fast
        nop
        b       have_reason
        nop
    counted:
        lui     $t8, {rtc_hi}
        lb      $t9, 0x3f07($t8)
        addi    $t9, $t9, 1
        addiu   $t8, $t8, 7
        sb      $t9, 0x3f00($t8)
        mfc0    $t8, $12
        lui     $t9, 0x10
        and     $t8, $t8, $t9
        bnez    $t8, soft_reset
        nop
        li      $a0, 0
        mtc0    $a0, $17
        b       have_reason
        nop
    # Soft reset: the counter is read back and the reason stays zero.
    soft_reset:
        lui     $t8, {rtc_hi}
        lbu     $t9, 0x3f07($t8)
        b       have_reason
        nop

    have_reason:
        move    $s7, $a0
        # Status, Config.K0 := 3, and Cause, PageMask, WatchLo, WatchHi cleared.
        lui     $v0, 0x3441
        ori     $v0, $v0, 0x80
        mtc0    $v0, $12
        nop
        mfc0    $t0, $16
        li      $v0, 7
        nor     $v0, $v0, $0
        and     $t0, $t0, $v0
        ori     $t0, $t0, 3
        mtc0    $t0, $16
        mtc0    $0, $13
        mtc0    $0, $5
        mtc0    $0, $18
        mtc0    $0, $19
        move    $s8, $0
        # UART FIFOs cleared, the four serial DMA control words set.
        lui     $t8, {uart_a_hi}
        li      $t9, 6
        sb      $t9, {fcr_lane}($t8)
        lui     $t8, {uart_b_hi}
        addiu   $t8, $t8, -0x8000
        sb      $t9, {fcr_lane}($t8)
        lui     $t9, {mace_hi}
        dword   $t8, 0x400
        addiu   $at, $t9, 0x7fff
        sd      $t8, 1($at)
        addiu   $at, $t9, 0x7fff
        sd      $t8, 0x21($at)
        addiu   $at, $t9, 0x7fff
        sd      $t8, 0x4001($at)
        addiu   $at, $t9, 0x7fff
        sd      $t8, 0x4021($at)
        # Reset the ISA bus: ring base bit 0 high, a short wait, low.
        lui     $t8, {mace_hi}
        dword   $t9, 1
        sd      $t9, 0($t8)
        li      $t9, 0x100
    1:
        addi    $t9, $t9, -1
        bnez    $t9, 1b
        nop
        sd      $t9, 0($t8)
        jal     cache_init
        nop
        # The stack is 4 KiB of data-cache lines made to hold RAM contents.
        lui     $s0, 0x8000
        jal     stack_in_cache
        addi    $sp, $s0, 0x1000
        lui     $t0, {rtc_hi}
        lb      $a1, 0x3f07($t0)
        move    $a0, $s7
        addiu   $sp, $sp, -8
        jal     loader_main
        nop
        b       _start
        nop

    # ---- Blink forever ------------------------------------------------------
    # Write a pattern to CRIME control and toggle the lamps: slow for reason
    # 1 (0x400), fast otherwise (0x800).
    .macro blink pattern
    1:
        lui     $a0, {crime_hi}
        dword   $a1, \pattern
        addiu   $a0, $a0, {control_lo}
        bal     blink_toggle
        sd      $a1, 0($a0)
        b       1b
        nop
    .endm
    blink_slow:
        blink 0x400
    blink_fast:
        blink 0x800
    # The delay-slot addi turns the counter into -1, so the loop exits after one pass.
    blink_toggle:
        lui     $a0, {mace_hi}
        ld      $a1, 8($a0)
        lui     $a2, 8
        addiu   $a0, $a0, 8
    .if {le}
        dword   $a3, 0x30
        xor     $a1, $a1, $a3
    .else
        xori    $a1, $a1, 0x30
    .endif
        sd      $a1, 0($a0)
        dsll32  $a2, $a2, 0
    1:
        bgtz    $a2, 1b
        addi    $a2, $a2, -1
        jr      $ra
        nop

    # ---- Warm start ---------------------------------------------------------
    # First time: save ErrorEPC and Status at 0x8000040c and 0x80000404, mark
    # LLAddr. Then wait on the CRIME timer; "XFER" at 0x80000400 jumps through
    # the word at 0x80000408, anything else blinks fast. 4.8 writes Status
    # before it stores either word; 4.18 stores both first.
    warm_entry:
        mfc0    $k0, $17
        addi    $k0, $k0, -{warm_mark}
        beqz    $k0, warm_wait
        nop
        li      $k0, {warm_mark}
        mtc0    $k0, $17
        nop
        nop
        nop
    .if {prom48}
        mfc0    $k1, $12
        nop
        nop
        lui     $k0, 0x3441
        ori     $k0, $k0, 0x80
        mtc0    $k0, $12
        nop
        nop
        nop
        lui     $k0, 0x8000
        ori     $k0, $k0, 0x400
        sw_be   $k1, 4($k0)
        nop
        nop
        mfc0    $k1, $30
        nop
        nop
        sw_be   $k1, 12($k0)
        nop
        nop
    .else
        mfc0    $k1, $30
        nop
        nop
        lui     $k0, 0x8000
        ori     $k0, $k0, 0x400
        sw_be   $k1, 12($k0)
        nop
        nop
        mfc0    $k1, $12
        nop
        nop
        sw_be   $k1, 4($k0)
        nop
        nop
        lui     $k0, 0x3441
        ori     $k0, $k0, 0x80
        mtc0    $k0, $12
        nop
        nop
        nop
    .endif
    warm_wait:
        lui     $k0, {crime_hi}
        ori     $k0, $k0, {timer_lo}
        ld      $k1, 0($k0)
    .if {le}
        bswap64 $k1, $k1, $t0, $t1, $t2
    .endif
        lui     $k0, {warm_wait_hi}
        ori     $k0, $k0, {warm_wait_lo}
        daddu   $k1, $k1, $k0
    1:
        lui     $k0, {crime_hi}
        ori     $k0, $k0, {timer_lo}
        ld      $k0, 0($k0)
    .if {le}
        bswap64 $k0, $k0, $t0, $t1, $t2
    .endif
        dsub    $k0, $k1, $k0
        bgtz    $k0, 1b
        nop
        lui     $k0, 0x8000
        ori     $k0, $k0, 0x400
        lw_be   $k0, 0($k0)
        lui     $k1, 0x5846
        ori     $k1, $k1, 0x4552
        bne     $k0, $k1, blink_fast
        nop
        lui     $k0, 0x8000
        ori     $k0, $k0, 0x400
        lw_be   $k0, 8($k0)
        jr      $k0
        nop

    # ---- Cache and TLB initialisation ---------------------------------------
    # PRId bits 15:8: 0x23 and 0x28 R5000 and RM52xx, 0x27 RM7000, else R10000.
    # 4.8: 9 is the R10000 family and every other value takes the R5000 path.
    .globl cache_init
    cache_init:
        mtc0    $0, $5
        mtc0    $0, $29
        mfc0    $t0, $15
        andi    $t0, $t0, 0xff00
        srl     $t0, $t0, 8
    .if {prom48}
        li      $t1, 9
        bne     $t0, $t1, init_r5000
        nop
    .else
        li      $t1, 0x23
        beq     $t0, $t1, init_r5000
        li      $t1, 0x28
        beq     $t0, $t1, init_r5000
        li      $t1, 0x27
        beq     $t0, $t1, init_rm7000
        nop
    .endif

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

    .ifeq {prom48}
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
    .endif

    # ---- The cache-resident stack ------------------------------------------
    # Cache tags make 4 KiB at 0x80000000 act as RAM; it is then filled with
    # each doubleword's complemented address. In: $s0 = base, $sp = top.
    .globl stack_in_cache
    stack_in_cache:
        mfc0    $t0, $15
        andi    $t0, $t0, 0xff00
    .if {prom48}
        li      $t1, 9
        srl     $t0, $t0, 8
        beq     $t0, $t1, stack_r10000
        nop
    .else
        li      $t1, 0x23
        srl     $t0, $t0, 8
        beq     $t0, $t1, stack_r5000
        li      $t1, 0x28
        beq     $t0, $t1, stack_r5000
        li      $t1, 0x27
        bne     $t0, $t1, stack_r10000
        nop
        # RM7000: TagLo = 0xc0 and TagHi = 0 for each 32-byte line.
        move    $t0, $s0
    1:
        li      $at, 0xc0
        mtc0    $at, $28
        move    $t1, $t0
        mtc0    $0, $29
        addiu   $t0, $t0, 32
        cache   0x9, 0($t1)
        sltu    $at, $sp, $t0
        beqz    $at, 1b
        nop
        b       fill_stack
        nop
    .endif
    stack_r5000:
        mtc0    $0, $29
        move    $t0, $s0
    1:
        li      $at, 0xc0
        mtc0    $at, $28
        move    $t1, $t0
        addiu   $t0, $t0, 32
        cache   0x9, 0($t1)
        sltu    $at, $sp, $t0
        beqz    $at, 1b
        nop
        b       fill_stack
        nop
    # R10000 family: a secondary tag per line, then one primary data tag.
    stack_r10000:
        mfc0    $t1, $16
        mtc0    $0, $29
        andi    $t1, $t1, 0x2000
        bgtz    $t1, 1f
        li      $t0, 128
        li      $t0, 64
    1:
        move    $t1, $s0
    2:
        andi    $t2, $t1, 0x3000
        srl     $t2, $t2, 5
        ori     $t2, $t2, 0xc00
        mtc0    $t2, $28
        nop
        addu    $t3, $t1, $t0
        cache   0xb, 0($t1)
        sltu    $at, $sp, $t3
        beqz    $at, 2b
        move    $t1, $t3
        lui     $t0, 0x4000
        mtc0    $t0, $29
        li      $at, 0xc8
        mtc0    $at, $28
        nop
        cache   0x9, 0($s0)
    fill_stack:
        addiu   $t0, $sp, -8
    1:
        nor     $t1, $t0, $0
        addiu   $t2, $t0, -8
    .if {le}
        bswap64 $t1, $t1, $t3, $t4, $t5
    .endif
        sd      $t1, 0($t0)
        bne     $t2, $s0, 1b
        move    $t0, $t2
        jr      $ra
        nop
    "#,
    length = const 0x4000,
    crime_hi = const regs::CRIME_BASE >> 16,
    ecc_replace_lo = const regs::CRIME_MC_ECC_REPLACE - regs::CRIME_BASE,
    mc_control_lo = const regs::CRIME_MC_CONTROL - regs::CRIME_BASE,
    control_lo = const regs::CRIME_CONTROL - regs::CRIME_BASE,
    timer_lo = const regs::CRIME_TIMER - regs::CRIME_BASE,
    mace_hi = const regs::MACE_ISA_RING_BASE >> 16,
    rtc_hi = const regs::RTC_RAM >> 16,
    uart_a_hi = const regs::UART_A_BASE >> 16,
    uart_b_hi = const (regs::UART_B_BASE >> 16) + 1,
    fcr_lane = const regs::UART_FCR_LANE,
    warm_mark = const 0x7d83,
    prom48 = const PROM_4_8 as usize,
    le = const LE as usize,
    warm_wait_hi = const WARM_WAIT >> 16,
    warm_wait_lo = const WARM_WAIT & 0xffff,
);

// The five routines patched into ARCS slots: reason 2 at 0x15f0 is slot 7, reason 3 at 0x161c is
// slot 3, and reasons 4 to 6 are slots 4 to 6. Each re-enters with its reason.
global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3
    .macro slot reason
    arcs_slot_\reason:
        addiu   $sp, $sp, -24
        lui     $t9, {reenter_hi}
        sw      $ra, 20($sp)
        ori     $t9, $t9, {reenter_lo}
        li      $a0, \reason
        jalr    $t9
        move    $a1, $0
        lw      $ra, 20($sp)
        addiu   $sp, $sp, 24
        jr      $ra
        nop
    .endm
    .section .text.slots, "ax"
    .org 0x00
        slot 2
    .org 0x2c
        slot 3
    .org 0x58
        slot 4
    .org 0x84
        slot 5
    .org 0xb0
        slot 6
    "#,
    reenter_hi = const (0xbfc0_0100 + regs::FLASH_SHIFT) >> 16,
    reenter_lo = const (0xbfc0_0100 + regs::FLASH_SHIFT) & 0xffff,
);
