//! Work package k: the next 45 small routines of slice 2 (docs/research/specs/spec-ip24prom-k.md).
//! Rust only where it keeps SGI's call offsets and frame words (ip22/prom/README.md); the rest is SGI's own instructions in `naked_asm`.

use core::arch::naked_asm;

use crate::hw::{rd32, rd8, wr32, wr8};

unsafe extern "C" {
    fn fn_0ae68(n: u32) -> u32;
}

/// `(n, v)`: 7 when `n` is not from 1 to 19; else returns the word at `0xa8741880 + 4 * n` after replacing it with `0x9fc15b04` (`v` is 0), `0x9fc15b24` (`v` is 1) or `v`.
#[unsafe(export_name = "rb_fn_15aa0")]
#[unsafe(link_section = ".text.fn_15aa0")]
#[inline(never)]
pub unsafe extern "C" fn replace_slot(n: u32, v: u32) -> u32 {
    if (n as i32) <= 0 || (n as i32) >= 20 {
        return 7;
    }
    let a = 0xa874_1880 + 4 * n;
    let old = unsafe { rd32(a) };
    let new = match v {
        0 => 0x9fc1_5b04,
        1 => 0x9fc1_5b24,
        _ => v,
    };
    unsafe { wr32(a, new) };
    old
}

/// `(p)`: for `i` from 0 to 7 writes byte 0 through the pointer at `p + 328`, byte `i` through the one at `p + 332`, byte 0 through the first again and reads back the byte at the second; returns 0 at the first read that is not `i`, else 1.
#[unsafe(export_name = "rb_fn_1c044")]
#[unsafe(link_section = ".text.fn_1c044")]
#[inline(never)]
pub unsafe extern "C" fn probe_register_pairs(p: u32) -> u32 {
    let mut i = 0;
    while i < 8 {
        unsafe {
            wr8(rd32(p + 328), 0);
            wr8(rd32(p + 332), i as u8);
            wr8(rd32(p + 328), 0);
            if rd8(rd32(p + 332)) as u32 != i {
                return 0;
            }
        }
        i += 1;
    }
    1
}

/// `(p)`: counts the nonzero words `e` among the eight words at `p + 32 * i + 20` of each group `i` below 8 other than the byte at `0xa8742108 + p[3]`, that differ from the word at `p + 12` and have bit 0 of the byte at `e + 33` set.
#[unsafe(export_name = "rb_fn_1ce00")]
#[unsafe(link_section = ".text.fn_1ce00")]
#[inline(never)]
pub unsafe extern "C" fn count_live_entries(p: u32) -> u32 {
    let skip = unsafe { rd8(0xa874_2108 + rd8(p + 3) as u32) } as u32;
    let mut n = 0;
    let mut i = 0;
    while i < 8 {
        if i != skip {
            let mut j = 0;
            while j < 8 {
                unsafe {
                    let e = rd32(p + 32 * i + 20 + 4 * j);
                    if e != 0 && e != rd32(p + 12) && rd8(e + 33) & 1 != 0 {
                        n += 1;
                    }
                }
                j += 1;
            }
        }
        i += 1;
    }
    n
}

/// `(p)`: the string `0x9fc55050` when `p[0]` is not 4, 5 or 6; else the first word of the first 12-byte entry of the table at `0x9fc7f880` whose word at +8 equals `p[4]` (the table ends at a zero first word), or the string `0x9fc55054`.
#[unsafe(export_name = "rb_fn_44300")]
#[unsafe(link_section = ".text.fn_44300")]
#[inline(never)]
pub unsafe extern "C" fn name_for_record(p: u32) -> u32 {
    unsafe {
        let t = rd32(p);
        if t != 4 && t != 5 && t != 6 {
            return 0x9fc5_5050;
        }
        let mut e = 0x9fc7_f880;
        if rd32(e) != 0 {
            let k = rd32(p + 4);
            loop {
                if rd32(e + 8) == k {
                    return rd32(e);
                }
                e += 12;
                if rd32(e) == 0 {
                    break;
                }
            }
        }
        0x9fc5_5054
    }
}

/// `(a, b, n)`: 0 when the strings match up to a NUL or `n` bytes, else the first differing byte of `a` minus that of `b`.
#[unsafe(export_name = "rb_fn_44a50")]
#[unsafe(link_section = ".text.fn_44a50")]
#[inline(never)]
pub unsafe extern "C" fn strncmp(a: u32, b: u32, n: i32) -> i32 {
    let mut i = 0;
    while (i as i32) < n {
        let (x, y) = unsafe { (rd8(a + i), rd8(b + i)) };
        if x != y {
            return x as i32 - y as i32;
        }
        if x == 0 {
            return 0;
        }
        i += 1;
    }
    0
}

/// `(a)`: 0 when bit 13 of `r = 0x0ae68(a)` is clear, else `(256 + (r & 0x1f00))` shifted left by 14, or by 16 when the word at `0xa8740d80` is 5 or more.
#[unsafe(export_name = "rb_fn_0aea4")]
#[unsafe(link_section = ".text.fn_0aea4")]
#[inline(never)]
pub unsafe extern "C" fn bank_size(a: u32) -> u32 {
    let r = unsafe { fn_0ae68(a) };
    if r & 0x2000 == 0 {
        return 0;
    }
    let k = unsafe { rd32(0xa874_0d80) };
    ((r & 0x1f00) + 256) << if k < 5 { 14 } else { 16 }
}

/// Starts with two `nop`s. When bit 15 of the word at `0xbfbd8020` is clear, calls `0x2c284(a0, 0x9fc558f0, 0)` and stores the word's low 16 bits at +16 of the record it returns; when it returns 0, `0x0bee8(0x9fc4b0d8)` is called first and the store goes to address 16. SGI's instructions: the halfword is kept in a frame halfword across the calls.
#[unsafe(export_name = "rb_fn_02ce8")]
#[unsafe(link_section = ".text.fn_02ce8")]
#[unsafe(naked)]
pub unsafe extern "C" fn store_report_word() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "nop",
        "nop",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "lui $t6, 0xbfbe",
        "lw $v1, -32736($t6)",
        "lui $a1, 0x9fc5",
        "andi $t7, $v1, 0xffff",
        "andi $t8, $t7, 0x8000",
        "bne $t8, $zero, 2f",
        "addiu $a1, $a1, 22768",
        "or $a2, $zero, $zero",
        "jal fn_2c284",
        "sh $t7, 26($sp)",
        "lhu $v1, 26($sp)",
        "bne $v0, $zero, 1f",
        "or $a1, $v0, $zero",
        "lui $a0, 0x9fc5",
        "addiu $a0, $a0, -20264",
        "sh $v1, 26($sp)",
        "jal fn_0bee8",
        "sw $v0, 32($sp)",
        "lhu $v1, 26($sp)",
        "lw $a1, 32($sp)",
        "nop",
        "1:",
        "sw $v1, 16($a1)",
        "2:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// Calls `0x063c0(4, w)` and `0x063c0(4, 0x9fc4bd1c)` with `w` the word at `0x9fc6dcc8`; when the word at `0x9fc556d0` is 1, bit 5 of the word at `0xa8740d54` is set and the word at `0xa8740d50` is 252 calls `0x09a58(w)` and returns 1; else calls `0x09a98()` and returns 0. SGI's instructions: the calls sit where SGI's do.
#[unsafe(export_name = "rb_fn_08378")]
#[unsafe(link_section = ".text.fn_08378")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_063c0_twice() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "lui $a1, 0x9fc7",
        "sw $ra, 20($sp)",
        "lw $a1, -9016($a1)",
        "jal fn_063c0",
        "addiu $a0, $zero, 4",
        "lui $a1, 0x9fc5",
        "addiu $a1, $a1, -17124",
        "jal fn_063c0",
        "addiu $a0, $zero, 4",
        "lui $t6, 0x9fc5",
        "lw $t6, 22224($t6)",
        "addiu $at, $zero, 1",
        "bne $t6, $at, 1f",
        "nop",
        "lui $t7, 0xa874",
        "lw $t7, 3412($t7)",
        "nop",
        "andi $t8, $t7, 0x20",
        "beq $t8, $zero, 1f",
        "nop",
        "lui $t9, 0xa874",
        "lw $t9, 3408($t9)",
        "addiu $at, $zero, 252",
        "bne $t9, $at, 1f",
        "nop",
        "lui $a0, 0x9fc7",
        "lw $a0, -9016($a0)",
        "jal fn_09a58",
        "nop",
        "beq $zero, $zero, 2f",
        "addiu $v0, $zero, 1",
        "1:",
        "jal fn_09a98",
        "nop",
        "or $v0, $zero, $zero",
        "2:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// When `0x0afe4()` is not zero and `0x30fc0(0xa0080043, 1)` returns 0: sets bit 0 and clears bit 1 of the byte at `0xa0080061`, stores `0xb6` at `0xa0080043` and `0x93` at `0xa0080042`, calls `0x0ea90()` and `0x31120(1)`, stores 2 at `0xa0080042`, calls `0x0ea90()` and sets the word at `0xa8740db4` to 1. SGI's instructions: the byte stores sit in call delay slots.
