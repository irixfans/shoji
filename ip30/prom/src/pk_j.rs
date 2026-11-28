//! Work package j: the rest of start-up up to `Re-Initializing PDS` (slice 2); see spec-ip30prom-j.md.
//! The functions that call or keep frames keep SGI's instruction sequence; three string leaves are Rust.

use core::arch::naked_asm;

use crate::hw::{rd8, wr8};

/// Where the character table sits in the cached flash alias: flag bytes from +1, folded bytes from +258.
const CTYPE: u64 = 0xFFFF_FFFF_9FCD_5A38;

/// `(c)`: the folded byte for `c` when its table flag (bit 0) is set, else `c`.
#[unsafe(export_name = "rb_fn_8df90")]
#[unsafe(link_section = ".text.fn_8df90")]
#[inline(never)]
pub unsafe extern "C" fn fold_case(c: u64) -> u64 {
    let t = CTYPE + c;
    if unsafe { rd8(t + 1) } & 1 != 0 { unsafe { rd8(t + 258) as u64 } } else { c }
}

/// `(a, b)`: the difference of the first unequal bytes of two strings, else 0.
#[unsafe(export_name = "rb_fn_8f8e8")]
#[unsafe(link_section = ".text.fn_8f8e8")]
#[inline(never)]
pub unsafe extern "C" fn str_compare(a: u64, b: u64) -> i32 {
    let mut i = 0;
    loop {
        let (x, y) = unsafe { (rd8(a + i), rd8(b + i)) };
        if x != y {
            return x as i32 - y as i32;
        }
        if x == 0 {
            return 0;
        }
        i += 1;
    }
}

/// `(dst, src)`: copies the string including its NUL and returns `dst`.
#[unsafe(export_name = "rb_fn_8f948")]
#[unsafe(link_section = ".text.fn_8f948")]
#[inline(never)]
pub unsafe extern "C" fn str_copy(dst: u64, src: u64) -> u64 {
    let mut i = 0;
    loop {
        let b = unsafe { rd8(src + i) };
        unsafe { wr8(dst + i, b) };
        if b == 0 {
            return dst;
        }
        i += 1;
    }
}

/// `(name, value, mode)`: looks `name` up in the console-variable table (24-byte records, count at +168, names compared with `fn_8dfd0`), checks the record's flags and applies the value.
#[unsafe(export_name = "rb_fn_4a21c")]
#[unsafe(link_section = ".text.fn_4a21c")]
#[unsafe(naked)]
pub unsafe extern "C" fn var_set() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -64", "sd $31, 32($29)", "sd $16, 40($29)", "sd $20, 16($29)", "sd $19, 0($29)",
        "or $19, $4, $0", "or $20, $5, $0", "sd $22, 8($29)", "or $22, $6, $0", "beq $5, $0, .L4a21c_6", "sd $21, 56($29)",
        "lbu $1, 0($5)", "beq $1, $0, .L4a21c_6", "or $21, $0, $0", ".L4a21c_0:", "lui $16, 0x0", "lui $24, 0x9fcc", "daddiu $16, $16, 0",
        "daddiu $24, $24, 4440", "dsll32 $16, $16, 0x0", "lui $3, 0xa800", "dadd $16, $16, $24", "lui $4, 0x20f2", "daddiu $3, $3, 0",
        "lw $2, 168($16)", "sd $18, 24($29)", "daddiu $4, $4, 15956", "dsll32 $3, $3, 0x0", "sd $17, 48($29)", "dadd $3, $3, $4",
        "blez $2, .L4a21c_2", "sw $22, 0($3)", "or $17, $16, $0", "or $18, $0, $0", ".L4a21c_1:", "or $4, $19, $0", "jal fn_8dfd0",
        "ld $5, 0($17)", "beq $2, $0, .L4a21c_7", "lw $24, 168($16)", "addiu $18, $18, 1", "slt $24, $18, $24", "bne $24, $0, .L4a21c_1",
        "daddiu $17, $17, 24", ".L4a21c_2:", "beq $21, $0, .L4a21c_8", "lui $5, 0x0", "lui $6, 0x9fc9", "daddiu $5, $5, 0",
        "daddiu $6, $6, 26416", "dsll32 $5, $5, 0x0", "dadd $5, $5, $6", ".L4a21c_3:", "jal fn_6b610", "or $4, $19, $0", "addiu $6, $0, 2",
        "beq $2, $6, .L4a21c_12", "or $16, $2, $0", "addiu $7, $0, 7", "beq $2, $7, .L4a21c_13", "sll $0, $0, 0x0",
        "beq $21, $0, .L4a21c_14", "or $4, $19, $0", "or $4, $19, $0", "lui $5, 0xa800", "lui $6, 0x20f3", "daddiu $5, $5, 0",
        "daddiu $6, $6, 2504", "dsll32 $5, $5, 0x0", "jal fn_80a98", "dadd $5, $5, $6", "or $2, $16, $0", ".L4a21c_4:", "ld $18, 24($29)",
        ".L4a21c_5:", "ld $19, 0($29)", "ld $22, 8($29)", "ld $20, 16($29)", "ld $31, 32($29)", "ld $16, 40($29)", "ld $17, 48($29)",
        "ld $21, 56($29)", "jr $31", "daddiu $29, $29, 64", ".L4a21c_6:", "beq $0, $0, .L4a21c_0", "addiu $21, $0, 1", ".L4a21c_7:",
        "addiu $16, $0, 1", "beq $22, $16, .L4a21c_9", "lw $2, 16($17)", "andi $6, $2, 0x1", "beq $6, $0, .L4a21c_10", "andi $7, $2, 0x2",
        "beq $0, $0, .L4a21c_4", "addiu $2, $0, 2", ".L4a21c_8:", "or $5, $20, $0", "beq $0, $0, .L4a21c_3", "sll $0, $0, 0x0",
        ".L4a21c_9:", "andi $7, $2, 0x2", ".L4a21c_10:", "beq $7, $0, .L4a21c_11", "sll $0, $0, 0x0", "beq $21, $0, .L4a21c_15",
        "ld $5, 8($17)", "sw $0, 0($5)", ".L4a21c_11:", "bne $22, $16, .L4a21c_2", "sll $0, $0, 0x0", "lw $8, 16($17)", "andi $8, $8, 0x4",
        "beq $8, $0, .L4a21c_2", "sll $0, $0, 0x0", "beq $20, $0, .L4a21c_2", "sll $0, $0, 0x0", "lbu $9, 0($20)", "addiu $10, $0, 42",
        "bne $9, $10, .L4a21c_2", "sll $0, $0, 0x0", "jal fn_6b808", "addiu $4, $0, 1", "beq $0, $0, .L4a21c_4", "or $2, $0, $0",
        ".L4a21c_12:", "beq $0, $0, .L4a21c_5", "ld $18, 24($29)", ".L4a21c_13:", "beq $0, $0, .L4a21c_4", "or $2, $0, $0", ".L4a21c_14:",
        "or $5, $20, $0", "lui $6, 0xa800", "lui $7, 0x20f3", "daddiu $6, $6, 0", "daddiu $7, $7, 2504", "dsll32 $6, $6, 0x0",
        "jal fn_80a40", "dadd $6, $6, $7", "beq $0, $0, .L4a21c_4", "or $2, $16, $0", ".L4a21c_15:", "jal fn_8e5fc", "or $4, $20, $0",
        "beq $0, $0, .L4a21c_11", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// `(skip)`: finds the flash data store's header (magic `FPDS`, a CRC-16 over 24 bytes), caches the end of its record list at +2128 and warns of a bad header.
