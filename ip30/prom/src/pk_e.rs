//! Work package e: Bridge and HEART set-up, UART, lookup, slot and cache-sweep routines; see spec-ip30prom-e.md. Three leaf
//! routines are Rust; the rest keep SGI's sequence, as their frames' stack stores are in the compared trace.

use core::arch::naked_asm;

use crate::hw::{rd16, rd32, wr16, wr32, wr64};

/// Fills the block at physical `0x400` (through the `0xa800...` window): `XFER` in word 0, zero words and doublewords, and
/// at +16 the sign-extended word at `0xa800_0000_20f2_518c`.
#[unsafe(export_name = "rb_fn_33838")]
#[unsafe(link_section = ".text.fn_33838")]
#[inline(never)]
pub unsafe extern "C" fn init_xfer_block() {
    const WIN: u64 = 0xa800_0000_0000_0000;
    unsafe {
        wr32(WIN + 0x404, 0);
        wr64(WIN + 0x408, 0);
        wr64(WIN + 0x410, rd32(0xa800_0000_20f2_518c) as i32 as i64 as u64);
        wr64(WIN + 0x430, 0);
        wr32(WIN + 0x400, 0x5846_4552);
    }
}

/// One step of the reflected CRC-16 (polynomial `0xa001`): folds byte `a0` into the halfword at `p`. The nibble parity words
/// are the PROM's table at `0x9fcd5428`; the halfword is stored after each change, as SGI's does.
#[unsafe(export_name = "rb_fn_6c760")]
#[unsafe(link_section = ".text.fn_6c760")]
#[inline(never)]
pub unsafe extern "C" fn crc16_step(a0: u32, p: u64) {
    const PARITY: u64 = 0xffff_ffff_9fcd_5428;
    unsafe {
        let crc = rd16(p) as u32;
        let t = (a0 ^ crc) & 0xff;
        let odd = rd32(PARITY + (t >> 4) as u64 * 4) != rd32(PARITY + (t & 15) as u64 * 4);
        let mut v = crc >> 8;
        wr16(p, v as u16);
        if odd {
            v ^= 0xc001;
            wr16(p, v as u16);
        }
        wr16(p, (v ^ (t << 6) ^ (t << 7)) as u16);
    }
}

/// `(p)`: sets words 9, 13 and 15 of `p`, then for slots 0 to 7 rewrites word 67 (offset 268) from bit 31 of word 75 (offset
/// 300), zeroing words 71 and 73: bit 31 set ORs in `0x301e2`, else it keeps all but bits 17:16, 9 and 1 and sets bit 31.
#[unsafe(export_name = "rb_fn_6abac")]
#[unsafe(link_section = ".text.fn_6abac")]
#[inline(never)]
pub unsafe extern "C" fn init_slots(p: u64) {
    unsafe {
        wr32(p + 52, 0x3a08_0000);
        wr32(p + 60, 128);
        wr32(p + 36, 36);
        for i in 0..8u64 {
            let s = p + i * 64;
            let w = rd32(s + 268);
            let r = if rd32(s + 300) & 0x8000_0000 != 0 { w | 0x3_01e2 } else { (w & 0xfffc_fe1d) | 0x8000_0000 };
            wr32(s + 268, r);
            wr32(s + 284, 0);
            wr32(s + 292, 0);
        }
    }
}

/// `(base, n, v)`: clears bit `n` of the word at `base + 268`, replaces the low byte of the word at `base + 308 + 8n` with
/// `v` (not masked), then sets bit `n` again. SGI's instructions: Rust's version is two words over the function.
#[unsafe(export_name = "rb_fn_52c68")]
#[unsafe(link_section = ".text.fn_52c68")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_slot_byte() {
    naked_asm!(
        ".set noreorder", ".set noat", "addiu $1, $0, 1", "lw $8, 268($4)", "sllv $1, $1, $5", "dsll $5, $5, 0x3",
        "nor $9, $1, $0", "daddu $5, $4, $5", "and $8, $8, $9", "sw $8, 268($4)", "lw $3, 308($5)", "addiu $7, $0, -256",
        "and $3, $3, $7", "or $3, $6, $3", "sw $3, 308($5)", "lw $2, 268($4)", "or $1, $1, $2", "jr $31", "sw $1, 268($4)",
        ".set at", ".set reorder"
    )
}

/// Calls `fn_6b280(a0, a1, buf)` with `buf` the PROM's buffer at `0xa800_0000_20f2_bf60` (256 bytes into its block) and
/// returns `buf`.
#[unsafe(export_name = "rb_fn_6b41c")]
#[unsafe(link_section = ".text.fn_6b41c")]
#[unsafe(naked)]
pub unsafe extern "C" fn lookup_buffer() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $16, 8($29)", "lui $16, 0xa800", "lui $24, 0x20f3",
        "daddiu $16, $16, 0", "daddiu $24, $24, -16800", "dsll32 $16, $16, 0x0", "dadd $16, $16, $24", "sd $31, 0($29)",
        "jal fn_6b280", "daddiu $6, $16, 256", "ld $31, 0($29)", "daddiu $2, $16, 256", "ld $16, 8($29)", "jr $31",
        "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// 1 unless the first byte of the value `fn_6b41c(120, 1)` leaves is `1` or `y`.
#[unsafe(export_name = "rb_fn_34944")]
#[unsafe(link_section = ".text.fn_34944")]
#[unsafe(naked)]
pub unsafe extern "C" fn value_not_yes() {
    naked_asm!(
        ".set noreorder", ".set noat", "addiu $5, $0, 1", "daddiu $29, $29, -16", "sd $31, 0($29)", "jal fn_6b41c",
        "addiu $4, $0, 120", "addiu $1, $0, 49", "beq $2, $0, 2f", "ld $31, 0($29)", "lbu $6, 0($2)", "beq $6, $1, 3f",
        "addiu $2, $0, 121", "beq $6, $2, 3f", "2: or $6, $0, $0", "4: sltiu $2, $6, 1", "jr $31", "daddiu $29, $29, 16",
        "3: beq $0, $0, 4b", "addiu $6, $0, 1", ".set at", ".set reorder"
    )
}

