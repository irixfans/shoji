//! Work package d: the compiled leaf routines of slice 1: device accesses, Config readers, string and checksum helpers.
//! Rust where it fits SGI's function, else SGI's sequence. Specified in docs/research/specs/spec-ip30prom-d.md.

use core::arch::naked_asm;

use crate::hw::{rd8, rd32, wr8, wr32, wr64};
use crate::mfc0;

/// Uncached xkphys view (`0x9000_0000_0000_0000`) of a physical address.
const fn xk(pa: u64) -> u64 {
    0x9000_0000_0000_0000 | pa
}

/// 1 when bit 5 of the word at physical `0x1f000104` is set, else 0 (the main PROM's copy of `fn_14788`). SGI's
/// instructions: the compare fills the return's delay slot, which Rust leaves empty.
#[unsafe(export_name = "rb_fn_524d4")]
#[unsafe(link_section = ".text.fn_524d4")]
#[unsafe(naked)]
pub unsafe extern "C" fn xio_flag() -> u64 {
    naked_asm!(
        ".set noreorder", "lui $2, 0x9000", "lui $3, 0x1f00", "ori $3, $3, 0x104", "dsll32 $2, $2, 0", "or $2, $2, $3",
        "lw $2, 0($2)", "andi $2, $2, 0x20", "jr $ra", "sltu $2, $0, $2", ".set reorder"
    )
}

/// Reads the 64-bit register at `0xaff50000` (HEART's processor-ID word); the load fills the return's delay slot.
#[unsafe(export_name = "rb_fn_5818c")]
#[unsafe(link_section = ".text.fn_5818c")]
#[unsafe(naked)]
pub unsafe extern "C" fn heart_prid() -> u64 {
    naked_asm!(".set noreorder", "lui $2, 0xaff5", "jr $ra", "ld $2, 0($2)", ".set reorder")
}

/// Zeroes the words at offsets 644 and 652 of the structure at `p`.
#[unsafe(export_name = "rb_fn_52b3c")]
#[unsafe(link_section = ".text.fn_52b3c")]
#[inline(never)]
pub unsafe extern "C" fn clear_two_words(p: u64) {
    unsafe {
        wr32(p + 644, 0);
        wr32(p + 652, 0);
    }
}

/// Initialises a 2 KiB block header at `p`: doubleword 0 and word 1800 zero, doubleword 1792 pointing 512 bytes in.
#[unsafe(export_name = "rb_fn_80a28")]
#[unsafe(link_section = ".text.fn_80a28")]
#[inline(never)]
pub unsafe extern "C" fn init_block_header(p: u64) {
    unsafe {
        wr64(p, 0);
        wr32(p + 1800, 0);
        wr64(p + 1792, p + 512);
    }
}

/// Reads the word at `base + (offset & !3)`, the offset taken as 32 bits. SGI's instructions: Rust's address build is a word longer than the function.
#[unsafe(export_name = "rb_fn_52e70")]
#[unsafe(link_section = ".text.fn_52e70")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_word_at() -> u32 {
    naked_asm!(
        ".set noreorder", "li $2, -4", "and $2, $5, $2", "dsll32 $2, $2, 0", "dsrl32 $2, $2, 0", "daddu $2, $2, $4", "jr $ra",
        "lw $2, 0($2)", ".set reorder"
    )
}

/// Writes `a2` to the word at `a0 + (a1 & !3)`, the offset taken as 32 bits. SGI's instructions, for the same reason.
#[unsafe(export_name = "rb_fn_52e8c")]
#[unsafe(link_section = ".text.fn_52e8c")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_word_at() {
    naked_asm!(
        ".set noreorder", ".set noat", "li $at, -4", "and $at, $5, $at", "dsll32 $at, $at, 0", "dsrl32 $at, $at, 0",
        "daddu $at, $at, $4", "jr $ra", "sw $6, 0($at)", ".set at", ".set reorder"
    )
}

/// Clears bits 18:15 of IOC3 register `0x1f600028` and sets bit 18; returns the register's old value, which the
/// caller hands to `fn_53f0c` to put back.
#[unsafe(export_name = "rb_fn_53ed4")]
#[unsafe(link_section = ".text.fn_53ed4")]
#[inline(never)]
pub unsafe extern "C" fn ioc3_select() -> u32 {
    unsafe {
        let reg = xk(0x1f60_0028);
        let old = rd32(reg);
        wr32(reg, (old & !0x7_8000) | 0x4_0000);
        old
    }
}