#[unsafe(export_name = "rb_fn_62394")]
#[unsafe(link_section = ".text.fn_62394")]
#[unsafe(naked)]
pub unsafe extern "C" fn pds_locate() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -64", "or $2, $4, $0", "sd $16, 24($29)", "lui $16, 0xa800", "sd $17, 32($29)",
        "lui $17, 0x20f2", "daddiu $16, $16, 0", "sd $31, 40($29)", "daddiu $17, $17, 26792", "dsll32 $16, $16, 0x0", "addiu $31, $0, 1",
        "sd $19, 16($29)", "dadd $16, $16, $17", "lui $25, 0xf", "addiu $19, $0, -7", "ld $24, 2120($16)", "dsll32 $19, $19, 0x1c",
        "lui $17, 0x10", "daddu $17, $24, $17", "daddu $24, $24, $25", "lui $25, 0x4650", "or $17, $19, $17", "bne $4, $0, .L62394_1",
        "or $19, $19, $24", "ori $25, $25, 0x4453", "lw $24, 0($19)", "beq $24, $25, .L62394_2", "sd $4, 0($29)", "sd $31, 8($29)",
        "sd $18, 48($29)", ".L62394_0:", "lui $18, 0x0", "lui $24, 0x9fca", "daddiu $18, $18, 0", "daddiu $24, $24, -17760",
        "dsll32 $18, $18, 0x0", "dadd $18, $18, $24", "jal fn_8bab0", "daddiu $4, $18, 704", "jal fn_8bab0", "daddiu $4, $18, 776",
        "ld $24, 8($29)", "beq $24, $0, .L62394_3", "ld $18, 48($29)", ".L62394_1:", "jal fn_62368", "sw $0, 2136($16)",
        "beq $2, $0, .L62394_4", "sll $0, $0, 0x0", "jal fn_619dc", "or $4, $2, $0", "beq $0, $0, .L62394_8", "or $2, $0, $0",
        ".L62394_2:", "or $4, $19, $0", "addiu $5, $0, 24", "jal fn_88100", "or $6, $0, $0", "nor $25, $2, $0", "andi $25, $25, 0xffff",
        "sd $18, 48($29)", "bne $25, $0, .L62394_0", "sd $25, 8($29)", ".L62394_3:", "ld $31, 0($29)", "bne $31, $0, .L62394_1",
        "sll $0, $0, 0x0", ".L62394_4:", "lhu $1, 24($19)", "ori $7, $0, 0xffff", "beq $7, $1, .L62394_6", "daddiu $2, $19, 24",
        "sltu $3, $2, $17", "beq $3, $0, .L62394_7", "sltu $6, $2, $17", ".L62394_5:", "lhu $4, 0($2)", "andi $4, $4, 0xff",
        "daddu $4, $4, $4", "daddu $2, $2, $4", "lhu $3, 4($2)", "beq $7, $3, .L62394_6", "daddiu $2, $2, 4", "sltu $5, $2, $17",
        "bne $5, $0, .L62394_5", "sll $0, $0, 0x0", ".L62394_6:", "sltu $6, $2, $17", ".L62394_7:", "xori $6, $6, 0x1", "movn $2, $0, $6",
        "or $4, $16, $0", "jal fn_63b2c", "sd $2, 2128($16)", "ld $2, 2128($16)", ".L62394_8:", "ld $31, 40($29)", "ld $19, 16($29)",
        "ld $16, 24($29)", "ld $17, 32($29)", "jr $31", "daddiu $29, $29, 64", ".set at", ".set reorder"
    )
}

/// Calls `fn_62394(0)` when the cached store pointer is still null.
#[unsafe(export_name = "rb_fn_62508")]
#[unsafe(link_section = ".text.fn_62508")]
#[unsafe(naked)]
pub unsafe extern "C" fn pds_ensure() {
    naked_asm!(
        ".set noreorder", ".set noat", "lui $1, 0xa800", "lui $2, 0x20f2", "daddiu $1, $1, 0", "daddiu $2, $2, 26792",
        "dsll32 $1, $1, 0x0", "dadd $1, $1, $2", "ld $1, 2128($1)", "daddiu $29, $29, -16", "beq $1, $0, .L62508_1", "sd $31, 0($29)",
        ".L62508_0:", "jr $31", "daddiu $29, $29, 16", ".L62508_1:", "jal fn_62394", "or $4, $0, $0", "beq $0, $0, .L62508_0",
        "ld $31, 0($29)", ".set at", ".set reorder"
    )
}

/// `(prev, mask)`: the record of the flash data store after `prev` (the first for null) whose type word has a `mask` bit; a pointer outside the store is reported.
#[unsafe(export_name = "rb_fn_62778")]
#[unsafe(link_section = ".text.fn_62778")]
#[unsafe(naked)]
pub unsafe extern "C" fn pds_next() {
    naked_asm!(
        ".set noreorder", ".set noat", "or $11, $5, $0", "daddiu $29, $29, -16", "ori $2, $0, 0xffff", "bne $4, $0, .L62778_0",
        "sd $31, 0($29)", "addiu $12, $0, -7", "lui $9, 0xa800", "lui $10, 0x20f2", "daddiu $9, $9, 0", "daddiu $10, $10, 26792",
        "dsll32 $9, $9, 0x0", "dadd $9, $9, $10", "ld $9, 2120($9)", "lui $4, 0xf", "dsll32 $12, $12, 0x1c", "daddu $4, $9, $4",
        "or $4, $12, $4", "beq $0, $0, .L62778_1", "daddiu $4, $4, 24", ".L62778_0:", "lhu $10, 0($4)", "beq $2, $10, .L62778_10",
        "addiu $12, $0, -7", "lui $9, 0xa800", "lui $10, 0x20f2", "daddiu $9, $9, 0", "lhu $5, 0($4)", "daddiu $10, $10, 26792",
        "dsll32 $9, $9, 0x0", "dadd $9, $9, $10", "dsll32 $12, $12, 0x1c", "andi $5, $5, 0xff", "ld $9, 2120($9)", "lui $6, 0x10",
        "daddu $5, $5, $5", "daddu $5, $4, $5", "daddu $6, $9, $6", "daddiu $5, $5, 4", "or $6, $12, $6", "sltu $13, $5, $6",
        "beq $13, $0, .L62778_9", "or $4, $5, $0", ".L62778_1:", "lhu $10, 0($4)", "lui $6, 0x10", "daddu $6, $9, $6",
        "beq $2, $10, .L62778_8", "or $6, $12, $6", "beq $11, $0, .L62778_11", "sll $0, $0, 0x0", "beq $0, $0, .L62778_3",
        "sll $0, $0, 0x0", ".L62778_2:", "lhu $9, 0($4)", "andi $9, $9, 0xff", "daddu $9, $9, $9", "daddu $9, $4, $9", "daddiu $5, $9, 4",
        "sltu $7, $5, $6", "beq $7, $0, .L62778_7", "or $4, $5, $0", "lhu $10, 4($9)", "beq $2, $10, .L62778_4", "sll $0, $0, 0x0",
        ".L62778_3:", "lhu $12, 2($4)", "and $13, $11, $10", "bne $2, $12, .L62778_2", "andi $13, $13, 0xff00", "beq $13, $0, .L62778_2",
        "sll $0, $0, 0x0", "beq $0, $0, .L62778_6", "ld $31, 0($29)", ".L62778_4:", "or $4, $0, $0", ".L62778_5:", "ld $31, 0($29)",
        ".L62778_6:", "or $2, $4, $0", "jr $31", "daddiu $29, $29, 16", ".L62778_7:", "lui $4, 0x0", "lui $7, 0x9fca", "daddiu $4, $4, 0",
        "daddiu $7, $7, -17760", "dsll32 $4, $4, 0x0", "dadd $4, $4, $7", "jal fn_8bab0", "daddiu $4, $4, 888", "beq $0, $0, .L62778_5",
        "or $4, $0, $0", ".L62778_8:", "beq $0, $0, .L62778_5", "or $4, $0, $0", ".L62778_9:", "lui $4, 0x0", "lui $7, 0x9fca",
        "daddiu $4, $4, 0", "daddiu $7, $7, -17760", "dsll32 $4, $4, 0x0", "dadd $4, $4, $7", "jal fn_8bab0", "daddiu $4, $4, 888",
        "beq $0, $0, .L62778_5", "or $4, $0, $0", ".L62778_10:", "beq $0, $0, .L62778_5", "or $4, $0, $0", ".L62778_11:",
        "beq $0, $0, .L62778_6", "ld $31, 0($29)", ".set at", ".set reorder"
    )
}

