//! Work package l: the second group of slice 3 (reset to the graphical "Running power-on diagnostics..." screen); see spec-ip30prom-l.md.
//! The leaf routines that fit are Rust; the ones that call, keep frames or do not fit in Rust keep SGI's sequence.

use core::arch::naked_asm;

use crate::hw::{rd8, rd32, rd64, wr8, wr32, wr64};

/// The cached-alias window of RAM the PROM keeps its records in: `0xa800...` plus a physical address.
const WIN: u64 = 0xa800_0000_0000_0000;

/// Waits while the graphics board's command FIFO holds `n` or more entries: the count is `((status & 0x1f) + 1) >> 1`, status being the word at +0x20100.
#[inline(always)]
unsafe fn fifo_wait(base: u64, n: u32) {
    while ((unsafe { rd32(base + 0x2_0100) } & 0x1f) + 1) >> 1 >= n {}
}

/// Waits while the low byte of the word at +8 of `s` is 112 or more.
#[inline(always)]
unsafe fn ready_wait(s: u64) {
    while unsafe { rd32(s + 8) } & 0xff >= 112 {}
}

/// Returns the word at +16 of the record at `0x20f000c8`; the first time it probes the board with `fn_52ea8` and stores -1 there unless the answer is `0x510a9`.
#[unsafe(export_name = "rb_fn_35248")]
#[unsafe(link_section = ".text.fn_35248")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_35248() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $s0, 0($sp)",
        "lui $s0, 0xa800",
        "lui $t8, 0x20f0",
        "daddiu $s0, $s0, 0",
        "daddiu $t8, $t8, 200",
        "dsll32 $s0, $s0, 0x0",
        "dadd $s0, $s0, $t8",
        "lw $at, 20($s0)",
        "sd $ra, 8($sp)",
        "beq $at, $zero, 2f",
        "lw $v0, 16($s0)",
        "1:",
        "ld $s0, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "2:",
        "lui $a0, 0x1f00",
        "lui $a3, 0x1f70",
        "lui $a1, 0x9000",
        "lui $a2, 0x1f02",
        "ori $a2, $a2, 0x3000",
        "dsll32 $a1, $a1, 0x0",
        "or $a3, $a1, $a3",
        "sd $a3, 8($s0)",
        "or $a0, $a1, $a0",
        "or $a1, $a1, $a2",
        "jal fn_52ea8",
        "sd $a1, 0($s0)",
        "lui $a3, 0x5",
        "lw $a2, 20($s0)",
        "ori $a3, $a3, 0x10a9",
        "ld $ra, 8($sp)",
        "addiu $a2, $a2, 1",
        "beq $v0, $a3, 3f",
        "sw $a2, 20($s0)",
        "addiu $v0, $zero, -1",
        "beq $zero, $zero, 1b",
        "sw $v0, 16($s0)",
        "3:",
        "beq $zero, $zero, 1b",
        "lw $v0, 16($s0)",
    )
}

/// `(r)`: sets the record words the graphics start-up reads (`+4`, `+12`, `+112` to `+128`) from the two records at `0x20f000c8`; returns 0.
#[unsafe(export_name = "rb_fn_352e4")]
#[unsafe(link_section = ".text.fn_352e4")]
#[inline(never)]
pub unsafe extern "C" fn set_board_words(r: u64) -> u64 {
    unsafe {
        let a = rd64(WIN + 0x20f0_00c8);
        let b = rd64(WIN + 0x20f0_00d0);
        let r = r as u32;
        let w = (r << 16) | (((r << 24) | 0x00c0_c0c0) & 0xff00_ffff);
        wr32(a + 12, 0xffff_ffff);
        wr32(a + 4, 6);
        wr32(b + 124, w);
        wr32(b + 112, 0x480);
        wr32(b + 128, 0xffff_fffe);
        wr32(b + 120, 0x00fa_c688);
        wr32(b + 116, 0x0800_0010);
    }
    0
}

/// `(addr)`: -1 when `fn_3b368` finds no record or `fn_3b3d0` or `fn_3aa90` fails; else counts `fn_655dc(addr)` and a type byte of 2 at `0xa800_0000_0000_0614`; returns 0.
#[unsafe(export_name = "rb_fn_3a614")]
#[unsafe(link_section = ".text.fn_3a614")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_3a614() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -224",
        "sd $s0, 208($sp)",
        "sd $ra, 216($sp)",
        "jal fn_4106c",
        "or $s0, $a0, $zero",
        "or $a1, $v0, $zero",
        "jal fn_3b368",
        "or $a0, $s0, $zero",
        "beq $v0, $zero, 2f",
        "or $a0, $s0, $zero",
        "jal fn_3b3d0",
        "daddiu $a1, $sp, 0",
        "beq $v0, $zero, 3f",
        "or $a0, $s0, $zero",
        "addiu $v0, $zero, -1",
        "1:",
        "ld $ra, 216($sp)",
        "ld $s0, 208($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 224",
        "2:",
        "beq $zero, $zero, 1b",
        "addiu $v0, $zero, -1",
        "3:",
        "jal fn_3aa90",
        "daddiu $a1, $sp, 0",
        "beq $v0, $zero, 4f",
        "nop",
        "beq $zero, $zero, 1b",
        "addiu $v0, $zero, -1",
        "4:",
        "jal fn_655dc",
        "or $a0, $s0, $zero",
        "beq $v0, $zero, 5f",
        "lbu $v1, 43($sp)",
        "addiu $v0, $zero, -11",
        "dsll32 $v0, $v0, 0x1b",
        "lh $at, 1556($v0)",
        "addiu $at, $at, 1",
        "sh $at, 1556($v0)",
        "lbu $v1, 43($sp)",
        "5:",
        "addiu $a0, $zero, 2",
        "beq $v1, $a0, 7f",
        "addiu $a2, $zero, -11",
        "6:",
        "beq $zero, $zero, 1b",
        "or $v0, $zero, $zero",
        "7:",
        "dsll32 $a2, $a2, 0x1b",
        "lh $a1, 1556($a2)",
        "addiu $a1, $a1, 1",
        "beq $zero, $zero, 6b",
        "sh $a1, 1556($a2)",
    )
}

/// `(key, buf)`: finds the 88-byte record of `key` with `fn_4106c`, copies 204 bytes from `buf` to the pointer at its +16 with `fn_879a0`, calls `fn_3b158(key, index)` and returns 0.
#[unsafe(export_name = "rb_fn_3aa90")]
#[unsafe(link_section = ".text.fn_3aa90")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_3aa90() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sd $a0, 24($sp)",
        "sd $fp, 8($sp)",
        "sd $ra, 0($sp)",
        "jal fn_4106c",
        "or $fp, $a1, $zero",
        "lui $a3, 0x20f0",
        "dsll $a2, $v0, 0x2",
        "lui $a1, 0xa800",
        "dsubu $a2, $a2, $v0",
        "daddiu $a1, $a1, 0",
        "dsll $a2, $a2, 0x2",
        "daddiu $a3, $a3, 6632",
        "dsll32 $a1, $a1, 0x0",
        "dadd $a1, $a1, $a3",
        "dsubu $a2, $a2, $v0",
        "dsll $a2, $a2, 0x3",
        "daddiu $a1, $a1, 416",
        "sd $v0, 16($sp)",
        "or $a0, $fp, $zero",
        "daddu $a1, $a1, $a2",
        "addiu $a2, $zero, 204",
        "jal fn_879a0",
        "ld $a1, 16($a1)",
        "ld $fp, 8($sp)",
        "ld $a0, 24($sp)",
        "jal fn_3b158",
        "ld $a1, 16($sp)",
        "ld $ra, 0($sp)",
        "or $v0, $zero, $zero",
        "jr $ra",
        "daddiu $sp, $sp, 32",
    )
}