/// Calls `fn_6137c(0x9090, window | 0x9000_0000_0000_0000, a0, a1, 0)`, `window` the doubleword at +2120 of the block at
/// `0xa800_0000_20f2_68a8`.
#[unsafe(export_name = "rb_fn_618e4")]
#[unsafe(link_section = ".text.fn_618e4")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_6137c() {
    naked_asm!(
        ".set noreorder", ".set noat", "or $7, $5, $0", "lui $5, 0xa800", "lui $8, 0x20f2", "daddiu $5, $5, 0",
        "daddiu $8, $8, 26792", "dsll32 $5, $5, 0x0", "dadd $5, $5, $8", "or $6, $4, $0", "addiu $8, $0, -7",
        "ld $5, 2120($5)", "dli $4, 0x9090", "dsll32 $8, $8, 0x1c", "daddiu $29, $29, -16", "or $5, $5, $8",
        "sd $31, 0($29)", "jal fn_6137c", "or $8, $0, $0", "ld $31, 0($29)", "jr $31", "daddiu $29, $29, 16", ".set at",
        ".set reorder"
    )
}

/// Reads two halfwords through `fn_618e4`; 1 when they are `0xb0` and `0x66a8`, else 0.
#[unsafe(export_name = "rb_fn_61934")]
#[unsafe(link_section = ".text.fn_61934")]
#[unsafe(naked)]
pub unsafe extern "C" fn ids_match() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sh $0, 2($29)", "daddiu $5, $29, 0", "sd $31, 8($29)",
        "daddiu $4, $29, 2", "jal fn_618e4", "sh $0, 0($29)", "lhu $1, 2($29)", "addiu $2, $0, 176", "bne $1, $2, 2f",
        "ld $31, 8($29)", "lhu $3, 0($29)", "addiu $4, $0, 26280", "beq $3, $4, 3f", "addiu $2, $0, 1", "2: or $2, $0, $0",
        "4: jr $31", "daddiu $29, $29, 16", "3: beq $0, $0, 4b", "nop", ".set at", ".set reorder"
    )
}

/// Adds 1 to the word at `0xa800_0000_20f2_5228`, calling `fn_52a38` first when it is zero.
#[unsafe(export_name = "rb_fn_529e4")]
#[unsafe(link_section = ".text.fn_529e4")]
#[unsafe(naked)]
pub unsafe extern "C" fn bump_count() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $16, 0($29)", "lui $16, 0xa800", "lui $24, 0x20f2",
        "daddiu $16, $16, 0", "daddiu $24, $24, 21032", "dsll32 $16, $16, 0x0", "dadd $16, $16, $24", "lw $6, 0($16)",
        "beq $6, $0, 2f", "sd $31, 8($29)", "3: addiu $24, $6, 1", "sw $24, 0($16)", "ld $16, 0($29)", "jr $31",
        "daddiu $29, $29, 16", "2: jal fn_52a38", "nop", "ld $31, 8($29)", "beq $0, $0, 3b", "lw $6, 0($16)", ".set at",
        ".set reorder"
    )
}

/// `(a0, a1, out)`: clears the byte at `out`, calls `fn_6cb40(frame, a0, a1)` and, unless that is negative, `fn_6d868(frame,
/// out)` until it returns nonzero; returns the last result.
#[unsafe(export_name = "rb_fn_6dd44")]
#[unsafe(link_section = ".text.fn_6dd44")]
#[unsafe(naked)]
pub unsafe extern "C" fn run_to_done() {
    naked_asm!(
        ".set noreorder", ".set noat", "or $1, $5, $0", "daddiu $29, $29, -112", "sb $0, 0($6)", "or $2, $4, $0",
        "daddiu $4, $29, 0", "or $5, $2, $0", "sd $16, 96($29)", "or $16, $6, $0", "sd $31, 104($29)", "jal fn_6cb40",
        "or $6, $1, $0", "bltz $2, 2f", "nop", "daddiu $4, $29, 0", "3: jal fn_6d868", "or $5, $16, $0", "beq $2, $0, 3b",
        "daddiu $4, $29, 0", "2: ld $31, 104($29)", "ld $16, 96($29)", "jr $31", "daddiu $29, $29, 112", ".set at",
        ".set reorder"
    )
}

/// `(p, q)`: sets bit 11 of the word at `p + 268` around `fn_71270(q, 4, &w)`; returns `w` if that returned 0, else 0; the
/// word at `p + 268` is put back.
#[unsafe(export_name = "rb_fn_52ea8")]
#[unsafe(link_section = ".text.fn_52ea8")]
#[unsafe(naked)]
pub unsafe extern "C" fn probe_with_flag() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "sd $31, 8($29)", "or $1, $5, $0", "lw $2, 268($4)",
        "addiu $5, $0, 4", "daddiu $6, $29, 0", "sd $30, 16($29)", "or $30, $4, $0", "sd $2, 24($29)", "ori $2, $2, 0x800",
        "sw $2, 268($4)", "jal fn_71270", "or $4, $1, $0", "lw $4, 0($29)", "ld $3, 24($29)", "movn $4, $0, $2",
        "sw $4, 0($29)", "ld $31, 8($29)", "sw $3, 268($30)", "lw $2, 0($29)", "ld $30, 16($29)", "jr $31",
        "daddiu $29, $29, 32", ".set at", ".set reorder"
    )
}

