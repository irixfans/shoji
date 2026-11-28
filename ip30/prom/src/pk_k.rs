//! Work package k: the first group of slice 3 (reset to the graphical "Running power-on diagnostics..." screen); see spec-ip30prom-k.md.
//! The leaf routines that fit are Rust; the ones that call, keep frames, wait on a counter or store to their own stack keep SGI's sequence.

use core::arch::naked_asm;

use crate::hw::{rd8, rd16, rd32, rd64, wr16, wr32, wr64};
use crate::mfc0;

/// The cached-alias window of RAM the PROM keeps its records in: `0xa800...` plus a physical address.
const WIN: u64 = 0xa800_0000_0000_0000;

/// Three empty routines.
#[unsafe(export_name = "rb_fn_3a4e4")]
#[unsafe(link_section = ".text.fn_3a4e4")]
#[inline(never)]
pub extern "C" fn nothing_3a4e4() {}

#[unsafe(export_name = "rb_fn_43e0c")]
#[unsafe(link_section = ".text.fn_43e0c")]
#[inline(never)]
pub extern "C" fn nothing_43e0c() {}

#[unsafe(export_name = "rb_fn_84bf8")]
#[unsafe(link_section = ".text.fn_84bf8")]
#[inline(never)]
pub extern "C" fn nothing_84bf8() {}

/// The CP0 Config register.
#[unsafe(export_name = "rb_fn_54024")]
#[unsafe(link_section = ".text.fn_54024")]
#[inline(never)]
pub extern "C" fn read_config() -> u64 {
    mfc0!("16")
}

/// `(p)`: sets bit 0 of the halfword at +26.
#[unsafe(export_name = "rb_fn_83210")]
#[unsafe(link_section = ".text.fn_83210")]
#[inline(never)]
pub unsafe extern "C" fn set_flag_26(p: u64) {
    unsafe { wr16(p + 26, rd16(p + 26) | 1) }
}

/// The address `0xa800_0000_2100_0000`.
#[unsafe(export_name = "rb_fn_34c94")]
#[unsafe(link_section = ".text.fn_34c94")]
#[inline(never)]
pub extern "C" fn window_2100_0000() -> u64 {
    WIN + 0x2100_0000
}

/// The addresses `0x9fc977 90` and `0x9fc97798` in the flash's data, 232 and 240 bytes into a table.
#[unsafe(export_name = "rb_fn_51a54")]
#[unsafe(link_section = ".text.fn_51a54")]
#[inline(never)]
pub extern "C" fn table_entry_e8() -> u64 {
    0xffff_ffff_9fc9_7790
}

#[unsafe(export_name = "rb_fn_51a74")]
#[unsafe(link_section = ".text.fn_51a74")]
#[inline(never)]
pub extern "C" fn table_entry_f0() -> u64 {
    0xffff_ffff_9fc9_7798
}

/// Sets word 34 (+136) of the record whose pointer is at `0xa800_0000_20f0_00d0` to 3.
#[unsafe(export_name = "rb_fn_351c8")]
#[unsafe(link_section = ".text.fn_351c8")]
#[inline(never)]
pub unsafe extern "C" fn set_record_136() {
    unsafe { wr32(rd64(WIN + 0x20f0_00d0) + 136, 3) }
}

/// Sets the word at +88 of that record to `0x4000_0001`.
#[unsafe(export_name = "rb_fn_3544c")]
#[unsafe(link_section = ".text.fn_3544c")]
#[inline(never)]
pub unsafe extern "C" fn set_record_88() {
    unsafe { wr32(rd64(WIN + 0x20f0_00d0) + 88, 0x4000_0001) }
}

/// Sets the words at +140 and +76 of that record to 2 and `0x0300_0000`.
#[unsafe(export_name = "rb_fn_35218")]
#[unsafe(link_section = ".text.fn_35218")]
#[inline(never)]
pub unsafe extern "C" fn set_record_140_76() {
    unsafe {
        let p = rd64(WIN + 0x20f0_00d0);
        wr32(p + 140, 2);
        wr32(p + 76, 0x0300_0000);
    }
}

/// `(v)`: stores `v` in the doubleword at `0xa800_0000_20f3_1900`.
#[unsafe(export_name = "rb_fn_8bf70")]
#[unsafe(link_section = ".text.fn_8bf70")]
#[inline(never)]
pub unsafe extern "C" fn store_global_1900(v: u64) {
    unsafe { wr64(WIN + 0x20f3_1900, v) }
}