/// `(base, p)`: waits for room (under 5 entries), pulses byte +0x71c88, sets byte +0x71d08 to `0x48` and writes a word at +0x71d00 from the byte at `p + 44`.
#[unsafe(export_name = "rb_fn_3b0d8")]
#[unsafe(link_section = ".text.fn_3b0d8")]
#[inline(never)]
pub unsafe extern "C" fn board_mode(base: u64, p: u64) {
    unsafe {
        fifo_wait(base, 5);
        let t = base + 0x7_0000;
        wr8(t + 7304, 1);
        wr8(t + 7432, 0x48);
        wr8(t + 7304, 0);
        let b = rd8(p + 44) as u32;
        wr32(t + 7424, ((b.wrapping_sub(1) & 3) << 20) | 0x8_073f);
    }
}

/// `(base, v)`: writes the board's set-up words (+0x11000 to +0x11058, +0x40000 to +0x40030, +0x60008) and the doubleword `0x30001 << 34 | 0xe00` at +0x120400, then calls `fn_3b9d4(base)`.
#[unsafe(export_name = "rb_fn_3b910")]
#[unsafe(link_section = ".text.fn_3b910")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_3b910() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0x1",
        "ori $10, $a1, 0x108c",
        "daddu $v1, $a0, $v1",
        "lui $9, 0x765b",
        "lui $a3, 0x4",
        "sw $10, 4096($v1)",
        "ori $9, $9, 0x900f",
        "daddu $a3, $a0, $a3",
        "sw $9, 4104($v1)",
        "addiu $a2, $zero, 71",
        "sw $a2, 0($a3)",
        "addiu $11, $zero, 20",
        "sw $11, 8($a3)",
        "addiu $10, $zero, 100",
        "sw $10, 16($a3)",
        "addiu $9, $zero, 64",
        "sw $9, 32($a3)",
        "daddiu $sp, $sp, -16",
        "addiu $9, $zero, 16",
        "sw $9, 40($a3)",
        "sw $zero, 48($a3)",
        "addiu $a3, $zero, 2",
        "lui $8, 0x3",
        "ori $a1, $8, 0x1",
        "lui $8, 0x6",
        "ori $8, $8, 0x8",
        "lui $a2, 0x12",
        "sd $ra, 0($sp)",
        "daddu $8, $8, $a0",
        "ori $a2, $a2, 0x400",
        "dsll32 $a1, $a1, 0x2",
        "sw $a3, 0($8)",
        "daddu $a2, $a2, $a0",
        "ori $a1, $a1, 0xe00",
        "sd $a1, 0($a2)",
        "addiu $v0, $zero, -1",
        "sw $v0, 4136($v1)",
        "or $at, $a0, $zero",
        "lui $a0, 0x11",
        "sw $v0, 4152($v1)",
        "ori $a0, $a0, 0xf",
        "sw $a0, 4144($v1)",
        "sw $v0, 4168($v1)",
        "sw $v0, 4184($v1)",
        "jal fn_3b9d4",
        "or $a0, $at, $zero",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// `(base, p)`: sends the 7 bytes at `p` to the byte register at +0x70400, low bit first (the last bit of the seventh with bit 1 also set), waiting for the FIFO to empty before each byte.
#[unsafe(export_name = "rb_fn_3bb3c")]
#[unsafe(link_section = ".text.fn_3bb3c")]
#[inline(never)]
pub unsafe extern "C" fn board_send_bytes(base: u64, p: u64) {
    unsafe {
        let status = base + 0x2_0100;
        let out = base + 0x7_0400;
        let count = |s: u64| ((rd32(s) & 0x1f) + 1) >> 1;
        for j in 0..7u64 {
            let first = count(status);
            let mut byte = rd8(p + j);
            if first != 0 {
                while count(status) != 0 {}
            }
            for k in 0..8 {
                let mut t = byte & 1;
                if j == 6 && k == 7 {
                    t |= 2;
                }
                wr8(out, t);
                byte >>= 1;
            }
        }
    }
}

/// `(base, p)`: waits for room (under 3 entries), then sends the bytes at `p[56]` to byte +0x71910, each after a code (12, 15, 9) in byte +0x71811; calls `fn_6c574(1000)` and `fn_6c574(100000)`.
#[unsafe(export_name = "rb_fn_3c094")]
#[unsafe(link_section = ".text.fn_3c094")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_3c094() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a3, 0x2",
        "daddu $a3, $a0, $a3",
        "lw $at, 256($a3)",
        "andi $at, $at, 0x1f",
        "addiu $at, $at, 1",
        "srl $at, $at, 0x1",
        "sltiu $at, $at, 3",
        "ld $8, 56($a1)",
        "daddiu $sp, $sp, -16",
        "or $9, $a0, $zero",
        "bne $at, $zero, 2f",
        "sd $ra, 0($sp)",
        "1:",
        "lw $10, 256($a3)",
        "andi $10, $10, 0x1f",
        "addiu $10, $10, 1",
        "srl $10, $10, 0x1",
        "sltiu $10, $10, 3",
        "beq $10, $zero, 1b",
        "nop",
        "2:",
        "lui $12, 0x7",
        "daddu $12, $9, $12",
        "addiu $t9, $zero, 12",
        "sb $t9, 6161($12)",
        "lbu $t8, 0($8)",
        "sb $t8, 6416($12)",
        "addiu $15, $zero, 15",
        "sb $15, 6161($12)",
        "lbu $14, 1($8)",
        "sb $14, 6416($12)",
        "addiu $13, $zero, 9",
        "sb $13, 6161($12)",
        "lbu $11, 2($8)",
        "addiu $a0, $zero, 1000",
        "jal fn_6c574",
        "sb $11, 6416($12)",
        "lui $a0, 0x1",
        "jal fn_6c574",
        "ori $a0, $a0, 0x86a0",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// `(a, rec)`: calls `fn_3d230(a, rec[44], i, j)` for `i` under the byte at +44 of `rec` and `j` under 2, and returns the first non-zero answer, else 0.
#[unsafe(export_name = "rb_fn_3d75c")]
#[unsafe(link_section = ".text.fn_3d75c")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_3d75c() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -48",
        "sd $ra, 16($sp)",
        "sd $s0, 24($sp)",
        "lbu $at, 44($a1)",
        "sd $s3, 0($sp)",
        "or $s3, $a0, $zero",
        "sd $s2, 8($sp)",
        "or $s2, $a1, $zero",
        "beq $at, $zero, 5f",
        "sd $s1, 32($sp)",
        "or $s1, $zero, $zero",
        "or $s0, $zero, $zero",
        "1:",
        "or $a0, $s3, $zero",
        "2:",
        "or $a2, $s1, $zero",
        "lbu $a1, 44($s2)",
        "jal fn_3d230",
        "or $a3, $s0, $zero",
        "beq $v0, $zero, 4f",
        "addiu $s0, $s0, 1",
        "3:",
        "ld $s3, 0($sp)",
        "ld $ra, 16($sp)",
        "ld $s0, 24($sp)",
        "ld $s1, 32($sp)",
        "ld $s2, 8($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 48",
        "4:",
        "addiu $v0, $zero, 2",
        "bne $v0, $s0, 2b",
        "or $a0, $s3, $zero",
        "lbu $v1, 44($s2)",
        "addiu $s1, $s1, 1",
        "sltu $v1, $s1, $v1",
        "bne $v1, $zero, 1b",
        "or $s0, $zero, $zero",
        "5:",
        "beq $zero, $zero, 3b",
        "or $v0, $zero, $zero",
    )
}