/// Runs `fn_51288`, `fn_5b67c(0xaff00000, 0x9000_0000_1800_0000)` and `fn_50d48`, writes 3 to the word at physical
/// `0x1f600034`, runs `fn_50ff0(1)` and `fn_62d3c`.
#[unsafe(export_name = "rb_fn_50e80")]
#[unsafe(link_section = ".text.fn_50e80")]
#[unsafe(naked)]
pub unsafe extern "C" fn bridge_setup() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 0($29)", "jal fn_51288", "nop", "lui $4, 0xaff0",
        "lui $5, 0x9000", "lui $6, 0x1800", "dsll32 $5, $5, 0x0", "jal fn_5b67c", "or $5, $5, $6", "jal fn_50d48", "nop",
        "lui $7, 0x9000", "lui $8, 0x1f60", "ori $8, $8, 0x34", "dsll32 $7, $7, 0x0", "addiu $4, $0, 1", "or $7, $7, $8",
        "addiu $6, $0, 3", "jal fn_50ff0", "sw $6, 0($7)", "jal fn_62d3c", "nop", "ld $31, 0($29)", "jr $31",
        "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// `(a0)`: writes the words at physical `0x1f600040` and `0x1f600044` as `0, 0` for `a0 == 0`, `1, 0` for 1 (the second word
/// first) and `0, 1` otherwise, then runs `fn_58100`.
#[unsafe(export_name = "rb_fn_50ff0")]
#[unsafe(link_section = ".text.fn_50ff0")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_pair_state() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "lui $8, 0x1f60", "lui $6, 0x9000", "dsll32 $6, $6, 0x0",
        "ori $7, $8, 0x44", "ori $8, $8, 0x40", "or $7, $6, $7", "sd $31, 0($29)", "beq $4, $0, 2f", "or $6, $6, $8",
        "addiu $8, $0, 1", "beq $4, $8, 3f", "nop", "sw $0, 0($6)", "sw $8, 0($7)", "4: jal fn_58100", "nop",
        "ld $31, 0($29)", "jr $31", "daddiu $29, $29, 16", "3: sw $0, 0($7)", "beq $0, $0, 4b", "sw $8, 0($6)",
        "2: sw $0, 0($6)", "beq $0, $0, 4b", "sw $0, 0($7)", ".set at", ".set reorder"
    )
}

/// Clears the 800 bytes at `0xa800_0000_20f2_d7d0` with `fn_87f08`, zeroes words 0, 1, 2 and 200, sets word 3 to 1 and runs
/// `fn_58100`.
#[unsafe(export_name = "rb_fn_74aa8")]
#[unsafe(link_section = ".text.fn_74aa8")]
#[unsafe(naked)]
pub unsafe extern "C" fn reset_queue() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $16, 0($29)", "lui $16, 0xa800", "lui $24, 0x20f3",
        "daddiu $16, $16, 0", "daddiu $24, $24, -10288", "dsll32 $16, $16, 0x0", "addiu $5, $0, 800", "dadd $16, $16, $24",
        "sd $31, 8($29)", "jal fn_87f08", "or $4, $16, $0", "or $4, $16, $0", "daddiu $6, $16, 8", "2: daddiu $4, $4, 4",
        "bne $4, $6, 2b", "sw $0, -4($4)", "sw $0, 800($16)", "addiu $24, $0, 1", "sw $24, 12($16)", "jal fn_58100",
        "sw $0, 8($16)", "ld $31, 8($29)", "ld $16, 0($29)", "jr $31", "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// If bit 16 of the doubleword at `0xaff10040` is set, rewrites physical `0x18000060` after zeroing the word at
/// `0x18000044`; if `0xaff10030` is nonzero, rewrites `0xaff10040`, copies it to `0xaff10028` and runs `fn_58100`.
#[unsafe(export_name = "rb_fn_5c030")]
#[unsafe(link_section = ".text.fn_5c030")]
#[unsafe(naked)]
pub unsafe extern "C" fn ack_heart_sources() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $7, 0xaff1", "ld $8, 64($7)", "daddiu $29, $29, -16", "dsll32 $8, $8, 0xf",
        "lui $12, 0x1800", "lui $11, 0x9000", "bgez $8, 2f", "ori $7, $7, 0x40", "ori $10, $12, 0x60",
        "dsll32 $11, $11, 0x0", "ori $12, $12, 0x44", "or $10, $11, $10", "or $11, $11, $12", "ld $9, 0($10)",
        "sw $0, 0($11)", "sd $9, 0($10)", "2: lui $5, 0xaff1", "ld $6, 48($5)", "beq $6, $0, 3f", "sd $31, 0($29)",
        "ld $12, 0($7)", "sd $12, 0($7)", "jal fn_58100", "sd $6, 40($5)", "3: ld $31, 0($29)", "jr $31",
        "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// Calls `fn_6c848(a0)` eight times and returns the results as one value (call `i` shifted left by `i`), or the first
/// negative result.
#[unsafe(export_name = "rb_fn_6c8f0")]
#[unsafe(link_section = ".text.fn_6c8f0")]
#[unsafe(naked)]
pub unsafe extern "C" fn gather_bits() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -48", "sd $19, 0($29)", "sd $17, 24($29)", "sd $18, 8($29)",
        "or $18, $4, $0", "or $17, $0, $0", "sd $16, 16($29)", "or $16, $0, $0", "addiu $19, $0, 8", "sd $31, 32($29)",
        "3: jal fn_6c848", "or $4, $18, $0", "bltz $2, 2f", "sllv $1, $2, $17", "addiu $17, $17, 1", "bne $17, $19, 3b",
        "or $16, $16, $1", "or $2, $16, $0", "ld $19, 0($29)", "4: ld $31, 32($29)", "ld $18, 8($29)", "ld $16, 16($29)",
        "ld $17, 24($29)", "jr $31", "daddiu $29, $29, 48", "2: beq $0, $0, 4b", "ld $19, 0($29)", ".set at", ".set reorder"
    )
}

/// Calls `fn_539d4` on each doubleword of the table at `0xa800_0000_20f2_5230`, as many as the word at
/// `0xa800_0000_20f2_5270` says.
#[unsafe(export_name = "rb_fn_53a00")]
#[unsafe(link_section = ".text.fn_53a00")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_each_539d4() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "sd $16, 0($29)", "lui $16, 0xa800", "lui $24, 0x20f2",
        "daddiu $16, $16, 0", "daddiu $24, $24, 21032", "dsll32 $16, $16, 0x0", "dadd $16, $16, $24", "lw $1, 72($16)",
        "sd $31, 16($29)", "sd $17, 8($29)", "blez $1, 2f", "sd $18, 24($29)", "daddiu $17, $16, 8", "or $18, $0, $0",
        "3: jal fn_539d4", "ld $4, 0($17)", "lw $24, 72($16)", "addiu $18, $18, 1", "slt $24, $18, $24", "bne $24, $0, 3b",
        "daddiu $17, $17, 8", "2: ld $31, 16($29)", "ld $16, 0($29)", "ld $18, 24($29)", "ld $17, 8($29)", "jr $31",
        "daddiu $29, $29, 32", ".set at", ".set reorder"
    )
}

