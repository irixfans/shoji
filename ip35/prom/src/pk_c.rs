//! Work package c: leaf routines slice 2 runs. SGI's instructions in `naked_asm` unless Rust retires SGI's count
//! (a delay slot Rust leaves empty costs one). Specified in docs/research/specs/spec-ip35prom-c.md.

use core::arch::naked_asm;

use crate::hw::{rd8, wr64};

/// Returns 1.
#[unsafe(export_name = "rb_fn_29ebc")]
#[unsafe(link_section = ".text.fn_29ebc")]
#[unsafe(naked)]
pub unsafe extern "C" fn one_a() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "li $v0, 1")
}

/// Returns 1.
#[unsafe(export_name = "rb_fn_683b0")]
#[unsafe(link_section = ".text.fn_683b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn one_b() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "li $v0, 1")
}

/// Returns 0.
#[unsafe(export_name = "rb_fn_30ccc")]
#[unsafe(link_section = ".text.fn_30ccc")]
#[unsafe(naked)]
pub unsafe extern "C" fn zero() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "move $v0, $zero")
}

/// True when bits 5:4 of the word at `rec + 36` are zero.
#[unsafe(export_name = "rb_fn_4c81c")]
#[unsafe(link_section = ".text.fn_4c81c")]
#[unsafe(naked)]
pub unsafe extern "C" fn mode_is_zero(_rec: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        "lw $v0, 36($a0)",
        "srl $v0, $v0, 4",
        "andi $v0, $v0, 3",
        "jr $ra",
        "sltiu $v0, $v0, 1",
    )
}

/// Stores `value` at `*table + 4 * (2 * index as a signed 32-bit number)`.
#[unsafe(export_name = "rb_fn_132b8")]
#[unsafe(link_section = ".text.fn_132b8")]
#[unsafe(naked)]
pub unsafe extern "C" fn table_store8(_table: u64, _index: u64, _value: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "ld $at, 0($a0)",
        "sll $v0, $a1, 1",
        "dsll $v0, $v0, 2",
        "daddu $at, $at, $v0",
        "jr $ra",
        "sd $a2, 0($at)",
    )
}

/// Bit 0 of the word at `base + 64 * (n & 7) + 284`.
#[unsafe(export_name = "rb_fn_4bdd4")]
#[unsafe(link_section = ".text.fn_4bdd4")]
#[unsafe(naked)]
pub unsafe extern "C" fn slot_flag(_base: u64, _n: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        "andi $v0, $a1, 7",
        "dsll $v0, $v0, 6",
        "daddu $v0, $a0, $v0",
        "lw $v0, 284($v0)",
        "jr $ra",
        "andi $v0, $v0, 1",
    )
}

/// Sets bits 2:1 of the word at `*(rec + 8) + 4` and stores 0xff00 at `+ 12`.
#[unsafe(export_name = "rb_fn_2c7a4")]
#[unsafe(link_section = ".text.fn_2c7a4")]
#[unsafe(naked)]
pub unsafe extern "C" fn enable_bits(_rec: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "ld $v0, 8($a0)",
        "lw $v1, 4($v0)",
        "ori $v1, $v1, 6",
        "sw $v1, 4($v0)",
        "li $at, 0xff00",
        "jr $ra",
        "sw $at, 12($v0)",
    )
}

/// A zero doubleword to local scratch 3 (`+0x1608018`), as `0x066dc` does.
#[unsafe(export_name = "rb_fn_641b8")]
#[unsafe(link_section = ".text.fn_641b8")]
#[inline(never)]
pub unsafe extern "C" fn clear_scratch3_b() {
    unsafe { wr64(0x9200_0000_0160_8018, 0) }
}

/// The 24-bit little-endian number at `p`.
#[unsafe(export_name = "rb_fn_1c9b4")]
#[unsafe(link_section = ".text.fn_1c9b4")]
#[inline(never)]
pub unsafe extern "C" fn load24(p: u64) -> u64 {
    unsafe { (rd8(p) as u32 + ((rd8(p + 1) as u32) << 8) + ((rd8(p + 2) as u32) << 16)) as u64 }
}