#[unsafe(export_name = "rb_fn_0ad64")]
#[unsafe(link_section = ".text.fn_0ad64")]
#[unsafe(naked)]
pub unsafe extern "C" fn start_tone() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_0afe4",
        "nop",
        "beq $v0, $zero, 1f",
        "lui $a0, 0xa008",
        "ori $a0, $a0, 0x43",
        "jal fn_30fc0",
        "addiu $a1, $zero, 1",
        "bne $v0, $zero, 1f",
        "lui $v1, 0xa008",
        "ori $v1, $v1, 0x61",
        "lbu $v0, 0($v1)",
        "addiu $t0, $zero, 182",
        "ori $t7, $v0, 0x1",
        "andi $v0, $t7, 0xfffd",
        "sb $v0, 0($v1)",
        "lui $t1, 0xa008",
        "sb $t0, 67($t1)",
        "addiu $t2, $zero, 147",
        "lui $t3, 0xa008",
        "jal fn_0ea90",
        "sb $t2, 66($t3)",
        "jal fn_31120",
        "addiu $a0, $zero, 1",
        "addiu $t4, $zero, 2",
        "lui $t5, 0xa008",
        "jal fn_0ea90",
        "sb $t4, 66($t5)",
        "addiu $t6, $zero, 1",
        "lui $at, 0xa874",
        "sw $t6, 3508($at)",
        "1:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Returns the word at `0xa8740dbc` when it is not zero; else adds `0x0aea4(i)` for `i` from 0 to 3 into that word and returns it. SGI's instructions: `s0` to `s2` are saved and the word's address is kept in `s1`.
#[unsafe(export_name = "rb_fn_0bd00")]
#[unsafe(link_section = ".text.fn_0bd00")]
#[unsafe(naked)]
pub unsafe extern "C" fn total_memory() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -40",
        "sw $s1, 28($sp)",
        "lui $s1, 0xa874",
        "addiu $s1, $s1, 3516",
        "lw $v1, 0($s1)",
        "sw $ra, 36($sp)",
        "sw $s2, 32($sp)",
        "bne $v1, $zero, 2f",
        "sw $s0, 24($sp)",
        "or $s0, $zero, $zero",
        "addiu $s2, $zero, 4",
        "1:",
        "jal fn_0aea4",
        "or $a0, $s0, $zero",
        "lw $t6, 0($s1)",
        "addiu $s0, $s0, 1",
        "addu $t7, $t6, $v0",
        "bne $s0, $s2, 1b",
        "sw $t7, 0($s1)",
        "lui $v1, 0xa874",
        "lw $v1, 3516($v1)",
        "nop",
        "2:",
        "lw $ra, 36($sp)",
        "lw $s0, 24($sp)",
        "lw $s1, 28($sp)",
        "lw $s2, 32($sp)",
        "addiu $sp, $sp, 40",
        "jr $ra",
        "or $v0, $v1, $zero",
    )
}

/// Adds `0x0aea4(i)` for each `i` from 0 to 3 whose `0x0af00(i)` is below `0x20000000` and returns the sum. SGI's instructions: `s0` to `s3` are saved and the loop state is kept in them.
#[unsafe(export_name = "rb_fn_0bd70")]
#[unsafe(link_section = ".text.fn_0bd70")]
#[unsafe(naked)]
pub unsafe extern "C" fn sum_bank_sizes() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -40",
        "sw $s3, 32($sp)",
        "sw $s2, 28($sp)",
        "sw $s1, 24($sp)",
        "sw $s0, 20($sp)",
        "sw $ra, 36($sp)",
        "or $s1, $zero, $zero",
        "or $s0, $zero, $zero",
        "lui $s2, 0x2000",
        "addiu $s3, $zero, 4",
        "1:",
        "jal fn_0af00",
        "or $a0, $s0, $zero",
        "sltu $at, $v0, $s2",
        "beq $at, $zero, 2f",
        "nop",
        "jal fn_0aea4",
        "or $a0, $s0, $zero",
        "addu $s1, $s1, $v0",
        "2:",
        "addiu $s0, $s0, 1",
        "bne $s0, $s3, 1b",
        "nop",
        "lw $ra, 36($sp)",
        "or $v0, $s1, $zero",
        "lw $s1, 24($sp)",
        "lw $s0, 20($sp)",
        "lw $s2, 28($sp)",
        "lw $s3, 32($sp)",
        "jr $ra",
        "addiu $sp, $sp, 40",
    )
}

/// Calls `0x0bd70()` and `0x0bde4()`, then `0x3dc80(first, 0x10000000)`; with `n = (result + 4095) >> 12` calls `0x10e8c(second + 8192, n - 2, 3)` and `0x10e8c(0, 2, 3)`. SGI's instructions: both results are kept in frame words.
#[unsafe(export_name = "rb_fn_0be84")]
#[unsafe(link_section = ".text.fn_0be84")]
#[unsafe(naked)]
pub unsafe extern "C" fn map_memory() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -40",
        "sw $ra, 20($sp)",
        "jal fn_0bd70",
        "nop",
        "jal fn_0bde4",
        "sw $v0, 36($sp)",
        "lw $a0, 36($sp)",
        "sw $v0, 28($sp)",
        "jal fn_3dc80",
        "lui $a1, 0x1000",
        "lw $a0, 28($sp)",
        "addiu $a1, $v0, 4095",
        "srl $t6, $a1, 0xc",
        "addiu $a1, $t6, -2",
        "addiu $a2, $zero, 3",
        "jal fn_10e8c",
        "addiu $a0, $a0, 8192",
        "or $a0, $zero, $zero",
        "addiu $a1, $zero, 2",
        "jal fn_10e8c",
        "addiu $a2, $zero, 3",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 40",
        "jr $ra",
        "nop",
    )
}

/// Calls `0x0b028()`; reads the byte at `0xbfbd988b` when that is not zero, else at `0xbfbd900b`; when its bit 1 is set and either bit 1 of the word at `0xbfbd9850` is clear or `0x0afe4()` is not zero, calls `0x0bc4c()`. SGI's instructions: the address is built before the branch is resolved.
#[unsafe(export_name = "rb_fn_0c3c8")]
#[unsafe(link_section = ".text.fn_0c3c8")]
#[unsafe(naked)]
pub unsafe extern "C" fn report_console_status() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_0b028",
        "nop",
        "beq $v0, $zero, 1f",
        "lui $at, 0xa000",
        "lui $v1, 0x1fbd",
        "beq $zero, $zero, 2f",
        "ori $v1, $v1, 0x9880",
        "1:",
        "lui $v1, 0x1fbd",
        "ori $v1, $v1, 0x9000",
        "2:",
        "addiu $t6, $v1, 11",
        "or $t7, $t6, $at",
        "lbu $v0, 0($t7)",
        "lui $t9, 0xbfbe",
        "andi $t8, $v0, 0x2",
        "beq $t8, $zero, 4f",
        "lw $ra, 20($sp)",
        "lw $t0, -26544($t9)",
        "nop",
        "andi $t1, $t0, 0x2",
        "beq $t1, $zero, 3f",
        "nop",
        "jal fn_0afe4",
        "nop",
        "beq $v0, $zero, 4f",
        "lw $ra, 20($sp)",
        "3:",
        "jal fn_0bc4c",
        "nop",
        "lw $ra, 20($sp)",
        "4:",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Calls `0x0ce6c()`; returns 0 when that is 0, else 1 when the word at +4 of the record its word at +52 points to is 18, 20, 32, 33 or 35, and 0 for any other. SGI's instructions: the return address is reloaded in a delay slot.