/// 0 when the words at `0xa800_0000_20f3_18f8` and `0xa800_0000_20f2_406c` are both zero, else `fn_8061c(1)`.
#[unsafe(export_name = "rb_fn_4d298")]
#[unsafe(link_section = ".text.fn_4d298")]
#[unsafe(naked)]
pub unsafe extern "C" fn pending_check() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $1, 0xa800", "lui $2, 0x20f3", "daddiu $1, $1, 0", "daddiu $2, $2, 6392",
        "dsll32 $1, $1, 0x0", "dadd $1, $1, $2", "or $6, $0, $0", "lw $1, 0($1)", "daddiu $29, $29, -16", "lui $3, 0x20f2",
        "daddiu $3, $3, 16488", "lui $2, 0xa800", "sd $31, 0($29)", "bne $1, $0, 2f", "daddiu $2, $2, 0",
        "dsll32 $2, $2, 0x0", "dadd $2, $2, $3", "lw $2, 4($2)", "bne $2, $0, 2f", "nop", "beq $0, $0, 3f", "ld $31, 0($29)",
        "2: jal fn_8061c", "addiu $4, $0, 1", "or $6, $2, $0", "ld $31, 0($29)", "3: or $2, $6, $0", "jr $31",
        "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// Takes `fn_88230()` and returns 1 if it lies in `0xa800_0000_0000_0000..0xa800_0100_0000_0000` or in kseg0
/// (`0xffff_ffff_8000_0000..0xffff_ffff_a000_0000`), else 0.
#[unsafe(export_name = "rb_fn_6167c")]
#[unsafe(link_section = ".text.fn_6167c")]
#[unsafe(naked)]
pub unsafe extern "C" fn address_in_window() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 0($29)", "jal fn_88230", "nop", "addiu $3, $0, -1",
        "addiu $1, $0, -11", "lui $6, 0xa000", "dsll32 $1, $1, 0x1b", "dli $4, 0xffa8", "sltu $1, $2, $1", "sltu $6, $2, $6",
        "dsll $4, $4, 0x10", "ld $31, 0($29)", "bne $1, $0, 2f", "ori $4, $4, 0x1", "dsll32 $3, $3, 0x0", "or $3, $3, $4",
        "dsll32 $3, $3, 0x8", "sltu $3, $2, $3", "bne $3, $0, 3f", "2: lui $5, 0x8000", "sltu $5, $2, $5", "bne $5, $0, 4f",
        "or $2, $0, $0", "bne $6, $0, 3f", "or $2, $0, $0", "4: jr $31", "daddiu $29, $29, 16", "3: beq $0, $0, 4b",
        "addiu $2, $0, 1", ".set at", ".set reorder"
    )
}

/// Stores `fn_61d6c(0)`, `fn_61d6c(3)`, `fn_61d6c(15)` and 0, one at a time through a local word, with `fn_6b45c(104, 4,
/// &w)`, then 108, 112 and 116.
#[unsafe(export_name = "rb_fn_6b760")]
#[unsafe(link_section = ".text.fn_6b760")]
#[unsafe(naked)]
pub unsafe extern "C" fn store_four_words() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 8($29)", "jal fn_61d6c", "or $4, $0, $0",
        "daddiu $6, $29, 0", "addiu $5, $0, 4", "addiu $4, $0, 104", "jal fn_6b45c", "sw $2, 0($29)", "jal fn_61d6c",
        "addiu $4, $0, 3", "daddiu $6, $29, 0", "addiu $5, $0, 4", "addiu $4, $0, 108", "jal fn_6b45c", "sw $2, 0($29)",
        "jal fn_61d6c", "addiu $4, $0, 15", "daddiu $6, $29, 0", "addiu $5, $0, 4", "addiu $4, $0, 112", "jal fn_6b45c",
        "sw $2, 0($29)", "daddiu $6, $29, 0", "addiu $5, $0, 4", "addiu $4, $0, 116", "jal fn_6b45c", "sw $0, 0($29)",
        "ld $31, 8($29)", "jr $31", "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// Calls `fn_6c808(a0, a1 & (1 << i) & 0xff)` for `i = 0..8` and returns the first negative result, else 0.
#[unsafe(export_name = "rb_fn_6c874")]
#[unsafe(link_section = ".text.fn_6c874")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_bits() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -48", "sd $19, 8($29)", "sd $16, 24($29)", "sd $17, 32($29)",
        "or $17, $4, $0", "sd $18, 0($29)", "or $18, $5, $0", "or $16, $0, $0", "sd $20, 16($29)", "addiu $20, $0, 8",
        "addiu $19, $0, 1", "sd $31, 40($29)", "3: sllv $5, $19, $16", "or $4, $17, $0", "and $5, $18, $5", "jal fn_6c808",
        "andi $5, $5, 0xff", "bltz $2, 2f", "addiu $16, $16, 1", "bne $16, $20, 3b", "or $2, $0, $0", "ld $18, 0($29)",
        "4: ld $19, 8($29)", "ld $31, 40($29)", "ld $20, 16($29)", "ld $16, 24($29)", "ld $17, 32($29)", "jr $31",
        "daddiu $29, $29, 48", "2: beq $0, $0, 4b", "ld $18, 0($29)", ".set at", ".set reorder"
    )
}

