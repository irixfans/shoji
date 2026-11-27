//! Work package f: the third group of slice 1's functions; see spec-ip30prom-f.md. Two clock set-up leaves are Rust; the rest keep SGI's
//! sequence, as their frames' stack stores and delay-slot work are in the compared trace.

use core::arch::naked_asm;

use crate::hw::{rd8, rd32, wr8, wr32};

/// Sets up the DS1687 clock through IOC3 register `0x1f600028` (bits 18:15 cleared, bit 18 set meanwhile) and its index port
/// `0x1f6a0000` and data port `0x1f6c0000`; returns the byte of register `0x4a`, which it clears.
#[inline(always)]
unsafe fn rtc_setup() -> u64 {
    const IOC3: u64 = 0x9000_0000_1f60_0028;
    const IDX: u64 = 0x9000_0000_1f6a_0000;
    const DAT: u64 = 0x9000_0000_1f6c_0000;
    unsafe {
        let old = rd32(IOC3);
        wr32(IOC3, (old & 0xfff8_7fff) | 0x4_0000);
        rd32(IOC3);
        rd32(IOC3);
        wr8(IDX, 10);
        wr8(DAT, 0x20);
        wr8(IDX, 11);
        let b = rd8(DAT);
        wr8(IDX, 11);
        wr8(DAT, (b & 0x80) | 6);
        wr8(IDX, 117);
        let t = rd8(DAT);
        let extra = if t == b'n' || t == b'N' { 0 } else { 8 };
        wr8(IDX, 10);
        wr8(DAT, 48);
        wr8(IDX, 74);
        let r = rd8(DAT);
        wr8(IDX, 74);
        wr8(DAT, 0);
        wr8(IDX, 75);
        let c = rd8(DAT);
        wr8(IDX, 75);
        wr8(DAT, (c & 0x20) | 0x81 | extra);
        wr8(IDX, 12);
        rd8(DAT);
        wr8(IDX, 14);
        rd8(DAT);
        wr32(IOC3, old);
        rd32(IOC3);
        rd32(IOC3);
        r as u64
    }
}

/// Clock set-up (the boot stage's copy).
#[unsafe(export_name = "rb_fn_17804")]
#[unsafe(link_section = ".text.fn_17804")]
#[inline(never)]
pub unsafe extern "C" fn rtc_setup_boot() -> u64 {
    unsafe { rtc_setup() }
}

/// Clock set-up (the main PROM's copy).
#[unsafe(export_name = "rb_fn_581c4")]
#[unsafe(link_section = ".text.fn_581c4")]
#[inline(never)]
pub unsafe extern "C" fn rtc_setup_main() -> u64 {
    unsafe { rtc_setup() }
}

/// `(base)`: stores `0x1111...` at `base + 256` and its complement at `base`, then doubled patterns against `+0x800_0000`, `+0x200_0000` and
/// `+0x4000_0000` (`+0x400_0000` from Bridge revision 6, read only after the second fails), each aliasing test setting a bit of a mask; returns the word at `0x9fc1bf78 + mask`.
#[unsafe(export_name = "rb_fn_01610")]
#[unsafe(link_section = ".text.fn_01610")]
#[unsafe(naked)]
pub unsafe extern "C" fn bank_probe_boot() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $6, 0x1111", "daddiu $5, $4, 256", "ori $6, $6, 0x1111", "lui $3, 0x4000",
        "or $2, $0, $0", "dsll $6, $6, 0x10", "ori $6, $6, 0x1111", "dsll $6, $6, 0x10", "ori $6, $6, 0x1111", "sd $6, 0($5)",
        "nor $6, $6, $0", "sd $6, 0($4)", "nor $6, $6, $0", "ld $7, 0($5)", "bne $7, $6, .L1610_0", "sll $0, $0, 0x0",
        "ori $2, $2, 0x20", ".L1610_0:", "dsll $6, $6, 0x1", "lui $1, 0x800", "sd $6, 0($4)", "nor $6, $6, $0",
        "daddu $5, $4, $1", "sd $6, 0($5)", "nor $6, $6, $0", "ld $7, 0($4)", "bne $7, $6, .L1610_1", "sll $0, $0, 0x0",
        "beq $0, $0, .L1610_3", "ori $2, $2, 0x10", ".L1610_1:", "lui $1, 0xb800", "ori $1, $1, 0x4", "lwu $1, 0($1)",
        "dsrl $1, $1, 0x1c", "slti $1, $1, 6", "bne $1, $0, .L1610_2", "sll $0, $0, 0x0", "lui $3, 0x400", ".L1610_2:",
        "dsll $6, $6, 0x1", "lui $1, 0x200", "sd $6, 0($4)", "nor $6, $6, $0", "daddu $5, $4, $1", "sd $6, 0($5)",
        "nor $6, $6, $0", "ld $7, 0($4)", "bne $7, $6, .L1610_3", "sll $0, $0, 0x0", "ori $2, $2, 0x8", ".L1610_3:",
        "dsll $6, $6, 0x1", "daddu $5, $4, $3", "sd $6, 0($4)", "nor $6, $6, $0", "sd $6, 0($5)", "nor $6, $6, $0",
        "ld $7, 0($4)", "bne $7, $6, .L1610_4", "sll $0, $0, 0x0", "ori $2, $2, 0x4", ".L1610_4:", "lui $3, 0x0",
        "daddiu $3, $3, 0", "dsll $3, $3, 0x10", "daddiu $3, $3, -24638", "dsll $3, $3, 0x10", "daddiu $3, $3, -16520",
        "daddu $3, $3, $2", "jr $31", "lwu $2, 0($3)", ".set at", ".set reorder"
    )
}

/// The main PROM's copy of `fn_01610`, with its table at `0x9fca2d58`.
#[unsafe(export_name = "rb_fn_319e0")]
#[unsafe(link_section = ".text.fn_319e0")]
#[unsafe(naked)]
pub unsafe extern "C" fn bank_probe_main() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $6, 0x1111", "daddiu $5, $4, 256", "ori $6, $6, 0x1111", "lui $3, 0x4000",
        "or $2, $0, $0", "dsll $6, $6, 0x10", "ori $6, $6, 0x1111", "dsll $6, $6, 0x10", "ori $6, $6, 0x1111", "sd $6, 0($5)",
        "nor $6, $6, $0", "sd $6, 0($4)", "nor $6, $6, $0", "ld $7, 0($5)", "bne $7, $6, .L319e0_0", "sll $0, $0, 0x0",
        "ori $2, $2, 0x20", ".L319e0_0:", "dsll $6, $6, 0x1", "lui $1, 0x800", "sd $6, 0($4)", "nor $6, $6, $0",
        "daddu $5, $4, $1", "sd $6, 0($5)", "nor $6, $6, $0", "ld $7, 0($4)", "bne $7, $6, .L319e0_1", "sll $0, $0, 0x0",
        "beq $0, $0, .L319e0_3", "ori $2, $2, 0x10", ".L319e0_1:", "lui $1, 0xb800", "ori $1, $1, 0x4", "lwu $1, 0($1)",
        "dsrl $1, $1, 0x1c", "slti $1, $1, 6", "bne $1, $0, .L319e0_2", "sll $0, $0, 0x0", "lui $3, 0x400", ".L319e0_2:",
        "dsll $6, $6, 0x1", "lui $1, 0x200", "sd $6, 0($4)", "nor $6, $6, $0", "daddu $5, $4, $1", "sd $6, 0($5)",
        "nor $6, $6, $0", "ld $7, 0($4)", "bne $7, $6, .L319e0_3", "sll $0, $0, 0x0", "ori $2, $2, 0x8", ".L319e0_3:",
        "dsll $6, $6, 0x1", "daddu $5, $4, $3", "sd $6, 0($4)", "nor $6, $6, $0", "sd $6, 0($5)", "nor $6, $6, $0",
        "ld $7, 0($4)", "bne $7, $6, .L319e0_4", "sll $0, $0, 0x0", "ori $2, $2, 0x4", ".L319e0_4:", "lui $3, 0x0",
        "daddiu $3, $3, 0", "dsll $3, $3, 0x10", "daddiu $3, $3, -24630", "dsll $3, $3, 0x10", "daddiu $3, $3, 11608",
        "daddu $3, $3, $2", "jr $31", "lwu $2, 0($3)", ".set at", ".set reorder"
    )
}

