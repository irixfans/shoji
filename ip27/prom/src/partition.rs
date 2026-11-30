//! partition subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// A constant loaded where it is used, so the compiler holds no callee-saved register for it across a call.
macro_rules! k {
    ($v:expr) => {{
        let r: u64;
        unsafe { asm!("dli {r}, {v}", r = out(reg) r, v = const (($v) as u64 as i64), options(nostack, preserves_flags)) };
        r
    }};
}

/// The pool's address plus an offset, formed where it is used so the compiler keeps no spill slot for it.
macro_rules! at {
    ($base:expr, $off:expr) => {{
        let r: u64;
        unsafe { asm!("daddiu {r}, {b}, {o}", r = out(reg) r, b = in(reg) $base, o = const $off, options(nostack, preserves_flags)) };
        r
    }};
}

/// A base plus an offset formed where it is used, so the compiler keeps no register for it across a call.
macro_rules! at_al {
    ($base:expr, $off:expr) => {{
        let r: u64;
        unsafe { asm!("daddiu {r}, {b}, {o}", r = out(reg) r, b = in(reg) $base, o = const $off, options(nostack, preserves_flags)) };
        r
    }};
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

/// The entries of `blk` from index 1 that are kind 1 and neither bit 16 nor bit 28 of the flag word excludes: 0x39124 on each with
/// (`flag`, `arg`); a failure ends the walk with its answer, and an entry with bit 30 and a non-zero byte +11 prints a line.
#[inline(always)]
unsafe fn walk(blk: u64, flag: u64, arg: u64) -> i64 {
    unsafe {
        if lw(blk + 8) < 2 {
            return 0;
        }
        let mut i = 1u64;
        let mut e = blk + 512;
        loop {
            if rd8(e + 32) == 1 {
                let f = rd32(e + 36);
                if f & 0x1_0000 == 0 && f & 0x1000_0000 == 0 {
                    let r = names::wait_link_partner(blk, i, flag, arg);
                    if r < 0 {
                        return r;
                    }
                    if rd32(e + 36) & 0x4000_0000 != 0 {
                        let b = rd8(e + 43);
                        if b != 0 {
                            names::console_printf(g!(-31104) + 1224, rd8(e + 44) as u64, b as u64);
                        }
                    }
                }
            }
            i += 1;
            if i as i64 >= lw(blk + 8) {
                return 0;
            }
            e += 512;
        }
    }
}

/// Sets one bit of the Hub scratch register.
#[inline(always)]
unsafe fn set_bit(b: u32) {
    unsafe {
        let r = g!(-30920);
        wr64(r, rd64(r) | (1u64 << b));
    }
}

/// Mode 2 with no candidate: sets bit 20 of the scratch register and, when the flag word is set, the variable naming the choice.
#[inline(always)]
unsafe fn mode2_none(text: u64, pool: u64) {
    unsafe {
        let r = g!(-30920);
        wr64(r, rd64(r) | 0x10_0000);
        let flag = g!(-30880);
        if rd32(flag) == 0 {
            return;
        }
        names::format_string(text, pool + 368, 1);
        let node = names::node_number_5ac1c();
        let name = if rd32(flag) != 0 { pool + 376 } else { pool + 392 };
        names::set_variable(node, name, text, 0);
    }
}

#[inline(always)]
unsafe fn lh(a: u64) -> i64 {
    unsafe { rd16(a) as i16 as i64 }
}



/// 0x2a544: `(nasid)`: with -1 first asks 0x5ac1c for the local node.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2a544")]
#[unsafe(link_section = ".text.fn_2a544")]
pub unsafe extern "C" fn mark_node_flag() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $1, $0, -1",
        "daddiu $29, $29, -16",
        "beq $4, $1, 7f",
        "sd $31, 0($29)",
        "1:",
        "dsll32 $2, $4, 0x0",
        "addiu $9, $0, -53",
        "dsll32 $9, $9, 0x19",
        "daddu $7, $9, $2",
        "ori $10, $7, 0x2000",
        "addiu $8, $0, -1",
        "ld $10, 72($10)",
        "dsrl $8, $8, 0x18",
        "and $10, $10, $8",
        "or $7, $7, $10",
        "lw $7, 20($7)",
        "beq $7, $0, 5f",
        "or $4, $0, $0",
        "daddu $4, $7, $2",
        "and $4, $8, $4",
        "or $4, $9, $4",
        "2:",
        "jal fn_45884",
        "addiu $5, $0, 33",
        "beq $2, $0, 4f",
        "ld $4, -32512($28)",
        "or $4, $2, $0",
        "or $5, $0, $0",
        "jal fn_474a8",
        "addiu $6, $0, 6",
        "beq $2, $0, 6f",
        "ld $4, -32512($28)",
        "lbu $5, 2($2)",
        "ori $5, $5, 0x20",
        "sb $5, 2($2)",
        "addiu $2, $0, 1",
        "3:",
        "ld $31, 0($29)",
        "jr $31",
        "daddiu $29, $29, 16",
        "4:",
        "jal fn_57844",
        "daddiu $4, $4, 20680",
        "beq $0, $0, 3b",
        "or $2, $0, $0",
        "5:",
        "beq $0, $0, 2b",
        "nop",
        "6:",
        "jal fn_57844",
        "daddiu $4, $4, 20680",
        "beq $0, $0, 3b",
        "addiu $2, $0, 1",
        "7:",
        "jal fn_5ac1c",
        "nop",
        "dsll32 $4, $2, 0x10",
        "beq $0, $0, 1b",
        "dsra32 $4, $4, 0x10",
    )
}

/// 0x2a614: `(nasid)`: the number the node's variable `XboxNasid` (the name at gp-32552 plus 27888) holds, as a signed halfword; its default is "-1".
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a614")]
#[unsafe(link_section = ".text.ovf.fn_2a614")]
pub unsafe extern "C" fn node_number(nasid: u64) -> i64 {
    unsafe {
        let mut text = MaybeUninit::<[u64; 2]>::uninit();
        asm!("/* {0} */", in(reg) text.as_mut_ptr(), options(nostack));
        let buf = text.as_mut_ptr() as u64;
        names::format_string(buf, g!(-32544) + 368, u64::MAX);
        names::env_lookup(nasid, g!(-32552) + 27888, at_al!(buf, 8), buf, 0);
        (names::parse_decimal(at_al!(buf, 8)) as u64) as i16 as i64
    }
}