#[unsafe(export_name = "rb_fn_0cef0")]
#[unsafe(link_section = ".text.fn_0cef0")]
#[unsafe(naked)]
pub unsafe extern "C" fn record_type_listed() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_0ce6c",
        "nop",
        "lw $ra, 20($sp)",
        "beq $v0, $zero, 2f",
        "nop",
        "lw $t6, 52($v0)",
        "addiu $at, $zero, 18",
        "lw $v1, 4($t6)",
        "nop",
        "beq $v1, $at, 1f",
        "addiu $at, $zero, 35",
        "beq $v1, $at, 1f",
        "addiu $at, $zero, 20",
        "beq $v1, $at, 1f",
        "addiu $at, $zero, 33",
        "beq $v1, $at, 1f",
        "addiu $at, $zero, 32",
        "bne $v1, $at, 3f",
        "or $v0, $zero, $zero",
        "1:",
        "beq $zero, $zero, 3f",
        "addiu $v0, $zero, 1",
        "2:",
        "or $v0, $zero, $zero",
        "3:",
        "jr $ra",
        "addiu $sp, $sp, 24",
    )
}

/// Through the pointer in the word at `0x9fc77b50`: stores 0 at +`0x15004` and +`0x17004` and 1 at +`0x15014`, calls `0x31120(15)`, then stores 0 at +`0x15014`. SGI's instructions: the pointer is read again before each store.
#[unsafe(export_name = "rb_fn_19fa0")]
#[unsafe(link_section = ".text.fn_19fa0")]
#[unsafe(naked)]
pub unsafe extern "C" fn pulse_controller_flags() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v0, 0x9fc7",
        "addiu $v0, $v0, 31568",
        "lw $t6, 0($v0)",
        "addiu $sp, $sp, -24",
        "lui $at, 0x1",
        "sw $ra, 20($sp)",
        "addu $at, $at, $t6",
        "sw $zero, 20484($at)",
        "lw $t7, 0($v0)",
        "lui $at, 0x1",
        "addu $at, $at, $t7",
        "sw $zero, 28676($at)",
        "lw $t9, 0($v0)",
        "lui $at, 0x1",
        "addiu $t8, $zero, 1",
        "addu $at, $at, $t9",
        "sw $t8, 20500($at)",
        "jal fn_31120",
        "addiu $a0, $zero, 15",
        "lui $v0, 0x9fc7",
        "addiu $v0, $v0, 31568",
        "lw $t0, 0($v0)",
        "lui $at, 0x1",
        "addu $at, $at, $t0",
        "sw $zero, 20500($at)",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a, b, c, d)`: clears ten bytes with `0x3df58`, sets the first to `%`, gets 8 bytes `r` from `0x43250` and calls `0x1c1f4(a & 0xff, b & 0xff, c & 0xff, &buf, 10, r, 8)`; then stores `r[0]` at `d + 24` and `r[4]` at `d + 20`, calls `0x432bc(r)` and returns 0. SGI's instructions: the arguments go to the caller's slots and the bytes are read from them.
#[unsafe(export_name = "rb_fn_1c164")]
#[unsafe(link_section = ".text.fn_1c164")]
#[unsafe(naked)]
pub unsafe extern "C" fn format_and_return_0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -56",
        "sw $ra, 36($sp)",
        "sw $a0, 56($sp)",
        "sw $a1, 60($sp)",
        "sw $a2, 64($sp)",
        "sw $a3, 68($sp)",
        "addiu $a1, $zero, 10",
        "jal fn_3df58",
        "addiu $a0, $sp, 40",
        "addiu $t6, $zero, 37",
        "sb $t6, 40($sp)",
        "jal fn_43250",
        "addiu $a0, $zero, 8",
        "lbu $a0, 59($sp)",
        "lbu $a1, 63($sp)",
        "lbu $a2, 67($sp)",
        "addiu $t7, $zero, 10",
        "addiu $t8, $zero, 8",
        "sw $v0, 52($sp)",
        "sw $t8, 24($sp)",
        "sw $t7, 16($sp)",
        "addiu $a3, $sp, 40",
        "jal fn_1c1f4",
        "sw $v0, 20($sp)",
        "lw $a0, 52($sp)",
        "lw $v1, 68($sp)",
        "lw $t9, 0($a0)",
        "nop",
        "sw $t9, 24($v1)",
        "lw $t0, 4($a0)",
        "jal fn_432bc",
        "sw $t0, 20($v1)",
        "lw $ra, 36($sp)",
        "addiu $sp, $sp, 56",
        "jr $ra",
        "or $v0, $zero, $zero",
    )
}

/// `(i)`: with `r` the 336-byte record `i` at the word `0xa8745af0` and `e` the word at `0xa8742120 + 4 * i`: when `e` is 0 and bit 7 of the byte the pointer at `r + 328` points to is set, sets bit 0 of the byte at `r` and calls `0x1e134(r)`. SGI's instructions: the byte is stored in the call's delay slot.
#[unsafe(export_name = "rb_fn_1c380")]
#[unsafe(link_section = ".text.fn_1c380")]
#[unsafe(naked)]
pub unsafe extern "C" fn flag_record_and_call() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sll $t6, $a0, 0x2",
        "addu $t6, $t6, $a0",
        "sll $t8, $a0, 0x2",
        "lui $t9, 0xa874",
        "sll $t6, $t6, 0x2",
        "lui $t7, 0xa874",
        "addu $t9, $t9, $t8",
        "lw $t7, 23280($t7)",
        "lw $t9, 8480($t9)",
        "addu $t6, $t6, $a0",
        "addiu $sp, $sp, -24",
        "sll $t6, $t6, 0x4",
        "sw $ra, 20($sp)",
        "bne $t9, $zero, 1f",
        "addu $a1, $t6, $t7",
        "lw $t0, 328($a1)",
        "nop",
        "lbu $t1, 0($t0)",
        "nop",
        "andi $t2, $t1, 0x80",
        "beq $t2, $zero, 2f",
        "lw $ra, 20($sp)",
        "lbu $t3, 0($a1)",
        "or $a0, $a1, $zero",
        "ori $t4, $t3, 0x1",
        "jal fn_1e134",
        "sb $t4, 0($a1)",
        "1:",
        "lw $ra, 20($sp)",
        "2:",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(p, q)`: calls `0x1d828(p, 0, 0x9fc4f488, 0, 0)` when `q` is 0; then stores 21 through the pointer at `p + 328` and `q[36]` through the one at `p + 332`, 15 and `q[31]`, then 24 and 8. SGI's instructions: `p` and `q` are kept in the caller's slots across the call.
#[unsafe(export_name = "rb_fn_1d9e4")]
#[unsafe(link_section = ".text.fn_1d9e4")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_register_pairs() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "bne $a1, $zero, 1f",
        "sw $ra, 28($sp)",
        "lui $a2, 0x9fc5",
        "addiu $a2, $a2, -2936",
        "or $a3, $zero, $zero",
        "sw $zero, 16($sp)",
        "sw $a0, 32($sp)",
        "jal fn_1d828",
        "sw $a1, 36($sp)",
        "lw $a0, 32($sp)",
        "lw $a1, 36($sp)",
        "nop",
        "1:",
        "lw $t7, 328($a0)",
        "addiu $t6, $zero, 21",
        "sb $t6, 0($t7)",
        "lw $t9, 332($a0)",
        "lbu $t8, 36($a1)",
        "addiu $t0, $zero, 15",
        "sb $t8, 0($t9)",
        "lw $t1, 328($a0)",
        "addiu $t4, $zero, 24",
        "sb $t0, 0($t1)",
        "lw $t3, 332($a0)",
        "lbu $t2, 31($a1)",
        "addiu $t6, $zero, 8",
        "sb $t2, 0($t3)",
        "lw $t5, 328($a0)",
        "nop",
        "sb $t4, 0($t5)",
        "lw $t7, 332($a0)",
        "nop",
        "sb $t6, 0($t7)",
        "lw $ra, 28($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: stores 20 at `p + 32` and returns 20 when `p[36]` is below 0 or not below the word at `0xa8742a18`; stores 7 and returns 7 when bit 12 of `p[44]` is set; else sets bit 3 of `p[44]`, calls `0x1f91c(p[36])` and `0x20440(p[36])` and returns 0. SGI's instructions: `p[36]` is kept in a frame word.