/// The word at +68 of the record whose pointer is at `0xa800_0000_20f2_fb28`.
#[unsafe(export_name = "rb_fn_83828")]
#[unsafe(link_section = ".text.fn_83828")]
#[inline(never)]
pub unsafe extern "C" fn record_word_68() -> i32 {
    unsafe { rd32(rd64(WIN + 0x20f2_fb28) + 68) as i32 }
}

/// The word at +64 of the same record.
#[unsafe(export_name = "rb_fn_83854")]
#[unsafe(link_section = ".text.fn_83854")]
#[inline(never)]
pub unsafe extern "C" fn record_word_64() -> i32 {
    unsafe { rd32(rd64(WIN + 0x20f2_fb28) + 64) as i32 }
}

/// The CPU's revision word: `PRId`, read twice as SGI's does, but for part number 40 the low byte is kept and the field above it set to 0x23.
#[unsafe(export_name = "rb_fn_53fa4")]
#[unsafe(link_section = ".text.fn_53fa4")]
#[inline(never)]
pub extern "C" fn cpu_revision() -> u64 {
    let p = mfc0!("15");
    let q = mfc0!("15");
    if (q >> 8) & 0xff == 40 { (p & 0xff) | 0x2300 } else { p }
}

/// `(n)`: the number of set bits in the low 32 bits of `n`.
#[unsafe(export_name = "rb_fn_7fe34")]
#[unsafe(link_section = ".text.fn_7fe34")]
#[inline(never)]
pub extern "C" fn count_bits(n: u64) -> u64 {
    let mut x = n as u32;
    let mut c = 0;
    while x != 0 {
        c += (x & 1) as u64;
        x >>= 1;
    }
    c
}

/// `(key)`: the index of the first of two 88-byte records at `0xa800_0000_20f0_1b88` whose first doubleword is `key`, else -1.
#[unsafe(export_name = "rb_fn_4106c")]
#[unsafe(link_section = ".text.fn_4106c")]
#[inline(never)]
pub unsafe extern "C" fn find_record(key: u64) -> i64 {
    const P: u64 = WIN + 0x20f0_19e8 + 416;
    unsafe {
        if rd64(P) == key {
            return 0;
        }
        if rd64(P + 88) == key {
            return 1;
        }
    }
    -1
}

/// `(node)`: links `node` at the head of the list whose head is at `0xa800_0000_20f2_fb18` and clears its +16.
#[unsafe(export_name = "rb_fn_82f54")]
#[unsafe(link_section = ".text.fn_82f54")]
#[inline(never)]
pub unsafe extern "C" fn list_push(node: u64) {
    const HEAD: u64 = WIN + 0x20f2_fb18;
    unsafe {
        wr64(node + 8, HEAD);
        let next = rd64(HEAD);
        wr64(node, next);
        wr64(next + 8, node);
        wr64(HEAD, node);
        wr64(node + 16, 0);
    }
}

/// Calls `fn_812cc` with its own arguments and returns its result.
#[unsafe(export_name = "rb_fn_412f8")]
#[unsafe(link_section = ".text.fn_412f8")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_412f8() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_812cc",
        "nop",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls `fn_81570` with its own arguments and returns its result.
#[unsafe(export_name = "rb_fn_41314")]
#[unsafe(link_section = ".text.fn_41314")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_41314() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_81570",
        "nop",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// `(object)`: calls the function pointer at +48 of the object with the object and 1.
#[unsafe(export_name = "rb_fn_83798")]
#[unsafe(link_section = ".text.fn_83798")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_83798() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "or $at, $a0, $zero",
        "ld $at, 48($at)",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jalr $at",
        "addiu $a1, $zero, 1",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls `fn_61ed8(15)`, stores the result at +4 of a 24-byte buffer on its frame and passes the buffer to `fn_621e4`.
#[unsafe(export_name = "rb_fn_62368")]
#[unsafe(link_section = ".text.fn_62368")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_62368() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sd $ra, 24($sp)",
        "jal fn_61ed8",
        "addiu $a0, $zero, 15",
        "addiu $a1, $zero, 24",
        "daddiu $a0, $sp, 0",
        "jal fn_621e4",
        "sw $v0, 4($sp)",
        "ld $ra, 24($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
    )
}