/// Folds the 240 bytes at `0xa800_0000_20f2_be62` (acc starts `0xa5`; each step rotates `acc ^ byte` left by one in 8 bits)
/// and returns it; calls `fn_6b280(1, 1, &w)` first when the word at `0xa800_0000_20f2_be60 + 248` is zero.
#[unsafe(export_name = "rb_fn_6b200")]
#[unsafe(link_section = ".text.fn_6b200")]
#[unsafe(naked)]
pub unsafe extern "C" fn checksum_240() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "sd $16, 8($29)", "lui $16, 0xa800", "lui $24, 0x20f3",
        "daddiu $16, $16, 0", "daddiu $24, $24, -16800", "dsll32 $16, $16, 0x0", "dadd $16, $16, $24", "lw $1, 248($16)",
        "beq $1, $0, 2f", "sd $31, 16($29)", "4: addiu $2, $0, 165", "daddiu $7, $16, 242", "daddiu $6, $16, 2",
        "ld $16, 8($29)", "3: lbu $3, 0($6)", "xor $3, $3, $2", "andi $3, $3, 0xff", "sra $2, $3, 0x7", "daddiu $6, $6, 1",
        "sll $3, $3, 0x1", "or $2, $2, $3", "bne $6, $7, 3b", "andi $2, $2, 0xff", "jr $31", "daddiu $29, $29, 32",
        "2: daddiu $6, $29, 0", "addiu $5, $0, 1", "jal fn_6b280", "addiu $4, $0, 1", "beq $0, $0, 4b", "ld $31, 16($29)",
        ".set at", ".set reorder"
    )
}

/// `(dst, src, n)`: appends `n` bytes of `src` to the string at `dst` as two hex digits each (`fn_6d28c`), then a NUL.
#[unsafe(export_name = "rb_fn_6d320")]
#[unsafe(link_section = ".text.fn_6d320")]
#[unsafe(naked)]
pub unsafe extern "C" fn append_hex() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -48", "sd $18, 24($29)", "sd $17, 16($29)", "or $17, $4, $0",
        "or $18, $5, $0", "sd $19, 8($29)", "sd $31, 0($29)", "jal fn_8f98c", "or $19, $6, $0", "sd $18, 32($29)",
        "addu $18, $19, $19", "daddu $17, $2, $17", "sd $16, 40($29)", "blez $19, 2f", "daddu $18, $17, $18",
        "addu $18, $19, $19", "ld $16, 32($29)", "daddu $18, $18, $17", "3: or $4, $17, $0", "jal fn_6d28c",
        "lbu $5, 0($16)", "daddiu $17, $17, 2", "bne $17, $18, 3b", "daddiu $16, $16, 1", "2: ld $16, 40($29)",
        "ld $19, 8($29)", "ld $31, 0($29)", "ld $17, 16($29)", "sb $0, 0($18)", "ld $18, 24($29)", "jr $31",
        "daddiu $29, $29, 48", ".set at", ".set reorder"
    )
}

/// Runs `fn_53f60(fn_53f50() & ~0x1000)` and `fn_52cac(0x9000_0000_1f00_0000, 6)`, clears bit 41 of the doubleword at
/// `0xaff10000 + 8 * (word at 0xa800_0000_20f2_518c)` and runs `fn_58100`.
#[unsafe(export_name = "rb_fn_50dfc")]
#[unsafe(link_section = ".text.fn_50dfc")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_int_bit() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 0($29)", "jal fn_53f50", "nop",
        "addiu $4, $0, -4097", "jal fn_53f60", "and $4, $2, $4", "addiu $5, $0, 6", "lui $4, 0x9000", "lui $6, 0x1f00",
        "dsll32 $4, $4, 0x0", "jal fn_52cac", "or $4, $4, $6", "lui $6, 0xa800", "lui $7, 0x20f2", "daddiu $6, $6, 0",
        "daddiu $7, $7, 20872", "dsll32 $6, $6, 0x0", "dadd $6, $6, $7", "lw $6, 4($6)", "lui $8, 0xaff1",
        "dsll $6, $6, 0x3", "addiu $7, $0, 1", "daddu $6, $6, $8", "dsll32 $7, $7, 0x9", "ld $5, 0($6)", "nor $7, $7, $0",
        "and $5, $5, $7", "jal fn_58100", "sd $5, 0($6)", "ld $31, 0($29)", "jr $31", "daddiu $29, $29, 16", ".set at",
        ".set reorder"
    )
}

/// `(a0)`: 0 when `a0` is 0; `a0` when `fn_8eb20(a0)` equals one of the eight words from `0x9fcc73e8` (full-register
/// compare); otherwise the address `0x9fc9a2b8`.
#[unsafe(export_name = "rb_fn_5e4f8")]
#[unsafe(link_section = ".text.fn_5e4f8")]
#[unsafe(naked)]
pub unsafe extern "C" fn pick_known() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $16, 0($29)", "sd $31, 8($29)", "jal fn_8eb20",
        "or $16, $4, $0", "lui $3, 0x9fca", "beq $16, $0, 2f", "ld $31, 8($29)", "lui $7, 0x9fcc", "lui $6, 0x0",
        "daddiu $6, $6, 0", "daddiu $7, $7, 29656", "dsll32 $6, $6, 0x0", "dadd $6, $6, $7", "daddiu $7, $6, 48",
        "daddiu $6, $6, 16", "4: lw $8, 0($6)", "beq $8, $2, 3f", "daddiu $6, $6, 4", "bne $6, $7, 4b", "nop",
        "daddiu $3, $3, -24112", "lui $2, 0x0", "daddiu $2, $2, 0", "dsll32 $2, $2, 0x0", "dadd $2, $2, $3",
        "beq $0, $0, 5f", "daddiu $2, $2, 232", "3: or $2, $16, $0", "5: ld $16, 0($29)", "jr $31", "daddiu $29, $29, 16",
        "2: beq $0, $0, 5b", "or $2, $0, $0", ".set at", ".set reorder"
    )
}