#[unsafe(export_name = "rb_fn_1fa5c")]
#[unsafe(link_section = ".text.fn_1fa5c")]
#[unsafe(naked)]
pub unsafe extern "C" fn start_channel() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "lw $a1, 36($a0)",
        "or $a2, $a0, $zero",
        "bltz $a1, 1f",
        "lui $t6, 0xa874",
        "lw $t6, 10776($t6)",
        "nop",
        "slt $at, $a1, $t6",
        "bne $at, $zero, 2f",
        "1:",
        "addiu $t7, $zero, 20",
        "sw $t7, 32($a2)",
        "beq $zero, $zero, 4f",
        "addiu $v0, $zero, 20",
        "2:",
        "lw $v0, 44($a2)",
        "or $a0, $a1, $zero",
        "andi $t8, $v0, 0x1000",
        "beq $t8, $zero, 3f",
        "ori $t0, $v0, 0x8",
        "addiu $t9, $zero, 7",
        "sw $t9, 32($a2)",
        "beq $zero, $zero, 4f",
        "addiu $v0, $zero, 7",
        "3:",
        "sw $t0, 44($a2)",
        "jal fn_1f91c",
        "sw $a1, 28($sp)",
        "lw $a0, 28($sp)",
        "jal fn_20440",
        "nop",
        "or $v0, $zero, $zero",
        "4:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: while `0x20024(p[36])` returns a nonzero `c`, calls `0x3164c(q, c & 0xff)` with `q = 0xa87421e4 + 1052 * p[36]`; then clears `p[32]`. SGI's instructions: `p` and `q` are kept in `s0` and `s1`.
#[unsafe(export_name = "rb_fn_1fc84")]
#[unsafe(link_section = ".text.fn_1fc84")]
#[unsafe(naked)]
pub unsafe extern "C" fn drain_ring() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $s0, 20($sp)",
        "or $s0, $a0, $zero",
        "sw $ra, 28($sp)",
        "sw $s1, 24($sp)",
        "lw $a0, 36($a0)",
        "lui $t8, 0xa874",
        "sll $t6, $a0, 0x5",
        "addu $t6, $t6, $a0",
        "sll $t6, $t6, 0x3",
        "subu $t6, $t6, $a0",
        "sll $t6, $t6, 0x2",
        "addiu $t7, $t6, 4",
        "addiu $t8, $t8, 8672",
        "jal fn_20024",
        "addu $s1, $t7, $t8",
        "beq $v0, $zero, 2f",
        "or $v1, $v0, $zero",
        "1:",
        "or $a0, $s1, $zero",
        "jal fn_3164c",
        "andi $a1, $v1, 0xff",
        "lw $a0, 36($s0)",
        "jal fn_20024",
        "nop",
        "bne $v0, $zero, 1b",
        "or $v1, $v0, $zero",
        "2:",
        "sw $zero, 32($s0)",
        "lw $ra, 28($sp)",
        "lw $s1, 24($sp)",
        "lw $s0, 20($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// `(p, q)`: when `q` is 0 calls `0x217ac(0, 244)` and stores 0 (bit 12 of `p[44]` set) or 1 in the word at `0xa8742e54` and `0xa8742a3c` in the words at `0xa8742a34` and `0xa8742a38`; else calls `0x217ac(1, 244)`; then sets bit 3 of `p[44]` and returns 0. SGI's instructions: `p` is kept in a frame word across the call.
#[unsafe(export_name = "rb_fn_209c4")]
#[unsafe(link_section = ".text.fn_209c4")]
#[unsafe(naked)]
pub unsafe extern "C" fn select_mode() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "bne $a1, $zero, 3f",
        "or $a2, $a0, $zero",
        "or $a0, $zero, $zero",
        "addiu $a1, $zero, 244",
        "jal fn_217ac",
        "sw $a2, 24($sp)",
        "lw $a2, 24($sp)",
        "lui $v0, 0xa874",
        "lw $t6, 44($a2)",
        "addiu $v0, $v0, 10800",
        "andi $t7, $t6, 0x1000",
        "beq $t7, $zero, 1f",
        "lui $t9, 0xa874",
        "lui $at, 0xa874",
        "beq $zero, $zero, 2f",
        "sw $zero, 11860($at)",
        "1:",
        "addiu $t8, $zero, 1",
        "lui $at, 0xa874",
        "sw $t8, 11860($at)",
        "2:",
        "addiu $t9, $t9, 10812",
        "sw $t9, 8($v0)",
        "beq $zero, $zero, 4f",
        "sw $t9, 4($v0)",
        "3:",
        "addiu $a0, $zero, 1",
        "addiu $a1, $zero, 244",
        "jal fn_217ac",
        "sw $a2, 24($sp)",
        "lw $a2, 24($sp)",
        "nop",
        "4:",
        "lw $t1, 44($a2)",
        "or $v0, $zero, $zero",
        "ori $t2, $t1, 0x8",
        "sw $t2, 44($a2)",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// Up to 20,834 times: calls `0x10ab8(2)`, reads the byte at `0xbfbd9847` and, when `status & 0x21` is not zero, calls `0x10ab8(4)`, reads the byte at `0xbfbd9843` and calls `0x10ab8(4)`; stops when bit 1 of the status is clear. Then calls `0x10ab8(2)`. SGI's instructions: `s0` to `s3` are saved and the addresses and count kept in them.
#[unsafe(export_name = "rb_fn_21718")]
#[unsafe(link_section = ".text.fn_21718")]
#[unsafe(naked)]
pub unsafe extern "C" fn wait_status_clear() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -40",
        "sw $s3, 32($sp)",
        "sw $s2, 28($sp)",
        "sw $s0, 20($sp)",
        "lui $s2, 0xbfbd",
        "lui $s3, 0xbfbd",
        "sw $ra, 36($sp)",
        "sw $s1, 24($sp)",
        "addiu $s0, $zero, 20834",
        "ori $s3, $s3, 0x9843",
        "ori $s2, $s2, 0x9847",
        "1:",
        "jal fn_10ab8",
        "addiu $a0, $zero, 2",
        "lbu $s1, 0($s2)",
        "nop",
        "andi $t6, $s1, 0x21",
        "beq $t6, $zero, 2f",
        "andi $t7, $s1, 0x2",
        "jal fn_10ab8",
        "addiu $a0, $zero, 4",
        "lbu $zero, 0($s3)",
        "jal fn_10ab8",
        "addiu $a0, $zero, 4",
        "andi $t7, $s1, 0x2",
        "2:",
        "beq $t7, $zero, 3f",
        "addiu $s0, $s0, -1",
        "bne $s0, $zero, 1b",
        "nop",
        "3:",
        "jal fn_10ab8",
        "addiu $a0, $zero, 2",
        "lw $ra, 36($sp)",
        "lw $s0, 20($sp)",
        "lw $s1, 24($sp)",
        "lw $s2, 28($sp)",
        "lw $s3, 32($sp)",
        "jr $ra",
        "addiu $sp, $sp, 40",
    )
}

/// Reads the word at `0xa8742f70`, calls `0x3bbf8(1)`; when that is not zero calls `0x0fc34(0x0bf24(), 0, 0xa8742f70)` and, when that returns 0 and the word read first was 0, calls `0x46180(5 * (x >> 3), 3 * (y >> 3))` with `x = 0x46b68()` and `y = 0x46b50()`. SGI's instructions: the word and `x` are kept in frame words.
#[unsafe(export_name = "rb_fn_21e54")]
#[unsafe(link_section = ".text.fn_21e54")]
#[unsafe(naked)]
pub unsafe extern "C" fn conditional_resize() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t6, 0xa874",
        "lw $t6, 12144($t6)",
        "addiu $sp, $sp, -40",
        "sw $ra, 20($sp)",
        "addiu $a0, $zero, 1",
        "jal fn_3bbf8",
        "sw $t6, 36($sp)",
        "beq $v0, $zero, 1f",
        "lw $ra, 20($sp)",
        "jal fn_0bf24",
        "nop",
        "lui $a2, 0xa874",
        "addiu $a2, $a2, 12144",
        "or $a0, $v0, $zero",
        "jal fn_0fc34",
        "or $a1, $zero, $zero",
        "bne $v0, $zero, 1f",
        "lw $ra, 20($sp)",
        "lw $t7, 36($sp)",
        "nop",
        "bne $t7, $zero, 1f",
        "lw $ra, 20($sp)",
        "jal fn_46b68",
        "nop",
        "jal fn_46b50",
        "sw $v0, 28($sp)",
        "lw $a0, 28($sp)",
        "sra $a1, $v0, 0x3",
        "sll $t0, $a1, 0x2",
        "sra $t8, $a0, 0x3",
        "sll $t9, $t8, 0x2",
        "subu $t0, $t0, $a1",
        "or $a1, $t0, $zero",
        "jal fn_46180",
        "addu $a0, $t9, $t8",
        "lw $ra, 20($sp)",
        "1:",
        "addiu $sp, $sp, 40",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: clears the word at `0xa8740dc0`, calls `0x22680(0x22000(p), word[p + 44], 4)`, stores the word at `0xa8740dc0` at `p + 32` and returns it, with 13 in place of 5. SGI's instructions: `p` is kept in the caller's first argument slot.