/// `(prev, name)`: the next environment record after `prev` whose text begins `name=`.
#[unsafe(export_name = "rb_fn_62ca0")]
#[unsafe(link_section = ".text.fn_62ca0")]
#[unsafe(naked)]
pub unsafe extern "C" fn pds_find() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "sd $31, 0($29)", "sd $18, 8($29)", "or $18, $5, $0", "sd $16, 16($29)",
        "or $16, $4, $0", "or $4, $5, $0", "jal fn_8f98c", "sd $17, 24($29)", "addiu $5, $0, 256", "or $4, $16, $0", "jal fn_62778",
        "sll $17, $2, 0x0", "beq $2, $0, .L62ca0_3", "or $16, $2, $0", "beq $0, $0, .L62ca0_2", "or $4, $18, $0", ".L62ca0_0:",
        "or $4, $16, $0", ".L62ca0_1:", "jal fn_62778", "addiu $5, $0, 256", "beq $2, $0, .L62ca0_3", "or $16, $2, $0", "or $4, $18, $0",
        ".L62ca0_2:", "daddiu $5, $16, 4", "jal fn_8e080", "or $6, $17, $0", "bne $2, $0, .L62ca0_0", "addiu $1, $0, 61",
        "daddu $2, $17, $16", "lbu $2, 4($2)", "bne $1, $2, .L62ca0_1", "or $4, $16, $0", ".L62ca0_3:", "ld $31, 0($29)",
        "ld $17, 24($29)", "ld $18, 8($29)", "or $2, $16, $0", "ld $16, 16($29)", "jr $31", "daddiu $29, $29, 32", ".set at",
        ".set reorder"
    )
}

/// `(callback, arg)`: calls `callback(name, value, arg)` for each environment record of the store, split at the `=`, until one returns non-zero; a record without `=` is reported.
#[unsafe(export_name = "rb_fn_62dd8")]
#[unsafe(link_section = ".text.fn_62dd8")]
#[unsafe(naked)]
pub unsafe extern "C" fn pds_enumerate() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -176", "sd $31, 144($29)", "sd $19, 136($29)", "or $19, $4, $0", "jal fn_62508",
        "sd $5, 128($29)", "sd $16, 152($29)", "sd $17, 160($29)", "bne $19, $0, .L62dd8_2", "sd $18, 168($29)", "or $2, $0, $0",
        ".L62dd8_0:", "ld $19, 136($29)", ".L62dd8_1:", "ld $31, 144($29)", "ld $16, 152($29)", "ld $17, 160($29)", "ld $18, 168($29)",
        "jr $31", "daddiu $29, $29, 176", ".L62dd8_2:", "or $4, $0, $0", "jal fn_62778", "addiu $5, $0, 256", "beq $2, $0, .L62dd8_8",
        "or $17, $2, $0", "addiu $18, $0, 61", "lui $16, 0x0", "daddiu $16, $16, 0", "lui $24, 0x9fca", "dsll32 $16, $16, 0x0",
        "daddiu $24, $24, -17760", "beq $0, $0, .L62dd8_7", "dadd $16, $16, $24", ".L62dd8_3:", "lbu $24, 0($2)", "addiu $9, $9, 1",
        "slti $25, $9, 128", "beq $18, $24, .L62dd8_5", "or $10, $24, $0", ".L62dd8_4:", "bne $25, $0, .L62dd8_3", "daddiu $2, $2, 1",
        "lbu $10, 0($2)", ".L62dd8_5:", "beq $18, $10, .L62dd8_9", "daddiu $4, $16, 1016", "jal fn_8bab0", "or $5, $17, $0",
        "or $4, $17, $0", ".L62dd8_6:", "jal fn_62778", "addiu $5, $0, 256", "beq $2, $0, .L62dd8_8", "or $17, $2, $0", ".L62dd8_7:",
        "daddiu $5, $17, 4", "jal fn_8f948", "daddiu $4, $29, 0", "lbu $10, 0($29)", "or $9, $0, $0", "beq $18, $10, .L62dd8_5",
        "daddiu $2, $29, 0", "beq $0, $0, .L62dd8_10", "daddiu $2, $29, 0", ".L62dd8_8:", "beq $0, $0, .L62dd8_0", "or $2, $0, $0",
        ".L62dd8_9:", "daddiu $5, $2, 1", "sb $0, 0($2)", "daddiu $4, $29, 0", "jalr $19", "ld $6, 128($29)", "beq $2, $0, .L62dd8_6",
        "or $4, $17, $0", "beq $0, $0, .L62dd8_1", "ld $19, 136($29)", ".L62dd8_10:", "addiu $9, $9, 1", "slti $25, $9, 128",
        "beq $0, $0, .L62dd8_4", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// `(name, value)`: replaces or removes the store record for `name`; builds `name=value` with `fn_8be88` (128 bytes or more is reported, result 7) and appends it with `fn_62b24`.