/// The byte at `base + (offset as u32)`, or 0 when `base` is null.
#[unsafe(export_name = "rb_fn_29df0")]
#[unsafe(link_section = ".text.fn_29df0")]
#[unsafe(naked)]
pub unsafe extern "C" fn byte_at(_base: u64, _offset: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        "beqz $a0, 1f",
        "move $v0, $zero",
        "dsll32 $v0, $a1, 0",
        "dsrl32 $v0, $v0, 0",
        "daddu $v0, $v0, $a0",
        "lbu $v0, 0($v0)",
        "1:",
        "jr $ra",
        "nop",
    )
}

/// Stores byte `value` at `base + 0x20000 + 368` when `flag` is set, else at `+ 376`.
#[unsafe(export_name = "rb_fn_2afc0")]
#[unsafe(link_section = ".text.fn_2afc0")]
#[unsafe(naked)]
pub unsafe extern "C" fn store_byte_pair(_base: u64, _value: u64, _flag: u64) {
    naked_asm!(
        ".set noreorder",
        "lui $a4, 2",
        "beqz $a2, 1f",
        "daddu $a4, $a0, $a4",
        "sb $a1, 368($a4)",
        "jr $ra",
        "nop",
        "1:",
        "jr $ra",
        "sb $a1, 376($a4)",
    )
}

/// `(((a < 3 ? 2a + 2 : a + 4) + 16 b) << 20` as a signed 32-bit number.
#[unsafe(export_name = "rb_fn_2c0d8")]
#[unsafe(link_section = ".text.fn_2c0d8")]
#[unsafe(naked)]
pub unsafe extern "C" fn pack_fields(_a: u64, _b: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "slti $at, $a0, 3",
        "addu $a4, $a0, $a0",
        "bnez $at, 1f",
        "addiu $a4, $a4, 2",
        "addiu $a4, $a0, 4",
        "1:",
        "sll $v0, $a1, 4",
        "addu $v0, $a4, $v0",
        "jr $ra",
        "sll $v0, $v0, 20",
    )
}

/// Sets the word at `rec + 320` to 1 and clears those at `+ 432` and `+ 424` when it was zero; returns 1 either way.
#[unsafe(export_name = "rb_fn_67d28")]
#[unsafe(link_section = ".text.fn_67d28")]
#[unsafe(naked)]
pub unsafe extern "C" fn claim(_rec: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lw $at, 320($a0)",
        "beqz $at, 1f",
        "li $v0, 1",
        "jr $ra",
        "nop",
        "1:",
        "sw $v0, 320($a0)",
        "sw $zero, 432($a0)",
        "jr $ra",
        "sw $zero, 424($a0)",
    )
}

/// 1 unless the word at `base + 24 * index + 328` is -1.
#[unsafe(export_name = "rb_fn_0d7b8")]
#[unsafe(link_section = ".text.fn_0d7b8")]
#[unsafe(naked)]
pub unsafe extern "C" fn entry_in_use(_base: u64, _index: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dsll $at, $a1, 2",
        "dsubu $at, $at, $a1",
        "dsll $at, $at, 3",
        "daddu $at, $a0, $at",
        "lw $at, 328($at)",
        "li $v0, -1",
        "beq $at, $v0, 1f",
        "li $v0, 1",
        "jr $ra",
        "nop",
        "1:",
        "jr $ra",
        "move $v0, $zero",
    )
}

/// Four window addresses in the record at `rec + 164..180`, from the base in the word at `rec + 152`.
#[unsafe(export_name = "rb_fn_13280")]
#[unsafe(link_section = ".text.fn_13280")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_windows(_rec: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lw $at, 152($a0)",
        "lui $a1, 2",
        "lui $v0, 1",
        "sll $at, $at, 16",
        "ori $v1, $v0, 0x100",
        "addu $a1, $at, $a1",
        "sw $a1, 176($a0)",
        "addu $v1, $at, $v1",
        "sw $v1, 172($a0)",
        "addu $v0, $at, $v0",
        "sw $v0, 168($a0)",
        "addiu $at, $at, 256",
        "jr $ra",
        "sw $at, 164($a0)",
    )
}

