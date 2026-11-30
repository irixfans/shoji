//! flash subsystem. Offsets of every function: subsystems.tsv.

#![allow(clippy::missing_safety_doc, dead_code, unused_assignments, unused_unsafe)]

use crate::names;
use core::arch::naked_asm;
use core::mem::{transmute, MaybeUninit};
use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// Keeps the compiler from merging the tests on either side of it into one branch.
macro_rules! keep_branch {
    () => {
        core::arch::asm!("", options(nomem, nostack, preserves_flags))
    };
}

pub(crate) const CTX_SCRAMBLED: u64 = 88;

pub(crate) const CTX_STAMP: u64 = 108;

pub(crate) const CTX_BANK0_LO: u64 = 116;

pub(crate) const CTX_BANK0_HI: u64 = 120;

pub(crate) const CTX_BANK1_LO: u64 = 124;

pub(crate) const CTX_BANK1_HI: u64 = 128;

pub(crate) const CTX_POS: u64 = 132;

pub(crate) const CTX_HEADER: u64 = 136;

// Offsets in the flash context, SGI's own layout (the first 104 bytes are copied whole). The two
// banks are the log's two sectors: entries start 0x100 into each, and `CTX_POS` is the read cursor.
pub(crate) const CTX_BASE: u64 = 0;

pub(crate) const CTX_WIDTH: u64 = 8;

/// Flash command byte that returns the chip to read mode.
const FLASH_RESET: u64 = 0xf0;

const FMT_ERROR_READING_HEADER: u64 = 0xc000_0000_1fc6_fbc8;

/// Sign-extend the low 32 bits, as MIPS 64-bit word operations do.
#[inline(always)]
fn sext32(x: u64) -> u64 {
    x as u32 as i32 as i64 as u64
}

const CTX_KIND: u64 = 8;

const CTX_ID_A: u64 = 92;

const CTX_ID_B: u64 = 96;

/// The byte at `addr` as a device that answers 32-bit reads gives it: the word at the aligned address,
/// moved so that the byte is on top.
#[inline(always)]
unsafe fn lane_byte(addr: u64) -> u64 {
    unsafe { (((rd32(addr & !3) << ((addr & 3) * 8)) >> 24) & 0xff) as u64 }
}

/// A value the optimiser cannot see through, so a chain of comparisons on it stays a chain and does not
/// become a jump table in a data section the flash image has no room for.
#[inline(always)]
fn opaque(mut v: u32) -> u32 {
    unsafe { core::arch::asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack)) };
    v
}

/// The hook at +16 of a flash context (the watchdog pet or abort check), run as `hook(ctx)`; 0 when there is none.
#[inline(always)]
unsafe fn call_hook(ctx: u64) -> u64 {
    unsafe {
        let h = rd64(ctx + CTX_HOOK);
        if h == 0 {
            0
        } else {
            transmute::<u64, unsafe extern "C" fn(u64) -> u64>(h)(ctx)
        }
    }
}

const CTX_HOOK: u64 = 16;

#[inline(always)]
fn sx32(v: u32) -> u64 {
    v as i32 as i64 as u64
}



