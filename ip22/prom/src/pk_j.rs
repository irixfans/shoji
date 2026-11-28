//! Work package j: the next small routines of slice 2 (docs/research/specs/spec-ip24prom-j.md).
//! Rust only where it keeps SGI's call offsets and frame words (ip22/prom/README.md); the rest is SGI's own instructions in `naked_asm`.

use core::arch::naked_asm;

use crate::hw::{rd16, rd32, rd8, wr32};

unsafe extern "C" {
    fn fn_2c204(p: u32) -> u32;
    fn fn_0c778(p: u32);
    fn fn_0ae68(n: u32) -> u32;
    fn fn_0afe4() -> u32;
}

/// Returns 1 when the word at `0xa8747708` points to a record whose byte at +88 is 3, else 0.
#[unsafe(export_name = "rb_fn_3ee0c")]
#[unsafe(link_section = ".text.fn_3ee0c")]
#[inline(never)]
pub unsafe extern "C" fn record_state_is_3() -> u32 {
    let p = unsafe { rd32(0xa874_7708) };
    if p == 0 { 0 } else { (unsafe { rd8(p + 88) } == 3) as u32 }
}

/// `(p)`: 1 when the six halfwords at `p + 836` are all zero, else 0.
#[unsafe(export_name = "rb_fn_2478c")]
#[unsafe(link_section = ".text.fn_2478c")]
#[inline(never)]
pub unsafe extern "C" fn halfwords_clear(p: u32) -> u32 {
    let mut i = 0;
    while i < 6 {
        if unsafe { rd16(p + 836 + 2 * i) } != 0 {
            return 0;
        }
        i += 1;
    }
    1
}

/// `(n)`: 16 bits of the memory controller's word at `0xbfa000c4` (`n` below 2) or `0xbfa000cc`: the high half when `n` is even, the low half when odd.
#[unsafe(export_name = "rb_fn_0ae68")]
#[unsafe(link_section = ".text.fn_0ae68")]
#[inline(never)]
pub unsafe extern "C" fn controller_half(n: u32) -> u32 {
    let r = unsafe { if (n as i32) < 2 { rd32(0xbfa0_00c4) } else { rd32(0xbfa0_00cc) } };
    (r >> (((!n) & 1) << 4)) & 0xffff
}

/// Adds 1 to the word at `0xa8740e38`, then calls `0x0c778(0x2c204(0))`.
#[unsafe(export_name = "rb_fn_0c838")]
#[unsafe(link_section = ".text.fn_0c838")]
#[inline(never)]
pub unsafe extern "C" fn count_and_call_0c778() {
    unsafe {
        let c = rd32(0xa874_0e38);
        wr32(0xa874_0e38, c.wrapping_add(1));
        fn_0c778(fn_2c204(0));
    }
}

/// `(m)`: 1 plus the index of the lowest set bit of `m`, or 0 when `m` is zero.
#[unsafe(export_name = "rb_fn_15bf8")]
#[unsafe(link_section = ".text.fn_15bf8")]
#[inline(never)]
pub unsafe extern "C" fn lowest_bit_plus_one(m: u32) -> u32 {
    if m == 0 {
        return 0;
    }
    let mut n = 0;
    while (m >> n) & 1 == 0 {
        n += 1;
    }
    n + 1
}

/// `(a)`: `0x0ae68(a)` masked to a byte and shifted left by 24, or by 22 when the word at `0xa8740d80` is below 5.
#[unsafe(export_name = "rb_fn_0af00")]
#[unsafe(link_section = ".text.fn_0af00")]
#[inline(never)]
pub unsafe extern "C" fn half_byte_shifted(a: u32) -> u32 {
    let r = unsafe { fn_0ae68(a) };
    let k = unsafe { rd32(0xa874_0d80) };
    (r & 0xff) << if k < 5 { 22 } else { 24 }
}

/// `(k)`: the first record of the list headed by the word at `0xa000100c` whose word at +24 equals `k` (the next record is the word at +12), or 0.
#[unsafe(export_name = "rb_fn_41fdc")]
#[unsafe(link_section = ".text.fn_41fdc")]
#[inline(never)]
pub unsafe extern "C" fn find_record(k: u32) -> u32 {
    unsafe {
        let mut p = rd32(0xa000_100c);
        while p != 0 {
            if rd32(p + 24) == k {
                return p;
            }
            p = rd32(p + 12);
        }
        0
    }
}