/// 0x2c2d4: `(nasid, mask)`: for each of the two bits of `mask`, sets a doubleword to 1 in the node's block at +80 or +88 and calls 0x5ac1c with the bit's.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2c2d4")]
#[unsafe(link_section = ".text.fn_2c2d4")]
pub unsafe extern "C" fn set_node_flags() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -64",
        "sd $31, 40($29)",
        "sd $17, 16($29)",
        "ld $17, -30856($28)",
        "sd $16, 32($29)",
        "sd $21, 8($29)",
        "addiu $8, $0, 2",
        "or $21, $4, $0",
        "sd $20, 48($29)",
        "or $20, $5, $0",
        "or $16, $0, $0",
        "sd $19, 56($29)",
        "addiu $19, $0, 1",
        "sd $18, 24($29)",
        "dsll32 $18, $4, 0x0",
        "sllv $1, $19, $16",
        "1:",
        "and $1, $20, $1",
        "beq $1, $0, 2f",
        "addiu $2, $0, 80",
        "addiu $3, $0, 88",
        ".word 0x0070100b",
        "daddu $2, $18, $2",
        "sltu $3, $0, $16",
        "sd $3, 0($29)",
        "daddu $2, $17, $2",
        "jal fn_5ac1c",
        "sd $19, 0($2)",
        "ld $4, 0($29)",
        "beq $21, $2, 2f",
        "addiu $8, $0, 2",
        "addiu $5, $0, 120",
        "addiu $3, $0, 112",
        ".word 0x00a4180b",
        "daddu $3, $18, $3",
        "daddu $3, $17, $3",
        "sd $19, 0($3)",
        "2:",
        "addiu $16, $16, 1",
        "bne $16, $8, 1b",
        "sllv $1, $19, $16",
        "ld $16, 32($29)",
        "ld $17, 16($29)",
        "ld $18, 24($29)",
        "ld $31, 40($29)",
        "ld $19, 56($29)",
        "ld $20, 48($29)",
        "ld $21, 8($29)",
        "jr $31",
        "daddiu $29, $29, 64",
    )
}

/// 0x393cc: `(nasid, rec)`: when bits 33:32 of the node's register at +24 of the PROM's base (gp-30808) are not zero, swaps the three pairs of
/// adjacent 3-bit fields at bits 8:6 and 11:9, 14:12 and 17:15, 20:18 and 23:21, writes it back and swaps the halfwords at +60 and +62 of the record
/// 0x474a8 finds for `rec`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_393cc")]
#[unsafe(link_section = ".text.fn_393cc")]
pub unsafe extern "C" fn swap_fields(nasid: u64, rec: u64) {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 1]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let reg = g!(-30808) + (nasid << 32) + 24;
        let mut w = rd64(reg);
        if (w >> 32) & 3 == 0 {
            return;
        }
        let mut lo = 6u32;
        while lo < 21 {
            let hi = lo + 3;
            let (a, b) = ((w >> lo) & 7, (w >> hi) & 7);
            w = (w & !((7u64 << lo) | (7u64 << hi))) | (a << hi) | (b << lo);
            lo += 6;
        }
        wr64(reg, w);
        let r = names::next_board_entry(rec, 0, 3);
        if r != 0 {
            let (x, y) = (rd16(r + 60), rd16(r + 62));
            wr16(r + 62, x);
            wr16(r + 60, y);
        }
    }
}

/// 0x484c0: with the word at 0x9000_0000_1000_0090 set, finds among the hubs of the first entry's group the one that passes 0x50fc0 (after 0x39508), else
/// keeps the default, and records it on the group with 0x394bc. SGI's instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_484c0")]
#[unsafe(link_section = ".text.fn_484c0")]
pub unsafe extern "C" fn choose_xbox_nasid(blk: u64, default: i64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-64",
        "sd $31,16($29)",
        "sd $16,8($29)",
        "lui $1,0x9000",
        "lui $2,0x1000",
        "sd $17,48($29)",
        "ori $2,$2,0x90",
        "dsll32 $1,$1,0x0",
        "sd $18,40($29)",
        "or $1,$1,$2",
        "lw $1,0($1)",
        "sd $20,32($29)",
        "addiu $5,$0,-1",
        "sd $19,56($29)",
        "or $19,$4,$0",
        "beq $1,$0,L484c0_48610",
        "sd $21,24($29)",
        "lw $8,8($4)",
        "or $17,$0,$0",
        "blez $8,L484c0_48610",
        "lbu $20,40($4)",
        "or $16,$4,$0",
        "or $21,$5,$0",
        "addiu $18,$0,1",
        "dsll $4,$8,0x9",
        "daddu $4,$19,$4",
        "L484c0_48528:",
        "beq $0,$0,L484c0_48544",
        "lbu $7,32($16)",
        "L484c0_48530:",
        "daddiu $16,$16,512",
        "sltu $6,$16,$4",
        "beq $6,$0,L484c0_4859c",
        "addiu $17,$17,1",
        "lbu $7,32($16)",
        "L484c0_48544:",
        "bne $18,$7,L484c0_48530",
        "sll $0,$0,0x0",
        "lbu $9,40($16)",
        "bne $20,$9,L484c0_48530",
        "sll $0,$0,0x0",
        "lh $4,34($16)",
        "jal fn_39508",
        "sd $4,0($29)",
        "jal fn_50fc0",
        "ld $4,0($29)",
        "lw $8,8($19)",
        "addiu $5,$0,-1",
        "ld $25,0($29)",
        "addiu $17,$17,1",
        "dsll $4,$8,0x9",
        "slt $24,$17,$8",
        "movz $25,$21,$2",
        "daddiu $16,$16,512",
        "dsll32 $21,$25,0x10",
        "daddu $4,$19,$4",
        "bne $24,$0,L484c0_48528",
        "dsra32 $21,$21,0x10",
        "L484c0_4859c:",
        "beq $21,$5,L484c0_48614",
        "ld $16,8($29)",
        "blez $8,L484c0_48610",
        "or $17,$0,$0",
        "or $16,$19,$0",
        "dsll $4,$8,0x9",
        "daddu $4,$19,$4",
        "L484c0_485b8:",
        "beq $0,$0,L484c0_485d4",
        "lbu $6,32($16)",
        "L484c0_485c0:",
        "daddiu $16,$16,512",
        "sltu $5,$16,$4",
        "beq $5,$0,L484c0_48610",
        "addiu $17,$17,1",
        "lbu $6,32($16)",
        "L484c0_485d4:",
        "bne $18,$6,L484c0_485c0",
        "sll $0,$0,0x0",
        "lbu $7,40($16)",
        "bne $20,$7,L484c0_485c0",
        "sll $0,$0,0x0",
        "lh $4,34($16)",
        "jal fn_394bc",
        "or $5,$21,$0",
        "lw $8,8($19)",
        "addiu $17,$17,1",
        "slt $9,$17,$8",
        "daddiu $16,$16,512",
        "dsll $4,$8,0x9",
        "bne $9,$0,L484c0_485b8",
        "daddu $4,$19,$4",
        "L484c0_48610:",
        "ld $16,8($29)",
        "L484c0_48614:",
        "ld $17,48($29)",
        "ld $18,40($29)",
        "ld $31,16($29)",
        "ld $19,56($29)",
        "ld $20,32($29)",
        "ld $21,24($29)",
        "jr $31",
        "daddiu $29,$29,64",
        ".set pop",
    )
}

