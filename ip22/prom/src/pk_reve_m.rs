//! Rev E work package m: the 11 functions of `pk_m.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

use crate::hw::rd32;

/// Stores 1 at `0xbfb95014`, then 0x20 at the eight words `0xbfb81000 + 0x2000 * n` (n 0 to 7).
#[unsafe(export_name = "rb_fn_00ab4")]
#[unsafe(link_section = ".text.fn_00ab4")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_bridge_channels() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t0, 0xbfb9",
        "ori $t0, $t0, 0x5014",
        "addiu $t1, $zero, 1",
        "sw $t1, 0($t0)",
        "lui $t0, 0xbfb8",
        "ori $t0, $t0, 0x1000",
        "addiu $t1, $zero, 32",
        "sw $t1, 0($t0)",
        "lui $t0, 0xbfb8",
        "ori $t0, $t0, 0x3000",
        "sw $t1, 0($t0)",
        "lui $t0, 0xbfb8",
        "ori $t0, $t0, 0x5000",
        "sw $t1, 0($t0)",
        "lui $t0, 0xbfb8",
        "ori $t0, $t0, 0x7000",
        "sw $t1, 0($t0)",
        "lui $t0, 0xbfb8",
        "ori $t0, $t0, 0x9000",
        "sw $t1, 0($t0)",
        "lui $t0, 0xbfb8",
        "ori $t0, $t0, 0xb000",
        "sw $t1, 0($t0)",
        "lui $t0, 0xbfb8",
        "ori $t0, $t0, 0xd000",
        "sw $t1, 0($t0)",
        "lui $t0, 0xbfb8",
        "ori $t0, $t0, 0xf000",
        "jr $ra",
        "sw $t1, 0($t0)",
    )
}

/// 1 when bit 0 of the register at `0xbfbd9858` is clear, else 0.
#[unsafe(export_name = "rb_fn_0b710")]
#[unsafe(link_section = ".text.fn_0b710")]
#[inline(never)]
pub unsafe extern "C" fn pbus_bit_clear() -> u32 {
    unsafe { (rd32(0xbfbd_9858) & 1 == 0) as u32 }
}

/// Calls `fn_0c320` and `fn_0d968`, then fills the one 512-byte record at `0xa8740e48`: a run of consecutive words from `0xf100` (the fields at +4 to +32, +40, +80 and +84), 0 at +52 and +76, `0xad_acab` at +0, its index at +44 and +48, `0xbeef` at +56 and a 736-byte slot's address at +72; when the record's index equals `fn_0c320`'s result, +64 and +68 take the pair at `0xa8740e44` and `0xa8740e40` and +36 is 0, else they start the run and +36 is -1.
#[unsafe(export_name = "rb_fn_0d840")]
#[unsafe(link_section = ".text.fn_0d840")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_channel_table() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -80",
        "sw $ra, 28($sp)",
        "jal fn_0c320",
        "sw $s0, 24($sp)",
        "jal fn_0d968",
        "sw $v0, 36($sp)",
        "lui $v1, 0xa874",
        "lui $a3, 0xa874",
        "lui $t5, 0xad",
        "lui $t3, 0xa874",
        "lui $t2, 0xa874",
        "lw $t0, 36($sp)",
        "addiu $t2, $t2, 3648",
        "addiu $t3, $t3, 3652",
        "ori $t5, $t5, 0xacab",
        "addiu $a3, $a3, 4168",
        "addiu $v1, $v1, 3656",
        "or $a0, $zero, $zero",
        "addiu $s0, $zero, -1",
        "addiu $ra, $zero, 1",
        "ori $t4, $zero, 0xbeef",
        "ori $t1, $zero, 0xf100",
        "1:",
        "sll $a2, $a0, 0x10",
        "sw $a0, 44($v1)",
        "addu $a1, $a2, $t1",
        "sw $a0, 48($v1)",
        "bne $a0, $t0, 2f",
        "or $v0, $a1, $zero",
        "lw $t6, 0($t2)",
        "lw $t7, 0($t3)",
        "sw $zero, 36($v1)",
        "sw $t6, 68($v1)",
        "beq $zero, $zero, 3f",
        "sw $t7, 64($v1)",
        "2:",
        "addiu $v0, $a1, 1",
        "sw $v0, 64($v1)",
        "sw $a1, 68($v1)",
        "addiu $v0, $v0, 1",
        "sw $s0, 36($v1)",
        "3:",
        "sw $v0, 4($v1)",
        "addiu $v0, $v0, 1",
        "sw $v0, 8($v1)",
        "addiu $v0, $v0, 1",
        "sw $v0, 12($v1)",
        "addiu $v0, $v0, 1",
        "sw $v0, 16($v1)",
        "addiu $v0, $v0, 1",
        "sw $v0, 20($v1)",
        "addiu $v0, $v0, 1",
        "sw $v0, 24($v1)",
        "addiu $v0, $v0, 1",
        "sw $v0, 28($v1)",
        "addiu $v0, $v0, 1",
        "sw $v0, 32($v1)",
        "addiu $v0, $v0, 1",
        "sw $v0, 40($v1)",
        "addiu $v0, $v0, 1",
        "sw $v0, 84($v1)",
        "addiu $v0, $v0, 1",
        "sw $v0, 80($v1)",
        "sw $zero, 52($v1)",
        "addu $t8, $a2, $t4",
        "addiu $a0, $a0, 1",
        "sw $a3, 72($v1)",
        "sw $t8, 56($v1)",
        "addiu $a3, $a3, 736",
        "addiu $v1, $v1, 512",
        "sw $zero, -436($v1)",
        "bne $a0, $ra, 1b",
        "sw $t5, -512($v1)",
        "lw $ra, 28($sp)",
        "lw $s0, 24($sp)",
        "jr $ra",
        "addiu $sp, $sp, 80",
    )
}