/// `(base)`: clears a 256-byte frame buffer, calls `fn_40894(base, buf, 1024, 128)`, waits for room (under 6 entries) and writes `0x1040000`, `0x2028000` and `0x3020000` to +0x72038.
#[unsafe(export_name = "rb_fn_409ac")]
#[unsafe(link_section = ".text.fn_409ac")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_409ac() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -272",
        "addiu $a1, $zero, 256",
        "sd $s0, 264($sp)",
        "or $s0, $a0, $zero",
        "sd $ra, 256($sp)",
        "jal fn_87f08",
        "daddiu $a0, $sp, 0",
        "or $a0, $s0, $zero",
        "addiu $a3, $zero, 128",
        "addiu $a2, $zero, 1024",
        "jal fn_40894",
        "daddiu $a1, $sp, 0",
        "lui $a2, 0x2",
        "daddu $a2, $s0, $a2",
        "lw $at, 256($a2)",
        "andi $at, $at, 0x1f",
        "lui $11, 0x104",
        "addiu $at, $at, 1",
        "lui $8, 0x302",
        "srl $at, $at, 0x1",
        "lui $10, 0x202",
        "sltiu $at, $at, 6",
        "lui $9, 0x7",
        "ori $10, $10, 0x8000",
        "ld $ra, 256($sp)",
        "bne $at, $zero, 2f",
        "daddu $9, $s0, $9",
        "1:",
        "lw $a3, 256($a2)",
        "andi $a3, $a3, 0x1f",
        "addiu $a3, $a3, 1",
        "srl $a3, $a3, 0x1",
        "sltiu $a3, $a3, 6",
        "beq $a3, $zero, 1b",
        "nop",
        "2:",
        "sw $11, 8248($9)",
        "sw $10, 8248($9)",
        "ld $s0, 264($sp)",
        "daddiu $sp, $sp, 272",
        "jr $ra",
        "sw $8, 8248($9)",
    )
}

/// `(base, flag)`: waits for room (under 8 entries), writes `0x1e000000` (with the halfword at `0x20f01c48` shifted by 8 when `flag` is set) to +0x72038.
#[unsafe(export_name = "rb_fn_40a4c")]
#[unsafe(link_section = ".text.fn_40a4c")]
#[inline(never)]
pub unsafe extern "C" fn board_set_color(base: u64, flag: u64) {
    unsafe {
        fifo_wait(base, 8);
        let mut v = 0x1e00_0000u32;
        if flag != 0 {
            v |= (rd32(WIN + 0x20f0_19e8 + 608) & 0xffff) << 8;
        }
        wr32(base + 0x7_0000 + 0x2038, v);
    }
}

/// `(a, p)`: after `fn_655dc` and `fn_65758` succeed, sets byte +73 of `p` from the word `fn_65ac8` reads: 130 for 3, 131 for 4, else 0, and 255 when it fails.
#[unsafe(export_name = "rb_fn_410b0")]
#[unsafe(link_section = ".text.fn_410b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_410b0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sd $s0, 8($sp)",
        "lui $at, 0xdead",
        "or $s0, $a1, $zero",
        "sd $ra, 16($sp)",
        "ori $at, $at, 0xbeef",
        "jal fn_655dc",
        "sw $at, 0($sp)",
        "beq $v0, $zero, 2f",
        "ld $ra, 16($sp)",
        "jal fn_65758",
        "nop",
        "beq $v0, $zero, 2f",
        "ld $ra, 16($sp)",
        "jal fn_65ac8",
        "daddiu $a0, $sp, 0",
        "beq $v0, $zero, 5f",
        "lw $a1, 0($sp)",
        "addiu $v0, $zero, 3",
        "beq $a1, $v0, 4f",
        "addiu $a0, $zero, 131",
        "addiu $v1, $zero, 4",
        "beq $a1, $v1, 3f",
        "nop",
        "sb $zero, 73($s0)",
        "1:",
        "ld $ra, 16($sp)",
        "2:",
        "ld $s0, 8($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
        "3:",
        "beq $zero, $zero, 1b",
        "sb $a0, 73($s0)",
        "4:",
        "addiu $a1, $zero, 130",
        "beq $zero, $zero, 1b",
        "sb $a1, 73($s0)",
        "5:",
        "jal fn_65c30",
        "nop",
        "addiu $a2, $zero, 255",
        "beq $zero, $zero, 1b",
        "sb $a2, 73($s0)",
    )
}

/// `(base, flag)`: waits for room (under 6 entries), sets byte +0x71811 to 4, then bytes +0x71910 and +0x70d88 to 0 and 1 (flag set) or `0xff` and 3.
#[unsafe(export_name = "rb_fn_4114c")]
#[unsafe(link_section = ".text.fn_4114c")]
#[inline(never)]
pub unsafe extern "C" fn board_pair(base: u64, flag: u64) {
    unsafe {
        fifo_wait(base, 6);
        let t = base + 0x7_0000;
        wr8(t + 6161, 4);
        if flag != 0 {
            wr8(t + 6416, 0);
            wr8(t + 3464, 1);
        } else {
            wr8(t + 6416, 0xff);
            wr8(t + 3464, 3);
        }
    }
}

/// Calls `fn_42320(node)` for each node of the list at `0x20f17e40` whose record (+8) has bit 2 set in its halfword at +8, and repeats from the head until a pass calls none.
#[unsafe(export_name = "rb_fn_4228c")]
#[unsafe(link_section = ".text.fn_4228c")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_4228c() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $s0, 8($sp)",
        "beq $zero, $zero, 7f",
        "sd $ra, 0($sp)",
        "1:",
        "or $a0, $zero, $zero",
        "2:",
        "ld $at, 8($s0)",
        "lh $at, 8($at)",
        "andi $at, $at, 0xffff",
        "andi $at, $at, 0x4",
        "beq $at, $zero, 3f",
        "nop",
        "jal fn_42320",
        "or $a0, $s0, $zero",
        "addiu $a0, $zero, 1",
        "3:",
        "ld $s0, 0($s0)",
        "bne $s0, $zero, 2b",
        "nop",
        "4:",
        "beq $a0, $zero, 6f",
        "lui $v0, 0xa800",
        "lui $v1, 0x20f1",
        "5:",
        "daddiu $v0, $v0, 0",
        "daddiu $v1, $v1, 7280",
        "dsll32 $v0, $v0, 0x0",
        "dadd $v0, $v0, $v1",
        "ld $v0, 25040($v0)",
        "or $a0, $zero, $zero",
        "bne $v0, $zero, 1b",
        "or $s0, $v0, $zero",
        "beq $zero, $zero, 4b",
        "nop",
        "6:",
        "ld $ra, 0($sp)",
        "ld $s0, 8($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "7:",
        "lui $v0, 0xa800",
        "beq $zero, $zero, 5b",
        "lui $v1, 0x20f1",
    )
}

/// `(list, node)`: between two calls of the empty hook, appends `node` to the list with head at +120 and tail at +128 of `list`, then calls `fn_428d0(list)`.
#[unsafe(export_name = "rb_fn_42864")]
#[unsafe(link_section = ".text.fn_42864")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_42864() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sd $ra, 16($sp)",
        "sd $s0, 0($sp)",
        "or $s0, $a0, $zero",
        "sd $s1, 8($sp)",
        "or $s1, $a1, $zero",
        "jal fn_84bf8",
        "sd $fp, 24($sp)",
        "ld $at, 120($s0)",
        "beq $at, $zero, 1f",
        "or $fp, $v0, $zero",
        "ld $v0, 128($s0)",
        "beq $zero, $zero, 2f",
        "sd $s1, 120($v0)",
        "1:",
        "sd $s1, 120($s0)",
        "2:",
        "sd $s1, 128($s0)",
        "sd $zero, 120($s1)",
        "jal fn_428d0",
        "or $a0, $s0, $zero",
        "ld $s0, 0($sp)",
        "ld $s1, 8($sp)",
        "jal fn_84bf8",
        "or $a0, $fp, $zero",
        "ld $ra, 16($sp)",
        "ld $fp, 24($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
    )
}