/// `(p, n)`: reverses the byte order of `n` words from `p`, in place.
#[unsafe(export_name = "rb_fn_3e1b8")]
#[unsafe(link_section = ".text.fn_3e1b8")]
#[inline(never)]
pub unsafe extern "C" fn swap_words(mut p: u32, mut n: u32) {
    while n != 0 {
        unsafe { wr32(p, rd32(p).swap_bytes()) };
        n -= 1;
        p += 4;
    }
}

/// When `0x0afe4()` is not zero returns the word at `0xbfbd9900` masked with `0x80`, else the word at `0xbfbd984c` masked with `8`.
#[unsafe(export_name = "rb_fn_0c500")]
#[unsafe(link_section = ".text.fn_0c500")]
#[inline(never)]
pub unsafe extern "C" fn read_word_masked() -> u32 {
    unsafe {
        if fn_0afe4() != 0 { rd32(0xbfbd_9900) & 0x80 } else { rd32(0xbfbd_984c) & 8 }
    }
}


/// `(p)`: calls `0x432bc` with the word at `p + 44`, then `0x38d50(p)`; SGI's instructions: `p` is kept in the caller's first argument slot.
#[unsafe(export_name = "rb_fn_2fe78")]
#[unsafe(link_section = ".text.fn_2fe78")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_432bc_then_38d50() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "lw $a0, 44($a0)",
        "jal fn_432bc",
        "nop",
        "lw $a0, 24($sp)",
        "jal fn_38d50",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a, b)`: calls `0x44a38(a, &local)` then `0x44940(&local, b, b)`; SGI's instructions: `b` is kept in the caller's second argument slot.
#[unsafe(export_name = "rb_fn_449e8")]
#[unsafe(link_section = ".text.fn_449e8")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_44a38_then_44940() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "sw $a1, 36($sp)",
        "jal fn_44a38",
        "addiu $a1, $sp, 24",
        "lw $a1, 36($sp)",
        "addiu $a0, $sp, 24",
        "jal fn_44940",
        "or $a2, $a1, $zero",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// Clears EntryLo0, EntryLo1 and PageMask, sets EntryHi to `0x80000000` and writes TLB entries 0 to 47 with `tlbwi`. SGI's instructions: the `mtc0` and `tlbwi` hazard words are the behaviour.
#[unsafe(export_name = "rb_fn_01e9c")]
#[unsafe(link_section = ".text.fn_01e9c")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_tlb() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mtc0 $zero, $2",
        "mtc0 $zero, $3",
        "mtc0 $zero, $5",
        "lui $v0, 0x8000",
        "mtc0 $v0, $10",
        "or $v0, $zero, $zero",
        "1:",
        "mtc0 $v0, $0",
        "nop",
        "nop",
        "nop",
        "tlbwi",
        "addiu $v0, $v0, 1",
        "slti $at, $v0, 48",
        "bne $at, $zero, 1b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// `(a, b, c, d)`: returns -1 when `a` is not zero or `b` is 2 or more; else zeroes the word at +0 of record `b` (24 bytes each from `0xa8745ac0`), stores `b` at +4 and returns the record. SGI's instructions: `c` and `d` go to the caller's argument slots.
#[unsafe(export_name = "rb_fn_30044")]
#[unsafe(link_section = ".text.fn_30044")]
#[unsafe(naked)]
pub unsafe extern "C" fn claim_record_5ac0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sw $a2, 8($sp)",
        "bne $a0, $zero, 1f",
        "sw $a3, 12($sp)",
        "sltiu $at, $a1, 2",
        "bne $at, $zero, 2f",
        "sll $t6, $a1, 0x2",
        "1:",
        "jr $ra",
        "addiu $v0, $zero, -1",
        "2:",
        "subu $t6, $t6, $a1",
        "lui $t7, 0xa874",
        "addiu $t7, $t7, 23232",
        "sll $t6, $t6, 0x3",
        "addu $v0, $t6, $t7",
        "sw $a1, 4($v0)",
        "sw $zero, 0($v0)",
        "jr $ra",
        "nop",
    )
}

/// `(a)`: calls `0x217ac(0, 237)` and, when that returns 250, `0x217ac(0, a & 7)`; SGI's instructions: `a` is kept in the caller's first argument slot.
#[unsafe(export_name = "rb_fn_216d0")]
#[unsafe(link_section = ".text.fn_216d0")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_217ac_twice() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "or $a0, $zero, $zero",
        "jal fn_217ac",
        "addiu $a1, $zero, 237",
        "addiu $at, $zero, 250",
        "bne $v0, $at, 1f",
        "lw $ra, 20($sp)",
        "lw $a1, 24($sp)",
        "or $a0, $zero, $zero",
        "andi $t6, $a1, 0x7",
        "jal fn_217ac",
        "or $a1, $t6, $zero",
        "lw $ra, 20($sp)",
        "1:",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `0x2c284(0, 0x9fc6e2f8, 0)`; when that returns 0, calls `0x0bee8(0x9fc4c650)`. Returns the first call's result. SGI's instructions: the result is kept in a frame word across the second call.
#[unsafe(export_name = "rb_fn_0b0a4")]
#[unsafe(link_section = ".text.fn_0b0a4")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_2c284_or_report() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "lui $a1, 0x9fc7",
        "addiu $a1, $a1, -7432",
        "or $a0, $zero, $zero",
        "jal fn_2c284",
        "or $a2, $zero, $zero",
        "bne $v0, $zero, 1f",
        "or $v1, $v0, $zero",
        "lui $a0, 0x9fc5",
        "addiu $a0, $a0, -14768",
        "jal fn_0bee8",
        "sw $v0, 28($sp)",
        "lw $v1, 28($sp)",
        "nop",
        "1:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "or $v0, $v1, $zero",
    )
}

/// `(a)`: gets a 552-byte block from `0x42ce0`; when it is not zero, links it after the head record at `0xa0001000` (the head's word at +12 goes to the block's +12, the block to the head's) and returns it, else 0. SGI's instructions: `a` is kept in the caller's first argument slot.
#[unsafe(export_name = "rb_fn_41f3c")]
#[unsafe(link_section = ".text.fn_41f3c")]
#[unsafe(naked)]
pub unsafe extern "C" fn new_record_after_head() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "jal fn_42ce0",
        "addiu $a0, $zero, 552",
        "bne $v0, $zero, 1f",
        "or $v1, $v0, $zero",
        "beq $zero, $zero, 2f",
        "or $v0, $zero, $zero",
        "1:",
        "lui $a0, 0xa000",
        "ori $a0, $a0, 0x1000",
        "lw $t6, 12($a0)",
        "or $v0, $v1, $zero",
        "sw $t6, 12($v1)",
        "sw $v1, 12($a0)",
        "2:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(n, size)`: gets `n * size` bytes from `0x42ce0` and, when that is not zero, clears them with `0x3df58`; returns the block. SGI's instructions: the product and the block are kept in frame words across the calls.