/// `(h, p, mode)`: 4 unless `r = fn_0d48c(h)` has `r[44]` set; mode 0 sets and mode 1 adds the 64-bit pair at `p` to the pair `r[20..28]`, kept only when the high word is not negative; any other mode returns 7. On success the pair now held is stored back at `p` and 0 returned.
#[unsafe(export_name = "rb_fn_10c68")]
#[unsafe(link_section = ".text.fn_10c68")]
#[unsafe(naked)]
pub unsafe extern "C" fn adjust_counter() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -48",
        "sw $ra, 20($sp)",
        "sw $a2, 56($sp)",
        "jal fn_0d48c",
        "sw $a1, 52($sp)",
        "lw $v1, 56($sp)",
        "lw $a1, 52($sp)",
        "beq $v0, $zero, 1f",
        "or $a3, $v0, $zero",
        "lw $t6, 44($v0)",
        "nop",
        "bne $t6, $zero, 2f",
        "nop",
        "1:",
        "beq $zero, $zero, 7f",
        "addiu $v0, $zero, 4",
        "2:",
        "beq $v1, $zero, 3f",
        "addiu $at, $zero, 1",
        "beq $v1, $at, 4f",
        "addiu $a0, $a3, 20",
        "beq $zero, $zero, 7f",
        "addiu $v0, $zero, 7",
        "3:",
        "lw $v1, 0($a1)",
        "lw $a0, 4($a1)",
        "beq $zero, $zero, 5f",
        "nop",
        "4:",
        "addiu $a2, $sp, 28",
        "sw $a1, 52($sp)",
        "jal fn_4cbd0",
        "sw $a3, 44($sp)",
        "lw $a1, 52($sp)",
        "lw $a3, 44($sp)",
        "lw $v1, 28($sp)",
        "lw $a0, 32($sp)",
        "beq $zero, $zero, 5f",
        "nop",
        "beq $zero, $zero, 7f",
        "addiu $v0, $zero, 7",
        "5:",
        "bltz $v1, 6f",
        "nop",
        "sw $v1, 20($a3)",
        "sw $a0, 24($a3)",
        "6:",
        "lw $t7, 20($a3)",
        "or $v0, $zero, $zero",
        "sw $t7, 0($a1)",
        "lw $t8, 24($a3)",
        "nop",
        "sw $t8, 4($a1)",
        "7:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 48",
        "jr $ra",
        "nop",
    )
}