/// 0x48634: the memory-disable settings and master announcement: DisableMemSz, DisableMemMask, and "No other nodes present; becoming %s master". SGI's
/// instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_48634")]
#[unsafe(link_section = ".text.fn_48634")]
pub unsafe extern "C" fn announce_master(blk: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-144",
        "sd $18,96($29)",
        "sd $19,104($29)",
        "sd $20,112($29)",
        "sd $31,120($29)",
        "sd $21,128($29)",
        "lw $2,8($4)",
        "sd $22,80($29)",
        "or $22,$4,$0",
        "sd $17,88($29)",
        "or $17,$0,$0",
        "blez $2,L48634_48800",
        "sd $16,136($29)",
        "addiu $18,$0,1",
        "or $19,$0,$0",
        "or $21,$0,$0",
        "lui $5,0x1fc6",
        "lui $3,0x1fc6",
        "daddiu $3,$3,24552",
        "daddiu $5,$5,-8216",
        "or $16,$4,$0",
        "lui $4,0xc000",
        "lui $1,0xc000",
        "daddiu $4,$4,0",
        "daddiu $1,$1,0",
        "dsll32 $4,$4,0x0",
        "dsll32 $1,$1,0x0",
        "dadd $4,$4,$5",
        "dadd $1,$1,$3",
        "daddiu $4,$4,11800",
        "sd $4,64($29)",
        "daddiu $1,$1,24888",
        "beq $0,$0,L48634_486d0",
        "sd $1,72($29)",
        "L48634_486bc:",
        "lw $2,8($22)",
        "L48634_486c0:",
        "addiu $17,$17,1",
        "slt $5,$17,$2",
        "beq $5,$0,L48634_48760",
        "daddiu $16,$16,512",
        "L48634_486d0:",
        "lbu $6,32($16)",
        "bne $18,$6,L48634_486c0",
        "sll $0,$0,0x0",
        "lw $4,36($16)",
        "lui $7,0x1000",
        "and $7,$7,$4",
        "bne $7,$0,L48634_486c0",
        "lui $8,0x8000",
        "and $8,$8,$4",
        "bne $8,$0,L48634_486c0",
        "addiu $7,$0,-53",
        "lh $2,34($16)",
        "dsll32 $7,$7,0x19",
        "dsll32 $2,$2,0x0",
        "daddu $7,$7,$2",
        "ori $8,$7,0x2000",
        "addiu $9,$0,-1",
        "ld $8,72($8)",
        "dsrl $9,$9,0x18",
        "and $8,$8,$9",
        "or $7,$7,$8",
        "lw $7,20($7)",
        "beq $7,$0,L48634_48994",
        "daddu $6,$7,$2",
        "addiu $5,$0,-1",
        "addiu $4,$0,-53",
        "dsrl $5,$5,0x18",
        "dsll32 $4,$4,0x19",
        "and $5,$5,$6",
        "or $4,$4,$5",
        "L48634_48748:",
        "jal fn_45884",
        "addiu $5,$0,17",
        "bne $2,$0,L48634_48850",
        "or $20,$2,$0",
        "beq $0,$0,L48634_4898c",
        "sll $0,$0,0x0",
        "L48634_48760:",
        "beq $21,$0,L48634_4879c",
        "sll $0,$0,0x0",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "or $4,$2,$0",
        "or $5,$0,$0",
        "lui $6,0xc000",
        "lui $7,0x1fc6",
        "daddiu $6,$6,0",
        "daddiu $7,$7,24552",
        "dsll32 $6,$6,0x0",
        "dadd $6,$6,$7",
        "or $7,$21,$0",
        "jal fn_3d0b4",
        "daddiu $6,$6,25048",
        "L48634_4879c:",
        "beq $19,$0,L48634_487dc",
        "ld $18,96($29)",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "or $4,$2,$0",
        "or $5,$0,$0",
        "lui $6,0xc000",
        "lui $7,0x1fc6",
        "daddiu $6,$6,0",
        "daddiu $7,$7,24552",
        "dsll32 $6,$6,0x0",
        "dadd $6,$6,$7",
        "or $7,$19,$0",
        "jal fn_3d0b4",
        "daddiu $6,$6,25080",
        "ld $18,96($29)",
        "L48634_487dc:",
        "ld $19,104($29)",
        "ld $22,80($29)",
        "ld $20,112($29)",
        "ld $31,120($29)",
        "ld $21,128($29)",
        "ld $16,136($29)",
        "ld $17,88($29)",
        "jr $31",
        "daddiu $29,$29,144",
        "L48634_48800:",
        "beq $0,$0,L48634_4879c",
        "or $19,$0,$0",
        "L48634_48808:",
        "lw $2,0($20)",
        "addiu $4,$0,-53",
        "beq $2,$0,L48634_486bc",
        "dsrl32 $6,$20,0x0",
        "dsll32 $4,$4,0x19",
        "andi $6,$6,0xff",
        "addiu $5,$0,-1",
        "dsll32 $6,$6,0x0",
        "dsrl $5,$5,0x18",
        "daddu $6,$2,$6",
        "and $5,$5,$6",
        "or $4,$4,$5",
        "beq $4,$0,L48634_486bc",
        "sll $0,$0,0x0",
        "jal fn_45884",
        "addiu $5,$0,17",
        "beq $2,$0,L48634_486bc",
        "or $20,$2,$0",
        "L48634_48850:",
        "jal fn_3952c",
        "or $4,$20,$0",
        "or $4,$20,$0",
        "or $5,$0,$0",
        "sd $2,56($29)",
        "jal fn_474a8",
        "addiu $6,$0,1",
        "beq $2,$0,L48634_488a8",
        "or $5,$2,$0",
        "beq $0,$0,L48634_48894",
        "lbu $7,2($5)",
        "L48634_4887c:",
        "or $4,$20,$0",
        "L48634_48880:",
        "jal fn_474a8",
        "addiu $6,$0,1",
        "beq $2,$0,L48634_488a8",
        "or $5,$2,$0",
        "lbu $7,2($5)",
        "L48634_48894:",
        "andi $7,$7,0x1",
        "bne $7,$0,L48634_48880",
        "or $4,$20,$0",
        "beq $0,$0,L48634_4887c",
        "addiu $21,$21,1",
        "L48634_488a8:",
        "or $4,$20,$0",
        "or $5,$0,$0",
        "jal fn_474a8",
        "addiu $6,$0,3",
        "beq $2,$0,L48634_488e4",
        "ld $4,56($29)",
        "lbu $4,2($2)",
        "andi $8,$4,0x1",
        "beq $8,$0,L48634_488d8",
        "andi $9,$4,0x2",
        "beq $9,$0,L48634_488e4",
        "ld $4,56($29)",
        "L48634_488d8:",
        "lh $10,56($2)",
        "addu $19,$10,$19",
        "ld $4,56($29)",
        "L48634_488e4:",
        "daddiu $6,$29,0",
        "dsll32 $4,$4,0x10",
        "ld $5,72($29)",
        "or $7,$0,$0",
        "dsra32 $4,$4,0x10",
        "or $8,$0,$0",
        "jal fn_58b60",
        "sd $4,48($29)",
        "bltz $2,L48634_48808",
        "ld $4,48($29)",
        "daddiu $6,$29,16",
        "or $7,$0,$0",
        "ld $5,64($29)",
        "jal fn_58b60",
        "or $8,$0,$0",
        "daddiu $6,$29,16",
        "sd $6,40($29)",
        "addiu $5,$0,48",
        "beq $0,$0,L48634_48950",
        "sd $5,32($29)",
        "L48634_48934:",
        "addiu $2,$0,4",
        "sllv $2,$2,$3",
        "L48634_4893c:",
        "addu $19,$2,$19",
        "L48634_48940:",
        "sd $4,32($29)",
        "daddiu $5,$5,1",
        "beq $4,$6,L48634_48808",
        "sd $5,40($29)",
        "L48634_48950:",
        "daddiu $4,$29,0",
        "jal fn_5566c",
        "ld $5,32($29)",
        "ld $4,32($29)",
        "addiu $8,$0,48",
        "addiu $6,$0,56",
        "ld $5,40($29)",
        "beq $2,$0,L48634_48940",
        "addiu $4,$4,1",
        "lbu $7,0($5)",
        "or $2,$0,$0",
        "bne $8,$7,L48634_48934",
        "addiu $3,$7,-48",
        "beq $0,$0,L48634_4893c",
        "sll $0,$0,0x0",
        "L48634_4898c:",
        "beq $0,$0,L48634_486c0",
        "lw $2,8($22)",
        "L48634_48994:",
        "beq $0,$0,L48634_48748",
        "or $4,$0,$0",
        ".set pop",
    )
}