#[unsafe(export_name = "rb_fn_62f54")]
#[unsafe(link_section = ".text.fn_62f54")]
#[unsafe(naked)]
pub unsafe extern "C" fn pds_set() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -176", "sd $31, 152($29)", "sd $18, 136($29)", "or $18, $4, $0",
        "sd $17, 144($29)", "or $17, $5, $0", "beq $5, $0, .L62f54_0", "sd $16, 160($29)", "lbu $1, 0($5)", "bne $1, $0, .L62f54_1",
        "daddiu $4, $29, 0", ".L62f54_0:", "beq $0, $0, .L62f54_2", "addiu $16, $0, 1", ".L62f54_1:", "or $16, $0, $0", "or $7, $17, $0",
        "lui $5, 0x0", "lui $6, 0x9fca", "daddiu $5, $5, 0", "daddiu $6, $6, -17760", "dsll32 $5, $5, 0x0", "dadd $5, $5, $6",
        "or $6, $18, $0", "jal fn_8be88", "daddiu $5, $5, 1048", "slti $6, $2, 128", "beq $6, $0, .L62f54_12", "addiu $5, $2, 1",
        "sw $5, 128($29)", ".L62f54_2:", "or $4, $0, $0", "jal fn_62ca0", "or $5, $18, $0", "beq $2, $0, .L62f54_6", "or $18, $2, $0",
        "bne $16, $0, .L62f54_5", "daddiu $6, $2, 4", "lbu $7, 4($2)", "beq $7, $0, .L62f54_4", "addiu $4, $0, 61", "lbu $8, 4($2)",
        "beq $4, $8, .L62f54_4", "sll $0, $0, 0x0", ".L62f54_3:", "lbu $2, 1($6)", "beq $2, $0, .L62f54_4", "daddiu $6, $6, 1",
        "bne $4, $2, .L62f54_3", "sll $0, $0, 0x0", ".L62f54_4:", "or $4, $17, $0", "jal fn_8f8e8", "daddiu $5, $6, 1",
        "beq $2, $0, .L62f54_11", "or $4, $0, $0", ".L62f54_5:", "jal fn_62908", "or $4, $18, $0", "beq $2, $0, .L62f54_9",
        "addiu $4, $0, 8", "beq $0, $0, .L62f54_8", "ld $31, 152($29)", ".L62f54_6:", "beq $16, $0, .L62f54_10", "addiu $17, $0, 7",
        "or $4, $0, $0", ".L62f54_7:", "ld $31, 152($29)", ".L62f54_8:", "ld $18, 136($29)", "or $2, $4, $0", "ld $16, 160($29)",
        "ld $17, 144($29)", "jr $31", "daddiu $29, $29, 176", ".L62f54_9:", "or $17, $0, $0", "bne $16, $0, .L62f54_7", "or $4, $0, $0",
        ".L62f54_10:", "addiu $5, $0, 256", "lw $6, 128($29)", "jal fn_62b24", "daddiu $4, $29, 0", "or $9, $17, $0", "addiu $4, $0, 8",
        "beq $0, $0, .L62f54_7", "movz $4, $9, $2", ".L62f54_11:", "beq $0, $0, .L62f54_8", "ld $31, 152($29)", ".L62f54_12:",
        "lui $4, 0x0", "lui $7, 0x9fca", "daddiu $4, $4, 0", "daddiu $7, $7, -17760", "dsll32 $4, $4, 0x0", "addiu $6, $0, 128",
        "dadd $4, $4, $7", "jal fn_8bab0", "daddiu $4, $4, 1056", "beq $0, $0, .L62f54_7", "addiu $4, $0, 7", ".set at", ".set reorder"
    )
}

/// Calls `fn_6be94` and returns.
#[unsafe(export_name = "rb_fn_6b610")]
#[unsafe(link_section = ".text.fn_6b610")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_var_apply() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 0($29)", "jal fn_6be94", "sll $0, $0, 0x0", "ld $31, 0($29)",
        "jr $31", "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// Calls `fn_62dd8` and returns.
#[unsafe(export_name = "rb_fn_6b728")]
#[unsafe(link_section = ".text.fn_6b728")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_pds_enumerate() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 0($29)", "jal fn_62dd8", "sll $0, $0, 0x0", "ld $31, 0($29)",
        "jr $31", "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// Calls `fn_62f54` and returns.
#[unsafe(export_name = "rb_fn_6b744")]
#[unsafe(link_section = ".text.fn_6b744")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_pds_set() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 0($29)", "jal fn_62f54", "sll $0, $0, 0x0", "ld $31, 0($29)",
        "jr $31", "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// Calls `fn_6b45c(2, 1, &7)` with the byte 7 on its frame.
#[unsafe(export_name = "rb_fn_6b7dc")]
#[unsafe(link_section = ".text.fn_6b7dc")]
#[unsafe(naked)]
pub unsafe extern "C" fn post_event() {
    naked_asm!(
        ".set noreorder", ".set noat", "addiu $5, $0, 1", "daddiu $29, $29, -16", "addiu $4, $0, 2", "addiu $1, $0, 7", "sd $31, 8($29)",
        "daddiu $6, $29, 0", "jal fn_6b45c", "sb $1, 0($29)", "ld $31, 8($29)", "jr $31", "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// `(name, value)`: finds the variable's 48-byte record (table at `0x9fcd_4de8`, names compared with `fn_8dfd0`) and applies the value by the record's kind word.
#[unsafe(export_name = "rb_fn_6be94")]
#[unsafe(link_section = ".text.fn_6be94")]
#[unsafe(naked)]
pub unsafe extern "C" fn var_apply() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "sd $16, 8($29)", "lui $16, 0x0", "lui $24, 0x9fcd", "daddiu $16, $16, 0",
        "daddiu $24, $24, 19944", "dsll32 $16, $16, 0x0", "dadd $16, $16, $24", "lw $2, 44($16)", "sd $17, 16($29)", "or $17, $4, $0",
        "sd $18, 0($29)", "or $18, $5, $0", "beq $2, $0, .L6be94_4", "sd $31, 24($29)", ".L6be94_0:", "or $4, $16, $0", "jal fn_8dfd0",
        "or $5, $17, $0", "beq $2, $0, .L6be94_3", "sll $0, $0, 0x0", "lw $24, 92($16)", "bne $24, $0, .L6be94_0", "daddiu $16, $16, 48",
        "lui $25, 0xa800", ".L6be94_1:", "daddiu $25, $25, 0", "lui $31, 0x20f2", "dsll32 $25, $25, 0x0", "daddiu $31, $31, 15956",
        "dadd $25, $25, $31", "lw $25, 0($25)", "addiu $31, $0, 2", "beq $25, $31, .L6be94_6", "or $4, $0, $0", ".L6be94_2:",
        "ld $31, 24($29)", "ld $18, 0($29)", "or $2, $4, $0", "ld $16, 8($29)", "ld $17, 16($29)", "jr $31", "daddiu $29, $29, 32",
        ".L6be94_3:", "lw $5, 44($16)", "beq $5, $0, .L6be94_5", "sll $0, $0, 0x0", "lw $4, 40($16)", "addiu $31, $0, 55",
        "beq $4, $31, .L6be94_5", "ori $2, $0, 0xfedc", "addiu $1, $0, -1", "dsll $2, $2, 0x10", "dsll32 $1, $1, 0x0",
        "ori $2, $2, 0xba98", "or $1, $1, $2", "beq $4, $1, .L6be94_5", "addiu $3, $0, 20", "beq $4, $3, .L6be94_7", "lui $3, 0x0",
        "ori $6, $0, 0xb210", "beq $4, $6, .L6be94_10", "addiu $7, $0, 11", "beq $4, $7, .L6be94_11", "addiu $8, $0, 103",
        "beq $4, $8, .L6be94_14", "addiu $9, $0, 555", "beq $4, $9, .L6be94_9", "sll $0, $0, 0x0", "jal fn_6b45c", "or $6, $18, $0",
        "beq $0, $0, .L6be94_2", "or $4, $2, $0", ".L6be94_4:", "bne $2, $0, .L6be94_2", "or $4, $0, $0", "beq $0, $0, .L6be94_1",
        "lui $25, 0xa800", ".L6be94_5:", "beq $0, $0, .L6be94_4", "lw $2, 44($16)", ".L6be94_6:", "or $4, $17, $0", "jal fn_6b744",
        "or $5, $18, $0", "beq $0, $0, .L6be94_2", "or $4, $0, $0", ".L6be94_7:", "daddiu $3, $3, 0", "lui $6, 0x9fcd", "lbu $2, 0($18)",
        "dsll32 $3, $3, 0x0", "daddiu $6, $6, 23096", "dadd $3, $3, $6", "daddu $2, $2, $3", "lbu $10, 1($2)", "andi $10, $10, 0x2",
        "beq $10, $0, .L6be94_8", "sll $0, $0, 0x0", "lbu $4, 258($2)", "sb $4, 0($18)", "lw $4, 40($16)", "lw $5, 44($16)", ".L6be94_8:",
        "jal fn_6b45c", "or $6, $18, $0", "beq $0, $0, .L6be94_2", "or $4, $2, $0", ".L6be94_9:", "or $4, $17, $0", "jal fn_6b744",
        "or $5, $18, $0", "beq $0, $0, .L6be94_2", "or $4, $0, $0", ".L6be94_10:", "jal fn_6c1ec", "or $4, $18, $0",
        "bne $2, $0, .L6be94_13", "or $16, $2, $0", "beq $0, $0, .L6be94_2", "addiu $4, $0, 7", ".L6be94_11:", "jal fn_5e4f8",
        "or $4, $18, $0", "or $17, $2, $0", "or $4, $18, $0", "jal fn_8f8e8", "or $5, $2, $0", "beq $2, $0, .L6be94_12", "addiu $5, $0, 8",
        "lui $4, 0x0", "lui $5, 0x9fca", "daddiu $4, $4, 0", "daddiu $5, $5, -11192", "dsll32 $4, $4, 0x0", "dadd $4, $4, $5",
        "or $5, $17, $0", "jal fn_8bab0", "daddiu $4, $4, 264", "or $4, $16, $0", "or $5, $17, $0", "lui $6, 0xa800", "lui $7, 0x20f3",
        "daddiu $6, $6, 0", "daddiu $7, $7, 2504", "dsll32 $6, $6, 0x0", "jal fn_80db8", "dadd $6, $6, $7", "addiu $5, $0, 8",
        ".L6be94_12:", "addiu $4, $0, 11", "jal fn_6b45c", "or $6, $17, $0", "beq $0, $0, .L6be94_2", "or $4, $2, $0", ".L6be94_13:",
        "jal fn_6b810", "sll $0, $0, 0x0", "beq $2, $0, .L6be94_15", "addiu $5, $0, 5", "beq $0, $0, .L6be94_2", "addiu $4, $0, 2",
        ".L6be94_14:", "addiu $5, $0, 1", "addiu $4, $0, 103", "jal fn_6b45c", "or $6, $18, $0", "jal fn_581c4", "or $16, $2, $0",
        "beq $0, $0, .L6be94_2", "or $4, $16, $0", ".L6be94_15:", "ori $4, $0, 0xb210", "jal fn_6b45c", "or $6, $16, $0",
        "addiu $4, $0, 8", "beq $0, $0, .L6be94_2", "movz $4, $0, $2", ".set at", ".set reorder"
    )
}

