//! Work package b: the boot stage's no-stack helpers and their copies in the main PROM; callers keep loop state in registers
//! across them, so each keeps SGI's register use (numbered: `$12`-`$15` are `t4`-`t7`). Specified in docs/research/specs/spec-ip30prom-b.md.

use core::arch::naked_asm;

/// HEART register word `a0` of the block at `0xaff00020`, zero-extended; leaves `$12` and `$4` changed, as SGI's does.
#[unsafe(export_name = "rb_fn_017cc")]
#[unsafe(link_section = ".text.fn_017cc")]
#[unsafe(naked)]
pub unsafe extern "C" fn heart_word() -> u64 {
    naked_asm!(
        ".set noreorder", "lui $12, 0xaff0", "ori $12, $12, 0x20", "dsll $4, $4, 2", "daddu $12, $12, $4", "jr $ra",
        "lwu $2, 0($12)", ".set reorder"
    )
}

/// The same routine in the main PROM's copy of the stage.
#[unsafe(export_name = "rb_fn_31b9c")]
#[unsafe(link_section = ".text.fn_31b9c")]
#[unsafe(naked)]
pub unsafe extern "C" fn heart_word_main() -> u64 {
    naked_asm!(
        ".set noreorder", "lui $12, 0xaff0", "ori $12, $12, 0x20", "dsll $4, $4, 2", "daddu $12, $12, $4", "jr $ra",
        "lwu $2, 0($12)", ".set reorder"
    )
}

/// Stores `a1` in HEART word `a0`, then reads `0xb8000000` and drops it so the store has landed.
#[unsafe(export_name = "rb_fn_017a8")]
#[unsafe(link_section = ".text.fn_017a8")]
#[unsafe(naked)]
pub unsafe extern "C" fn heart_set() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $12, 0xaff0", "ori $12, $12, 0x20", "dsll $4, $4, 2", "daddu $12, $12, $4",
        "sw $5, 0($12)", "lui $at, 0xb800", "ld $0, 0($at)", "jr $ra", "nop", ".set at", ".set reorder"
    )
}

/// The same routine in the main PROM's copy of the stage.
#[unsafe(export_name = "rb_fn_31b78")]
#[unsafe(link_section = ".text.fn_31b78")]
#[unsafe(naked)]
pub unsafe extern "C" fn heart_set_main() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $12, 0xaff0", "ori $12, $12, 0x20", "dsll $4, $4, 2", "daddu $12, $12, $4",
        "sw $5, 0($12)", "lui $at, 0xb800", "ld $0, 0($at)", "jr $ra", "nop", ".set at", ".set reorder"
    )
}

/// Nonzero when bit 5 of the word at physical `0x1f000104` is set (read through uncached xkphys).
#[unsafe(export_name = "rb_fn_14788")]
#[unsafe(link_section = ".text.fn_14788")]
#[unsafe(naked)]
pub unsafe extern "C" fn xio_flag() -> u64 {
    naked_asm!(
        ".set noreorder", "lui $2, 0x9000", "lui $3, 0x1f00", "ori $3, $3, 0x104", "dsll32 $2, $2, 0", "or $2, $2, $3",
        "lw $2, 0($2)", "andi $2, $2, 0x20", "jr $ra", "sltu $2, $0, $2", ".set reorder"
    )
}

/// Reads the 64-bit register at `0xaff50000` (HEART's processor-ID word).
#[unsafe(export_name = "rb_fn_177cc")]
#[unsafe(link_section = ".text.fn_177cc")]
#[unsafe(naked)]
pub unsafe extern "C" fn heart_prid() -> u64 {
    naked_asm!(".set noreorder", "lui $2, 0xaff5", "jr $ra", "ld $2, 0($2)", ".set reorder")
}

