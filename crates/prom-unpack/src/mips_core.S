/* Hand-written endian-neutral MIPS III/IV SHJP/LZMA1 + JBIG + ADPCM decoder.
 * Entry: shjp_decode_mips(args: *const DecodeArgs) -> i32 (0 = ok, -1 = error)
 * Pinned regs: $s0=range, $s1=code, $s2=in_ptr, $s3=state, $s4=out_ptr,
 *              $s5=pos, $s6=probs, $s7=limit, $fp=rep0, $a3=2048, $t8=lane_xor, $t9=rate_shift.
 * Stack slots (pointer words, above 4-word O32/N64 call area):
 *  4..13: saved $s0..$s7, $fp, $ra
 *  14=rep1, 15=rep2, 16=rep3, 17=in_end, 18=anchor, 19=threshold,
 *  20=flags (bit0=trained, bit1=far_delta, bit2=prev_op, bit3=fast_rate),
 *  21=tables_ptr, 22=ring_mask, 23=args_ptr, 24=pos_state, 25=len, 26=relative, 27=next_tick_pos.
 */
.section .text.shjp_decode_mips, "ax"
.globl shjp_decode_mips
shjp_decode_mips:
    PADDIU  $sp, $sp, -FRAME
    PSW     $s0, 4, $sp
    PSW     $s1, 5, $sp
    PSW     $s2, 6, $sp
    PSW     $s3, 7, $sp
    PSW     $s4, 8, $sp
    PSW     $s5, 9, $sp
    PSW     $s6, 10, $sp
    PSW     $s7, 11, $sp
    PSW     $fp, 12, $sp
    PSW     $ra, 13, $sp
    PSW     $a0, 23, $sp

    PLW     $s2, 0, $a0             /* in_ptr */
    PLW     $11, 1, $a0             /* in_end */
    PLW     $s4, 2, $a0             /* out_ptr */
    PLW     $s7, 3, $a0             /* limit */
    PLW     $s6, 4, $a0             /* probs */
    PLW     $s5, 5, $a0             /* preset -> pos */
    PLW     $8, 6, $a0              /* ring_mask */
    PLW     $t8, 7, $a0             /* lane_xor */
    PLW     $9, 8, $a0              /* tables_buf */
    PLW     $10, 9, $a0             /* tick_fn */
    PSW     $11, 17, $sp            /* save in_end */
    PSW     $8, 22, $sp             /* save ring_mask */

    /* next_tick_pos = tick_fn != 0 ? 0 : usize::MAX (single compare in .Lmain). */
    addiu   $8, $zero, -1
    beqz    $10, 1f
    nop
    move    $8, $zero
1:  PSW     $8, 27, $sp

    /* Validate in_ptr < in_end, preset <= limit, probs 2-byte aligned. */
    sltu    $8, $s2, $11
    beqz    $8, .Lfail
    sltu    $8, $s7, $s5
    bnez    $8, .Lfail
    andi    $8, $s6, 1
    bnez    $8, .Lfail
    nop

    /* Default tables_buf = probs + PROBS_28_BYTES when caller passed 0. */
    bnez    $9, .Lhave_tbuf
    nop
    li      $8, PROBS_28_BYTES
    PADDU   $9, $s6, $8
.Lhave_tbuf:
    PSW     $9, 21, $sp

    /* Inspect mode byte without advancing in_ptr yet (mode 0x00 is first LZMA byte). */
    xor     $8, $s2, $t8
    lbu     $10, 0($8)
    bnez    $10, .Lmode_shjp
    li      $t9, 5                  /* default rate_shift = 5 (1/32) */

    /* Mode 0x00: plain LZMA1 (lc=1, lp=2, pb=2). */
    PSW     $zero, 20, $sp          /* flags = 0 */
    addiu   $8, $zero, -1
    PSW     $8, 19, $sp             /* threshold = MAX */
    b       .Linit_probs
    li      $12, 8004               /* PLAIN_PROBS */

.Lmode_shjp:
    addiu   $8, $10, -1
    bnez    $8, .Lfail              /* reject unknown mode */
    nop
    bal     .Lread_byte             /* consume mode 0x01 */
    nop
    bal     .Lread_byte             /* flags byte */
    nop
    move    $13, $v0
    bal     .Lread_byte             /* far_thresh_8k */
    nop
    move    $14, $v0

    andi    $8, $13, 0xfff8
    bnez    $8, .Lfail              /* reject unknown flag bits */
    andi    $8, $13, 1              /* FLAG_FAST_RATE */
    beqz    $8, .Lrate_slow
    ori     $15, $zero, 1           /* local flags bit0 = trained */
    li      $t9, 4
    ori     $15, $15, 8             /* bit3 = fast_rate */
.Lrate_slow:
    andi    $8, $13, 2              /* FLAG_FAR_DELTA */
    beqz    $8, .Lno_far
    addiu   $10, $zero, -1          /* default threshold = MAX */
    ori     $15, $15, 2
    sll     $10, $14, 13            /* far_thresh_8k << 13 */
.Lno_far:
    PSW     $10, 19, $sp            /* threshold */
    andi    $8, $13, 4              /* FLAG_PREV_OP */
    beqz    $8, .Lno_prev_op
    li      $14, 256                /* header table bytes */
    ori     $15, $15, 4
    li      $14, 320