/// Parity of the 64-bit argument.
#[unsafe(export_name = "rb_fn_038a0")]
#[unsafe(link_section = ".text.fn_038a0")]
#[unsafe(naked)]
pub unsafe extern "C" fn parity64(_x: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        "dsrl32 $v0, $a0, 0",
        "xor $a0, $a0, $v0",
        "dsrl $v0, $a0, 16",
        "xor $a0, $a0, $v0",
        "dsrl $v0, $a0, 8",
        "xor $a0, $a0, $v0",
        "dsrl $v0, $a0, 4",
        "xor $a0, $a0, $v0",
        "dsrl $v0, $a0, 2",
        "xor $a0, $a0, $v0",
        "dsrl $v0, $a0, 1",
        "xor $a0, $a0, $v0",
        "jr $ra",
        "andi $v0, $a0, 1",
    )
}

/// A fixed register sequence on the record at `rec`: control words 0x28, 0x2c, 0x3c and 0x34 set up for a device.
#[unsafe(export_name = "rb_fn_2b094")]
#[unsafe(link_section = ".text.fn_2b094")]
#[unsafe(naked)]
pub unsafe extern "C" fn device_setup(_rec: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "li $a2, 1",
        "sw $a2, 40($a0)",
        "sw $zero, 40($a0)",
        "lw $v1, 44($a0)",
        "lui $a1, 0x4000",
        "nor $a1, $a1, $zero",
        "lui $v0, 7",
        "and $v1, $v1, $a1",
        "sw $v1, 44($a0)",
        "ori $v0, $v0, 0xae5e",
        "sw $v0, 40($a0)",
        "lui $at, 0x30",
        "sw $zero, 60($a0)",
        "ori $at, $at, 0xc0",
        "jr $ra",
        "sw $at, 52($a0)",
    )
}

/// Replaces bits 5:0 of node `n`'s register at `+0x1c00128` (stride `1 << 33`) with those of `v`.
#[unsafe(export_name = "rb_fn_4e878")]
#[unsafe(link_section = ".text.fn_4e878")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_low6(_n: u64, _v: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0x9200",
        "lui $a2, 0x1c0",
        "dsll32 $v1, $v1, 0",
        "dsll32 $v0, $a0, 1",
        "or $v1, $v1, $a2",
        "daddu $v0, $v0, $v1",
        "ld $v1, 296($v0)",
        "li $a0, -64",
        "andi $at, $a1, 0x3f",
        "and $v1, $v1, $a0",
        "or $at, $at, $v1",
        "jr $ra",
        "sd $at, 296($v0)",
    )
}

/// Node `n`'s four registers at `+0x1c00100..0x118` and `+0x1800010`, set to all ones and `0xff01`.
#[unsafe(export_name = "rb_fn_4ee60")]
#[unsafe(link_section = ".text.fn_4ee60")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_node_regs(_n: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dsll32 $a0, $a0, 1",
        "lui $a1, 0x9200",
        "lui $v0, 0x1c0",
        "dsll32 $a1, $a1, 0",
        "lui $a2, 0x180",
        "or $v0, $a1, $v0",
        "or $a1, $a1, $a2",
        "daddu $v0, $a0, $v0",
        "li $v1, -1",
        "daddu $a0, $a0, $a1",
        "sd $v1, 256($v0)",
        "sd $v1, 16($a0)",
        "li $at, 0xff01",
        "sd $at, 272($v0)",
        "jr $ra",
        "sd $at, 280($v0)",
    )
}