/// `(h)`: 4 unless `r = fn_0d48c(h)` has bit 0 of `r[44]`, 9 when bit 10 is set; calls `fn_0d314`, then runs `r[88]` (command 6 at `r + 56`) or, without it, `r[48](r[52])` after storing the block number at `r[28]`; returns 0 when that returned 0, else `r[32]`.
#[unsafe(export_name = "rb_fn_10ee0")]
#[unsafe(link_section = ".text.fn_10ee0")]
#[unsafe(naked)]
pub unsafe extern "C" fn start_write_request() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 28($sp)",
        "jal fn_0d48c",
        "sw $s0, 24($sp)",
        "beq $v0, $zero, 1f",
        "or $s0, $v0, $zero",
        "lw $v1, 44($v0)",
        "nop",
        "andi $t6, $v1, 0x1",
        "bne $t6, $zero, 2f",
        "andi $t7, $v1, 0x400",
        "1:",
        "beq $zero, $zero, 7f",
        "addiu $v0, $zero, 4",
        "2:",
        "beq $t7, $zero, 3f",
        "nop",
        "beq $zero, $zero, 7f",
        "addiu $v0, $zero, 9",
        "3:",
        "jal fn_0d314",
        "nop",
        "lw $v0, 88($s0)",
        "addiu $t9, $zero, 6",
        "beq $v0, $zero, 4f",
        "or $a1, $s0, $zero",
        "addiu $t8, $zero, 6",
        "sw $t8, 56($s0)",
        "jalr $v0",
        "addiu $a0, $s0, 56",
        "beq $zero, $zero, 5f",
        "nop",
        "4:",
        "lw $t0, 24($s0)",
        "lw $t2, 20($s0)",
        "sw $t9, 0($s0)",
        "lw $t9, 48($s0)",
        "srl $t1, $t0, 0x9",
        "sll $t3, $t2, 0x17",
        "addu $t4, $t1, $t3",
        "lw $a0, 52($s0)",
        "jalr $t9",
        "sw $t4, 28($s0)",
        "5:",
        "beq $v0, $zero, 6f",
        "or $v1, $zero, $zero",
        "lw $v1, 32($s0)",
        "beq $zero, $zero, 7f",
        "or $v0, $v1, $zero",
        "6:",
        "or $v0, $v1, $zero",
        "7:",
        "lw $ra, 28($sp)",
        "lw $s0, 24($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// `(p)`: the word at `0xa87416e0` for a null `p`; else `p[16]` when `p[12]` is 0x4b45565e and 0 when not.
#[unsafe(export_name = "rb_fn_11160")]
#[unsafe(link_section = ".text.fn_11160")]
#[inline(never)]
pub unsafe extern "C" fn record_value(p: u32) -> u32 {
    unsafe {
        if p == 0 {
            rd32(0xa874_16e0)
        } else if rd32(p + 12) != 0x4b45_565e {
            0
        } else {
            rd32(p + 16)
        }
    }
}

/// Loads 1 into `a2`, 0x68400 into `at` and the upper halves of the byte patterns 0x1f1f1f1f to 0x5b5b5b5b into `a3`, `t0`, `t1`, `t2` and `t3` (three words kept as data finish the last three), stores 1 at `a1[54]` and runs on into `fn_1a648`.
#[unsafe(export_name = "rb_fn_1a610")]
#[unsafe(link_section = ".text.fn_1a610")]
#[unsafe(naked)]
pub unsafe extern "C" fn load_constants() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0x6",
        "addiu $a2, $zero, 1",
        "ori $at, $at, 0x8400",
        "lui $t3, 0x5b5b",
        "lui $t2, 0x4c4c",
        "lui $t1, 0x3d3d",
        "lui $t0, 0x2e2e",
        "lui $a3, 0x1f1f",
        "sb $a2, 54($a1)",
        "ori $a3, $a3, 0x1f1f",
        "ori $t0, $t0, 0x2e2e",
    )
}

/// `(base)`: stores 0x846381 and 0x846393 at `base + 568` with a zero byte at +579 between, then 256 words `n << 24 | n << 16 | n << 8` at `base + 576`; before every sixteenth waits for bit 4 of `base[4924]` to clear. Returns 256.
#[unsafe(export_name = "rb_fn_1ca78")]
#[unsafe(link_section = ".text.fn_1ca78")]
#[unsafe(naked)]
pub unsafe extern "C" fn load_gray_ramp() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t6, 0x84",
        "ori $t6, $t6, 0x6381",
        "sw $t6, 568($a0)",
        "lui $t7, 0x84",
        "ori $t7, $t7, 0x6393",
        "sb $zero, 579($a0)",
        "sw $t7, 568($a0)",
        "or $v0, $zero, $zero",
        "addiu $a1, $zero, 256",
        "addiu $v1, $zero, 15",
        "1:",
        "andi $t8, $v0, 0xf",
        "bne $v1, $t8, 3f",
        "sll $t3, $v0, 0x18",
        "lw $t9, 4924($a0)",
        "nop",
        "andi $t0, $t9, 0x10",
        "beq $t0, $zero, 4f",
        "sll $t4, $v0, 0x10",
        "2:",
        "lw $t1, 4924($a0)",
        "nop",
        "andi $t2, $t1, 0x10",
        "bne $t2, $zero, 2b",
        "nop",
        "3:",
        "sll $t4, $v0, 0x10",
        "4:",
        "sll $t6, $v0, 0x8",
        "or $t5, $t3, $t4",
        "addiu $v0, $v0, 1",
        "or $t7, $t5, $t6",
        "bne $v0, $a1, 1b",
        "sw $t7, 576($a0)",
        "jr $ra",
        "nop",
    )
}