/// Walking-one test of the word register at `0xb000029c`; keeps its return address in `k1` and enters the shared
/// test at `fn_16140 + 0x10`.
#[unsafe(export_name = "rb_fn_16120")]
#[unsafe(link_section = ".text.fn_16120")]
#[unsafe(naked)]
pub unsafe extern "C" fn walk_a() {
    naked_asm!(
        ".set noreorder", "lui $21, 0xb000", "move $27, $ra", "j fn_16140 + 0x10", "ori $21, $21, 0x29c", ".set reorder"
    )
}

/// Walking-one test of the word register at `0xbf000284`.
#[unsafe(export_name = "rb_fn_16130")]
#[unsafe(link_section = ".text.fn_16130")]
#[unsafe(naked)]
pub unsafe extern "C" fn walk_b() {
    naked_asm!(
        ".set noreorder", "lui $21, 0xbf00", "move $27, $ra", "j fn_16140 + 0x10", "ori $21, $21, 0x284", ".set reorder"
    )
}

/// Walking-one test of the word register at `0xbf6000b0`: writes each power of two from 1 up, reads it back, and
/// on a mismatch runs the failure report (`fn_16300`, `fn_1647c`, `fn_1653c`). Clears the register on success.
#[unsafe(export_name = "rb_fn_16140")]
#[unsafe(link_section = ".text.fn_16140")]
#[unsafe(naked)]
pub unsafe extern "C" fn walk_c() {
    naked_asm!(
        ".set noreorder", "lui $21, 0xbf60", "move $27, $ra", "j fn_16140 + 0x10", "ori $21, $21, 0xb0",
        "li $5, 1",
        "1: sw $5, 0($21)", "lw $6, 0($21)", "bne $5, $6, 2f", "nop", "sll $5, $5, 1", "bnez $5, 1b", "nop",
        "jr $27", "sw $0, 0($21)",
        "2: jal fn_16300", "nop", "jal fn_1647c", "move $4, $21", "jal fn_1653c", "nop",
        ".set reorder"
    )
}

/// Walking-one test of the 64-bit register at `0xaff10018`.
#[unsafe(export_name = "rb_fn_16e70")]
#[unsafe(link_section = ".text.fn_16e70")]
#[unsafe(naked)]
pub unsafe extern "C" fn walk_d() {
    naked_asm!(
        ".set noreorder", "lui $21, 0xaff1", "move $27, $ra", "li $5, 1", "ori $21, $21, 0x18",
        "1: sd $5, 0($21)", "ld $6, 0($21)", "bne $5, $6, 2f", "nop", "dsll $5, $5, 1", "bnez $5, 1b", "nop",
        "jr $27", "sd $0, 0($21)",
        "2: jal fn_16300", "nop", "jal fn_1647c", "move $4, $21", "jal fn_1653c", "nop", "nop",
        ".set reorder"
    )
}

/// The main PROM's copy of `walk_a`.
#[unsafe(export_name = "rb_fn_354e0")]
#[unsafe(link_section = ".text.fn_354e0")]
#[unsafe(naked)]
pub unsafe extern "C" fn walk_a_main() {
    naked_asm!(
        ".set noreorder", "lui $21, 0xb000", "move $27, $ra", "j fn_35500 + 0x10", "ori $21, $21, 0x29c", ".set reorder"
    )
}

/// The main PROM's copy of `walk_b`.
#[unsafe(export_name = "rb_fn_354f0")]
#[unsafe(link_section = ".text.fn_354f0")]
#[unsafe(naked)]
pub unsafe extern "C" fn walk_b_main() {
    naked_asm!(
        ".set noreorder", "lui $21, 0xbf00", "move $27, $ra", "j fn_35500 + 0x10", "ori $21, $21, 0x284", ".set reorder"
    )
}

/// The main PROM's copy of `walk_c`.
#[unsafe(export_name = "rb_fn_35500")]
#[unsafe(link_section = ".text.fn_35500")]
#[unsafe(naked)]
pub unsafe extern "C" fn walk_c_main() {
    naked_asm!(
        ".set noreorder", "lui $21, 0xbf60", "move $27, $ra", "j fn_35500 + 0x10", "ori $21, $21, 0xb0",
        "li $5, 1",
        "1: sw $5, 0($21)", "lw $6, 0($21)", "bne $5, $6, 2f", "nop", "sll $5, $5, 1", "bnez $5, 1b", "nop",
        "jr $27", "sw $0, 0($21)",
        "2: jal fn_35f80", "nop", "jal fn_360fc", "move $4, $21", "jal fn_361bc", "nop",
        ".set reorder"
    )
}