#[unsafe(export_name = "rb_fn_431f0")]
#[unsafe(link_section = ".text.fn_431f0")]
#[unsafe(naked)]
pub unsafe extern "C" fn alloc_cleared_product() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "multu $a0, $a1",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "mflo $a2",
        "or $a0, $a2, $zero",
        "jal fn_42ce0",
        "sw $a2, 24($sp)",
        "lw $a2, 24($sp)",
        "beq $v0, $zero, 1f",
        "or $a0, $v0, $zero",
        "or $a1, $a2, $zero",
        "jal fn_3df58",
        "sw $v0, 28($sp)",
        "lw $a0, 28($sp)",
        "nop",
        "1:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "or $v0, $a0, $zero",
    )
}

/// `(s)`: gets `0x441d0(s) + 1` bytes from `0x42ce0`, copies `s` there with `0x4419c` and returns the block, or 0 when none came. SGI's instructions: `s` and the block are kept in frame words across the calls.
#[unsafe(export_name = "rb_fn_441f8")]
#[unsafe(link_section = ".text.fn_441f8")]
#[unsafe(naked)]
pub unsafe extern "C" fn copy_string_alloc() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "jal fn_441d0",
        "sw $a0, 32($sp)",
        "jal fn_42ce0",
        "addiu $a0, $v0, 1",
        "bne $v0, $zero, 1f",
        "or $a0, $v0, $zero",
        "beq $zero, $zero, 2f",
        "or $v0, $zero, $zero",
        "1:",
        "lw $a1, 32($sp)",
        "jal fn_4419c",
        "sw $a0, 24($sp)",
        "lw $v0, 24($sp)",
        "nop",
        "2:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// When the word at `0xa8740db4` is not zero, sets bit 1 of the byte at `0xa0080061`, calls `0x10ab8(50000)` and writes the old byte back. SGI's instructions: the old byte is kept in a frame byte across the call and the first store sits in the call's delay slot.