/// 0x491e8: for each hub of the group `key` with bit 31 of its flags set, calls 0x39ff0 on its 0x9200_0000_0180_0000 window with the local node's number.
/// SGI's instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_491e8")]
#[unsafe(link_section = ".text.fn_491e8")]
pub unsafe extern "C" fn set_hub_fences(blk: u64, key: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-48",
        "sd $16,16($29)",
        "sd $18,0($29)",
        "sd $31,32($29)",
        "lw $8,8($4)",
        "sd $19,40($29)",
        "or $19,$4,$0",
        "sd $20,24($29)",
        "or $20,$5,$0",
        "sd $17,8($29)",
        "blez $8,L491e8_492b0",
        "or $17,$0,$0",
        "or $16,$4,$0",
        "lui $4,0x8000",
        "addiu $18,$0,1",
        "dsll $7,$8,0x9",
        "daddu $7,$19,$7",
        "L491e8_4922c:",
        "beq $0,$0,L491e8_49248",
        "lbu $9,32($16)",
        "L491e8_49234:",
        "daddiu $16,$16,512",
        "sltu $8,$16,$7",
        "beq $8,$0,L491e8_492b0",
        "addiu $17,$17,1",
        "lbu $9,32($16)",
        "L491e8_49248:",
        "bne $18,$9,L491e8_49234",
        "sll $0,$0,0x0",
        "lbu $10,40($16)",
        "bne $20,$10,L491e8_49234",
        "sll $0,$0,0x0",
        "lw $11,36($16)",
        "and $11,$4,$11",
        "beq $11,$0,L491e8_49234",
        "or $5,$0,$0",
        "lh $7,34($16)",
        "lui $4,0x9200",
        "lui $8,0x180",
        "dsll32 $4,$4,0x0",
        "dsll32 $7,$7,0x0",
        "or $4,$4,$8",
        "lh $6,34($19)",
        "jal fn_39ff0",
        "daddu $4,$4,$7",
        "lw $8,8($19)",
        "addiu $17,$17,1",
        "lui $4,0x8000",
        "slt $9,$17,$8",
        "daddiu $16,$16,512",
        "dsll $7,$8,0x9",
        "bne $9,$0,L491e8_4922c",
        "daddu $7,$19,$7",
        "L491e8_492b0:",
        "ld $16,16($29)",
        "ld $17,8($29)",
        "ld $31,32($29)",
        "ld $18,0($29)",
        "ld $19,40($29)",
        "ld $20,24($29)",
        "jr $31",
        "daddiu $29,$29,48",
        ".set pop",
    )
}

/// 0x4afd0: `(blk)`: "Erecting partition fences": clears a hub's fence register, or sets and clears a router's port fence masks (0x3c9b4).
/// SGI's instructions: the Rust is 32 bytes over the range and no flash hole is that big.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4afd0")]
#[unsafe(link_section = ".text.fn_4afd0")]
pub unsafe extern "C" fn erect_fences(blk: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-128",
        "sd $18,56($29)",
        "lui $18,0xc000",
        "lui $24,0x1fc6",
        "daddiu $18,$18,0",
        "sd $17,64($29)",
        "daddiu $24,$24,-8216",
        "dsll32 $18,$18,0x0",
        "sd $19,48($29)",
        "or $19,$4,$0",
        "dadd $18,$18,$24",
        "sd $31,40($29)",
        "jal fn_569cc",
        "daddiu $4,$18,27552",
        "sd $30,72($29)",
        "sd $16,80($29)",
        "sd $21,88($29)",
        "lw $2,8($19)",
        "sd $23,96($29)",
        "sd $20,104($29)",
        "or $17,$0,$0",
        "blez $2,L4afd0_4b1a0",
        "sd $22,112($29)",
        "addiu $23,$0,2",
        "or $16,$19,$0",
        "daddiu $25,$18,27768",
        "sd $25,24($29)",
        "daddiu $25,$18,27704",
        "daddiu $31,$18,27624",
        "lui $20,0x9000",
        "daddiu $24,$18,27840",
        "lui $22,0x9200",
        "sd $24,16($29)",
        "lui $24,0x1e0",
        "dsll32 $22,$22,0x0",
        "or $22,$22,$24",
        "lui $24,0x1000",
        "sd $31,8($29)",
        "dsll32 $20,$20,0x0",
        "ori $24,$24,0x90",
        "sd $25,32($29)",
        "beq $0,$0,L4afd0_4b0b8",
        "or $20,$20,$24",
        "L4afd0_4b07c:",
        "beq $1,$0,L4afd0_4b0a8",
        "sll $0,$0,0x0",
        "lbu $3,51($16)",
        "andi $3,$3,0x2",
        "beq $3,$0,L4afd0_4b0a8",
        "sll $0,$0,0x0",
        "lh $4,34($16)",
        "dsll32 $4,$4,0x0",
        "daddu $4,$22,$4",
        "sd $0,16($4)",
        "lw $2,8($19)",
        "L4afd0_4b0a8:",
        "addiu $17,$17,1",
        "slt $5,$17,$2",
        "beq $5,$0,L4afd0_4b1a0",
        "daddiu $16,$16,512",
        "L4afd0_4b0b8:",
        "lbu $6,32($16)",
        "bne $23,$6,L4afd0_4b07c",
        "lw $1,0($20)",
        "lhu $7,38($16)",
        "addiu $10,$0,1",
        "andi $7,$7,0x5",
        "or $6,$0,$0",
        "or $21,$0,$0",
        "bne $7,$0,L4afd0_4b0a8",
        "addiu $4,$0,6",
        "or $2,$16,$0",
        "L4afd0_4b0e4:",
        "lbu $8,67($2)",
        "andi $8,$8,0x2",
        "daddiu $2,$2,16",
        "sllv $9,$10,$6",
        "beq $8,$0,L4afd0_4b100",
        "addiu $6,$6,1",
        "or $21,$21,$9",
        "L4afd0_4b100:",
        "bne $6,$4,L4afd0_4b0e4",
        "sll $0,$0,0x0",
        "or $4,$19,$0",
        "or $5,$0,$0",
        "or $6,$17,$0",
        "jal fn_46b84",
        "or $7,$0,$0",
        "addiu $10,$0,-1",
        "or $30,$2,$0",
        "beq $10,$2,L4afd0_4b1d8",
        "ld $5,40($16)",
        "or $6,$2,$0",
        "ld $4,32($29)",
        "jal fn_569cc",
        "or $7,$21,$0",
        "or $4,$30,$0",
        "or $5,$21,$0",
        "addiu $8,$0,63",
        "addiu $7,$0,3",
        "jal fn_3c9b4",
        "addiu $6,$0,1",
        "beq $2,$0,L4afd0_4b168",
        "or $5,$21,$0",
        "ld $4,24($29)",
        "jal fn_57844",
        "or $6,$30,$0",
        "L4afd0_4b168:",
        "addiu $8,$0,63",
        "addiu $7,$0,3",
        "addiu $6,$0,2",
        "or $4,$30,$0",
        "nor $5,$21,$0",
        "jal fn_3c9b4",
        "sd $5,0($29)",
        "beq $2,$0,L4afd0_4b198",
        "ld $4,16($29)",
        "ld $5,0($29)",
        "jal fn_57844",
        "or $6,$30,$0",
        "L4afd0_4b198:",
        "beq $0,$0,L4afd0_4b0a8",
        "lw $2,8($19)",
        "L4afd0_4b1a0:",
        "ld $22,112($29)",
        "ld $20,104($29)",
        "ld $23,96($29)",
        "ld $21,88($29)",
        "ld $16,80($29)",
        "ld $30,72($29)",
        "ld $17,64($29)",
        "jal fn_569cc",
        "daddiu $4,$18,2392",
        "ld $31,40($29)",
        "ld $18,56($29)",
        "ld $19,48($29)",
        "jr $31",
        "daddiu $29,$29,128",
        "L4afd0_4b1d8:",
        "jal fn_57844",
        "ld $4,8($29)",
        "beq $0,$0,L4afd0_4b0a8",
        "lw $2,8($19)",
        ".set pop",
    )
}