/// The main PROM's copy of `walk_d`.
#[unsafe(export_name = "rb_fn_3a7d0")]
#[unsafe(link_section = ".text.fn_3a7d0")]
#[unsafe(naked)]
pub unsafe extern "C" fn walk_d_main() {
    naked_asm!(
        ".set noreorder", "lui $21, 0xaff1", "move $27, $ra", "li $5, 1", "ori $21, $21, 0x18",
        "1: sd $5, 0($21)", "ld $6, 0($21)", "bne $5, $6, 2f", "nop", "dsll $5, $5, 1", "bnez $5, 1b", "nop",
        "jr $27", "sd $0, 0($21)",
        "2: jal fn_35f80", "nop", "jal fn_360fc", "move $4, $21", "jal fn_361bc", "nop",
        ".set reorder"
    )
}

/// Brings up the console: sets the bridge's window and error registers, then the IOC3 UART 0 (divisor latch on,
/// divisor 48, 8N1 with the divisor latch off again, FIFO control 1, modem control 3).
#[unsafe(export_name = "rb_fn_16300")]
#[unsafe(link_section = ".text.fn_16300")]
#[unsafe(naked)]
pub unsafe extern "C" fn console_init() {
    naked_asm!(
        ".set noreorder",
        "li $13, 4", "lui $12, 0xbf00", "ori $13, $13, 0x1000", "sw $13, 532($12)",
        "lui $12, 0xbf02", "ori $12, $12, 0x2000", "lw $13, 4($12)", "ori $13, $13, 2", "sw $13, 4($12)",
        "lui $13, 0x40", "sw $13, 16($12)",
        "lui $12, 0xbf60", "lui $13, 2", "sw $0, 60($12)", "sw $13, 40($12)", "lui $13, 0x20", "ori $13, $13, 0xc3",
        "sw $13, 52($12)",
        "lui $12, 0xbf62", "li $13, 128", "ori $12, $12, 0x178", "sb $13, 3($12)", "li $13, 0", "sb $13, 1($12)",
        "li $13, 48", "sb $13, 0($12)", "li $13, 6", "sb $13, 7($12)", "li $13, 3", "sb $13, 3($12)", "li $13, 0",
        "sb $13, 1($12)", "li $13, 1", "sb $13, 2($12)", "li $13, 3", "jr $ra", "sb $13, 2($12)",
        ".set reorder"
    )
}

/// The main PROM's copy of `console_init`.
#[unsafe(export_name = "rb_fn_35f80")]
#[unsafe(link_section = ".text.fn_35f80")]
#[unsafe(naked)]
pub unsafe extern "C" fn console_init_main() {
    naked_asm!(
        ".set noreorder",
        "li $13, 4", "lui $12, 0xbf00", "ori $13, $13, 0x1000", "sw $13, 532($12)",
        "lui $12, 0xbf02", "ori $12, $12, 0x2000", "lw $13, 4($12)", "ori $13, $13, 2", "sw $13, 4($12)",
        "lui $13, 0x40", "sw $13, 16($12)",
        "lui $12, 0xbf60", "lui $13, 2", "sw $0, 60($12)", "sw $13, 40($12)", "lui $13, 0x20", "ori $13, $13, 0xc3",
        "sw $13, 52($12)",
        "lui $12, 0xbf62", "li $13, 128", "ori $12, $12, 0x178", "sb $13, 3($12)", "li $13, 0", "sb $13, 1($12)",
        "li $13, 48", "sb $13, 0($12)", "li $13, 6", "sb $13, 7($12)", "li $13, 3", "sb $13, 3($12)", "li $13, 0",
        "sb $13, 1($12)", "li $13, 1", "sb $13, 2($12)", "li $13, 3", "jr $ra", "sb $13, 2($12)",
        ".set reorder"
    )
}