/// `(record)`: clears the doublewords at +88 and +96 and the bytes and halfword at +108 to +111, sets the word at +104 to 2 and calls `fn_41fe4`.
#[unsafe(export_name = "rb_fn_430f4")]
#[unsafe(link_section = ".text.fn_430f4")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_430f4() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sd $zero, 88($a0)",
        "sd $zero, 96($a0)",
        "sb $zero, 108($a0)",
        "sb $zero, 109($a0)",
        "sh $zero, 110($a0)",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "addiu $v0, $zero, 2",
        "jal fn_41fe4",
        "sw $v0, 104($a0)",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls `fn_379e4(4, 0x9fc94688)`.
#[unsafe(export_name = "rb_fn_3a790")]
#[unsafe(link_section = ".text.fn_3a790")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_3a790() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $a0, $zero, 4",
        "lui $a1, 0x0",
        "lui $a2, 0x9fc9",
        "daddiu $a1, $a1, 0",
        "daddiu $a2, $a2, 17984",
        "dsll32 $a1, $a1, 0x0",
        "daddiu $sp, $sp, -16",
        "dadd $a1, $a1, $a2",
        "sd $ra, 0($sp)",
        "jal fn_379e4",
        "daddiu $a1, $a1, 72",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Spins until HEART's counter has advanced 125,000 ticks and returns the Count register's advance over that time.
#[unsafe(export_name = "rb_fn_58150")]
#[unsafe(link_section = ".text.fn_58150")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_58150() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a0, 0x1",
        "lui $12, 0xaff2",
        "ori $a0, $a0, 0xe848",
        "ld $a1, 0($12)",
        "mfc0 $v0, $9",
        "ld $a2, 0($12)",
        "1:",
        "mfc0 $v1, $9",
        "dsubu $a2, $a2, $a1",
        "slt $at, $a2, $a0",
        "bne $at, $zero, 1b",
        "ld $a2, 0($12)",
        "dsubu $v0, $v1, $v0",
        "dsll32 $v0, $v0, 0x0",
        "jr $ra",
        "dsrl32 $v0, $v0, 0x0",
    )
}

/// `(n)`: waits until HEART's counter has advanced by 12 times `n`.
#[unsafe(export_name = "rb_fn_392ec")]
#[unsafe(link_section = ".text.fn_392ec")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_392ec() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a2, 0xaff2",
        "sll $8, $a0, 0x2",
        "subu $8, $8, $a0",
        "ld $a3, 0($a2)",
        "ld $at, 0($a2)",
        "sll $8, $8, 0x2",
        "daddu $a3, $a3, $8",
        "sltu $at, $at, $a3",
        "beq $at, $zero, 2f",
        "nop",
        "1:",
        "ld $9, 0($a2)",
        "sltu $9, $9, $a3",
        "bne $9, $zero, 1b",
        "nop",
        "2:",
        "jr $ra",
        "nop",
    )
}

/// Calls `fn_53b14` on the block at `0xa800_0000_20f2_50d0` and returns its address.
#[unsafe(export_name = "rb_fn_4fdd4")]
#[unsafe(link_section = ".text.fn_4fdd4")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_4fdd4() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $s0, 8($sp)",
        "lui $s0, 0xa800",
        "lui $t8, 0x20f2",
        "daddiu $s0, $s0, 0",
        "daddiu $t8, $t8, 20672",
        "dsll32 $s0, $s0, 0x0",
        "dadd $s0, $s0, $t8",
        "sd $ra, 0($sp)",
        "jal fn_53b14",
        "daddiu $a0, $s0, 16",
        "ld $ra, 0($sp)",
        "daddiu $v0, $s0, 16",
        "ld $s0, 8($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Invalidates all 64 TLB entries: EntryLo zero, 16 KiB pages, EntryHi stepping by 32 KiB.
#[unsafe(export_name = "rb_fn_31e90")]
#[unsafe(link_section = ".text.fn_31e90")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_31e90() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dmtc0 $zero, $2",
        "dmtc0 $zero, $3",
        "or $v1, $zero, $zero",
        "addiu $v0, $zero, 24576",
        "mtc0 $v0, $5",
        "mtc0 $zero, $21",
        "ori $a0, $zero, 0x8000",
        "addiu $v0, $zero, 63",
        "1:",
        "dmtc0 $v1, $10",
        "mtc0 $v0, $0",
        "nop",
        "tlbwi",
        "daddu $v1, $v1, $a0",
        "bne $v0, $zero, 1b",
        "addi $v0, $v0, -1",
        "jr $ra",
        "nop",
    )
}

