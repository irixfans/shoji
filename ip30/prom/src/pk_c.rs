//! Work package c: Status, cache-tag, timed-wait and call-wrapper routines where a frame, delay slot or instruction count is the
//! behaviour, so each keeps SGI's sequence (registers numbered). Specified in docs/research/specs/spec-ip30prom-c.md.

use core::arch::naked_asm;

/// Returns Status.
#[unsafe(export_name = "rb_fn_53f50")]
#[unsafe(link_section = ".text.fn_53f50")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_status() -> u32 {
    naked_asm!(".set noreorder", "mfc0 $2, $12", "nop", "jr $ra", "nop", ".set reorder")
}

/// Writes `a0` to Status and returns what it held.
#[unsafe(export_name = "rb_fn_53f60")]
#[unsafe(link_section = ".text.fn_53f60")]
#[unsafe(naked)]
pub unsafe extern "C" fn swap_status(_new: u32) -> u32 {
    naked_asm!(".set noreorder", "mfc0 $2, $12", "nop", "mtc0 $4, $12", "nop", "jr $ra", "nop", ".set reorder")
}

/// Sets `a0` to `(Status & 0xffff00ff) | 0x4001` and falls into `fn_58130`, which applies it: the first half of a
/// two-entry routine, so it has no return of its own.
#[unsafe(export_name = "rb_fn_5811c")]
#[unsafe(link_section = ".text.fn_5811c")]
#[unsafe(naked)]
pub unsafe extern "C" fn status_mask_prefix() {
    naked_asm!(
        ".set noreorder", "mfc0 $4, $12", "lui $2, 0xffff", "ori $2, $2, 0xff", "and $4, $4, $2", "ori $4, $4, 0x4001",
        ".set reorder"
    )
}

/// Status = (Status & 0xffff00ff) | `a0`.
#[unsafe(export_name = "rb_fn_58130")]
#[unsafe(link_section = ".text.fn_58130")]
#[unsafe(naked)]
pub unsafe extern "C" fn status_or() {
    naked_asm!(
        ".set noreorder", "mfc0 $2, $12", "lui $12, 0xffff", "ori $12, $12, 0xff", "and $12, $2, $12", "or $12, $12, $4",
        "mtc0 $12, $12", "jr $ra", "nop", ".set reorder"
    )
}

/// Makes a preceding write land: a dummy 8-byte read at `0xb8000000`, a `sync`, then Status read twice; returns it.
#[unsafe(export_name = "rb_fn_58100")]
#[unsafe(link_section = ".text.fn_58100")]
#[unsafe(naked)]
pub unsafe extern "C" fn flush_writes() -> u32 {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $at, 0xb800", "ld $0, 0($at)", "sync", "mfc0 $2, $12", "mfc0 $2, $12",
        "jr $ra", "nop", ".set at", ".set reorder"
    )
}

/// Returns its caller's return address.
#[unsafe(export_name = "rb_fn_88230")]
#[unsafe(link_section = ".text.fn_88230")]
#[unsafe(naked)]
pub unsafe extern "C" fn caller_ra() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "move $2, $ra", ".set reorder")
}

/// `(8 * n + 0x6fe5d5) / (16 * n)` as 32-bit signed integers; a zero divisor traps (break code 7) in the delay slot.
#[unsafe(export_name = "rb_fn_5e494")]
#[unsafe(link_section = ".text.fn_5e494")]
#[unsafe(naked)]
pub unsafe extern "C" fn scaled_quotient(_n: i32) -> i32 {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $3, 0x6f", "sll $2, $4, 3", "ori $3, $3, 0xe5d5", "sll $at, $4, 4",
        "addu $2, $2, $3", "div $0, $2, $at", "mflo $2", "jr $ra", "teq $at, $0, 7", ".set at", ".set reorder"
    )
}

/// Sets the cache-algorithm field (Config bits 2:0) to 3, leaving the other bits.
#[unsafe(export_name = "rb_fn_4b544")]
#[unsafe(link_section = ".text.fn_4b544")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_cache_algorithm() {
    naked_asm!(
        ".set noreorder", ".set noat", "mfc0 $2, $16", "li $at, -8", "and $12, $2, $at", "ori $12, $12, 3",
        "mtc0 $12, $16", "jr $ra", "nop", ".set at", ".set reorder"
    )
}