/// Links each power-of-two slot (8, 16, ... below `a1`) of the table at `a0` to itself, then checks each still is and
/// reports those that are not; returns 1 if any failed. The tail past the final `jr` moves `ra` to KSEG1.
#[unsafe(export_name = "rb_fn_165c0")]
#[unsafe(link_section = ".text.fn_165c0")]
#[unsafe(naked)]
pub unsafe extern "C" fn slot_check() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "move $27, $ra", "move $17, $4", "move $18, $5", "li $19, 8",
        "1: daddu $4, $17, $19", "dsll $19, $19, 1", "slt $at, $19, $18", "bnez $at, 1b", "sd $4, 0($4)",
        "move $2, $0", "li $19, 8",
        "2: daddu $4, $17, $19", "ld $6, 0($4)", "beq $6, $4, 3f", "nop", "jal fn_1647c", "move $5, $4", "li $2, 1",
        "3: dsll $19, $19, 1", "slt $at, $19, $18", "bnez $at, 2b", "nop", "jr $27", "nop",
        "li $at, -1", "dsrl $at, $at, 0x18", "and $ra, $ra, $at", "li $at, 21", "dsll32 $at, $at, 0x1b", "or $ra, $ra, $at",
        "jr $ra", "nop",
        ".set at", ".set reorder"
    )
}

/// The main PROM's copy of `slot_check`.
#[unsafe(export_name = "rb_fn_36240")]
#[unsafe(link_section = ".text.fn_36240")]
#[unsafe(naked)]
pub unsafe extern "C" fn slot_check_main() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "move $27, $ra", "move $17, $4", "move $18, $5", "li $19, 8",
        "1: daddu $4, $17, $19", "dsll $19, $19, 1", "slt $at, $19, $18", "bnez $at, 1b", "sd $4, 0($4)",
        "move $2, $0", "li $19, 8",
        "2: daddu $4, $17, $19", "ld $6, 0($4)", "beq $6, $4, 3f", "nop", "jal fn_360fc", "move $5, $4", "li $2, 1",
        "3: dsll $19, $19, 1", "slt $at, $19, $18", "bnez $at, 2b", "nop", "jr $27", "nop",
        "li $at, -1", "dsrl $at, $at, 0x18", "and $ra, $ra, $at", "li $at, 21", "dsll32 $at, $at, 0x1b", "or $ra, $ra, $at",
        "jr $ra", "nop",
        ".set at", ".set reorder"
    )
}

/// Replaces the top 24 bits of the stack pointer with those of `a0` (the stack moves to another address segment).
#[unsafe(export_name = "rb_fn_362e0")]
#[unsafe(link_section = ".text.fn_362e0")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_sp_segment() {
    naked_asm!(
        ".set noreorder", ".set noat", "li $at, -1", "dsrl $at, $at, 0x18", "and $sp, $sp, $at", "jr $ra", "or $sp, $sp, $4",
        ".set at", ".set reorder"
    )
}

/// Probes the four HEART bank words for each size from 64 down to 1, enabling a matching bank at the running address;
/// returns that address less 64, shifted left 25. `t8` holds the return address, the loop state `t0`-`t3` and `t7`.
#[unsafe(export_name = "rb_fn_0171c")]
#[unsafe(link_section = ".text.fn_0171c")]
#[unsafe(naked)]
pub unsafe extern "C" fn bank_probe() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "move $24, $ra", "li $15, 4", "li $8, 64", "li $9, 64",
        "1: addiu $10, $9, -1", "move $11, $0",
        "2: jal fn_017cc", "move $4, $11",
        "beqz $2, 3f", "lui $at, 0x3f",
        "and $16, $2, $at", "dsrl $16, $16, 0x10", "bne $16, $10, 3f", "li $at, 1",
        "move $4, $11", "dsll $at, $at, 0x1f", "or $2, $2, $at", "li $at, -512", "and $5, $2, $at",
        "jal fn_017a8", "or $5, $5, $8",
        "addiu $15, $15, -1", "addu $8, $8, $9", "beqz $15, 4f", "nop",
        "3: addi $11, $11, 1", "li $at, 4", "bne $11, $at, 2b", "nop",
        "dsrl $9, $9, 1", "bnez $9, 1b", "nop",
        "4: daddiu $8, $8, -64", "jr $24", "dsll $2, $8, 0x19",
        ".set at", ".set reorder"
    )
}