#[unsafe(export_name = "rb_fn_22024")]
#[unsafe(link_section = ".text.fn_22024")]
#[unsafe(naked)]
pub unsafe extern "C" fn run_22680_with_error() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "lui $at, 0xa874",
        "sw $zero, 3520($at)",
        "jal fn_22000",
        "sw $a0, 24($sp)",
        "lw $a3, 24($sp)",
        "or $a0, $v0, $zero",
        "lw $a1, 44($a3)",
        "jal fn_22680",
        "addiu $a2, $zero, 4",
        "lui $t6, 0xa874",
        "lw $a3, 24($sp)",
        "lw $v1, 3520($t6)",
        "addiu $at, $zero, 5",
        "bne $v1, $at, 1f",
        "sw $v1, 32($a3)",
        "addiu $v1, $zero, 13",
        "sw $v1, 32($a3)",
        "1:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "or $v0, $v1, $zero",
    )
}

/// `(p, x)`: when the word `w` at `p + 820` is not zero and the first byte of the record at `p + 900` masked with `0x3f` is not 5, calls `0x242e0(p)`, `0x1c3fc(w, x)` and `0x243a4(p)`. SGI's instructions: `x` goes to the caller's second argument slot, `p` and `w` to frame words.
#[unsafe(export_name = "rb_fn_223b8")]
#[unsafe(link_section = ".text.fn_223b8")]
#[unsafe(naked)]
pub unsafe extern "C" fn run_242e0_chain() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "sw $a1, 36($sp)",
        "lw $a3, 820($a0)",
        "or $a2, $a0, $zero",
        "beq $a3, $zero, 1f",
        "lw $ra, 20($sp)",
        "lw $t6, 900($a0)",
        "addiu $at, $zero, 5",
        "lbu $t7, 0($t6)",
        "nop",
        "andi $t8, $t7, 0x3f",
        "beq $t8, $at, 1f",
        "lw $ra, 20($sp)",
        "sw $a2, 32($sp)",
        "jal fn_242e0",
        "sw $a3, 28($sp)",
        "lw $a0, 28($sp)",
        "lw $a1, 36($sp)",
        "jal fn_1c3fc",
        "nop",
        "lw $a0, 32($sp)",
        "jal fn_243a4",
        "nop",
        "lw $ra, 20($sp)",
        "1:",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: calls `0x432bc` with the words at `p + 832`, `p + 900` and `p + 824`, then `0x38d50(p)`. SGI's instructions: `p` is kept in the caller's first argument slot.
#[unsafe(export_name = "rb_fn_225a0")]
#[unsafe(link_section = ".text.fn_225a0")]
#[unsafe(naked)]
pub unsafe extern "C" fn free_three_then_38d50() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "lw $a0, 832($a0)",
        "jal fn_432bc",
        "nop",
        "lw $t7, 24($sp)",
        "nop",
        "lw $a0, 900($t7)",
        "jal fn_432bc",
        "nop",
        "lw $t8, 24($sp)",
        "nop",
        "lw $a0, 824($t8)",
        "jal fn_432bc",
        "nop",
        "lw $a0, 24($sp)",
        "jal fn_38d50",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: with `b` the record at the word `p + 820`, when it is not zero stores 0 at `0xa8742f90 + 32 * b[29] + 4 * b[30] + 4 * b[31]` and calls `0x1b494(b)`; then calls `0x31a14(p[884])`, `0x48b20(p + 616)` and `0x225a0(p)`. SGI's instructions: `p` is kept in the caller's first argument slot and the store sits in a call's delay slot.