/// Zeroes CP0 registers 28, 29 and 26, then issues cache operation `0x1d` at 16 byte offsets of each 32 bytes over half of
/// `fn_4ae14()` bytes from `0xa800_0000_2000_0000`.
#[unsafe(export_name = "rb_fn_31d70")]
#[unsafe(link_section = ".text.fn_31d70")]
#[unsafe(naked)]
pub unsafe extern "C" fn sweep_dcache() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 8($29)", "jal fn_4ae14", "nop", "dsrl $3, $2, 0x1",
        "lui $2, 0xa800", "dsll $2, $2, 0x10", "ori $2, $2, 0x2000", "dsll $2, $2, 0x10", "daddu $3, $3, $2", "mtc0 $0, $28",
        "mtc0 $0, $29", "mtc0 $0, $26", "2: daddiu $2, $2, 32", "cache 0x1d, -32($2)", "cache 0x1d, -31($2)",
        "cache 0x1d, -28($2)", "cache 0x1d, -27($2)", "cache 0x1d, -24($2)", "cache 0x1d, -23($2)", "cache 0x1d, -20($2)",
        "cache 0x1d, -19($2)", "cache 0x1d, -16($2)", "cache 0x1d, -15($2)", "cache 0x1d, -12($2)", "cache 0x1d, -11($2)",
        "cache 0x1d, -8($2)", "cache 0x1d, -7($2)", "cache 0x1d, -4($2)", "sltu $1, $2, $3", "bne $1, $0, 2b",
        "cache 0x1d, -3($2)", "ld $31, 8($29)", "daddiu $29, $29, 16", "jr $31", "nop", ".set at", ".set reorder"
    )
}

/// The same with cache operation `0x1f`, 16 offsets of each 128 bytes and half of `fn_4add0()` bytes.
#[unsafe(export_name = "rb_fn_31e00")]
#[unsafe(link_section = ".text.fn_31e00")]
#[unsafe(naked)]
pub unsafe extern "C" fn sweep_scache() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 8($29)", "jal fn_4add0", "nop", "dsrl $3, $2, 0x1",
        "lui $2, 0xa800", "dsll $2, $2, 0x10", "ori $2, $2, 0x2000", "dsll $2, $2, 0x10", "daddu $3, $3, $2", "mtc0 $0, $28",
        "mtc0 $0, $29", "mtc0 $0, $26", "2: daddiu $2, $2, 128", "cache 0x1f, -128($2)", "cache 0x1f, -127($2)",
        "cache 0x1f, -112($2)", "cache 0x1f, -111($2)", "cache 0x1f, -96($2)", "cache 0x1f, -95($2)", "cache 0x1f, -80($2)",
        "cache 0x1f, -79($2)", "cache 0x1f, -64($2)", "cache 0x1f, -63($2)", "cache 0x1f, -48($2)", "cache 0x1f, -47($2)",
        "cache 0x1f, -32($2)", "cache 0x1f, -31($2)", "cache 0x1f, -16($2)", "sltu $1, $2, $3", "bne $1, $0, 2b",
        "cache 0x1f, -15($2)", "ld $31, 8($29)", "daddiu $29, $29, 16", "jr $31", "nop", ".set at", ".set reorder"
    )
}

/// `(c)`: waits for bit 5 of the status byte at +5 of the UART the pointer at `0x9fcc73d8` names, then stores `c` at +0;
/// runs `fn_5dc04(0)` first when the word at `0xa800_0000_20f2_6898` is zero.
#[unsafe(export_name = "rb_fn_5e800")]
#[unsafe(link_section = ".text.fn_5e800")]
#[unsafe(naked)]
pub unsafe extern "C" fn uart_putc() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "lui $1, 0xa800", "lui $2, 0x20f2", "daddiu $1, $1, 0",
        "daddiu $2, $2, 24520", "dsll32 $1, $1, 0x0", "sd $16, 0($29)", "lui $16, 0x0", "dadd $1, $1, $2", "lui $24, 0x9fcc",
        "daddiu $16, $16, 0", "lw $1, 2256($1)", "sd $4, 8($29)", "daddiu $24, $24, 29656", "dsll32 $16, $16, 0x0",
        "sd $31, 16($29)", "dadd $16, $16, $24", "beq $1, $0, 2f", "ld $16, 0($16)", "5: lbu $2, 5($16)",
        "andi $2, $2, 0x20", "bne $2, $0, 3f", "nop", "4: lbu $3, 5($16)", "andi $3, $3, 0x20", "beq $3, $0, 4b", "nop",
        "3: sb $4, 0($16)", "ld $16, 0($29)", "jr $31", "daddiu $29, $29, 32", "2: jal fn_5dc04", "or $4, $0, $0",
        "ld $31, 16($29)", "beq $0, $0, 5b", "ld $4, 8($29)", ".set at", ".set reorder"
    )
}

/// `(dst, v)`: stores the two hexadecimal digit characters of `v`, high nibble first, at `dst`; the digits are the 16 bytes
/// at `0x9fc9d6b0`, which SGI's copies to its frame first.
#[unsafe(export_name = "rb_fn_6d28c")]
#[unsafe(link_section = ".text.fn_6d28c")]
#[unsafe(naked)]
pub unsafe extern "C" fn hex_pair() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $7, 0x0", "lui $8, 0x9fca", "daddiu $7, $7, 0", "daddiu $8, $8, -10776",
        "dsll32 $7, $7, 0x0", "dadd $7, $7, $8", "daddiu $29, $29, -32", "ld $6, 200($7)", "sd $6, 0($29)",
        "sra $3, $5, 0x4", "ld $6, 208($7)", "andi $3, $3, 0xf", "lbu $7, 216($7)", "addiu $1, $0, -4", "daddu $3, $29, $3",
        "sb $7, 16($29)", "sd $6, 8($29)", "andi $6, $3, 0x3", "and $3, $1, $3", "andi $5, $5, 0xf", "lw $3, 0($3)",
        "dsll $6, $6, 0x3", "daddu $5, $29, $5", "sll $6, $6, 0x0", "andi $2, $5, 0x3", "sllv $3, $3, $6", "and $1, $1, $5",
        "srl $3, $3, 0x18", "sb $3, 0($4)", "dsll $2, $2, 0x3", "lw $1, 0($1)", "sll $2, $2, 0x0", "sllv $1, $1, $2",
        "srl $1, $1, 0x18", "daddiu $29, $29, 32", "jr $31", "sb $1, 1($4)", ".set at", ".set reorder"
    )
}