/// The main PROM's first vector slot: jumps to `fn_304e8`.
#[unsafe(export_name = "rb_fn_30100")]
#[unsafe(link_section = ".text.fn_30100")]
#[unsafe(naked)]
pub unsafe extern "C" fn main_vector_slot() {
    naked_asm!(
        ".set noreorder", ".set noat", "j fn_304e8", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// Boot stage: stores marks in RAM, points sp at this processor's stack (`0x9000_0000_20ff_f000` less the
/// HEART ID doubleword shifted by 15) and runs `fn_184c`, keeping its result at `0x9000_0000_20f0_0008`.
#[unsafe(export_name = "rb_fn_00c10")]
#[unsafe(link_section = ".text.fn_00c10")]
#[unsafe(naked)]
pub unsafe extern "C" fn boot_stack_setup() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $3, 0xa800", "addiu $1, $0, -1", "daddiu $3, $3, 0", "dsrl $1, $1, 0x18",
        "dsll $3, $3, 0x10", "daddiu $3, $3, 8442", "lui $2, 0xdea", "dsll $3, $3, 0x10", "ori $2, $2, 0xdbed",
        "daddiu $3, $3, -25680", "lui $29, 0x9000", "and $3, $3, $1", "addiu $1, $0, 9", "dsll $29, $29, 0x10",
        "dsll32 $1, $1, 0x1c", "ori $29, $29, 0x2100", "or $3, $3, $1", "addiu $1, $0, -1", "sw $2, 0($3)", "lui $3, 0xa800",
        "mfhi $2", "daddiu $3, $3, 0", "dsrl $1, $1, 0x18", "dsll $3, $3, 0x10", "daddiu $3, $3, 8442", "dsll $29, $29, 0x10",
        "dsll $3, $3, 0x10", "daddiu $3, $3, -25696", "and $3, $3, $1", "addiu $1, $0, 9", "dsll32 $1, $1, 0x1c",
        "or $3, $3, $1", "addiu $1, $0, -1", "sw $2, 0($3)", "lui $3, 0xa800", "daddiu $3, $3, 0", "dsrl $1, $1, 0x18",
        "dsll $3, $3, 0x10", "daddiu $3, $3, 8433", "lui $2, 0xaff5", "dsll $3, $3, 0x10", "daddiu $3, $3, 32496",
        "and $3, $3, $1", "addiu $1, $0, 9", "dsll32 $1, $1, 0x1c", "or $3, $3, $1", "sd $29, 0($3)", "lui $29, 0x9000",
        "ld $2, 0($2)", "dsll $29, $29, 0x10", "ori $29, $29, 0x20ff", "dsll $2, $2, 0xf", "dsll $29, $29, 0x10",
        "ori $29, $29, 0xf000", "dsubu $29, $29, $2", "daddiu $29, $29, -16", "sd $31, 8($29)", "jal fn_0184c",
        "sll $0, $0, 0x0", "lui $3, 0xa800", "addiu $1, $0, -1", "daddiu $3, $3, 0", "dsrl $1, $1, 0x18", "dsll $3, $3, 0x10",
        "daddiu $3, $3, 8432", "dsll $3, $3, 0x10", "daddiu $3, $3, 8", "and $3, $3, $1", "addiu $1, $0, 9",
        "dsll32 $1, $1, 0x1c", "or $3, $3, $1", "sd $2, 0($3)", "ld $31, 8($29)", "daddiu $29, $29, 16", "jr $31",
        "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// The main PROM's copy of `fn_c10`: the same stores at other RAM addresses, calling `fn_31c1c`.
#[unsafe(export_name = "rb_fn_30fa0")]
#[unsafe(link_section = ".text.fn_30fa0")]
#[unsafe(naked)]
pub unsafe extern "C" fn main_stack_setup() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $3, 0xa800", "addiu $1, $0, -1", "daddiu $3, $3, 0", "dsrl $1, $1, 0x18",
        "dsll $3, $3, 0x10", "daddiu $3, $3, 8444", "lui $2, 0xdea", "dsll $3, $3, 0x10", "ori $2, $2, 0xdbed",
        "daddiu $3, $3, -31680", "lui $29, 0x9000", "and $3, $3, $1", "addiu $1, $0, 9", "dsll $29, $29, 0x10",
        "dsll32 $1, $1, 0x1c", "ori $29, $29, 0x2100", "or $3, $3, $1", "addiu $1, $0, -1", "sw $2, 0($3)", "lui $3, 0xa800",
        "mfhi $2", "daddiu $3, $3, 0", "dsrl $1, $1, 0x18", "dsll $3, $3, 0x10", "daddiu $3, $3, 8444", "dsll $29, $29, 0x10",
        "dsll $3, $3, 0x10", "daddiu $3, $3, -31696", "and $3, $3, $1", "addiu $1, $0, 9", "dsll32 $1, $1, 0x1c",
        "or $3, $3, $1", "addiu $1, $0, -1", "sw $2, 0($3)", "lui $3, 0xa800", "daddiu $3, $3, 0", "dsrl $1, $1, 0x18",
        "dsll $3, $3, 0x10", "daddiu $3, $3, 8434", "lui $2, 0xaff5", "dsll $3, $3, 0x10", "daddiu $3, $3, 21752",
        "and $3, $3, $1", "addiu $1, $0, 9", "dsll32 $1, $1, 0x1c", "or $3, $3, $1", "sd $29, 0($3)", "lui $29, 0x9000",
        "ld $2, 0($2)", "dsll $29, $29, 0x10", "ori $29, $29, 0x20ff", "dsll $2, $2, 0xf", "dsll $29, $29, 0x10",
        "ori $29, $29, 0xf000", "dsubu $29, $29, $2", "daddiu $29, $29, -16", "sd $31, 8($29)", "jal fn_31c1c",
        "sll $0, $0, 0x0", "lui $3, 0xa800", "addiu $1, $0, -1", "daddiu $3, $3, 0", "dsrl $1, $1, 0x18", "dsll $3, $3, 0x10",
        "daddiu $3, $3, 8434", "dsll $3, $3, 0x10", "daddiu $3, $3, 20888", "and $3, $3, $1", "addiu $1, $0, 9",
        "dsll32 $1, $1, 0x1c", "or $3, $3, $1", "sd $2, 0($3)", "ld $31, 8($29)", "daddiu $29, $29, 16", "jr $31",
        "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// Zeroes CP0 28, 29 and 26, then issues cache operation `0x1c` at byte offsets 0 and 1 of each 4 bytes over half of
/// `fn_4adf0()` bytes from `0xa800_0000_2000_0000`.
#[unsafe(export_name = "rb_fn_31ca0")]
#[unsafe(link_section = ".text.fn_31ca0")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_ecc_icache() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 8($29)", "jal fn_4adf0", "sll $0, $0, 0x0",
        "dsrl $3, $2, 0x1", "lui $2, 0xa800", "dsll $2, $2, 0x10", "ori $2, $2, 0x2000", "dsll $2, $2, 0x10",
        "daddu $3, $3, $2", "mtc0 $0, $28", "mtc0 $0, $29", "mtc0 $0, $26", ".L31ca0_0:", "daddiu $2, $2, 64",
        "cache 0x1c, -64($2)", "cache 0x1c, -63($2)", "cache 0x1c, -60($2)", "cache 0x1c, -59($2)", "cache 0x1c, -56($2)",
        "cache 0x1c, -55($2)", "cache 0x1c, -52($2)", "cache 0x1c, -51($2)", "cache 0x1c, -48($2)", "cache 0x1c, -47($2)",
        "cache 0x1c, -44($2)", "cache 0x1c, -43($2)", "cache 0x1c, -40($2)", "cache 0x1c, -39($2)", "cache 0x1c, -36($2)",
        "cache 0x1c, -35($2)", "cache 0x1c, -32($2)", "cache 0x1c, -31($2)", "cache 0x1c, -28($2)", "cache 0x1c, -27($2)",
        "cache 0x1c, -24($2)", "cache 0x1c, -23($2)", "cache 0x1c, -20($2)", "cache 0x1c, -19($2)", "cache 0x1c, -16($2)",
        "cache 0x1c, -15($2)", "cache 0x1c, -12($2)", "cache 0x1c, -11($2)", "cache 0x1c, -8($2)", "cache 0x1c, -7($2)",
        "cache 0x1c, -4($2)", "sltu $1, $2, $3", "bne $1, $0, .L31ca0_0", "cache 0x1c, -3($2)", "ld $31, 8($29)",
        "daddiu $29, $29, 16", "jr $31", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// Stores the three caches' size, line size and line mask words at `0xa800_0000_20fb_84d0..84e0` from `fn_4add0`, `fn_4adf0`, `fn_4ae14`.
#[unsafe(export_name = "rb_fn_4ae34")]
#[unsafe(link_section = ".text.fn_4ae34")]
#[unsafe(naked)]
pub unsafe extern "C" fn record_cache_geometry() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 8($29)", "jal fn_4add0", "sll $0, $0, 0x0",
        "lui $1, 0xa800", "addiu $4, $0, 128", "daddiu $1, $1, 0", "dsll $1, $1, 0x10", "daddiu $1, $1, 8444",
        "dsll $1, $1, 0x10", "daddiu $1, $1, -31536", "sw $2, 0($1)", "lui $1, 0xa800", "daddiu $1, $1, 0",
        "dsll $1, $1, 0x10", "daddiu $1, $1, 8444", "dsll $1, $1, 0x10", "daddiu $1, $1, -31552", "sw $4, 0($1)",
        "lui $1, 0xa800", "addiu $4, $0, 127", "daddiu $1, $1, 0", "dsll $1, $1, 0x10", "daddiu $1, $1, 8444",
        "dsll $1, $1, 0x10", "daddiu $1, $1, -31568", "sw $4, 0($1)", "lui $1, 0xa800", "daddiu $1, $1, 0",
        "dsll $1, $1, 0x10", "daddiu $1, $1, 8435", "dsll $1, $1, 0x10", "daddiu $1, $1, -1264", "jal fn_4adf0",
        "sd $4, 0($1)", "lui $1, 0xa800", "addiu $4, $0, 64", "daddiu $1, $1, 0", "dsll $1, $1, 0x10", "daddiu $1, $1, 8444",
        "dsll $1, $1, 0x10", "daddiu $1, $1, -31584", "sw $2, 0($1)", "lui $1, 0xa800", "daddiu $1, $1, 0",
        "dsll $1, $1, 0x10", "daddiu $1, $1, 8444", "dsll $1, $1, 0x10", "daddiu $1, $1, -31600", "sw $4, 0($1)",
        "lui $1, 0xa800", "addiu $4, $0, 63", "daddiu $1, $1, 0", "dsll $1, $1, 0x10", "daddiu $1, $1, 8444",
        "dsll $1, $1, 0x10", "daddiu $1, $1, -31664", "jal fn_4ae14", "sw $4, 0($1)", "lui $1, 0xa800", "addiu $4, $0, 32",
        "daddiu $1, $1, 0", "dsll $1, $1, 0x10", "daddiu $1, $1, 8444", "dsll $1, $1, 0x10", "daddiu $1, $1, -31632",
        "sw $2, 0($1)", "lui $1, 0xa800", "daddiu $1, $1, 0", "dsll $1, $1, 0x10", "daddiu $1, $1, 8444", "dsll $1, $1, 0x10",
        "daddiu $1, $1, -31648", "sw $4, 0($1)", "lui $1, 0xa800", "addiu $4, $0, 31", "daddiu $1, $1, 0", "dsll $1, $1, 0x10",
        "daddiu $1, $1, 8444", "dsll $1, $1, 0x10", "daddiu $1, $1, -31520", "sw $4, 0($1)", "ld $31, 8($29)",
        "daddiu $29, $29, 16", "jr $31", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// `(addr, len)`: for an address in the cached xkphys windows or kseg0, index writeback-invalidates the range (ops 1 and 0 per
/// 64 bytes up to half the word at `0xa800_0000_20fb_8470`, then op 3 per 128 bytes and op `0x14` at the last line).
#[unsafe(export_name = "rb_fn_4afc0")]
#[unsafe(link_section = ".text.fn_4afc0")]
#[unsafe(naked)]
pub unsafe extern "C" fn flush_range() {
    naked_asm!(
        ".set noreorder", ".set noat", "dsrl32 $12, $4, 0x8", "lui $13, 0xa8", "beq $12, $13, .L4afc0_0", "sll $0, $0, 0x0",
        "lui $13, 0x98", "beq $12, $13, .L4afc0_0", "sll $0, $0, 0x0", "lui $13, 0xa0", "beq $12, $13, .L4afc0_0",
        "sll $0, $0, 0x0", "dsra $12, $4, 0x1d", "addiu $13, $0, -4", "beq $12, $13, .L4afc0_0", "sll $0, $0, 0x0", "jr $31",
        "sll $0, $0, 0x0", ".L4afc0_0:", "daddu $5, $5, $4", "addiu $1, $0, -128", "daddiu $5, $5, 127", "and $4, $4, $1",
        "and $5, $5, $1", "lui $14, 0xa800", "daddiu $14, $14, 0", "dsll $14, $14, 0x10", "daddiu $14, $14, 8444",
        "dsll $14, $14, 0x10", "daddiu $14, $14, -31632", "lw $14, 0($14)", "or $12, $4, $0", "or $13, $5, $0",
        "srl $14, $14, 0x1", "daddu $8, $12, $14", "sltu $1, $13, $8", "bne $1, $0, .L4afc0_1", "sll $0, $0, 0x0",
        "or $13, $8, $0", ".L4afc0_1:", "daddiu $12, $12, 64", "cache 0x1, -32($12)", "cache 0x1, -31($12)",
        "cache 0x1, -64($12)", "cache 0x1, -63($12)", "cache 0x0, -64($12)", "sltu $1, $12, $13", "bne $1, $0, .L4afc0_1",
        "cache 0x0, -63($12)", ".L4afc0_2:", "daddiu $4, $4, 128", "cache 0x3, -128($4)", "sltu $1, $4, $5",
        "bne $1, $0, .L4afc0_2", "cache 0x3, -127($4)", "cache 0x14, -128($4)", "jr $31", "sll $0, $0, 0x0", ".set at",
        ".set reorder"
    )
}

/// `(a0..a4)`: calls the RAM copy of the flash routine (`fn_616f4` makes it when the pointer at +2112 is null) with the five
/// arguments, masking the interrupt with `fn_50dfc` (and `fn_50d48` after) unless the flag at +2140 says it is masked.
#[unsafe(export_name = "rb_fn_6137c")]
#[unsafe(link_section = ".text.fn_6137c")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_flash_ram_routine() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -64", "sd $16, 0($29)", "lui $16, 0xa800", "sd $6, 40($29)",
        "lui $24, 0x20f2", "daddiu $16, $16, 0", "sd $7, 32($29)", "daddiu $24, $24, 26792", "dsll32 $16, $16, 0x0",
        "sd $30, 24($29)", "dadd $16, $16, $24", "ld $1, 2112($16)", "sd $23, 16($29)", "or $23, $4, $0", "or $30, $5, $0",
        "sd $21, 8($29)", "or $21, $8, $0", "beq $1, $0, .L6137c_3", "sd $31, 48($29)", "lw $24, 2140($16)", ".L6137c_0:",
        "beq $24, $0, .L6137c_4", "sd $17, 56($29)", "or $17, $0, $0", ".L6137c_1:", "ld $25, 2112($16)", "or $4, $23, $0",
        "or $5, $30, $0", "ld $6, 40($29)", "ld $7, 32($29)", "jalr $25", "or $8, $21, $0", "ld $21, 8($29)",
        "ld $23, 16($29)", "beq $17, $0, .L6137c_2", "or $30, $2, $0", "jal fn_50d48", "sll $0, $0, 0x0", "sw $0, 2140($16)",
        ".L6137c_2:", "ld $31, 48($29)", "ld $16, 0($29)", "ld $17, 56($29)", "or $2, $30, $0", "ld $30, 24($29)", "jr $31",
        "daddiu $29, $29, 64", ".L6137c_3:", "jal fn_616f4", "sll $0, $0, 0x0", "beq $0, $0, .L6137c_0", "lw $24, 2140($16)",
        ".L6137c_4:", "jal fn_50dfc", "sll $0, $0, 0x0", "addiu $17, $0, 1", "beq $0, $0, .L6137c_1", "sw $17, 2140($16)",
        ".set at", ".set reorder"
    )
}