/// `(a0)`: calls `fn_81770(a0, n + 1)` where `n` is the doubleword at +40 of the record at `0xa800_0000_20f2_fae8`, truncated to 32 bits.
#[unsafe(export_name = "rb_fn_81880")]
#[unsafe(link_section = ".text.fn_81880")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_81880() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "addiu $a3, $zero, -1304",
        "addiu $a2, $zero, 0",
        "lui $a1, 0xa800",
        "daddu $a1, $a1, $a2",
        "lui $a2, 0x20f3",
        "daddu $a2, $a2, $a3",
        "dsll32 $a1, $a1, 0x0",
        "dadd $a1, $a1, $a2",
        "ld $a1, 40($a1)",
        "sd $ra, 0($sp)",
        "addiu $a2, $zero, 1",
        "daddu $a1, $a1, $a2",
        "jal fn_81770",
        "sll $a1, $a1, 0x0",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// `(count, size)`: allocates `count * size` bytes with `fn_812cc` and, when that gives a block, clears it with `fn_87f08`; returns the block.
#[unsafe(export_name = "rb_fn_81720")]
#[unsafe(link_section = ".text.fn_81720")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_81720() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dmultu $a0, $a1",
        "daddiu $sp, $sp, -32",
        "sd $s0, 16($sp)",
        "sd $ra, 8($sp)",
        "mflo $a0",
        "jal fn_812cc",
        "sd $a0, 0($sp)",
        "bne $v0, $zero, 2f",
        "or $s0, $v0, $zero",
        "ld $ra, 8($sp)",
        "1:",
        "or $v0, $s0, $zero",
        "ld $s0, 16($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
        "2:",
        "ld $a1, 0($sp)",
        "or $a0, $v0, $zero",
        "jal fn_87f08",
        "sll $a1, $a1, 0x0",
        "beq $zero, $zero, 1b",
        "ld $ra, 8($sp)",
    )
}

/// `(record, out1, out2)`: stores the word at +4 in `*out1` and a halfword in `*out2`: 1024 when flag 0x10 is set, else the word at +8, divided by the word at +64 when flag 4 is set and that is non-zero.
#[unsafe(export_name = "rb_fn_64028")]
#[unsafe(link_section = ".text.fn_64028")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_64028() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lw $8, 0($a0)",
        "andi $at, $8, 0x10",
        "beq $at, $zero, 2f",
        "andi $v1, $8, 0x4",
        "addiu $8, $zero, 1024",
        "1:",
        "lw $v0, 4($a0)",
        "sh $v0, 0($a1)",
        "jr $ra",
        "sh $8, 0($a2)",
        "2:",
        "lw $9, 64($a0)",
        "beq $9, $zero, 3f",
        "nop",
        "beq $v1, $zero, 4f",
        "nop",
        "3:",
        "beq $zero, $zero, 1b",
        "lw $8, 8($a0)",
        "4:",
        "lw $a3, 8($a0)",
        "divu $zero, $a3, $9",
        "mflo $8",
        "beq $zero, $zero, 1b",
        "teq $9, $zero, 0x7",
    )
}

/// `(buffer, length)`: reverses the bytes of each of the first `length / 4` words of the buffer in place, through a stack temporary.
#[unsafe(export_name = "rb_fn_44298")]
#[unsafe(link_section = ".text.fn_44298")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_44298() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $8, $a1, 3",
        "slt $9, $a1, $zero",
        ".word 0x00a9400a",
        "sra $8, $8, 0x2",
        "daddiu $sp, $sp, -16",
        "or $a3, $a0, $zero",
        "blez $8, 2f",
        "or $a1, $zero, $zero",
        "1:",
        "lw $13, 0($a3)",
        "sw $13, 0($sp)",
        "srl $13, $13, 0x18",
        "sb $13, 3($a3)",
        "lbu $12, 1($sp)",
        "sb $12, 2($a3)",
        "lbu $11, 2($sp)",
        "addiu $a1, $a1, 1",
        "sb $11, 1($a3)",
        "daddiu $a3, $a3, 4",
        "lbu $10, 3($sp)",
        "bne $8, $a1, 1b",
        "sb $10, -4($a3)",
        "2:",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls `fn_812cc`; when that gives null it reports through `fn_80528` and returns null.