#[unsafe(export_name = "rb_fn_0c44c")]
#[unsafe(link_section = ".text.fn_0c44c")]
#[unsafe(naked)]
pub unsafe extern "C" fn pulse_byte_bit1() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t6, 0xa874",
        "lw $t6, 3508($t6)",
        "addiu $sp, $sp, -32",
        "beq $t6, $zero, 1f",
        "sw $ra, 20($sp)",
        "lui $v1, 0xa008",
        "ori $v1, $v1, 0x61",
        "lbu $v0, 0($v1)",
        "ori $a0, $zero, 0xc350",
        "ori $t7, $v0, 0x2",
        "sb $t7, 0($v1)",
        "jal fn_10ab8",
        "sb $v0, 31($sp)",
        "lbu $v0, 31($sp)",
        "lui $t8, 0xa008",
        "sb $v0, 97($t8)",
        "1:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// `(a, f)`: with `r` the 336-byte record number `a & 255` from the word at `0xa8745af0`, stores 2 through the pointer at `r + 328` and 8 (`f` not zero) or 64 through the pointer at `r + 332`; returns `r`. SGI's instructions: `a` goes to the caller's first argument slot and the last store is in the return's delay slot.
#[unsafe(export_name = "rb_fn_1b784")]
#[unsafe(link_section = ".text.fn_1b784")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_record_bytes() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "andi $t6, $a0, 0xff",
        "sll $t7, $t6, 0x2",
        "addu $t7, $t7, $t6",
        "sll $t7, $t7, 0x2",
        "lui $t8, 0xa874",
        "lw $t8, 23280($t8)",
        "addu $t7, $t7, $t6",
        "sll $t7, $t7, 0x4",
        "sw $a0, 0($sp)",
        "beq $a1, $zero, 1f",
        "addu $v0, $t7, $t8",
        "beq $zero, $zero, 2f",
        "addiu $v1, $zero, 8",
        "1:",
        "addiu $v1, $zero, 64",
        "2:",
        "lw $t0, 328($v0)",
        "addiu $t9, $zero, 2",
        "sb $t9, 0($t0)",
        "lw $t1, 332($v0)",
        "jr $ra",
        "sb $v1, 0($t1)",
    )
}

/// `(p)`: clears the word at `0xa8740dc0`, calls `0x22a60(0x22000(p), word[p + 44], 4)` and stores the word at `0xa8740dc0` at `p + 32`; SGI's instructions: `p` is kept in the caller's first argument slot.
#[unsafe(export_name = "rb_fn_22080")]
#[unsafe(link_section = ".text.fn_22080")]
#[unsafe(naked)]
pub unsafe extern "C" fn run_22a60_with_error() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $at, 0xa874",
        "sw $a0, 24($sp)",
        "jal fn_22000",
        "sw $zero, 3520($at)",
        "lw $t6, 24($sp)",
        "or $a0, $v0, $zero",
        "lw $a1, 44($t6)",
        "jal fn_22a60",
        "addiu $a2, $zero, 4",
        "lui $t7, 0xa874",
        "lw $v1, 24($sp)",
        "lw $v0, 3520($t7)",
        "nop",
        "sw $v0, 32($v1)",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: clears the word at `0xa8740dc0`, calls `0x22ba0(0x22000(p), word[p + 12], word[p + 16], 0)` and stores the word at `0xa8740dc0` at `p + 32`; SGI's instructions: `p` is kept in `s0`, saved at 24 bytes in the frame.
#[unsafe(export_name = "rb_fn_2219c")]
#[unsafe(link_section = ".text.fn_2219c")]
#[unsafe(naked)]
pub unsafe extern "C" fn run_22ba0_with_error() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 28($sp)",
        "sw $s0, 24($sp)",
        "lui $at, 0xa874",
        "or $s0, $a0, $zero",
        "jal fn_22000",
        "sw $zero, 3520($at)",
        "lw $a1, 12($s0)",
        "lw $a2, 16($s0)",
        "or $a0, $v0, $zero",
        "jal fn_22ba0",
        "or $a3, $zero, $zero",
        "lui $t6, 0xa874",
        "lw $v0, 3520($t6)",
        "nop",
        "sw $v0, 32($s0)",
        "lw $ra, 28($sp)",
        "lw $s0, 24($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// `(a, b, c, d, e)`: calls `0x3ce24(b, 0x9fc523d0, a, c, d, e)` and returns `b`; SGI's instructions: the arguments are copied to the caller's argument slots and `d` and `e` to the outgoing slots.
#[unsafe(export_name = "rb_fn_38c10")]
#[unsafe(link_section = ".text.fn_38c10")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_3ce24_format() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $a2, 40($sp)",
        "or $a2, $a0, $zero",
        "sw $a0, 32($sp)",
        "sw $a3, 44($sp)",
        "lw $t6, 44($sp)",
        "lw $t7, 48($sp)",
        "sw $a1, 36($sp)",
        "or $a0, $a1, $zero",
        "lw $a3, 40($sp)",
        "sw $ra, 28($sp)",
        "lui $a1, 0x9fc5",
        "addiu $a1, $a1, 9168",
        "sw $t6, 16($sp)",
        "jal fn_3ce24",
        "sw $t7, 20($sp)",
        "lw $ra, 28($sp)",
        "lw $v0, 36($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// `(a, b, c, d)`: when `a` is zero, calls `0x3dbc8(&buf, b, &slot_c)` and `0x3bb74(0x9fc553b0, &buf)` with a local buffer; then returns `0x3cc38(b, &slot_c)`; SGI's instructions: `b`, `c` and `d` go to the caller's argument slots, which the callees read as a list.