/// Busy-waits `a0` rounds of an inner ten-count loop, each round taking `a1` off `a0` (a delay by round count).
#[unsafe(export_name = "rb_fn_6c740")]
#[unsafe(link_section = ".text.fn_6c740")]
#[unsafe(naked)]
pub unsafe extern "C" fn delay_rounds() {
    naked_asm!(
        ".set noreorder", "sync", "2: li $13, 10", "1: bgtz $13, 1b", "addiu $13, $13, -1", "bgtz $4, 2b",
        "dsubu $4, $4, $5", "jr $ra", "nop", ".set reorder"
    )
}

/// Times a fixed wait on HEART's counter (`0xaff20000`): reads it, spins 511 rounds of a ten-count loop (behind
/// fourteen `nop`s that fix the first round's length), reads it again and returns the difference.
#[unsafe(export_name = "rb_fn_6c6c0")]
#[unsafe(link_section = ".text.fn_6c6c0")]
#[unsafe(naked)]
pub unsafe extern "C" fn time_wait() -> u64 {
    naked_asm!(
        ".set noreorder", "li $4, 511", "lui $12, 0xaff2",
        "nop", "nop", "nop", "nop", "nop", "nop", "nop", "nop", "nop", "nop", "nop", "nop", "nop", "nop",
        "ld $2, 0($12)", "2: li $13, 10", "1: bgtz $13, 1b", "addiu $13, $13, -1", "bgtz $4, 2b", "addiu $4, $4, -1",
        "ld $3, 0($12)", "jr $ra", "dsubu $2, $3, $2", ".set reorder"
    )
}

/// Saves `ra`, `sp`, `s8`, `s0`-`s7`, `s8` again and `t9` in the eleven doublewords at `a0` and returns 0.
#[unsafe(export_name = "rb_fn_8e47c")]
#[unsafe(link_section = ".text.fn_8e47c")]
#[unsafe(naked)]
pub unsafe extern "C" fn save_context() -> u64 {
    naked_asm!(
        ".set noreorder", "sd $ra, 0($4)", "sd $sp, 8($4)", "sd $30, 16($4)", "sd $16, 24($4)", "sd $17, 32($4)",
        "sd $18, 40($4)", "sd $19, 48($4)", "sd $20, 56($4)", "sd $21, 64($4)", "sd $22, 72($4)", "sd $23, 80($4)",
        "sd $30, 88($4)", "sd $25, 96($4)", "jr $ra", "move $2, $0", ".set reorder"
    )
}

/// Restores the context `save_context` stored at `a0`, returning `a1` (1 when `a1` is zero) from the saved call.
#[unsafe(export_name = "rb_fn_8e4b8")]
#[unsafe(link_section = ".text.fn_8e4b8")]
#[unsafe(naked)]
pub unsafe extern "C" fn restore_context() -> u64 {
    naked_asm!(
        ".set noreorder", "ld $ra, 0($4)", "ld $30, 16($4)", "move $2, $5", "ld $sp, 8($4)", "ld $16, 24($4)",
        "ld $17, 32($4)", "ld $18, 40($4)", "ld $19, 48($4)", "ld $20, 56($4)", "ld $21, 64($4)", "ld $22, 72($4)",
        "ld $23, 80($4)", "ld $30, 88($4)", "bnez $2, 1f", "ld $25, 96($4)", "li $2, 1", "1: jr $ra", "nop", ".set reorder"
    )
}

/// Clears the primary instruction cache's tags over `a0 >> 1` bytes of the cache's index range (op 8, 64-byte
/// lines, each touched at its address and the next byte), then op 0x14 at the last line.
#[unsafe(export_name = "rb_fn_4b1bc")]
#[unsafe(link_section = ".text.fn_4b1bc")]
#[unsafe(naked)]
pub unsafe extern "C" fn icache_index_init() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lui $2, 0xa800", "dsll $2, $2, 0x10", "ori $2, $2, 0x2000", "dsrl $4, $4, 1", "dsll $2, $2, 0x10",
        "daddu $3, $2, $4", "mtc0 $0, $28", "mtc0 $0, $29",
        "1: daddiu $2, $2, 64", "cache 0x8, -64($2)", "sltu $at, $2, $3", "bnez $at, 1b", "cache 0x8, -63($2)",
        "cache 0x14, -128($2)", "jr $ra", "nop", ".set at", ".set reorder"
    )
}