.Lno_prev_op:
    PSW     $15, 20, $sp            /* local flags */

    /* Copy header tables (256 or 320 bytes) into RAM tables_buf. */
    PLW     $12, 21, $sp
    move    $13, $zero
.Lcopy_tbl:
    bal     .Lread_byte
    nop
    PADDU   $8, $12, $13
    sb      $v0, 0($8)
    addiu   $13, $13, 1
    bne     $13, $14, .Lcopy_tbl
    nop

    li      $12, 17988              /* SHJP_PROBS_21 */
    andi    $8, $15, 4
    beqz    $8, .Linit_probs
    nop
    li      $12, 23364              /* SHJP_PROBS_28 */

.Linit_probs:
    move    $8, $s6
    li      $9, 1024
.Lprob_loop:
    sh      $9, 0($8)
    addiu   $12, $12, -1
    bnez    $12, .Lprob_loop
    PADDIU  $8, $8, 2

    /* Initialize range = 0xffff_ffff, code = first 5 stream bytes. */
    addiu   $s0, $zero, -1
    move    $s1, $zero
    li      $12, 5
.Linit_code:
    bal     .Lread_byte
    nop
    sll     $s1, $s1, 8
    addiu   $12, $12, -1
    bnez    $12, .Linit_code
    or      $s1, $s1, $v0

    /* state($s3)=0, rep0($fp)=0, rep1..3=0, anchor=0, $a3=2048. */
    li      $a3, 2048
    move    $s3, $zero
    move    $fp, $zero
    PSW     $zero, 14, $sp
    PSW     $zero, 15, $sp
    PSW     $zero, 16, $sp
    PSW     $zero, 18, $sp

/* ---- Main symbol loop ---- */
.Lmain:
    sltu    $8, $s5, $s7            /* pos < limit? */
    beqz    $8, .Lok
    PLW     $9, 27, $sp             /* delay slot: next_tick_pos */
    sltu    $8, $s5, $9
    beqz    $8, .Ldo_tick
.Lafter_tick:
    andi    $12, $s5, 3             /* pos_state = pos & 3 */
    sll     $8, $s3, 4
    addu    $8, $8, $12
    sll     $8, $8, 1
    bal     .Lrc_bit
    PADDU   $a0, $s6, $8            /* probs + (IS_MATCH + state*16 + pos_state)*2 */
    bnez    $v0, .Lis_match
    PSW     $12, 24, $sp            /* delay slot: save pos_state */

/* ---- Literal byte ---- */
    PLW     $15, 20, $sp            /* flags */
    PLW     $14, 22, $sp            /* ring_mask */
    andi    $8, $15, 1              /* trained? */
    bnez    $8, .Llit_trained
    nop

    /* Plain LZMA1 (lc=1, lp=2): tree_idx = ((pos & 3) << 1) | (prev >> 7). */
    move    $8, $zero
    beqz    $s5, .Llit_plain_have_prev
    nop
    PADDIU  $9, $s5, -1
    and     $9, $9, $14
    PADDU   $9, $s4, $9
    lbu     $8, 0($9)
    srl     $8, $8, 7
.Llit_plain_have_prev:
    sll     $9, $12, 1
    b       .Llit_have_tree
    or      $12, $9, $8             /* tree_idx in $12 */

.Ldo_tick:
    ori     $9, $s5, 4095
    PADDIU  $9, $9, 1
    PSW     $9, 27, $sp
    PLW     $8, 23, $sp
    PLW     $9, 9, $8               /* tick_fn */
    PLW     $a0, 10, $8             /* tick_ctx */
    jalr    $9
    move    $a1, $s5                /* pos */
    li      $a3, 2048
    PLW     $8, 23, $sp
    PLW     $t8, 7, $8
    PLW     $9, 20, $sp
    andi    $9, $9, 8
    beqz    $9, .Lafter_tick
    li      $t9, 5
    b       .Lafter_tick
    li      $t9, 4

.Llit_trained:
    PLW     $13, 21, $sp            /* tables_ptr */
    bnez    $12, .Llit_lane123      /* lane = pos & 3 != 0? */
    andi    $8, $15, 4              /* prev_op? */
    beqz    $8, .Llit_have_tree
    move    $12, $zero              /* tree_idx = 0 when !prev_op */
    sltiu   $8, $s5, 4
    bnez    $8, .Lprev_zero
    move    $9, $zero
    PADDIU  $10, $s5, -4
    and     $10, $10, $14
    PADDU   $10, $s4, $10
    lbu     $9, 0($10)
    srl     $9, $9, 2               /* 6-bit primary opcode */
.Lprev_zero:
    PADDU   $10, $13, $9
    lbu     $12, 256($10)
    b       .Llit_have_tree
    andi    $12, $12, 7

.Llit_lane123:
    addiu   $8, $zero, -4
    and     $9, $s5, $8
    and     $9, $9, $14
    PADDU   $9, $s4, $9
    lbu     $9, 0($9)
    PADDU   $9, $13, $9
    lbu     $9, 0($9)               /* labels */
    andi    $8, $15, 4
    li      $10, 1
    beqz    $8, .Lbase_ready
    nop
    li      $10, 8