/// Selects DS1687 register 14 (port `0x1f6a0000`), reads its data port `0x1f6c0000` (the byte returned), then writes `a0`
/// to IOC3 register `0x1f600028`. SGI's sequence: the store fills the return's delay slot.
#[unsafe(export_name = "rb_fn_53f0c")]
#[unsafe(link_section = ".text.fn_53f0c")]
#[unsafe(naked)]
pub unsafe extern "C" fn ds1687_ack_then_set() -> u32 {
    naked_asm!(
        ".set noreorder", ".set noat",
        "li $5, 14", "lui $2, 0x1f6c", "lui $at, 0x9000", "lui $6, 0x1f6a", "dsll32 $at, $at, 0", "lui $3, 0x1f60",
        "or $6, $at, $6", "ori $3, $3, 0x28", "or $2, $at, $2", "sb $5, 0($6)", "or $at, $at, $3", "lbu $2, 0($2)",
        "jr $ra", "sw $4, 0($at)", ".set at", ".set reorder"
    )
}

/// Bits 31:28 of the word at physical `0x18000004`.
#[unsafe(export_name = "rb_fn_5c09c")]
#[unsafe(link_section = ".text.fn_5c09c")]
#[inline(never)]
pub unsafe extern "C" fn bridge_revision() -> u32 {
    unsafe { rd32(xk(0x1800_0004)) >> 28 }
}

/// Stores `a2 << 18` in bits 22:18 of the word at `a0 + 64 * (a1 & 7) + 268`, unless `a0` is null. SGI's
/// instructions: Rust's version is two words over the function.
#[unsafe(export_name = "rb_fn_6aac4")]
#[unsafe(link_section = ".text.fn_6aac4")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_slot_field() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "beqz $4, 1f", "sll $at, $6, 18", "andi $2, $5, 7", "dsll $2, $2, 6", "daddu $2, $4, $2", "lui $7, 0x7c",
        "lw $3, 268($2)", "nor $7, $7, $0", "and $3, $3, $7", "or $at, $at, $3", "sw $at, 268($2)",
        "1: jr $ra", "nop", ".set at", ".set reorder"
    )
}

/// 1 when slot `slot & 7` of the table at `p` has bit 5 of its word at offset 316 and bit 31 of its word at 276 set.
#[unsafe(export_name = "rb_fn_6b098")]
#[unsafe(link_section = ".text.fn_6b098")]
#[inline(never)]
pub unsafe extern "C" fn slot_ready(p: u64, slot: u64) -> u32 {
    unsafe {
        let s = p + (slot & 7) * 64;
        (rd32(s + 316) & 0x20 != 0 && rd32(s + 276) & 0x8000_0000 != 0) as u32
    }
}

/// Secondary cache size in bytes: 512 KiB shifted left by Config bits 18:16 (the stage's second copy of the reader).
#[unsafe(export_name = "rb_fn_4add0")]
#[unsafe(link_section = ".text.fn_4add0")]
#[inline(never)]
pub unsafe extern "C" fn scache_bytes() -> u64 {
    1 << (((mfc0!("16") & 0x7_0000) >> 16) + 19)
}

/// Primary instruction cache size in bytes: 4 KiB shifted left by Config bits 31:29.
#[unsafe(export_name = "rb_fn_4adf0")]
#[unsafe(link_section = ".text.fn_4adf0")]
#[inline(never)]
pub unsafe extern "C" fn icache_bytes() -> u64 {
    1 << (((mfc0!("16") & 0xe000_0000) >> 29) + 12)
}

/// Primary data cache size in bytes: 4 KiB shifted left by Config bits 28:26.
#[unsafe(export_name = "rb_fn_4ae14")]
#[unsafe(link_section = ".text.fn_4ae14")]
#[inline(never)]
pub unsafe extern "C" fn dcache_bytes() -> u64 {
    1 << (((mfc0!("16") & 0x1c00_0000) >> 26) + 12)
}

/// Length of the NUL-terminated string at `s`.
#[unsafe(export_name = "rb_fn_8f98c")]
#[unsafe(link_section = ".text.fn_8f98c")]
#[inline(never)]
pub unsafe extern "C" fn str_len(s: u64) -> u32 {
    let mut n = 0u32;
    while unsafe { rd8(s + n as u64) } != 0 {
        n += 1;
    }
    n
}

/// Address of the first byte equal to `a1` in the string at `a0`, or 0 if it ends first (the NUL is not matched).
/// SGI's instructions: the compare is on the whole register, and Rust's loop is a word over the function.
#[unsafe(export_name = "rb_fn_8fad4")]
#[unsafe(link_section = ".text.fn_8fad4")]
#[unsafe(naked)]
pub unsafe extern "C" fn str_chr() -> u64 {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lbu $at, 0($4)", "beqz $at, 2f", "move $2, $at",
        "1: beq $5, $2, 3f", "li $6, 1", "daddu $4, $4, $6", "lbu $3, 0($4)", "bnez $3, 1b", "move $2, $3",
        "2: move $4, $0", "3: jr $ra", "move $2, $4", ".set at", ".set reorder"
    )
}