/// Formats the six bytes at `a0` as `xx:xx:xx:xx:xx:xx` with `fn_8be88` into the buffer at `0xa800_0000_20f3_c058 + 8` and returns it.
#[unsafe(export_name = "rb_fn_6c11c")]
#[unsafe(link_section = ".text.fn_6c11c")]
#[unsafe(naked)]
pub unsafe extern "C" fn format_address() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -64", "sd $19, 48($29)", "or $19, $4, $0", "sd $22, 40($29)", "addiu $22, $0, 6",
        "sd $21, 0($29)", "addiu $21, $0, 5", "sd $18, 56($29)", "or $18, $0, $0", "lui $24, 0x20f3", "daddiu $24, $24, -16296",
        "sd $17, 8($29)", "lui $17, 0x9fca", "daddiu $17, $17, -11192", "sd $20, 24($29)", "lui $20, 0xa800", "sd $16, 16($29)",
        "lui $16, 0x0", "daddiu $20, $20, 0", "daddiu $16, $16, 0", "dsll32 $20, $20, 0x0", "dsll32 $16, $16, 0x0", "dadd $20, $20, $24",
        "sd $31, 32($29)", "dadd $16, $16, $17", "daddiu $17, $20, 8", ".L6c11c_0:", "beq $18, $21, .L6c11c_2", "lbu $6, 0($19)",
        "or $4, $17, $0", "jal fn_8be88", "daddiu $5, $16, 320", "daddiu $17, $17, 3", ".L6c11c_1:", "addiu $18, $18, 1",
        "bne $18, $22, .L6c11c_0", "daddiu $19, $19, 1", "ld $16, 16($29)", "sb $0, 0($17)", "ld $17, 8($29)", "ld $18, 56($29)",
        "ld $19, 48($29)", "ld $31, 32($29)", "daddiu $2, $20, 8", "ld $20, 24($29)", "ld $21, 0($29)", "ld $22, 40($29)", "jr $31",
        "daddiu $29, $29, 64", ".L6c11c_2:", "or $4, $17, $0", "jal fn_8be88", "daddiu $5, $16, 328", "beq $0, $0, .L6c11c_1",
        "daddiu $17, $17, 2", ".set at", ".set reorder"
    )
}

/// `(a0, a1, a2)`: reads the part's Ethernet address with `fn_6d498`, two tries; a null `a1` is reported, else `*a1` is set to `0x200000`; a failure is reported.
#[unsafe(export_name = "rb_fn_6d774")]
#[unsafe(link_section = ".text.fn_6d774")]
#[unsafe(naked)]
pub unsafe extern "C" fn ethernet_address_retry() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -64", "sd $17, 16($29)", "sd $19, 32($29)", "sd $31, 40($29)", "sd $21, 8($29)",
        "sd $20, 0($29)", "or $20, $4, $0", "or $21, $6, $0", "sd $18, 24($29)", "lui $18, 0x0", "beq $5, $0, .L6d774_4",
        "sd $16, 48($29)", "lui $25, 0x20", "daddiu $18, $18, 0", "lui $24, 0x9fca", "daddiu $24, $24, -10776", "dsll32 $18, $18, 0x0",
        "sw $25, 0($5)", "dadd $18, $18, $24", "lui $16, 0x0", ".L6d774_0:", "lui $24, 0x9fc7", "daddiu $16, $16, 0",
        "daddiu $24, $24, -10452", "dsll32 $16, $16, 0x0", "addiu $19, $0, 1", "dadd $16, $16, $24", "or $4, $16, $0", ".L6d774_1:",
        "or $5, $20, $0", "jal fn_6d498", "or $6, $21, $0", "bne $2, $0, .L6d774_2", "or $17, $2, $0", "beq $0, $0, .L6d774_3",
        "ld $18, 24($29)", ".L6d774_2:", "addiu $24, $0, -1", "addiu $19, $19, -1", "bne $19, $24, .L6d774_1", "or $4, $16, $0",
        "daddiu $4, $18, 400", "jal fn_8bab0", "or $5, $2, $0", "ld $18, 24($29)", ".L6d774_3:", "ld $19, 32($29)", "ld $20, 0($29)",
        "ld $31, 40($29)", "ld $16, 48($29)", "ld $21, 8($29)", "or $2, $17, $0", "ld $17, 16($29)", "jr $31", "daddiu $29, $29, 64",
        ".L6d774_4:", "lui $18, 0x0", "lui $24, 0x9fca", "daddiu $18, $18, 0", "daddiu $24, $24, -10776", "dsll32 $18, $18, 0x0",
        "dadd $18, $18, $24", "jal fn_8bab0", "daddiu $4, $18, 352", "beq $0, $0, .L6d774_0", "lui $16, 0x0", ".set at", ".set reorder"
    )
}