/// 0x5c10: `(dev, off, src, n)`: 0 when `n` bytes of `src` need no erase over the device's contents, -3 when one does, -5 when its prepare hook faults.
#[unsafe(export_name = "rb_fn_05c10")]
#[unsafe(link_section = ".text.fn_05c10")]
#[unsafe(naked)]
pub unsafe extern "C" fn flash_check_programmable() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -48",
        "sd $17, 24($29)",
        "sd $18, 8($29)",
        "ld $2, 16($4)",
        "or $18, $4, $0",
        "sd $19, 0($29)",
        "or $19, $5, $0",
        "or $17, $6, $0",
        "sd $16, 16($29)",
        "or $16, $7, $0",
        "beq $2, $0, 2f",
        "sd $31, 32($29)",
        "jalr $2",
        "nop",
        "beq $2, $0, 2f",
        "ld $31, 32($29)",
        "addiu $2, $0, -5",
        "1:",
        "ld $19, 0($29)",
        "ld $18, 8($29)",
        "ld $16, 16($29)",
        "ld $17, 24($29)",
        "jr $31",
        "daddiu $29, $29, 48",
        "2:",
        "beq $16, $0, 13f",
        "nop",
        "lw $2, 8($18)",
        "beq $2, $0, 5f",
        "addiu $1, $0, 3",
        "beq $2, $1, 5f",
        "addiu $3, $0, 1",
        "beq $2, $3, 14f",
        "addu $5, $19, $16",
        "addiu $4, $0, 2",
        "bne $2, $4, 4f",
        "addu $5, $19, $16",
        "slt $6, $19, $5",
        "beq $6, $0, 4f",
        "nop",
        "ld $2, 0($18)",
        "addiu $7, $0, -4",
        "or $6, $17, $0",
        "daddu $4, $5, $2",
        "daddu $2, $19, $2",
        "andi $8, $6, 0x3",
        "3:",
        "and $5, $7, $6",
        "lw $5, 0($5)",
        "dsll $8, $8, 0x3",
        "lbu $3, 0($2)",
        "sll $8, $8, 0x0",
        "sllv $5, $5, $8",
        "nor $3, $3, $0",
        "srl $5, $5, 0x18",
        "and $3, $3, $5",
        "daddiu $6, $6, 1",
        "bne $3, $0, 16f",
        "daddiu $2, $2, 1",
        "bne $2, $4, 3b",
        "andi $8, $6, 0x3",
        "4:",
        "beq $0, $0, 1b",
        "or $2, $0, $0",
        "5:",
        "ld $2, 0($18)",
        "addiu $5, $0, -8",
        "daddu $2, $19, $2",
        "and $5, $2, $5",
        "ld $6, 0($5)",
        "andi $2, $2, 0x7",
        "addiu $7, $0, -4",
        "dsll $8, $2, 0x3",
        "addiu $4, $16, 1",
        "dsllv $6, $6, $8",
        "andi $9, $17, 0x3",
        "6:",
        "sltiu $3, $2, 8",
        "and $8, $7, $17",
        "daddiu $2, $2, 1",
        "beq $3, $0, 8f",
        "dsll $9, $9, 0x3",
        "addiu $4, $4, -1",
        "blez $4, 8f",
        "addiu $16, $16, -1",
        "sll $9, $9, 0x0",
        "lw $8, 0($8)",
        "sllv $8, $8, $9",
        "nor $9, $6, $0",
        "dsrl32 $9, $9, 0x18",
        "srl $8, $8, 0x18",
        "and $8, $8, $9",
        "daddiu $17, $17, 1",
        "beq $8, $0, 7f",
        "dsll $6, $6, 0x8",
        "beq $0, $0, 1b",
        "addiu $2, $0, -3",
        "7:",
        "beq $0, $0, 6b",
        "andi $9, $17, 0x3",
        "8:",
        "blez $16, 4b",
        "nop",
        "or $2, $0, $0",
        "9:",
        "ld $6, 8($5)",
        "daddiu $5, $5, 8",
        "andi $11, $17, 0x3",
        "10:",
        "sltiu $9, $2, 8",
        "and $10, $7, $17",
        "daddiu $2, $2, 1",
        "beq $9, $0, 12f",
        "dsll $11, $11, 0x3",
        "addiu $4, $4, -1",
        "blez $4, 12f",
        "addiu $16, $16, -1",
        "sll $11, $11, 0x0",
        "lw $10, 0($10)",
        "sllv $10, $10, $11",
        "nor $11, $6, $0",
        "dsrl32 $11, $11, 0x18",
        "srl $10, $10, 0x18",
        "and $10, $10, $11",
        "daddiu $17, $17, 1",
        "beq $10, $0, 11f",
        "dsll $6, $6, 0x8",
        "beq $0, $0, 1b",
        "addiu $2, $0, -3",
        "11:",
        "beq $0, $0, 10b",
        "andi $11, $17, 0x3",
        "12:",
        "bgtz $16, 9b",
        "or $2, $0, $0",
        "beq $0, $0, 4b",
        "nop",
        "13:",
        "beq $0, $0, 1b",
        "or $2, $0, $0",
        "14:",
        "slt $11, $19, $5",
        "beq $11, $0, 4b",
        "addiu $7, $0, -4",
        "ld $3, 0($18)",
        "daddu $2, $19, $19",
        "daddu $4, $5, $5",
        "daddu $4, $4, $3",
        "daddu $2, $2, $3",
        "andi $8, $17, 0x3",
        "15:",
        "and $6, $7, $17",
        "lw $6, 0($6)",
        "dsll $8, $8, 0x3",
        "lhu $5, 0($2)",
        "sll $8, $8, 0x0",
        "sllv $6, $6, $8",
        "nor $5, $5, $0",
        "srl $6, $6, 0x18",
        "and $5, $5, $6",
        "daddiu $17, $17, 1",
        "bne $5, $0, 17f",
        "daddiu $2, $2, 2",
        "bne $2, $4, 15b",
        "andi $8, $17, 0x3",
        "beq $0, $0, 4b",
        "nop",
        "16:",
        "beq $0, $0, 1b",
        "addiu $2, $0, -3",
        "17:",
        "beq $0, $0, 1b",
        "addiu $2, $0, -3",
        ".global rb_fn_05c10_at_270",
        "rb_fn_05c10_at_270:",
        "jr $31",
        "addiu $2, $0, -1",
        ".set pop",
    )
}

/// 0x09c4c: compares `len` bytes at `src` with the chip from byte offset `off`, in the context's bus width.
/// Kinds 0 and 3 read doublewords, kind 1 halfwords (the low byte counts), kind 2 bytes. A difference gives -4.
#[inline(never)]
#[unsafe(export_name = "rb_fn_09c4c")]
#[unsafe(link_section = ".text.ovf.fn_09c4c")]
pub unsafe extern "C" fn verify_flash(ctx: u64, off: u64, src: u64, len: u64) -> i64 {
    unsafe {
        if len == 0 {
            return 0;
        }
        let kind = rd32(ctx + CTX_KIND);
        let end = (off as u32).wrapping_add(len as u32) as i32 as i64;
        if opaque(kind) == 0 || opaque(kind) == 3 {
            {
                let mut pos = off.wrapping_add(rd64(ctx));
                let mut idx = (pos & 7) as u32;
                pos &= !7;
                let mut dw = rd64(pos) << (idx * 8);
                let mut cnt = (len as i32).wrapping_add(1);
                let mut rem = len as i32;
                let mut s = src;
                loop {
                    for _ in idx..8 {
                        cnt = cnt.wrapping_sub(1);
                        rem = rem.wrapping_sub(1);
                        if cnt <= 0 {
                            break;
                        }
                        let want = lane_byte(s);
                        s += 1;
                        if want != dw >> 56 {
                            return -4;
                        }
                        dw <<= 8;
                    }
                    if rem <= 0 {
                        return 0;
                    }
                    idx = 0;
                    pos += 8;
                    dw = rd64(pos);
                }
            }
        } else if opaque(kind) == 1 {
            {
                if (off as i64) >= end {
                    return 0;
                }
                let base = rd64(ctx);
                let mut p = off.wrapping_add(off).wrapping_add(base);
                let stop = (end as u64).wrapping_add(end as u64).wrapping_add(base);
                let mut s = src;
                loop {
                    let want = lane_byte(s);
                    let dev = rd16(p) as u64;
                    s += 1;
                    p += 2;
                    if dev != want {
                        return -4;
                    }
                    if p == stop {
                        return 0;
                    }
                }
            }
        } else if opaque(kind) == 2 {
            {
                if (off as i64) >= end {
                    return 0;
                }
                let base = rd64(ctx);
                let mut p = off.wrapping_add(base);
                let stop = (end as u64).wrapping_add(base);
                let mut s = src;
                loop {
                    let want = lane_byte(s);
                    let dev = core::ptr::read_volatile(p as *const u8) as u64;
                    s += 1;
                    p += 1;
                    if dev != want {
                        return -4;
                    }
                    if p == stop {
                        return 0;
                    }
                }
            }
        } else {
            0
        }
    }
}