#[unsafe(export_name = "rb_fn_833d8")]
#[unsafe(link_section = ".text.fn_833d8")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_833d8() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_812cc",
        "sd $fp, 8($sp)",
        "beq $v0, $zero, 2f",
        "or $fp, $v0, $zero",
        "ld $ra, 0($sp)",
        "1:",
        "or $v0, $fp, $zero",
        "ld $fp, 8($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "2:",
        "addiu $a2, $zero, 3248",
        "addiu $a1, $zero, 0",
        "lui $a0, 0x0",
        "daddu $a0, $a0, $a1",
        "lui $a1, 0x9fca",
        "daddu $a1, $a1, $a2",
        "dsll32 $a0, $a0, 0x0",
        "dadd $a0, $a0, $a1",
        "addiu $a1, $zero, 32",
        "jal fn_80528",
        "daddu $a0, $a0, $a1",
        "beq $zero, $zero, 1b",
        "ld $ra, 0($sp)",
    )
}

/// `(address)`: -1 when `fn_3b3d0` fails or when its type byte is 2 and the address is `0x9000_0000_1900_0000`, else 0.
#[unsafe(export_name = "rb_fn_3a6d0")]
#[unsafe(link_section = ".text.fn_3a6d0")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_3a6d0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -224",
        "sd $a0, 216($sp)",
        "sd $ra, 208($sp)",
        "jal fn_3b3d0",
        "daddiu $a1, $sp, 0",
        "bltz $v0, 3f",
        "ld $ra, 208($sp)",
        "lbu $at, 43($sp)",
        "addiu $v0, $zero, 2",
        "bne $at, $v0, 2f",
        "or $v0, $zero, $zero",
        "lui $a0, 0x9000",
        "ld $v1, 216($sp)",
        "lui $a1, 0x1900",
        "dsll32 $a0, $a0, 0x0",
        "or $a0, $a0, $a1",
        "bne $v1, $a0, 1f",
        "addiu $v0, $zero, -1",
        "beq $zero, $zero, 2f",
        "nop",
        "1:",
        "or $v0, $zero, $zero",
        "2:",
        "jr $ra",
        "daddiu $sp, $sp, 224",
        "3:",
        "beq $zero, $zero, 2b",
        "addiu $v0, $zero, -1",
    )
}

/// `(table, row)`: from the slot after the one remembered at +136 of the row, takes the first of slots 1 to 7 whose doubleword at +200 is zero, remembers it and returns `row * 8 + slot`; 0 when none is free.
#[unsafe(export_name = "rb_fn_447ec")]
#[unsafe(link_section = ".text.fn_447ec")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_447ec() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dsll $11, $a1, 0x2",
        "daddu $11, $a0, $11",
        "lw $9, 136($11)",
        "addiu $10, $zero, 1",
        "dsll $v0, $a1, 0x3",
        "or $8, $9, $zero",
        "addiu $13, $zero, 7",
        "1:",
        "addiu $8, $8, 1",
        "slt $13, $13, $8",
        ".word 0x014d400b",
        "daddu $12, $8, $v0",
        "dsll $12, $12, 0x3",
        "daddu $12, $a0, $12",
        "ld $12, 200($12)",
        "beq $12, $zero, 2f",
        "nop",
        "bne $9, $8, 1b",
        "addiu $13, $zero, 7",
        "or $v0, $zero, $zero",
        "jr $ra",
        "nop",
        "2:",
        "sll $v0, $a1, 0x3",
        "sw $8, 136($11)",
        "jr $ra",
        "or $v0, $8, $v0",
    )
}