/// `(i, j, k)`: 0 when `fn_43128` refuses; 13 when `i` or `j` is 16 or more, `k` is 8 or more, the pointer in the table at `0x20f17dc0` is null or `j` equals bits 5:2 of its byte +1230; else 1.
#[unsafe(export_name = "rb_fn_432e0")]
#[unsafe(link_section = ".text.fn_432e0")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_432e0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -48",
        "sd $s1, 16($sp)",
        "lui $s1, 0xa800",
        "lui $t8, 0x20f1",
        "daddiu $s1, $s1, 0",
        "sd $a0, 8($sp)",
        "daddiu $t8, $t8, 7280",
        "dsll32 $s1, $s1, 0x0",
        "sd $a2, 0($sp)",
        "dadd $s1, $s1, $t8",
        "sd $ra, 32($sp)",
        "dsll $t8, $a0, 0x3",
        "daddiu $s1, $s1, 24912",
        "sd $s0, 24($sp)",
        "daddu $s1, $s1, $t8",
        "or $s0, $a1, $zero",
        "jal fn_43128",
        "ld $s1, 0($s1)",
        "ld $t8, 8($sp)",
        "beq $v0, $zero, 3f",
        "slti $t9, $s0, 16",
        "slti $t8, $t8, 16",
        "beq $t8, $zero, 1f",
        "addiu $v0, $zero, 13",
        "beq $t9, $zero, 1f",
        "ld $ra, 0($sp)",
        "slti $ra, $ra, 8",
        "beq $ra, $zero, 1f",
        "nop",
        "beq $s1, $zero, 1f",
        "nop",
        "lbu $at, 1230($s1)",
        "srl $at, $at, 0x2",
        "andi $at, $at, 0xf",
        "bne $s0, $at, 4f",
        "nop",
        "1:",
        "ld $ra, 32($sp)",
        "2:",
        "ld $s1, 16($sp)",
        "ld $s0, 24($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 48",
        "3:",
        "beq $zero, $zero, 1b",
        "or $v0, $zero, $zero",
        "4:",
        "addiu $v0, $zero, 1",
        "beq $zero, $zero, 2b",
        "ld $ra, 32($sp)",
    )
}

/// Once, while the word at flash address `0x9fcc1148` is zero: clears the two 22,152-byte records at `0x20f19120` with `fn_87f08`, sets each one's halfword +784 to -1 and increments the word.
#[unsafe(export_name = "rb_fn_497b0")]
#[unsafe(link_section = ".text.fn_497b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_497b0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0x0",
        "lui $v0, 0x9fcc",
        "daddiu $at, $at, 0",
        "daddiu $v0, $v0, -22784",
        "dsll32 $at, $at, 0x0",
        "dadd $at, $at, $v0",
        "lw $at, 27208($at)",
        "daddiu $sp, $sp, -16",
        "beq $at, $zero, 2f",
        "sd $ra, 0($sp)",
        "1:",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "2:",
        "ori $a1, $zero, 0xad10",
        "lui $a0, 0xa800",
        "lui $a2, 0x20f2",
        "daddiu $a0, $a0, 0",
        "daddiu $a2, $a2, -28384",
        "dsll32 $a0, $a0, 0x0",
        "jal fn_87f08",
        "dadd $a0, $a0, $a2",
        "lui $a1, 0x20f2",
        "daddiu $a1, $a1, -28384",
        "lui $a3, 0x20f2",
        "lui $a0, 0xa800",
        "daddiu $a0, $a0, 0",
        "lui $a2, 0xa800",
        "dsll32 $a0, $a0, 0x0",
        "daddiu $a2, $a2, 0",
        "daddiu $a3, $a3, 4384",
        "dsll32 $a2, $a2, 0x0",
        "dadd $a0, $a0, $a1",
        "dadd $a2, $a2, $a3",
        "ld $ra, 0($sp)",
        "addiu $a3, $zero, -1",
        "daddiu $a2, $a2, 11536",
        "3:",
        "daddiu $a0, $a0, 22152",
        "bne $a0, $a2, 3b",
        "sh $a3, -21368($a0)",
        "lui $a2, 0x0",
        "lui $a3, 0x9fcc",
        "daddiu $a2, $a2, 0",
        "daddiu $a3, $a3, -22784",
        "dsll32 $a2, $a2, 0x0",
        "dadd $a2, $a2, $a3",
        "lw $a1, 27208($a2)",
        "addiu $a1, $a1, 1",
        "beq $zero, $zero, 1b",
        "sw $a1, 27208($a2)",
    )
}

/// `(i)`: returns the doubleword at +816 of the 22,152-byte record `i` at `0x20f19120`; when its halfword +784 is -1 first asks `fn_49a40(0xc013, 35, i)` and fills the record from the answer.
#[unsafe(export_name = "rb_fn_498dc")]
#[unsafe(link_section = ".text.fn_498dc")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_498dc() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $t8, $zero, 22152",
        "dmultu $a0, $t8",
        "daddiu $sp, $sp, -32",
        "sd $s0, 8($sp)",
        "lui $s0, 0xa800",
        "lui $t8, 0x20f2",
        "daddiu $s0, $s0, 0",
        "daddiu $t8, $t8, -28384",
        "dsll32 $s0, $s0, 0x0",
        "dadd $s0, $s0, $t8",
        "mflo $t8",
        "daddu $s0, $s0, $t8",
        "lh $at, 784($s0)",
        "addiu $v0, $zero, -1",
        "sd $a0, 0($sp)",
        "beq $at, $v0, 2f",
        "sd $ra, 16($sp)",
        "ld $v0, 816($s0)",
        "1:",
        "ld $s0, 8($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
        "2:",
        "addiu $a1, $zero, 35",
        "ori $a0, $zero, 0xc013",
        "jal fn_49a40",
        "ld $a2, 0($sp)",
        "lui $a1, 0x40",
        "beq $v0, $zero, 3f",
        "ld $ra, 16($sp)",
        "addiu $a0, $zero, -16",
        "lw $at, 36($v0)",
        "sd $v0, 816($s0)",
        "sw $a1, 10404($s0)",
        "ld $a2, 0($sp)",
        "sh $a2, 786($s0)",
        "andi $at, $at, 0xf",
        "sw $at, 788($s0)",
        "lw $v1, 36($v0)",
        "and $v1, $v1, $a0",
        "or $at, $at, $v1",
        "sw $at, 10388($s0)",
        "3:",
        "sltu $v1, $zero, $v0",
        "beq $zero, $zero, 1b",
        "sh $v1, 784($s0)",
    )
}

/// `(out)`: after `fn_497b0()`, stores each non-zero answer of `fn_498dc` for slots 0 and 1 in `out`, counting it and calling `fn_488a0(slot)`; returns how many.
#[unsafe(export_name = "rb_fn_499a8")]
#[unsafe(link_section = ".text.fn_499a8")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_499a8() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sd $s0, 24($sp)",
        "sd $s1, 8($sp)",
        "sd $s2, 0($sp)",
        "sd $ra, 16($sp)",
        "jal fn_497b0",
        "or $s2, $a0, $zero",
        "or $s0, $zero, $zero",
        "or $s1, $zero, $zero",
        "1:",
        "jal fn_498dc",
        "or $a0, $s0, $zero",
        "bne $v0, $zero, 3f",
        "lui $v1, 0xa800",
        "addiu $at, $zero, 2",
        "2:",
        "addiu $s0, $s0, 1",
        "bne $s0, $at, 1b",
        "ld $ra, 16($sp)",
        "ld $s0, 24($sp)",
        "or $v0, $s1, $zero",
        "ld $s1, 8($sp)",
        "ld $s2, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
        "3:",
        "lui $a0, 0x20f2",
        "daddiu $v1, $v1, 0",
        "daddiu $a0, $a0, 4384",
        "dsll32 $v1, $v1, 0x0",
        "dadd $v1, $v1, $a0",
        "lw $a0, 11536($v1)",
        "daddiu $s2, $s2, 8",
        "addiu $s1, $s1, 1",
        "sd $v0, -8($s2)",
        "addiu $v0, $a0, 1",
        "sw $v0, 11536($v1)",
        "jal fn_488a0",
        "or $a0, $s0, $zero",
        "beq $zero, $zero, 2b",
        "addiu $at, $zero, 2",
    )
}