/// 0x09e64: programs `len` bytes at index `idx` a byte (kinds 0, 1) or halfword (kind 2) at a time, skipping equal ones;
/// a bit to set again gives -3, an odd kind 2 source or length -7. The poll's error is returned.
#[inline(never)]
#[unsafe(export_name = "rb_fn_09e64")]
#[unsafe(link_section = ".text.ovf.fn_09e64")]
pub unsafe extern "C" fn program_flash(ctx: u64, idx: u64, src: u64, len: u64) -> i64 {
    unsafe {
        match rd32(ctx + CTX_KIND) {
            0 => {
                if (len as i64) <= 0 {
                    return 0;
                }
                let end = (idx as u32).wrapping_add(len as u32) as i32 as i64 as u64;
                let mut i = idx;
                let mut s = src;
                loop {
                    let want = lane_byte(s);
                    let cur = lane_byte(i.wrapping_add(rd64(ctx)));
                    if want & !cur != 0 {
                        return -3;
                    }
                    if want != cur {
                        names::flash_write(ctx, 0x5555, 0xaa);
                        names::flash_write(ctx, 0x2aaa, 0x55);
                        names::flash_write(ctx, 0x5555, 0xa0);
                        wr64(rd64(ctx).wrapping_add(i << 3), want);
                        let r = names::poll_flash(ctx, i, want);
                        if r < 0 {
                            return r;
                        }
                    }
                    i = i.wrapping_add(1);
                    s += 1;
                    if i == end {
                        return 0;
                    }
                }
            }
            1 => {
                if (len as i64) <= 0 {
                    return 0;
                }
                let end2 = ((idx as u32).wrapping_add(len as u32) as i32 as i64 as u64).wrapping_mul(2);
                let mut off2 = idx.wrapping_add(idx);
                let mut i = idx;
                let mut s = src;
                loop {
                    let base = rd64(ctx);
                    let want = lane_byte(s);
                    let cur = (rd16(base.wrapping_add(off2)) & 0xff) as u64;
                    if want & !cur != 0 {
                        return -3;
                    }
                    if want != cur {
                        wr16(base.wrapping_add(0x1_0000).wrapping_sub(21846), 0xaa);
                        wr16(rd64(ctx).wrapping_add(21844), 0x55);
                        wr16(rd64(ctx).wrapping_add(0x1_0000).wrapping_sub(21846), 0xa0);
                        wr16(rd64(ctx).wrapping_add(off2), want as u16);
                        let r = names::poll_flash(ctx, i, want);
                        if r < 0 {
                            return r;
                        }
                    }
                    off2 = off2.wrapping_add(2);
                    i = i.wrapping_add(1);
                    s += 1;
                    if off2 == end2 {
                        return 0;
                    }
                }
            }
            2 => {
                if (len | src) & 1 != 0 {
                    return -7;
                }
                if (len as i64) <= 0 {
                    return 0;
                }
                let mut rem = len as i32;
                let mut i = idx;
                let mut s = src;
                loop {
                    let base = rd64(ctx);
                    let cur = rd16(base.wrapping_add(i)) as u64;
                    let want = rd16(s) as u64;
                    if want & !cur != 0 {
                        return -3;
                    }
                    if want != cur {
                        wr16(base.wrapping_add(0x1_0000).wrapping_sub(21846), 0xaa);
                        wr16(rd64(ctx).wrapping_add(21844), 0x55);
                        wr16(rd64(ctx).wrapping_add(0x1_0000).wrapping_sub(21846), 0xa0);
                        let base = rd64(ctx);
                        let half = rd16(s);
                        wr16(base.wrapping_add(i), half);
                        let r = names::poll_flash(ctx, i, core::ptr::read_volatile((s + 1) as *const u8) as u64);
                        if r < 0 {
                            return r;
                        }
                    }
                    rem = rem.wrapping_sub(2);
                    i = i.wrapping_add(2);
                    if rem <= 0 {
                        return 0;
                    }
                    s += 2;
                }
            }
            _ => 0,
        }
    }
}

/// 0x0a164: waits for the chip to finish the byte `want` at `idx`: 0 when it reads back, -2 when the timeout flag is set and
/// it does not, -5 when the hook gives up or the bus kind is unknown.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0a164")]
#[unsafe(link_section = ".text.ovf.fn_0a164")]
pub unsafe extern "C" fn poll_flash(ctx: u64, idx: u64, want: u64) -> i64 {
    unsafe {
        let mask: u64 = if rd32(ctx + CTX_SCRAMBLED) == 0 { 32 } else { 4 };
        match rd32(ctx + CTX_KIND) {
            0 => {
                if call_hook(ctx) != 0 {
                    return -5;
                }
                loop {
                    let a = idx.wrapping_add(rd64(ctx));
                    let byte = lane_byte(a);
                    if want == byte {
                        return 0;
                    }
                    if mask & byte != 0 {
                        return if want != lane_byte(a) { -2 } else { 0 };
                    }
                    if call_hook(ctx) != 0 {
                        return -5;
                    }
                }
            }
            1 => {
                if call_hook(ctx) != 0 {
                    return -5;
                }
                loop {
                    let a = rd64(ctx).wrapping_add(idx.wrapping_add(idx));
                    let byte = (rd16(a) & 0xff) as u64;
                    if want == byte {
                        return 0;
                    }
                    if mask & byte != 0 {
                        return if want != (rd16(a) & 0xff) as u64 { -2 } else { 0 };
                    }
                    if call_hook(ctx) != 0 {
                        return -5;
                    }
                }
            }
            2 => {
                if call_hook(ctx) != 0 {
                    return -5;
                }
                loop {
                    let a = idx.wrapping_add(rd64(ctx));
                    let byte = core::ptr::read_volatile((a + 1) as *const u8) as u64;
                    if want == byte {
                        return 0;
                    }
                    if mask & byte != 0 {
                        return if want != core::ptr::read_volatile((a + 1) as *const u8) as u64 { -2 } else { 0 };
                    }
                    if call_hook(ctx) != 0 {
                        return -5;
                    }
                }
            }
            _ => -5,
        }
    }
}

