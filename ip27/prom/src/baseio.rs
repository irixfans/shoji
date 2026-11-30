//! baseio subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use crate::hw::{rd64, wr32, wr64};

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}



/// 0x0045f8: leaves the PROM for a loaded program. `entry` is called with `a`, `b` in a0 and a1 after the
/// cache clean-ups its `flags` ask for (bit 0, 1, 2: 0x3470, 0x34ec, 0x356c); a non-zero `stack` becomes the
/// stack pointer. The return address is kept in a saved register, as SGI's does, and never comes back here.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_045f8")]
#[unsafe(link_section = ".text.fn_045f8")]
pub unsafe extern "C" fn jump_to_program(_entry: u64, _a: u64, _b: u64, _flags: u64, _stack: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "move $19, $4",
        "move $20, $5",
        "move $21, $6",
        "move $22, $7",
        "move $23, $8",
        "move $16, $31",
        "andi $4, $22, 0x1",
        "beqz $4, 1f",
        "nop",
        "jal fn_03470",
        "nop",
        "1: andi $4, $22, 0x2",
        "beqz $4, 2f",
        "nop",
        "jal fn_034ec",
        "nop",
        "2: andi $4, $22, 0x4",
        "beqz $4, 3f",
        "nop",
        "jal fn_0356c",
        "nop",
        "3: move $31, $16",
        "move $4, $20",
        "move $5, $21",
        "beqz $23, 4f",
        "nop",
        "move $29, $23",
        "4: jr $19",
        "nop",
        // The next entry of SGI's image, the call of a routine with the saved registers kept in a block: stores
        // s0-s8 and ra at a0, calls a1 with a2, then restores them from the block and returns.
        "sd $16, 0($4)",
        "sd $17, 8($4)",
        "sd $18, 16($4)",
        "sd $19, 24($4)",
        "sd $20, 32($4)",
        "sd $21, 40($4)",
        "sd $22, 48($4)",
        "sd $23, 56($4)",
        "sd $30, 64($4)",
        "sd $31, 72($4)",
        "move $23, $4",
        "jalr $5",
        "move $4, $6",
        "move $4, $23",
        "ld $16, 0($4)",
        "ld $17, 8($4)",
        "ld $18, 16($4)",
        "ld $19, 24($4)",
        "ld $20, 32($4)",
        "ld $21, 40($4)",
        "ld $22, 48($4)",
        "ld $23, 56($4)",
        "ld $30, 64($4)",
        "ld $31, 72($4)",
        "jr $31",
        "nop",
        ".set pop",
    )
}

/// 0x2a674: `(rec, idx, addr, a3, a4)`: a segment of the program being loaded. With `addr` zero it is taken from the record's entry `idx` (doublewords at
/// +160, +168 and +176 of its 128 bytes) and must lie in the range its +168 and +176 give, or a line is printed and the answer is -1. Prints a line and
/// calls 0x45f8 on the address with `a3` and `a4`. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a674")]
#[unsafe(link_section = ".text.ovf.fn_2a674")]
pub unsafe extern "C" fn place_segment(rec: u64, idx: u64, addr: u64, a3: u64, a4: u64) -> i64 {
    unsafe {
        let mut keep = [a3, a4];
        let k = &mut keep as *mut [u64; 2] as *mut u64;
        core::ptr::write_volatile(k, a3);
        core::ptr::write_volatile(k.add(1), a4);
        let mut s0 = addr;
        if s0 == 0 {
            let e = rec + (idx << 7);
            let lo = rd64(e + 168);
            s0 = rd64(e + 160);
            if s0 < lo || s0 >= rd64(e + 176).wrapping_add(lo) {
                names::console_printf(g!(-32544) + 32216);
                return -1;
            }
        }
        names::debug_printf(g!(-32544) + 32256, s0);
        names::jump_to_program(s0, core::ptr::read_volatile(k), 0, 6, core::ptr::read_volatile(k.add(1)));
        0
    }
}