.Lbase_ready:
    addiu   $8, $12, -1
    bnez    $8, .Llane23
    andi    $11, $9, 7
    b       .Llit_have_tree
    addu    $12, $10, $11           /* lane 1: base + (labels & 7) */
.Llane23:
    addiu   $8, $12, -2
    bnez    $8, .Llane3
    srl     $11, $9, 3
    andi    $11, $11, 3
    addiu   $11, $11, 8
    b       .Llit_have_tree
    addu    $12, $10, $11           /* lane 2: base + 8 + ((labels >> 3) & 3) */
.Llane3:
    srl     $11, $9, 5
    addiu   $11, $11, 12
    addu    $12, $10, $11           /* lane 3: base + 12 + (labels >> 5) */

.Llit_have_tree:
    /* lit = probs + 3720 + tree_idx * 1536 */
    sll     $8, $12, 10
    sll     $9, $12, 9
    addu    $8, $8, $9
    addiu   $8, $8, 3720
    PADDU   $a1, $s6, $8

    sltiu   $8, $s3, 7              /* state < 7? */
    bnez    $8, .Llit_plain_loop
    li      $12, 2                  /* delay slot: sym*2 = 2 for plain loop */

    /* Matched literal (state >= 7): mb = out[(pos - rep0 - 1) & mask]. */
    li      $12, 1
    PSUBU   $8, $s5, $fp
    PADDIU  $8, $8, -1
    and     $8, $8, $14
    PADDU   $8, $s4, $8
    lbu     $13, 0($8)              /* $13 = mb */
    li      $15, 0x100              /* $15 = offs */
.Llit_match_loop:
    sll     $13, $13, 1
    and     $v1, $13, $15
    addu    $8, $15, $v1
    addu    $8, $8, $12
    sll     $8, $8, 1
    srl     $9, $s0, 24
    bnez    $9, 1f
    PADDU   $a0, $a1, $8
    PLW     $11, 17, $sp
    beq     $s2, $11, .Lfail
    xor     $11, $s2, $t8
    lbu     $11, 0($11)
    sll     $s0, $s0, 8
    sll     $s1, $s1, 8
    PADDIU  $s2, $s2, 1
    or      $s1, $s1, $11
1:  lhu     $10, 0($a0)
    srl     $8, $s0, 11
    multu   $8, $10
    mflo    $8
    sltu    $v0, $s1, $8
    beqz    $v0, 2f
    subu    $9, $s0, $8
    move    $s0, $8
    subu    $9, $a3, $10
    srlv    $9, $9, $t9
    addu    $10, $10, $9
    nor     $v1, $v1, $zero
    and     $15, $15, $v1
    sll     $12, $12, 1
    sltiu   $8, $12, 0x100
    bnez    $8, .Llit_match_loop
    sh      $10, 0($a0)
    b       .Llit_store
    nop
2:  move    $s0, $9
    subu    $s1, $s1, $8
    srlv    $9, $10, $t9
    subu    $10, $10, $9
    and     $15, $15, $v1
    sll     $12, $12, 1
    ori     $12, $12, 1
    sltiu   $8, $12, 0x100
    bnez    $8, .Llit_match_loop
    sh      $10, 0($a0)
    b       .Llit_store
    nop

/* Plain literal loop: $12 holds sym*2 (2..0x200). */
.Llit_plain_loop:
    srl     $9, $s0, 24
    bnez    $9, 1f
    PADDU   $a0, $a1, $12
    PLW     $11, 17, $sp
    beq     $s2, $11, .Lfail
    xor     $11, $s2, $t8
    lbu     $11, 0($11)
    sll     $s0, $s0, 8
    sll     $s1, $s1, 8
    PADDIU  $s2, $s2, 1
    or      $s1, $s1, $11
1:  lhu     $10, 0($a0)
    srl     $8, $s0, 11
    multu   $8, $10
    mflo    $8
    sltu    $v0, $s1, $8
    beqz    $v0, 2f
    subu    $9, $s0, $8
    move    $s0, $8
    subu    $9, $a3, $10
    srlv    $9, $9, $t9
    addu    $10, $10, $9
    sll     $12, $12, 1
    sltiu   $8, $12, 0x200
    bnez    $8, .Llit_plain_loop
    sh      $10, 0($a0)
    b       .Llit_store
    srl     $12, $12, 1
2:  move    $s0, $9
    subu    $s1, $s1, $8
    srlv    $9, $10, $t9
    subu    $10, $10, $9
    sll     $12, $12, 1
    ori     $12, $12, 2
    sltiu   $8, $12, 0x200
    bnez    $8, .Llit_plain_loop
    sh      $10, 0($a0)
    srl     $12, $12, 1

.Llit_store:
    and     $8, $s5, $14
    PADDU   $8, $s4, $8
    sb      $12, 0($8)
    PADDIU  $s5, $s5, 1
    /* Update state ($s3) after literal: <4->0, <10->s-3, else s-6. */
    move    $9, $s3
    sltiu   $8, $9, 4
    bnez    $8, .Lmain
    move    $s3, $zero
    sltiu   $8, $9, 10
    bnez    $8, .Lmain
    addiu   $s3, $9, -3
    b       .Lmain
    addiu   $s3, $9, -6