/// Reads a variable with `fn_86034`; 0 when its first byte is `v`, else whether `fn_4d298` gives non-zero.
#[unsafe(export_name = "rb_fn_6df08")]
#[unsafe(link_section = ".text.fn_6df08")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_6df08() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a0, 0x0",
        "lui $a1, 0x9fca",
        "daddiu $a0, $a0, 0",
        "daddiu $a1, $a1, -9784",
        "dsll32 $a0, $a0, 0x0",
        "daddiu $sp, $sp, -16",
        "dadd $a0, $a0, $a1",
        "sd $ra, 0($sp)",
        "jal fn_86034",
        "daddiu $a0, $a0, 8",
        "beq $v0, $zero, 1f",
        "addiu $a2, $zero, 118",
        "lbu $a1, 0($v0)",
        "beq $a1, $a2, 2f",
        "or $v0, $zero, $zero",
        "1:",
        "jal fn_4d298",
        "nop",
        "beq $v0, $zero, 2f",
        "or $v0, $zero, $zero",
        "beq $zero, $zero, 2f",
        "addiu $v0, $zero, 1",
        "or $v0, $zero, $zero",
        "2:",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// `(unused, index)`: the word at +24 of the 88-byte record for `index`; when that is zero, whether `fn_3ab10(index)` is non-zero.
#[unsafe(export_name = "rb_fn_3b368")]
#[unsafe(link_section = ".text.fn_3b368")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_3b368() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0x20f0",
        "dsll $v0, $a1, 0x2",
        "lui $at, 0xa800",
        "dsubu $v0, $v0, $a1",
        "daddiu $at, $at, 0",
        "dsll $v0, $v0, 0x2",
        "daddiu $v1, $v1, 6632",
        "dsll32 $at, $at, 0x0",
        "dadd $at, $at, $v1",
        "dsubu $v0, $v0, $a1",
        "dsll $v0, $v0, 0x3",
        "daddiu $at, $at, 416",
        "daddu $at, $at, $v0",
        "lw $at, 24($at)",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "beq $at, $zero, 2f",
        "or $8, $at, $zero",
        "1:",
        "or $v0, $8, $zero",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "2:",
        "jal fn_3ab10",
        "or $a0, $a1, $zero",
        "ld $ra, 0($sp)",
        "beq $zero, $zero, 1b",
        "sltu $8, $zero, $v0",
    )
}

/// Clears bits 9:8 of HEART's register at `0xaff0_0040`.
#[unsafe(export_name = "rb_fn_3b7d0")]
#[unsafe(link_section = ".text.fn_3b7d0")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_3b7d0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v0, 0xaff0",
        "ld $at, 64($v0)",
        "addiu $v1, $zero, -769",
        "and $at, $at, $v1",
        "jr $ra",
        "sd $at, 64($v0)",
    )
}

/// `(base)`: writes eight words at `base + 0x61008` to `base + 0x61048`, one at `base + 0x11088` and one at `base + 0x60008`.
#[unsafe(export_name = "rb_fn_3b9d4")]
#[unsafe(link_section = ".text.fn_3b9d4")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_3b9d4() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v0, 0x6",
        "daddu $v0, $a0, $v0",
        "addiu $a1, $zero, 4232",
        "sw $a1, 4104($v0)",
        "addiu $a3, $zero, 8458",
        "sw $a3, 4160($v0)",
        "addiu $a3, $zero, 4240",
        "sw $a3, 4168($v0)",
        "addiu $8, $zero, 4236",
        "sw $8, 4136($v0)",
        "sw $8, 4128($v0)",
        "sw $8, 4120($v0)",
        "lui $a2, 0x1",
        "addiu $9, $zero, 4228",
        "sw $9, 4144($v0)",
        "ori $a2, $a2, 0x1088",
        "addiu $10, $zero, 12684",
        "sw $10, 4152($v0)",
        "daddu $a0, $a2, $a0",
        "addiu $v1, $zero, 1679",
        "sw $v1, 0($a0)",
        "addiu $at, $zero, 2",
        "jr $ra",
        "sw $at, 8($v0)",
    )
}

/// `(a, b, c)`: stores `b` and, at +4, `c` (plus 256 when the byte at +8 is set) in the block at `0xa800_0000_20f2_e0d0`.
#[unsafe(export_name = "rb_fn_78ea0")]
#[unsafe(link_section = ".text.fn_78ea0")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_78ea0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a3, 0xa800",
        "lui $8, 0x20f3",
        "daddiu $a3, $a3, 0",
        "daddiu $8, $8, -7984",
        "dsll32 $a3, $a3, 0x0",
        "dadd $a3, $a3, $8",
        "lbu $at, 8($a3)",
        "beq $at, $zero, 1f",
        "nop",
        "addiu $a2, $a2, 256",
        "1:",
        "sw $a2, 4($a3)",
        "jr $ra",
        "sw $a1, 0($a3)",
    )
}