/// `(name, value, block)`: removes the record `name` from the variable block (`fn_80ab4`, keeping the stored spelling) and adds `name=value` (`fn_80db8`).
#[unsafe(export_name = "rb_fn_80a40")]
#[unsafe(link_section = ".text.fn_80a40")]
#[unsafe(naked)]
pub unsafe extern "C" fn block_set() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -112", "sd $4, 80($29)", "sd $5, 104($29)", "or $5, $6, $0", "sd $6, 96($29)",
        "daddiu $6, $29, 0", "sd $31, 88($29)", "jal fn_80ab4", "sb $0, 0($29)", "lbu $1, 0($29)", "ld $5, 104($29)", "daddiu $4, $29, 0",
        "beq $1, $0, .L80a40_1", "ld $6, 96($29)", ".L80a40_0:", "jal fn_80db8", "sll $0, $0, 0x0", "ld $31, 88($29)", "jr $31",
        "daddiu $29, $29, 112", ".L80a40_1:", "ld $4, 80($29)", "beq $0, $0, .L80a40_0", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}

/// Calls `fn_80ab4(name, block, 0)`.
#[unsafe(export_name = "rb_fn_80a98")]
#[unsafe(link_section = ".text.fn_80a98")]
#[unsafe(naked)]
pub unsafe extern "C" fn block_remove_all() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 0($29)", "jal fn_80ab4", "or $6, $0, $0", "ld $31, 0($29)",
        "jr $31", "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// `(name, block, copy)`: removes the record `name=` from the 2 KiB variable block, shifting its pointer table down; the stored name goes to `copy` when given and under 79 bytes.
#[unsafe(export_name = "rb_fn_80ab4")]
#[unsafe(link_section = ".text.fn_80ab4")]
#[unsafe(naked)]
pub unsafe extern "C" fn block_remove() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -64", "sd $16, 24($29)", "sd $17, 8($29)", "sd $19, 48($29)", "or $19, $4, $0",
        "sd $18, 16($29)", "or $18, $5, $0", "sd $20, 32($29)", "sd $31, 40($29)", "jal fn_8f98c", "or $20, $6, $0", "lw $1, 1800($18)",
        "dsll $1, $1, 0x3", "blez $1, .L80ab4_6", "or $16, $18, $0", "sll $17, $2, 0x0", "sd $17, 0($29)", "dsll32 $17, $17, 0x0",
        "beq $0, $0, .L80ab4_1", "dsrl32 $17, $17, 0x0", "lw $24, 1800($18)", ".L80ab4_0:", "addiu $25, $0, 8", "daddu $16, $16, $25",
        "dsll $24, $24, 0x3", "daddu $24, $18, $24", "sltu $24, $16, $24", "beql $24, $0, .L80ab4_7", "ld $16, 24($29)", ".L80ab4_1:",
        "or $4, $19, $0", "ld $5, 0($16)", "jal fn_8e080", "or $6, $17, $0", "bnel $2, $0, .L80ab4_0", "lw $24, 1800($18)",
        "ld $5, 0($16)", "daddu $1, $5, $17", "lbu $1, 0($1)", "addiu $31, $0, 61", "bnel $31, $1, .L80ab4_0", "lw $24, 1800($18)",
        "beql $20, $0, .L80ab4_3", "ld $3, 8($16)", "ld $2, 0($29)", "sltiu $2, $2, 79", "bne $2, $0, .L80ab4_8", "or $4, $20, $0",
        ".L80ab4_2:", "ld $3, 8($16)", ".L80ab4_3:", "beq $3, $0, .L80ab4_5", "sd $3, 0($16)", ".L80ab4_4:", "addiu $5, $0, 8",
        "daddu $16, $16, $5", "ld $4, 8($16)", "bne $4, $0, .L80ab4_4", "sd $4, 0($16)", ".L80ab4_5:", "lw $6, 1800($18)",
        "addiu $6, $6, -1", "sw $6, 1800($18)", ".L80ab4_6:", "ld $16, 24($29)", ".L80ab4_7:", "ld $17, 8($29)", "ld $18, 16($29)",
        "ld $31, 40($29)", "ld $19, 48($29)", "ld $20, 32($29)", "jr $31", "daddiu $29, $29, 64", ".L80ab4_8:", "jal fn_9051c",
        "or $6, $17, $0", "daddu $7, $17, $20", "beq $0, $0, .L80ab4_2", "sb $0, 0($7)", ".set at", ".set reorder"
    )
}

/// `(name, value, block)`: appends `name=value` to the variable block when it has room (under 63 records, text space left after `fn_810c4`), else reports it and returns -1.
#[unsafe(export_name = "rb_fn_80db8")]
#[unsafe(link_section = ".text.fn_80db8")]
#[unsafe(naked)]
pub unsafe extern "C" fn block_add() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -64", "sd $18, 32($29)", "or $18, $4, $0", "sd $17, 24($29)", "or $17, $5, $0",
        "sd $16, 16($29)", "lw $1, 1800($6)", "or $16, $6, $0", "sd $19, 40($29)", "slti $1, $1, 63", "beq $1, $0, .L80db8_3",
        "sd $31, 48($29)", "jal fn_8f98c", "sll $0, $0, 0x0", "sd $2, 8($29)", "jal fn_8f98c", "or $4, $17, $0", "addiu $3, $0, 1792",
        "daddu $3, $16, $3", "ld $19, 8($29)", "ld $6, 1792($16)", "addiu $24, $0, 2", "daddu $19, $19, $2", "daddu $19, $19, $24",
        "sll $19, $19, 0x0", "daddu $2, $19, $6", "sltu $2, $2, $3", "bne $2, $0, .L80db8_0", "sd $3, 0($29)", "jal fn_810c4",
        "or $4, $16, $0", "ld $6, 1792($16)", "ld $25, 0($29)", "daddu $24, $19, $6", "sltu $24, $24, $25", "bnel $24, $0, .L80db8_1",
        "lw $8, 1800($16)", "addiu $6, $0, 3040", "addiu $5, $0, 0", "lui $4, 0x0", "daddu $4, $4, $5", "lui $5, 0x9fca",
        "daddu $5, $5, $6", "dsll32 $4, $4, 0x0", "dadd $4, $4, $5", "addiu $5, $0, 24", "jal fn_8bab0", "daddu $4, $4, $5",
        "beq $0, $0, .L80db8_2", "addiu $2, $0, -1", ".L80db8_0:", "lw $8, 1800($16)", ".L80db8_1:", "addiu $8, $8, 1", "sw $8, 1800($16)",
        "dsll $7, $8, 0x3", "daddu $7, $16, $7", "sd $6, -8($7)", "lw $6, 1800($16)", "or $5, $18, $0", "dsll $6, $6, 0x3",
        "daddu $6, $16, $6", "sd $0, 0($6)", "jal fn_8f948", "ld $4, 1792($16)", "ld $4, 1792($16)", "addiu $7, $0, 3040",
        "addiu $6, $0, 0", "lui $5, 0x0", "daddu $5, $5, $6", "lui $6, 0x9fca", "daddu $6, $6, $7", "dsll32 $5, $5, 0x0",
        "dadd $5, $5, $6", "addiu $6, $0, 64", "jal fn_8f888", "daddu $5, $5, $6", "ld $4, 1792($16)", "jal fn_8f888", "or $5, $17, $0",
        "ld $7, 1792($16)", "or $2, $0, $0", "daddu $7, $19, $7", "sd $7, 1792($16)", ".L80db8_2:", "ld $19, 40($29)", "ld $16, 16($29)",
        "ld $31, 48($29)", "ld $17, 24($29)", "ld $18, 32($29)", "jr $31", "daddiu $29, $29, 64", ".L80db8_3:", "addiu $6, $0, 3040",
        "addiu $5, $0, 0", "lui $4, 0x0", "daddu $4, $4, $5", "lui $5, 0x9fca", "daddu $5, $5, $6", "dsll32 $4, $4, 0x0", "jal fn_8bab0",
        "dadd $4, $4, $5", "beq $0, $0, .L80db8_2", "addiu $2, $0, -1", ".set at", ".set reorder"
    )
}