/// Stores `0x1fc00000` in the doubleword at `0xa800_0000_20f2_68a8 + 2120` and runs `fn_61934`; on failure stores
/// `0x1fe00000` and tries again, then calls `fn_8bab0`. Returns 1 for a success, else 0.
#[unsafe(export_name = "rb_fn_62d3c")]
#[unsafe(link_section = ".text.fn_62d3c")]
#[unsafe(naked)]
pub unsafe extern "C" fn find_flash_window() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "lui $2, 0xa800", "lui $3, 0x20f2", "daddiu $2, $2, 0",
        "daddiu $3, $3, 26792", "dsll32 $2, $2, 0x0", "sd $31, 0($29)", "dadd $2, $2, $3", "lui $1, 0x1fc0", "jal fn_61934",
        "sd $1, 2120($2)", "beq $2, $0, 2f", "addiu $2, $0, 1", "3: ld $31, 0($29)", "jr $31", "daddiu $29, $29, 16",
        "2: lui $4, 0xa800", "lui $5, 0x20f2", "daddiu $4, $4, 0", "daddiu $5, $5, 26792", "dsll32 $4, $4, 0x0",
        "dadd $4, $4, $5", "lui $3, 0x1fe0", "jal fn_61934", "sd $3, 2120($4)", "bne $2, $0, 3b", "addiu $2, $0, 1",
        "lui $6, 0x1fe0", "lui $4, 0x0", "lui $5, 0x9fca", "daddiu $4, $4, 0", "daddiu $5, $5, -17760", "dsll32 $4, $4, 0x0",
        "dadd $4, $4, $5", "lui $5, 0x1fc0", "jal fn_8bab0", "daddiu $4, $4, 976", "beq $0, $0, 3b", "or $2, $0, $0",
        ".set at", ".set reorder"
    )
}

/// `(a0)`: walks the doublewords at the pointer stored at `0xa800_0000_20f3_09c0` until one is zero, calling `fn_860d0(a0,
/// entry)` and returning the first nonzero result; 0 if none.
#[unsafe(export_name = "rb_fn_86034")]
#[unsafe(link_section = ".text.fn_86034")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_table_entries() {
    naked_asm!(
        ".set noreorder", ".set noat", "addiu $25, $0, 2496", "addiu $24, $0, 0", "daddiu $29, $29, -32", "sd $16, 16($29)",
        "lui $16, 0xa800", "daddu $16, $16, $24", "lui $24, 0x20f3", "daddu $24, $24, $25", "dsll32 $16, $16, 0x0",
        "dadd $16, $16, $24", "ld $16, 0($16)", "sd $31, 0($29)", "sd $17, 8($29)", "beq $16, $0, 2f", "or $17, $4, $0",
        "or $7, $0, $0", "ld $25, 0($16)", "beq $25, $0, 3f", "nop", "5: or $4, $17, $0", "addiu $31, $0, 8",
        "daddu $16, $16, $31", "jal fn_860d0", "ld $5, -8($16)", "bne $2, $0, 4f", "or $7, $2, $0", "ld $1, 0($16)",
        "bne $1, $0, 5b", "4: or $2, $7, $0", "6: ld $31, 0($29)", "ld $16, 16($29)", "ld $17, 8($29)", "jr $31",
        "daddiu $29, $29, 32", "3: beq $0, $0, 6b", "or $2, $7, $0", "2: or $7, $0, $0", "beq $0, $0, 4b", "nop", ".set at",
        ".set reorder"
    )
}

/// `fn_52c68(0x9000_0000_1f00_0000, 6, 41)`; sets bit 41 of `0xaff10000 + 8 * (word at 0xa800_0000_20f2_518c)`;
/// `fn_52c68(..., 7, 57)` if `fn_5c09c()` is 2 or more; then `fn_58100` and `fn_53f60(fn_53f50() | 0x1000)`.
#[unsafe(export_name = "rb_fn_50d48")]
#[unsafe(link_section = ".text.fn_50d48")]
#[unsafe(naked)]
pub unsafe extern "C" fn bridge_enable() {
    naked_asm!(
        ".set noreorder", ".set noat", "addiu $6, $0, 41", "addiu $5, $0, 6", "lui $7, 0x1f00", "lui $4, 0x9000",
        "daddiu $29, $29, -16", "dsll32 $4, $4, 0x0", "sd $31, 0($29)", "jal fn_52c68", "or $4, $4, $7", "lui $6, 0xa800",
        "lui $7, 0x20f2", "daddiu $6, $6, 0", "daddiu $7, $7, 20872", "dsll32 $6, $6, 0x0", "dadd $6, $6, $7",
        "lw $6, 4($6)", "lui $7, 0xaff1", "dsll $6, $6, 0x3", "daddu $6, $6, $7", "addiu $7, $0, 1", "ld $5, 0($6)",
        "dsll32 $7, $7, 0x9", "or $5, $5, $7", "jal fn_5c09c", "sd $5, 0($6)", "slti $7, $2, 2", "beq $7, $0, 2f",
        "lui $4, 0x9000", "3: jal fn_58100", "nop", "jal fn_53f50", "nop", "jal fn_53f60", "ori $4, $2, 0x1000",
        "ld $31, 0($29)", "jr $31", "daddiu $29, $29, 16", "2: lui $5, 0x1f00", "dsll32 $4, $4, 0x0", "addiu $6, $0, 57",
        "or $4, $4, $5", "jal fn_52c68", "addiu $5, $0, 7", "beq $0, $0, 3b", "nop", ".set at", ".set reorder"
    )
}