/// `(n)`: after `fn_5af84(n)`, returns the address `0x20f25eec + 4n`, first formatting `2 * answer / 1000000` into it with `fn_8be88` when its first byte is zero.
#[unsafe(export_name = "rb_fn_5b080")]
#[unsafe(link_section = ".text.fn_5b080")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_5b080() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sd $s0, 16($sp)",
        "sd $fp, 8($sp)",
        "sd $ra, 0($sp)",
        "jal fn_5af84",
        "or $fp, $a0, $zero",
        "lui $s0, 0xa800",
        "lui $t8, 0x20f2",
        "daddiu $s0, $s0, 0",
        "daddiu $t8, $t8, 24296",
        "dsll32 $s0, $s0, 0x0",
        "dadd $s0, $s0, $t8",
        "dsll $t8, $fp, 0x2",
        "daddiu $s0, $s0, 4",
        "daddu $s0, $s0, $t8",
        "lbu $at, 0($s0)",
        "beq $at, $zero, 2f",
        "ld $ra, 0($sp)",
        "1:",
        "ld $fp, 8($sp)",
        "or $v0, $s0, $zero",
        "ld $s0, 16($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
        "2:",
        "lui $a2, 0xf",
        "addu $a3, $v0, $v0",
        "ori $a2, $a2, 0x4240",
        "div $zero, $a3, $a2",
        "lui $a1, 0x0",
        "or $a0, $s0, $zero",
        "daddiu $a1, $a1, 0",
        "teq $a2, $zero, 0x7",
        "lui $a2, 0x9fca",
        "dsll32 $a1, $a1, 0x0",
        "daddiu $a2, $a2, -28208",
        "dadd $a1, $a1, $a2",
        "mflo $a2",
        "jal fn_8be88",
        "daddiu $a1, $a1, 16",
        "beq $zero, $zero, 1b",
        "ld $ra, 0($sp)",
    )
}

/// `(kind)`: `fn_61d6c()` when the word at +2144 of `0x20f268a8` is non-zero; else for kind 0, 3 or 15 the 4 bytes `fn_6b41c(104, 108 or 112, 4)` names, 0 for other kinds.
#[unsafe(export_name = "rb_fn_61ed8")]
#[unsafe(link_section = ".text.fn_61ed8")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_61ed8() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0xa800",
        "lui $v0, 0x20f2",
        "daddiu $at, $at, 0",
        "daddiu $v0, $v0, 26792",
        "dsll32 $at, $at, 0x0",
        "dadd $at, $at, $v0",
        "lw $at, 2144($at)",
        "addiu $v1, $zero, 15",
        "daddiu $sp, $sp, -16",
        "sd $ra, 8($sp)",
        "beq $at, $zero, 1f",
        "addiu $v0, $zero, 3",
        "jal fn_61d6c",
        "nop",
        "beq $zero, $zero, 2f",
        "or $a0, $v0, $zero",
        "1:",
        "beq $a0, $zero, 5f",
        "addiu $a1, $zero, 4",
        "beq $a0, $v0, 6f",
        "addiu $a1, $zero, 4",
        "beq $a0, $v1, 3f",
        "or $a0, $zero, $zero",
        "2:",
        "ld $ra, 8($sp)",
        "or $v0, $a0, $zero",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "3:",
        "addiu $a1, $zero, 4",
        "jal fn_6b41c",
        "addiu $a0, $zero, 112",
        "or $a0, $v0, $zero",
        "4:",
        "addiu $a2, $zero, 4",
        "jal fn_879a0",
        "daddiu $a1, $sp, 0",
        "beq $zero, $zero, 2b",
        "lw $a0, 0($sp)",
        "5:",
        "jal fn_6b41c",
        "addiu $a0, $zero, 104",
        "beq $zero, $zero, 4b",
        "or $a0, $v0, $zero",
        "6:",
        "jal fn_6b41c",
        "addiu $a0, $zero, 108",
        "beq $zero, $zero, 4b",
        "or $a0, $v0, $zero",
    )
}

/// `(kind, v)`: when the word at +2144 of the record at `0x20f268a8` is zero, calls `fn_6b45c(code, 4, v)` with code 104, 108 or 112 for kind 0, 3 or 15.
#[unsafe(export_name = "rb_fn_61f84")]
#[unsafe(link_section = ".text.fn_61f84")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_61f84() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0xa800",
        "lui $v0, 0x20f2",
        "daddiu $at, $at, 0",
        "daddiu $v0, $v0, 26792",
        "dsll32 $at, $at, 0x0",
        "dadd $at, $at, $v0",
        "lw $at, 2144($at)",
        "or $a2, $a1, $zero",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "bne $at, $zero, 1f",
        "addiu $v0, $zero, 3",
        "beq $a0, $zero, 4f",
        "addiu $a1, $zero, 4",
        "beq $a0, $v0, 5f",
        "addiu $v1, $zero, 15",
        "beq $a0, $v1, 3f",
        "addiu $a1, $zero, 4",
        "1:",
        "ld $ra, 0($sp)",
        "2:",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "3:",
        "jal fn_6b45c",
        "addiu $a0, $zero, 112",
        "beq $zero, $zero, 2b",
        "ld $ra, 0($sp)",
        "4:",
        "jal fn_6b45c",
        "addiu $a0, $zero, 104",
        "beq $zero, $zero, 2b",
        "ld $ra, 0($sp)",
        "5:",
        "addiu $a1, $zero, 4",
        "jal fn_6b45c",
        "addiu $a0, $zero, 108",
        "beq $zero, $zero, 2b",
        "ld $ra, 0($sp)",
    )
}

/// `(a)`: returns `a & 0x00ff_ffff_ffff_ffff`; for `a` at or above `0xffff_ffff_c000_0000` it first reports a message through `fn_80528`.
#[unsafe(export_name = "rb_fn_65440")]
#[unsafe(link_section = ".text.fn_65440")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_65440() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "addiu $a3, $zero, -1",
        "lui $v1, 0x9fc3",
        "dsll32 $a3, $a3, 0x1e",
        "addiu $v0, $zero, -1",
        "sltu $at, $a0, $a3",
        "dsrl $v0, $v0, 0x18",
        "daddiu $v1, $v1, 256",
        "sd $s0, 0($sp)",
        "bne $at, $zero, 3f",
        "or $s0, $a0, $zero",
        "ori $a1, $zero, 0xf000",
        "lui $a0, 0xc000",
        "dsll $a1, $a1, 0x10",
        "ori $a0, $a0, 0xfbf",
        "dsll32 $a0, $a0, 0x0",
        "or $a0, $a0, $a1",
        "sltu $8, $s0, $a0",
        "beq $8, $zero, 3f",
        "nop",
        "lui $v0, 0x0",
        "daddiu $v0, $v0, 0",
        "dsll32 $v0, $v0, 0x0",
        "dadd $v0, $v0, $v1",
        "sltu $a1, $v0, $a3",
        "sd $ra, 8($sp)",
        "bne $a1, $zero, 4f",
        "sltu $v1, $v0, $a0",
        "beq $v1, $zero, 4f",
        "addiu $v0, $zero, -1",
        "1:",
        "dsrl $v0, $v0, 0x18",
        "ld $ra, 8($sp)",
        "and $v0, $s0, $v0",
        "2:",
        "ld $s0, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "3:",
        "beq $zero, $zero, 2b",
        "and $v0, $s0, $v0",
        "4:",
        "lui $a0, 0x0",
        "lui $a1, 0x9fca",
        "daddiu $a0, $a0, 0",
        "daddiu $a1, $a1, -14664",
        "dsll32 $a0, $a0, 0x0",
        "jal fn_80528",
        "dadd $a0, $a0, $a1",
        "beq $zero, $zero, 1b",
        "addiu $v0, $zero, -1",
    )
}