#[unsafe(export_name = "rb_fn_48b40")]
#[unsafe(link_section = ".text.fn_48b40")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_3cc38_format() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -288",
        "sw $ra, 20($sp)",
        "sw $a1, 292($sp)",
        "sw $a2, 296($sp)",
        "bne $a0, $zero, 1f",
        "sw $a3, 300($sp)",
        "addiu $a0, $sp, 28",
        "jal fn_3dbc8",
        "addiu $a2, $sp, 296",
        "lui $a0, 0x9fc5",
        "addiu $a0, $a0, 21424",
        "jal fn_3bb74",
        "addiu $a1, $sp, 28",
        "1:",
        "lw $a0, 292($sp)",
        "jal fn_3cc38",
        "addiu $a1, $sp, 296",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 288",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: calls `0x43038` with the word at `p + 92` when that is not zero, clears the table word at `0xa8740dd0 + 4 * word[p + 96]` and calls `0x43038(p)`; SGI's instructions: `p` is kept in the caller's second argument slot.
#[unsafe(export_name = "rb_fn_0ce9c")]
#[unsafe(link_section = ".text.fn_0ce9c")]
#[unsafe(naked)]
pub unsafe extern "C" fn release_record_92() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lw $a2, 92($a0)",
        "or $a1, $a0, $zero",
        "beq $a2, $zero, 1f",
        "or $a0, $a2, $zero",
        "jal fn_43038",
        "sw $a1, 24($sp)",
        "lw $a1, 24($sp)",
        "nop",
        "1:",
        "lw $t6, 96($a1)",
        "lui $at, 0xa874",
        "sll $t7, $t6, 0x2",
        "addu $at, $at, $t7",
        "sw $zero, 3536($at)",
        "jal fn_43038",
        "or $a0, $a1, $zero",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a)`: when the head record at the word `0xa000100c` is not zero, ors `a` into its word at +28 and stores `0x42020(head)` at +32; SGI's instructions: the head is kept in a frame word across the call.
#[unsafe(export_name = "rb_fn_41f88")]
#[unsafe(link_section = ".text.fn_41f88")]
#[unsafe(naked)]
pub unsafe extern "C" fn tag_head_record() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "lui $t6, 0xa000",
        "lw $a1, 4108($t6)",
        "nop",
        "beq $a1, $zero, 1f",
        "lw $ra, 20($sp)",
        "lw $t7, 28($a1)",
        "nop",
        "or $t8, $t7, $a0",
        "sw $t8, 28($a1)",
        "sw $a1, 28($sp)",
        "jal fn_42020",
        "or $a0, $a1, $zero",
        "lw $a1, 28($sp)",
        "nop",
        "sw $v0, 32($a1)",
        "lw $ra, 20($sp)",
        "1:",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// For `i` from 0 to 19, calls `0x1046c(i)` when `0x0cef0(i)` returns zero; SGI's instructions: `i` is kept in `s0`, the bound in `s1`, saved at 20 and 24 bytes in the frame.
#[unsafe(export_name = "rb_fn_3bc1c")]
#[unsafe(link_section = ".text.fn_3bc1c")]
#[unsafe(naked)]
pub unsafe extern "C" fn poll_20_hooks() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $s1, 24($sp)",
        "sw $s0, 20($sp)",
        "sw $ra, 28($sp)",
        "or $s0, $zero, $zero",
        "addiu $s1, $zero, 20",
        "1:",
        "jal fn_0cef0",
        "or $a0, $s0, $zero",
        "bne $v0, $zero, 2f",
        "nop",
        "jal fn_1046c",
        "or $a0, $s0, $zero",
        "2:",
        "addiu $s0, $s0, 1",
        "bne $s0, $s1, 1b",
        "nop",
        "lw $ra, 28($sp)",
        "lw $s0, 20($sp)",
        "lw $s1, 24($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// Gets a cleared 904-byte block (`0x431f0(904, 1)`), stores `0x43250(24)`, `0x43250(1)` and `0x43250(8)` at +832, +900 and +824 and returns the block; SGI's instructions: the block is kept in `s0`, saved at 24 bytes in the frame.
#[unsafe(export_name = "rb_fn_2254c")]
#[unsafe(link_section = ".text.fn_2254c")]
#[unsafe(naked)]
pub unsafe extern "C" fn make_blocks_904() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 28($sp)",
        "sw $s0, 24($sp)",
        "addiu $a0, $zero, 904",
        "jal fn_431f0",
        "addiu $a1, $zero, 1",
        "or $s0, $v0, $zero",
        "jal fn_43250",
        "addiu $a0, $zero, 24",
        "sw $v0, 832($s0)",
        "jal fn_43250",
        "addiu $a0, $zero, 1",
        "sw $v0, 900($s0)",
        "jal fn_43250",
        "addiu $a0, $zero, 8",
        "sw $v0, 824($s0)",
        "lw $ra, 28($sp)",
        "or $v0, $s0, $zero",
        "lw $s0, 24($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// Calls `0x0e14c(0x88000000, w)` where `w` is the word at `0xa87c7ae8`, or when that is zero the word at `0xa87c7b08` if it is not zero, else the word at `0xa87c7ae0`. SGI's instructions: the frame is made after the choice.
#[unsafe(export_name = "rb_fn_0e278")]
#[unsafe(link_section = ".text.fn_0e278")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_0e14c_with_default() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a1, 0xa87c",
        "lw $a1, 31464($a1)",
        "addiu $sp, $sp, -40",
        "sw $ra, 36($sp)",
        "bne $a1, $zero, 1f",
        "lui $a0, 0x8800",
        "lui $a2, 0xa87c",
        "lw $a2, 31496($a2)",
        "lui $a1, 0xa87c",
        "lw $a1, 31456($a1)",
        "beq $a2, $zero, 1f",
        "nop",
        "or $a1, $a2, $zero",
        "1:",
        "jal fn_0e14c",
        "nop",
        "lw $ra, 36($sp)",
        "addiu $sp, $sp, 40",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: when the word at `0xa8742e50` is not zero, calls `0x21d10()` and returns 0; else stores 13 at `p + 32` and returns -1. SGI's instructions: the return address is saved on both paths.
#[unsafe(export_name = "rb_fn_20930")]
#[unsafe(link_section = ".text.fn_20930")]
#[unsafe(naked)]
pub unsafe extern "C" fn fail_unless_2e50() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t6, 0xa874",
        "lw $t6, 11856($t6)",
        "addiu $sp, $sp, -24",
        "bne $t6, $zero, 1f",
        "sw $ra, 20($sp)",
        "addiu $t7, $zero, 13",
        "sw $t7, 32($a0)",
        "beq $zero, $zero, 2f",
        "addiu $v0, $zero, -1",
        "1:",
        "jal fn_21d10",
        "nop",
        "or $v0, $zero, $zero",
        "2:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: when the word at `0xa8742e4c` is not zero, clears the word at `0xa8742e48`, calls `0x216d0(0)`, clears the word at `0xa8742e44` and returns 0; else stores 13 at `p + 32` and returns -1. SGI's instructions: the return address is saved on both paths.
#[unsafe(export_name = "rb_fn_20970")]
#[unsafe(link_section = ".text.fn_20970")]
#[unsafe(naked)]
pub unsafe extern "C" fn reset_unless_2e4c() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t6, 0xa874",
        "lw $t6, 11852($t6)",
        "addiu $sp, $sp, -24",
        "bne $t6, $zero, 1f",
        "sw $ra, 20($sp)",
        "addiu $t7, $zero, 13",
        "sw $t7, 32($a0)",
        "beq $zero, $zero, 2f",
        "addiu $v0, $zero, -1",
        "1:",
        "lui $v0, 0xa874",
        "addiu $v0, $v0, 11848",
        "sw $zero, 0($v0)",
        "jal fn_216d0",
        "or $a0, $zero, $zero",
        "lui $at, 0xa874",
        "sw $zero, 11844($at)",
        "or $v0, $zero, $zero",
        "2:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a, b)`: calls `0x0e14c(a, b)` when `a` is in KSEG0 (`0x80000000` up to `0xa0000000`); `b` passes through. SGI's instructions: the return address is saved on every path.