/// As `icache_index_init` for the primary data cache: tag-high `0x20000000`, op 9, 32-byte lines.
#[unsafe(export_name = "rb_fn_4b1fc")]
#[unsafe(link_section = ".text.fn_4b1fc")]
#[unsafe(naked)]
pub unsafe extern "C" fn dcache_index_init() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lui $2, 0xa800", "dsll $2, $2, 0x10", "ori $2, $2, 0x2000", "dsrl $4, $4, 1", "dsll $2, $2, 0x10",
        "daddu $3, $2, $4", "mtc0 $0, $28", "lui $4, 0x2000", "mtc0 $4, $29",
        "1: daddiu $2, $2, 32", "cache 0x9, -32($2)", "sltu $at, $2, $3", "bnez $at, 1b", "cache 0x9, -31($2)",
        "cache 0x14, -128($2)", "jr $ra", "nop", ".set at", ".set reorder"
    )
}

/// As `icache_index_init` for the secondary cache: op 0xb, 128-byte lines.
#[unsafe(export_name = "rb_fn_4b240")]
#[unsafe(link_section = ".text.fn_4b240")]
#[unsafe(naked)]
pub unsafe extern "C" fn scache_index_init() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lui $2, 0xa800", "dsll $2, $2, 0x10", "ori $2, $2, 0x2000", "dsrl $4, $4, 1", "dsll $2, $2, 0x10",
        "daddu $3, $2, $4", "mtc0 $0, $28", "mtc0 $0, $29",
        "1: daddiu $2, $2, 128", "cache 0xb, -128($2)", "sltu $at, $2, $3", "bnez $at, 1b", "cache 0xb, -127($2)",
        "cache 0x14, -128($2)", "jr $ra", "nop", ".set at", ".set reorder"
    )
}

/// Reads a primary or secondary cache tag: `a0` 0 selects the data cache (op 4), 1 the instruction cache (op 5),
/// any other value the secondary cache (op 7), at address `a1`; stores TagLo and TagHi at `a2` and `a2 + 4`.
#[unsafe(export_name = "rb_fn_4b2c8")]
#[unsafe(link_section = ".text.fn_4b2c8")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cache_tag() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "li $12, 1", "beq $4, $12, 3f", "slt $at, $4, $12", "bnez $at, 2f", "nop", "cache 0x7, 0($5)",
        "1: mfc0 $12, $28", "mfc0 $13, $29", "mfc0 $2, $26", "sw $12, 0($6)", "jr $ra", "sw $13, 4($6)",
        "2: cache 0x4, 0($5)", "b 1b", "nop",
        "3: cache 0x5, 0($5)", "b 1b", "nop",
        ".set at", ".set reorder"
    )
}

/// Writes a cache tag from the words at `a2`: TagLo, TagHi, then the cache op (8, 9 or 0xb by `a0` 0, 1 or other) at `a1`.
#[unsafe(export_name = "rb_fn_4b310")]
#[unsafe(link_section = ".text.fn_4b310")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_cache_tag() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lw $12, 0($6)", "lw $13, 4($6)", "mtc0 $12, $28", "mtc0 $13, $29", "li $12, 1", "slt $at, $4, $12",
        "bnez $at, 2f", "nop", "beq $4, $12, 3f", "nop", "jr $ra", "cache 0xb, 0($5)",
        "2: jr $ra", "cache 0x8, 0($5)",
        "3: jr $ra", "cache 0x9, 0($5)",
        ".set at", ".set reorder"
    )
}

/// Reads a cache's ECC-tag state: `a0` 0, 1 or other picks op 0x18, 0x19 or 0x1b at `a1`; stores TagLo and TagHi at `a2`.
#[unsafe(export_name = "rb_fn_4b370")]
#[unsafe(link_section = ".text.fn_4b370")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cache_data_tag() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "beqz $4, 2f", "li $at, 1", "beq $4, $at, 3f", "nop", "cache 0x1b, 0($5)",
        "1: nop", "mfc0 $12, $28", "mfc0 $13, $29", "mfc0 $2, $26", "sw $12, 0($6)", "jr $ra", "sw $13, 4($6)",
        "2: b 1b", "cache 0x18, 0($5)",
        "3: b 1b", "cache 0x19, 0($5)",
        ".set at", ".set reorder"
    )
}