/// 0x2a718: `(rec, idx, src, dst, a4, a5)`: loads the entry `idx` of the program record. `src` and `dst` default to the entry's +152 plus `rec` and +168.
/// The kind in its +144 (low three bits) is 0, a copy of the +176 bytes rounded up to eight (0x549dc), or 3, a decompression (0x2a220) with the output
/// cursor, count and input pointer of the PROM's data set first; another kind prints a line naming it and gives -1. The checksum of the result (0x2a840 over +176 bytes)
/// must equal the entry's +192, or lines are printed and the answer is -1. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a718")]
#[unsafe(link_section = ".text.ovf.fn_2a718")]
pub unsafe extern "C" fn load_entry(rec: u64, idx: u64, src: u64, dst: u64, a4: u64, a5: u64) -> i64 {
    unsafe {
        let e = rec + (idx << 7);
        let src = if src == 0 { rd64(e + 152).wrapping_add(rec) } else { src };
        let dst = if dst == 0 { rd64(e + 168) } else { dst };
        let kind = rd64(e + 144) & 7;
        match kind {
            0 => {
                names::move_bytes(dst, src, (rd64(e + 176) + 7) & !7);
            }
            3 => {
                let d = g!(-32504);
                wr64(d + 28712, dst);
                wr32(d + 28704, 0);
                wr64(d + 28688, src);
                let r = names::inflate_stream(g!(-32488), g!(-32480), a4, a5 as i32 as i64 as u64);
                if r < 0 {
                    let msg = names::name_for_code(r as u64);
                    names::console_printf(g!(-32544) + 32072, msg);
                    return -1;
                }
            }
            _ => {
                names::console_printf(g!(-32544) + 32096, kind);
                return -1;
            }
        }
        let sum = names::byte_sum(dst, rd64(e + 176));
        if rd64(e + 192) != sum {
            names::console_printf(g!(-32544) + 32136);
            names::console_printf(g!(-32544) + 32184, rd64(e + 192), sum);
            return -1;
        }
        0
    }
}

/// 0x2a9a0: `(rec, name)`: when `name` starts with the seven characters of the PROM's text at +2088 and the record's doubleword at +72 is below 2,
/// prints a line and calls 0x2a544 on the local node. Gives 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a9a0")]
#[unsafe(link_section = ".text.ovf.fn_2a9a0")]
pub unsafe extern "C" fn check_name(rec: u64, name: u64) -> u64 {
    unsafe {
        if names::strncmp_words(name, g!(-32544) + 2088, 7) == 0 && rd64(rec + 72) < 2 {
            names::console_printf(g!(-32544) + 32288);
            names::mark_node_flag(names::node_number_5ac1c());
        }
        1
    }
}

/// 0x2aa0c: `(rec, key)`: the index of the first of the record's 128-byte entries (from +128, their number a doubleword at +120) that 0x4791c
/// accepts for `key`, or -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2aa0c")]
#[unsafe(link_section = ".text.ovf.fn_2aa0c")]
pub unsafe extern "C" fn find_entry(rec: u64, key: u64) -> i64 {
    unsafe {
        if rd64(rec + 120) == 0 {
            return -1;
        }
        let mut p = rec + 128;
        let mut i = 0u64;
        loop {
            if names::str_compare_unbounded(p, key) == 0 {
                return i as i64;
            }
            i += 1;
            if i >= rd64(rec + 120) {
                return -1;
            }
            p += 128;
        }
    }
}

