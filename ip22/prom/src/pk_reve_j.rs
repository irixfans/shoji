//! Rev E work package j: the 13 functions of `pk_j.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

use crate::hw::{rd16, rd32, wr32};

unsafe extern "C" {
    fn fn_0b578(n: u32) -> u32;
    fn fn_0b6f4() -> u32;
}

/// `(p)`: 1 when the six halfwords at `p + 836` are all zero, else 0.
#[unsafe(export_name = "rb_fn_28aa8")]
#[unsafe(link_section = ".text.fn_28aa8")]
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
#[unsafe(export_name = "rb_fn_0b578")]
#[unsafe(link_section = ".text.fn_0b578")]
#[inline(never)]
pub unsafe extern "C" fn controller_half(n: u32) -> u32 {
    let r = unsafe { if (n as i32) < 2 { rd32(0xbfa0_00c4) } else { rd32(0xbfa0_00cc) } };
    (r >> (((!n) & 1) << 4)) & 0xffff
}

/// `(m)`: 1 plus the index of the lowest set bit of `m`, or 0 when `m` is zero.
#[unsafe(export_name = "rb_fn_16258")]
#[unsafe(link_section = ".text.fn_16258")]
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
#[unsafe(export_name = "rb_fn_0b610")]
#[unsafe(link_section = ".text.fn_0b610")]
#[inline(never)]
pub unsafe extern "C" fn half_byte_shifted(a: u32) -> u32 {
    let r = unsafe { fn_0b578(a) };
    let k = unsafe { rd32(0xa874_0d80) };
    (r & 0xff) << if k < 5 { 22 } else { 24 }
}

/// `(k)`: the first record of the list headed by the word at `0xa000100c` whose word at +24 equals `k` (the next record is the word at +12), or 0.
#[unsafe(export_name = "rb_fn_4a26c")]
#[unsafe(link_section = ".text.fn_4a26c")]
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
#[unsafe(export_name = "rb_fn_46438")]
#[unsafe(link_section = ".text.fn_46438")]
#[inline(never)]
pub unsafe extern "C" fn swap_words(mut p: u32, mut n: u32) {
    while n != 0 {
        unsafe { wr32(p, rd32(p).swap_bytes()) };
        n -= 1;
        p += 4;
    }
}

/// When `0x0afe4()` is not zero returns the word at `0xbfbd9900` masked with `0x80`, else the word at `0xbfbd984c` masked with `8`.
#[unsafe(export_name = "rb_fn_0cb28")]
#[unsafe(link_section = ".text.fn_0cb28")]
#[inline(never)]
pub unsafe extern "C" fn read_word_masked() -> u32 {
    unsafe {
        if fn_0b6f4() != 0 { rd32(0xbfbd_9900) & 0x80 } else { rd32(0xbfbd_984c) & 8 }
    }
}

/// `(p)`: calls `0x432bc` with the word at `p + 44`, then `0x38d50(p)`; SGI's instructions: `p` is kept in the caller's first argument slot.
#[unsafe(export_name = "rb_fn_35c44")]
#[unsafe(link_section = ".text.fn_35c44")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_432bc_then_38d50() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "lw $a0, 44($a0)",
        "jal fn_4b54c",
        "nop",
        "lw $a0, 24($sp)",
        "jal fn_3ca80",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a, b)`: calls `0x44a38(a, &local)` then `0x44940(&local, b, b)`; SGI's instructions: `b` is kept in the caller's second argument slot.
#[unsafe(export_name = "rb_fn_4cc78")]
#[unsafe(link_section = ".text.fn_4cc78")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_44a38_then_44940() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "sw $a1, 36($sp)",
        "jal fn_4ccc8",
        "addiu $a1, $sp, 24",
        "lw $a1, 36($sp)",
        "addiu $a0, $sp, 24",
        "jal fn_4cbd0",
        "or $a2, $a1, $zero",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// Clears EntryLo0, EntryLo1 and PageMask, sets EntryHi to `0x80000000` and writes TLB entries 0 to 47 with `tlbwi`. SGI's instructions: the `mtc0` and `tlbwi` hazard words are the behaviour.
#[unsafe(export_name = "rb_fn_01d9c")]
#[unsafe(link_section = ".text.fn_01d9c")]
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

/// `(a)`: calls `0x217ac(0, 237)` and, when that returns 250, `0x217ac(0, a & 7)`; SGI's instructions: `a` is kept in the caller's first argument slot.
#[unsafe(export_name = "rb_fn_259f0")]
#[unsafe(link_section = ".text.fn_259f0")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_217ac_twice() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "or $a0, $zero, $zero",
        "jal fn_25acc",
        "addiu $a1, $zero, 237",
        "addiu $at, $zero, 250",
        "bne $v0, $at, 1f",
        "lw $ra, 20($sp)",
        "lw $a1, 24($sp)",
        "or $a0, $zero, $zero",
        "andi $t6, $a1, 0x7",
        "jal fn_25acc",
        "or $a1, $t6, $zero",
        "lw $ra, 20($sp)",
        "1:",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a)`: when the head record at the word `0xa000100c` is not zero, ors `a` into its word at +28 and stores `0x42020(head)` at +32; SGI's instructions: the head is kept in a frame word across the call.
#[unsafe(export_name = "rb_fn_4a218")]
#[unsafe(link_section = ".text.fn_4a218")]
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
        "jal fn_4a2b0",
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
#[unsafe(export_name = "rb_fn_43e9c")]
#[unsafe(link_section = ".text.fn_43e9c")]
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
        "jal fn_0d510",
        "or $a0, $s0, $zero",
        "bne $v0, $zero, 2f",
        "nop",
        "jal fn_10b98",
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
