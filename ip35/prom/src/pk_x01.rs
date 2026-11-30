//! Work package x01: padding, a node-block wait, the floating-point clear, the progress-code writer and
//! the cache index routines. Specified in docs/research/specs/spec-ip35prom-x01.md.

use core::arch::naked_asm;

use crate::hw::{rd32, rd64, wr32};
use crate::{cache_op, mfc0};


/// Zero words (padding) up to the entry stubs at 0x100.
#[used]
#[unsafe(export_name = "rb_fn_000b0")]
#[unsafe(link_section = ".text.fn_000b0")]
pub static PAD_000B0: [u32; 20] = [0; 20];

/// Three zero words that run on into 0x2af0.
#[used]
#[unsafe(export_name = "rb_fn_02ae4")]
#[unsafe(link_section = ".text.fn_02ae4")]
pub static PAD_02AE4: [u32; 3] = [0; 3];

/// Polls the local block's scratch register 1 (`+0x1608008`) until one of bits 26 to 19 is set.
#[unsafe(export_name = "rb_fn_01228")]
#[unsafe(link_section = ".text.fn_01228")]
#[inline(never)]
pub unsafe extern "C" fn wait_scratch1_idle() {
    while unsafe { crate::hw::rd64_in(0x9200_0000_0160_8008) } & 0x07F8_0000 == 0 {}
}

/// Zeroes `$f0` to `$f4`; returns with `$s0` = the return address, which the harness compares (no caller reads it).
#[unsafe(export_name = "rb_fn_01374")]
#[unsafe(link_section = ".text.fn_01374")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_fpregs() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "move $s0, $ra",
        "dmtc1 $zero, $f0",
        "dmtc1 $zero, $f1",
        "dmtc1 $zero, $f2",
        "dmtc1 $zero, $f3",
        "dmtc1 $zero, $f4",
        "dmtc1 $zero, $f4",
        "jr $s0",
        "nop",
    )
}

/// Writes progress codes 10, 11, 12 to this processor's slot, each before a call (0x2ef0, 0x2f80, 0x2ffc).
/// Assembly: it runs before a stack exists, so the return address waits in `$s0`.
#[unsafe(export_name = "rb_fn_01940")]
#[unsafe(link_section = ".text.fn_01940")]
#[unsafe(naked)]
pub unsafe extern "C" fn progress_tests() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        ".macro slot_write code, test",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x100",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x20",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9000",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x1000",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0xc0",
        "b 9f",
        "dsll $k1, $k1, 3",
        "9:",
        "daddu $k0, $k0, $k1",
        "ori $k1, $zero, \\code",
        "sd $k1, 0($k0)",
        "jal \\test",
        "nop",
        ".endm",
        "move $s0, $ra",
        "slot_write 0xa, fn_02ef0",
        "slot_write 0xb, fn_02f80",
        "slot_write 0xc, fn_02ffc",
        "jr $s0",
        "nop",
    )
}

/// Index Writeback Invalidate on both ways of `size / 256 + 1` lines of the secondary cache.
/// Assembly: reset code calls it with no stack, so the return address waits in `$k0`.
#[unsafe(export_name = "rb_fn_03084")]
#[unsafe(link_section = ".text.fn_03084")]
#[unsafe(naked)]
pub unsafe extern "C" fn invalidate_scache() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "move $k0, $ra",
        "jal fn_02af0",
        "nop",
        "dsrl $t0, $v0, 8",
        "move $ra, $k0",
        "mtc0 $zero, $28",
        "mtc0 $zero, $29",
        "mtc0 $zero, $26",
        "li $v0, 21",
        "dsll32 $v0, $v0, 27",
        "1:",
        "addi $t0, $t0, -1",
        "cache 0x3, 0($v0)",
        "cache 0x3, 1($v0)",
        "bgez $t0, 1b",
        "daddiu $v0, $v0, 128",
        "jr $ra",
        "nop",
    )
}

/// Reads and discards `len / 8` doublewords from `p`; a `len` that is not a multiple of 8 never ends, as in SGI's.
#[unsafe(export_name = "rb_fn_030c8")]
#[unsafe(link_section = ".text.fn_030c8")]
#[inline(never)]
pub unsafe extern "C" fn touch_doublewords(mut p: u64, mut len: u64) {
    while len != 0 {
        unsafe { rd64(p) };
        p += 8;
        len = len.wrapping_sub(8);
    }
}