/// Calls `fn_4a21c(a0, a1, 1)`.
#[unsafe(export_name = "rb_fn_86018")]
#[unsafe(link_section = ".text.fn_86018")]
#[unsafe(naked)]
pub unsafe extern "C" fn var_set_one() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 0($29)", "jal fn_4a21c", "addiu $6, $0, 1", "ld $31, 0($29)",
        "jr $31", "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// `(c)`: stores `c` at this processor record's buffer pointer and advances it.
#[unsafe(export_name = "rb_fn_8bde0")]
#[unsafe(link_section = ".text.fn_8bde0")]
#[unsafe(naked)]
pub unsafe extern "C" fn sprintf_sink() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "addiu $3, $0, 6392", "addiu $2, $0, 0", "lui $1, 0xa800",
        "daddu $1, $1, $2", "lui $2, 0x20f3", "daddu $2, $2, $3", "dsll32 $1, $1, 0x0", "dadd $1, $1, $2", "lw $1, 0($1)",
        "sd $30, 0($29)", "or $30, $4, $0", "beq $1, $0, .L8bde0_0", "sd $31, 8($29)", "jal fn_5818c", "sll $0, $0, 0x0", "ld $31, 8($29)",
        "beq $0, $0, .L8bde0_1", "or $7, $2, $0", ".L8bde0_0:", "or $7, $0, $0", ".L8bde0_1:", "addiu $5, $0, 40", "addiu $4, $0, 0",
        "lui $3, 0xa800", "daddu $3, $3, $4", "lui $4, 0x20f0", "daddu $4, $4, $5", "dsll32 $3, $3, 0x0", "dadd $3, $3, $4",
        "ld $3, 0($3)", "dsll $4, $7, 0x7", "daddu $3, $3, $4", "ld $5, 32($3)", "addiu $6, $0, 1", "addiu $4, $0, 32", "daddu $5, $5, $6",
        "sd $5, 32($3)", "daddu $3, $3, $4", "ld $3, 0($3)", "sb $30, -1($3)", "ld $30, 0($29)", "jr $31", "daddiu $29, $29, 16",
        ".set at", ".set reorder"
    )
}

/// `(buf, fmt, ...)`: formats into `buf` through `fn_8c318` with `fn_8bde0` as the sink; returns the length.
#[unsafe(export_name = "rb_fn_8be88")]
#[unsafe(link_section = ".text.fn_8be88")]
#[unsafe(naked)]
pub unsafe extern "C" fn sprintf() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -80", "sd $16, 0($29)", "or $16, $4, $0", "sd $11, 72($29)", "sd $10, 64($29)",
        "sd $9, 56($29)", "sd $7, 40($29)", "sd $6, 32($29)", "addiu $3, $0, 6392", "addiu $2, $0, 0", "lui $1, 0xa800",
        "daddu $1, $1, $2", "lui $2, 0x20f3", "daddu $2, $2, $3", "dsll32 $1, $1, 0x0", "dadd $1, $1, $2", "lw $1, 0($1)",
        "sd $5, 24($29)", "sd $8, 48($29)", "beq $1, $0, .L8be88_0", "sd $31, 8($29)", "jal fn_5818c", "sll $0, $0, 0x0",
        "beq $0, $0, .L8be88_1", "or $8, $2, $0", ".L8be88_0:", "or $8, $0, $0", ".L8be88_1:", "daddiu $6, $29, 32", "addiu $5, $0, 0",
        "lui $4, 0x0", "daddu $4, $4, $5", "dsll32 $4, $4, 0x0", "addiu $9, $0, 40", "lui $3, 0xa800", "addiu $7, $0, -16928",
        "lui $5, 0x9fc9", "daddu $5, $5, $7", "addiu $7, $0, 0", "daddu $3, $3, $7", "lui $7, 0x20f0", "daddu $7, $7, $9",
        "dsll32 $3, $3, 0x0", "dadd $3, $3, $7", "ld $3, 0($3)", "dadd $4, $4, $5", "dsll $5, $8, 0x7", "daddu $3, $3, $5",
        "sd $16, 32($3)", "jal fn_8c318", "ld $5, 24($29)", "jal fn_8bde0", "or $4, $0, $0", "jal fn_8f98c", "or $4, $16, $0",
        "ld $31, 8($29)", "sll $2, $2, 0x0", "ld $16, 0($29)", "jr $31", "daddiu $29, $29, 80", ".set at", ".set reorder"
    )
}

/// `(buf, value, base)`: writes `value` as text in `base` from a digit table in flash and a NUL; a negative base means signed.
#[unsafe(export_name = "rb_fn_8cd24")]
#[unsafe(link_section = ".text.fn_8cd24")]
#[unsafe(naked)]
pub unsafe extern "C" fn int_to_text() {
    naked_asm!(
        ".set noreorder", ".set noat", "bltz $6, .L8cd24_3", "daddiu $29, $29, -80", ".L8cd24_0:", "lui $9, 0x0", "daddiu $8, $29, 0",
        "addiu $11, $0, 6304", "addiu $10, $0, 0", "daddu $9, $9, $10", "lui $10, 0x9fca", "daddu $10, $10, $11", "dsll32 $9, $9, 0x0",
        "dadd $9, $9, $10", ".L8cd24_1:", "ddivu $0, $5, $6", "mflo $5", "teq $6, $0, 0x7", "addiu $12, $0, 1920", "mfhi $11",
        "daddu $11, $9, $11", "daddu $11, $11, $12", "addiu $12, $0, 1", "lbu $11, 0($11)", "daddu $8, $8, $12", "bne $5, $0, .L8cd24_1",
        "sb $11, -1($8)", "daddiu $5, $29, 0", ".L8cd24_2:", "addiu $15, $0, -1", "daddu $8, $8, $15", "sltu $13, $5, $8",
        "lbu $12, 0($8)", "addiu $14, $0, 1", "daddu $4, $4, $14", "bne $13, $0, .L8cd24_2", "sb $12, -1($4)", "sb $0, 0($4)", "jr $31",
        "daddiu $29, $29, 80", ".L8cd24_3:", "bgez $5, .L8cd24_0", "negu $6, $6", "dnegu $5, $5", "addiu $24, $0, 45", "addiu $25, $0, 1",
        "daddu $4, $4, $25", "beq $0, $0, .L8cd24_0", "sb $24, -1($4)", ".set at", ".set reorder"
    )
}

/// Calls `fn_8cd24` and returns.
#[unsafe(export_name = "rb_fn_8cdd0")]
#[unsafe(link_section = ".text.fn_8cdd0")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_int_to_text() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -16", "sd $31, 0($29)", "jal fn_8cd24", "sll $0, $0, 0x0", "ld $31, 0($29)",
        "jr $31", "daddiu $29, $29, 16", ".set at", ".set reorder"
    )
}