/// `(p, n)`: zero-fills `n` bytes at `p`: byte stores under 15, else doubleword stores (`sdl`, then 64, 32, 16, 8 bytes at a time, `sdr`).
#[unsafe(export_name = "rb_fn_87f08")]
#[unsafe(link_section = ".text.fn_87f08")]
#[unsafe(naked)]
pub unsafe extern "C" fn zero_bytes() {
    naked_asm!(
        ".set noreorder", ".set noat", "slti $1, $5, 15", "bne $1, $0, .L87f08_6", "dnegu $3, $4", "andi $3, $3, 0x7",
        "beq $3, $0, .L87f08_0", "dsubu $5, $5, $3", "sdl $0, 0($4)", "daddu $4, $4, $3", ".L87f08_0:", "addiu $1, $0, -64",
        "and $7, $5, $1", "beq $7, $0, .L87f08_2", "dsubu $5, $5, $7", "daddu $7, $7, $4", ".L87f08_1:", "daddiu $4, $4, 64",
        "sd $0, -64($4)", "sd $0, -56($4)", "sd $0, -48($4)", "sd $0, -40($4)", "sd $0, -32($4)", "sd $0, -24($4)",
        "sd $0, -16($4)", "bne $4, $7, .L87f08_1", "sd $0, -8($4)", ".L87f08_2:", "andi $7, $5, 0x20", "beq $7, $0, .L87f08_3",
        "dsubu $5, $5, $7", "daddiu $4, $4, 32", "sd $0, -32($4)", "sd $0, -24($4)", "sd $0, -16($4)", "sd $0, -8($4)",
        ".L87f08_3:", "andi $7, $5, 0x10", "beq $7, $0, .L87f08_4", "dsubu $5, $5, $7", "daddiu $4, $4, 16", "sd $0, -16($4)",
        "sd $0, -8($4)", ".L87f08_4:", "andi $7, $5, 0x8", "beq $7, $0, .L87f08_5", "dsubu $5, $5, $7", "daddiu $4, $4, 8",
        "sd $0, -8($4)", ".L87f08_5:", "beq $5, $0, .L87f08_8", "daddu $4, $4, $5", "sdr $0, -1($4)", "jr $31",
        "sll $0, $0, 0x0", ".L87f08_6:", "blez $5, .L87f08_8", "daddu $5, $5, $4", ".L87f08_7:", "daddiu $4, $4, 1",
        "bne $4, $5, .L87f08_7", "sb $0, -1($4)", ".L87f08_8:", "jr $31", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// `(v)`: rechecks the clock-RAM cache's checksum (`fn_6b200`), clearing bit 5 of its byte 102 and rewriting the cache after a mismatch;
/// returns 1 when the first byte of `fn_6b41c(2, 1)` equals `v`.
#[unsafe(export_name = "rb_fn_6b62c")]
#[unsafe(link_section = ".text.fn_6b62c")]
#[unsafe(naked)]
pub unsafe extern "C" fn check_nvram_byte() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "sd $31, 8($29)", "addiu $5, $0, 1", "sd $4, 0($29)",
        "addiu $4, $0, 1", "jal fn_6b41c", "sd $16, 16($29)", "jal fn_6b200", "lbu $16, 0($2)", "beq $16, $2, .L6b62c_1",
        "addiu $5, $0, 1", "lui $3, 0x20f3", "lui $2, 0xa800", "daddiu $2, $2, 0", "daddiu $3, $3, -16800",
        "dsll32 $2, $2, 0x0", "dadd $2, $2, $3", "lbu $6, 102($2)", "andi $1, $6, 0x20", "beq $1, $0, .L6b62c_5",
        "xori $3, $6, 0x20", "jal fn_6b200", "sb $3, 102($2)", "beq $16, $2, .L6b62c_0", "lui $16, 0x0",
        "beq $0, $0, .L6b62c_3", "or $2, $0, $0", ".L6b62c_0:", "lui $24, 0x9fca", "daddiu $16, $16, 0",
        "daddiu $24, $24, -11280", "dsll32 $16, $16, 0x0", "dadd $16, $16, $24", "jal fn_8bab0", "daddiu $4, $16, 8",
        "daddiu $6, $16, 64", "addiu $5, $0, 1", "jal fn_6b45c", "addiu $4, $0, 84", "jal fn_6b818", "sll $0, $0, 0x0",
        "addiu $5, $0, 1", ".L6b62c_1:", "ld $16, 0($29)", "jal fn_6b41c", "addiu $4, $0, 2", "lbu $24, 0($2)",
        "beq $24, $16, .L6b62c_2", "or $2, $0, $0", "beq $0, $0, .L6b62c_4", "ld $31, 8($29)", ".L6b62c_2:", "addiu $2, $0, 1",
        ".L6b62c_3:", "ld $31, 8($29)", ".L6b62c_4:", "ld $16, 16($29)", "jr $31", "daddiu $29, $29, 32", ".L6b62c_5:",
        "beq $0, $0, .L6b62c_3", "or $2, $0, $0", ".set at", ".set reorder"
    )
}

/// Clears the word at `0xa800_0000_20f2_bf5c`, then tries `fn_6b62c` with 2 to 6 and keeps the first that answers there; runs
/// `fn_6b818`, and `fn_6b760` if none did; returns 1 if one did.
#[unsafe(export_name = "rb_fn_6b84c")]
#[unsafe(link_section = ".text.fn_6b84c")]
#[unsafe(naked)]
pub unsafe extern "C" fn find_nvram_version() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "sd $16, 0($29)", "lui $16, 0xa800", "sd $17, 16($29)",
        "lui $17, 0x20f3", "daddiu $16, $16, 0", "daddiu $17, $17, -16800", "dsll32 $16, $16, 0x0", "sd $31, 8($29)",
        "dadd $16, $16, $17", "addiu $4, $0, 2", "jal fn_6b62c", "sw $0, 252($16)", "beq $2, $0, .L6b84c_2",
        "addiu $24, $0, 2", "addiu $17, $0, 1", "sw $24, 252($16)", ".L6b84c_0:", "jal fn_6b818", "ld $16, 0($29)",
        "beq $17, $0, .L6b84c_3", "ld $31, 8($29)", ".L6b84c_1:", "or $2, $17, $0", "ld $17, 16($29)", "jr $31",
        "daddiu $29, $29, 32", ".L6b84c_2:", "jal fn_6b62c", "addiu $4, $0, 3", "beq $2, $0, .L6b84c_4", "addiu $25, $0, 3",
        "addiu $17, $0, 1", "beq $0, $0, .L6b84c_0", "sw $25, 252($16)", ".L6b84c_3:", "jal fn_6b760", "sll $0, $0, 0x0",
        "beq $0, $0, .L6b84c_1", "ld $31, 8($29)", ".L6b84c_4:", "jal fn_6b62c", "addiu $4, $0, 4", "beq $2, $0, .L6b84c_5",
        "addiu $17, $0, 1", "addiu $31, $0, 4", "beq $0, $0, .L6b84c_0", "sw $31, 252($16)", ".L6b84c_5:", "jal fn_6b62c",
        "addiu $4, $0, 5", "beq $2, $0, .L6b84c_6", "addiu $17, $0, 1", "addiu $1, $0, 5", "beq $0, $0, .L6b84c_0",
        "sw $1, 252($16)", ".L6b84c_6:", "jal fn_6b62c", "addiu $4, $0, 6", "beq $2, $0, .L6b84c_7", "addiu $17, $0, 1",
        "addiu $2, $0, 6", "beq $0, $0, .L6b84c_0", "sw $2, 252($16)", ".L6b84c_7:", "beq $0, $0, .L6b84c_0", "or $17, $0, $0",
        ".set at", ".set reorder"
    )
}

/// Reads the string at physical `0x1f0000b4` into a local buffer (`fn_6de58`), searches it for the strings at `0x9fc976f0`/`f8` (`fn_8fa18`,
/// `fn_8fad4`, `fn_8eb20`) and stores a number `<< 16 | ` the byte at +9 of the match at `0xa800_0000_20f2_5190`.
#[unsafe(export_name = "rb_fn_51288")]
#[unsafe(link_section = ".text.fn_51288")]
#[unsafe(naked)]
pub unsafe extern "C" fn parse_id_string() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -288", "daddiu $5, $29, 0", "sd $17, 264($29)", "lui $4, 0x9000",
        "lui $6, 0x1f00", "sd $16, 272($29)", "ori $6, $6, 0xb4", "dsll32 $4, $4, 0x0", "sd $31, 256($29)", "jal fn_6de58",
        "or $4, $4, $6", "lui $16, 0x0", "lui $24, 0x9fc9", "daddiu $16, $16, 0", "daddiu $24, $24, 30376",
        "dsll32 $16, $16, 0x0", "daddiu $4, $29, 0", "dadd $16, $16, $24", "jal fn_8fa18", "daddiu $5, $16, 72",
        "bne $2, $0, .L51288_3", "addiu $5, $0, 45", "addiu $17, $0, 1", ".L51288_0:", "daddiu $5, $16, 80", ".L51288_1:",
        "jal fn_8fa18", "daddiu $4, $29, 0", "or $6, $0, $0", "lui $25, 0x20f2", "ld $16, 272($29)", "lui $24, 0xa800",
        "daddiu $25, $25, 20872", "ld $31, 256($29)", "beq $2, $0, .L51288_2", "daddiu $24, $24, 0", "lbu $6, 9($2)",
        ".L51288_2:", "dsll32 $24, $24, 0x0", "sll $17, $17, 0x10", "dadd $24, $24, $25", "or $17, $6, $17", "sw $17, 8($24)",
        "ld $17, 264($29)", "jr $31", "daddiu $29, $29, 288", ".L51288_3:", "jal fn_8fad4", "daddiu $4, $2, 5",
        "bne $2, $0, .L51288_4", "addiu $17, $0, 1", "beq $0, $0, .L51288_1", "daddiu $5, $16, 80", ".L51288_4:",
        "addiu $5, $0, 45", "jal fn_8fad4", "daddiu $4, $2, 1", "bne $2, $0, .L51288_5", "addiu $17, $0, 1",
        "beq $0, $0, .L51288_1", "daddiu $5, $16, 80", ".L51288_5:", "jal fn_8eb20", "daddiu $4, $2, 1",
        "beq $0, $0, .L51288_0", "or $17, $2, $0", ".set at", ".set reorder"
    )
}

/// `(dst, src, n)`: appends the `n` bytes at `src` to the string at `dst`: 33 to 127 copied, controls and bytes over 127 as `.`,
/// spaces dropped, `:` `;` rewritten in `src` as `?` and 255 as a space; one space if nothing was added; NUL-terminated.
#[unsafe(export_name = "rb_fn_6d3a0")]
#[unsafe(link_section = ".text.fn_6d3a0")]
#[unsafe(naked)]
pub unsafe extern "C" fn append_printable() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "sd $5, 0($29)", "sd $16, 24($29)", "or $16, $4, $0",
        "sd $17, 16($29)", "sd $31, 8($29)", "jal fn_8f98c", "or $17, $6, $0", "addiu $1, $0, 32", "daddu $14, $2, $16",
        "ld $7, 0($29)", "blez $17, .L6d3a0_9", "or $16, $14, $0", "or $5, $7, $0", "addiu $13, $0, 32", "addiu $8, $0, 58",
        "addiu $12, $0, 63", "addiu $9, $0, 255", "addiu $11, $0, 46", "addiu $10, $0, 59", "beq $0, $0, .L6d3a0_4",
        "daddu $7, $17, $7", ".L6d3a0_0:", "slti $15, $6, 32", ".L6d3a0_1:", "daddiu $5, $5, 1", "bne $15, $0, .L6d3a0_2",
        "slti $24, $6, 128", "bne $24, $0, .L6d3a0_3", "sll $0, $0, 0x0", ".L6d3a0_2:", "sb $11, 0($16)", "daddiu $16, $16, 1",
        ".L6d3a0_3:", "beq $5, $7, .L6d3a0_9", "sll $0, $0, 0x0", ".L6d3a0_4:", "lbu $6, 0($5)", "beq $8, $6, .L6d3a0_7",
        "sll $0, $0, 0x0", "beq $10, $6, .L6d3a0_7", "sll $0, $0, 0x0", ".L6d3a0_5:", "beq $9, $6, .L6d3a0_8", ".L6d3a0_6:",
        "slti $25, $6, 33", "bne $25, $0, .L6d3a0_0", "slti $31, $6, 128", "beq $31, $0, .L6d3a0_1", "slti $15, $6, 32",
        "sb $6, 0($16)", "lbu $6, 0($5)", "beq $0, $0, .L6d3a0_0", "daddiu $16, $16, 1", ".L6d3a0_7:", "sb $12, 0($5)",
        "beq $0, $0, .L6d3a0_5", "addiu $6, $0, 63", ".L6d3a0_8:", "sb $13, 0($5)", "beq $0, $0, .L6d3a0_6",
        "addiu $6, $0, 32", ".L6d3a0_9:", "ld $17, 16($29)", "bne $14, $16, .L6d3a0_10", "ld $31, 8($29)", "sb $1, 0($16)",
        "daddiu $16, $16, 1", ".L6d3a0_10:", "sb $0, 0($16)", "ld $16, 24($29)", "jr $31", "daddiu $29, $29, 32", ".set at",
        ".set reorder"
    )
}