/// Node `n`'s 480-byte table at `+0x1c00400`, cleared.
#[unsafe(export_name = "rb_fn_4e838")]
#[unsafe(link_section = ".text.fn_4e838")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_node_table(_n: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dsll32 $a4, $a0, 1",
        "lui $a2, 0x9200",
        "lui $a5, 0x1c0",
        "dsll32 $a2, $a2, 0",
        "daddiu $a3, $a4, 480",
        "or $a2, $a2, $a5",
        "daddu $a3, $a2, $a3",
        "daddu $a2, $a2, $a4",
        "1:",
        "sd $zero, 1024($a2)",
        "sd $zero, 1032($a2)",
        "daddiu $a2, $a2, 32",
        "sd $zero, 1008($a2)",
        "bne $a2, $a3, 1b",
        "sd $zero, 1016($a2)",
        "jr $ra",
        "nop",
    )
}

/// Length of the zero-terminated string at `s`.
#[unsafe(export_name = "rb_fn_675a0")]
#[unsafe(link_section = ".text.fn_675a0")]
#[unsafe(naked)]
pub unsafe extern "C" fn str_len(_s: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lbu $at, 0($a0)",
        "beqz $at, 2f",
        "move $v0, $zero",
        "move $v0, $zero",
        "1:",
        "lbu $v1, 1($a0)",
        "daddiu $a0, $a0, 1",
        "bnez $v1, 1b",
        "daddiu $v0, $v0, 1",
        "2:",
        "jr $ra",
        "nop",
    )
}

/// Copies the zero-terminated string at `src` to `dst`, terminator included; returns `dst`.
#[unsafe(export_name = "rb_fn_675c8")]
#[unsafe(link_section = ".text.fn_675c8")]
#[unsafe(naked)]
pub unsafe extern "C" fn str_copy(_dst: u64, _src: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "move $v0, $a0",
        "move $a5, $a1",
        "b 2f",
        "move $a4, $a0",
        "1:",
        "daddiu $a4, $a4, 1",
        "2:",
        "lbu $at, 0($a5)",
        "daddiu $a5, $a5, 1",
        "bnez $at, 1b",
        "sb $at, 0($a4)",
        "jr $ra",
        "nop",
    )
}

/// Copies at most `n` bytes of the string at `src` to `dst`, stopping after the terminator; returns `dst`.
#[unsafe(export_name = "rb_fn_18514")]
#[unsafe(link_section = ".text.fn_18514")]
#[unsafe(naked)]
pub unsafe extern "C" fn str_copy_n(_dst: u64, _src: u64, _n: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "move $v0, $a0",
        "move $a6, $a0",
        "b 4f",
        "move $a5, $zero",
        "1:",
        "lbu $at, 0($a1)",
        "daddiu $a1, $a1, 1",
        "beqz $at, 2f",
        "sb $at, -1($a6)",
        "sltu $v1, $a5, $a2",
        "addiu $a5, $a5, 1",
        "3:",
        "bnez $v1, 1b",
        "daddiu $a6, $a6, 1",
        "2:",
        "jr $ra",
        "nop",
        "4:",
        "sltu $v1, $a5, $a2",
        "b 3b",
        "addiu $a5, $a5, 1",
    )
}

/// The caller's `ra`, `sp`, `s8` and `s0..s7` saved into the buffer at `a0`; returns 0 (a save point).
#[unsafe(export_name = "rb_fn_6b8c0")]
#[unsafe(link_section = ".text.fn_6b8c0")]
#[unsafe(naked)]
pub unsafe extern "C" fn save_context(_buf: u64) -> u64 {
    naked_asm!(
        "# leasm: outline",
        ".set noreorder",
        "sd $ra, 0($a0)",
        "move $v0, $zero",
        "sd $sp, 8($a0)",
        "sd $s8, 16($a0)",
        "sd $s0, 24($a0)",
        "sd $s1, 32($a0)",
        "sd $s2, 40($a0)",
        "sd $s3, 48($a0)",
        "sd $s4, 56($a0)",
        "sd $s5, 64($a0)",
        "sd $s6, 72($a0)",
        "jr $ra",
        "sd $s7, 80($a0)",
    )
}