/// `(sink, text, width, max, pad)`: sends `text` (at most `max` bytes) through `sink`, padded with `pad` to `width` on the left, or on the right for a negative width.
#[unsafe(export_name = "rb_fn_8cdec")]
#[unsafe(link_section = ".text.fn_8cdec")]
#[unsafe(naked)]
pub unsafe extern "C" fn pad_field() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -112", "sd $17, 16($29)", "or $17, $4, $0", "sd $19, 0($29)", "or $19, $5, $0",
        "sd $21, 24($29)", "or $21, $6, $0", "sd $20, 8($29)", "or $20, $8, $0", "sd $18, 32($29)", "sd $22, 40($29)",
        "beq $5, $0, .L8cdec_10", "sd $31, 48($29)", ".L8cdec_0:", "blez $7, .L8cdec_11", "sd $16, 56($29)", "daddu $4, $7, $19",
        "or $10, $19, $0", "or $16, $0, $0", ".L8cdec_1:", "addiu $2, $0, 1", "lbu $1, 0($10)", "beq $1, $0, .L8cdec_2",
        "daddu $10, $10, $2", "bne $10, $4, .L8cdec_1", "addiu $16, $16, 1", ".L8cdec_2:", "blez $21, .L8cdec_4", "or $22, $16, $0",
        "subu $4, $21, $16", "addiu $16, $4, -1", "bltz $16, .L8cdec_5", "addiu $3, $22, -1", "addiu $18, $0, -1", ".L8cdec_3:",
        "jalr $17", "or $4, $20, $0", "addiu $16, $16, -1", "bne $16, $18, .L8cdec_3", "sll $0, $0, 0x0", ".L8cdec_4:",
        "addiu $3, $22, -1", ".L8cdec_5:", "bltz $3, .L8cdec_7", "or $16, $3, $0", "addiu $18, $0, -1", "addiu $4, $0, 1", ".L8cdec_6:",
        "daddu $19, $19, $4", "jalr $17", "lbu $4, -1($19)", "addiu $16, $16, -1", "bne $16, $18, .L8cdec_6", "addiu $4, $0, 1",
        ".L8cdec_7:", "bgez $21, .L8cdec_9", "addu $4, $22, $21", "addiu $18, $0, -1", "subu $5, $18, $4", "bltz $5, .L8cdec_9",
        "or $16, $5, $0", ".L8cdec_8:", "jalr $17", "or $4, $20, $0", "addiu $16, $16, -1", "bne $16, $18, .L8cdec_8", "sll $0, $0, 0x0",
        ".L8cdec_9:", "ld $18, 32($29)", "ld $19, 0($29)", "ld $22, 40($29)", "ld $20, 8($29)", "ld $16, 56($29)", "ld $31, 48($29)",
        "ld $17, 16($29)", "ld $21, 24($29)", "jr $31", "daddiu $29, $29, 112", ".L8cdec_10:", "addiu $25, $0, 6304", "addiu $24, $0, 0",
        "lui $19, 0x0", "daddu $19, $19, $24", "lui $24, 0x9fca", "daddu $24, $24, $25", "dsll32 $19, $19, 0x0", "dadd $19, $19, $24",
        "addiu $24, $0, 1200", "beq $0, $0, .L8cdec_0", "daddu $19, $19, $24", ".L8cdec_11:", "jal fn_8f98c", "or $4, $19, $0",
        "beq $0, $0, .L8cdec_2", "sll $16, $2, 0x0", ".set at", ".set reorder"
    )
}

/// Compares two strings ignoring case (`fn_8df90` on each byte): the difference of the first unequal pair, else 0.
#[unsafe(export_name = "rb_fn_8dfd0")]
#[unsafe(link_section = ".text.fn_8dfd0")]
#[unsafe(naked)]
pub unsafe extern "C" fn str_casecmp() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -32", "sd $17, 16($29)", "or $17, $4, $0", "lbu $4, 0($4)", "sd $18, 24($29)",
        "sd $31, 8($29)", "sd $16, 0($29)", "addiu $16, $0, 1", "jal fn_8df90", "daddu $16, $5, $16", "or $18, $2, $0", "jal fn_8df90",
        "lbu $4, -1($16)", "bne $18, $2, .L8dfd0_1", "sll $0, $0, 0x0", "addiu $25, $0, 1", ".L8dfd0_0:", "daddu $17, $17, $25",
        "lbu $24, -1($17)", "beq $24, $0, .L8dfd0_3", "sll $0, $0, 0x0", "lbu $4, 0($17)", "addiu $1, $0, 1", "jal fn_8df90",
        "daddu $16, $16, $1", "or $18, $2, $0", "jal fn_8df90", "lbu $4, -1($16)", "beq $18, $2, .L8dfd0_0", "addiu $25, $0, 1",
        ".L8dfd0_1:", "jal fn_8df90", "lbu $4, 0($17)", "or $18, $2, $0", "jal fn_8df90", "lbu $4, -1($16)", "subu $6, $18, $2",
        ".L8dfd0_2:", "or $2, $6, $0", "ld $18, 24($29)", "ld $31, 8($29)", "ld $16, 0($29)", "ld $17, 16($29)", "jr $31",
        "daddiu $29, $29, 32", ".L8dfd0_3:", "beq $0, $0, .L8dfd0_2", "or $6, $0, $0", ".set at", ".set reorder"
    )
}

/// `(a, b, n)`: `fn_8dfd0` limited to `n` bytes; 0 once `n` is used up.
#[unsafe(export_name = "rb_fn_8e080")]
#[unsafe(link_section = ".text.fn_8e080")]
#[unsafe(naked)]
pub unsafe extern "C" fn str_ncasecmp() {
    naked_asm!(
        ".set noreorder", ".set noat", "daddiu $29, $29, -48", "sd $17, 16($29)", "or $17, $4, $0", "sd $16, 8($29)", "or $16, $5, $0",
        "sd $18, 0($29)", "or $18, $6, $0", "sd $19, 24($29)", "beq $0, $0, .L8e080_7", "sd $31, 32($29)", ".L8e080_0:",
        "daddu $17, $17, $2", "lbu $1, -1($17)", "beq $1, $0, .L8e080_6", "addiu $18, $18, -1", ".L8e080_1:", "bltz $18, .L8e080_2",
        "sll $0, $0, 0x0", "lbu $4, 0($17)", "addiu $3, $0, 1", "jal fn_8df90", "daddu $16, $16, $3", "or $19, $2, $0", "jal fn_8df90",
        "lbu $4, -1($16)", "beq $19, $2, .L8e080_0", "addiu $2, $0, 1", "bgez $18, .L8e080_3", "sll $0, $0, 0x0", ".L8e080_2:",
        "beq $0, $0, .L8e080_4", "or $4, $0, $0", ".L8e080_3:", "jal fn_8df90", "lbu $4, 0($17)", "or $19, $2, $0", "jal fn_8df90",
        "lbu $4, -1($16)", "subu $4, $19, $2", ".L8e080_4:", "or $2, $4, $0", ".L8e080_5:", "ld $18, 0($29)", "ld $19, 24($29)",
        "ld $31, 32($29)", "ld $16, 8($29)", "ld $17, 16($29)", "jr $31", "daddiu $29, $29, 48", ".L8e080_6:", "beq $0, $0, .L8e080_5",
        "or $2, $0, $0", ".L8e080_7:", "addiu $18, $18, -1", "beq $0, $0, .L8e080_1", "sll $0, $0, 0x0", ".set at", ".set reorder"
    )
}