/// The main PROM's copy of `bank_probe`.
#[unsafe(export_name = "rb_fn_31aec")]
#[unsafe(link_section = ".text.fn_31aec")]
#[unsafe(naked)]
pub unsafe extern "C" fn bank_probe_main() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "move $24, $ra", "li $15, 4", "li $8, 64", "li $9, 64",
        "1: addiu $10, $9, -1", "move $11, $0",
        "2: jal fn_31b9c", "move $4, $11",
        "beqz $2, 3f", "lui $at, 0x3f",
        "and $16, $2, $at", "dsrl $16, $16, 0x10", "bne $16, $10, 3f", "li $at, 1",
        "move $4, $11", "dsll $at, $at, 0x1f", "or $2, $2, $at", "li $at, -512", "and $5, $2, $at",
        "jal fn_31b78", "or $5, $5, $8",
        "addiu $15, $15, -1", "addu $8, $8, $9", "beqz $15, 4f", "nop",
        "3: addi $11, $11, 1", "li $at, 4", "bne $11, $at, 2b", "nop",
        "dsrl $9, $9, 1", "bnez $9, 1b", "nop",
        "4: daddiu $8, $8, -64", "jr $24", "dsll $2, $8, 0x19",
        ".set at", ".set reorder"
    )
}

/// Zeroes memory from `a0` up to `a1` in 128-byte steps, with a dummy read of physical 0 (uncached xkphys) each
/// time `a0` crosses a 16 KiB boundary.
#[unsafe(export_name = "rb_fn_017e4")]
#[unsafe(link_section = ".text.fn_017e4")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_range() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "li $7, 9", "dsll32 $7, $7, 0x1c",
        "1: andi $6, $4, 0x3fff", "bnez $6, 2f", "daddiu $4, $4, 128", "ld $0, 0($7)",
        "2: sd $0, -128($4)", "sd $0, -120($4)", "sd $0, -112($4)", "sd $0, -104($4)", "sd $0, -96($4)",
        "sd $0, -88($4)", "sd $0, -80($4)", "sd $0, -72($4)", "sd $0, -64($4)", "sd $0, -56($4)", "sd $0, -48($4)",
        "sd $0, -40($4)", "sd $0, -32($4)", "sd $0, -24($4)", "sd $0, -16($4)",
        "sltu $at, $4, $5", "bnez $at, 1b", "sd $0, -8($4)",
        "jr $ra", "nop",
        ".set at", ".set reorder"
    )
}

/// The main PROM's copy of `clear_range`.
#[unsafe(export_name = "rb_fn_31bb4")]
#[unsafe(link_section = ".text.fn_31bb4")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_range_main() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "li $7, 9", "dsll32 $7, $7, 0x1c",
        "1: andi $6, $4, 0x3fff", "bnez $6, 2f", "daddiu $4, $4, 128", "ld $0, 0($7)",
        "2: sd $0, -128($4)", "sd $0, -120($4)", "sd $0, -112($4)", "sd $0, -104($4)", "sd $0, -96($4)",
        "sd $0, -88($4)", "sd $0, -80($4)", "sd $0, -72($4)", "sd $0, -64($4)", "sd $0, -56($4)", "sd $0, -48($4)",
        "sd $0, -40($4)", "sd $0, -32($4)", "sd $0, -24($4)", "sd $0, -16($4)",
        "sltu $at, $4, $5", "bnez $at, 1b", "sd $0, -8($4)",
        "jr $ra", "nop",
        ".set at", ".set reorder"
    )
}