/// `(base, p, v, n)`: waits for bit 4 of `base[4924]` to clear, stores 0x84100b at +568, `(v & 0xffff) << 8 | 0x7000000` at +576 and 0x841032 at +568, then `n` halfwords from `p` at `base + 578`, waiting as above before every sixteenth. Returns `n`, or 0 for none.
#[unsafe(export_name = "rb_fn_1cd44")]
#[unsafe(link_section = ".text.fn_1cd44")]
#[unsafe(naked)]
pub unsafe extern "C" fn load_halfwords() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lw $t6, 4924($a0)",
        "lui $t0, 0x84",
        "andi $t7, $t6, 0x10",
        "beq $t7, $zero, 2f",
        "ori $t0, $t0, 0x100b",
        "1:",
        "lw $t8, 4924($a0)",
        "nop",
        "andi $t9, $t8, 0x10",
        "bne $t9, $zero, 1b",
        "nop",
        "2:",
        "andi $t1, $a2, 0xffff",
        "sll $t2, $t1, 0x8",
        "lui $at, 0x700",
        "or $t3, $t2, $at",
        "sw $t0, 568($a0)",
        "lui $t4, 0x84",
        "ori $t4, $t4, 0x1032",
        "sw $t3, 576($a0)",
        "sw $t4, 568($a0)",
        "beq $a3, $zero, 6f",
        "or $v0, $zero, $zero",
        "or $v1, $a1, $zero",
        "addiu $a1, $zero, 15",
        "3:",
        "andi $t5, $v0, 0xf",
        "bne $a1, $t5, 5f",
        "addiu $v0, $v0, 1",
        "lw $t6, 4924($a0)",
        "nop",
        "andi $t7, $t6, 0x10",
        "beq $t7, $zero, 5f",
        "nop",
        "4:",
        "lw $t8, 4924($a0)",
        "nop",
        "andi $t9, $t8, 0x10",
        "bne $t9, $zero, 4b",
        "nop",
        "5:",
        "lhu $t0, 0($v1)",
        "sltu $at, $v0, $a3",
        "addiu $v1, $v1, 2",
        "bne $at, $zero, 3b",
        "sh $t0, 578($a0)",
        "6:",
        "jr $ra",
        "nop",
    )
}

/// `(c)`: 0 for `c & 0xff` of 176 or more; 10 below 26, 11 below 39, 12 below 50; else `(c + 24) / 25` of the byte, clipped to 8 bits.
#[unsafe(export_name = "rb_fn_210bc")]
#[unsafe(link_section = ".text.fn_210bc")]
#[unsafe(naked)]
pub unsafe extern "C" fn level_for_code() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "andi $v0, $a0, 0xff",
        "slti $at, $v0, 176",
        "bne $at, $zero, 1f",
        "sw $a0, 0($sp)",
        "jr $ra",
        "or $v0, $zero, $zero",
        "1:",
        "slti $at, $v0, 50",
        "beq $at, $zero, 4f",
        "addiu $v1, $v0, 24",
        "slti $at, $v0, 26",
        "beq $at, $zero, 2f",
        "slti $at, $v0, 39",
        "jr $ra",
        "addiu $v0, $zero, 10",
        "slti $at, $v0, 39",
        "2:",
        "beq $at, $zero, 3f",
        "nop",
        "jr $ra",
        "addiu $v0, $zero, 11",
        "3:",
        "jr $ra",
        "addiu $v0, $zero, 12",
        "4:",
        "addiu $at, $zero, 25",
        "div $zero, $v1, $at",
        "mflo $t7",
        "andi $v1, $t7, 0xff",
        "nop",
        "jr $ra",
        "or $v0, $v1, $zero",
    )
}

/// `(p, v)`: writes the index/data pairs (21, `p[12][36]`), (16, `v`) and (24, 8) as bytes through the pointers at `p[328]` and `p[332]`.
#[unsafe(export_name = "rb_fn_21cb8")]
#[unsafe(link_section = ".text.fn_21cb8")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_index_pair() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sw $a1, 4($sp)",
        "lw $t8, 328($a0)",
        "addiu $t7, $zero, 21",
        "sb $t7, 0($t8)",
        "lw $t9, 12($a0)",
        "lw $t1, 332($a0)",
        "lbu $t0, 36($t9)",
        "addiu $t2, $zero, 16",
        "sb $t0, 0($t1)",
        "lw $t3, 328($a0)",
        "or $t6, $a1, $zero",
        "sb $t2, 0($t3)",
        "lw $t4, 332($a0)",
        "or $a1, $t6, $zero",
        "sb $a1, 0($t4)",
        "lw $t6, 328($a0)",
        "addiu $t5, $zero, 24",
        "sb $t5, 0($t6)",
        "lw $t8, 332($a0)",
        "addiu $t7, $zero, 8",
        "jr $ra",
        "sb $t7, 0($t8)",
    )
}