/// 0xa394: `(dev, sector)`: 0 when the 64 KiB sector reads all ones in the device's width, -4 when not, -5 when the prepare hook faults.
#[unsafe(export_name = "rb_fn_0a394")]
#[unsafe(link_section = ".text.fn_0a394")]
#[unsafe(naked)]
pub unsafe extern "C" fn flash_check_erased() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -32",
        "ld $2, 16($4)",
        "sd $16, 0($29)",
        "or $16, $4, $0",
        "sd $17, 8($29)",
        "or $17, $5, $0",
        "beq $2, $0, 1f",
        "sd $31, 16($29)",
        "jalr $2",
        "nop",
        "beq $2, $0, 1f",
        "ld $31, 16($29)",
        "beq $0, $0, 7f",
        "addiu $2, $0, -5",
        "1:",
        "lw $2, 8($16)",
        "addiu $1, $0, 3",
        "beq $2, $0, 3f",
        "addiu $3, $0, 1",
        "beq $2, $1, 4f",
        "lui $10, 0x1",
        "beq $2, $3, 9f",
        "addiu $4, $0, 2",
        "bne $2, $4, 7f",
        "or $2, $0, $0",
        "lui $10, 0x1",
        "sll $9, $17, 0x10",
        "addu $10, $9, $10",
        "slt $5, $9, $10",
        "beq $5, $0, 6f",
        "addiu $8, $0, 255",
        "ld $2, 0($16)",
        "daddu $5, $10, $2",
        "daddu $2, $9, $2",
        "2:",
        "lbu $3, 0($2)",
        "daddiu $2, $2, 1",
        "bne $8, $3, 11f",
        "slt $4, $2, $5",
        "bne $4, $0, 2b",
        "nop",
        "beq $0, $0, 7f",
        "or $2, $0, $0",
        "3:",
        "lui $10, 0x1",
        "4:",
        "sll $9, $17, 0x10",
        "addu $10, $9, $10",
        "slt $5, $9, $10",
        "beq $5, $0, 6f",
        "addiu $8, $0, -1",
        "ld $2, 0($16)",
        "daddu $5, $10, $2",
        "daddu $2, $9, $2",
        "5:",
        "ld $3, 0($2)",
        "daddiu $2, $2, 8",
        "bne $8, $3, 8f",
        "slt $4, $2, $5",
        "bne $4, $0, 5b",
        "nop",
        "6:",
        "or $2, $0, $0",
        "7:",
        "ld $16, 0($29)",
        "ld $17, 8($29)",
        "jr $31",
        "daddiu $29, $29, 32",
        "8:",
        "beq $0, $0, 7b",
        "addiu $2, $0, -4",
        "9:",
        "lui $10, 0x1",
        "sll $9, $17, 0x10",
        "addu $10, $9, $10",
        "slt $5, $9, $10",
        "addiu $8, $0, 255",
        "daddu $2, $9, $9",
        "beq $5, $0, 6b",
        "daddu $4, $10, $10",
        "ld $3, 0($16)",
        "daddu $4, $4, $3",
        "daddu $2, $2, $3",
        "10:",
        "lhu $5, 0($2)",
        "daddiu $2, $2, 2",
        "bne $8, $5, 12f",
        "slt $6, $2, $4",
        "bne $6, $0, 10b",
        "nop",
        "beq $0, $0, 7b",
        "or $2, $0, $0",
        "11:",
        "beq $0, $0, 7b",
        "addiu $2, $0, -4",
        "12:",
        "beq $0, $0, 7b",
        "addiu $2, $0, -4",
        ".set pop",
    )
}

/// 0xa4ec: `(base, sector, wait)`: six writes through 0xa6dc of the unlock, erase and sector-erase command cycle (0xaa, 0x55, 0x80, 0xaa, 0x55 at 0x5555 and 0x2aaa, then 0x30 at `sector`), then 0xa164 with `wait` and 0xff; returns its result.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0a4ec")]
#[unsafe(link_section = ".text.fn_0a4ec")]
pub unsafe extern "C" fn erase_sector() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-32",
        "sd $16,0($29)",
        "or $16,$4,$0",
        "sd $6,24($29)",
        "addiu $6,$0,170",
        "sd $30,16($29)",
        "or $30,$5,$0",
        "sd $31,8($29)",
        "jal fn_0a6dc",
        "addiu $5,$0,21845",
        "or $4,$16,$0",
        "addiu $6,$0,85",
        "jal fn_0a6dc",
        "addiu $5,$0,10922",
        "or $4,$16,$0",
        "addiu $6,$0,128",
        "jal fn_0a6dc",
        "addiu $5,$0,21845",
        "or $4,$16,$0",
        "addiu $6,$0,170",
        "jal fn_0a6dc",
        "addiu $5,$0,21845",
        "or $4,$16,$0",
        "addiu $6,$0,85",
        "jal fn_0a6dc",
        "addiu $5,$0,10922",
        "or $4,$16,$0",
        "or $5,$30,$0",
        "jal fn_0a6dc",
        "addiu $6,$0,48",
        "ld $30,16($29)",
        "or $4,$16,$0",
        "ld $5,24($29)",
        "jal fn_0a164",
        "addiu $6,$0,255",
        "ld $31,8($29)",
        "ld $16,0($29)",
        "jr $31",
        "daddiu $29,$29,32",
        ".set pop",
    )
}

/// Checks that `a1` lands inside the window at the offset held in the word at 104 of `a0`.
/// Returns 0 when the window check passes and -1 after the error message.
#[unsafe(export_name = "fn_0a630")]
#[unsafe(link_section = ".text.fn_0a630")]
#[inline(never)]
pub unsafe extern "C" fn check_window_offset(a0: u64, a1: u64, a2: u64) -> i64 {
    let t0 = sext32(unsafe { rd32(a0 + 104) } as u64);
    let shifted = sext32(sext32(t0.wrapping_add(a1)) << 16);
    let v0 = unsafe { read_bytes(a0, shifted, a2, 28) };
    if v0 >= 0 {
        return 0;
    }
    let msg = unsafe { names::flash_error_text(v0 as u64) };
    unsafe { names::console_printf(FMT_ERROR_READING_HEADER, a1, msg) };
    -1
}