/// Writes the words at `a2` to TagLo and TagHi and `a3` to ErrCtl, then the cache op 0x1c, 0x1d or 0x1f by `a0` (0, 1, other) at `a1`.
#[unsafe(export_name = "rb_fn_4b3b0")]
#[unsafe(link_section = ".text.fn_4b3b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_cache_data_tag() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lw $12, 0($6)", "lw $13, 4($6)", "mtc0 $12, $28", "mtc0 $13, $29", "mtc0 $7, $26", "beqz $4, 2f", "nop",
        "li $at, 1", "beq $4, $at, 3f", "nop", "jr $ra", "cache 0x1f, 0($5)",
        "2: jr $ra", "cache 0x1c, 0($5)",
        "3: jr $ra", "cache 0x1d, 0($5)",
        ".set at", ".set reorder"
    )
}

/// Primary-cache write-back of the range `a0` for `a1` bytes, in 128-byte lines (op 0x17), then op 0x14 at the last
/// line; only for addresses in the cached xkphys windows and KSEG0, anything else returns at once.
#[unsafe(export_name = "rb_fn_4b140")]
#[unsafe(link_section = ".text.fn_4b140")]
#[unsafe(naked)]
pub unsafe extern "C" fn writeback_range() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "dsrl32 $12, $4, 8", "lui $13, 0xa8", "beq $12, $13, 1f", "nop", "lui $13, 0x98", "beq $12, $13, 1f", "nop",
        "lui $13, 0xa0", "beq $12, $13, 1f", "nop", "dsra $12, $4, 0x1d", "li $13, -4", "beq $12, $13, 1f", "nop",
        "jr $ra", "nop",
        "1: daddu $5, $5, $4", "li $at, -128", "daddiu $5, $5, 127", "and $4, $4, $at", "and $5, $5, $at",
        "sltu $at, $4, $5", "beqz $at, 3f", "nop",
        "2: daddiu $4, $4, 128", "sltu $at, $4, $5", "bnez $at, 2b", "cache 0x17, -128($4)",
        "cache 0x14, -128($4)",
        "3: jr $ra", "nop",
        ".set at", ".set reorder"
    )
}

/// Runs `fn_4adf0`, `fn_4ae14` and `fn_4add0` (the cache sizes, in that order) and passes each to the matching
/// index-clearing routine (`fn_4b1bc`, `fn_4b1fc`, `fn_4b240`).
#[unsafe(export_name = "rb_fn_4b280")]
#[unsafe(link_section = ".text.fn_4b280")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_cache_tags() {
    naked_asm!(
        ".set noreorder",
        "daddiu $sp, $sp, -16", "sd $ra, 8($sp)", "jal fn_4adf0", "nop", "jal fn_4b1bc", "move $4, $2", "jal fn_4ae14",
        "nop", "jal fn_4b1fc", "move $4, $2", "jal fn_4add0", "nop", "jal fn_4b240", "move $4, $2", "ld $ra, 8($sp)",
        "daddiu $sp, $sp, 16", "jr $ra", "nop", ".set reorder"
    )
}

/// Runs `fn_4b280`, `fn_31e00`, `fn_31d70` and `fn_31ca0` in turn: the cache clean-up sequence.
#[unsafe(export_name = "rb_fn_33804")]
#[unsafe(link_section = ".text.fn_33804")]
#[unsafe(naked)]
pub unsafe extern "C" fn cache_cleanup() {
    naked_asm!(
        ".set noreorder",
        "daddiu $sp, $sp, -16", "sd $ra, 0($sp)", "jal fn_4b280", "nop", "jal fn_31e00", "nop", "jal fn_31d70", "nop",
        "jal fn_31ca0", "nop", "ld $ra, 0($sp)", "jr $ra", "daddiu $sp, $sp, 16", ".set reorder"
    )
}

/// One call to `fn_5e800` in a 16-byte frame.
#[unsafe(export_name = "rb_fn_51ab4")]
#[unsafe(link_section = ".text.fn_51ab4")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_5e800() {
    naked_asm!(
        ".set noreorder", "daddiu $sp, $sp, -16", "sd $ra, 0($sp)", "jal fn_5e800", "nop", "ld $ra, 0($sp)", "jr $ra",
        "daddiu $sp, $sp, 16", ".set reorder"
    )
}