/// `(n)`: takes the two-processor lock of the 16-byte entry `n` at `0xa800_0000_20f2_d7d0`: flag 1, claim turn, flag 2, then
/// waits while the other processor's flag is 2.
#[unsafe(export_name = "rb_fn_74ccc")]
#[unsafe(link_section = ".text.fn_74ccc")]
#[unsafe(naked)]
pub unsafe extern "C" fn lock_entry() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -48", "sd $17, 24($29)", "sd $19, 16($29)", "sd $16, 8($29)",
        "sd $31, 40($29)", "sd $20, 32($29)", "or $20, $4, $0", "jal fn_5818c", "sd $18, 0($29)", "or $17, $2, $0",
        "dsll32 $24, $20, 0x0", "lui $16, 0xa800", "lui $18, 0x20f3", "daddiu $16, $16, 0", "daddiu $18, $18, -10288",
        "dsll32 $16, $16, 0x0", "dsrl $24, $24, 0x1c", "dadd $16, $16, $18", "dsll $18, $2, 0x2", "daddu $16, $16, $24",
        "addiu $19, $0, 2", "daddu $18, $18, $16", "addiu $20, $0, 1", ".L74ccc_0:", "jal fn_58100", "sw $20, 0($18)",
        "lw $24, 8($16)", "beq $24, $17, .L74ccc_3", "sll $0, $0, 0x0", ".L74ccc_1:", "lw $25, 8($16)", "dsll $25, $25, 0x2",
        "daddu $25, $16, $25", "lw $25, 0($25)", "beq $25, $0, .L74ccc_6", "sll $0, $0, 0x0", ".L74ccc_2:", "lw $31, 8($16)",
        "bne $31, $17, .L74ccc_1", "sll $0, $0, 0x0", ".L74ccc_3:", "jal fn_58100", "sw $19, 0($18)", "or $4, $16, $0",
        "or $2, $0, $0", ".L74ccc_4:", "beq $17, $2, .L74ccc_5", "sll $0, $0, 0x0", "lw $1, 0($4)", "beq $1, $19, .L74ccc_0",
        "addiu $20, $0, 1", ".L74ccc_5:", "addiu $2, $2, 1", "bne $2, $19, .L74ccc_4", "daddiu $4, $4, 4", "ld $16, 8($29)",
        "ld $17, 24($29)", "ld $31, 40($29)", "ld $18, 0($29)", "or $2, $0, $0", "ld $19, 16($29)", "ld $20, 32($29)",
        "jr $31", "daddiu $29, $29, 48", ".L74ccc_6:", "jal fn_58100", "sw $17, 8($16)", "beq $0, $0, .L74ccc_2",
        "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// `(p)`: sets words 9, 13, 15, 33, 67, 69 and 75 of `p`, runs `fn_52b3c`, `fn_53218` and `fn_52cdc` by the ID in word 1, then
/// sets bit 21 of word 9 and rewrites word 67.
#[unsafe(export_name = "rb_fn_52a38")]
#[unsafe(link_section = ".text.fn_52a38")]
#[unsafe(naked)]
pub unsafe extern "C" fn init_unit() {
    naked_asm!(
        ".set noreorder", ".set noat", "lw $3, 36($4)", "andi $3, $3, 0xf", "addiu $3, $3, -1", "daddiu $29, $29, -16",
        "andi $3, $3, 0x7", "sd $31, 0($29)", "addiu $3, $3, 51", "lui $7, 0x8", "sd $16, 8($29)", "sll $6, $3, 0x18",
        "or $6, $6, $7", "sw $6, 52($4)", "addiu $5, $0, 128", "sw $5, 60($4)", "sw $3, 300($4)", "lui $2, 0x80",
        "sw $2, 132($4)", "addiu $1, $0, 127", "sw $0, 268($4)", "or $16, $4, $0", "jal fn_52b3c", "sw $1, 276($4)",
        "lw $4, 4($16)", "srl $4, $4, 0xc", "dli $5, 0xd002", "andi $4, $4, 0xffff", "beq $4, $5, .L52a38_2",
        "sll $0, $0, 0x0", "lw $5, 12($16)", "andi $5, $5, 0x20", "beq $5, $0, .L52a38_0", "sll $0, $0, 0x0", "jal fn_53218",
        "or $4, $16, $0", ".L52a38_0:", "jal fn_52cdc", "or $4, $16, $0", ".L52a38_1:", "lw $13, 36($16)", "lui $14, 0x20",
        "or $13, $13, $14", "sw $13, 36($16)", "lw $12, 36($16)", "addiu $11, $0, 127", "sw $11, 276($16)", "addiu $7, $0, -1",
        "lui $10, 0x7fff", "lw $9, 268($16)", "ld $31, 0($29)", "dli $8, 0xffcb", "ori $10, $10, 0xff00", "dsll $8, $8, 0x10",
        "or $9, $9, $10", "sw $9, 268($16)", "dsll32 $7, $7, 0x0", "ori $8, $8, 0xffff", "lw $6, 268($16)", "or $7, $7, $8",
        "and $6, $6, $7", "sw $6, 268($16)", "ld $16, 8($29)", "jr $31", "daddiu $29, $29, 16", ".L52a38_2:", "jal fn_53218",
        "or $4, $16, $0", "beq $0, $0, .L52a38_1", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// `(out)`: under `fn_74ccc`'s lock, finds the first of 50 16-byte entries from `0xa800_0000_20f2_d7d0` whose word 3 is not 1, stores its index
/// at `*out`, zeroes words 0, 1 and 2, sets bit 0 of word 3 and releases the lock (`fn_74dc4`); `fn_80528` first if all 50 are taken.
#[unsafe(export_name = "rb_fn_74b10")]
#[unsafe(link_section = ".text.fn_74b10")]
#[unsafe(naked)]
pub unsafe extern "C" fn alloc_queue_entry() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -48", "sd $30, 0($29)", "or $30, $4, $0", "lui $6, 0x9fc8",
        "daddiu $6, $6, 19448", "lui $5, 0x0", "lui $24, 0x20f3", "sd $18, 8($29)", "lui $18, 0xa800", "sd $17, 32($29)",
        "daddiu $24, $24, -10288", "daddiu $18, $18, 0", "sd $16, 40($29)", "daddiu $5, $5, 0", "dsll32 $18, $18, 0x0",
        "sd $31, 16($29)", "dsll32 $5, $5, 0x0", "dadd $18, $18, $24", "dadd $5, $5, $6", "jal fn_74ccc", "lw $4, 800($18)",
        "or $16, $18, $0", "addiu $8, $0, 1", "or $17, $0, $0", "daddiu $7, $18, 800", "addiu $24, $0, 50", ".L74b10_0:",
        "lw $6, 12($16)", "bne $6, $8, .L74b10_1", "sll $0, $0, 0x0", "daddiu $16, $16, 16", "bne $16, $7, .L74b10_0",
        "addiu $17, $17, 1", "dsll $16, $17, 0x4", "daddu $16, $18, $16", ".L74b10_1:", "beq $17, $24, .L74b10_4",
        "sd $2, 24($29)", ".L74b10_2:", "or $9, $16, $0", "daddiu $8, $16, 8", "or $7, $16, $0", "sw $17, 0($30)",
        ".L74b10_3:", "daddiu $7, $7, 4", "bne $7, $8, .L74b10_3", "sw $0, -4($7)", "ld $17, 32($29)", "ld $16, 40($29)",
        "ld $30, 0($29)", "lw $4, 800($18)", "lw $25, 12($9)", "sw $0, 8($9)", "or $5, $2, $0", "ori $25, $25, 0x1",
        "jal fn_74dc4", "sw $25, 12($9)", "ld $31, 16($29)", "ld $18, 8($29)", "jr $31", "daddiu $29, $29, 48", ".L74b10_4:",
        "lui $4, 0x0", "daddiu $4, $4, 0", "lui $5, 0x9fca", "dsll32 $4, $4, 0x0", "daddiu $5, $5, -5304", "dadd $4, $4, $5",
        "jal fn_80528", "daddiu $4, $4, 8", "beq $0, $0, .L74b10_2", "ld $2, 24($29)", ".set at", ".set reorder"
    )
}

/// `(n)`: for `n` 0, 3 or 15, the word at +4 of the flash block at the window plus `0x2ff00`, `0x30000` or `0xf0000` when `fn_61c18`
/// (`fn_61bcc` for 15) accepts the address, else 0; 0 for other `n`.
#[unsafe(export_name = "rb_fn_61d6c")]
#[unsafe(link_section = ".text.fn_61d6c")]
#[unsafe(naked)]
pub unsafe extern "C" fn flash_read_word() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "addiu $2, $0, 15", "beq $4, $0, .L61d6c_3", "sd $31, 24($29)",
        "addiu $1, $0, 3", "beq $4, $1, .L61d6c_4", "sll $0, $0, 0x0", "beq $4, $2, .L61d6c_2", "lui $4, 0xa800", ".L61d6c_0:",
        "or $2, $0, $0", ".L61d6c_1:", "ld $31, 24($29)", "jr $31", "daddiu $29, $29, 32", ".L61d6c_2:", "lui $5, 0x20f2",
        "daddiu $4, $4, 0", "daddiu $5, $5, 26792", "dsll32 $4, $4, 0x0", "dadd $4, $4, $5", "ld $4, 2120($4)", "lui $6, 0xf",
        "addiu $5, $0, -7", "dsll32 $5, $5, 0x1c", "daddu $4, $4, $6", "or $4, $4, $5", "jal fn_61bcc", "sd $4, 16($29)",
        "beq $2, $0, .L61d6c_0", "ld $2, 16($29)", "beq $0, $0, .L61d6c_1", "lw $2, 4($2)", ".L61d6c_3:", "lui $4, 0xa800",
        "lui $5, 0x20f2", "daddiu $4, $4, 0", "daddiu $5, $5, 26792", "dsll32 $4, $4, 0x0", "dadd $4, $4, $5", "lui $6, 0x2",
        "ld $4, 2120($4)", "ori $6, $6, 0xff00", "addiu $5, $0, -7", "dsll32 $5, $5, 0x1c", "daddu $4, $4, $6",
        "or $4, $4, $5", "jal fn_61c18", "sd $4, 8($29)", "beq $2, $0, .L61d6c_0", "ld $2, 8($29)", "beq $0, $0, .L61d6c_1",
        "lw $2, 4($2)", ".L61d6c_4:", "lui $4, 0xa800", "lui $5, 0x20f2", "daddiu $4, $4, 0", "daddiu $5, $5, 26792",
        "dsll32 $4, $4, 0x0", "dadd $4, $4, $5", "ld $4, 2120($4)", "lui $6, 0x3", "addiu $5, $0, -7", "dsll32 $5, $5, 0x1c",
        "daddu $4, $4, $6", "or $4, $4, $5", "jal fn_61c18", "sd $4, 0($29)", "beq $2, $0, .L61d6c_1", "or $2, $0, $0",
        "ld $2, 0($29)", "beq $0, $0, .L61d6c_1", "lw $2, 4($2)", ".set at", ".set reorder"
    )
}

/// `(p, a, flag, n)`: scans the 4-bit fields of the word at `p + 644` (`p + 652` when `a` is odd) for ones in a given state and
/// rewrites up to `n` of them; returns the count. SGI's code has a second routine at `0x52c00`, inside this function's range.
#[unsafe(export_name = "rb_fn_52b48")]
#[unsafe(link_section = ".text.fn_52b48")]
#[unsafe(naked)]
pub unsafe extern "C" fn claim_fields() {
    naked_asm!(
        ".set noreorder", ".set noat", "andi $1, $5, 0x1", "addiu $14, $0, 3", "beq $1, $0, .L52b48_0", "daddiu $12, $4, 644",
        "daddiu $12, $4, 652", ".L52b48_0:", "beq $7, $0, .L52b48_5", "lw $10, 0($12)", "or $4, $0, $0", "or $2, $0, $0",
        "sra $11, $5, 0x1", "addiu $15, $0, 4", "addiu $13, $0, 8", "movz $15, $0, $6", "addiu $24, $0, 15",
        "or $15, $11, $15", "beq $0, $0, .L52b48_7", "ori $15, $15, 0x8", ".L52b48_1:", "bne $11, $25, .L52b48_3",
        "sltu $1, $2, $7", "addiu $2, $2, 1", ".L52b48_2:", "sltu $1, $2, $7", ".L52b48_3:", "beq $1, $0, .L52b48_6",
        "addiu $4, $4, 4", "sllv $25, $14, $4", "sltiu $3, $4, 32", "sllv $5, $13, $4", "and $25, $10, $25",
        "beq $3, $0, .L52b48_6", "and $5, $10, $5", ".L52b48_4:", "bne $5, $0, .L52b48_1", "sllv $1, $24, $4",
        "addiu $2, $2, 1", "nor $1, $1, $0", "sllv $25, $15, $4", "and $10, $10, $1", "beq $0, $0, .L52b48_2",
        "or $10, $10, $25", ".L52b48_5:", "or $2, $0, $0", ".L52b48_6:", "jr $31", "sw $10, 0($12)", ".L52b48_7:",
        "sllv $25, $14, $4", "sllv $5, $13, $4", "and $5, $10, $5", "and $25, $10, $25", "beq $0, $0, .L52b48_4",
        "sll $0, $0, 0x0", "andi $1, $5, 0x1", "daddiu $11, $4, 644", "beq $1, $0, .L52b48_8", "or $2, $7, $0",
        "daddiu $11, $4, 652", ".L52b48_8:", "addiu $12, $0, 15", "sra $7, $5, 0x1", "addiu $8, $0, 4", "addiu $13, $0, 32",
        "movz $8, $0, $6", "or $4, $0, $0", "or $7, $7, $8", "lw $10, 0($11)", "beq $0, $0, .L52b48_10", "ori $7, $7, 0x8",
        ".L52b48_9:", "beq $13, $4, .L52b48_11", ".L52b48_10:", "sllv $5, $12, $4", "and $9, $5, $10", "addiu $4, $4, 4",
        "bne $7, $9, .L52b48_9", "nor $14, $5, $0", "addiu $2, $2, -1", "bne $2, $0, .L52b48_9", "and $10, $10, $14",
        ".L52b48_11:", "jr $31", "sw $10, 0($11)", ".set at", ".set reorder"
    )
}