#[unsafe(export_name = "rb_fn_225fc")]
#[unsafe(link_section = ".text.fn_225fc")]
#[unsafe(naked)]
pub unsafe extern "C" fn release_channel() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a0, 24($sp)",
        "lw $a1, 820($a0)",
        "lui $at, 0xa874",
        "beq $a1, $zero, 1f",
        "or $a0, $a1, $zero",
        "lbu $t7, 29($a1)",
        "lbu $t9, 30($a1)",
        "lbu $t2, 31($a1)",
        "sll $t8, $t7, 0x5",
        "sll $t0, $t9, 0x2",
        "addu $t1, $t8, $t0",
        "sll $t3, $t2, 0x2",
        "addu $t4, $t1, $t3",
        "addu $at, $at, $t4",
        "jal fn_1b494",
        "sw $zero, 12176($at)",
        "1:",
        "lw $t5, 24($sp)",
        "nop",
        "lw $a0, 884($t5)",
        "jal fn_31a14",
        "nop",
        "lw $a0, 24($sp)",
        "jal fn_48b20",
        "addiu $a0, $a0, 616",
        "lw $a0, 24($sp)",
        "jal fn_225a0",
        "nop",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(a, b, c, d, e)`: calls `0x38c10(0x9fc4fc30, &buf, (a >> 9) & 0xff, (a >> 5) & 15, a & 15)`, then `0x48b40(6, 0x9fc4fc2c, result, a3)` with `a3` as `0x38c10` left it, then `0x48b40(6, b, c, d, e)`. SGI's instructions: all five arguments go to the caller's slots, the fifth is read back.
#[unsafe(export_name = "rb_fn_246c0")]
#[unsafe(link_section = ".text.fn_246c0")]
#[unsafe(naked)]
pub unsafe extern "C" fn print_two_messages() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -56",
        "sw $a0, 56($sp)",
        "lw $t6, 56($sp)",
        "sw $a2, 64($sp)",
        "sw $a3, 68($sp)",
        "srl $a3, $t6, 0x5",
        "srl $a2, $t6, 0x9",
        "sw $ra, 28($sp)",
        "sw $a1, 60($sp)",
        "andi $t7, $a2, 0xff",
        "andi $t8, $a3, 0xf",
        "lui $a0, 0x9fc5",
        "andi $t9, $t6, 0xf",
        "sw $t9, 16($sp)",
        "addiu $a0, $a0, -976",
        "or $a3, $t8, $zero",
        "or $a2, $t7, $zero",
        "jal fn_38c10",
        "addiu $a1, $sp, 40",
        "lui $a1, 0x9fc5",
        "addiu $a1, $a1, -980",
        "addiu $a0, $zero, 6",
        "jal fn_48b40",
        "or $a2, $v0, $zero",
        "lw $t0, 72($sp)",
        "lw $a1, 60($sp)",
        "lw $a2, 64($sp)",
        "lw $a3, 68($sp)",
        "addiu $a0, $zero, 6",
        "jal fn_48b40",
        "sw $t0, 16($sp)",
        "lw $ra, 28($sp)",
        "addiu $sp, $sp, 56",
        "jr $ra",
        "nop",
    )
}

/// `(a, b)`: gets 12 bytes `n` from `0x42ce0` (calling `0x3bb74(0x9fc50c20)` first when none came), sets `n[4] = 0`, `n[0] = a`, `n[8] = b` and appends `n` to the list whose head and tail words are at `0xa8743fd0` and `0xa8743fd4`; returns 0. SGI's instructions: `a` and `b` are kept in the caller's slots and `n` in a frame word.
#[unsafe(export_name = "rb_fn_2c168")]
#[unsafe(link_section = ".text.fn_2c168")]
#[unsafe(naked)]
pub unsafe extern "C" fn append_node() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "sw $a0, 32($sp)",
        "sw $a1, 36($sp)",
        "jal fn_42ce0",
        "addiu $a0, $zero, 12",
        "bne $v0, $zero, 1f",
        "or $v1, $v0, $zero",
        "lui $a0, 0x9fc5",
        "addiu $a0, $a0, 3104",
        "jal fn_3bb74",
        "sw $v0, 28($sp)",
        "lw $v1, 28($sp)",
        "nop",
        "1:",
        "sw $zero, 4($v1)",
        "lw $t6, 32($sp)",
        "lui $v0, 0xa874",
        "sw $t6, 0($v1)",
        "lw $t7, 36($sp)",
        "addiu $v0, $v0, 16336",
        "sw $t7, 8($v1)",
        "lw $t8, 0($v0)",
        "nop",
        "bne $t8, $zero, 2f",
        "nop",
        "sw $v1, 4($v0)",
        "beq $zero, $zero, 3f",
        "sw $v1, 0($v0)",
        "2:",
        "lw $t0, 4($v0)",
        "nop",
        "sw $v1, 4($t0)",
        "sw $v1, 4($v0)",
        "3:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "or $v0, $zero, $zero",
    )
}

/// `(a)`: with `r` the 44-byte record number `a` of the table at `0x9fc7b410`, stores 64 through the pointer at `r + 8`, calls `0x10ab8(25)` and stores 0 through that pointer again. SGI's instructions: the frame is made after `r` is computed and `r` is kept in a frame word.
#[unsafe(export_name = "rb_fn_2fd34")]
#[unsafe(link_section = ".text.fn_2fd34")]
#[unsafe(naked)]
pub unsafe extern "C" fn pulse_record_pointer() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sll $t6, $a0, 0x2",
        "subu $t6, $t6, $a0",
        "sll $t6, $t6, 0x2",
        "subu $t6, $t6, $a0",
        "lui $t7, 0x9fc8",
        "addiu $t7, $t7, -19440",
        "sll $t6, $t6, 0x2",
        "addu $v0, $t6, $t7",
        "lw $t9, 8($v0)",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "addiu $t8, $zero, 64",
        "sw $t8, 0($t9)",
        "sw $v0, 28($sp)",
        "jal fn_10ab8",
        "addiu $a0, $zero, 25",
        "lw $v0, 28($sp)",
        "nop",
        "lw $t0, 8($v0)",
        "nop",
        "sw $zero, 0($t0)",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// `(r, x, f)`: with `e` the 44-byte record `r[4]` of the table at `0x9fc7b410`, stores `r[16] + 16 * r[8]` through the pointer at `e + 20`, then 20 (`f` zero) or 16 through the pointer at `e + 8`; returns `e`. SGI's instructions: `x` is stored at 4(sp), in the caller's frame.
#[unsafe(export_name = "rb_fn_2fd98")]
#[unsafe(link_section = ".text.fn_2fd98")]
#[unsafe(naked)]
pub unsafe extern "C" fn program_record_pointer() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sw $a1, 4($sp)",
        "lw $t6, 4($a0)",
        "lui $t8, 0x9fc8",
        "sll $t7, $t6, 0x2",
        "subu $t7, $t7, $t6",
        "sll $t7, $t7, 0x2",
        "subu $t7, $t7, $t6",
        "lw $t0, 8($a0)",
        "sll $t7, $t7, 0x2",
        "addiu $t8, $t8, -19440",
        "lw $t9, 16($a0)",
        "addu $v0, $t7, $t8",
        "lw $t3, 20($v0)",
        "sll $t1, $t0, 0x4",
        "addu $t2, $t9, $t1",
        "beq $a2, $zero, 1f",
        "sw $t2, 0($t3)",
        "lw $t5, 8($v0)",
        "addiu $t4, $zero, 16",
        "jr $ra",
        "sw $t4, 0($t5)",
        "1:",
        "lw $t7, 8($v0)",
        "addiu $t6, $zero, 20",
        "sw $t6, 0($t7)",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: 0 when `p` is 0; else `b` from `0x42ce0(48)` and `c` from `0x43250(1064)`, with `b[44] = b[20] = c`, `b[16] = c & 0x1fffffff`, `b[0] = 0`, `b[12] = 64` and `b[4] = p[4]`; returns `b`. SGI's instructions: `p` and `b` are kept in frame words.
#[unsafe(export_name = "rb_fn_2fe00")]
#[unsafe(link_section = ".text.fn_2fe00")]
#[unsafe(naked)]
pub unsafe extern "C" fn new_record_48() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "bne $a0, $zero, 1f",
        "or $a1, $a0, $zero",
        "beq $zero, $zero, 2f",
        "or $v0, $a0, $zero",
        "1:",
        "addiu $a0, $zero, 48",
        "jal fn_42ce0",
        "sw $a1, 32($sp)",
        "addiu $a0, $zero, 1064",
        "jal fn_43250",
        "sw $v0, 28($sp)",
        "lw $v1, 28($sp)",
        "lw $a1, 32($sp)",
        "lui $at, 0x1fff",
        "ori $at, $at, 0xffff",
        "and $t6, $v0, $at",
        "sw $v0, 44($v1)",
        "sw $v0, 20($v1)",
        "sw $t6, 16($v1)",
        "lw $t7, 4($a1)",
        "addiu $t8, $zero, 64",
        "sw $zero, 0($v1)",
        "sw $t8, 12($v1)",
        "or $v0, $v1, $zero",
        "sw $t7, 4($v1)",
        "2:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// Clears the word at `0xa8746520`, then calls with no arguments each function whose address is in the zero-ended table at `0x9fc558e0`. SGI's instructions: the table pointer is kept in `s0` and the entry in `s1`.
#[unsafe(export_name = "rb_fn_33770")]
#[unsafe(link_section = ".text.fn_33770")]
#[unsafe(naked)]
pub unsafe extern "C" fn run_init_table() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t6, 0x9fc5",
        "lw $t6, 22752($t6)",
        "addiu $sp, $sp, -32",
        "lui $at, 0xa874",
        "sw $ra, 28($sp)",
        "sw $s1, 24($sp)",
        "sw $s0, 20($sp)",
        "beq $t6, $zero, 2f",
        "sw $zero, 25888($at)",
        "lui $t7, 0x9fc5",
        "addiu $s0, $t7, 22752",
        "lw $s1, 0($s0)",
        "nop",
        "1:",
        "jalr $s1",
        "nop",
        "lw $s1, 4($s0)",
        "addiu $s0, $s0, 4",
        "bne $s1, $zero, 1b",
        "nop",
        "2:",
        "lw $ra, 28($sp)",
        "lw $s0, 20($sp)",
        "lw $s1, 24($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// Clears 32 bytes at `0xa87465e0` with `0x3df58`, calls with no arguments the first word of each of the `n` records from `0x9fc558c0` (24 bytes apart, `n` the word at `0x9fc558d8`), then `0x37b04()`; returns 0. SGI's instructions: `s0` to `s2` are saved and the hooks are called through `jalr`.
#[unsafe(export_name = "rb_fn_371b0")]
#[unsafe(link_section = ".text.fn_371b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn run_hook_table() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -40",
        "sw $ra, 36($sp)",
        "lui $a0, 0xa874",
        "sw $s2, 32($sp)",
        "sw $s1, 28($sp)",
        "sw $s0, 24($sp)",
        "addiu $a0, $a0, 26080",
        "jal fn_3df58",
        "addiu $a1, $zero, 32",
        "lui $s2, 0x9fc5",
        "addiu $s2, $s2, 22744",
        "lw $t6, 0($s2)",
        "or $s0, $zero, $zero",
        "blez $t6, 2f",
        "lui $s1, 0x9fc5",
        "addiu $s1, $s1, 22720",
        "1:",
        "lw $t9, 0($s1)",
        "nop",
        "jalr $t9",
        "nop",
        "lw $t7, 0($s2)",
        "addiu $s0, $s0, 1",
        "slt $at, $s0, $t7",
        "bne $at, $zero, 1b",
        "addiu $s1, $s1, 24",
        "2:",
        "jal fn_37b04",
        "nop",
        "lw $ra, 36($sp)",
        "lw $s0, 24($sp)",
        "lw $s1, 28($sp)",
        "lw $s2, 32($sp)",
        "addiu $sp, $sp, 40",
        "jr $ra",
        "or $v0, $zero, $zero",
    )
}

/// `(putc, s)`: calls `putc(c)` for each byte `c` of the string `s` up to its NUL; `s` is the string at `0x9fc54078` when it is 0. SGI's instructions: `s0` to `s2` are saved and the callee is called through `jalr`.
#[unsafe(export_name = "rb_fn_3ca58")]
#[unsafe(link_section = ".text.fn_3ca58")]
#[unsafe(naked)]
pub unsafe extern "C" fn put_string() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -40",
        "sw $s2, 32($sp)",
        "sw $s1, 28($sp)",
        "or $s1, $a1, $zero",
        "or $s2, $a0, $zero",
        "sw $ra, 36($sp)",
        "bne $a1, $zero, 1f",
        "sw $s0, 24($sp)",
        "lui $s1, 0x9fc5",
        "addiu $s1, $s1, 16504",
        "1:",
        "lbu $s0, 0($s1)",
        "addiu $s1, $s1, 1",
        "beq $s0, $zero, 3f",
        "lw $ra, 36($sp)",
        "2:",
        "jalr $s2",
        "or $a0, $s0, $zero",
        "lbu $s0, 0($s1)",
        "addiu $s1, $s1, 1",
        "bne $s0, $zero, 2b",
        "nop",
        "lw $ra, 36($sp)",
        "3:",
        "lw $s0, 24($sp)",
        "lw $s1, 28($sp)",
        "lw $s2, 32($sp)",
        "jr $ra",
        "addiu $sp, $sp, 40",
    )
}

/// Returns 0 when `0x31920()` returns 0, or when the string `0x3e400(0x9fc54390)` returns starts with `y`; else calls `0x3bbf8(1)` and returns 1 when that is not zero, else 0. SGI's instructions: the string is kept in a frame word and the return address is reloaded in delay slots.
#[unsafe(export_name = "rb_fn_3ed20")]
#[unsafe(link_section = ".text.fn_3ed20")]
#[unsafe(naked)]
pub unsafe extern "C" fn option_enabled() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "lui $a0, 0x9fc5",
        "jal fn_3e400",
        "addiu $a0, $a0, 17296",
        "jal fn_31920",
        "sw $v0, 28($sp)",
        "lw $v1, 28($sp)",
        "sltu $t6, $zero, $v0",
        "beq $t6, $zero, 2f",
        "or $v0, $t6, $zero",
        "sltiu $v0, $v1, 1",
        "bne $v0, $zero, 1f",
        "nop",
        "lbu $v0, 0($v1)",
        "nop",
        "xori $t7, $v0, 0x79",
        "sltu $v0, $zero, $t7",
        "beq $v0, $zero, 3f",
        "lw $ra, 20($sp)",
        "1:",
        "jal fn_3bbf8",
        "addiu $a0, $zero, 1",
        "sltu $t8, $zero, $v0",
        "or $v0, $t8, $zero",
        "2:",
        "lw $ra, 20($sp)",
        "3:",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// `(n)`: takes `n` rounded up to a multiple of 4 from the area at `0xa8747ad0` (the cursor word `0xa87474fc` is set to its start when zero) and returns the old cursor; -1 and no change when the end would be below the start or not below the start plus the word at `0x9fc7f9f0`. SGI's instructions: each constant address is a `lui` and a load or store offset, which Rust cannot match in 112 bytes.
#[unsafe(export_name = "rb_fn_42fc8")]
#[unsafe(link_section = ".text.fn_42fc8")]
#[unsafe(naked)]
pub unsafe extern "C" fn bump_alloc() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a2, 0xa874",
        "addiu $a2, $a2, 29948",
        "lw $v1, 0($a2)",
        "lui $a3, 0xa874",
        "bne $v1, $zero, 1f",
        "andi $v0, $a0, 0x3",
        "addiu $v1, $a3, 31440",
        "sw $v1, 0($a2)",
        "1:",
        "lui $a3, 0xa874",
        "beq $v0, $zero, 2f",
        "addiu $a3, $a3, 31440",
        "subu $a0, $a0, $v0",
        "addiu $a0, $a0, 4",
        "2:",
        "addu $a1, $v1, $a0",
        "sltu $at, $a1, $a3",
        "bne $at, $zero, 3f",
        "lui $t6, 0x9fc8",
        "lw $t6, -1552($t6)",
        "or $v0, $v1, $zero",
        "addu $t7, $a3, $t6",
        "sltu $at, $a1, $t7",
        "beq $at, $zero, 3f",
        "nop",
        "jr $ra",
        "sw $a1, 0($a2)",
        "3:",
        "addiu $v0, $zero, -1",
        "jr $ra",
        "nop",
    )
}

/// `(n)`: with `w` the word at `0xa8747500` (an alignment less one), gets `((n + w) & ~w) + ((w + 4) & ~w)` bytes `b` from `0x42ce0` and returns `(b + w + 4) & ~w` with `b` stored in the word before it, or 0 when none came. SGI's instructions: the word is read again after the call.
#[unsafe(export_name = "rb_fn_43250")]
#[unsafe(link_section = ".text.fn_43250")]
#[unsafe(naked)]
pub unsafe extern "C" fn alloc_aligned() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0xa874",
        "lw $v1, 29952($v1)",
        "addiu $sp, $sp, -24",
        "nor $v0, $v1, $zero",
        "addu $t6, $a0, $v1",
        "addiu $t8, $v1, 4",
        "sw $ra, 20($sp)",
        "and $t9, $t8, $v0",
        "and $t7, $t6, $v0",
        "jal fn_42ce0",
        "addu $a0, $t7, $t9",
        "bne $v0, $zero, 1f",
        "or $a1, $v0, $zero",
        "beq $zero, $zero, 2f",
        "or $v0, $zero, $zero",
        "1:",
        "lui $v1, 0xa874",
        "lw $v1, 29952($v1)",
        "nop",
        "addu $t0, $a1, $v1",
        "addiu $t1, $t0, 4",
        "nor $t2, $v1, $zero",
        "and $v0, $t1, $t2",
        "sw $a1, -4($v0)",
        "2:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(p)`: 1 when `p[0]` and `p[4]` are both 1, else 0, plus the sum of `0x432f0` over the records from `0x2c204(p)`, followed along `0x2c1f8`. SGI's instructions: `s0` and `s1` are saved and the walk is recursive.