/// Clears bit `a1` of the word at `a0 + 268`, then calls the write flush.
#[unsafe(export_name = "rb_fn_52cac")]
#[unsafe(link_section = ".text.fn_52cac")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_bit_flush() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "li $2, 1", "daddiu $sp, $sp, -16", "lw $at, 268($4)", "sllv $2, $2, $5", "sd $ra, 0($sp)", "nor $2, $2, $0",
        "and $at, $at, $2", "jal fn_58100", "sw $at, 268($4)", "ld $ra, 0($sp)", "jr $ra", "daddiu $sp, $sp, 16",
        ".set at", ".set reorder"
    )
}

/// One call to `fn_6b62c` with 7, in a 16-byte frame.
#[unsafe(export_name = "rb_fn_6b70c")]
#[unsafe(link_section = ".text.fn_6b70c")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_6b62c() {
    naked_asm!(
        ".set noreorder", "daddiu $sp, $sp, -16", "sd $ra, 0($sp)", "jal fn_6b62c", "li $4, 7", "ld $ra, 0($sp)", "jr $ra",
        "daddiu $sp, $sp, 16", ".set reorder"
    )
}

/// Calls `fn_6b45c(101, 2, buf)` with a two-byte buffer `{0xb2, 0x10}` in the frame.
#[unsafe(export_name = "rb_fn_6b818")]
#[unsafe(link_section = ".text.fn_6b818")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_two_bytes() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "daddiu $sp, $sp, -16", "li $5, 2", "li $2, 16", "sb $2, 1($sp)", "li $4, 101", "li $at, 178", "sd $ra, 8($sp)",
        "daddiu $6, $sp, 0", "jal fn_6b45c", "sb $at, 0($sp)", "ld $ra, 8($sp)", "jr $ra", "daddiu $sp, $sp, 16",
        ".set at", ".set reorder"
    )
}

/// Calls `fn_6c6c0` (the timed wait) and scales its result: `(r == 0 ? 40 : r) * 5 * 32 >> 10`.
#[unsafe(export_name = "rb_fn_6c53c")]
#[unsafe(link_section = ".text.fn_6c53c")]
#[unsafe(naked)]
pub unsafe extern "C" fn scaled_wait() -> u64 {
    naked_asm!(
        ".set noreorder",
        "daddiu $sp, $sp, -16", "sd $ra, 0($sp)", "jal fn_6c6c0", "nop", "li $3, 40", "sltiu $4, $2, 1", "movz $3, $2, $4",
        "ld $ra, 0($sp)", "dsll $2, $3, 2", "daddu $2, $2, $3", "dsll $2, $2, 5", "daddiu $sp, $sp, 16", "jr $ra",
        "dsrl $2, $2, 10", ".set reorder"
    )
}

/// Calls through the function pointer at `a0` with its argument at `a0 + 8` and the constants 520, 65, 500.
#[unsafe(export_name = "rb_fn_6c7dc")]
#[unsafe(link_section = ".text.fn_6c7dc")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_hook_a() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "ld $at, 0($4)", "daddiu $sp, $sp, -16", "li $7, 500", "li $6, 65", "sd $ra, 0($sp)", "li $5, 520", "jalr $at",
        "ld $4, 8($4)", "ld $ra, 0($sp)", "jr $ra", "daddiu $sp, $sp, 16", ".set at", ".set reorder"
    )
}

/// Calls through the function pointer at `a0` with its argument at `a0 + 8` and the constants 6, 13, 100.
#[unsafe(export_name = "rb_fn_6c848")]
#[unsafe(link_section = ".text.fn_6c848")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_hook_b() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "ld $at, 0($4)", "daddiu $sp, $sp, -16", "li $7, 100", "li $6, 13", "sd $ra, 0($sp)", "li $5, 6", "jalr $at",
        "ld $4, 8($4)", "ld $ra, 0($sp)", "jr $ra", "daddiu $sp, $sp, 16", ".set at", ".set reorder"
    )
}