/// `(name, p1, p2, p3)`: when `fn_86034(name)` finds a value, stores `fn_66308` of its bytes 0, 2 and 4 in `*p1`, `*p2` and `*p3` and returns 1, else 0.
#[unsafe(export_name = "rb_fn_66398")]
#[unsafe(link_section = ".text.fn_66398")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_66398() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -48",
        "sd $a1, 0($sp)",
        "sd $a2, 8($sp)",
        "sd $a3, 16($sp)",
        "sd $ra, 24($sp)",
        "jal fn_86034",
        "sd $s0, 32($sp)",
        "bne $v0, $zero, 2f",
        "or $s0, $v0, $zero",
        "or $a0, $zero, $zero",
        "1:",
        "ld $ra, 24($sp)",
        "or $v0, $a0, $zero",
        "ld $s0, 32($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 48",
        "2:",
        "jal fn_66308",
        "or $a0, $v0, $zero",
        "ld $at, 0($sp)",
        "daddiu $a0, $s0, 2",
        "jal fn_66308",
        "sw $v0, 0($at)",
        "ld $v1, 8($sp)",
        "daddiu $a0, $s0, 4",
        "jal fn_66308",
        "sw $v0, 0($v1)",
        "ld $a1, 16($sp)",
        "addiu $a0, $zero, 1",
        "beq $zero, $zero, 1b",
        "sw $v0, 0($a1)",
    )
}

/// `(r, g, b)`: 0 when the colour is nearer white than black (sum of squared distances, 32-bit), else 7.
#[unsafe(export_name = "rb_fn_6640c")]
#[unsafe(link_section = ".text.fn_6640c")]
#[inline(never)]
pub extern "C" fn nearer_white(r: u64, g: u64, b: u64) -> u64 {
    let sq = |x: u64| (x as i32).wrapping_mul(x as i32);
    let far = |x: u64| sq(255u32.wrapping_sub(x as u32) as u64);
    let white = far(r).wrapping_add(far(g)).wrapping_add(far(b));
    let black = sq(r).wrapping_add(sq(g)).wrapping_add(sq(b));
    if white < black { 0 } else { 7 }
}

/// Fills the record at `0x20f29cc8` with eight pointers into the flash's data and six halfwords, links it into the object the flash's pointer at +13208 names (+16) and returns it.
#[unsafe(export_name = "rb_fn_68784")]
#[unsafe(link_section = ".text.fn_68784")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_68784() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0x0",
        "lui $v1, 0x9fcd",
        "daddiu $at, $at, 0",
        "daddiu $v1, $v1, -4464",
        "dsll32 $at, $at, 0x0",
        "lui $v0, 0xa800",
        "dadd $at, $at, $v1",
        "daddiu $v0, $v0, 0",
        "lui $v1, 0x20f3",
        "ld $t9, 13208($at)",
        "dsll32 $v0, $v0, 0x0",
        "daddiu $v1, $v1, -25400",
        "dadd $v0, $v0, $v1",
        "sd $v0, 16($t9)",
        "addiu $t8, $zero, 3",
        "sh $t8, 90($v0)",
        "addiu $15, $zero, 14",
        "sh $15, 88($v0)",
        "daddiu $14, $at, 12448",
        "sd $14, 80($v0)",
        "daddiu $13, $at, 10616",
        "sd $13, 72($v0)",
        "addiu $12, $zero, 5",
        "sh $12, 66($v0)",
        "addiu $11, $zero, 23",
        "sh $11, 64($v0)",
        "daddiu $10, $at, 9856",
        "sd $10, 56($v0)",
        "daddiu $9, $at, 5920",
        "sd $9, 48($v0)",
        "addiu $a1, $zero, 4",
        "sh $a1, 42($v0)",
        "addiu $8, $zero, 20",
        "sh $8, 40($v0)",
        "daddiu $a3, $at, 5864",
        "sd $a3, 32($v0)",
        "daddiu $a2, $at, 5776",
        "sd $a2, 24($v0)",
        "sh $a1, 18($v0)",
        "addiu $a0, $zero, 17",
        "sh $a0, 16($v0)",
        "daddiu $v1, $at, 4256",
        "sd $v1, 8($v0)",
        "jr $ra",
        "sd $at, 0($v0)",
    )
}

/// Runs `fn_82c58`, `fn_66bb0` and `fn_91d30` on the record the flash's pointer at `0x9fcd2228` names, sets its byte +112 to 3 and calls the function its object names.
#[unsafe(export_name = "rb_fn_6de94")]
#[unsafe(link_section = ".text.fn_6de94")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_6de94() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $s0, 0($sp)",
        "lui $s0, 0x0",
        "lui $t8, 0x9fcd",
        "daddiu $s0, $s0, 0",
        "daddiu $t8, $t8, 8744",
        "dsll32 $s0, $s0, 0x0",
        "sd $ra, 8($sp)",
        "dadd $s0, $s0, $t8",
        "jal fn_82c58",
        "ld $a0, 0($s0)",
        "addiu $a1, $zero, 18181",
        "jal fn_66bb0",
        "ld $a0, 0($s0)",
        "jal fn_91d30",
        "nop",
        "ld $8, 0($s0)",
        "addiu $a3, $zero, 3",
        "sb $a3, 112($8)",
        "ld $a0, 0($s0)",
        "ld $a2, 0($a0)",
        "ld $a2, 0($a2)",
        "or $a1, $zero, $zero",
        "jalr $a2",
        "ld $a0, 8($a0)",
        "ld $ra, 8($sp)",
        "ld $s0, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// `(base, n)`: waits twice for the byte at +0x20008 to drop under 112, then stores `n << 12` (32 bits) with `0x61701 << 34` at +0x120400.
#[unsafe(export_name = "rb_fn_786e4")]
#[unsafe(link_section = ".text.fn_786e4")]
#[inline(never)]
pub unsafe extern "C" fn board_store_n(base: u64, n: u64) {
    unsafe {
        ready_wait(base + 0x2_0000);
        ready_wait(base + 0x2_0000);
        wr64(base + 0x12_0400, ((n as u32) << 12) as u64 | 0x6_1701 << 34);
    }
}

/// `(base, flag)`: waits for room (under 7 entries), sets byte +0x71c88 to 12 and writes `0xbb` (flag set) or `0x1bb` to +0x71f00.
#[unsafe(export_name = "rb_fn_78ed4")]
#[unsafe(link_section = ".text.fn_78ed4")]
#[inline(never)]
pub unsafe extern "C" fn board_cmd_bb(base: u64, flag: u64) {
    unsafe {
        fifo_wait(base, 7);
        let p = base + 0x7_0000;
        wr8(p + 7304, 12);
        wr32(p + 7936, if flag != 0 { 0xbb } else { 0x1bb });
    }
}

/// `(key, out1, out2)`: finds the record of `key` with `fn_4106c`, calls `fn_783ac(key)`, stores the halfwords at +32 and +34 of its +16 object in `*out1` and `*out2`, calls `fn_40ddc(key)`.
#[unsafe(export_name = "rb_fn_78fc0")]
#[unsafe(link_section = ".text.fn_78fc0")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_78fc0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -48",
        "sd $ra, 8($sp)",
        "sd $s0, 0($sp)",
        "or $s0, $a0, $zero",
        "sd $fp, 16($sp)",
        "or $fp, $a1, $zero",
        "jal fn_4106c",
        "sd $a2, 32($sp)",
        "sd $v0, 24($sp)",
        "jal fn_783ac",
        "or $a0, $s0, $zero",
        "ld $a0, 24($sp)",
        "lui $v1, 0x20f0",
        "daddiu $v1, $v1, 7048",
        "dsll $v0, $a0, 0x2",
        "lui $at, 0xa800",
        "dsubu $v0, $v0, $a0",
        "daddiu $at, $at, 0",
        "dsll $v0, $v0, 0x2",
        "dsll32 $at, $at, 0x0",
        "dsubu $v0, $v0, $a0",
        "dadd $at, $at, $v1",
        "dsll $v0, $v0, 0x3",
        "daddu $at, $at, $v0",
        "ld $v0, 16($at)",
        "lhu $v0, 32($v0)",
        "sw $v0, 0($fp)",
        "ld $at, 16($at)",
        "ld $v0, 32($sp)",
        "lhu $at, 34($at)",
        "or $a0, $s0, $zero",
        "jal fn_40ddc",
        "sw $at, 0($v0)",
        "ld $ra, 8($sp)",
        "ld $s0, 0($sp)",
        "ld $fp, 16($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 48",
    )
}