#[unsafe(export_name = "rb_fn_432f0")]
#[unsafe(link_section = ".text.fn_432f0")]
#[unsafe(naked)]
pub unsafe extern "C" fn count_ready_records() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "1:",
        "addiu $sp, $sp, -32",
        "sw $ra, 28($sp)",
        "sw $s1, 24($sp)",
        "sw $s0, 20($sp)",
        "lw $t6, 0($a0)",
        "addiu $v0, $zero, 1",
        "bne $v0, $t6, 2f",
        "or $s1, $zero, $zero",
        "lw $t7, 4($a0)",
        "nop",
        "bne $v0, $t7, 2f",
        "nop",
        "beq $zero, $zero, 2f",
        "addiu $s1, $zero, 1",
        "2:",
        "jal fn_2c204",
        "nop",
        "beq $v0, $zero, 4f",
        "or $s0, $v0, $zero",
        "3:",
        "jal 1b",
        "or $a0, $s0, $zero",
        "addu $s1, $s1, $v0",
        "jal fn_2c1f8",
        "or $a0, $s0, $zero",
        "bne $v0, $zero, 3b",
        "or $s0, $v0, $zero",
        "4:",
        "lw $ra, 28($sp)",
        "or $v0, $s1, $zero",
        "lw $s1, 24($sp)",
        "lw $s0, 20($sp)",
        "jr $ra",
        "addiu $sp, $sp, 32",
    )
}