/* ---- Match or Repeat ---- */
.Lis_match:
    sll     $8, $s3, 1
    addiu   $8, $8, 384
    bal     .Lrc_bit
    PADDU   $a0, $s6, $8
    bnez    $v0, .Lis_rep
    nop

    /* Ordinary match: rotate rep0..3. */
    PLW     $8, 15, $sp
    PLW     $9, 14, $sp
    PSW     $8, 16, $sp
    PSW     $9, 15, $sp
    PSW     $fp, 14, $sp

    PADDIU  $a1, $s6, 1664          /* LEN_CODER * 2 */
    bal     .Lrc_len
    PLW     $a2, 24, $sp
    PSW     $v0, 25, $sp

    /* state = state < 7 ? 7 : 10 */
    sltiu   $8, $s3, 7
    bnez    $8, 1f
    li      $s3, 7
    li      $s3, 10
1:
    /* slot_raw = rc_tree(POS_SLOT + min(len, 3)*64, 6) */
    sltiu   $8, $v0, 3
    bnez    $8, .Lslot_idx
    move    $9, $v0
    li      $9, 3
.Lslot_idx:
    sll     $9, $9, 7
    addiu   $9, $9, 864
    PADDU   $a1, $s6, $9
    bal     .Lrc_tree
    li      $a2, 6

    /* Handle far-delta relative slots 44..62 when FLAG_FAR_DELTA set. */
    PLW     $15, 20, $sp
    andi    $8, $15, 2
    beqz    $8, .Lslot_plain
    PSW     $zero, 26, $sp
    sltiu   $8, $v0, 44
    bnez    $8, .Lslot_plain
    sltiu   $8, $v0, 63
    beqz    $8, .Lslot_plain
    nop
    addiu   $v0, $v0, -44
    li      $8, 1
    PSW     $8, 26, $sp
.Lslot_plain:
    sltiu   $8, $v0, 4
    bnez    $8, .Ldist_done
    move    $fp, $v0

    srl     $a2, $v0, 1
    addiu   $a2, $a2, -1
    andi    $8, $v0, 1
    ori     $8, $8, 2
    sllv    $fp, $8, $a2

    sltiu   $8, $v0, 14
    beqz    $8, .Ldist_direct
    nop

    subu    $8, $fp, $v0
    addiu   $8, $8, -1
    sll     $8, $8, 1
    addiu   $8, $8, 1376            /* SPEC_POS * 2 */
    bal     .Lrc_tree_rev
    PADDU   $a1, $s6, $8
    b       .Ldist_done
    addu    $fp, $fp, $v0

.Ldist_direct:
    bal     .Lrc_direct
    addiu   $a2, $a2, -4
    sll     $v0, $v0, 4
    addu    $fp, $fp, $v0
    PADDIU  $a1, $s6, 1632          /* ALIGN * 2 */
    bal     .Lrc_tree_rev
    li      $a2, 4
    addu    $fp, $fp, $v0

    addiu   $8, $zero, -1
    beq     $fp, $8, .Lend_marker
    nop

.Ldist_done:
    PLW     $15, 20, $sp
    andi    $8, $15, 2
    beqz    $8, .Lcopy_match
    nop
    PLW     $8, 26, $sp
    beqz    $8, .Lcheck_anchor
    nop
    srl     $8, $fp, 1
    andi    $9, $fp, 1
    subu    $9, $zero, $9
    xor     $8, $8, $9
    sll     $8, $8, 2
    PLW     $9, 18, $sp
    addu    $fp, $9, $8
.Lcheck_anchor:
    PLW     $9, 19, $sp
    sltu    $8, $fp, $9
    bnez    $8, .Lcopy_match
    nop
    b       .Lcopy_match
    PSW     $fp, 18, $sp

/* ---- Repeat match ---- */
.Lis_rep:
    sll     $8, $s3, 1
    addiu   $8, $8, 408             /* IS_REP_G0 * 2 */
    bal     .Lrc_bit
    PADDU   $a0, $s6, $8
    bnez    $v0, .Lrep_g1
    nop

    PLW     $12, 24, $sp
    sll     $8, $s3, 4
    addu    $8, $8, $12
    sll     $8, $8, 1
    addiu   $8, $8, 480             /* IS_REP0_LONG * 2 */
    bal     .Lrc_bit
    PADDU   $a0, $s6, $8
    bnez    $v0, .Lrep_len
    nop

    /* Short rep0 (1 byte): state = state < 7 ? 9 : 11. */
    sltiu   $8, $s3, 7
    bnez    $8, 1f
    li      $s3, 9
    li      $s3, 11
1:  PLW     $14, 22, $sp
    sltu    $8, $fp, $s5
    beqz    $8, .Lfail
    sltu    $8, $14, $fp
    bnez    $8, .Lfail
    PSUBU   $8, $s5, $fp
    PADDIU  $8, $8, -1
    and     $8, $8, $14
    PADDU   $8, $s4, $8
    lbu     $9, 0($8)
    and     $8, $s5, $14
    PADDU   $8, $s4, $8
    sb      $9, 0($8)
    b       .Lmain
    PADDIU  $s5, $s5, 1