/// 0x4b33c: `(blk)`: for each hub entry (kind 1) on a machine whose word at flash `0x10000090` is non-zero, 0x3cdb4; for each router entry
/// (kind 2), 0x3cdec. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4b33c")]
#[unsafe(link_section = ".text.fn_4b33c")]
pub unsafe extern "C" fn mark_entries(blk: u64) -> u64 {
    unsafe {
        let n = lw(blk + 8);
        if n <= 0 {
            return 0;
        }
        let mut i = 0u64;
        let mut e = blk;
        let mut end = blk + ((n as u64) << 9);
        loop {
            let kind = rd8(e + 32);
            if kind == 2 {
                names::mark_partition_boundary_links(blk, i);
            } else {
                let machine = rd32(k!(0x9000_0000_1000_0090));
                if kind != 1 || machine == 0 {
                    e += 512;
                    i += 1;
                    if e >= end {
                        return 0;
                    }
                    continue;
                }
                names::mark_mismatch(blk, i);
            }
            let n = lw(blk + 8);
            i += 1;
            e += 512;
            end = blk + ((n as u64) << 9);
            if (i as i64) >= n {
                return 0;
            }
        }
    }
}

/// 0x4b438: `(blk)`: prints the heading, then checks the router partitions. Two routers of one module must share the partition id
/// (byte +161) of the entry their +144 halfword names: a mismatch prints both NICs and gives 1. Then each entry that is a hub
/// (kind 1) without bit 16 or bit 28 of its flags, or a router (kind 2) without bits 0 and 2 of its halfword +38, and has a
/// partition id above zero (byte +161 for a router, +40 for a hub) must pass 0x3cf7c; a failure prints the id and gives 1.
/// Prints `DONE` and gives 0 otherwise.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4b438")]
#[unsafe(link_section = ".text.fn_4b438")]
pub unsafe extern "C" fn check_partitions(blk: u64) -> u64 {
    unsafe {
        let pool = g!(-31104);
        names::console_printf(pool + 27360);
        let mut n = lw(blk + 8);
        if n > 0 {
            let mut e = blk;
            let mut end = blk + ((n as u64) << 9);
            loop {
                if rd8(e + 32) == 2 && rd16(e + 38) & 1 == 0 {
                    let mate = rd16(e + 144) as i16 as i64;
                    if mate != -1 {
                        let m = blk + ((mate as u64) << 9);
                        if rd8(e + 161) != rd8(m + 161) {
                            names::console_printf(pool + 1020);
                            names::console_printf(pool + 27408, rd64(e + 40), rd64(m + 40));
                            return 1;
                        }
                    }
                }
                e += 512;
                if e >= end {
                    break;
                }
            }
            let mut i = 0i64;
            e = blk;
            loop {
                let kind = rd8(e + 32);
                let id;
                if kind == 1 {
                    if rd32(e + 36) & 0x1001_0000 != 0 {
                        id = 0;
                    } else {
                        id = rd8(e + 40) as i8 as i64;
                    }
                } else if rd16(e + 38) & 5 != 0 {
                    id = 0;
                } else {
                    id = rd8(e + 161) as i8 as i64;
                }
                if id > 0 {
                    if names::print_router_nic_line(blk, id as u64) != 0 {
                        names::console_printf(pool + 1020);
                        names::console_printf(pool + 27496, id as u64);
                        return 1;
                    }
                    n = lw(blk + 8);
                    i += 1;
                    e += 512;
                    end = blk + ((n as u64) << 9);
                    if i < n {
                        continue;
                    }
                    break;
                }
                e += 512;
                i += 1;
                if e >= end {
                    break;
                }
            }
        }
        names::console_printf(pool + 2392);
        0
    }
}

/// 0x4b5fc: `(blk)`: gives each router entry (kind 2) its partition id (byte +161): zero when bit 0 of its halfword +38 is set,
/// else 0x3d04c's answer for the entry or, when that fails, for the entry its +144 halfword names. When both fail it prints the
/// warning with the router's NIC and leaves the byte alone. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4b5fc")]
#[unsafe(link_section = ".text.fn_4b5fc")]
pub unsafe extern "C" fn assign_router_partitions(blk: u64) -> u64 {
    unsafe {
        let mut pad = MaybeUninit::<[u64; 1]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
        let mut n = lw(blk + 8);
        if n <= 0 {
            return 0;
        }
        let mut i = 0i64;
        let mut e = blk;
        loop {
            if rd8(e + 32) as u64 == k!(2) {
                if rd16(e + 38) & 1 != 0 {
                    wr8(e + 161, 0);
                    n = lw(blk + 8);
                } else {
                    let mut v = names::router_hub_partition(blk, i as u64) as i64;
                    if v == k!(u64::MAX) as i64 {
                        let mate = rd16(e + 144) as i16 as i64;
                        if mate != k!(u64::MAX) as i64 {
                            v = names::router_hub_partition(blk, mate as u64) as i64;
                        }
                    }
                    if v != k!(u64::MAX) as i64 {
                        wr8(e + 161, v as u8);
                    } else {
                        names::console_printf(g!(-31104) + 28064, rd64(e + 40));
                    }
                    n = lw(blk + 8);
                }
                i += 1;
                e += 512;
                if i < n {
                    continue;
                }
                return 0;
            }
            i += 1;
            e += 512;
            if i >= n {
                return 0;
            }
        }
    }
}