/// The low nibble of the doubleword at `+32` of node `n`'s block, whose base the global pointer table holds.
#[unsafe(export_name = "rb_fn_53208")]
#[unsafe(link_section = ".text.fn_53208")]
#[unsafe(naked)]
pub unsafe extern "C" fn node_nibble(_n: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        "ld $v1, -32432($gp)",
        "dsll32 $v0, $a0, 1",
        "daddu $v0, $v0, $v1",
        "ld $v0, 32($v0)",
        "jr $ra",
        "andi $v0, $v0, 0xf",
    )
}

/// The processor interface's CPU number register as a signed 16-bit number.
#[unsafe(export_name = "rb_fn_17268")]
#[unsafe(link_section = ".text.fn_17268")]
#[unsafe(naked)]
pub unsafe extern "C" fn cpu_number16() -> u64 {
    naked_asm!(
        ".set noreorder",
        "lui $v0, 0x9200",
        "lui $v1, 0x100",
        "ori $v1, $v1, 0x20",
        "dsll32 $v0, $v0, 0",
        "or $v0, $v0, $v1",
        "ld $v0, 0($v0)",
        "dsll32 $v0, $v0, 0x10",
        "jr $ra",
        "dsra32 $v0, $v0, 0x10",
    )
}

/// Stores 0xff01 to node `n`'s register at `+0x1c00118` (stride `1 << 33`).
#[unsafe(export_name = "rb_fn_4dbec")]
#[unsafe(link_section = ".text.fn_4dbec")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_node_reg(_n: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0x9200",
        "lui $a1, 0x1c0",
        "dsll32 $v1, $v1, 0",
        "dsll32 $v0, $a0, 1",
        "or $v1, $v1, $a1",
        "daddu $v0, $v0, $v1",
        "li $at, 0xff01",
        "jr $ra",
        "sd $at, 280($v0)",
    )
}

/// Stores `0x07f80000` to local scratch 1 (`+0x1608008`).
#[unsafe(export_name = "rb_fn_0125c")]
#[unsafe(link_section = ".text.fn_0125c")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_scratch1() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v0, 0x9200",
        "dsll $v0, $v0, 16",
        "ori $v0, $v0, 0x100",
        "dsll $v0, $v0, 16",
        "lui $v1, 0x7f8",
        "lui $at, 0x61",
        "daddu $at, $at, $v0",
        "sd $v1, -32760($at)",
        "jr $ra",
        "nop",
    )
}

/// Bits 39:32 of the local block's doubleword at `+0x1600000`.
#[cfg(target_endian = "big")]
#[unsafe(export_name = "rb_fn_6b5d0")]
#[unsafe(link_section = ".text.fn_6b5d0")]
#[unsafe(naked)]
pub unsafe extern "C" fn local_byte() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v0, 0x9200",
        "li $at, 255",
        "dsll $v0, $v0, 16",
        "ori $v0, $v0, 0x160",
        "dsll32 $at, $at, 0",
        "dsll $v0, $v0, 16",
        "ld $v0, 0($v0)",
        "and $v0, $v0, $at",
        "jr $ra",
        "dsrl32 $v0, $v0, 0",
    )
}

/// Bits 39:32 of the local block's doubleword at `+0x1600000`, read in SGI's order (a little-endian load reverses the register).
#[cfg(target_endian = "little")]
#[unsafe(export_name = "rb_fn_6b5d0")]
#[unsafe(link_section = ".text.fn_6b5d0")]
#[inline(never)]
pub unsafe extern "C" fn local_byte() -> u64 {
    unsafe { (crate::hw::rd_bedrock(0x9200_0000_0160_0000) >> 32) & 0xff }
}

/// 1 when `x` is one of the six words at `*(gp - 31480) + 0xb0000 - 3104`.
#[unsafe(export_name = "rb_fn_2c768")]
#[unsafe(link_section = ".text.fn_2c768")]
#[unsafe(naked)]
pub unsafe extern "C" fn in_word_table(_x: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        "ld $v0, -31480($gp)",
        "lui $a3, 0xb",
        "daddiu $a4, $v0, 24",
        "daddu $v0, $a3, $v0",
        "daddu $a3, $a3, $a4",
        "1:",
        "lw $v1, -3104($v0)",
        "beq $v1, $a0, 2f",
        "daddiu $v0, $v0, 4",
        "bne $v0, $a3, 1b",
        "nop",
        "move $v0, $zero",
        "jr $ra",
        "nop",
        "2:",
        "jr $ra",
        "li $v0, 1",
    )
}