.Lrep_g1:
    sll     $8, $s3, 1
    addiu   $8, $8, 432
    bal     .Lrc_bit
    PADDU   $a0, $s6, $8
    bnez    $v0, .Lrep_g2
    PLW     $12, 14, $sp
    b       .Lrep_swap
    nop
.Lrep_g2:
    sll     $8, $s3, 1
    addiu   $8, $8, 456
    bal     .Lrc_bit
    PADDU   $a0, $s6, $8
    bnez    $v0, .Lrep_g3
    PLW     $12, 15, $sp
    b       .Lrep_shift2
    nop
.Lrep_g3:
    PLW     $12, 16, $sp
    PLW     $8, 15, $sp
    PSW     $8, 16, $sp
.Lrep_shift2:
    PLW     $8, 14, $sp
    PSW     $8, 15, $sp
.Lrep_swap:
    PSW     $fp, 14, $sp
    move    $fp, $12

.Lrep_len:
    PADDIU  $a1, $s6, 2692          /* REP_LEN * 2 */
    bal     .Lrc_len
    PLW     $a2, 24, $sp
    PSW     $v0, 25, $sp
    sltiu   $8, $s3, 7
    bnez    $8, .Lcopy_match
    li      $s3, 8
    li      $s3, 11

/* ---- Copy match of (len + 2) bytes at distance rep0 ---- */
.Lcopy_match:
    PLW     $14, 22, $sp
    sltu    $8, $fp, $s5
    beqz    $8, .Lfail
    sltu    $8, $14, $fp
    bnez    $8, .Lfail
    PLW     $12, 25, $sp
    addiu   $12, $12, 2
    PSUBU   $8, $s7, $s5
    sltu    $9, $8, $12
    beqz    $9, 1f
    nop
    move    $12, $8
1:  PADDIU  $8, $14, 1
    bnez    $8, .Lcopy_ring
    nop
    /* Flat RAM fast path (ring_mask == usize::MAX): 5 instructions per byte. */
    PSUBU   $8, $s5, $fp
    PADDIU  $8, $8, -1
    PADDU   $8, $s4, $8
    PADDU   $10, $s4, $s5
    PADDU   $s5, $s5, $12
    PADDU   $11, $10, $12
.Lcopy_flat:
    lbu     $9, 0($8)
    PADDIU  $8, $8, 1
    PADDIU  $10, $10, 1
    bne     $10, $11, .Lcopy_flat
    sb      $9, -1($10)
    b       .Lmain
    nop
.Lcopy_ring:
    PSUBU   $8, $s5, $fp
    PADDIU  $8, $8, -1
    and     $8, $8, $14
    PADDU   $8, $s4, $8
    lbu     $9, 0($8)
    and     $8, $s5, $14
    PADDU   $8, $s4, $8
    sb      $9, 0($8)
    addiu   $12, $12, -1
    bnez    $12, .Lcopy_ring
    PADDIU  $s5, $s5, 1
    b       .Lmain
    nop

.Lend_marker:
    bne     $s5, $s7, .Lfail
    nop
.Lok:
    b       .Lret
    move    $v0, $zero
.Lfail:
    addiu   $v0, $zero, -1
.Lret:
    PLW     $s0, 4, $sp
    PLW     $s1, 5, $sp
    PLW     $s2, 6, $sp
    PLW     $s3, 7, $sp
    PLW     $s4, 8, $sp
    PLW     $s5, 9, $sp
    PLW     $s6, 10, $sp
    PLW     $s7, 11, $sp
    PLW     $fp, 12, $sp
    PLW     $ra, 13, $sp
    jr      $ra
    PADDIU  $sp, $sp, FRAME

/* ---- Leaf subroutines (zero stack traffic, preserve $a1/$a2/$12-$15/$v1) ---- */

.Lread_byte:
    PLW     $11, 17, $sp
    beq     $s2, $11, .Lfail
    xor     $8, $s2, $t8
    lbu     $v0, 0($8)
    jr      $ra
    PADDIU  $s2, $s2, 1

/* Decode one range-coded bit at prob pointer $a0 -> $v0 (0 or 1). Expects $a3 == 2048. */
.Lrc_bit:
    srl     $9, $s0, 24
    bnez    $9, 1f
    lhu     $10, 0($a0)
    PLW     $11, 17, $sp
    beq     $s2, $11, .Lfail
    xor     $11, $s2, $t8
    lbu     $11, 0($11)
    sll     $s0, $s0, 8
    sll     $s1, $s1, 8
    PADDIU  $s2, $s2, 1
    or      $s1, $s1, $11
1:  srl     $8, $s0, 11
    multu   $8, $10
    mflo    $8
    sltu    $v0, $s1, $8
    beqz    $v0, 2f
    subu    $9, $s0, $8
    move    $s0, $8
    subu    $9, $a3, $10
    srlv    $9, $9, $t9
    addu    $10, $10, $9
    sh      $10, 0($a0)
    jr      $ra
    move    $v0, $zero
2:  move    $s0, $9
    subu    $s1, $s1, $8
    srlv    $9, $10, $t9
    subu    $10, $10, $9
    sh      $10, 0($a0)
    jr      $ra
    li      $v0, 1