/// 0x4b70c: `(blk)`: 0 when some hub entry (kind 1, bit 16 of its flags clear) has a byte +41 below 6, else 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4b70c")]
#[unsafe(link_section = ".text.fn_4b70c")]
pub unsafe extern "C" fn all_hubs_numbered(blk: u64) -> u64 {
    unsafe {
        let n = lw(blk + 8);
        if n <= 0 {
            return 1;
        }
        let end = blk + ((n as u64) << 9);
        let mut e = blk;
        loop {
            if rd8(e + 32) == 1 && rd32(e + 36) & 0x1_0000 == 0 && rd8(e + 41) < 6 {
                return 0;
            }
            e += 512;
            if e >= end {
                return 1;
            }
        }
    }
}

/// 0x4c61c: `(nasid)`: on an Origin 200 (the machine word at flash 0x10000090 is non-zero) gives `DomainID`, `ClusterID` and
/// `CellID` the value of `PartitionID` (default "0") when they are unset. Otherwise reads the three ids from the node's record
/// (0x58438, then 0x3d37c, 0x3d334 and 0x3d2ec) and stores each that is not negative as a decimal string.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4c61c")]
#[unsafe(link_section = ".text.fn_4c61c")]
pub unsafe extern "C" fn set_partition_ids(nasid: u64) {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 80]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let pool = g!(-31104);
        if rd32(k!(0x9000_0000_1000_0090)) != 0 {
            names::env_lookup(nasid, pool + 1304, sp, pool + 1320, 0);
            macro_rules! ensure {
                ($off:expr) => {
                    if names::env_lookup(nasid, pool + $off, 0, 0, 0) < 0 {
                        names::set_variable(nasid, pool + $off, sp, 0);
                    }
                };
            }
            ensure!(1328);
            ensure!(1344);
            ensure!(1360);
        } else {
            names::init_node_context(sp + 8, nasid);
            let v = names::read_l1_reg_70b(sp + 8);
            if v >= 0 {
                names::format_string(sp, pool + 368, v as u64);
                names::set_variable(nasid, pool + 1328, sp, 0);
            }
            let v = names::read_l1_reg_70c(sp + 8);
            if v >= 0 {
                names::format_string(sp, pool + 368, v as u64);
                names::set_variable(nasid, pool + 1344, sp, 0);
            }
            let v = names::read_l1_reg_70d(sp + 8);
            if v >= 0 {
                names::format_string(sp, pool + 368, v as u64);
                names::set_variable(nasid, pool + 1360, sp, 0);
            }
        }
    }
}