/// Calls the hook with `a1` nonzero as `(6, 110, 0)`, otherwise `(80, 30, 0)`, the argument at `a0 + 8`.
#[unsafe(export_name = "rb_fn_6c808")]
#[unsafe(link_section = ".text.fn_6c808")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_hook_c() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "move $7, $0", "li $2, 6", "sltu $at, $0, $5", "ld $3, 0($4)", "li $6, 30", "li $8, 110", "ld $4, 8($4)",
        "daddiu $sp, $sp, -16", "movn $6, $8, $5", "sd $ra, 0($sp)", "li $5, 80", "jalr $3", "movn $5, $2, $at",
        "ld $ra, 0($sp)", "jr $ra", "daddiu $sp, $sp, 16", ".set at", ".set reorder"
    )
}

/// Zeroes two words at `a0 + 16` and stores `a1`, `a2` at `a0` and `a0 + 8`, then runs `fn_6c7dc(a0)`.
#[unsafe(export_name = "rb_fn_6cb40")]
#[unsafe(link_section = ".text.fn_6cb40")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_hook_block() {
    naked_asm!(
        ".set noreorder", "sw $0, 20($4)", "sw $0, 16($4)", "sd $6, 8($4)", "daddiu $sp, $sp, -16", "sd $ra, 0($sp)",
        "jal fn_6c7dc", "sd $5, 0($4)", "ld $ra, 0($sp)", "jr $ra", "daddiu $sp, $sp, 16", ".set reorder"
    )
}

/// Calls `fn_6dd44(0x9fc6d6ac, a0, a1)`: the PROM's own table at that address and the caller's two arguments.
#[unsafe(export_name = "rb_fn_6de58")]
#[unsafe(link_section = ".text.fn_6de58")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_6dd44() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "move $6, $5", "move $at, $4", "lui $4, 0x9fc7", "daddiu $4, $4, -10452", "daddiu $sp, $sp, -16", "sd $ra, 0($sp)",
        "jal fn_6dd44", "move $5, $at", "ld $ra, 0($sp)", "jr $ra", "daddiu $sp, $sp, 16", ".set at", ".set reorder"
    )
}

/// Calls `fn_71270(a0, 4, &local)` and returns its result, with a local doubleword in the frame.
#[unsafe(export_name = "rb_fn_71414")]
#[unsafe(link_section = ".text.fn_71414")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_71270() {
    naked_asm!(
        ".set noreorder", "daddiu $sp, $sp, -16", "sd $ra, 8($sp)", "jal fn_71270", "daddiu $6, $sp, 0", "ld $ra, 8($sp)",
        "jr $ra", "daddiu $sp, $sp, 16", ".set reorder"
    )
}

/// Stores `a0`'s low byte in the frame, then calls `fn_4d298`: if it returns zero, passes the byte to `fn_51ab4`,
/// else passes the byte's address and 1 to `fn_44e14`.
#[unsafe(export_name = "rb_fn_7f818")]
#[unsafe(link_section = ".text.fn_7f818")]
#[unsafe(naked)]
pub unsafe extern "C" fn put_byte() {
    naked_asm!(
        ".set noreorder",
        "daddiu $sp, $sp, -32", "sd $ra, 0($sp)", "jal fn_4d298", "sb $4, 23($sp)", "beqz $2, 1f", "li $5, 1",
        "jal fn_44e14", "daddiu $4, $sp, 23",
        "ld $ra, 0($sp)", "2: jr $ra", "daddiu $sp, $sp, 32",
        "1: jal fn_51ab4", "lbu $4, 23($sp)", "b 2b", "ld $ra, 0($sp)", ".set reorder"
    )
}

/// Calls `fn_8e5fc(a0, &local)` and returns the word it left in the frame.
#[unsafe(export_name = "rb_fn_8eb20")]
#[unsafe(link_section = ".text.fn_8eb20")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_8e5fc() -> u32 {
    naked_asm!(
        ".set noreorder", "daddiu $sp, $sp, -16", "sd $ra, 8($sp)", "jal fn_8e5fc", "daddiu $5, $sp, 0", "ld $ra, 8($sp)",
        "lw $2, 0($sp)", "jr $ra", "daddiu $sp, $sp, 16", ".set reorder"
    )
}