/* Decode $a2 direct bits -> $v0. */
.Lrc_direct:
    move    $v0, $zero
1:  beqz    $a2, 3f
    srl     $9, $s0, 24
    bnez    $9, 2f
    nop
    PLW     $11, 17, $sp
    beq     $s2, $11, .Lfail
    xor     $11, $s2, $t8
    lbu     $11, 0($11)
    sll     $s0, $s0, 8
    sll     $s1, $s1, 8
    PADDIU  $s2, $s2, 1
    or      $s1, $s1, $11
2:  srl     $s0, $s0, 1
    subu    $s1, $s1, $s0
    sra     $8, $s1, 31
    and     $9, $s0, $8
    addu    $s1, $s1, $9
    sll     $v0, $v0, 1
    addu    $v0, $v0, $8
    addiu   $a2, $a2, -1
    b       1b
    addiu   $v0, $v0, 1
3:  jr      $ra
    nop

/* Inlined MSB-first tree of $a2 bits at prob base $a1 -> $v0 ($12 = m*2). */
.Lrc_tree:
    li      $12, 2
    move    $13, $a2
1:  srl     $9, $s0, 24
    bnez    $9, 2f
    PADDU   $a0, $a1, $12
    PLW     $11, 17, $sp
    beq     $s2, $11, .Lfail
    xor     $11, $s2, $t8
    lbu     $11, 0($11)
    sll     $s0, $s0, 8
    sll     $s1, $s1, 8
    PADDIU  $s2, $s2, 1
    or      $s1, $s1, $11
2:  lhu     $10, 0($a0)
    srl     $8, $s0, 11
    multu   $8, $10
    mflo    $8
    sltu    $v0, $s1, $8
    beqz    $v0, 3f
    subu    $9, $s0, $8
    move    $s0, $8
    subu    $9, $a3, $10
    srlv    $9, $9, $t9
    addu    $10, $10, $9
    sll     $12, $12, 1
    addiu   $13, $13, -1
    bnez    $13, 1b
    sh      $10, 0($a0)
    b       4f
    srl     $12, $12, 1
3:  move    $s0, $9
    subu    $s1, $s1, $8
    srlv    $9, $10, $t9
    subu    $10, $10, $9
    sll     $12, $12, 1
    ori     $12, $12, 2
    addiu   $13, $13, -1
    bnez    $13, 1b
    sh      $10, 0($a0)
    srl     $12, $12, 1
4:  li      $8, 1
    sllv    $8, $8, $a2
    jr      $ra
    subu    $v0, $12, $8

/* Inlined LSB-first tree of $a2 bits at prob base $a1 -> $v0 ($12 = m*2, $13 = sym, $15 = bitmask). */
.Lrc_tree_rev:
    li      $12, 2
    move    $13, $zero
    li      $15, 1
    move    $14, $a2
1:  srl     $9, $s0, 24
    bnez    $9, 2f
    PADDU   $a0, $a1, $12
    PLW     $11, 17, $sp
    beq     $s2, $11, .Lfail
    xor     $11, $s2, $t8
    lbu     $11, 0($11)
    sll     $s0, $s0, 8
    sll     $s1, $s1, 8
    PADDIU  $s2, $s2, 1
    or      $s1, $s1, $11
2:  lhu     $10, 0($a0)
    srl     $8, $s0, 11
    multu   $8, $10
    mflo    $8
    sltu    $v0, $s1, $8
    beqz    $v0, 3f
    subu    $9, $s0, $8
    move    $s0, $8
    subu    $9, $a3, $10
    srlv    $9, $9, $t9
    addu    $10, $10, $9
    sll     $12, $12, 1
    sll     $15, $15, 1
    addiu   $14, $14, -1
    bnez    $14, 1b
    sh      $10, 0($a0)
    jr      $ra
    move    $v0, $13
3:  move    $s0, $9
    subu    $s1, $s1, $8
    srlv    $9, $10, $t9
    subu    $10, $10, $9
    or      $13, $13, $15
    sll     $12, $12, 1
    ori     $12, $12, 2
    sll     $15, $15, 1
    addiu   $14, $14, -1
    bnez    $14, 1b
    sh      $10, 0($a0)
    jr      $ra
    move    $v0, $13

/* Decode match length minus 2 at prob base $a1, pos_state $a2 -> $v0. */
.Lrc_len:
    move    $v1, $ra
    bal     .Lrc_bit
    move    $a0, $a1
    bnez    $v0, 1f
    sll     $8, $a2, 4
    addiu   $8, $8, 4
    PADDU   $a1, $a1, $8
    bal     .Lrc_tree
    li      $a2, 3
    jr      $v1
    nop
1:  bal     .Lrc_bit
    PADDIU  $a0, $a1, 2
    bnez    $v0, 2f
    sll     $8, $a2, 4
    addiu   $8, $8, 260
    PADDU   $a1, $a1, $8
    bal     .Lrc_tree
    li      $a2, 3
    jr      $v1
    addiu   $v0, $v0, 8
2:  PADDIU  $a1, $a1, 516
    bal     .Lrc_tree
    li      $a2, 8
    jr      $v1
    addiu   $v0, $v0, 16