/// 0x2aa8c: `(tab)`: prints each of the `tab[15]` entries of 128 bytes starting at `tab + 128`: the index and seven or eight of its fields, with two.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2aa8c")]
#[unsafe(link_section = ".text.fn_2aa8c")]
pub unsafe extern "C" fn dump_table() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "ld $5, 120($4)",
        "daddiu $29, $29, -128",
        "sltiu $1, $5, 7",
        "sd $4, 24($29)",
        "beq $1, $0, 5f",
        "sd $31, 40($29)",
        "sd $23, 56($29)",
        "sd $21, 64($29)",
        "sd $20, 88($29)",
        "sd $22, 96($29)",
        "sd $19, 104($29)",
        "sd $16, 80($29)",
        "sd $30, 48($29)",
        "sd $17, 72($29)",
        "beq $5, $0, 3f",
        "sd $18, 112($29)",
        "daddiu $17, $4, 128",
        "ld $30, -32544($28)",
        "or $16, $4, $0",
        "or $18, $0, $0",
        "daddiu $22, $30, 31976",
        "daddiu $3, $30, 32024",
        "sd $3, 8($29)",
        "daddiu $23, $30, 31928",
        "daddiu $2, $30, 32000",
        "sd $2, 16($29)",
        "daddiu $20, $30, 31904",
        "daddiu $1, $30, 32048",
        "sd $1, 0($29)",
        "daddiu $21, $30, 31880",
        "daddiu $31, $30, 31952",
        "sd $31, 32($29)",
        "daddiu $19, $30, 31856",
        "daddiu $30, $30, 31840",
        "1:",
        "or $4, $30, $0",
        "or $5, $18, $0",
        "jal fn_57844",
        "or $6, $17, $0",
        "or $4, $19, $0",
        "jal fn_57844",
        "ld $5, 144($16)",
        "or $4, $21, $0",
        "jal fn_57844",
        "ld $5, 152($16)",
        "or $4, $20, $0",
        "jal fn_57844",
        "ld $5, 160($16)",
        "or $4, $23, $0",
        "jal fn_57844",
        "ld $5, 168($16)",
        "ld $4, 32($29)",
        "jal fn_57844",
        "ld $5, 176($16)",
        "or $4, $22, $0",
        "jal fn_57844",
        "ld $5, 192($16)",
        "ld $4, 144($16)",
        "andi $4, $4, 0x7",
        "beq $4, $0, 2f",
        "ld $4, 0($29)",
        "ld $4, 16($29)",
        "jal fn_57844",
        "ld $5, 184($16)",
        "ld $4, 8($29)",
        "jal fn_57844",
        "ld $5, 200($16)",
        "ld $4, 0($29)",
        "2:",
        "jal fn_57844",
        "ld $5, 208($16)",
        "ld $5, 24($29)",
        "ld $5, 120($5)",
        "addiu $18, $18, 1",
        "sltu $5, $18, $5",
        "daddiu $17, $17, 128",
        "bne $5, $0, 1b",
        "daddiu $16, $16, 128",
        "3:",
        "ld $18, 112($29)",
        "ld $19, 104($29)",
        "ld $22, 96($29)",
        "ld $20, 88($29)",
        "ld $16, 80($29)",
        "ld $17, 72($29)",
        "ld $21, 64($29)",
        "ld $23, 56($29)",
        "ld $30, 48($29)",
        "or $2, $0, $0",
        "4:",
        "ld $31, 40($29)",
        "jr $31",
        "daddiu $29, $29, 128",
        "5:",
        "ld $4, -32544($28)",
        "jal fn_57844",
        "daddiu $4, $4, 31792",
        "beq $0, $0, 4b",
        "addiu $2, $0, -1",
    )
}