/// Calls `fn_53a00`, then `fn_5c030` when the word at `0x9fcc14d0` (the PROM's own data) is zero.
#[unsafe(export_name = "rb_fn_52724")]
#[unsafe(link_section = ".text.fn_52724")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_53a00() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "daddiu $sp, $sp, -16", "sd $ra, 0($sp)", "jal fn_53a00", "nop", "lui $at, 0x9fcc", "daddiu $at, $at, 5328",
        "lw $at, 0($at)", "beqz $at, 1f", "ld $ra, 0($sp)",
        "2: jr $ra", "daddiu $sp, $sp, 16",
        "1: jal fn_5c030", "nop", "b 2b", "ld $ra, 0($sp)", ".set at", ".set reorder"
    )
}

/// Returns 1 when the 36-byte block at `a0` starts with `PROM` and its 16-bit one's-complement sum folds to all ones.
#[unsafe(export_name = "rb_fn_146e0")]
#[unsafe(link_section = ".text.fn_146e0")]
#[unsafe(naked)]
pub unsafe extern "C" fn prom_header_ok() -> u64 {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lw $at, 0($4)", "lui $2, 0x5052", "ori $2, $2, 0x4f4d", "daddiu $sp, $sp, -16", "bne $at, $2, 1f", "sd $ra, 0($sp)",
        "li $5, 36", "jal fn_18558", "move $6, $0", "nor $3, $2, $0", "andi $3, $3, 0xffff", "li $2, 1", "beqz $3, 2f",
        "ld $ra, 0($sp)",
        "1: move $2, $0", "3: jr $ra", "daddiu $sp, $sp, 16",
        "2: b 3b", "nop", ".set at", ".set reorder"
    )
}

/// As `prom_header_ok` through the main PROM's checksum routine `fn_88100`.
#[unsafe(export_name = "rb_fn_61c18")]
#[unsafe(link_section = ".text.fn_61c18")]
#[unsafe(naked)]
pub unsafe extern "C" fn prom_header_ok_main() -> u64 {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lw $at, 0($4)", "lui $2, 0x5052", "ori $2, $2, 0x4f4d", "daddiu $sp, $sp, -16", "bne $at, $2, 1f", "sd $ra, 0($sp)",
        "li $5, 36", "jal fn_88100", "move $6, $0", "nor $3, $2, $0", "andi $3, $3, 0xffff", "li $2, 1", "beqz $3, 2f",
        "ld $ra, 0($sp)",
        "1: move $2, $0", "3: jr $ra", "daddiu $sp, $sp, 16",
        "2: b 3b", "nop", ".set at", ".set reorder"
    )
}

/// Returns 1 when the 24-byte block at `a0` starts with `FPDS` and sums to all ones (the flash data store's header).
#[unsafe(export_name = "rb_fn_61bcc")]
#[unsafe(link_section = ".text.fn_61bcc")]
#[unsafe(naked)]
pub unsafe extern "C" fn store_header_ok() -> u64 {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lw $at, 0($4)", "lui $2, 0x4650", "ori $2, $2, 0x4453", "daddiu $sp, $sp, -16", "bne $at, $2, 1f", "sd $ra, 0($sp)",
        "li $5, 24", "jal fn_88100", "move $6, $0", "nor $3, $2, $0", "andi $3, $3, 0xffff", "li $2, 1", "beqz $3, 2f",
        "ld $ra, 0($sp)",
        "1: move $2, $0", "3: jr $ra", "daddiu $sp, $sp, 16",
        "2: b 3b", "nop", ".set at", ".set reorder"
    )
}

/// Stores zero in the word at `0xa80000020f2d7d0 + (a0 >> 28) + 4 * fn_5818c()` and flushes writes.
#[unsafe(export_name = "rb_fn_74dc4")]
#[unsafe(link_section = ".text.fn_74dc4")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_slot() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "daddiu $sp, $sp, -16", "sd $30, 8($sp)", "sd $ra, 0($sp)", "jal fn_5818c", "move $30, $4", "dsll32 $3, $30, 0",
        "lui $at, 0xa800", "lui $4, 0x20f3", "daddiu $at, $at, 0", "daddiu $4, $4, -10288", "dsll32 $at, $at, 0",
        "dsrl $3, $3, 0x1c", "dadd $at, $at, $4", "dsll $2, $2, 2", "daddu $at, $at, $3", "daddu $at, $at, $2",
        "jal fn_58100", "sw $0, 0($at)", "ld $ra, 0($sp)", "ld $30, 8($sp)", "jr $ra", "daddiu $sp, $sp, 16",
        ".set at", ".set reorder"
    )
}