/// Stores four window bases in the structure at `a0`, derived from the word at 104. Returns the
/// value left in v0, the base at 120.
#[unsafe(export_name = "fn_0a6a4")]
#[unsafe(link_section = ".text.fn_0a6a4")]
#[inline(never)]
pub unsafe extern "C" fn set_window_bases(a0: u64) -> u64 {
    let at = unsafe { rd32(a0 + 104) } << 16;
    unsafe {
        wr32(a0 + 128, at.wrapping_add(0x2_0000));
        wr32(a0 + 124, at.wrapping_add(0x1_0100));
        wr32(a0 + 120, at.wrapping_add(0x1_0000));
        wr32(a0 + 116, at.wrapping_add(0x100));
    }
    at.wrapping_add(0x1_0000) as i32 as i64 as u64
}

/// One flash write at `index` of the context's chip, in the context's access width. A scrambled
/// context has the data lines reversed and address bits 4 to 15 mirrored, eight bytes per slot.
#[unsafe(export_name = "fn_0a6dc")]
#[unsafe(link_section = ".text.fn_0a6dc")]
#[inline(never)]
pub unsafe extern "C" fn flash_write(ctx: u64, index: u64, value: u64) {
    unsafe {
        let base = rd64(ctx + CTX_BASE);
        match rd32(ctx + CTX_WIDTH) {
            0 => {
                if rd32(ctx + CTX_SCRAMBLED) == 0 {
                    wr64(base.wrapping_add(index << 3), value);
                } else {
                    let a = index as u32;
                    let mirrored = ((a >> 4) as u16 & 0xfff).reverse_bits() >> 4;
                    let slot = (a & 0xffff_000f) | ((mirrored as u32) << 4);
                    let byte = (value as u8).reverse_bits();
                    wr64(base.wrapping_add((slot as u64) << 3), byte as u64);
                }
            }
            3 => wr64(base.wrapping_add(index << 3), value as i16 as i64 as u64),
            1 | 2 => wr16(base.wrapping_add(index.wrapping_add(index)), value as u16),
            _ => {}
        }
    }
}

/// 0x0a888: reads the chip's manufacturer and device codes (autoselect) into `*id_a`, `*id_b` and the context, bit-reversed on a
/// scrambled bus; known parts give 0 (some set bus kind 2), others -6.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0a888")]
#[unsafe(link_section = ".text.ovf.fn_0a888")]
pub unsafe extern "C" fn identify_flash(ctx: u64, id_a: u64, id_b: u64) -> i64 {
    unsafe {
        names::flash_reset(ctx);
        names::flash_write(ctx, 0x5555, 0xaa);
        names::flash_write(ctx, 0x2aaa, 0x55);
        names::flash_write(ctx, 0x5555, 0x90);
        match rd32(ctx + CTX_KIND) {
            0 => {
                let base = rd64(ctx);
                let a = lane_byte(base) as u32;
                wr32(id_a, a);
                let scrambled = rd32(ctx + CTX_SCRAMBLED) != 0;
                let b = lane_byte(base + 1) as u32;
                if scrambled {
                    wr32(id_a, (a as u8).reverse_bits() as u32);
                    wr32(id_b, (b as u8).reverse_bits() as u32);
                } else {
                    wr32(id_b, b);
                }
            }
            1 | 2 => {
                let base = rd64(ctx);
                let a = rd16(base) as u32;
                let b = rd16(base + 2) as u32;
                wr32(id_b, b);
                wr32(id_a, a);
            }
            _ => {}
        }
        wr32(ctx + CTX_ID_B, rd32(id_b));
        wr32(ctx + CTX_ID_A, rd32(id_a));
        names::flash_reset(ctx);
        let a = rd32(id_a);
        let b = rd32(id_b);
        match (a, b) {
            (1, 0x22da) | (32, 0xd7) | (4, 0x22da) => {
                wr32(ctx + CTX_KIND, 2);
                0
            }
            (173, 213) | (32, 241) | (1, 213) | (1, 173) => 0,
            _ => -6,
        }
    }
}

/// Puts the chip behind `ctx` back in read mode.
#[unsafe(export_name = "fn_0adac")]
#[unsafe(link_section = ".text.fn_0adac")]
#[inline(never)]
pub unsafe extern "C" fn flash_reset(ctx: u64) {
    unsafe { flash_write(ctx, 0, FLASH_RESET) };
}

/// 0x1be24: programs the range and then verifies it; the first negative answer is the result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1be24")]
#[unsafe(link_section = ".text.ovf.fn_1be24")]
pub unsafe extern "C" fn program_and_verify(ctx: u64, off: u64, src: u64, len: u64) -> i64 {
    unsafe {
        let r = names::program_flash(ctx, off, src, len);
        if r < 0 {
            return r;
        }
        let r = names::verify_flash(ctx, off, src, len);
        if r < 0 { r } else { 0 }
    }
}

/// 0x1be78: `(ctx, mask)`: for each bit of the low 16 of `mask`, by the mode word at ctx+8, erases the flash blocks of that sector (0x0a4ec; mode 1 and 2 differ for the last two
/// sectors), then checks each (0x0a394); the first negative answer is returned, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1be78")]
#[unsafe(link_section = ".text.ovf.fn_1be78")]
pub unsafe extern "C" fn erase_blocks(ctx: u64, mask: u64) -> i64 {
    unsafe {
        names::flash_reset(ctx);
        let m = mask & 0xffff;
        if m == 0 {
            return 0;
        }
        erase_blocks_piece(ctx, m);
        for i in 0..16u32 {
            if m & (1 << i) != 0 {
                let r = names::flash_check_erased(ctx, i as u64);
                if r < 0 {
                    return r;
                }
            }
        }
        0
    }
}