/// 0x4def0: `(blk, hub)`: "Calculating NASIDs". Gives 0 or -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4def0")]
#[unsafe(link_section = ".text.ovf.fn_4def0")]
pub unsafe extern "C" fn calculate_nasids(blk: u64, hub: u64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 17]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let (ptype, mptype, extra, text) = (sp, sp + 7, sp + 16, sp + 24);
        let pool = k!(0xc000_0000_1fc5_dfe8u64);
        let mut hub = hub;
        if verbose() {
            names::debug_printf(at!(pool, 29856));
            names::debug_printf(at!(pool, 29880), lw(blk + 20) as u64);
        }
        let me = blk + (hub << 9);
        if rd8(me + 32) != 1 {
            names::console_printf(at!(pool, 29904), hub);
            return -1;
        }
        let nb = lh(me + 48);
        if nb == -1 {
            wr16(me + 34, 0);
            return 0;
        }
        let nbe = blk + ((nb as u64) << 9);
        let kind = rd8(nbe + 32);
        if kind == 1 {
            // Two hubs joined: one is numbered 0 and the other 1.
            let mine = lh(me + 34);
            if mine == -1 {
                let theirs = lh(nbe + 34);
                if theirs == -1 {
                    wr16(me + 34, 0);
                    wr16(nbe + 34, 1);
                } else {
                    wr16(me + 34, (theirs == 0) as u16);
                }
            } else {
                wr16(nbe + 34, (mine == 0) as u16);
            }
            return 0;
        }
        if kind != 2 {
            names::console_printf(at!(pool, 29944), nb as u64, kind as u64);
        }
        let mut count = lw(blk + 8);
        if names::get_f0() >> 63 != 0 && count > 0 {
            let mut v = blk;
            let mut end = blk + ((count as u64) << 9);
            let mut found = false;
            loop {
                if rd8(v + 32) == 2 && rd16(v + 38) & 1 != 0 {
                    found = true;
                    break;
                }
                v += 512;
                if v >= end {
                    break;
                }
            }
            if found {
                let mut idx = 0u64;
                let mut e = blk;
                loop {
                    if rd8(e + 32) == 2 && rd16(e + 38) & 1 == 0 {
                        names::debug_printf(at!(pool, 29984), 6, idx);
                        let old = rd16(e + 144);
                        wr16(e + 144, 0xffff);
                        let b = rd8(e + 147);
                        wr16(e + 48, old);
                        wr8(e + 147, b | 0x20);
                        count = lw(blk + 8);
                        idx += 1;
                        end = blk + ((count as u64) << 9);
                        e += 512;
                        if (idx as i64) >= count {
                            break;
                        }
                    } else {
                        e += 512;
                        if e >= end {
                            break;
                        }
                        idx += 1;
                    }
                }
            }
        }
        let mut i = 1;
        while i < 7 {
            wr8(ptype + i, 128);
            wr8(mptype + i, 128);
            i += 1;
        }
        wr32(extra, 0);
        let mut bad = 0u64;
        // Each router entry gives its port types, through `ptype` or, when its flag word's bit 0 is set, `mptype`.
        let mut idx = 0u64;
        let mut e = blk;
        count = lw(blk + 8);
        if count > 0 {
            let mut end = blk + ((count as u64) << 9);
            loop {
                if rd8(e + 32) == 2 {
                    let ports = if rd16(e + 38) & 1 == 0 { ptype } else { mptype };
                    let r = names::assign_router_port_types(blk, idx, ports, extra);
                    if r < 0 {
                        return -1;
                    }
                    idx += 1;
                    if r != 0 {
                        bad += 1;
                    }
                    count = lw(blk + 8);
                    end = blk + ((count as u64) << 9);
                    e += 512;
                    if (idx as i64) >= count {
                        break;
                    }
                } else {
                    e += 512;
                    let more = e < end;
                    idx += 1;
                    if !more {
                        break;
                    }
                }
            }
        }
        // The dimension count: the ports typed as one kind and masked.
        let mut n = 0i64;
        i = 1;
        while i < 7 {
            let b = rd8(ptype + i);
            if b & 0x40 != 0 && b & 0xf == 1 {
                n += 1;
            }
            i += 1;
        }
        let mut shifts = 0i64;
        if n >= 3 {
            loop {
                n >>= 1;
                shifts += 1;
                if n < 3 {
                    break;
                }
            }
        }
        let mut dim = shifts + 1;
        if verbose() {
            names::debug_printf(at!(pool, 30040), dim as u64);
            count = lw(blk + 8);
        }
        idx = 0;
        e = blk;
        if count > 0 {
            loop {
                if rd8(e + 32) == 2 {
                    let r = names::check_module_links(blk, idx);
                    idx += 1;
                    count = lw(blk + 8);
                    if r != 0 {
                        bad += 1;
                    }
                    e += 512;
                    if (idx as i64) >= count {
                        break;
                    }
                    continue;
                }
                let nasid = lh(e + 34);
                if nasid != -1 {
                    let metaid = lh(blk + ((lh(e + 48) as u64) << 9) + 34);
                    hub = idx;
                    if (nasid as i32).wrapping_shr(dim as u32) != (metaid as i32).wrapping_shr(dim as u32) {
                        names::format_string(text, at!(pool, 30072), nasid as u64, metaid as u64);
                        let slot = rd8(e + 50) as u32;
                        names::report_module_configuration_error(blk, lh(e + 48) as u64, (1u32.wrapping_shl(slot) & 0xff) as u64, text);
                        return -1;
                    }
                }
                idx += 1;
                if (idx as i64) >= count {
                    break;
                }
                e += 512;
            }
        }
        if bad != 0 {
            return -1;
        }
        if verbose() {
            names::debug_printf(at!(pool, 30128));
        }
        let mut dimn = 0i64;
        let mut mdimn = 0i64;
        let mut v = verbose();
        let mut s = 5u64;
        while s < 11 {
            let j = s % 6;
            let p = rd8(ptype + j + 1);
            let m = rd8(mptype + j + 1);
            if p & 0xc0 == 0 {
                dimn = ((dimn | (1i64 << (p & 0xf))) as i16) as i64;
            }
            if m & 0xc0 == 0 {
                mdimn = ((mdimn | (1i64 << (m & 0xf))) as i16) as i64;
            }
            if v {
                show_port(pool, text, ptype, mptype, j);
                v = verbose();
            }
            s += 1;
        }
        if v {
            names::debug_printf(at!(pool, 1020));
            if verbose() {
                if dimn != 0 {
                    names::debug_printf(at!(pool, 30216), dimn as u64);
                }
                if mdimn != 0 {
                    names::debug_printf(at!(pool, 30248), mdimn as u64);
                }
                names::debug_printf(at!(pool, 30280));
            }
        }
        // Give each port its dimension: a router link takes the next free bit of the reserved mask.
        let mut next = 3u64;
        s = 5;
        while s < 11 {
            let j = s % 6;
            let pp = ptype + j + 1;
            let mp = mptype + j + 1;
            let mut p = rd8(pp);
            if p & 0x40 != 0 {
                p &= !0x40;
                wr8(pp, p);
                if p == 2 {
                    let mut d = dim;
                    while (dimn as i32).wrapping_shr(d as u32) & 1 != 0 {
                        d += 1;
                    }
                    p = d as u8;
                    wr8(pp, p);
                    dim = d + 1;
                } else if p == 34 {
                    p = 4;
                    wr8(pp, 4);
                } else if p == 18 {
                    p = 255;
                    wr8(pp, 255);
                } else if p != 1 {
                    p |= 0x80;
                    wr8(pp, p);
                } else {
                    p = 0;
                    wr8(pp, 0);
                }
            }
            let mut m = rd8(mp);
            if m & 0x40 != 0 {
                m &= !0x40;
                wr8(mp, m);
                if m == 2 {
                    wr8(mp, if rd32(extra) == 0 { 0 } else { 64 });
                } else if m == 34 {
                    next += 1;
                    wr8(mp, next as u8);
                } else {
                    wr8(mp, m | 0x80);
                }
            }
            if verbose() {
                show_port(pool, text, ptype, mptype, j);
            }
            s += 1;
        }
        if names::assign_meta_ports(blk, hub, ptype, mptype, mdimn as u64) < 0 {
            return -1;
        }
        let nasid = names::node_number_5ac1c();
        names::env_lookup(nasid, at!(pool, 30328), text, at!(pool, 1320), 0);
        if names::strtoul(text, 0, 0) != 0 {
            names::console_printf(at!(pool, 30344));
            count = lw(blk + 8);
            if count > 0 {
                // Express links are not used: the six port records before each router that carry one lose their neighbour.
                let mut a0 = blk;
                let mut a1 = blk - 96;
                let mut a2 = 1i64;
                loop {
                    if rd8(a0 + 32) == 2 {
                        let mut v = a0;
                        loop {
                            if rd8(v + 147) & 0x10 != 0 {
                                wr16(v + 144, 0xffff);
                            }
                            v -= 16;
                            if v == a1 {
                                break;
                            }
                        }
                        count = lw(blk + 8);
                    }
                    let more = a2 < count;
                    a1 += 512;
                    a2 += 1;
                    a0 += 512;
                    if !more {
                        break;
                    }
                }
            }
        }
        count = lw(blk + 8);
        if count <= 0 {
            return 0;
        }
        let mut j = 0i64;
        let mut e = blk;
        let mut base = blk - 96;
        loop {
            if rd8(e + 32) == 2 {
                let mut p = e;
                loop {
                    if rd8(p + 147) & 0x20 != 0 && (names::get_f0() >> 63 == 0 || lh(p + 144) != -1) {
                        let b = rd8(p + 147);
                        wr16(p + 144, 0xffff);
                        wr8(p + 147, b & 0xdf);
                    }
                    p -= 16;
                    if p == base {
                        break;
                    }
                }
                count = lw(blk + 8);
            }
            j += 1;
            base += 512;
            e += 512;
            if j >= count {
                return 0;
            }
        }
    }
}

/// Prints one port's type and its metarouter type (the text of each from 0x20b84). Its own piece, because the function is over its range with this inlined twice.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4def0_show")]
#[unsafe(link_section = ".text.ovf.fn_4def0.show")]
unsafe extern "C" fn show_port(pool: u64, text: u64, ptype: u64, mptype: u64, j: u64) {
    unsafe {
        names::decode_port_code(rd8(ptype + j + 1) as u64, text);
        names::debug_printf(at!(pool, 30168), j + 1, rd8(ptype + j + 1) as u64, text);
        names::decode_port_code(rd8(mptype + j + 1) as u64, text);
        names::debug_printf(at!(pool, 30192), j + 1, rd8(mptype + j + 1) as u64, text);
    }
}

/// The PROM's verbose flag, a word in its data. Its own piece: the function tests it ten times and is over its range with the test inlined.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4def0_verbose")]
#[unsafe(link_section = ".text.ovf.fn_4def0.verbose")]
unsafe extern "C" fn verbose() -> bool {
    unsafe { rd32(k!(0xc000_0000_1fcc_4cc8u64) + 28736) != 0 }
}