/// `(a0)`: with `a0` null sets up the UART table at `0xa800_0000_20f2_5fc8` (the UART count word, two clears of 1048 bytes, the two
/// pointers from `0x9fcc73d8`, `fn_5dd24` and `fn_5e890` per UART); else re-runs it only when `a0`'s doubleword at +32 changed.
#[unsafe(export_name = "rb_fn_5dc04")]
#[unsafe(link_section = ".text.fn_5dc04")]
#[unsafe(naked)]
pub unsafe extern "C" fn uart_table_init() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $24, 0x20f2", "daddiu $29, $29, -32", "or $2, $0, $0", "daddiu $24, $24, 24520",
        "sd $17, 16($29)", "or $17, $0, $0", "sd $16, 0($29)", "lui $16, 0xa800", "sd $31, 8($29)", "beq $4, $0, .L5dc04_0",
        "daddiu $16, $16, 0", "lui $16, 0xa800", "lui $24, 0x20f2", "daddiu $16, $16, 0", "daddiu $24, $24, 24520",
        "dsll32 $16, $16, 0x0", "ld $7, 32($4)", "dadd $16, $16, $24", "lw $1, 2268($16)", "bne $1, $7, .L5dc04_7",
        "sll $0, $0, 0x0", "beq $0, $0, .L5dc04_6", "ld $31, 8($29)", ".L5dc04_0:", "dsll32 $16, $16, 0x0",
        "dadd $16, $16, $24", "lw $25, 2256($16)", "addiu $2, $0, 2", "sltiu $24, $25, 1", "movz $2, $25, $24",
        "sw $2, 2256($16)", ".L5dc04_1:", "blez $2, .L5dc04_3", "sd $18, 24($29)", "daddiu $18, $16, 16", ".L5dc04_2:",
        "or $4, $18, $0", "jal fn_87f08", "addiu $5, $0, 1048", "lw $2, 2256($16)", "addiu $17, $17, 1", "slt $24, $17, $2",
        "bne $24, $0, .L5dc04_2", "daddiu $18, $18, 1072", ".L5dc04_3:", "lui $25, 0x0", "lui $31, 0x9fcc",
        "daddiu $25, $25, 0", "daddiu $31, $31, 29656", "dsll32 $25, $25, 0x0", "ld $18, 24($29)", "dadd $25, $25, $31",
        "ld $31, 8($25)", "ld $25, 0($25)", "sd $31, 1072($16)", "or $17, $0, $0", "blez $2, .L5dc04_5", "sd $25, 0($16)",
        ".L5dc04_4:", "jal fn_5dd24", "or $4, $17, $0", "jal fn_5e890", "or $4, $17, $0", "lw $31, 2256($16)",
        "addiu $17, $17, 1", "slt $31, $17, $31", "bne $31, $0, .L5dc04_4", "sll $0, $0, 0x0", ".L5dc04_5:", "or $2, $0, $0",
        "ld $31, 8($29)", ".L5dc04_6:", "ld $16, 0($29)", "ld $17, 16($29)", "jr $31", "daddiu $29, $29, 32", ".L5dc04_7:",
        "lw $2, 2256($16)", "beq $0, $0, .L5dc04_1", "sw $7, 2268($16)", ".set at", ".set reorder"
    )
}

/// Boot stage: walks a one through the clock chip's register 14 (`0x80` to `1`); on a mismatch prints three strings with `fn_16414`
/// and runs `fn_1653c`. It returns through `$24` and `$30`, as the boot helpers do.
#[unsafe(export_name = "rb_fn_16190")]
#[unsafe(link_section = ".text.fn_16190")]
#[unsafe(naked)]
pub unsafe extern "C" fn rtc_register_test() {
    naked_asm!(
        ".set noreorder", ".set noat", "or $24, $31, $0", "or $11, $0, $0", "or $17, $30, $0", "lui $30, 0x0",
        "daddiu $30, $30, 0", "dsll $30, $30, 0x10", "daddiu $30, $30, -24639", "dsll $30, $30, 0x10",
        "daddiu $30, $30, 25280", "lui $9, 0xbf60", "addiu $16, $0, 10", "ori $9, $9, 0x28", "lui $1, 0xfff8", "lw $10, 0($9)",
        "addiu $21, $0, 128", "ori $1, $1, 0x7fff", "and $20, $10, $1", "lui $1, 0x4", "or $20, $20, $1", "lui $10, 0x9000",
        "sw $20, 0($9)", "dsll $10, $10, 0x10", "lw $0, 0($9)", "lw $0, 0($9)", "lui $9, 0x9000", "ori $10, $10, 0x1f6c",
        "dsll $9, $9, 0x10", "ori $9, $9, 0x1f6a", "dsll $10, $10, 0x10", "dsll $9, $9, 0x10", "sb $16, 0($9)",
        "addiu $16, $0, 32", "sb $16, 0($10)", ".L16190_0:", "addiu $18, $0, 14", "sb $18, 0($9)", "sb $21, 0($10)",
        "sb $18, 0($9)", "lbu $18, 0($10)", "beq $18, $21, .L16190_1", "sll $0, $0, 0x0", "beq $0, $0, .L16190_2",
        "ori $11, $11, 0x1", ".L16190_1:", "srl $21, $21, 0x1", "bne $21, $0, .L16190_0", "sll $0, $0, 0x0", ".L16190_2:",
        "lui $9, 0xbf60", "ori $9, $9, 0x28", "beq $11, $0, .L16190_3", "sw $20, 0($9)", "lui $4, 0x0", "daddiu $4, $4, 0",
        "dsll $4, $4, 0x10", "daddiu $4, $4, -24638", "dsll $4, $4, 0x10", "jal fn_16414", "daddiu $4, $4, 15279",
        "lui $4, 0x0", "daddiu $4, $4, 0", "dsll $4, $4, 0x10", "daddiu $4, $4, -24638", "dsll $4, $4, 0x10", "jal fn_16414",
        "daddiu $4, $4, 15337", "lui $4, 0x0", "daddiu $4, $4, 0", "dsll $4, $4, 0x10", "daddiu $4, $4, -24638",
        "dsll $4, $4, 0x10", "jal fn_16414", "daddiu $4, $4, 15240", "jal fn_1653c", "sll $0, $0, 0x0", ".L16190_3:",
        "or $30, $17, $0", "or $31, $24, $0", "jr $31", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// The main PROM's copy of `fn_16190`, with `fn_36094` and `fn_361bc`.
#[unsafe(export_name = "rb_fn_35550")]
#[unsafe(link_section = ".text.fn_35550")]
#[unsafe(naked)]
pub unsafe extern "C" fn rtc_register_test_main() {
    naked_asm!(
        ".set noreorder", ".set noat", "or $24, $31, $0", "or $11, $0, $0", "or $17, $30, $0", "lui $30, 0x0",
        "daddiu $30, $30, 0", "dsll $30, $30, 0x10", "daddiu $30, $30, -24637", "dsll $30, $30, 0x10",
        "daddiu $30, $30, 22144", "lui $9, 0xbf60", "addiu $16, $0, 10", "ori $9, $9, 0x28", "lui $1, 0xfff8", "lw $10, 0($9)",
        "addiu $21, $0, 128", "ori $1, $1, 0x7fff", "and $20, $10, $1", "lui $1, 0x4", "or $20, $20, $1", "lui $10, 0x9000",
        "sw $20, 0($9)", "dsll $10, $10, 0x10", "lw $0, 0($9)", "lw $0, 0($9)", "lui $9, 0x9000", "ori $10, $10, 0x1f6c",
        "dsll $9, $9, 0x10", "ori $9, $9, 0x1f6a", "dsll $10, $10, 0x10", "dsll $9, $9, 0x10", "sb $16, 0($9)",
        "addiu $16, $0, 32", "sb $16, 0($10)", ".L35550_0:", "addiu $18, $0, 14", "sb $18, 0($9)", "sb $21, 0($10)",
        "sb $18, 0($9)", "lbu $18, 0($10)", "beq $18, $21, .L35550_1", "sll $0, $0, 0x0", "beq $0, $0, .L35550_2",
        "ori $11, $11, 0x1", ".L35550_1:", "srl $21, $21, 0x1", "bne $21, $0, .L35550_0", "sll $0, $0, 0x0", ".L35550_2:",
        "lui $9, 0xbf60", "ori $9, $9, 0x28", "beq $11, $0, .L35550_3", "sw $20, 0($9)", "lui $4, 0x0", "daddiu $4, $4, 0",
        "dsll $4, $4, 0x10", "daddiu $4, $4, -24629", "dsll $4, $4, 0x10", "jal fn_36094", "daddiu $4, $4, 15119",
        "lui $4, 0x0", "daddiu $4, $4, 0", "dsll $4, $4, 0x10", "daddiu $4, $4, -24629", "dsll $4, $4, 0x10", "jal fn_36094",
        "daddiu $4, $4, 15177", "lui $4, 0x0", "daddiu $4, $4, 0", "dsll $4, $4, 0x10", "daddiu $4, $4, -24629",
        "dsll $4, $4, 0x10", "jal fn_36094", "daddiu $4, $4, 15080", "jal fn_361bc", "sll $0, $0, 0x0", ".L35550_3:",
        "or $30, $17, $0", "or $31, $24, $0", "jr $31", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// Copies the `0x568` bytes from `0x9fc60e14` with `fn_879a0` to a 128-byte aligned spot near `0xa800_0000_20f2_68a8 + 183` (after
/// `fn_4b140` when `fn_6167c` says the range is cached); keeps the copy's address at +2112 and a derived entry at +2104.
#[unsafe(export_name = "rb_fn_616f4")]
#[unsafe(link_section = ".text.fn_616f4")]
#[unsafe(naked)]
pub unsafe extern "C" fn install_flash_routine() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -48", "sd $19, 16($29)", "sd $16, 24($29)", "sd $18, 32($29)",
        "sd $31, 8($29)", "jal fn_6167c", "sd $17, 40($29)", "lui $19, 0x9fc6", "daddiu $19, $19, 4988", "lui $17, 0x9fc6",
        "lui $18, 0x0", "daddiu $17, $17, 3604", "daddiu $18, $18, 0", "lui $16, 0x0", "dsll32 $18, $18, 0x0",
        "daddiu $16, $16, 0", "dadd $18, $18, $19", "dsll32 $16, $16, 0x0", "dadd $16, $16, $17", "lui $17, 0xa800",
        "lui $19, 0x20f2", "daddiu $17, $17, 0", "daddiu $19, $19, 26792", "dsll32 $17, $17, 0x0", "dsubu $18, $18, $16",
        "dadd $17, $17, $19", "addiu $19, $0, -128", "daddiu $24, $17, 183", "sd $24, 0($29)", "beq $2, $0, .L616f4_0",
        "and $19, $19, $24", "or $4, $19, $0", "jal fn_4b140", "sll $5, $18, 0x0", ".L616f4_0:", "dsubu $25, $17, $19",
        "addiu $24, $0, -128", "daddiu $25, $25, 2104", "and $24, $24, $25", "sltu $24, $24, $18", "beq $24, $0, .L616f4_1",
        "lui $4, 0x0", "lui $5, 0x9fca", "daddiu $4, $4, 0", "daddiu $5, $5, -17760", "dsll32 $4, $4, 0x0", "dadd $4, $4, $5",
        "or $5, $18, $0", "jal fn_8bab0", "daddiu $4, $4, 8", "beq $0, $0, .L616f4_2", "ld $19, 16($29)", ".L616f4_1:",
        "addiu $25, $0, -1", "or $4, $16, $0", "ld $19, 0($29)", "dsrl $25, $25, 0x1f", "addiu $24, $0, -7",
        "dsll $25, $25, 0x7", "dsll32 $24, $24, 0x1c", "and $19, $19, $25", "or $6, $18, $0", "or $19, $19, $24",
        "jal fn_879a0", "or $5, $19, $0", "lui $31, 0x0", "lui $1, 0x9fc6", "daddiu $31, $31, 0", "daddiu $1, $1, 4764",
        "dsll32 $31, $31, 0x0", "dadd $31, $31, $1", "sd $19, 2112($17)", "dsubu $31, $31, $16", "daddu $31, $19, $31",
        "sd $31, 2104($17)", "ld $19, 16($29)", ".L616f4_2:", "ld $31, 8($29)", "ld $16, 24($29)", "ld $18, 32($29)",
        "ld $17, 40($29)", "jr $31", "daddiu $29, $29, 48", ".set at", ".set reorder"
    )
}

/// `(us)`: `fn_6c740(us * 1000, scale)`, the scale a counter ratio `fn_6c53c` computes once (kept at `0xa800_0000_20f2_c098` or, for
/// small `fn_88230` values, 999/1000 of it at `...c0a0`).
#[unsafe(export_name = "rb_fn_6c574")]
#[unsafe(link_section = ".text.fn_6c574")]
#[unsafe(naked)]
pub unsafe extern "C" fn microseconds_to_ticks() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "sd $30, 8($29)", "sd $31, 0($29)", "jal fn_88230",
        "or $30, $4, $0", "addiu $1, $0, -7", "dsll32 $1, $1, 0x1c", "sltu $1, $2, $1", "beq $1, $0, .L6c574_3",
        "sd $16, 16($29)", ".L6c574_0:", "lui $16, 0xa800", "lui $24, 0x20f3", "daddiu $16, $16, 0", "daddiu $24, $24, -16240",
        "dsll32 $16, $16, 0x0", "dadd $16, $16, $24", "ld $5, 8($16)", "beq $5, $0, .L6c574_5", "sll $0, $0, 0x0",
        ".L6c574_1:", "dsll32 $6, $30, 0x0", ".L6c574_2:", "dsrl $4, $6, 0x1b", "dsrl32 $6, $6, 0x0", "dsubu $4, $4, $6",
        "dsll $4, $4, 0x2", "ld $16, 16($29)", "daddu $4, $4, $6", "jal fn_6c740", "dsll $4, $4, 0x3", "ld $31, 0($29)",
        "ld $30, 8($29)", "jr $31", "daddiu $29, $29, 32", ".L6c574_3:", "jal fn_88230", "sll $0, $0, 0x0", "dli $8, 0xff90",
        "addiu $7, $0, -1", "dsll $8, $8, 0x10", "dsll32 $7, $7, 0x0", "ori $8, $8, 0x1", "or $7, $7, $8",
        "dsll32 $7, $7, 0x8", "lui $24, 0x20f3", "sltu $7, $2, $7", "lui $16, 0xa800", "daddiu $24, $24, -16240",
        "beq $7, $0, .L6c574_0", "daddiu $16, $16, 0", "dsll32 $16, $16, 0x0", "dadd $16, $16, $24", "ld $5, 16($16)",
        "beq $5, $0, .L6c574_6", "sll $0, $0, 0x0", ".L6c574_4:", "beq $0, $0, .L6c574_2", "dsll32 $6, $30, 0x0", ".L6c574_5:",
        "jal fn_6c53c", "sll $0, $0, 0x0", "or $5, $2, $0", "beq $0, $0, .L6c574_1", "sd $2, 8($16)", ".L6c574_6:",
        "jal fn_6c53c", "sll $0, $0, 0x0", "dsll $24, $2, 0x5", "dsubu $24, $24, $2", "dsll $24, $24, 0x2",
        "daddu $24, $24, $2", "dsll $24, $24, 0x3", "dsubu $24, $24, $2", "addiu $25, $0, 1000", "ddivu $0, $24, $25",
        "mflo $5", "beq $0, $0, .L6c574_4", "sd $5, 16($16)", "sll $0, $0, 0x0", "sll $0, $0, 0x0", "sll $0, $0, 0x0",
        "sll $0, $0, 0x0", "sll $0, $0, 0x0", "sll $0, $0, 0x0", "sll $0, $0, 0x0", "sll $0, $0, 0x0", "sll $0, $0, 0x0",
        "sll $0, $0, 0x0", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// `(bus, family, serial, crc)`: after `fn_6c7dc`'s reset, sends `0x55`, `*family`, `serial[5..0]` and `*crc` with `fn_6c874`; the
/// first negative result is returned, else 0; 4 if `fn_6c7dc` is positive.
#[unsafe(export_name = "rb_fn_6ccd8")]
#[unsafe(link_section = ".text.fn_6ccd8")]
#[unsafe(naked)]
pub unsafe extern "C" fn onewire_send_rom() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -48", "sd $5, 8($29)", "sd $31, 32($29)", "sd $16, 16($29)",
        "or $16, $4, $0", "sd $17, 24($29)", "or $17, $6, $0", "jal fn_6c7dc", "sd $7, 0($29)", "bltz $2, .L6ccd8_0",
        "sll $0, $0, 0x0", "beq $2, $0, .L6ccd8_2", "or $4, $16, $0", "lui $4, 0x0", "daddiu $4, $4, 0", "lui $5, 0x9fca",
        "dsll32 $4, $4, 0x0", "daddiu $5, $5, -10776", "dadd $4, $4, $5", "jal fn_8bab0", "daddiu $4, $4, 8",
        "addiu $2, $0, 4", ".L6ccd8_0:", "ld $31, 32($29)", ".L6ccd8_1:", "ld $16, 16($29)", "ld $17, 24($29)", "jr $31",
        "daddiu $29, $29, 48", ".L6ccd8_2:", "jal fn_6c874", "addiu $5, $0, 85", "bltz $2, .L6ccd8_3", "ld $5, 8($29)",
        "or $4, $16, $0", "jal fn_6c874", "lbu $5, 0($5)", "bltz $2, .L6ccd8_4", "or $4, $16, $0", "jal fn_6c874",
        "lbu $5, 5($17)", "bltz $2, .L6ccd8_5", "or $4, $16, $0", "jal fn_6c874", "lbu $5, 4($17)", "bltz $2, .L6ccd8_6",
        "or $4, $16, $0", "jal fn_6c874", "lbu $5, 3($17)", "bltz $2, .L6ccd8_7", "or $4, $16, $0", "jal fn_6c874",
        "lbu $5, 2($17)", "bltz $2, .L6ccd8_8", "or $4, $16, $0", "jal fn_6c874", "lbu $5, 1($17)", "bltz $2, .L6ccd8_9",
        "or $4, $16, $0", "jal fn_6c874", "lbu $5, 0($17)", "bltz $2, .L6ccd8_10", "ld $5, 0($29)", "or $4, $16, $0",
        "jal fn_6c874", "lbu $5, 0($5)", "bltz $2, .L6ccd8_11", "sll $0, $0, 0x0", "beq $0, $0, .L6ccd8_0", "or $2, $0, $0",
        ".L6ccd8_3:", "beq $0, $0, .L6ccd8_1", "ld $31, 32($29)", ".L6ccd8_4:", "beq $0, $0, .L6ccd8_1", "ld $31, 32($29)",
        ".L6ccd8_5:", "beq $0, $0, .L6ccd8_1", "ld $31, 32($29)", ".L6ccd8_6:", "beq $0, $0, .L6ccd8_1", "ld $31, 32($29)",
        ".L6ccd8_7:", "beq $0, $0, .L6ccd8_1", "ld $31, 32($29)", ".L6ccd8_8:", "beq $0, $0, .L6ccd8_1", "ld $31, 32($29)",
        ".L6ccd8_9:", "beq $0, $0, .L6ccd8_1", "ld $31, 32($29)", ".L6ccd8_10:", "beq $0, $0, .L6ccd8_1", "ld $31, 32($29)",
        ".L6ccd8_11:", "beq $0, $0, .L6ccd8_1", "ld $31, 32($29)", ".set at", ".set reorder"
    )
}