/// The first half of 0x1be78: erases the flash blocks of each sector `m` selects, by the mode word at ctx+8. Its own piece, for the same reason as 0x190b8's.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1be78_erase")]
#[unsafe(link_section = ".text.ovf.fn_1be78.erase")]
pub(crate) unsafe extern "C" fn erase_blocks_piece(ctx: u64, m: u64) {
    unsafe {
        let mut s2: u64 = 0;
        let mut s3: u64 = 0;
        for i in 0..16u32 {
            if m & (1 << i) != 0 {
                let mode = sx32(rd32(ctx + 8));
                if mode == 0 {
                    names::erase_sector(ctx, s2, s2);
                } else if mode == 1 {
                    if i < 15 {
                        names::erase_sector(ctx, s2, s2);
                    } else {
                        for x in [0xf_0000u64, 0xf_8000, 0xf_a000, 0xf_c000] {
                            names::erase_sector(ctx, x, x);
                        }
                    }
                } else if mode == 2 {
                    if i < 15 {
                        names::erase_sector(ctx, s3, s2);
                    } else {
                        for (lo, hi) in [(0x7_8000u64, 0xf_0000u64), (0x7_c000, 0xf_8000), (0x7_d000, 0xf_a000), (0x7_e000, 0xf_c000)] {
                            names::erase_sector(ctx, lo, hi);
                        }
                    }
                }
            }
            s2 = s2.wrapping_add(0x1_0000);
            s3 = s3.wrapping_add(0x8000);
        }
    }
}

/// 0x1c09c: `(n)`: for `n` in -7 to 0 jumps to the matching address-return routine from 0x1c120 down to 0x1c0d8 (a table in SGI's data); otherwise returns `gp[-32744] + 0x6c78`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1c09c")]
#[unsafe(link_section = ".text.fn_1c09c")]
pub unsafe extern "C" fn flash_error_text() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "ld $2, -32728($28)",
        "addiu $3, $4, 7",
        "sltiu $4, $3, 8",
        "dsll $3, $3, 0x3",
        "daddiu $2, $2, 144",
        "beq $4, $0, .Lbc_1c0c8",
        "daddu $2, $2, $3",
        "ld $3, 0($2)",
        "ld $2, -32688($28)",
        "jr $3",
        "daddiu $2, $2, 12760",
        ".Lbc_1c0c8:",
        "ld $2, -32744($28)",
        "daddiu $2, $2, 27768",
        ".global rb_fn_1c09c_at_34",
        "rb_fn_1c09c_at_34:",
        "jr $31",
        "nop",
        ".set pop",
    )
}

/// `ld` from SGI's global-pointer table, which holds the base of each string pool.
macro_rules! gp_slot {
    ($off:literal) => {{
        let v: u64;
        unsafe {
            core::arch::asm!("ld {v}, {o}($gp)", v = out(reg) v, o = const $off, options(pure, readonly, nostack, preserves_flags))
        };
        v
    }};
}

/// 0x1c0d8: the text 'No error'.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c0d8")]
#[unsafe(link_section = ".text.fn_1c0d8")]
pub unsafe extern "C" fn flash_text_none() -> u64 {
    gp_slot!(-32720) + 0x7e50
}

/// 0x1c0e4: the text 'Chip not responding'.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c0e4")]
#[unsafe(link_section = ".text.fn_1c0e4")]
pub unsafe extern "C" fn flash_text_no_response() -> u64 {
    gp_slot!(-32688) + 0x31c0
}

/// 0x1c0f0: the text 'Cannot program a 0 into a 1'.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c0f0")]
#[unsafe(link_section = ".text.fn_1c0f0")]
pub unsafe extern "C" fn flash_text_zero_to_one() -> u64 {
    gp_slot!(-32688) + 0x31f8
}

/// 0x1c0fc: the text 'Data verify failed'.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c0fc")]
#[unsafe(link_section = ".text.fn_1c0fc")]
pub unsafe extern "C" fn flash_text_verify_failed() -> u64 {
    gp_slot!(-32688) + 0x3218
}

/// 0x1c108: the text 'Operation externally aborted'.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c108")]
#[unsafe(link_section = ".text.fn_1c108")]
pub unsafe extern "C" fn flash_text_aborted() -> u64 {
    gp_slot!(-32688) + 0x3230
}

/// 0x1c114: the text 'Unknown manufacturer/device ID'.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c114")]
#[unsafe(link_section = ".text.fn_1c114")]
pub unsafe extern "C" fn flash_text_unknown_chip() -> u64 {
    gp_slot!(-32688) + 0x3250
}

/// 0x1c120: the text 'Odd buffer or length not allowed with IO6 P1'.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c120")]
#[unsafe(link_section = ".text.fn_1c120")]
pub unsafe extern "C" fn flash_text_odd_length() -> u64 {
    gp_slot!(-32688) + 0x3270
}

/// 0x1bc5c, called at SGI's address: the rebuilt body sits in the flash tail behind a jump there, and a call by symbol would skip the jump.
#[inline(always)]
unsafe fn open_log_at(ctx: u64, node: u64, n: u64) -> i64 {
    unsafe {
        let mut f: usize = crate::code_at!(0x1bc5c, names::open_promlog);
        core::arch::asm!("/* {0} */", inout(reg) f, options(pure, nomem, nostack));
        transmute::<usize, unsafe extern "C" fn(u64, u64, u64) -> i64>(f)(ctx, node, n)
    }
}

/// A message of the remote-PROM update, in the pool `gp[-32744]` addresses.
macro_rules! update_text {
    ($off:literal) => {
        gp_slot!(-32744) + $off
    };
}

/// The update's stack: the flash context (`CTX_*` offsets), the two chip ids and the chunk being programmed.
#[repr(C)]
struct UpdateFrame {
    ctx: [u64; 13],
    id_a: u32,
    id_b: u32,
    chunk: [u8; 256],
}