/// `(v)`: with the base the global at `0x20f2fa50` holds, stores two doublewords at +0x120400 (the global's word, then `v`), each after a ready wait.
#[unsafe(export_name = "rb_fn_7fcf8")]
#[unsafe(link_section = ".text.fn_7fcf8")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_7fcf8() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a3, 0xa800",
        "lui $8, 0x20f3",
        "daddiu $a3, $a3, 0",
        "daddiu $8, $8, -1456",
        "dsll32 $a3, $a3, 0x0",
        "dadd $a3, $a3, $8",
        "ld $8, 0($a3)",
        "lui $a2, 0x2",
        "daddu $a2, $8, $a2",
        "lw $at, 8($a2)",
        "andi $at, $at, 0xff",
        "sltiu $at, $at, 112",
        "bne $at, $zero, 2f",
        "lui $12, 0x6",
        "1:",
        "lw $9, 8($a2)",
        "andi $9, $9, 0xff",
        "sltiu $9, $9, 112",
        "beq $9, $zero, 1b",
        "nop",
        "lui $12, 0x6",
        "2:",
        "lwu $11, 12($a3)",
        "lui $9, 0x12",
        "ori $12, $12, 0x5701",
        "daddu $9, $8, $9",
        "dsll32 $12, $12, 0x2",
        "or $11, $11, $12",
        "sd $11, 1024($9)",
        "lw $10, 8($a2)",
        "andi $10, $10, 0xff",
        "sltiu $10, $10, 112",
        "bne $10, $zero, 4f",
        "dsll32 $14, $a0, 0x0",
        "3:",
        "lw $13, 8($a2)",
        "andi $13, $13, 0xff",
        "sltiu $13, $13, 112",
        "beq $13, $zero, 3b",
        "nop",
        "dsll32 $14, $a0, 0x0",
        "4:",
        "lui $15, 0x6",
        "dsrl32 $14, $14, 0x0",
        "ori $15, $15, 0x5741",
        "dsll32 $15, $15, 0x2",
        "or $14, $14, $15",
        "jr $ra",
        "sd $14, 1024($9)",
    )
}

/// `(out)`: when the board is ready stores that word with `0x65701 << 34` at +0x120400 of the base, then reads the word at +0x2c574 into `*out`.
#[unsafe(export_name = "rb_fn_7fdac")]
#[unsafe(link_section = ".text.fn_7fdac")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_7fdac() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a3, 0xa800",
        "lui $8, 0x20f3",
        "daddiu $a3, $a3, 0",
        "daddiu $8, $8, -1456",
        "dsll32 $a3, $a3, 0x0",
        "dadd $a3, $a3, $8",
        "ld $8, 0($a3)",
        "lui $a2, 0x2",
        "daddu $a2, $8, $a2",
        "lw $at, 8($a2)",
        "andi $at, $at, 0xff",
        "sltiu $at, $at, 112",
        "bne $at, $zero, 2f",
        "lui $12, 0x12",
        "1:",
        "lw $9, 8($a2)",
        "andi $9, $9, 0xff",
        "sltiu $9, $9, 112",
        "beq $9, $zero, 1b",
        "nop",
        "lui $12, 0x12",
        "2:",
        "lui $10, 0x2",
        "lui $13, 0x6",
        "ori $10, $10, 0xc574",
        "lwu $11, 12($a3)",
        "ori $13, $13, 0x5701",
        "ori $12, $12, 0x400",
        "daddu $12, $12, $8",
        "dsll32 $13, $13, 0x2",
        "daddu $10, $10, $8",
        "or $11, $11, $13",
        "sd $11, 0($12)",
        "lw $10, 0($10)",
        "jr $ra",
        "sw $10, 0($a0)",
    )
}

/// `(n)`: fills a new array of `n` words with `fn_7ff4c(fn_7fe68())`, passes it to `fn_80024`, `fn_41314` and `fn_7fb24`, and returns what `fn_80024` gave.
#[unsafe(export_name = "rb_fn_800fc")]
#[unsafe(link_section = ".text.fn_800fc")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_800fc() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -48",
        "sd $s0, 16($sp)",
        "sd $ra, 8($sp)",
        "addiu $a1, $zero, 4",
        "sd $s3, 0($sp)",
        "or $s3, $a0, $zero",
        "jal fn_81720",
        "sd $s2, 24($sp)",
        "or $s2, $v0, $zero",
        "blez $s3, 2f",
        "sd $s1, 32($sp)",
        "or $s0, $v0, $zero",
        "dsll $s1, $s3, 0x2",
        "daddu $s1, $v0, $s1",
        "1:",
        "jal fn_7fe68",
        "nop",
        "jal fn_7ff4c",
        "or $a0, $v0, $zero",
        "daddiu $s0, $s0, 4",
        "bne $s0, $s1, 1b",
        "sw $v0, -4($s0)",
        "2:",
        "or $a0, $s2, $zero",
        "ld $s1, 32($sp)",
        "jal fn_80024",
        "or $a1, $s3, $zero",
        "or $s0, $v0, $zero",
        "ld $s3, 0($sp)",
        "jal fn_41314",
        "or $a0, $s2, $zero",
        "or $a0, $s0, $zero",
        "ld $s2, 24($sp)",
        "jal fn_7fb24",
        "addiu $a1, $zero, 1",
        "ld $ra, 8($sp)",
        "or $v0, $s0, $zero",
        "ld $s0, 16($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 48",
    )
}

/// `(kind)`: the word `fn_4cea8` reads when `0x20f318f8` is non-zero; else for kind 1, whether the variable named at flash `0x9fca0bb0` starts with `g` or `G`.
#[unsafe(export_name = "rb_fn_8061c")]
#[unsafe(link_section = ".text.fn_8061c")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_8061c() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $v1, $zero, 6392",
        "addiu $v0, $zero, 0",
        "lui $at, 0xa800",
        "daddu $at, $at, $v0",
        "lui $v0, 0x20f3",
        "daddu $v0, $v0, $v1",
        "dsll32 $at, $at, 0x0",
        "dadd $at, $at, $v0",
        "lw $at, 0($at)",
        "daddiu $sp, $sp, -16",
        "bne $at, $zero, 2f",
        "sd $ra, 8($sp)",
        "addiu $v1, $zero, 1",
        "beq $a0, $v1, 6f",
        "or $v0, $zero, $zero",
        "1:",
        "beq $zero, $zero, 4f",
        "ld $ra, 8($sp)",
        "2:",
        "daddiu $a2, $sp, 0",
        "jal fn_4cea8",
        "addiu $a1, $zero, 29705",
        "bltz $v0, 5f",
        "lw $v0, 0($sp)",
        "3:",
        "ld $ra, 8($sp)",
        "4:",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "5:",
        "beq $zero, $zero, 3b",
        "or $v0, $zero, $zero",
        "6:",
        "addiu $a2, $zero, 2896",
        "addiu $a1, $zero, 0",
        "lui $a0, 0x0",
        "daddu $a0, $a0, $a1",
        "lui $a1, 0x9fca",
        "daddu $a1, $a1, $a2",
        "dsll32 $a0, $a0, 0x0",
        "dadd $a0, $a0, $a1",
        "addiu $a1, $zero, 96",
        "jal fn_86034",
        "daddu $a0, $a0, $a1",
        "beql $v0, $zero, 1b",
        "or $v0, $zero, $zero",
        "lbu $a0, 0($v0)",
        "addiu $a2, $zero, 103",
        "beq $a0, $a2, 7f",
        "addiu $a3, $zero, 71",
        "bne $a0, $a3, 1b",
        "or $v0, $zero, $zero",
        "7:",
        "beq $zero, $zero, 1b",
        "addiu $v0, $zero, 1",
    )
}