/* ---- Shared JBIG 10-pixel 2D-context 1-bit bitmap decoder ---- */
.if ENABLE_JBIG
.globl shjp_jbig_mips
shjp_jbig_mips:
    PADDIU  $sp, $sp, -FRAME
    PSW     $s0, 4, $sp
    PSW     $s1, 5, $sp
    PSW     $s2, 6, $sp
    PSW     $s3, 7, $sp
    PSW     $s4, 8, $sp
    PSW     $s5, 9, $sp
    PSW     $s6, 10, $sp
    PSW     $s7, 11, $sp
    PSW     $fp, 12, $sp
    PSW     $ra, 13, $sp

    PLW     $s2, 0, $a0             /* in_ptr */
    PLW     $11, 1, $a0             /* in_end */
    PLW     $t8, 2, $a0             /* lane_xor */
    PLW     $s4, 3, $a0             /* out_ptr */
    PLW     $s5, 4, $a0             /* width */
    PLW     $s7, 5, $a0             /* height */
    PLW     $fp, 6, $a0             /* row_bytes */
    PLW     $t9, 7, $a0             /* rate */
    PLW     $s6, 8, $a0             /* probs */
    PSW     $11, 17, $sp

    beqz    $s5, .Lfail
    nop
    beqz    $s7, .Lfail
    sll     $8, $fp, 3
    sltu    $8, $8, $s5
    bnez    $8, .Lfail
    andi    $8, $s6, 1
    bnez    $8, .Lfail
    PADDIU  $8, $s2, 5
    sltu    $8, $11, $8
    bnez    $8, .Lfail
    nop

    move    $8, $s6
    li      $9, 1024
    li      $10, 1024
.Ljbig_pinit:
    sh      $9, 0($8)
    addiu   $10, $10, -1
    bnez    $10, .Ljbig_pinit
    PADDIU  $8, $8, 2

    li      $a3, 2048
    addiu   $s0, $zero, -1
    move    $s1, $zero
    li      $12, 5
.Ljbig_cinit:
    bal     .Lread_byte
    nop
    sll     $s1, $s1, 8
    addiu   $12, $12, -1
    bnez    $12, .Ljbig_cinit
    or      $s1, $s1, $v0

    move    $12, $zero
    move    $13, $s4
.Ljbig_row:
    beq     $12, $s7, .Lok
    move    $8, $zero
.Ljbig_zero:
    PADDU   $9, $13, $8
    sb      $zero, 0($9)
    addiu   $8, $8, 1
    bne     $8, $fp, .Ljbig_zero
    nop

    move    $14, $zero
.Ljbig_col:
    beq     $14, $s5, .Ljbig_next_row
    move    $15, $zero

    sltiu   $8, $12, 2
    bnez    $8, .Ljbig_ym1
    PSUBU   $a1, $13, $fp
    PSUBU   $a1, $a1, $fp
    addiu   $a2, $14, -1
    bal     .Ljbig_px
    nop
    sll     $v0, $v0, 9
    or      $15, $15, $v0
    bal     .Ljbig_px
    move    $a2, $14
    sll     $v0, $v0, 8
    or      $15, $15, $v0
    bal     .Ljbig_px
    addiu   $a2, $14, 1
    sll     $v0, $v0, 7
    or      $15, $15, $v0

.Ljbig_ym1:
    beqz    $12, .Ljbig_y0
    PSUBU   $a1, $13, $fp
    addiu   $a2, $14, -2
    bal     .Ljbig_px
    nop
    sll     $v0, $v0, 6
    or      $15, $15, $v0
    bal     .Ljbig_px
    addiu   $a2, $14, -1
    sll     $v0, $v0, 5
    or      $15, $15, $v0
    bal     .Ljbig_px
    move    $a2, $14
    sll     $v0, $v0, 4
    or      $15, $15, $v0
    bal     .Ljbig_px
    addiu   $a2, $14, 1
    sll     $v0, $v0, 3
    or      $15, $15, $v0
    bal     .Ljbig_px
    addiu   $a2, $14, 2
    sll     $v0, $v0, 2
    or      $15, $15, $v0

.Ljbig_y0:
    move    $a1, $13
    bal     .Ljbig_px
    addiu   $a2, $14, -2
    sll     $v0, $v0, 1
    or      $15, $15, $v0
    bal     .Ljbig_px
    addiu   $a2, $14, -1
    or      $15, $15, $v0

    sll     $8, $15, 1
    bal     .Lrc_bit
    PADDU   $a0, $s6, $8
    beqz    $v0, .Ljbig_next_col
    srl     $8, $14, 3
    PADDU   $8, $13, $8
    lbu     $9, 0($8)
    andi    $10, $14, 7
    li      $11, 7
    subu    $10, $11, $10
    li      $11, 1
    sllv    $11, $11, $10
    or      $9, $9, $11
    sb      $9, 0($8)
.Ljbig_next_col:
    b       .Ljbig_col
    addiu   $14, $14, 1

.Ljbig_next_row:
    addiu   $12, $12, 1
    b       .Ljbig_row
    PADDU   $13, $13, $fp

