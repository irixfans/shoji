//! Rev E work package c: the 3 functions of `pk_c.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

unsafe extern "C" {
    fn fn_0f070();
    fn fn_0ebf4(size: u32, step: u32);
    fn fn_0ec24(size: u32, step: u32);
    fn fn_0ec54(size: u32, step: u32);
    fn fn_4b714(a0: u32, a1: u32, buf: u32);
    fn fn_4662c(a0: u32, entry: u32) -> u32;
    fn fn_0b6f4() -> u32;
    fn fn_0b6dc() -> u32;
    fn fn_0195c() -> u32;
}

/// For each 128-byte line of `[addr, addr + len)`: loads it, loads its alias `line ^ 0x400000` (or-ed with `0x88000000` when below it) and runs cache op `0x13` there.
#[unsafe(export_name = "rb_fn_0eb9c")]
#[unsafe(link_section = ".text.fn_0eb9c")]
#[unsafe(naked)]
pub unsafe extern "C" fn scache_invalidate_range(_addr: u32, _len: u32) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "move $t0, $a0",
        "move $t5, $a1",
        "addu $t5, $t5, $t0",
        "li $at, -128",
        "and $t0, $t0, $at",
        "1:",
        "lw $zero, 0($t0)",
        "lui $t1, 0x40",
        "xor $t1, $t1, $t0",
        "lui $t2, 0x8800",
        "sltu $at, $t1, $t2",
        "beqz $at, 2f",
        "nop",
        "lui $at, 0x8800",
        "or $t1, $t1, $at",
        "2:",
        "lw $zero, 0($t1)",
        "cache 0x13, 0($t1)",
        "addiu $t0, $t0, 128",
        "sltu $at, $t0, $t5",
        "bnez $at, 1b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Like the instruction and data cache tag clears, with cache op `0xb`; returns at once when Config bit 17 is set.
#[unsafe(export_name = "rb_fn_0ec54")]
#[unsafe(link_section = ".text.fn_0ec54")]
#[unsafe(naked)]
pub unsafe extern "C" fn scache_clear_tags(_size: u32, _step: u32) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mfc0 $t0, $16",
        "nop",
        "nop",
        "lui $at, 0x2",
        "and $t0, $t0, $at",
        "beqz $t0, 1f",
        "nop",
        "jr $ra",
        "nop",
        "1:",
        "mtc0 $zero, $28",
        "mtc0 $zero, $29",
        "lui $t0, 0x8800",
        "addu $a0, $a0, $t0",
        "nop",
        "2:",
        "cache 0xb, 0($t0)",
        "addu $t0, $t0, $a1",
        "sltu $at, $t0, $a0",
        "bnez $at, 2b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Returns 0 when the flag word at `0xa8741338` is set. Otherwise reads the low byte of `0xbfbe0000` up to 1,000,000 more times; if it ever changes, sets the flag and returns 0, else returns 1.
#[unsafe(export_name = "rb_fn_0e124")]
#[unsafe(link_section = ".text.fn_0e124")]
#[unsafe(naked)]
pub unsafe extern "C" fn rtc_stuck() -> u32 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t6, 0xa874",
        "lw $t6, 4920($t6)",
        "lui $a2, 0xbfbe",
        "beqz $t6, 1f",
        "lui $a0, 0xf",
        "jr $ra",
        "move $v0, $zero",
        "1:",
        "lw $v1, 0($a2)",
        "ori $a0, $a0, 0x4240",
        "lui $v0, 0xf",
        "ori $v0, $v0, 0x423f",
        "beqz $a0, 4f",
        "andi $t7, $v1, 0xff",
        "move $a1, $t7",
        "2:",
        "lw $t8, 0($a2)",
        "move $a0, $v0",
        "andi $t9, $t8, 0xff",
        "beq $a1, $t9, 3f",
        "li $t0, 1",
        "lui $at, 0xa874",
        "sw $t0, 4920($at)",
        "jr $ra",
        "move $v0, $zero",
        "3:",
        "bnez $v0, 2b",
        "addiu $v0, $v0, -1",
        "4:",
        "li $v0, 1",
        "jr $ra",
        "nop",
    )
}

const _: unsafe extern "C" fn() = fn_0f070;

const _: unsafe extern "C" fn(u32, u32) = fn_0ebf4;

const _: unsafe extern "C" fn(u32, u32) = fn_0ec24;

const _: unsafe extern "C" fn(u32, u32) = fn_0ec54;

const _: unsafe extern "C" fn(u32, u32, u32) = fn_4b714;

const _: unsafe extern "C" fn(u32, u32) -> u32 = fn_4662c;

const _: unsafe extern "C" fn() -> u32 = fn_0b6f4;

const _: unsafe extern "C" fn() -> u32 = fn_0b6dc;

const _: unsafe extern "C" fn() -> u32 = fn_0195c;