/// Reads eight words of primary data cache at `index` into `buf` (when non-null), then its tag;
/// returns TagHi over the sign-extended TagLo.
#[unsafe(export_name = "rb_fn_03260")]
#[unsafe(link_section = ".text.fn_03260")]
#[inline(never)]
pub unsafe extern "C" fn dcache_read(index: u64, buf: u64) -> u64 {
    if buf != 0 {
        for i in 0..8 {
            cache_op!("0x19", index + i * 4);
            unsafe { wr32(buf + i * 4, mfc0!("28") as u32) };
        }
    }
    cache_op!("0x5", index);
    let hi = mfc0!("29");
    let lo = mfc0!("28");
    (hi << 32) | lo
}

/// Secondary cache read: the tag to `*tag`, the line position, or 17 data pairs to `data` (spec x01).
/// Assembly: Rust needs 53 instructions in this 40-instruction slot.
#[unsafe(export_name = "rb_fn_032ac")]
#[unsafe(link_section = ".text.fn_032ac")]
#[unsafe(naked)]
pub unsafe extern "C" fn scache_read(_index: u64, _tag: u64, _want_pos: u64, _data: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "beqz $a1, 1f",
        "nop",
        "cache 0x7, 0($a0)",
        "mfc0 $v0, $29",
        "mfc0 $v1, $28",
        "dsll32 $v0, $v0, 0",
        "dsll32 $v1, $v1, 0",
        "dsrl32 $v1, $v1, 0",
        "or $v0, $v0, $v1",
        "sd $v0, 0($a1)",
        "1:",
        "beqz $a2, 2f",
        "nop",
        "move $t0, $ra",
        "jal fn_02af0",
        "nop",
        "move $ra, $t0",
        "srl $v0, $v0, 1",
        "addiu $v0, $v0, -1",
        "and $v0, $a0, $v0",
        "srl $v0, $v0, 7",
        "sll $v0, $v0, 4",
        "2:",
        "beqz $a3, 4f",
        "nop",
        "li $t1, 17",
        "3:",
        "cache 0x1b, 0($a0)",
        "mfc0 $v1, $28",
        "sw $v1, 0($a3)",
        "mfc0 $v1, $29",
        "sw $v1, 4($a3)",
        "daddiu $a0, $a0, 8",
        "daddiu $a3, $a3, 8",
        "addiu $t1, $t1, -1",
        "bnez $t1, 3b",
        "nop",
        "li $v0, -1",
        "4:",
        "jr $ra",
        "nop",
    )
}

/// 14 parity bits of `value` under the PROM's table of 14 masks at flash `0x8a1f0`, the first mask on top.
#[unsafe(export_name = "rb_fn_0334c")]
#[unsafe(link_section = ".text.fn_0334c")]
#[inline(never)]
pub unsafe extern "C" fn check_bits(value: u64) -> u64 {
    let mut out = 0;
    let mut p = 0xC000_0000_1FC8_A1F0u64;
    while p != 0xC000_0000_1FC8_A228 {
        let x = unsafe { rd32(p) } as u64 & value;
        out = (out << 1) | (x.count_ones() as u64 & 1);
        p += 4;
    }
    out
}

/// Index Store Data on the secondary cache at `index`, with TagLo = `lo` and TagHi = `hi` (cache op 0x1f).
#[unsafe(export_name = "rb_fn_033cc")]
#[unsafe(link_section = ".text.fn_033cc")]
#[unsafe(naked)]
pub unsafe extern "C" fn scache_store_data(_index: u64, _lo: u64, _hi: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mtc0 $a1, $28",
        "mtc0 $a2, $29",
        "cache 0x1f, 0($a0)",
        "jr $ra",
        ".global rb_fn_033cc_at_10",
        "rb_fn_033cc_at_10:",
        "mtc0 $a1, $28",
    )
}

/// Index Store Tag after TagHi = `hi`, on way 1 when `way` is non-zero, else way 0. TagLo is written (way 1 only)
/// after the op, as in SGI's.
#[unsafe(export_name = "rb_fn_033e0")]
#[unsafe(link_section = ".text.fn_033e0")]
#[unsafe(naked)]
pub unsafe extern "C" fn scache_store_tag(_index: u64, _lo: u64, _hi: u64, _way: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mtc0 $a2, $29",
        "bnez $a3, 2f",
        "nop",
        "cache 0xb, 0($a0)",
        "jr $ra",
        "nop",
        "2:",
        "cache 0xb, 1($a0)",
        "jr $ra",
        ".global rb_fn_033e0_at_20",
        "rb_fn_033e0_at_20:",
        "mtc0 $a1, $28",
    )
}