/// Appends the string at `src` to the one at `dst` and returns `dst`.
#[unsafe(export_name = "rb_fn_8f888")]
#[unsafe(link_section = ".text.fn_8f888")]
#[inline(never)]
pub unsafe extern "C" fn str_cat(dst: u64, src: u64) -> u64 {
    let mut d = dst;
    while unsafe { rd8(d) } != 0 {
        d += 1;
    }
    let mut s = src;
    loop {
        let b = unsafe { rd8(s) };
        unsafe { wr8(d, b) };
        if b == 0 {
            return dst;
        }
        s += 1;
        d += 1;
    }
}

/// Address of the first occurrence of the string `needle` in `hay`; `hay` when the needle is null or empty, 0 when
/// there is none.
#[unsafe(export_name = "rb_fn_8fa18")]
#[unsafe(link_section = ".text.fn_8fa18")]
#[inline(never)]
pub unsafe extern "C" fn str_str(hay: u64, needle: u64) -> u64 {
    if needle == 0 || unsafe { rd8(needle) } == 0 {
        return hay;
    }
    let mut h = hay;
    while unsafe { rd8(h) } != 0 {
        let mut i = 0;
        while unsafe { rd8(needle + i) } != 0 && unsafe { rd8(h + i) } == unsafe { rd8(needle + i) } {
            i += 1;
        }
        if unsafe { rd8(needle + i) } == 0 {
            return h;
        }
        h += 1;
    }
    0
}

/// One's-complement sum of `a1` bytes at `a0` from `a2`, folded to 16 bits (zero length returns `a2` unfolded); the boot
/// stage's copy. SGI's sequence: Rust's version is 12 bytes over.
#[unsafe(export_name = "rb_fn_18558")]
#[unsafe(link_section = ".text.fn_18558")]
#[unsafe(naked)]
pub unsafe extern "C" fn checksum_boot() -> u64 {
    naked_asm!(
        ".set noreorder", ".set noat",
        "beqz $5, 5f", "move $2, $6",
        "andi $3, $4, 1", "beqz $3, 2f", "nop",
        "lbu $24, 0($4)", "daddiu $4, $4, 1", "daddiu $5, $5, -1", "b 2f", "daddu $2, $2, $24",
        "1: lhu $24, 0($4)", "daddiu $4, $4, 2", "daddiu $5, $5, -2", "daddu $2, $2, $24",
        "2: slti $at, $5, 2", "beqz $at, 1b", "nop",
        "beqz $5, 3f", "nop",
        "lbu $24, 0($4)", "sll $24, $24, 8", "daddu $2, $2, $24",
        "3: srl $3, $2, 16", "andi $2, $2, 0xffff", "daddu $2, $2, $3", "srl $3, $2, 16", "daddu $2, $2, $3",
        "andi $2, $2, 0xffff",
        "5: jr $ra", "nop", ".set at", ".set reorder"
    )
}

/// The main PROM's copy of the checksum routine.
#[unsafe(export_name = "rb_fn_88100")]
#[unsafe(link_section = ".text.fn_88100")]
#[unsafe(naked)]
pub unsafe extern "C" fn checksum_main() -> u64 {
    naked_asm!(
        ".set noreorder", ".set noat",
        "beqz $5, 5f", "move $2, $6",
        "andi $3, $4, 1", "beqz $3, 2f", "nop",
        "lbu $24, 0($4)", "daddiu $4, $4, 1", "daddiu $5, $5, -1", "b 2f", "daddu $2, $2, $24",
        "1: lhu $24, 0($4)", "daddiu $4, $4, 2", "daddiu $5, $5, -2", "daddu $2, $2, $24",
        "2: slti $at, $5, 2", "beqz $at, 1b", "nop",
        "beqz $5, 3f", "nop",
        "lbu $24, 0($4)", "sll $24, $24, 8", "daddu $2, $2, $24",
        "3: srl $3, $2, 16", "andi $2, $2, 0xffff", "daddu $2, $2, $3", "srl $3, $2, 16", "daddu $2, $2, $3",
        "andi $2, $2, 0xffff",
        "5: jr $ra", "nop", ".set at", ".set reorder"
    )
}

/// Value of digit character `c`: `c - 48` for a decimal digit (class bit 2 in the PROM's character table at
/// `0x9fcd5a38`); with `hex` nonzero also 10 to 15 for `A`-`F` and `a`-`f`; otherwise 999999.
#[unsafe(export_name = "rb_fn_8e568")]
#[unsafe(link_section = ".text.fn_8e568")]
#[inline(never)]
pub unsafe extern "C" fn digit_value(c: i64, hex: u64) -> i32 {
    const NOT_A_DIGIT: i32 = 999_999;
    if unsafe { rd8(0xffff_ffff_9fcd_5a38u64.wrapping_add(c as u64) + 1) } & 4 != 0 {
        return (c - 48) as i32;
    }
    if hex == 0 {
        return NOT_A_DIGIT;
    }
    if c >= 97 && c < 103 {
        return (c - 87) as i32;
    }
    if c >= 65 && c < 71 {
        return (c - 55) as i32;
    }
    NOT_A_DIGIT
}