/// Pops the saved exception vectors (4 x 128 bytes at `0x80000000/80/100/180`) and the two words at physical `0x1028` and `0x1030`
/// from the save area at `0xa800_0000_20f2_c0b8`, flushing each with `fn_4afc0`.
#[unsafe(export_name = "rb_fn_6e31c")]
#[unsafe(link_section = ".text.fn_6e31c")]
#[unsafe(naked)]
pub unsafe extern "C" fn pop_vectors() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $16, 0($29)", "lui $16, 0xa800", "lui $24, 0x20f3",
        "daddiu $16, $16, 0", "daddiu $24, $24, -16200", "dsll32 $16, $16, 0x0", "dadd $16, $16, $24", "lw $9, 2120($16)",
        "addiu $6, $0, 32", "beq $9, $0, .L6e31c_4", "sd $31, 8($29)", "addiu $11, $9, -1", "lui $4, 0x8000",
        "dsll $10, $11, 0x7", "or $7, $0, $0", "daddu $8, $10, $16", "lui $9, 0x8000", "sw $11, 2120($16)", "daddiu $8, $8, 8",
        ".L6e31c_0:", "addiu $6, $6, -1", "daddu $12, $7, $8", "lw $12, 0($12)", "daddu $13, $7, $4", "addiu $7, $7, 4",
        "bgtz $6, .L6e31c_0", "sw $12, 0($13)", "ori $9, $9, 0x180", "addiu $7, $0, 32", "daddu $8, $10, $16", "or $6, $0, $0",
        "daddiu $8, $8, 520", ".L6e31c_1:", "addiu $7, $7, -1", "daddu $11, $6, $8", "lw $11, 0($11)", "daddu $12, $6, $9",
        "addiu $6, $6, 4", "bgtz $7, .L6e31c_1", "sw $11, 0($12)", "addiu $6, $0, 32", "or $7, $0, $0", "daddu $9, $10, $16",
        "lui $8, 0x8000", "ori $8, $8, 0x80", "daddiu $9, $9, 1032", ".L6e31c_2:", "addiu $6, $6, -1", "daddu $11, $7, $9",
        "lw $11, 0($11)", "daddu $12, $7, $8", "addiu $7, $7, 4", "bgtz $6, .L6e31c_2", "sw $11, 0($12)", "addiu $7, $0, 32",
        "or $6, $0, $0", "daddu $9, $10, $16", "lui $8, 0x8000", "ori $8, $8, 0x100", "daddiu $9, $9, 1544", ".L6e31c_3:",
        "addiu $7, $7, -1", "daddu $10, $6, $9", "lw $10, 0($10)", "daddu $11, $6, $8", "addiu $6, $6, 4",
        "bgtz $7, .L6e31c_3", "sw $10, 0($11)", "jal fn_4afc0", "addiu $5, $0, 512", "lw $13, 2120($16)", "dsll $13, $13, 0x3",
        "daddu $13, $13, $16", "addiu $14, $0, -11", "ld $11, 2088($13)", "addiu $12, $0, -11", "dsll32 $14, $14, 0x1b",
        "ld $13, 2056($13)", "addiu $5, $0, 16", "dsll32 $12, $12, 0x1b", "sd $13, 4136($14)", "ori $4, $14, 0x1028",
        "jal fn_4afc0", "sd $11, 4144($12)", ".L6e31c_4:", "ld $31, 8($29)", "ld $16, 0($29)", "jr $31", "daddiu $29, $29, 16",
        ".set at", ".set reorder"
    )
}