/// 0x47c9c: loads the BASEIO PROM: transfers its segment from the board's PROM, uncompresses it (0x2a718) and enters it (0x2a674). SGI's instructions:
/// the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_47c9c")]
#[unsafe(link_section = ".text.fn_47c9c")]
pub unsafe extern "C" fn load_baseio_prom(a0: u64, a1: u64, a2: u64) -> i64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-368",
        "sd $6,296($29)",
        "sd $31,312($29)",
        "sd $20,304($29)",
        "or $20,$4,$0",
        "sd $21,320($29)",
        "or $21,$5,$0",
        "jal fn_5ac1c",
        "sd $16,328($29)",
        "jal fn_478d0",
        "or $16,$2,$0",
        "andi $1,$21,0x1",
        "sd $1,272($29)",
        "sd $0,16($29)",
        "addiu $3,$0,1",
        "sw $3,8($29)",
        "sd $18,336($29)",
        "beq $1,$0,L47c9c_47dac",
        "sd $17,344($29)",
        "dsll32 $4,$2,0x10",
        "dsra32 $4,$4,0x10",
        "addiu $5,$0,-1",
        "beq $4,$5,L47c9c_48118",
        "dsll32 $18,$16,0x10",
        "dsra32 $18,$18,0x10",
        "lui $6,0x9200",
        "dsll32 $6,$6,0x0",
        "lui $7,0x8c0",
        "dsll32 $5,$4,0x0",
        "or $6,$6,$7",
        "dsll32 $18,$18,0x0",
        "daddu $5,$5,$6",
        "or $5,$18,$5",
        "sd $5,0($29)",
        "L47c9c_47d24:",
        "daddiu $5,$29,208",
        "lui $17,0xa800",
        "lui $24,0x130",
        "dsll32 $17,$17,0x0",
        "daddiu $4,$29,104",
        "or $17,$17,$24",
        "jal fn_5aee4",
        "or $17,$18,$17",
        "beq $2,$0,L47c9c_48080",
        "ld $11,0($29)",
        "jal fn_5af4c",
        "ld $4,208($29)",
        "lui $16,0xc000",
        "daddiu $16,$16,0",
        "lui $24,0x1fc6",
        "dsll32 $16,$16,0x0",
        "daddiu $24,$24,-8216",
        "dadd $16,$16,$24",
        "ld $5,0($29)",
        "jal fn_57844",
        "daddiu $4,$16,1832",
        "addiu $25,$0,5",
        "L47c9c_47d7c:",
        "andi $24,$21,0x5",
        "beq $24,$25,L47c9c_481e4",
        "addiu $4,$0,-1",
        "L47c9c_47d88:",
        "ld $20,304($29)",
        "ld $16,328($29)",
        "ld $31,312($29)",
        "ld $18,336($29)",
        "or $2,$4,$0",
        "ld $17,344($29)",
        "ld $21,320($29)",
        "jr $31",
        "daddiu $29,$29,368",
        "L47c9c_47dac:",
        "lui $17,0xc000",
        "lui $24,0x1fc7",
        "daddiu $17,$17,0",
        "daddiu $24,$24,19656",
        "dsll32 $17,$17,0x0",
        "dadd $17,$17,$24",
        "daddiu $17,$17,312",
        "L47c9c_47dc8:",
        "jal fn_2ac04",
        "or $4,$17,$0",
        "bltz $2,L47c9c_48264",
        "sll $0,$0,0x0",
        "beq $20,$0,L47c9c_48108",
        "or $4,$17,$0",
        "jal fn_2aa0c",
        "or $5,$20,$0",
        "bltz $2,L47c9c_4828c",
        "sd $19,352($29)",
        "dsll $19,$2,0x7",
        "daddu $19,$17,$19",
        "ld $24,144($19)",
        "andi $24,$24,0x7",
        "beq $24,$0,L47c9c_48208",
        "sd $2,288($29)",
        "ld $11,200($19)",
        "ld $10,184($19)",
        "L47c9c_47e10:",
        "or $4,$17,$0",
        "sd $11,248($29)",
        "daddiu $5,$19,128",
        "jal fn_2a9a0",
        "sd $10,240($29)",
        "ld $24,272($29)",
        "dsll32 $18,$16,0x10",
        "dsra32 $18,$18,0x10",
        "beq $24,$0,L47c9c_47ed4",
        "dsll32 $18,$18,0x0",
        "lui $16,0xc000",
        "daddiu $16,$16,0",
        "lui $24,0x1fc6",
        "dsll32 $16,$16,0x0",
        "daddiu $24,$24,-8216",
        "dadd $16,$16,$24",
        "jal fn_569cc",
        "daddiu $4,$16,1984",
        "lui $24,0xa800",
        "lui $25,0x130",
        "ld $7,240($29)",
        "ori $25,$25,0x1000",
        "dsll32 $24,$24,0x0",
        "daddiu $4,$29,0",
        "lw $5,156($19)",
        "or $24,$24,$25",
        "sll $7,$7,0x0",
        "or $24,$18,$24",
        "sd $24,232($29)",
        "sd $24,264($29)",
        "jal fn_2ac3c",
        "or $6,$24,$0",
        "ld $4,232($29)",
        "jal fn_2a840",
        "ld $5,240($29)",
        "ld $25,248($29)",
        "beq $2,$25,L47c9c_47f14",
        "sll $0,$0,0x0",
        "ld $19,352($29)",
        "jal fn_57844",
        "daddiu $4,$16,2032",
        "jal fn_58ac4",
        "addiu $4,$0,40",
        "or $6,$2,$0",
        "addiu $5,$0,40",
        "jal fn_58a40",
        "daddiu $4,$16,2072",
        "beq $0,$0,L47c9c_47d7c",
        "addiu $25,$0,5",
        "L47c9c_47ed4:",
        "lui $24,0x1fc6",
        "daddiu $24,$24,-8216",
        "lui $16,0xc000",
        "lui $1,0xc000",
        "lui $2,0x1fc7",
        "daddiu $1,$1,0",
        "ld $31,152($19)",
        "daddiu $2,$2,19656",
        "dsll32 $1,$1,0x0",
        "daddiu $16,$16,0",
        "dadd $1,$1,$2",
        "dsll32 $16,$16,0x0",
        "daddu $31,$31,$1",
        "dadd $16,$16,$24",
        "daddiu $31,$31,312",
        "sd $31,264($29)",
        "L47c9c_47f14:",
        "ld $10,168($19)",
        "addiu $11,$0,-11",
        "dsll32 $11,$11,0x1b",
        "sltu $24,$10,$11",
        "bne $24,$0,L47c9c_47f54",
        "addiu $12,$0,3",
        "dli $13,0xffa8",
        "addiu $12,$0,-1",
        "dsll $13,$13,0x10",
        "dsll32 $12,$12,0x0",
        "ori $13,$13,0x1",
        "or $12,$12,$13",
        "dsll32 $12,$12,0x8",
        "sltu $12,$10,$12",
        "bne $12,$0,L47c9c_47f98",
        "addiu $12,$0,3",
        "L47c9c_47f54:",
        "dsll32 $12,$12,0x19",
        "nor $12,$12,$0",
        "addiu $14,$0,-7",
        "and $12,$10,$12",
        "dsll32 $14,$14,0x1c",
        "sltu $14,$12,$14",
        "bne $14,$0,L47c9c_47fc8",
        "dli $14,0xff90",
        "addiu $13,$0,-1",
        "dsll $14,$14,0x10",
        "dsll32 $13,$13,0x0",
        "ori $14,$14,0x1",
        "or $13,$13,$14",
        "dsll32 $13,$13,0x8",
        "sltu $13,$12,$13",
        "beq $13,$0,L47c9c_47fc8",
        "sll $0,$0,0x0",
        "L47c9c_47f98:",
        "ld $24,160($19)",
        "addiu $15,$0,-1",
        "dsrl32 $15,$15,0x0",
        "and $24,$15,$24",
        "and $15,$15,$10",
        "or $24,$18,$24",
        "or $15,$18,$15",
        "or $24,$11,$24",
        "sd $24,280($29)",
        "or $15,$11,$15",
        "beq $0,$0,L47c9c_47ff4",
        "sd $15,256($29)",
        "L47c9c_47fc8:",
        "ld $25,160($19)",
        "lui $24,0xfff",
        "ori $24,$24,0xffff",
        "and $25,$24,$25",
        "and $24,$24,$10",
        "or $25,$18,$25",
        "or $24,$18,$24",
        "or $25,$11,$25",
        "sd $25,280($29)",
        "or $24,$11,$24",
        "sd $24,256($29)",
        "L47c9c_47ff4:",
        "or $4,$20,$0",
        "jal fn_4791c",
        "daddiu $5,$16,2088",
        "beq $2,$0,L47c9c_4800c",
        "daddiu $6,$16,2096",
        "or $6,$20,$0",
        "L47c9c_4800c:",
        "ld $25,144($19)",
        "andi $25,$25,0x7",
        "daddiu $5,$16,2144",
        "beq $25,$0,L47c9c_48028",
        "ld $19,352($29)",
        "ld $19,352($29)",
        "daddiu $5,$16,2128",
        "L47c9c_48028:",
        "jal fn_569cc",
        "daddiu $4,$16,2112",
        "or $4,$17,$0",
        "lui $9,0xf",
        "lui $8,0xa800",
        "ld $5,288($29)",
        "lui $10,0x190",
        "dsll32 $8,$8,0x0",
        "ld $6,264($29)",
        "ori $9,$9,0xff00",
        "or $8,$8,$10",
        "ld $7,256($29)",
        "jal fn_2a718",
        "or $8,$18,$8",
        "bltz $2,L47c9c_482b8",
        "andi $9,$21,0x2",
        "beq $9,$0,L47c9c_480d0",
        "daddiu $4,$16,2176",
        "jal fn_57844",
        "ld $5,280($29)",
        "beq $0,$0,L47c9c_47d88",
        "or $4,$0,$0",
        "L47c9c_48080:",
        "lui $12,0xff00",
        "and $11,$11,$12",
        "daddiu $6,$29,220",
        "daddiu $5,$29,216",
        "lw $10,36($11)",
        "daddiu $4,$29,0",
        "lui $12,0x8000",
        "or $10,$10,$12",
        "jal fn_2ad8c",
        "sw $10,36($11)",
        "bltz $2,L47c9c_48214",
        "addiu $7,$0,4096",
        "L47c9c_480b0:",
        "or $6,$17,$0",
        "or $5,$0,$0",
        "jal fn_2ac3c",
        "daddiu $4,$29,0",
        "jal fn_5af4c",
        "ld $4,208($29)",
        "beq $0,$0,L47c9c_47dc8",
        "sll $0,$0,0x0",
        "L47c9c_480d0:",
        "jal fn_03aac",
        "ld $18,288($29)",
        "or $4,$17,$0",
        "or $5,$18,$0",
        "ld $6,280($29)",
        "ld $7,296($29)",
        "jal fn_2a674",
        "or $8,$0,$0",
        "bgez $2,L47c9c_47d7c",
        "addiu $25,$0,5",
        "jal fn_57844",
        "daddiu $4,$16,2208",
        "beq $0,$0,L47c9c_47d7c",
        "addiu $25,$0,5",
        "L47c9c_48108:",
        "jal fn_2aa8c",
        "or $4,$17,$0",
        "beq $0,$0,L47c9c_47d88",
        "or $4,$0,$0",
        "L47c9c_48118:",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "jal fn_5ac1c",
        "sd $2,224($29)",
        "jal fn_5ac1c",
        "or $17,$2,$0",
        "jal fn_5ac1c",
        "or $18,$2,$0",
        "addiu $7,$0,-53",
        "ld $5,224($29)",
        "dsll32 $7,$7,0x19",
        "dsll32 $5,$5,0x0",
        "dsll32 $8,$17,0x0",
        "daddu $5,$7,$5",
        "dsll32 $6,$18,0x0",
        "ori $5,$5,0x2000",
        "addiu $9,$0,-1",
        "daddu $6,$7,$6",
        "ld $5,72($5)",
        "dsrl $9,$9,0x18",
        "ori $6,$6,0x2000",
        "daddu $8,$7,$8",
        "ld $6,72($6)",
        "and $5,$5,$9",
        "or $5,$5,$8",
        "dsll32 $8,$2,0x0",
        "and $6,$6,$9",
        "lw $5,16($5)",
        "daddu $7,$7,$8",
        "or $6,$6,$7",
        "daddu $5,$5,$6",
        "ld $4,0($5)",
        "beq $4,$0,L47c9c_482c8",
        "dsll32 $18,$16,0x10",
        "dsra32 $18,$18,0x10",
        "lh $6,32($5)",
        "dsrl $9,$4,0x18",
        "dsll32 $6,$6,0x0",
        "andi $9,$9,0xff",
        "sll $9,$9,0x0",
        "dsll $9,$9,0x18",
        "lui $7,0x9200",
        "dsll32 $7,$7,0x0",
        "lui $8,0xc0",
        "daddu $6,$6,$9",
        "or $7,$7,$8",
        "dsll32 $18,$18,0x0",
        "daddu $6,$6,$7",
        "or $6,$18,$6",
        "beq $0,$0,L47c9c_47d24",
        "sd $6,0($29)",
        "L47c9c_481e4:",
        "jal fn_57844",
        "daddiu $4,$16,2232",
        "or $4,$20,$0",
        "addiu $5,$0,-2",
        "ld $6,296($29)",
        "jal fn_47c9c",
        "and $5,$21,$5",
        "beq $0,$0,L47c9c_47d88",
        "or $4,$2,$0",
        "L47c9c_48208:",
        "ld $11,192($19)",
        "beq $0,$0,L47c9c_47e10",
        "ld $10,176($19)",
        "L47c9c_48214:",
        "daddiu $6,$29,220",
        "daddiu $5,$29,216",
        "daddiu $4,$29,0",
        "addiu $7,$0,2",
        "jal fn_2ad8c",
        "sw $7,8($29)",
        "bgez $2,L47c9c_480b0",
        "addiu $7,$0,4096",
        "jal fn_5af4c",
        "ld $4,208($29)",
        "lui $16,0xc000",
        "daddiu $16,$16,0",
        "lui $24,0x1fc6",
        "dsll32 $16,$16,0x0",
        "daddiu $24,$24,-8216",
        "dadd $16,$16,$24",
        "jal fn_57844",
        "daddiu $4,$16,1888",
        "beq $0,$0,L47c9c_47d7c",
        "addiu $25,$0,5",
        "L47c9c_48264:",
        "lui $16,0xc000",
        "daddiu $16,$16,0",
        "lui $24,0x1fc6",
        "dsll32 $16,$16,0x0",
        "daddiu $24,$24,-8216",
        "dadd $16,$16,$24",
        "jal fn_57844",
        "daddiu $4,$16,1928",
        "beq $0,$0,L47c9c_47d7c",
        "addiu $25,$0,5",
        "L47c9c_4828c:",
        "lui $16,0xc000",
        "lui $24,0x1fc6",
        "daddiu $16,$16,0",
        "daddiu $24,$24,-8216",
        "dsll32 $16,$16,0x0",
        "or $5,$20,$0",
        "dadd $16,$16,$24",
        "jal fn_57844",
        "daddiu $4,$16,1960",
        "beq $0,$0,L47c9c_47d7c",
        "addiu $25,$0,5",
        "L47c9c_482b8:",
        "jal fn_57844",
        "daddiu $4,$16,2152",
        "beq $0,$0,L47c9c_47d88",
        "addiu $4,$0,-1",
        "L47c9c_482c8:",
        "lui $4,0xc000",
        "daddiu $4,$4,0",
        "lui $5,0x1fc6",
        "dsll32 $4,$4,0x0",
        "daddiu $5,$5,-8216",
        "dadd $4,$4,$5",
        "jal fn_57844",
        "daddiu $4,$4,1784",
        "beq $0,$0,L47c9c_47d88",
        "addiu $4,$0,-1",
        ".set pop",
    )
}