#[unsafe(export_name = "rb_fn_0cfdc")]
#[unsafe(link_section = ".text.fn_0cfdc")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_0e14c_if_kseg0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0x8000",
        "addiu $sp, $sp, -24",
        "sltu $at, $a0, $at",
        "bne $at, $zero, 1f",
        "sw $ra, 20($sp)",
        "lui $at, 0xa000",
        "sltu $at, $a0, $at",
        "beq $at, $zero, 2f",
        "lw $ra, 20($sp)",
        "jal fn_0e14c",
        "nop",
        "1:",
        "lw $ra, 20($sp)",
        "2:",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: calls `0x43038` with the word before `p` when that word is not zero. SGI's instructions: the return address is saved on both paths.
#[unsafe(export_name = "rb_fn_432bc")]
#[unsafe(link_section = ".text.fn_432bc")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_43038_on_word_before() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lw $a1, -4($a0)",
        "nop",
        "beq $a1, $zero, 1f",
        "lw $ra, 20($sp)",
        "jal fn_43038",
        "or $a0, $a1, $zero",
        "lw $ra, 20($sp)",
        "1:",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `0x3df58(0xa8743ed8, 192)`, then sets the first word of each of the four 48-byte records from `0xa8743ed8` to `0xffffffff`. SGI's instructions: no callee-saved register is used.