.Ljbig_px:
    bltz    $a2, 1f
    move    $v0, $zero
    sltu    $8, $a2, $s5
    beqz    $8, 1f
    srl     $8, $a2, 3
    PADDU   $8, $a1, $8
    lbu     $9, 0($8)
    andi    $10, $a2, 7
    li      $11, 7
    subu    $10, $11, $10
    srlv    $v0, $9, $10
    andi    $v0, $v0, 1
1:  jr      $ra
    nop
.endif

/* ---- Shared sign-reflected 4-bit ADPCM chime decoder ---- */
.if ENABLE_CHIME
.globl shjp_chime_mips
shjp_chime_mips:
    PADDIU  $sp, $sp, -FRAME
    PSW     $s0, 4, $sp
    PSW     $s1, 5, $sp
    PSW     $s2, 6, $sp
    PSW     $s3, 7, $sp
    PSW     $s4, 8, $sp
    PSW     $s5, 9, $sp
    PSW     $s6, 10, $sp
    PSW     $s7, 11, $sp
    PSW     $fp, 12, $sp
    PSW     $ra, 13, $sp

    PLW     $s2, 0, $a0             /* in_ptr */
    PLW     $11, 1, $a0             /* in_end */
    PLW     $t8, 2, $a0             /* lane_xor */
    PLW     $s4, 3, $a0             /* out_ptr */
    PLW     $s7, 4, $a0             /* len */
    PLW     $s6, 5, $a0             /* probs */
    PSW     $11, 17, $sp

    andi    $8, $s6, 1
    bnez    $8, .Lfail
    PADDIU  $8, $s2, 5
    sltu    $8, $11, $8
    bnez    $8, .Lfail
    nop

    move    $8, $s6
    li      $9, 1024
    li      $10, 4096
.Lchime_pinit:
    sh      $9, 0($8)
    addiu   $10, $10, -1
    bnez    $10, .Lchime_pinit
    PADDIU  $8, $8, 2

    addiu   $s0, $zero, -1
    move    $s1, $zero
    li      $12, 5
.Lchime_cinit:
    bal     .Lread_byte
    nop
    sll     $s1, $s1, 8
    addiu   $12, $12, -1
    bnez    $12, .Lchime_cinit
    or      $s1, $s1, $v0

    li      $a3, 2048
    move    $s5, $zero
    move    $fp, $zero
.Lchime_byte:
    beq     $s5, $s7, .Lok
    li      $12, 2
.Lchime_nib:
    andi    $13, $fp, 8
    beqz    $13, 1f
    move    $8, $fp
    xori    $8, $8, 0x8888
1:  andi    $9, $8, 7
    srl     $10, $8, 1
    andi    $10, $10, 120
    or      $14, $9, $10
    ori     $15, $9, 128
    srl     $10, $8, 3
    andi    $10, $10, 24
    or      $15, $15, $10
    srl     $10, $8, 6
    andi    $10, $10, 32
    or      $15, $15, $10
    srl     $10, $8, 9
    andi    $10, $10, 64
    or      $15, $15, $10

    sll     $14, $14, 5
    sll     $15, $15, 5
    PADDU   $a1, $s6, $14
    PADDU   $a2, $s6, $15
    li      $v1, 1

.Lchime_bit:
    srl     $9, $s0, 24
    bnez    $9, 2f
    sll     $t9, $v1, 1
    PLW     $11, 17, $sp
    beq     $s2, $11, .Lfail
    xor     $11, $s2, $t8
    lbu     $11, 0($11)
    sll     $s0, $s0, 8
    sll     $s1, $s1, 8
    PADDIU  $s2, $s2, 1
    or      $s1, $s1, $11
2:  PADDU   $14, $a1, $t9
    PADDU   $15, $a2, $t9
    lhu     $10, 0($14)
    lhu     $11, 0($15)
    addu    $8, $10, $11
    srl     $8, $8, 1
    srl     $9, $s0, 11
    multu   $9, $8
    mflo    $8
    sltu    $v0, $s1, $8
    beqz    $v0, 3f
    subu    $9, $s0, $8
    move    $s0, $8
    subu    $9, $a3, $10
    srl     $9, $9, 5
    addu    $10, $10, $9
    sh      $10, 0($14)
    subu    $9, $a3, $11
    srl     $9, $9, 5
    addu    $11, $11, $9
    sh      $11, 0($15)
    b       4f
    sll     $v1, $v1, 1
3:  move    $s0, $9
    subu    $s1, $s1, $8
    srl     $9, $10, 5
    subu    $10, $10, $9
    sh      $10, 0($14)
    srl     $9, $11, 5
    subu    $11, $11, $9
    sh      $11, 0($15)
    sll     $v1, $v1, 1
    ori     $v1, $v1, 1
4:  sltiu   $8, $v1, 16
    bnez    $8, .Lchime_bit
    nop

    andi    $8, $v1, 15
    xor     $8, $8, $13
    sll     $fp, $fp, 4
    or      $fp, $fp, $8
    andi    $fp, $fp, 0xffff
    addiu   $12, $12, -1
    bnez    $12, .Lchime_nib
    nop

    PADDU   $8, $s4, $s5
    lbu     $9, 0($8)
    xor     $9, $9, $fp
    sb      $9, 0($8)
    b       .Lchime_byte
    PADDIU  $s5, $s5, 1
.endif