/// 0x4f118: `(line)`: the global barrier. With the master it prints `Global barrier (line n)`, puts `line` in the network interface's
/// port register (bits 31:24, with bit 17 set) and has 0x39124 bring up each kind-1 entry of the node's table from index 1 that
/// neither bit 16 nor bit 28 of its flag word excludes (once entering with `line`, once leaving), or the node's own record when bit 35
/// of the Hub scratch register is clear. An entry with bit 30 and a non-zero byte +11 prints that it took an exception. A negative
/// answer ends it with that answer; otherwise it prints `Global barrier passed` and gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4f118")]
#[unsafe(link_section = ".text.ovf.fn_4f118")]
pub unsafe extern "C" fn global_barrier(a: u64) -> i64 {
    unsafe {
        if names::cpu_is_master() == 0 {
            return 0;
        }
        let pool = g!(-31104);
        names::debug_printf(pool + 1192, a);
        let node = names::node_number_5ac1c();
        if names::cpu_is_master() != 0 && rd64(g!(-30920)) & k!(1u64 << 35) != 0 {
            let ni = g!(-30608);
            let blk = (node << 32) | g!(-30584);
            wr64(ni, (rd64(ni) & g!(-30184)) | (a << 24) | 0x2_0000);
            let r = walk(blk, 1, a);
            if r < 0 {
                return r;
            }
            wr64(ni, rd64(ni) & !0x2_0000u64);
            let r = walk(blk, 0, u64::MAX);
            if r < 0 {
                return r;
            }
        } else {
            let ni = g!(-30608);
            let blk = (node << 32) | g!(-30584);
            wr64(ni, (rd64(ni) & g!(-30184)) | (a << 24));
            let r = names::wait_link_partner(blk, lw(blk + 24) as u64, 1, a);
            if r < 0 {
                return r;
            }
            wr64(ni, rd64(ni) | 0x2_0000);
            let r = names::wait_link_partner(blk, lw(blk + 24) as u64, 0, u64::MAX);
            if r < 0 {
                return r;
            }
            wr64(ni, rd64(ni) & !0x2_0000u64);
        }
        names::console_printf(pool + 1272);
        names::debug_printf(pool + 1280);
        0
    }
}

/// 0x4f414: `(mode)`: elects the global master (mode 1) or the partition master (mode 2) among the kind-1 entries of the node's table.
/// With the flag word at gp-30880 set it takes the one entry whose byte +11 is 1; otherwise, or with none or several, the best by flag
/// bits 20 and 21 (bit 21 counts 2), then the lower doubleword at +64. It prints the choice and stores its index at +24 (mode 1) or +28.
/// A table of fewer than two entries prints `No other nodes present` and stores zeros; mode 1 with index 0 sets bit 35 of the Hub
/// scratch register and mode 2 with index 0 sets bit 20 and the variable naming the module.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4f414")]
#[unsafe(link_section = ".text.ovf.fn_4f414")]
pub unsafe extern "C" fn elect_master(mode: u64) {
    unsafe {
        let mut text = MaybeUninit::<[u64; 2]>::uninit();
        asm!("/* {0} */", in(reg) text.as_mut_ptr(), options(nostack));
        let blk = (names::node_number_5ac1c() << 32) | g!(-30584);
        let n = lw(blk + 8);
        let pool = g!(-31104);
        let label = if mode == 1 { pool + 240 } else { pool + 248 };
        let mut best: i64 = -1;
        if n < 2 {
            names::console_printf(pool + 144, if mode == 1 { pool + 192 } else { pool + 200 });
            wr32(blk + 24, 0);
            wr32(blk + 28, 0);
            if mode == 1 {
                return set_bit(35);
            }
            if mode == 2 && lw(blk + 28) == 0 {
                return mode2_none(text.as_mut_ptr() as u64, pool);
            }
            return;
        }
        let mut by_flag = false;
        if rd32(g!(-30880)) != 0 {
            let mut i = 0i64;
            let mut e = blk;
            let mut twice = false;
            while i < n {
                if rd8(e + 43) == 1 {
                    if best == -1 {
                        best = i;
                    } else {
                        best = -1;
                        twice = true;
                        break;
                    }
                }
                i += 1;
                e += 512;
            }
            by_flag = !twice && best != -1;
        }
        if !by_flag {
            best = -1;
            let t2 = rd8(blk + 40) as i8 as i64;
            let mut i = 0i64;
            let mut v = blk;
            while i != n {
                if rd8(v + 32) == 1 {
                    let f = rd32(v + 36) as u64;
                    if f & 0x1_0000 == 0 && f & 0x1000_0000 == 0 && (mode != 2 || t2 == rd8(v + 40) as i64) {
                        if best < 0 {
                            best = i;
                        } else {
                            let s5 = blk + ((best as u64) << 9);
                            let bf = rd32(s5 + 36) as u64;
                            let score = |x: u64| ((x & 0x10_0000 != 0) as u64) + if x & 0x20_0000 != 0 { 2 } else { 0 };
                            let (bs, cs) = (score(bf), score(f));
                            if bs < cs || (bs == cs && rd64(v + 64) < rd64(s5 + 64)) {
                                best = i;
                            }
                        }
                    }
                }
                i += 1;
                v += 512;
            }
        }
        let s5 = blk + ((best as u64) << 9);
        names::debug_printf(pool + 216, label, rd64(s5 + 64));
        let mut f = rd32(s5 + 36);
        if f & 0x20_0000 != 0 {
            let b43 = rd8(s5 + 43) as u64;
            names::console_printf(pool + 264, label, rd8(s5 + 44) as u64, b43);
            f = rd32(s5 + 36);
        }
        if f & 0x10_0000 == 0 {
            let b43 = rd8(s5 + 43) as u64;
            names::console_printf(pool + 320, label, rd8(s5 + 44) as u64, b43);
        }
        if mode == 1 {
            wr32(blk + 24, best as u32);
            if lw(blk + 24) == 0 {
                set_bit(35);
            }
            return;
        }
        wr32(blk + 28, best as u32);
        if mode == 2 && lw(blk + 28) == 0 {
            mode2_none(text.as_mut_ptr() as u64, pool);
        }
    }
}

/// 0x394bc: `(nasid, id)`: sets the XboxNasid variable on `nasid` to `id` as text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_394bc")]
#[unsafe(link_section = ".text.fn_394bc")]
pub unsafe extern "C" fn set_xbox_nasid_variable(nasid: u64, id: u64) -> u64 {

    unsafe {
        let mut text = MaybeUninit::<u64>::uninit();
        let sp0 = || {
            let r: u64;
            asm!("daddiu {r}, $sp, 0", r = out(reg) r, options(nomem, nostack, preserves_flags));
            r
        };
        names::format_string(text.as_mut_ptr() as u64, g!(-31216) + 368, id);
        names::set_variable(nasid, g!(-31200) + 27888, sp0(), 0)
    }
}

/// 0x2c8d8: `(node, out)`: zeroes each of the node's two CPU flag doublewords that is set, except the running CPU's on the
/// local node, and stores at `out` a mask of the CPUs it cleared.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2c8d8")]
#[unsafe(link_section = ".text.ovf.fn_2c8d8")]
pub unsafe extern "C" fn clear_node_flags(node: u64, out: u64) {

    unsafe {
        wr32(out, 0);
        let table = g!(-30856);
        // Constants are loaded where used and the count is opaque, so no saved register holds them across the call.
        let mut cpu = 0i32;
        asm!("/* {0} */", inout(reg) cpu, options(nomem, nostack, preserves_flags));
        loop {
            let local = names::node_number_5ac1c();
            if node != local || cpu as i64 as u64 != rd64(g!(-30912)) {
                let (lo, hi) = (k!(0x50), k!(0x58));
                let slot = table + (node << 32) + if cpu != 0 { hi } else { lo };
                if rd64(slot) != 0 {
                    let done = rd32(out);
                    wr64(slot, 0);
                    let bit: u32;
                    asm!("li {r}, 1", r = out(reg) bit, options(nomem, nostack, preserves_flags));
                    wr32(out, done | bit.wrapping_shl(cpu as u32));
                }
            }
            cpu += 1;
            if cpu as i64 as u64 == k!(2) {
                break;
            }
        }
    }
}