/// `(n)`: the next 16-byte-aligned block of the arena whose cursor is at `0x20f2fb08`, or 0 when `n` rounded up does not fit under the limit.
#[unsafe(export_name = "rb_fn_814d4")]
#[unsafe(link_section = ".text.fn_814d4")]
#[inline(never)]
pub unsafe extern "C" fn arena_alloc(n: u64) -> u64 {
    const REC: u64 = WIN + 0x20f2_fae8;
    unsafe {
        let cur = rd64(REC + 32);
        let limit = (WIN + 0x20f3_1b28).wrapping_add(rd32(0xffff_ffff_9fcd_6538) as i32 as i64 as u64);
        let next = cur.wrapping_add(n.wrapping_add(15) & !15);
        if next < limit {
            wr64(REC + 32, next);
            cur
        } else {
            0
        }
    }
}

/// Calls the callback at +48 of each node of the circular list at `0x20f2fb18`, with the node and 2.
#[unsafe(export_name = "rb_fn_82e7c")]
#[unsafe(link_section = ".text.fn_82e7c")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_82e7c() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $t9, $zero, -1256",
        "addiu $t8, $zero, 0",
        "daddiu $sp, $sp, -32",
        "sd $s0, 0($sp)",
        "lui $s0, 0xa800",
        "daddu $s0, $s0, $t8",
        "lui $t8, 0x20f3",
        "daddu $t8, $t8, $t9",
        "dsll32 $s0, $s0, 0x0",
        "dadd $s0, $s0, $t8",
        "ld $at, 0($s0)",
        "sd $ra, 8($sp)",
        "sd $s1, 16($sp)",
        "beq $at, $s0, 2f",
        "or $a0, $at, $zero",
        "1:",
        "ld $t9, 48($a0)",
        "addiu $a1, $zero, 2",
        "jalr $t9",
        "ld $s1, 0($a0)",
        "bne $s1, $s0, 1b",
        "or $a0, $s1, $zero",
        "2:",
        "ld $ra, 8($sp)",
        "ld $s0, 0($sp)",
        "ld $s1, 16($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
    )
}

/// Runs `fn_82e7c` when the list at `0x20f2fb18` has a first link, empties the list and clears bit 1 of the halfword at +136 of the record at its +16.
#[unsafe(export_name = "rb_fn_82ee4")]
#[unsafe(link_section = ".text.fn_82ee4")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_82ee4() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $t9, $zero, -1256",
        "addiu $t8, $zero, 0",
        "daddiu $sp, $sp, -16",
        "sd $s0, 0($sp)",
        "lui $s0, 0xa800",
        "daddu $s0, $s0, $t8",
        "lui $t8, 0x20f3",
        "daddu $t8, $t8, $t9",
        "dsll32 $s0, $s0, 0x0",
        "dadd $s0, $s0, $t8",
        "ld $a1, 16($s0)",
        "beq $a1, $zero, 2f",
        "ld $t9, 0($s0)",
        "beq $t9, $zero, 1f",
        "sd $ra, 8($sp)",
        "jal fn_82e7c",
        "nop",
        "ld $ra, 8($sp)",
        "ld $a1, 16($s0)",
        "1:",
        "sd $s0, 0($s0)",
        "sd $s0, 8($s0)",
        "lh $at, 136($a1)",
        "addiu $v0, $zero, -3",
        "and $at, $at, $v0",
        "sh $at, 136($a1)",
        "2:",
        "ld $s0, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// `(a, b, c)`: builds a 24-byte block on its frame and calls the function at +48 of the object at +24 of the record at `0x20f2fb18` with it.
#[unsafe(export_name = "rb_fn_8403c")]
#[unsafe(link_section = ".text.fn_8403c")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_8403c() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sh $zero, 12($sp)",
        "sh $zero, 14($sp)",
        "sh $zero, 16($sp)",
        "sh $zero, 18($sp)",
        "sh $a2, 10($sp)",
        "sh $a1, 8($sp)",
        "addiu $v1, $zero, -1256",
        "addiu $v0, $zero, 0",
        "lui $at, 0xa800",
        "daddu $at, $at, $v0",
        "dsll32 $at, $at, 0x0",
        "lui $v0, 0x20f3",
        "daddu $v0, $v0, $v1",
        "dadd $at, $at, $v0",
        "ld $v0, 24($at)",
        "sd $a0, 0($sp)",
        "addiu $a0, $a1, 15",
        "sra $v1, $a0, 0x3",
        "srl $v1, $v1, 0x1c",
        "addu $v1, $v1, $a0",
        "sra $v1, $v1, 0x4",
        "sh $v1, 20($sp)",
        "ld $v0, 48($v0)",
        "daddiu $a1, $sp, 0",
        "sd $ra, 24($sp)",
        "jalr $v0",
        "ld $a0, 32($at)",
        "ld $ra, 24($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
    )
}

/// `(str, arg)`: calls `fn_8e210(object, byte, arg)` for each byte of `str`, the object being the pointer at +16 of the record at `0x20f2fb18`.
#[unsafe(export_name = "rb_fn_8568c")]
#[unsafe(link_section = ".text.fn_8568c")]
#[unsafe(naked)]
pub unsafe extern "C" fn f_8568c() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sd $s0, 0($sp)",
        "or $s0, $a0, $zero",
        "lbu $8, 0($a0)",
        "sd $s1, 8($sp)",
        "or $s1, $a1, $zero",
        "beq $8, $zero, 2f",
        "sd $ra, 16($sp)",
        "addiu $a2, $zero, -1256",
        "1:",
        "addiu $a1, $zero, 0",
        "lui $a0, 0xa800",
        "daddu $a0, $a0, $a1",
        "lui $a1, 0x20f3",
        "daddu $a1, $a1, $a2",
        "or $a2, $s1, $zero",
        "dsll32 $a0, $a0, 0x0",
        "dadd $a0, $a0, $a1",
        "or $a1, $8, $zero",
        "jal fn_8e210",
        "ld $a0, 16($a0)",
        "addiu $a2, $zero, 1",
        "daddu $s0, $s0, $a2",
        "lbu $8, 0($s0)",
        "bne $8, $zero, 1b",
        "addiu $a2, $zero, -1256",
        "2:",
        "ld $ra, 16($sp)",
        "ld $s0, 0($sp)",
        "ld $s1, 8($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 32",
    )
}

/// `(dst, src, n)`: copies the string `src` into `dst` for at most `n` bytes, padding with NULs after its end; returns `dst`.
#[unsafe(export_name = "rb_fn_9051c")]
#[unsafe(link_section = ".text.fn_9051c")]
#[inline(never)]
pub unsafe extern "C" fn strncpy_pad(dst: u64, src: u64, n: u64) -> u64 {
    let n = n as i32 as i64 as u64;
    if (n as i64) <= 0 {
        return dst;
    }
    let mut i = 0;
    loop {
        let c = unsafe { rd8(src + i) };
        unsafe { wr8(dst + i, c) };
        i += 1;
        if c == 0 {
            while i < n {
                unsafe { wr8(dst + i, 0) };
                i += 1;
            }
            return dst;
        }
        if i == n {
            return dst;
        }
    }
}