/// Stores `value` to this processor's slot: `0x9000_0000_1000_00c0 + 8 * cpu_number`. Uses `k0` and `k1`.
#[unsafe(export_name = "rb_fn_6b54c")]
#[unsafe(link_section = ".text.fn_6b54c")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_cpu_slot(_value: u64) {
    naked_asm!(
        ".set noreorder",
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
        "b 1f",
        "dsll $k1, $k1, 3",
        "1:",
        "daddu $k0, $k0, $k1",
        "or $k1, $zero, $a0",
        "sd $k1, 0($k0)",
        "jr $ra",
        "nop",
    )
}

/// One step of a 16-bit table-driven checksum: the halfword at `entry[(a ^ b) & 0xff]` xor `a >> 8`, in 16 bits.
#[cfg(target_endian = "big")]
#[unsafe(export_name = "rb_fn_0d700")]
#[unsafe(link_section = ".text.fn_0d700")]
#[unsafe(naked)]
pub unsafe extern "C" fn crc16_step(_a: u64, _b: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        "lui $v0, 0xc",
        "xor $a1, $a1, $a0",
        "lui $a2, 0x1fc9",
        "lui $v1, 0xc000",
        "daddiu $a2, $a2, -22184",
        "daddiu $v1, $v1, 0",
        "andi $a1, $a1, 0xff",
        "dsll32 $v1, $v1, 0",
        "daddu $a1, $a1, $a1",
        "dadd $v1, $v1, $a2",
        "ori $v0, $v0, 0x8c00",
        "daddu $v1, $v1, $a1",
        "daddu $v0, $v0, $v1",
        "lhu $v0, 0($v0)",
        "sra $v1, $a0, 8",
        "xor $v0, $v0, $v1",
        "jr $ra",
        "andi $v0, $v0, 0xffff",
    )
}

/// The same step with the table halfword (flash offset 0x153558) read in SGI's order, as a raw `lhu` of a little-endian CPU does not.
#[cfg(target_endian = "little")]
#[unsafe(export_name = "rb_fn_0d700")]
#[unsafe(link_section = ".text.fn_0d700")]
#[inline(never)]
pub unsafe extern "C" fn crc16_step(a: u64, b: u64) -> u64 {
    unsafe {
        let entry = crate::hw::rd_flash16(0xC000_0000_1FC0_0000 + 0x153558 + 2 * ((a ^ b) & 0xff)) as u64;
        (entry ^ ((a as u32 as i32 >> 8) as i64 as u64)) & 0xffff
    }
}

/// Sets bit 0 of the word at slot `n & 7` (64 bytes apart, `+284`) of the table at `base`, and bit 1 too when `flags & 2`.
#[unsafe(export_name = "rb_fn_4d5d4")]
#[unsafe(link_section = ".text.fn_4d5d4")]
#[unsafe(naked)]
pub unsafe extern "C" fn slot_set(_base: u64, _n: u64, _flags: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sd $a0, 0($sp)",
        "andi $a4, $a1, 7",
        "ld $v0, 0($sp)",
        "dsll $a4, $a4, 6",
        "daddu $v0, $v0, $a4",
        "andi $v1, $a2, 2",
        "lw $at, 284($v0)",
        "ori $at, $at, 1",
        "beqz $v1, 1f",
        "sw $at, 284($v0)",
        "ld $a6, 0($sp)",
        "daddu $a6, $a6, $a4",
        "lw $a5, 284($a6)",
        "ori $a5, $a5, 2",
        "sw $a5, 284($a6)",
        "1:",
        "jr $ra",
        "daddiu $sp, $sp, 32",
    )
}