/// Totals the sizes of the HEART bank registers (two 32-bit halves in each of two doublewords from `0xaff00020`):
/// each half with its top bit set adds its size field (bits 21:16) plus one; the sum is returned shifted left 25.
#[unsafe(export_name = "rb_fn_0184c")]
#[unsafe(link_section = ".text.fn_0184c")]
#[unsafe(naked)]
pub unsafe extern "C" fn bank_total() -> u64 {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lui $3, 0xaff0", "move $2, $0", "ori $3, $3, 0x20", "daddiu $12, $3, 8",
        "1: ld $14, 0($3)", "li $at, 1", "dsll $at, $at, 0x1f", "and $13, $14, $at", "beqz $13, 2f", "lui $at, 0x3f",
        "and $13, $14, $at", "dsrl $13, $13, 0x10", "addiu $13, $13, 1", "addu $2, $2, $13",
        "2: li $at, 1", "dsrl32 $14, $14, 0", "dsll $at, $at, 0x1f", "and $13, $14, $at", "beqz $13, 3f", "lui $at, 0x3f",
        "and $13, $14, $at", "dsrl $13, $13, 0x10", "addiu $13, $13, 1", "addu $2, $2, $13",
        "3: beq $3, $12, 4f", "nop", "b 1b", "move $3, $12",
        "4: jr $ra", "dsll $2, $2, 0x19",
        ".set at", ".set reorder"
    )
}

/// The main PROM's copy of `bank_total`.
#[unsafe(export_name = "rb_fn_31c1c")]
#[unsafe(link_section = ".text.fn_31c1c")]
#[unsafe(naked)]
pub unsafe extern "C" fn bank_total_main() -> u64 {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lui $3, 0xaff0", "move $2, $0", "ori $3, $3, 0x20", "daddiu $12, $3, 8",
        "1: ld $14, 0($3)", "li $at, 1", "dsll $at, $at, 0x1f", "and $13, $14, $at", "beqz $13, 2f", "lui $at, 0x3f",
        "and $13, $14, $at", "dsrl $13, $13, 0x10", "addiu $13, $13, 1", "addu $2, $2, $13",
        "2: li $at, 1", "dsrl32 $14, $14, 0", "dsll $at, $at, 0x1f", "and $13, $14, $at", "beqz $13, 3f", "lui $at, 0x3f",
        "and $13, $14, $at", "dsrl $13, $13, 0x10", "addiu $13, $13, 1", "addu $2, $2, $13",
        "3: beq $3, $12, 4f", "nop", "b 1b", "move $3, $12",
        "4: jr $ra", "dsll $2, $2, 0x19",
        ".set at", ".set reorder"
    )
}

/// Zeroes the 128-byte line at `a0` (rounded down) with HEART's mode bit `0x200000` (register at `0xaff00000`) set
/// for the stores and cleared after.
#[unsafe(export_name = "rb_fn_358bc")]
#[unsafe(link_section = ".text.fn_358bc")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_line() {
    naked_asm!(
        ".set noreorder", ".set noat",
        "lui $2, 0xaff0", "ld $5, 0($2)", "lui $3, 0x20", "li $6, -128", "and $4, $4, $6", "or $5, $5, $3",
        "sd $5, 0($2)",
        "sd $0, 0($4)", "sd $0, 8($4)", "sd $0, 16($4)", "sd $0, 24($4)", "sd $0, 32($4)", "sd $0, 40($4)",
        "sd $0, 48($4)", "sd $0, 56($4)", "sd $0, 64($4)", "sd $0, 72($4)", "sd $0, 80($4)", "sd $0, 88($4)",
        "sd $0, 96($4)", "sd $0, 104($4)", "sd $0, 112($4)", "sd $0, 120($4)",
        "ld $at, 0($2)", "nor $3, $3, $0", "and $at, $at, $3", "jr $ra", "sd $at, 0($2)",
        ".set at", ".set reorder"
    )
}