/// Takes the processor number `c` from `fn_5818c`; for 0 or 1 runs `fn_51cbc` on its table entry (`fn_52724`, `fn_8e4b8` first
/// if a pending pointer is set) and calls `fn_5f780`, `fn_5ee7c`, `fn_80528` when that fails; other values print an error.
#[unsafe(export_name = "rb_fn_5f620")]
#[unsafe(link_section = ".text.fn_5f620")]
#[unsafe(naked)]
pub unsafe extern "C" fn processor_check() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -64", "sd $31, 16($29)", "jal fn_5818c", "sd $18, 24($29)",
        "sd $19, 32($29)", "slti $1, $2, 2", "sd $16, 40($29)", "or $18, $2, $0", "beq $1, $0, .L5f620_6", "sd $17, 48($29)",
        "bltz $2, .L5f620_7", "lui $16, 0x0", "lui $17, 0xa800", ".L5f620_0:", "lui $19, 0x20f2", "daddiu $17, $17, 0",
        "daddiu $19, $19, 21768", "dsll32 $17, $17, 0x0", "dadd $17, $17, $19", "dsll $19, $18, 0x9", "daddu $17, $17, $19",
        "lui $16, 0x0", "ld $19, 144($17)", "lui $24, 0x9fca", "daddiu $16, $16, 0", "daddiu $24, $24, -22776",
        "dsll32 $16, $16, 0x0", "beq $19, $0, .L5f620_5", "dadd $16, $16, $24", ".L5f620_1:", "ld $24, 152($17)",
        "bne $24, $0, .L5f620_4", "sll $0, $0, 0x0", "ld $5, 248($19)", ".L5f620_2:", "jal fn_51cbc", "ld $4, 8($17)",
        "beq $2, $0, .L5f620_8", "sll $0, $0, 0x0", "ld $18, 24($29)", ".L5f620_3:", "ld $31, 16($29)", "ld $19, 32($29)",
        "ld $16, 40($29)", "ld $17, 48($29)", "jr $31", "daddiu $29, $29, 64", ".L5f620_4:", "jal fn_52724", "sll $0, $0, 0x0",
        "ld $4, 152($17)", "sd $0, 152($17)", "addiu $5, $0, 1", "jal fn_8e4b8", "sd $0, 72($17)", "beq $0, $0, .L5f620_2",
        "ld $5, 248($19)", ".L5f620_5:", "lui $19, 0xa800", "lui $24, 0x20f2", "daddiu $19, $19, 0", "daddiu $24, $24, 22792",
        "dsll32 $19, $19, 0x0", "dadd $19, $19, $24", "beq $0, $0, .L5f620_1", "sd $19, 144($17)", ".L5f620_6:",
        "lui $16, 0x0", ".L5f620_7:", "daddiu $16, $16, 0", "lui $24, 0x9fca", "dsll32 $16, $16, 0x0",
        "daddiu $24, $24, -22776", "dadd $16, $16, $24", "jal fn_7f710", "daddiu $4, $16, 472", "addiu $6, $0, 10",
        "or $5, $18, $0", "jal fn_8cdd0", "daddiu $4, $29, 0", "jal fn_7f710", "daddiu $4, $29, 0", "jal fn_7f710",
        "daddiu $4, $16, 496", "jal fn_80528", "daddiu $4, $16, 504", "beq $0, $0, .L5f620_0", "lui $17, 0xa800", ".L5f620_8:",
        "jal fn_5f780", "or $4, $18, $0", "jal fn_5ee7c", "sll $0, $0, 0x0", "jal fn_80528", "daddiu $4, $16, 544",
        "beq $0, $0, .L5f620_3", "ld $18, 24($29)", ".set at", ".set reorder"
    )
}

/// `(bus, serial, family, crc)`: gathers 64 bits from the bytes at `bus + 32`, checks the CRC-8 over them (3 on failure) and
/// returns the serial bytes, family and CRC byte through the non-null pointers.
#[unsafe(export_name = "rb_fn_6cb68")]
#[unsafe(link_section = ".text.fn_6cb68")]
#[unsafe(naked)]
pub unsafe extern "C" fn onewire_read_rom() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -48", "sd $4, 8($29)", "sd $5, 16($29)", "sd $17, 32($29)",
        "or $17, $6, $0", "sd $16, 24($29)", "sd $31, 40($29)", "jal fn_6c95c", "or $16, $7, $0", "beq $2, $0, .L6cb68_2",
        "addiu $10, $0, 64", ".L6cb68_0:", "ld $31, 40($29)", ".L6cb68_1:", "ld $16, 24($29)", "ld $17, 32($29)", "jr $31",
        "daddiu $29, $29, 48", ".L6cb68_2:", "daddiu $11, $29, 0", "daddiu $9, $29, 0", "daddiu $12, $29, 8", "ld $2, 8($29)",
        ".L6cb68_3:", "daddiu $9, $9, 1", "bne $9, $12, .L6cb68_3", "sb $0, -1($9)", "or $9, $0, $0", ".L6cb68_4:",
        "addiu $3, $9, 7", "slt $4, $9, $0", "movz $3, $9, $4", "sra $3, $3, 0x3", "lbu $4, 32($2)", "daddu $3, $11, $3",
        "lbu $1, 0($3)", "addiu $9, $9, 1", "sll $4, $4, 0x7", "daddiu $2, $2, 1", "srl $1, $1, 0x1", "or $1, $1, $4",
        "bne $9, $10, .L6cb68_4", "sb $1, 0($3)", "addiu $11, $0, -4", "or $10, $0, $0", "lui $2, 0x0", "lui $3, 0x9fcd",
        "daddiu $2, $2, 0", "daddiu $3, $3, 21288", "dsll32 $2, $2, 0x0", "daddiu $9, $29, 0", "dadd $2, $2, $3", ".L6cb68_5:",
        "lbu $13, 0($9)", "xor $13, $13, $10", "daddu $13, $2, $13", "and $10, $11, $13", "andi $13, $13, 0x3",
        "lw $10, 0($10)", "dsll $13, $13, 0x3", "sll $13, $13, 0x0", "daddiu $9, $9, 1", "sllv $10, $10, $13",
        "srl $10, $10, 0x18", "bne $9, $12, .L6cb68_5", "andi $10, $10, 0xff", "beq $10, $0, .L6cb68_6", "addiu $2, $0, 3",
        "beq $0, $0, .L6cb68_1", "ld $31, 40($29)", ".L6cb68_6:", "ld $14, 16($29)", "lb $5, 0($29)", "lb $4, 7($29)",
        "beq $14, $0, .L6cb68_10", "lb $15, 6($29)", "lb $3, 1($29)", "sb $15, 0($14)", "sb $3, 5($14)", "lb $25, 5($29)",
        "lb $31, 4($29)", "lb $1, 3($29)", "lb $2, 2($29)", "sb $2, 4($14)", "sb $1, 3($14)", "sb $31, 2($14)",
        "bne $17, $0, .L6cb68_11", "sb $25, 1($14)", ".L6cb68_7:", "beq $16, $0, .L6cb68_9", "sll $0, $0, 0x0", ".L6cb68_8:",
        "sb $4, 0($16)", ".L6cb68_9:", "beq $0, $0, .L6cb68_0", "or $2, $0, $0", ".L6cb68_10:", "beq $17, $0, .L6cb68_7",
        "sll $0, $0, 0x0", ".L6cb68_11:", "bne $16, $0, .L6cb68_8", "sb $5, 0($17)", "beq $0, $0, .L6cb68_9",
        "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// `(mask, us)`: for processors 0 and 1 (not the one `fn_177cc` names) in `mask` that HEART shows, raises a bit in `0xaff10020` and
/// polls `0xaff10030` for it until its clock counter passes `us * 12500`; returns 1 unless one never cleared.
#[unsafe(export_name = "rb_fn_156a4")]
#[unsafe(link_section = ".text.fn_156a4")]
#[unsafe(naked)]
pub unsafe extern "C" fn poll_peers() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -96", "sd $31, 64($29)", "sd $4, 48($29)", "sd $5, 8($29)",
        "sd $18, 56($29)", "sd $20, 72($29)", "addiu $24, $0, 12500", "sd $23, 40($29)", "mult $5, $24", "sd $16, 32($29)",
        "or $16, $0, $0", "lui $23, 0xaff2", "sd $21, 16($29)", "addiu $21, $0, 1", "or $20, $0, $0", "sd $19, 80($29)",
        "addiu $19, $0, 46", "addiu $18, $0, 60", "sd $17, 24($29)", "addiu $17, $0, 4", "sd $22, 88($29)", "lui $22, 0xaff1",
        "ori $22, $22, 0x30", "mflo $1", "sll $0, $0, 0x0", "sd $1, 0($29)", ".L156a4_0:", "jal fn_177cc", "sll $0, $0, 0x0",
        "ld $31, 48($29)", "beq $2, $16, .L156a4_1", "dsllv $3, $21, $17", "sllv $1, $21, $16", "and $31, $31, $1",
        "lui $2, 0xaff0", "beq $31, $0, .L156a4_1", "ori $2, $2, 0x80", "ld $2, 0($2)", "and $2, $2, $3",
        "beq $2, $0, .L156a4_1", "lui $3, 0xaff0", "ld $3, 0($3)", "dsllv $4, $21, $18", "and $3, $3, $4",
        "beq $3, $0, .L156a4_2", ".L156a4_1:", "addiu $4, $0, 2", "addiu $16, $16, 1", "addiu $17, $17, 1",
        "addiu $18, $18, 1", "bne $16, $4, .L156a4_0", "addiu $19, $19, 1", "ld $16, 32($29)", "ld $17, 24($29)",
        "ld $18, 56($29)", "ld $19, 80($29)", "sltiu $2, $20, 1", "ld $20, 72($29)", "ld $31, 64($29)", "ld $21, 16($29)",
        "ld $22, 88($29)", "ld $23, 40($29)", "jr $31", "daddiu $29, $29, 96", ".L156a4_2:", "ld $5, 8($29)",
        "lui $10, 0xaff1", "ld $7, 0($29)", "beq $5, $0, .L156a4_6", "ori $10, $10, 0x20", "ld $8, 0($23)", "daddu $7, $7, $8",
        ".L156a4_3:", "dsllv $8, $21, $19", "sd $8, 0($10)", "ld $9, 0($22)", "and $9, $8, $9", "beq $9, $0, .L156a4_5",
        "sll $0, $0, 0x0", "ld $11, 0($23)", "sltu $11, $11, $7", "beq $11, $0, .L156a4_5", "sll $0, $0, 0x0", ".L156a4_4:",
        "ld $12, 0($22)", "and $12, $8, $12", "beq $12, $0, .L156a4_5", "sll $0, $0, 0x0", "ld $13, 0($23)",
        "sltu $13, $13, $7", "bne $13, $0, .L156a4_4", "sll $0, $0, 0x0", ".L156a4_5:", "ld $14, 0($22)", "and $14, $8, $14",
        "beq $0, $0, .L156a4_1", "movn $20, $21, $14", ".L156a4_6:", "addiu $7, $0, -1", "beq $0, $0, .L156a4_3",
        "dsrl $7, $7, 0xc", ".set at", ".set reorder"
    )
}

/// The main PROM's copy of `fn_156a4`, with `fn_5818c` naming the current processor.
#[unsafe(export_name = "rb_fn_339b0")]
#[unsafe(link_section = ".text.fn_339b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn poll_peers_main() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -96", "sd $31, 64($29)", "sd $4, 48($29)", "sd $5, 8($29)",
        "sd $18, 56($29)", "sd $16, 32($29)", "addiu $24, $0, 12500", "sd $21, 16($29)", "mult $5, $24", "sd $23, 40($29)",
        "lui $23, 0xaff2", "addiu $21, $0, 1", "sd $20, 72($29)", "or $20, $0, $0", "or $16, $0, $0", "sd $19, 80($29)",
        "addiu $19, $0, 46", "addiu $18, $0, 60", "sd $17, 24($29)", "addiu $17, $0, 4", "sd $22, 88($29)", "lui $22, 0xaff1",
        "ori $22, $22, 0x30", "mflo $1", "sll $0, $0, 0x0", "sd $1, 0($29)", ".L339b0_0:", "jal fn_5818c", "sll $0, $0, 0x0",
        "ld $31, 48($29)", "beq $2, $16, .L339b0_1", "dsllv $3, $21, $17", "sllv $1, $21, $16", "and $31, $31, $1",
        "lui $2, 0xaff0", "beq $31, $0, .L339b0_1", "ori $2, $2, 0x80", "ld $2, 0($2)", "and $2, $2, $3",
        "beq $2, $0, .L339b0_1", "lui $3, 0xaff0", "ld $3, 0($3)", "dsllv $4, $21, $18", "and $3, $3, $4",
        "beq $3, $0, .L339b0_2", "ld $5, 8($29)", ".L339b0_1:", "addiu $4, $0, 2", "addiu $16, $16, 1", "addiu $17, $17, 1",
        "addiu $18, $18, 1", "bne $16, $4, .L339b0_0", "addiu $19, $19, 1", "ld $16, 32($29)", "ld $17, 24($29)",
        "ld $18, 56($29)", "ld $19, 80($29)", "sltiu $2, $20, 1", "ld $20, 72($29)", "ld $31, 64($29)", "ld $21, 16($29)",
        "ld $22, 88($29)", "ld $23, 40($29)", "jr $31", "daddiu $29, $29, 96", ".L339b0_2:", "lui $10, 0xaff1",
        "ld $7, 0($29)", "beq $5, $0, .L339b0_6", "ori $10, $10, 0x20", "ld $8, 0($23)", "daddu $7, $7, $8", ".L339b0_3:",
        "dsllv $8, $21, $19", "sd $8, 0($10)", "ld $9, 0($22)", "and $9, $8, $9", "beq $9, $0, .L339b0_5", "sll $0, $0, 0x0",
        "ld $11, 0($23)", "sltu $11, $11, $7", "beq $11, $0, .L339b0_5", "sll $0, $0, 0x0", ".L339b0_4:", "ld $12, 0($22)",
        "and $12, $8, $12", "beq $12, $0, .L339b0_5", "sll $0, $0, 0x0", "ld $13, 0($23)", "sltu $13, $13, $7",
        "bne $13, $0, .L339b0_4", "sll $0, $0, 0x0", ".L339b0_5:", "ld $14, 0($22)", "and $14, $8, $14",
        "beq $0, $0, .L339b0_1", "movn $20, $21, $14", ".L339b0_6:", "addiu $7, $0, -1", "beq $0, $0, .L339b0_3",
        "dsrl $7, $7, 0xc", ".set at", ".set reorder"
    )
}