/// 0x27ddc: `(node)`: finds the first base I/O board of the node (`-1` is the running node) that is flagged and has a
/// component with bit 5 of its byte 2 set, and returns the address of its widget in uncached space, or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27ddc")]
#[unsafe(link_section = ".text.fn_27ddc")]
pub unsafe extern "C" fn find_baseio_widget(node: u64) -> u64 {

    use crate::hw::{rd32, rd64, rd8};
    const MASK: u64 = 0xff_ffff_ffff;
    const KERNEL_SPACE: u64 = 0x9600_0000_0000_0000;
    unsafe {
        let node = if node == !0 { names::node_number_5ac1c() as u16 as i16 as i64 as u64 } else { node };
        let base = KERNEL_SPACE.wrapping_add(node << 32);
        let hub_base = rd64((base | 0x2000) + 0x48) & MASK;
        let first = rd32((base | hub_base) + 0x14) as i32 as i64 as u64;
        let mut list = if first == 0 { 0 } else { first.wrapping_add(node << 32) & MASK | KERNEL_SPACE };
        let (board, comp) = loop {
            if list == 0 {
                return 0;
            }
            let b = names::find_in_list(list, 0x21);
            if b == 0 {
                return 0;
            }
            if rd8(b + 9) & 0x10 != 0 {
                let c = names::next_board_entry(b, 0, 6);
                if c != 0 && rd8(c + 2) & 0x20 != 0 {
                    break (b, c);
                }
            }
            let next = rd32(b) as i32 as i64 as u64;
            list = if next == 0 { 0 } else { next.wrapping_add(((b >> 32) & 0xff) << 32) & MASK | KERNEL_SPACE };
        };
        let _ = board;
        let slot = rd8(comp + 0x18) as u64;
        let widget = rd8(comp + 0x20) as u64;
        let packed = node << 48 | widget << 40 | slot << 32;
        let region = if (slot as u32) < 2 { slot * 0x20_0000 + 0x20_0000 } else { slot * 0x10_0000 + 0x40_0000 };
        ((packed >> 39) & 1) << 19 | region | (((packed as i64) >> 48) << 32) as u64 + widget * 0x100_0000 + 0x9200_0000_0000_0000
    }
}