/// 0x1c400: `(owner, args)`: erases and reprograms the PROM of the node numbered by the halfword at `args`, 256 bytes
/// at a time; the 80 bytes at `args + 8` replace bytes 96-175 of the first chunk. Returns the last call's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c400")]
#[unsafe(link_section = ".text.fn_1c400")]
pub unsafe extern "C" fn update_remote_prom(owner: u64, args: u64) -> u64 {
    unsafe {
        let mut f = MaybeUninit::<UpdateFrame>::uninit();
        let ctx = f.as_mut_ptr() as u64;
        let mut mode = sx32(rd32(gp_slot!(-30816)));
        let node = rd16(args) as i16 as i64 as u64;
        if mode == 0 {
            mode = 1;
        }
        let win = (node << 32).wrapping_add(gp_slot!(-30808));
        let hi = (rd32(gp_slot!(-30792)) as u64) << 49;
        wr64(win + 24, (rd64(win + 24) & gp_slot!(-30800)) | (mode << 44) | hi);
        wr64(ctx + 32, 0);
        wr64(ctx + CTX_HOOK, gp_slot!(-32672));
        wr64(ctx + 24, owner);
        wr32(ctx + 8, 0);
        wr64(ctx, (node << 32).wrapping_add(gp_slot!(-30824)));
        let chip = names::identify_either_bus(ctx, ctx + 104, ctx + 108);
        if chip < 0 && chip != -6 {
            let why = names::flash_error_text(chip as u64);
            return names::console_printf(update_text!(14256), node, why);
        }
        names::console_printf(update_text!(14304), node, sx32(rd32(ctx + 104)), sx32(rd32(ctx + 108)));
        if chip == -6 {
            names::console_printf(update_text!(14352), node);
        }
        names::console_printf(update_text!(14408), node);
        names::set_led(u64::MAX);
        names::write_node_indexed_register(node, 0, u64::MAX);
        names::write_node_indexed_register(node, 1, u64::MAX);
        let erased = names::erase_blocks(ctx, 0x3fff);
        if erased < 0 {
            let why = names::flash_error_text(erased as u64);
            return names::console_printf(update_text!(14456), node, why);
        }
        names::console_printf(update_text!(14496), node);
        names::console_printf(update_text!(14520), node);
        let mut src = gp_slot!(-30832);
        let total = gp_slot!(-32664).wrapping_sub(gp_slot!(-32656));
        let mut off = 0u64;
        let mut left = sx32(total as u32);
        let chunk = ctx + 112;
        while (left as i64) > 0 {
            // `left` is positive here, so `total` is not zero; the check would pull in a panic routine.
            core::hint::assert_unchecked(total != 0);
            let sh = (off << 3) / total & 31;
            names::set_led(!(127 >> sh));
            names::write_node_indexed_register(node, 0, sx32((254u32 << sh) as u32));
            names::write_node_indexed_register(node, 1, !(1u64 << ((names::usec_now() >> 16) & 7)));
            let n = if 256 < left { 256 } else { left };
            names::move_bytes(chunk, src, n);
            if off == 0 {
                names::move_bytes(chunk + 96, args + 8, 80);
            }
            let wrote = names::program_and_verify(ctx, off, chunk, n);
            if wrote < 0 {
                let why = names::flash_error_text(wrote as u64);
                return names::console_printf(update_text!(14544), node, why);
            }
            off += n;
            src += n;
            if off & 0xffff == 0 || off == total {
                names::console_printf(update_text!(14592), node, off);
            }
            left = sx32(total.wrapping_sub(off) as u32);
        }
        names::console_printf(update_text!(14624), node);
        let mut copy = MaybeUninit::<[u64; 13]>::uninit();
        let dst = copy.as_mut_ptr() as u64;
        let mut i = 0;
        while i < 13 {
            wr64(dst + i * 8, rd64(ctx + i * 8));
            i += 1;
        }
        let mut r = open_log_at(dst, node, 8);
        if r == -2 {
            names::console_printf(update_text!(14656), node);
            r = open_log_at(dst, node, 13);
        }
        r as u64
    }
}

/// Copies `len` bytes from offset `off` of the chip behind `ctx` to `dst`, one byte per access
/// as the context's width says: kinds 0 and 3 read aligned doublewords, 1 halfwords, 2 bytes.
#[unsafe(export_name = "fn_2ac3c")]
#[unsafe(link_section = ".text.fn_2ac3c")]
#[inline(never)]
pub unsafe extern "C" fn read_bytes(ctx: u64, off: u64, dst: u64, len: u64) -> i64 {
    unsafe {
        if len == 0 {
            return 0;
        }
        let mut dst = dst;
        let width = rd32(ctx + CTX_WIDTH);
        // Plain tests, not a `match`: the compiler would emit a jump table, which needs flash data.
        if width == 0 || width == 3 {
            let p = rd64(ctx + CTX_BASE).wrapping_add(off);
            let mut at = p & !7;
            let mut idx = p & 7;
            let mut left = len as i64;
            let mut dw = rd64(at) << (idx << 3);
            loop {
                while idx < 8 && left > 0 {
                    wr8(dst, (dw >> 56) as u8);
                    dst += 1;
                    dw <<= 8;
                    idx += 1;
                    left -= 1;
                }
                if left <= 0 {
                    return 0;
                }
                at += 8;
                idx = 0;
                dw = rd64(at);
            }
        }
        keep_branch!();
        if width == 1 {
            let end = sext32(off.wrapping_add(len));
            if (off as i64) >= end as i64 {
                return 0;
            }
            let stop = end.wrapping_add(end);
            let mut v = off.wrapping_add(off);
            loop {
                let b = rd16(rd64(ctx + CTX_BASE).wrapping_add(v));
                v = v.wrapping_add(2);
                wr8(dst, b as u8);
                dst += 1;
                if v == stop {
                    return 0;
                }
            }
        }
        keep_branch!();
        if width == 2 {
            let end = sext32(off.wrapping_add(len));
            if (off as i64) >= end as i64 {
                return 0;
            }
            let mut a = off;
            loop {
                let b = rd8(rd64(ctx + CTX_BASE).wrapping_add(a));
                a = sext32(a.wrapping_add(1));
                wr8(dst, b);
                dst += 1;
                if a == end {
                    return 0;
                }
            }
        }
        0
    }
}

/// 0x2ad8c: identifies the chip on an unscrambled bus, then on a scrambled one; the scrambled flag stays
/// set only when that worked. Gives the first attempt's answer when both fail.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ad8c")]
#[unsafe(link_section = ".text.ovf.fn_2ad8c")]
pub unsafe extern "C" fn identify_either_bus(ctx: u64, id_a: u64, id_b: u64) -> i64 {
    unsafe {
        wr32(ctx + CTX_SCRAMBLED, 0);
        let first = names::identify_flash(ctx, id_a, id_b);
        if first == 0 {
            return 0;
        }
        wr32(ctx + CTX_SCRAMBLED, 1);
        if names::identify_flash(ctx, id_a, id_b) == 0 {
            return 0;
        }
        wr32(ctx + CTX_SCRAMBLED, 0);
        first
    }
}