/// Pushes the exception vectors (4 x 128 bytes at `0x80000000/80/100/180`) and the two words at physical `0x1028` and `0x1030` onto the
/// save area at `0xa800_0000_20f2_c0b8`, flushing each with `fn_4afc0`; `fn_8bab0` first if four are already saved.
#[unsafe(export_name = "rb_fn_6e19c")]
#[unsafe(link_section = ".text.fn_6e19c")]
#[unsafe(naked)]
pub unsafe extern "C" fn push_vectors() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $16, 0($29)", "lui $16, 0xa800", "lui $24, 0x20f3",
        "daddiu $16, $16, 0", "daddiu $24, $24, -16200", "dsll32 $16, $16, 0x0", "dadd $16, $16, $24", "lw $9, 2120($16)",
        "slti $1, $9, 4", "beq $1, $0, .L6e19c_5", "sd $31, 8($29)", ".L6e19c_0:", "addiu $6, $0, 32", "dsll $10, $9, 0x7",
        "or $7, $0, $0", "daddu $8, $10, $16", "lui $4, 0x8000", "daddiu $8, $8, 8", ".L6e19c_1:", "addiu $6, $6, -1",
        "daddu $9, $7, $4", "lw $9, 0($9)", "daddu $11, $7, $8", "addiu $7, $7, 4", "bgtz $6, .L6e19c_1", "sw $9, 0($11)",
        "addiu $6, $0, 32", "or $7, $0, $0", "lui $8, 0x8000", "daddu $9, $10, $16", "daddiu $9, $9, 520", "ori $8, $8, 0x180",
        ".L6e19c_2:", "addiu $6, $6, -1", "daddu $11, $7, $8", "lw $11, 0($11)", "daddu $12, $7, $9", "addiu $7, $7, 4",
        "bgtz $6, .L6e19c_2", "sw $11, 0($12)", "addiu $6, $0, 32", "or $7, $0, $0", "lui $9, 0x8000", "daddu $8, $10, $16",
        "daddiu $8, $8, 1032", "ori $9, $9, 0x80", ".L6e19c_3:", "addiu $6, $6, -1", "daddu $11, $7, $9", "lw $11, 0($11)",
        "daddu $12, $7, $8", "addiu $7, $7, 4", "bgtz $6, .L6e19c_3", "sw $11, 0($12)", "addiu $7, $0, 32", "or $6, $0, $0",
        "lui $9, 0x8000", "daddu $8, $10, $16", "daddiu $8, $8, 1544", "ori $9, $9, 0x100", ".L6e19c_4:", "addiu $7, $7, -1",
        "daddu $10, $6, $9", "lw $10, 0($10)", "daddu $11, $6, $8", "addiu $6, $6, 4", "bgtz $7, .L6e19c_4", "sw $10, 0($11)",
        "jal fn_4afc0", "addiu $5, $0, 512", "addiu $13, $0, -11", "addiu $4, $0, -11", "dsll32 $13, $13, 0x1b",
        "lw $12, 2120($16)", "dsll32 $4, $4, 0x1b", "ld $11, 4136($4)", "dsll $12, $12, 0x3", "ld $13, 4144($13)",
        "daddu $12, $12, $16", "addiu $5, $0, 16", "sd $13, 2088($12)", "ori $4, $4, 0x1028", "jal fn_4afc0",
        "sd $11, 2056($12)", "lw $14, 2120($16)", "ld $31, 8($29)", "addiu $14, $14, 1", "sw $14, 2120($16)", "ld $16, 0($29)",
        "jr $31", "daddiu $29, $29, 16", ".L6e19c_5:", "lui $4, 0x0", "lui $5, 0x9fca", "daddiu $4, $4, 0",
        "daddiu $5, $5, -9712", "dsll32 $4, $4, 0x0", "jal fn_8bab0", "dadd $4, $4, $5", "beq $0, $0, .L6e19c_0",
        "lw $9, 2120($16)", ".set at", ".set reorder"
    )
}

/// `(p)`: writes `0x1111`, `0x2222` and `0x4444` at `p + 0x80000`, `0xa0000` and `0x90000`; the one that reads back sets bits 18:17
/// of word 9 and `fn_71414` probes the window at `p + 0x80000`; the word at +268 is put back.
#[unsafe(export_name = "rb_fn_52cdc")]
#[unsafe(link_section = ".text.fn_52cdc")]
#[unsafe(naked)]
pub unsafe extern "C" fn size_window() {
    naked_asm!(
        ".set noreorder", ".set noat", "addiu $1, $0, 4369", "lw $7, 36($4)", "lui $8, 0x1e", "daddiu $29, $29, -48",
        "nor $8, $8, $0", "sd $18, 24($29)", "and $7, $7, $8", "lui $8, 0x6", "lui $11, 0x8", "or $13, $7, $8",
        "sw $13, 36($4)", "lui $9, 0xa", "daddu $18, $11, $4", "lw $12, 36($4)", "lui $10, 0x9", "daddu $9, $4, $9",
        "sd $1, 0($18)", "daddu $10, $4, $10", "addiu $12, $0, 8738", "sd $12, 0($9)", "addiu $13, $0, 17476",
        "sd $13, 0($10)", "ld $6, 0($18)", "sd $17, 32($29)", "sd $16, 16($29)", "or $16, $4, $0", "beq $1, $6, .L52cdc_5",
        "sd $31, 40($29)", "beq $12, $6, .L52cdc_6", "or $4, $0, $0", "beq $13, $6, .L52cdc_7", "sll $0, $0, 0x0",
        ".L52cdc_0:", "beq $4, $0, .L52cdc_4", "or $17, $7, $4", "lui $13, 0x18", "or $13, $17, $13", "sw $13, 36($16)",
        "lw $12, 36($16)", "lw $10, 268($16)", "lui $11, 0x1", "sd $10, 8($29)", "or $10, $10, $11", "sw $10, 268($16)",
        "addiu $5, $0, 8", "addiu $9, $0, 127", "sw $9, 276($16)", "or $4, $18, $0", "jal fn_71414", "sd $0, 0($18)",
        "beq $2, $0, .L52cdc_1", "ld $6, 0($29)", "lw $24, 148($16)", "lui $15, 0x4001", "sw $15, 276($16)", "jal fn_58100",
        "lw $14, 84($16)", "addiu $5, $0, 8", "or $4, $18, $0", "addiu $25, $0, 257", "jal fn_71414", "sd $25, 0($18)",
        "beq $2, $0, .L52cdc_1", "ld $6, 0($29)", "lw $3, 148($16)", "lui $2, 0x4001", "sw $2, 276($16)", "jal fn_58100",
        "lw $1, 84($16)", "lui $4, 0x8", "or $17, $4, $17", "ld $6, 0($29)", ".L52cdc_1:", "sw $17, 36($16)", "lw $8, 36($16)",
        "sltu $7, $18, $6", "ld $5, 8($29)", "or $4, $18, $0", "beq $7, $0, .L52cdc_3", "sw $5, 268($16)", ".L52cdc_2:",
        "daddiu $4, $4, 8", "bne $4, $6, .L52cdc_2", "sd $0, -8($4)", ".L52cdc_3:", "ld $31, 40($29)", "ld $17, 32($29)",
        "ld $16, 16($29)", "ld $18, 24($29)", "jr $31", "daddiu $29, $29, 48", ".L52cdc_4:", "sw $17, 36($16)",
        "beq $0, $0, .L52cdc_3", "lw $9, 36($16)", ".L52cdc_5:", "lui $10, 0x10", "daddu $10, $4, $10", "sd $10, 0($29)",
        "beq $0, $0, .L52cdc_0", "or $4, $8, $0", ".L52cdc_6:", "lui $4, 0x4", "beq $0, $0, .L52cdc_0", "sd $9, 0($29)",
        ".L52cdc_7:", "lui $4, 0x2", "beq $0, $0, .L52cdc_0", "sd $10, 0($29)", ".set at", ".set reorder"
    )
}

/// `(index, len, dst)`: copies bytes of the clock-RAM cache at `0xa800_0000_20f2_be60` (242 long, filled once through the DS1687's
/// index and data ports) to `dst` and NUL-terminates; `(0xb210, 5)` and `0x22b` are special cases.
#[unsafe(export_name = "rb_fn_6b280")]
#[unsafe(link_section = ".text.fn_6b280")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_nvram_bytes() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -48", "sd $16, 16($29)", "sd $18, 8($29)", "or $18, $4, $0",
        "sd $19, 0($29)", "dli $1, 0xb210", "or $19, $5, $0", "or $16, $6, $0", "sd $17, 24($29)", "lui $17, 0xa800",
        "beq $4, $1, .L6b280_5", "sd $31, 32($29)", ".L6b280_0:", "addiu $2, $0, 555", "beq $18, $2, .L6b280_6",
        "daddiu $17, $17, 0", "lui $24, 0x20f3", "daddiu $24, $24, -16800", "dsll32 $17, $17, 0x0", "dadd $17, $17, $24",
        "lw $3, 248($17)", "beq $3, $0, .L6b280_7", ".L6b280_1:", "addu $31, $18, $19", "addiu $25, $0, 242",
        "addiu $4, $0, 242", "slt $25, $25, $31", "movz $4, $31, $25", "slt $24, $18, $4", "daddu $9, $18, $17",
        "beq $24, $0, .L6b280_3", "daddu $2, $4, $17", ".L6b280_2:", "daddiu $9, $9, 1", "daddiu $16, $16, 1",
        "lbu $31, -1($9)", "bne $9, $2, .L6b280_2", "sb $31, -1($16)", ".L6b280_3:", "sb $0, 0($16)", ".L6b280_4:",
        "ld $19, 0($29)", "ld $31, 32($29)", "ld $18, 8($29)", "ld $17, 24($29)", "ld $16, 16($29)", "jr $31",
        "daddiu $29, $29, 48", ".L6b280_5:", "addiu $1, $0, 5", "bne $5, $1, .L6b280_0", "lui $6, 0x1f60", "lui $4, 0x9000",
        "ori $5, $6, 0x34", "ori $6, $6, 0x30", "dsll32 $4, $4, 0x0", "or $5, $4, $5", "or $4, $4, $6", "jal fn_6d774",
        "or $6, $16, $0", "beq $0, $0, .L6b280_4", "sb $0, 6($16)", ".L6b280_6:", "beq $0, $0, .L6b280_4", "sb $0, 0($16)",
        ".L6b280_7:", "jal fn_53ed4", "sll $0, $0, 0x0", "or $4, $2, $0", "addiu $12, $0, 128", "addiu $6, $0, 14",
        "lui $10, 0x9000", "lui $11, 0x1f6a", "dsll32 $10, $10, 0x0", "lui $13, 0x1f6c", "or $11, $10, $11",
        "addiu $5, $0, 10", "or $10, $10, $13", "sb $5, 0($11)", "daddiu $9, $17, 14", "addiu $7, $0, 32", "sb $7, 0($10)",
        ".L6b280_8:", "andi $14, $6, 0x7f", "sb $14, 0($11)", "addiu $6, $6, 1", "daddiu $9, $9, 1", "lbu $13, 0($10)",
        "bne $6, $12, .L6b280_8", "sb $13, -15($9)", "addiu $13, $0, 256", "addiu $12, $0, 83", "addiu $14, $0, 80",
        "addiu $6, $0, 128", "sb $5, 0($11)", "daddiu $9, $17, 128", "addiu $15, $0, 48", "sb $15, 0($10)", ".L6b280_9:",
        "sb $14, 0($11)", "andi $25, $6, 0x7f", "sb $25, 0($10)", "sb $12, 0($11)", "addiu $6, $6, 1", "daddiu $9, $9, 1",
        "lbu $24, 0($10)", "bne $6, $13, .L6b280_9", "sb $24, -15($9)", "jal fn_53f0c", "sll $0, $0, 0x0", "addiu $31, $0, 1",
        "beq $0, $0, .L6b280_1", "sw $31, 248($17)", ".set at", ".set reorder"
    )
}