/// Calls `0x4336c()`; when that returns 2 or more, stores `0x42ce0(128 * result)` in the word at `0x9fc7eee0`; then calls `0x3bb74(0x9fc54e60)` when that word is zero. SGI's instructions: the calls sit where SGI's do.
#[unsafe(export_name = "rb_fn_43394")]
#[unsafe(link_section = ".text.fn_43394")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_4336c_then_report() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "jal fn_4336c",
        "nop",
        "slti $at, $v0, 2",
        "bne $at, $zero, 1f",
        "nop",
        "jal fn_42ce0",
        "sll $a0, $v0, 0x7",
        "lui $at, 0x9fc8",
        "sw $v0, -4384($at)",
        "1:",
        "lui $t6, 0x9fc8",
        "lw $t6, -4384($t6)",
        "lui $a0, 0x9fc5",
        "bne $t6, $zero, 2f",
        "lw $ra, 20($sp)",
        "jal fn_3bb74",
        "addiu $a0, $a0, 20064",
        "lw $ra, 20($sp)",
        "2:",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(p, k)`: 0 when `p` is 0; `p` when `p[4]` equals `k`; else the first match in `0x43fd8(0x2c204(p), k)` and then in `0x43fd8(0x2c1f8(p), k)`, or 0. SGI's instructions: `p` and `k` are kept in frame words and the return address is reloaded in delay slots.
#[unsafe(export_name = "rb_fn_43fd8")]
#[unsafe(link_section = ".text.fn_43fd8")]
#[unsafe(naked)]
pub unsafe extern "C" fn find_in_tree() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "1:",
        "addiu $sp, $sp, -24",
        "sw $ra, 20($sp)",
        "sw $a1, 28($sp)",
        "bne $a0, $zero, 2f",
        "or $a2, $a0, $zero",
        "beq $zero, $zero, 6f",
        "or $v0, $zero, $zero",
        "2:",
        "lw $t6, 28($sp)",
        "lw $t7, 4($a2)",
        "or $a0, $a2, $zero",
        "bne $t6, $t7, 3f",
        "nop",
        "beq $zero, $zero, 6f",
        "or $v0, $a2, $zero",
        "3:",
        "jal fn_2c204",
        "sw $a2, 24($sp)",
        "lw $a1, 28($sp)",
        "jal 1b",
        "or $a0, $v0, $zero",
        "lw $a2, 24($sp)",
        "beq $v0, $zero, 4f",
        "nop",
        "beq $zero, $zero, 7f",
        "lw $ra, 20($sp)",
        "4:",
        "jal fn_2c1f8",
        "or $a0, $a2, $zero",
        "lw $a1, 28($sp)",
        "jal 1b",
        "or $a0, $v0, $zero",
        "beq $v0, $zero, 5f",
        "nop",
        "beq $zero, $zero, 7f",
        "lw $ra, 20($sp)",
        "5:",
        "or $v0, $zero, $zero",
        "6:",
        "lw $ra, 20($sp)",
        "7:",
        "addiu $sp, $sp, 24",
        "jr $ra",
        "nop",
    )
}

/// `(p, d)`: `d` when `p` is 0; else with `s = 0x44384(0x2c228(p), d)` and `name = 0x44300(p)` calls `0x44100(s, name)`, advances `s` by `0x441d0(s)` and, when the first byte of `name` is not zero, calls `0x3ce24(s, 0x9fc5505c, p[16])` and advances `s` by `0x441d0(s)` again; returns `s`. SGI's instructions: `p` and `name` are kept in frame words.
#[unsafe(export_name = "rb_fn_44384")]
#[unsafe(link_section = ".text.fn_44384")]
#[unsafe(naked)]
pub unsafe extern "C" fn build_path_text() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "1:",
        "addiu $sp, $sp, -40",
        "sw $s0, 24($sp)",
        "or $s0, $a1, $zero",
        "bne $a0, $zero, 2f",
        "sw $ra, 28($sp)",
        "beq $zero, $zero, 4f",
        "or $v0, $a1, $zero",
        "2:",
        "jal fn_2c228",
        "sw $a0, 40($sp)",
        "or $a0, $v0, $zero",
        "jal 1b",
        "or $a1, $s0, $zero",
        "lw $a0, 40($sp)",
        "jal fn_44300",
        "or $s0, $v0, $zero",
        "or $a0, $s0, $zero",
        "sw $v0, 36($sp)",
        "jal fn_44100",
        "or $a1, $v0, $zero",
        "jal fn_441d0",
        "or $a0, $s0, $zero",
        "lw $t6, 36($sp)",
        "addu $s0, $s0, $v0",
        "lbu $t7, 0($t6)",
        "lw $t8, 40($sp)",
        "beq $t7, $zero, 3f",
        "or $a0, $s0, $zero",
        "lui $a1, 0x9fc5",
        "lw $a2, 16($t8)",
        "jal fn_3ce24",
        "addiu $a1, $a1, 20572",
        "jal fn_441d0",
        "or $a0, $s0, $zero",
        "addu $s0, $s0, $v0",
        "3:",
        "or $v0, $s0, $zero",
        "4:",
        "lw $ra, 28($sp)",
        "lw $s0, 24($sp)",
        "jr $ra",
        "addiu $sp, $sp, 40",
    )
}

/// `(d, s, n)`: copies at most `n` bytes of the string `s` to `d`, padding with zero bytes up to `n` when it ends sooner; returns `d`, and does nothing for `n` of 0 or less. SGI's instructions: `s0` is saved at 4(sp).
#[unsafe(export_name = "rb_fn_44acc")]
#[unsafe(link_section = ".text.fn_44acc")]
#[unsafe(naked)]
pub unsafe extern "C" fn strncpy() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -8",
        "sw $s0, 4($sp)",
        "or $s0, $a1, $zero",
        "or $v0, $a2, $zero",
        "or $v1, $a0, $zero",
        "blez $a2, 5f",
        "or $a3, $zero, $zero",
        "1:",
        "lbu $a1, 0($s0)",
        "addiu $a0, $a0, 1",
        "addiu $s0, $s0, 1",
        "bne $a1, $zero, 4f",
        "sb $a1, -1($a0)",
        "addiu $a3, $a3, 1",
        "slt $at, $a3, $a2",
        "beq $at, $zero, 3f",
        "2:",
        "addiu $a3, $a3, 1",
        "slt $at, $a3, $v0",
        "sb $zero, 0($a0)",
        "bne $at, $zero, 2b",
        "addiu $a0, $a0, 1",
        "3:",
        "beq $zero, $zero, 6f",
        "or $v0, $v1, $zero",
        "4:",
        "addiu $a3, $a3, 1",
        "slt $at, $a3, $v0",
        "bne $at, $zero, 1b",
        "nop",
        "5:",
        "or $v0, $v1, $zero",
        "6:",
        "lw $s0, 4($sp)",
        "jr $ra",
        "addiu $sp, $sp, 8",
    )
}

/// `(d, s, n)`: appends at most `n` bytes of the string `s` to the string `d` and then a zero byte; returns `d`. SGI's instructions: `s0` is saved at 4(sp).
#[unsafe(export_name = "rb_fn_44b44")]
#[unsafe(link_section = ".text.fn_44b44")]
#[unsafe(naked)]
pub unsafe extern "C" fn strncat() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -8",
        "sw $s0, 4($sp)",
        "lbu $a3, 0($a0)",
        "or $v1, $a0, $zero",
        "or $s0, $a1, $zero",
        "or $v0, $a2, $zero",
        "beq $a3, $zero, 2f",
        "addiu $a0, $a0, 1",
        "1:",
        "lbu $a3, 0($a0)",
        "addiu $a0, $a0, 1",
        "bne $a3, $zero, 1b",
        "nop",
        "2:",
        "lbu $a1, 0($s0)",
        "addiu $a0, $a0, 0",
        "addiu $s0, $s0, 1",
        "beq $a1, $zero, 5f",
        "sb $a1, -1($a0)",
        "3:",
        "addiu $v0, $v0, -1",
        "bgez $v0, 4f",
        "nop",
        "addiu $a0, $a0, -1",
        "beq $zero, $zero, 5f",
        "sb $zero, 0($a0)",
        "4:",
        "lbu $a1, 0($s0)",
        "addiu $a0, $a0, 1",
        "addiu $s0, $s0, 1",
        "bne $a1, $zero, 3b",
        "sb $a1, -1($a0)",
        "5:",
        "lw $s0, 4($sp)",
        "addiu $sp, $sp, 8",
        "jr $ra",
        "or $v0, $v1, $zero",
    )
}

/// `(p)`: 1 when the word at `p` is `0x0be5a941`, or becomes it after `0x3e1b8` reverses a copy and `0x48bc0(p)` runs, and `0x48b90(p)` then returns 0; else 0. SGI's instructions: the copy and `p` are frame words.
#[unsafe(export_name = "rb_fn_48c78")]
#[unsafe(link_section = ".text.fn_48c78")]
#[unsafe(naked)]
pub unsafe extern "C" fn check_magic_record() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $sp, $sp, -32",
        "sw $ra, 20($sp)",
        "sw $a0, 32($sp)",
        "lw $v0, 0($a0)",
        "lui $at, 0xbe5",
        "ori $at, $at, 0xa941",
        "beq $v0, $at, 2f",
        "addiu $a0, $sp, 28",
        "sw $v0, 28($sp)",
        "jal fn_3e1b8",
        "addiu $a1, $zero, 1",
        "lw $t7, 28($sp)",
        "lui $at, 0xbe5",
        "ori $at, $at, 0xa941",
        "bne $t7, $at, 1f",
        "nop",
        "lw $a0, 32($sp)",
        "jal fn_48bc0",
        "nop",
        "beq $zero, $zero, 3f",
        "lw $a0, 32($sp)",
        "1:",
        "beq $zero, $zero, 4f",
        "or $v0, $zero, $zero",
        "2:",
        "lw $a0, 32($sp)",
        "3:",
        "jal fn_48b90",
        "nop",
        "sltiu $t8, $v0, 1",
        "or $v0, $t8, $zero",
        "4:",
        "lw $ra, 20($sp)",
        "addiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}