/// The flash command's stack: a row per node (halfword node number, 80 bytes of settings, 88 bytes in all)
/// and the answer line.
#[repr(C)]
struct NodesFrame {
    rows: [[u64; 11]; 32],
    line: [u8; 8],
}

const ROW: u64 = 88;

/// A halfword node number as the `lh` that loads it gives it.
#[inline(always)]
unsafe fn row_node(row: u64) -> u64 {
    unsafe { rd16(row) as i16 as i64 as u64 }
}

/// 0x1d368: `(args, mode)`: the PROM flash command for the nodes `pop_word` names. Mode 1 reads their settings, 2 edits the
/// first's, else the PROM's are copied in; rows that differ are asked about, then the CPUs are held, flashed and restarted.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1d368")]
#[unsafe(link_section = ".text.fn_1d368")]
pub unsafe extern "C" fn flash_nodes_command(args: u64, mode: u64) {
    unsafe {
        let mut fr = MaybeUninit::<NodesFrame>::uninit();
        let rows = fr.as_mut_ptr() as u64;
        let line = rows + 2816;
        if 0xe0000 < gp_slot!(-32664).wrapping_sub(gp_slot!(-32656)) {
            names::console_printf(update_text!(14696));
            return;
        }
        if rd32(rd64(args + 8)) == 0 {
            if names::get_sp() < gp_slot!(-30752) {
                names::console_printf(update_text!(14744));
                return;
            }
            names::console_printf(update_text!(14776));
        }
        let end = gp_slot!(-30744);
        let mut n: u64 = 0;
        let mut w = names::pop_word(args);
        while w != end {
            if n < 32 {
                wr16(rows + n * ROW, w as u16);
                n += 1;
            }
            w = names::pop_word(args);
        }
        let mut i = 0;
        while i < n {
            let node = row_node(rows + i * ROW);
            if names::test_remote_access(node) == 0 {
                names::console_printf(update_text!(14856), node);
                return;
            }
            i += 1;
        }
        let settings = gp_slot!(-30768);
        i = 0;
        while i < n {
            let row = rows + i * ROW;
            let node = row_node(row);
            if mode == 1 {
                if names::edit_node_settings(node, row + 8, 0) < 0 {
                    return;
                }
            } else if mode == 2 {
                names::edit_node_settings(node, row + 8, 1);
                return;
            } else {
                names::move_bytes(row + 8, settings, 80);
                if names::board_is_ip31(node, 0, 0) >= 0 {
                    names::node_record_nibble(node, row + 8);
                }
                wr32(row + 60, 0);
                names::record_checksum_delta(settings, row + 8);
            }
            i += 1;
        }
        let mut differs = false;
        i = 0;
        while i < n {
            let row = rows + i * ROW;
            // The Hub register reads keep SGI's order: the first four always, the rest while the row still matches.
            let first = rd32(settings);
            let reg70 = rd64(gp_slot!(-30720));
            let reg68 = rd64(gp_slot!(-30728));
            let reg78 = rd64(gp_slot!(-30712));
            let mut same = first == rd32(row + 8);
            if same {
                let reg64 = rd32(gp_slot!(-30736));
                let reg80 = rd64(gp_slot!(-30704));
                same = reg64 == rd32(row + 12)
                    && reg68 == rd64(row + 16)
                    && reg70 == rd64(row + 24)
                    && reg78 == rd64(row + 32)
                    && reg80 == rd64(row + 40)
                    && rd32(gp_slot!(-30696)) == rd32(row + 48)
                    && rd32(gp_slot!(-30792)) == rd32(row + 52)
                    && rd32(gp_slot!(-30880)) == rd32(row + 56)
                    && rd32(gp_slot!(-30816)) == rd32(row + 68)
                    && rd32(gp_slot!(-30688)) == rd32(row + 80);
            }
            if !same {
                names::console_printf(update_text!(14896), row_node(row));
                differs = true;
            }
            i += 1;
        }
        if differs {
            names::console_printf(update_text!(14952));
            if names::read_console_line(line, 8) == 0 {
                return;
            }
            let c = rd8(line);
            if c != b'y' && c != b'Y' {
                return;
            }
        }
        let win = gp_slot!(-30856);
        i = 0;
        while i < n {
            let node = row_node(rows + i * ROW);
            if node == names::node_number_5ac1c() {
                names::console_printf(update_text!(14984), node);
                return;
            }
            names::console_printf(update_text!(15016), node);
            let w = win.wrapping_add(node << 32);
            wr64(w + 80, 0);
            wr64(w + 88, 0);
            i += 1;
        }
        if n == 1 {
            names::update_remote_prom(0, rows);
        } else {
            let kind = rd32(rd64(args + 8));
            if kind == 0 {
                names::console_printf(update_text!(15040));
                return;
            }
            let (addr, base);
            if kind == 1 || kind == 2 {
                addr = (names::node_number_5ac1c() << 32) | gp_slot!(-30680);
                base = (names::node_number_5ac1c() << 32) | gp_slot!(-30672);
            } else {
                // SGI reads two stack words it never wrote on this path.
                let (a, b) = (MaybeUninit::<u64>::uninit(), MaybeUninit::<u64>::uninit());
                addr = core::ptr::read_volatile(a.as_ptr());
                base = core::ptr::read_volatile(b.as_ptr());
            }
            names::clear_word(addr);
            i = 0;
            while i < n {
                names::park_and_start(addr, gp_slot!(-32648), base + 8192 * (i + 1), rows + i * ROW);
                i += 1;
            }
            names::run_parked_contexts(addr);
        }
        i = 0;
        while i < n {
            let node = row_node(rows + i * ROW);
            names::console_printf(update_text!(15088), node);
            let w = gp_slot!(-30856).wrapping_add(node << 32);
            wr64(w + 80, 1);
            wr64(w + 88, 1);
            wr64(w + 112, 1);
            wr64(w + 120, 1);
            i += 1;
        }
    }
}