/// `(p, f, q)`: sets bits 15:12 and 3:0 of word 9 of `q` from `f | 0x3000` or `f | 0x4000` by `p`'s word 1; then
/// `fn_6aac4(p, f, 4)` for `0xc001` in bits 27:12 of `q`'s word 1, or `fn_6aac4(p, f, 3)` and `fn_529e4(q)` for `0xc002`.
#[unsafe(export_name = "rb_fn_6aaf8")]
#[unsafe(link_section = ".text.fn_6aaf8")]
#[unsafe(naked)]
pub unsafe extern "C" fn update_class() {
    naked_asm!(
        ".set noreorder", ".set noat", "lw $9, 4($6)", "lw $8, 36($6)", "lw $1, 4($4)", "lw $2, 4($4)", "ori $3, $5, 0x3000",
        "daddiu $29, $29, -16", "srl $2, $2, 0xc", "srl $1, $1, 0x1c", "andi $2, $2, 0xffff", "sd $16, 0($29)",
        "or $16, $6, $0", "sll $2, $2, 0x4", "addiu $10, $0, -1", "or $1, $1, $2", "dsll $10, $10, 0x10", "sltiu $1, $1, 3",
        "ori $6, $5, 0x4000", "ori $10, $10, 0xff0", "sd $31, 8($29)", "beq $1, $0, 2f", "and $8, $8, $10", "beq $0, $0, 3f",
        "or $8, $8, $3", "2: or $8, $8, $6", "3: dli $7, 0xc001", "srl $6, $9, 0xc", "andi $6, $6, 0xffff", "beq $6, $7, 4f",
        "sw $8, 36($16)", "dli $7, 0xc002", "beq $6, $7, 5f", "ld $31, 8($29)", "6: ld $16, 0($29)", "jr $31",
        "daddiu $29, $29, 16", "5: jal fn_6aac4", "addiu $6, $0, 3", "jal fn_529e4", "or $4, $16, $0", "beq $0, $0, 6b",
        "ld $31, 8($29)", "4: jal fn_6aac4", "addiu $6, $0, 4", "beq $0, $0, 6b", "ld $31, 8($29)", ".set at",
        ".set reorder"
    )
}

/// `(p, slot)`: 0 when `fn_6b098` says the slot is not ready; else probes `fn_71414` at offsets 4, 0x4c and 0x24 of the
/// slot's window and, if one answers, clears bits 17:16, 8:5 and 1 of the slot's word 67 and returns 0; 1 if none answers.
#[unsafe(export_name = "rb_fn_6b0d4")]
#[unsafe(link_section = ".text.fn_6b0d4")]
#[unsafe(naked)]
pub unsafe extern "C" fn probe_slot() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "sd $4, 8($29)", "sd $16, 16($29)", "sd $31, 24($29)",
        "jal fn_6b098", "or $16, $5, $0", "beq $2, $0, 2f", "lui $5, 0x1000", "dsll $4, $16, 0x18", "addiu $6, $0, -7",
        "dsll32 $6, $6, 0x1c", "daddu $4, $4, $5", "addiu $5, $0, 4", "or $4, $4, $6", "sd $4, 0($29)", "jal fn_71414",
        "daddiu $4, $4, 4", "beq $2, $0, 3f", "5: ld $7, 8($29)", "6: andi $8, $16, 0x7", "dsll $8, $8, 0x6",
        "daddu $7, $7, $8", "addiu $8, $0, -1", "lw $9, 300($7)", "lw $6, 268($7)", "dsll $8, $8, 0x12",
        "ori $8, $8, 0xfe1d", "or $2, $0, $0", "and $6, $6, $8", "sw $6, 268($7)", "4: ld $31, 24($29)", "ld $16, 16($29)",
        "jr $31", "daddiu $29, $29, 32", "2: beq $0, $0, 4b", "or $2, $0, $0", "3: ld $4, 0($29)", "addiu $5, $0, 4",
        "jal fn_71414", "daddiu $4, $4, 76", "bne $2, $0, 5b", "ld $4, 0($29)", "addiu $5, $0, 4", "jal fn_71414",
        "daddiu $4, $4, 36", "bne $2, $0, 6b", "ld $7, 8($29)", "beq $0, $0, 4b", "addiu $2, $0, 1", ".set at",
        ".set reorder"
    )
}

/// `(n)`: waits for bit 6 of UART `n`'s status, sets the divisor from `fn_5e494` of the table entry's word at +8, 8 data
/// bits and the FIFO, and records the entry's address plus 40 in two fields of the entry.
#[unsafe(export_name = "rb_fn_5e890")]
#[unsafe(link_section = ".text.fn_5e890")]
#[unsafe(naked)]
pub unsafe extern "C" fn uart_setup() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $25, 0x20f2", "daddiu $25, $25, 24520", "dsll $24, $4, 0x4",
        "daddiu $29, $29, -32", "sd $17, 8($29)", "lui $17, 0xa800", "daddu $24, $24, $4", "dsll $24, $24, 0x2",
        "daddiu $17, $17, 0", "dsll32 $17, $17, 0x0", "dsubu $24, $24, $4", "dsll $24, $24, 0x4", "dadd $17, $17, $25",
        "sd $16, 0($29)", "daddu $17, $17, $24", "ld $16, 0($17)", "lbu $1, 5($16)", "andi $1, $1, 0x40", "or $5, $4, $0",
        "bne $1, $0, 2f", "sd $31, 16($29)", "3: lbu $24, 5($16)", "andi $24, $24, 0x40", "beq $24, $0, 3b", "nop",
        "2: jal fn_5e494", "lw $4, 8($17)", "addiu $7, $0, 128", "blez $2, 4f", "ld $31, 16($29)", "daddiu $25, $17, 40",
        "sb $7, 3($16)", "sra $6, $2, 0x8", "sb $6, 1($16)", "sb $2, 0($16)", "addiu $5, $0, 6", "sb $5, 7($16)",
        "addiu $4, $0, 3", "sb $4, 3($16)", "sb $0, 1($16)", "sb $4, 4($16)", "addiu $3, $0, 1", "sb $3, 2($16)",
        "addiu $1, $0, 7", "sb $1, 2($16)", "sd $25, 24($17)", "sd $25, 32($17)", "4: ld $16, 0($29)", "ld $17, 8($29)",
        "jr $31", "daddiu $29, $29, 32", ".set at", ".set reorder"
    )
}