#[unsafe(export_name = "rb_fn_29634")]
#[unsafe(link_section = ".text.fn_29634")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_four_records() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a0, 0xa874",
        "addiu $a0, $a0, 16088",
        "jal fn_3df58",
        "addiu $a1, $zero, 192",
        "lui $v0, 0xa874",
        "lui $a0, 0xa874",
        "addiu $a0, $a0, 16280",
        "addiu $v0, $v0, 16088",
        "addiu $v1, $zero, -1",
        "1:",
        "addiu $v0, $v0, 48",
        "sltu $at, $v0, $a0",
        "bne $at, $zero, 1b",
        "sw $v1, -48($v0)",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a)`: clears the byte at `0xa87475e0`, calls `0x44384(a, 0xa87475e0)` and returns that address when the byte is then not zero, else 0. SGI's instructions: no callee-saved register is used.
#[unsafe(export_name = "rb_fn_44420")]
#[unsafe(link_section = ".text.fn_44420")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_44384_into_75e0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "lui $a1, 0xa874",
        "addiu $a1, $a1, 30176",
        "sw $ra, 20($sp)",
        "jal fn_44384",
        "sb $zero, 0($a1)",
        "lui $a1, 0xa874",
        "addiu $a1, $a1, 30176",
        "lbu $t6, 0($a1)",
        "nop",
        "beq $t6, $zero, 1f",
        "or $v1, $zero, $zero",
        "beq $zero, $zero, 1f",
        "or $v1, $a1, $zero",
        "or $v1, $zero, $zero",
        "1:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "or $v0, $v1, $zero",
    )
}

/// Copies the word at `0x9fc7c2a0` to `0xa8740dcc`, then stores `0x9fc315d0` at `0xa8745dd0` when that word is zero. SGI's instructions: each address is a `lui` and a load or store with an offset.
#[unsafe(export_name = "rb_fn_317ec")]
#[unsafe(link_section = ".text.fn_317ec")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_default_words() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t6, 0x9fc8",
        "lw $t6, -15712($t6)",
        "lui $v0, 0xa874",
        "lui $at, 0xa874",
        "addiu $v0, $v0, 24016",
        "sw $t6, 3532($at)",
        "lw $t7, 0($v0)",
        "lui $t8, 0x9fc3",
        "bne $t7, $zero, 1f",
        "addiu $t8, $t8, 5584",
        "sw $t8, 0($v0)",
        "1:",
        "jr $ra",
        "nop",
    )
}

/// Sets the 19 words from `0xa8741880` to `0xa87418c8` to `0x9fc15b04`, the word at `0xa8741884` to `0x9fc15b24`, and the word at `0xa87418cc` to 0. SGI's instructions: each address is a `lui` and a store with an offset.
#[unsafe(export_name = "rb_fn_15a60")]
#[unsafe(link_section = ".text.fn_15a60")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_slot_table() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0xa874",
        "lui $a0, 0x9fc1",
        "lui $v0, 0xa874",
        "addiu $v0, $v0, 6348",
        "addiu $a0, $a0, 23300",
        "addiu $v1, $v1, 6272",
        "1:",
        "addiu $v1, $v1, 4",
        "bne $v1, $v0, 1b",
        "sw $a0, -4($v1)",
        "lui $t6, 0x9fc1",
        "addiu $t6, $t6, 23332",
        "lui $at, 0xa874",
        "sw $t6, 6276($at)",
        "lui $at, 0xa874",
        "jr $ra",
        "sw $zero, 6348($at)",
    )
}

/// Returns `0x15bf8` of the word at `0xa87418cc`, or 0 when that is not above zero. SGI's instructions: the return's delay slot restores the stack pointer.
#[unsafe(export_name = "rb_fn_15b6c")]
#[unsafe(link_section = ".text.fn_15b6c")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_15bf8_on_18cc() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "lui $a0, 0xa874",
        "sw $ra, 20($sp)",
        "lw $a0, 6348($a0)",
        "jal fn_15bf8",
        "nop",
        "lw $ra, 20($sp)",
        "blez $v0, 1f",
        "nop",
        "beq $zero, $zero, 2f",
        "nop",
        "1:",
        "or $v0, $zero, $zero",
        "2:",
        "jr $ra",
        "addiu $sp, $sp, 24",
    )
}

/// Zeroes the word at `0xa87416e0`, calls `0x0be84()`, then `0x10c14(4096, 1, 1)` and `0x10c14(0, 1, 0)`. SGI's instructions: a callee saves the return address, so each call must sit where SGI's does.
#[unsafe(export_name = "rb_fn_10bd0")]
#[unsafe(link_section = ".text.fn_10bd0")]
#[unsafe(naked)]
pub unsafe extern "C" fn reset_and_call_10c14() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $at, 0xa874",
        "jal fn_0be84",
        "sw $zero, 5856($at)",
        "addiu $a0, $zero, 4096",
        "addiu $a1, $zero, 1",
        "jal fn_10c14",
        "addiu $a2, $zero, 1",
        "or $a0, $zero, $zero",
        "addiu $a1, $zero, 1",
        "jal fn_10c14",
        "or $a2, $zero, $zero",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `0x29634()`, then `0x337d0(0x9fc294f8, 0x9fc502f0, 16)`; the first argument is the address of the function that follows this one. SGI's instructions: the calls sit where SGI's do.
#[unsafe(export_name = "rb_fn_294bc")]
#[unsafe(link_section = ".text.fn_294bc")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_then_call_337d0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "nop",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_29634",
        "nop",
        "lui $a0, 0x9fc3",
        "lui $a1, 0x9fc5",
        "addiu $a1, $a1, 752",
        "addiu $a0, $a0, -27400",
        "jal fn_337d0",
        "addiu $a2, $zero, 16",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `0x337d0(0x9fc2b6f0, 0x9fc50be0, 4)`; the first argument is the address of the function that follows this one. SGI's instructions: the call sits where SGI's does.
#[unsafe(export_name = "rb_fn_2b6b8")]
#[unsafe(link_section = ".text.fn_2b6b8")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_337d0_a() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "nop",
        "nop",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $a0, 0x9fc3",
        "lui $a1, 0x9fc5",
        "addiu $a1, $a1, 3040",
        "addiu $a0, $a0, -18704",
        "jal fn_337d0",
        "addiu $a2, $zero, 4",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// When `0x3ee0c()` is not zero and the word at `0xa8744000` is not zero, calls `0x462c0` with that word. SGI's instructions: the calls sit where SGI's do.
#[unsafe(export_name = "rb_fn_2cf50")]
#[unsafe(link_section = ".text.fn_2cf50")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_462c0_if_set() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_3ee0c",
        "nop",
        "beq $v0, $zero, 1f",
        "lui $a0, 0xa874",
        "lw $a0, 16384($a0)",
        "nop",
        "beq $a0, $zero, 2f",
        "lw $ra, 20($sp)",
        "jal fn_462c0",
        "nop",
        "1:",
        "lw $ra, 20($sp)",
        "2:",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(n)`: calls `0x10ab8(n * 10000)`. SGI's instructions: the multiplication is shifts and adds and the call sits where SGI's does.
#[unsafe(export_name = "rb_fn_31120")]
#[unsafe(link_section = ".text.fn_31120")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_10ab8_times_10000() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "or $a1, $a0, $zero",
        "sll $a0, $a0, 0x2",
        "addu $a0, $a0, $a1",
        "sll $a0, $a0, 0x3",
        "subu $a0, $a0, $a1",
        "addiu $sp, $sp, -24",
        "sll $a0, $a0, 0x4",
        "sw $ra, 20($sp)",
        "addu $a0, $a0, $a1",
        "jal fn_10ab8",
        "sll $a0, $a0, 0x4",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `0x3c960(0x9fc54210)` when `0x3bbf8(1)` is not zero, then `0x3e6b0(0)`. SGI's instructions: the calls sit where SGI's do.
#[unsafe(export_name = "rb_fn_3e6c4")]
#[unsafe(link_section = ".text.fn_3e6c4")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_3c960_then_3e6b0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_3bbf8",
        "addiu $a0, $zero, 1",
        "beq $v0, $zero, 1f",
        "lui $a0, 0x9fc5",
        "jal fn_3c960",
        "addiu $a0, $a0, 16912",
        "1:",
        "jal fn_3e6b0",
        "or $a0, $zero, $zero",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}
