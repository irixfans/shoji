//! monitor subsystem. Offsets of every function: subsystems.tsv.

#![allow(clippy::missing_safety_doc, dead_code, unused_assignments, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use crate::hw::{rd8, rd16, rd32, rd64, wr8, wr16, wr32, wr64};

macro_rules! pool_c { ($o:expr) => { gp_ld!(-32512) + $o }; } // 0x6dfe8: path parser strings, UART timeout message

/// A pointer-table slot SGI's code loads relative to $gp (the register holds the table's middle).
macro_rules! gp_ld {
    ($off:literal) => {{
        let v: u64;
        core::arch::asm!(concat!("ld {v}, ", $off, "($gp)"), v = out(reg) v, options(readonly, nostack));
        v
    }};
}

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// `g!` that the compiler reloads at each use, as SGI's code does, instead of holding it in a saved register.
macro_rules! gx {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(nostack, preserves_flags)) };
        v
    }};
}

/// The entry of SGI's global-pointer table at `$gp + off`, for an offset known only at run time. The little-endian image
/// stores that table in the CPU's order (tools/pack/freelink.py), so it is loaded as it is, not through `rd64`.
#[cfg(target_endian = "little")]
#[inline(always)]
unsafe fn gp_entry(off: i64) -> u64 {
    let v: u64;
    unsafe { asm!("daddu {v}, $gp, {o}", "ld {v}, 0({v})", v = out(reg) v, o = in(reg) off, options(readonly, nostack, preserves_flags)) };
    v
}

/// Hides a pointer's origin from the optimiser so a later step is not re-derived from an earlier one.
#[inline(always)]
fn opaque(mut v: *const u8) -> *const u8 {
    unsafe { core::arch::asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack)) };
    v
}

const BAD_ADDR_REG: u64 = 0x9200_0000_0100_0020;

const S_VERBOSE: u64 = win(STR_BASE + 17656);

const S_ON: u64 = win(STR_BASE + 16512);

const S_OFF: u64 = win(STR_BASE + 16516);

#[inline(always)]
fn sx32(v: u32) -> u64 {
    v as i32 as i64 as u64
}

/// A pointer into the PROM's mapped window.
#[inline(always)]
const fn win(p: u64) -> u64 {
    0xc000_0000_0000_0000 + p
}

const STR_BASE: u64 = 0x1fc6_0000 + 24552;

#[inline(always)]
fn sx16(v: u16) -> u64 {
    v as i16 as i64 as u64
}

/// The text `n` past the first string pool.
#[inline(always)]
unsafe fn s1(n: u64) -> u64 {
    g!(-32744) + n
}

/// PROM text and tables in the node window, by the flash offset of the three bases the code builds addresses from.
const B1: u64 = 0xC000_0000_1FC5_DFE8;

const B2: u64 = 0xC000_0000_1FC6_5FE8;

/// The 8-entry owner-state and 4-entry owner-kind name tables.
const STATE_NAMES: u64 = 0xC000_0000_1FCC_BCA0;

const KIND_NAMES: u64 = 0xC000_0000_1FCC_BCE0;

/// The address of a memory line's directory word through the uncached node window: the node's bits 39:32, the line bits 29:10 and the 128-byte slot.
#[inline(always)]
fn dir_word(a: u64, second: bool) -> u64 {
    let base = 0x9000_0000_C000_0200u64 | if second { 8 } else { 0 };
    base | ((a >> 3) & 0x1F0) | ((a >> 2) & 0x3FFF_FC00) | (a & (0xFFu64 << 32))
}

#[inline(always)]
fn sext32(v: u64) -> u64 {
    v as i32 as i64 as u64
}

#[inline(always)]
unsafe fn tables_body(args: u64, remote: bool) -> Result<u64, i64> {
    unsafe {
        let mut h = 0u64;
        let mut hub = true;
        let mut stored = 0i64;
        if remote {
            h = names::pop_word(args);
            let (r, w) = read_code(h, 0x60_0000);
            if r < 0 {
                return Err(r);
            }
            stored = r;
            hub = w & 0xF == 0;
        }
        let which = if hub { B2 + 17408 } else { B2 + 17416 };
        let mut ret = 0;
        for table in 0..2u64 {
            names::console_printf(if table == 0 { B2 + 17384 } else { B2 + 17448 }, which);
            let (rows, local_at, remote_at) = match (table, hub) {
                (0, true) => (16, 0x9200_0000_0163_8100u64, 0x63_8100u64),
                (0, false) => (16, 0x9200_0000_0163_8100, 0x7_0100),
                (_, true) => (32, 0x9200_0000_0163_8000, 0x63_8000),
                (_, false) => (32, 0x9200_0000_0163_8000, 0x7_0000),
            };
            for i in 0..rows {
                let v = if remote {
                    let (r, w) = read_code(h, remote_at + 8 * i);
                    if table == 0 {
                        stored = r;
                    }
                    if r < 0 {
                        return Err(stored);
                    }
                    w
                } else {
                    rd64(local_at + 8 * i)
                };
                let (pre, post) = match i % 4 {
                    0 => (B2 + 17440, B2 + 17444),
                    3 => (B1 + 11648, B1 + 1020),
                    _ => (B1 + 11648, B2 + 17444),
                };
                ret = names::console_printf(B2 + 17424, pre, i, v & 0xFF_FFFF, post);
            }
        }
        Ok(ret)
    }
}

#[inline(always)]
unsafe fn read_code(h: u64, reg: u64) -> (i64, u64) {
    unsafe {
        let mut v = 0u64;
        let r = names::hub_block_read_local(h, 0, reg, &mut v as *mut u64 as u64);
        (r, rd64(&raw mut v as u64))
    }
}



/// 0x13b7c: `(p)`: sets bit 18 of the status register (0x3f80, 0x3f74) and calls 0x5464 on `p`. With `p` zero it builds one from the current node:
/// its window at 0xa800000000000000 or'd with 0x3fff000, less 0x10000 when the register at 0x9200000001000020 is non-zero.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13b7c")]
#[unsafe(link_section = ".text.ovf.fn_13b7c")]
pub unsafe extern "C" fn set_status_and_call(p: u64) -> u64 {
    unsafe {
        let mut p = p;
        if p == 0 {
            let n = names::node_number_5ac1c();
            let r = rd64(BAD_ADDR_REG);
            p = ((n << 32).wrapping_add(0xa800_0000_0000_0000)) | 0x03ff_f000;
            if r != 0 {
                p = p.wrapping_add(0xffff_ffff_ffff_0000);
            }
        }
        let sr = names::get_f0();
        names::set_f0(sr | 0x4_0000);
        names::enter_pod_on_new_stack(p)
    }
}

/// 0x13c08: `(args, flag)`: 0x13b7c on the node 0x32cbc reads from `args`, or on 0 when `flag` is zero.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13c08")]
#[unsafe(link_section = ".text.ovf.fn_13c08")]
pub unsafe extern "C" fn set_status_command(args: u64, flag: u64) -> u64 {
    unsafe {
        let a = if flag != 0 { names::pop_word(args) } else { 0 };
        names::set_status_and_call(a)
    }
}

/// 0x13c3c: when bit 13 of the register 0x3f80 reads is set, prints a message and clears it (0x3f74); else prints one of two messages by whether the record at +208 of the node's block has a word at +48, setting the bit in the first case. A second routine at 0x13d48 only calls it.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_13c3c")]
#[unsafe(link_section = ".text.fn_13c3c")]
pub unsafe extern "C" fn report_status_bit() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-16",
        "sd $31,0($29)",
        "jal fn_03f80",
        "sll $0,$0,0x0",
        "andi $1,$2,0x2000",
        "beq $1,$0,L13c3c_13c94",
        "lui $4,0xc000",
        "lui $5,0x1fcd",
        "daddiu $4,$4,0",
        "daddiu $5,$5,-13112",
        "dsll32 $4,$4,0x0",
        "dadd $4,$4,$5",
        "jal fn_57844",
        "ld $4,20496($4)",
        "jal fn_03f80",
        "sll $0,$0,0x0",
        "addiu $4,$0,-8193",
        "jal fn_03f74",
        "and $4,$2,$4",
        "ld $31,0($29)",
        "L13c3c_13c8c:",
        "jr $31",
        "daddiu $29,$29,16",
        "L13c3c_13c94:",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "dsll32 $6,$2,0x0",
        "addiu $5,$0,-53",
        "dsll32 $5,$5,0x19",
        "daddu $5,$5,$6",
        "ori $5,$5,0x2000",
        "ld $5,208($5)",
        "beq $5,$0,L13c3c_13d24",
        "lui $4,0xc000",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "dsll32 $7,$2,0x0",
        "addiu $6,$0,-53",
        "dsll32 $6,$6,0x19",
        "daddu $6,$6,$7",
        "ori $6,$6,0x2000",
        "ld $6,208($6)",
        "ld $6,48($6)",
        "beq $6,$0,L13c3c_13d24",
        "lui $4,0xc000",
        "lui $4,0xc000",
        "lui $5,0x1fcd",
        "daddiu $4,$4,0",
        "daddiu $5,$5,-13112",
        "dsll32 $4,$4,0x0",
        "dadd $4,$4,$5",
        "jal fn_57844",
        "ld $4,20504($4)",
        "jal fn_03f80",
        "sll $0,$0,0x0",
        "jal fn_03f74",
        "ori $4,$2,0x2000",
        "beq $0,$0,L13c3c_13c8c",
        "ld $31,0($29)",
        "lui $4,0xc000",
        "L13c3c_13d24:",
        "lui $5,0x1fcd",
        "daddiu $4,$4,0",
        "daddiu $5,$5,-13112",
        "dsll32 $4,$4,0x0",
        "dadd $4,$4,$5",
        "jal fn_57844",
        "ld $4,20512($4)",
        "beq $0,$0,L13c3c_13c8c",
        "ld $31,0($29)",
        "daddiu $29,$29,-16",
        "sd $31,0($29)",
        "jal fn_13c3c",
        "sll $0,$0,0x0",
        "ld $31,0($29)",
        "jr $31",
        "daddiu $29,$29,16",
        ".set pop",
    )
}

/// 0x13d64: `(args, flag)`: with `flag` calls 0x36ffc on the node 0x32cbc reads and the block's second word; without it zeroes the word at +32 of
/// that block's pointer and clears bit 14 of the status register.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13d64")]
#[unsafe(link_section = ".text.ovf.fn_13d64")]
pub unsafe extern "C" fn status_bit_command(args: u64, flag: u64) -> u64 {
    unsafe {
        if flag != 0 {
            let n = names::pop_word(args);
            return names::use_alternate_register_set(n, rd64(args + 8));
        }
        let p = rd64(args + 8);
        wr64(p + 32, 0);
        let sr = names::get_f0();
        names::set_f0(sr & 0xffff_ffff_ffff_bfff)
    }
}

/// 0x13dbc: `(args, flag)`: with `flag` calls 0x3fa4 on the node 0x32cbc reads; without it prints whether bit 16 of the status register is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13dbc")]
#[unsafe(link_section = ".text.ovf.fn_13dbc")]
pub unsafe extern "C" fn verbose_command(args: u64, flag: u64) -> u64 {
    unsafe {
        if flag != 0 {
            let n = names::pop_word(args);
            return names::set_f0_bit16(sx32(n as u32));
        }
        let sr = names::get_f0();
        names::console_printf(S_VERBOSE, if (sr >> 16) & 1 == 0 { S_OFF } else { S_ON })
    }
}

/// 0x13e58: `(state, addr, len)`: prints a header, then for each 128-byte line of the `len` bytes from `addr` (40 bits, a 4,096-byte page at a time) reads
/// the directory word and, when `state` is -1 (or above 7) or the word's bits 9:7 equal it, asks 0x32d30 whether to go on (-1 if it says no) and prints the line. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13e58")]
#[unsafe(link_section = ".text.fn_13e58")]
pub unsafe extern "C" fn dir_std_dump(state: i64, addr: u64, len: u64) -> i64 {
    unsafe {
        let sel = if state > 7 { -1 } else { state };
        names::console_printf(B1 + 20176, sel as u64, addr, len);
        if len == 0 {
            return 0;
        }
        let mut pager = 0u32;
        let mut done = 0u64;
        let mut page = addr & 0xFF_FFFF_FFFF;
        loop {
            let end = page + 4096;
            let mut p = page;
            loop {
                let w = rd64(dir_word(p, false)) & 0xFFFF;
                if sel == -1 || ((w >> 7) & 7) as i64 == sel {
                    if names::page_output(&mut pager as *mut u32 as u64, 23) == 0 {
                        return -1;
                    }
                    names::console_printf(B1 + 20240, (p >> 32) & 0xFF, p & 0xFFFF_FFFF, w >> 12, rd64(KIND_NAMES + 8 * ((w >> 10) & 3)), rd64(STATE_NAMES + 8 * ((w >> 7) & 7)), w);
                }
                p += 128;
                if p >= end {
                    break;
                }
            }
            done += 4096;
            if done >= len {
                return 0;
            }
            page += 4096;
        }
    }
}

/// 0x14078: `(state, addr, len)`: as 0x13e58 for the premium directory, one word for each 4,096-byte page, the state in bits 15:13 and a wider line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_14078")]
#[unsafe(link_section = ".text.fn_14078")]
pub unsafe extern "C" fn dir_premium_dump(state: i64, addr: u64, len: u64) -> i64 {
    unsafe {
        names::console_printf(B1 + 20064, state as u64, addr, len);
        if len == 0 {
            return 0;
        }
        let mut pager = 0u32;
        let mut done = 0u64;
        let mut p = addr & 0xFF_FFFF_FFFF;
        loop {
            let w = rd64(dir_word(p, false));
            if state == -1 || ((w >> 13) & 7) as i64 == state {
                if names::page_output(&mut pager as *mut u32 as u64, 23) == 0 {
                    return -1;
                }
                names::console_printf(
                    B1 + 20128,
                    (p >> 32) & 0xFF,
                    (p >> 12) & 0xF_FFFF,
                    (w >> 24) & 0x1FF,
                    rd64(KIND_NAMES + 8 * ((w >> 22) & 3)),
                    rd64(STATE_NAMES + 8 * ((w >> 13) & 7)),
                    w,
                );
            }
            done += 4096;
            if done >= len {
                return 0;
            }
            p += 4096;
        }
    }
}

/// 0x14244: prints nine fixed lines through 0x57844.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_14244")]
#[unsafe(link_section = ".text.fn_14244")]
pub unsafe extern "C" fn print_help_lines() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-16",
        "sd $16,0($29)",
        "lui $16,0xc000",
        "lui $24,0x1fc6",
        "daddiu $16,$16,0",
        "daddiu $24,$24,-8216",
        "dsll32 $16,$16,0x0",
        "dadd $16,$16,$24",
        "sd $31,8($29)",
        "jal fn_57844",
        "daddiu $4,$16,20288",
        "jal fn_57844",
        "daddiu $4,$16,20320",
        "jal fn_57844",
        "daddiu $4,$16,20336",
        "jal fn_57844",
        "daddiu $4,$16,20352",
        "jal fn_57844",
        "daddiu $4,$16,20368",
        "jal fn_57844",
        "daddiu $4,$16,20392",
        "jal fn_57844",
        "daddiu $4,$16,20416",
        "jal fn_57844",
        "daddiu $4,$16,20432",
        "jal fn_57844",
        "daddiu $4,$16,20448",
        "jal fn_57844",
        "daddiu $4,$16,1020",
        "ld $31,8($29)",
        "ld $16,0($29)",
        "jr $31",
        "daddiu $29,$29,16",
        ".set pop",
    )
}

/// 0x142c8: `(args, mode)`: the directory dump command. Pops a state (mode 3 and up), a length (2 and up) and a start address (1 and up) from `args`; mode 0
/// dumps every state from the start of memory. Walks the node's 512 MB banks the memory register at +0x1a0018 lists, dumping each populated bank's span
/// through 0x13e58, or 0x14078 when the register's bit 28 is set; only the first span is cut to the length. Gives the last call's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_142c8")]
#[unsafe(link_section = ".text.fn_142c8")]
pub unsafe extern "C" fn dir_dump_cmd(args: u64, mode: u64) -> u64 {
    unsafe {
        let local = names::node_number_5ac1c();
        let mut nasid = local as u16 as i16 as i64;
        let sel = if mode >= 3 { sext32(names::pop_word(args)) } else { u64::MAX };
        let len_arg = if mode >= 2 { names::pop_word(args) } else { 0 };
        let mut limit = sext32(len_arg);
        let mut start = 0u64;
        if mode != 0 {
            start = names::pop_word(args);
            nasid = (((start >> 32) & 0xFF) as u16 as i16) as i64;
        } else {
            names::console_printf(B2 + 17560);
            names::print_help_lines();
        }
        let node = (nasid as u64) << 32;
        let reg = rd64(node + 0x9200_0000_0000_0000 + 0x1A0_0000 + 24);
        let first: i64 = if start != 0 { sext32((start & 0xFFFF_FFFF) >> 29) as i64 } else { 0 };
        let end: i64 = if limit == 0 { 8 } else { sext32(((limit & 0xFFFF_FFFF) >> 29) + first as u64 + 1) as i64 };
        let mut ret = names::console_printf(B2 + 17600);
        if first >= end {
            return ret;
        }
        let premium = reg & 0x1000_0000 != 0;
        let mut off = (first as u64) << 29;
        let mut shift = (first * 3) as i32;
        let stop = (end * 3) as i32;
        loop {
            let at = node | off;
            let field = (reg & (7u64 << (shift & 63))) >> (shift & 63);
            if field != 0 {
                if start == 0 {
                    start = at;
                }
                let size = sext32(4u64 << (field & 31));
                let room = sext32(size << 20).wrapping_sub(start.wrapping_sub(at));
                if limit == 0 || sext32(room) < limit {
                    limit = sext32(room);
                }
            } else {
                if start == 0 {
                    start = at;
                }
                let room = at.wrapping_sub(start);
                if limit == 0 || sext32(room) < limit {
                    limit = sext32(room);
                }
            }
            if limit != 0 {
                let r = if premium { names::dir_premium_dump(sel as i64, start, limit) } else { names::dir_std_dump(sel as i64, start, limit) };
                ret = r as u64;
                if r != 0 {
                    return ret;
                }
            }
            shift += 3;
            off += 0x2000_0000;
            limit = 0;
            if shift == stop {
                return ret;
            }
            start = 0;
        }
    }
}

/// 0x14574: `(buf, flag, word, more)`: writes through 0x581b4 a line decoding the bit fields of `word`, in a layout chosen by `flag` and by bits 12 and 15:13 of `word`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_14574")]
#[unsafe(link_section = ".text.fn_14574")]
pub unsafe extern "C" fn format_decoded_line() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dsrl $14,$6,0x7",
        "or $15,$7,$0",
        "dsrl $7,$6,0x8",
        "daddiu $29,$29,-16",
        "or $13,$6,$0",
        "beq $5,$0,L14574_14618",
        "sd $31,0($29)",
        "andi $7,$7,0xf",
        "dsll32 $12,$6,0x13",
        "andi $8,$14,0x1",
        "dsrl $11,$6,0xd",
        "bltz $12,L14574_14754",
        "andi $11,$11,0x7",
        "beq $11,$0,L14574_14694",
        "addiu $12,$0,-1",
        "dsrl $10,$6,0x16",
        "andi $10,$10,0x7ff",
        "dsll $11,$11,0x3",
        "lui $6,0x5",
        "lui $12,0x1fc6",
        "ori $6,$6,0x6f60",
        "daddiu $12,$12,-8216",
        "lui $5,0xc000",
        "andi $9,$14,0x7",
        "lui $13,0xc000",
        "lui $14,0x1fc7",
        "daddiu $13,$13,0",
        "daddiu $14,$14,19656",
        "dsll32 $13,$13,0x0",
        "daddiu $5,$5,0",
        "dadd $13,$13,$14",
        "dsll32 $5,$5,0x0",
        "daddu $11,$13,$11",
        "dadd $5,$5,$12",
        "daddu $6,$6,$11",
        "daddiu $5,$5,19976",
        "jal fn_581b4",
        "ld $6,0($6)",
        "ld $31,0($29)",
        "L14574_14610:",
        "jr $31",
        "daddiu $29,$29,16",
        "L14574_14618:",
        "dsrl $11,$6,0x5",
        "andi $24,$14,0x7",
        "dsrl $7,$6,0x6",
        "andi $8,$11,0x1",
        "beq $24,$0,L14574_14704",
        "andi $7,$7,0x1",
        "dsrl $10,$6,0xa",
        "andi $10,$10,0x3f",
        "lui $12,0x1fc6",
        "lui $6,0x5",
        "ori $6,$6,0x6f60",
        "lui $5,0xc000",
        "daddiu $12,$12,-8216",
        "daddiu $5,$5,0",
        "andi $9,$11,0x7",
        "lui $11,0xc000",
        "lui $13,0x1fc7",
        "daddiu $11,$11,0",
        "daddiu $13,$13,19656",
        "dsll32 $11,$11,0x0",
        "dadd $11,$11,$13",
        "dsll $13,$24,0x3",
        "dsll32 $5,$5,0x0",
        "daddu $11,$11,$13",
        "dadd $5,$5,$12",
        "daddu $6,$6,$11",
        "daddiu $5,$5,19976",
        "jal fn_581b4",
        "ld $6,0($6)",
        "beq $0,$0,L14574_14610",
        "ld $31,0($29)",
        "L14574_14694:",
        "dsrl $10,$6,0x10",
        "andi $10,$10,0x3f",
        "dsrl $12,$12,0x1a",
        "lui $9,0x1fc6",
        "lui $5,0xc000",
        "daddiu $9,$9,-8216",
        "daddiu $5,$5,0",
        "dsll32 $5,$5,0x0",
        "lui $6,0xc000",
        "lui $11,0x1fcc",
        "daddiu $6,$6,0",
        "daddiu $11,$11,19656",
        "dsll32 $6,$6,0x0",
        "dadd $6,$6,$11",
        "lui $11,0x3ff",
        "dadd $5,$5,$9",
        "ori $11,$11,0xffff",
        "daddiu $5,$5,19928",
        "dsll $11,$11,0x16",
        "dsrl $9,$13,0xa",
        "and $11,$15,$11",
        "and $9,$9,$12",
        "dsll $11,$11,0x10",
        "ld $6,28512($6)",
        "jal fn_581b4",
        "or $9,$9,$11",
        "beq $0,$0,L14574_14610",
        "ld $31,0($29)",
        "L14574_14704:",
        "andi $9,$11,0x7ff",
        "lui $11,0x1fcc",
        "daddiu $11,$11,19656",
        "andi $10,$15,0xf800",
        "lui $5,0xc000",
        "lui $6,0xc000",
        "daddiu $5,$5,0",
        "daddiu $6,$6,0",
        "or $9,$9,$10",
        "lui $10,0x1fc6",
        "dsll32 $6,$6,0x0",
        "daddiu $10,$10,-8216",
        "dsll32 $5,$5,0x0",
        "dadd $5,$5,$10",
        "dadd $6,$6,$11",
        "ld $6,28512($6)",
        "jal fn_581b4",
        "daddiu $5,$5,20016",
        "beq $0,$0,L14574_14610",
        "ld $31,0($29)",
        "L14574_14754:",
        "lui $12,0x3ff",
        "ori $12,$12,0xffff",
        "dsll $12,$12,0x16",
        "lui $5,0xc000",
        "and $12,$15,$12",
        "daddiu $5,$5,0",
        "dsrl $10,$6,0x10",
        "lui $6,0xc000",
        "lui $9,0x1fcc",
        "daddiu $6,$6,0",
        "daddiu $9,$9,19656",
        "dsll32 $6,$6,0x0",
        "dadd $6,$6,$9",
        "lui $9,0x1fc6",
        "dsll32 $5,$5,0x0",
        "daddiu $9,$9,-8216",
        "dsll $12,$12,0x10",
        "dadd $5,$5,$9",
        "dsrl $9,$13,0xa",
        "addiu $13,$0,-1",
        "andi $10,$10,0x3f",
        "dsrl $13,$13,0x1a",
        "daddiu $5,$5,19872",
        "and $9,$9,$13",
        "ld $6,28512($6)",
        "jal fn_581b4",
        "or $9,$9,$12",
        "beq $0,$0,L14574_14610",
        "ld $31,0($29)",
        ".set pop",
    )
}

/// 0x147c8: `(flag, addr, word, more)`: prints one directory line (Rust is 152 bytes against SGI's 148, so it runs from overflow): `addr` as 16 hex digits and a colon, then the line 0x14574 decodes from `word` and `more` after it (`flag` picks the premium layout).
#[inline(never)]
#[unsafe(export_name = "rb_fn_147c8")]
#[unsafe(link_section = ".text.ovf.fn_147c8")]
pub unsafe extern "C" fn print_directory_line(flag: u64, addr: u64, word: u64, more: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 80]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let keep = [word, more];
        let _ = core::ptr::read_volatile(&keep[0]);
        names::format_string(b, B2 + 17544, addr);
        let n = names::string_length(b);
        names::format_decoded_line(b + n as u64, flag, core::ptr::read_volatile(&keep[0]), core::ptr::read_volatile(&keep[1]));
        names::console_printf(B1 + 9488, b)
    }
}

/// 0x14a18: `(p, q, n)`: the address in `p` of the first of `n` bytes that differs from `q`'s, or -1 when none does (`n` zero too). Reads a whole aligned word for each byte, `p`'s first (Rust is 124 bytes against SGI's 116).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_14a18")]
#[unsafe(link_section = ".text.fn_14a18")]
pub unsafe extern "C" fn find_mismatch() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "beq $a2, $zero, 2f",
        "or $v0, $a0, $zero",
        "daddu $9, $a0, $a2",
        "addiu $10, $zero, -4",
        "andi $a0, $a1, 0x3",
        "dsll $a0, $a0, 0x3",
        "1:",
        "sll $a0, $a0, 0x0",
        "andi $v1, $v0, 0x3",
        "and $at, $10, $v0",
        "lw $at, 0($at)",
        "dsll $v1, $v1, 0x3",
        "sll $v1, $v1, 0x0",
        "sllv $at, $at, $v1",
        "and $v1, $10, $a1",
        "lw $v1, 0($v1)",
        "sra $at, $at, 0x18",
        "sllv $v1, $v1, $a0",
        "sra $v1, $v1, 0x18",
        "andi $at, $at, 0xff",
        "andi $v1, $v1, 0xff",
        "bne $at, $v1, 3f",
        "daddiu $a1, $a1, 1",
        "daddiu $v0, $v0, 1",
        "andi $a0, $a1, 0x3",
        "bne $v0, $9, 1b",
        "dsll $a0, $a0, 0x3",
        "2:",
        "addiu $v0, $zero, -1",
        "3:",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x14a8c: `(args, mode)`: the memory compare and checksum commands. Pops a first value (not in mode 3), then two more, and with the last two as `(a, b)`: mode 0
/// calls 0x47364, mode 1 0x549dc, mode 2 0x14a18 and prints `Same` or the address that differs, mode 3 prints the sum 0x2a840 gives. Gives the last call's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_14a8c")]
#[unsafe(link_section = ".text.fn_14a8c")]
pub unsafe extern "C" fn mem_cmd(args: u64, mode: u64) -> u64 {
    unsafe {
        let first = if mode != 3 { names::pop_word(args) } else { 0 };
        let b = names::pop_word(args);
        let a = names::pop_word(args);
        match mode {
            0 => names::memset(a, b as i32 as i64 as u64, first),
            1 => names::move_bytes(a, b, first),
            2 => {
                let r = names::find_mismatch(a, b, first);
                if r == -1 { names::console_printf(B2 + 17488) } else { names::console_printf(B2 + 17496, r as u64) }
            }
            3 => {
                let s = names::byte_sum(a, b);
                names::console_printf(B2 + 17528, s)
            }
            _ => a,
        }
    }
}

/// 0x153c4: `(args, remote)`: prints a router's or hub's local register table (16 words from 0x638100 or 0x70100) and its meta table (32 words from 0x638000 or 0x70000),
/// four to a line as the low 24 bits of each. With `remote` zero it reads the node's own hub through the window; otherwise it pops a handle and reads through 0x53954,
/// deciding hub or router from the low nibble of the register at 0x600000. A failed read in the second table reports the code the last good read of the first left, as SGI's does. SGI's code reads two stack words nobody wrote on the local path; they only feed a handle that path never uses.
#[inline(never)]
#[unsafe(export_name = "rb_fn_153c4")]
#[unsafe(link_section = ".text.fn_153c4")]
pub unsafe extern "C" fn register_tables_command(args: u64, remote: u64) -> u64 {
    unsafe {
        match tables_body(args, remote != 0) {
            Ok(r) => r,
            Err(e) => names::console_printf(B2 + 17352, names::vector_error_text(e as u64)),
        }
    }
}

/// 0x15770: `(args, set)`: with `set`, pops a value into the 32-bit field at +16 of the record `args` points to at +8; otherwise prints it as `maxerr`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_15770")]
#[unsafe(link_section = ".text.fn_15770")]
pub unsafe extern "C" fn max_errors_command(args: u64, set: u64) -> u64 {
    unsafe {
        if set != 0 {
            let v = names::pop_word(args);
            wr32(rd64(args + 8) + 16, v as u32);
            v
        } else {
            names::console_printf(B2 + 17336, rd32(rd64(args + 8) + 16) as i32 as i64 as u64)
        }
    }
}

/// 0x187b8: `(node, flag)`: has 0x32560 read a reply byte, folds it to upper case and accepts `A` or `B`, else prints a refusal; on a match it calls 0x5b30, 0x4034, 0xbfc00038 and 0x4884.
#[unsafe(export_name = "rb_fn_187b8")]
#[unsafe(link_section = ".text.fn_187b8")]
#[unsafe(naked)]
pub unsafe extern "C" fn answer_and_dispatch() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -80",
        "sd $5, 32($29)",
        "sd $18, 48($29)",
        "sd $31, 56($29)",
        "sd $16, 40($29)",
        "or $16, $4, $0",
        "beq $5, $0, 9f",
        "sd $17, 64($29)",
        "jal fn_32560",
        "daddiu $5, $29, 0",
        "ld $2, 32($29)",
        "addiu $3, $0, 2",
        "beq $2, $3, 8f",
        "nop",
        "jal fn_5ac1c",
        "nop",
        "or $16, $2, $0",
        "1:",
        "lbu $2, 0($29)",
        "slti $4, $2, 97",
        "addiu $18, $2, -32",
        "bne $4, $0, 2f",
        "slti $5, $2, 123",
        "bne $5, $0, 3f",
        "nop",
        "2:",
        "or $18, $2, $0",
        "3:",
        "jal fn_5ac1c",
        "nop",
        "beq $2, $16, 6f",
        "addiu $6, $0, 65",
        "4:",
        "andi $17, $18, 0xff",
        "beq $17, $6, 7f",
        "addiu $7, $0, 66",
        "beq $17, $7, 7f",
        "ld $4, -32744($28)",
        "jal fn_57844",
        "daddiu $4, $4, 16624",
        "ld $31, 56($29)",
        "5:",
        "ld $18, 48($29)",
        "ld $16, 40($29)",
        "ld $17, 64($29)",
        "jr $31",
        "daddiu $29, $29, 80",
        "6:",
        "jal fn_1878c",
        "nop",
        "slti $5, $2, 2",
        "beq $5, $0, 4b",
        "addiu $6, $0, 65",
        "ld $4, -32744($28)",
        "jal fn_57844",
        "daddiu $4, $4, 16592",
        "beq $0, $0, 5b",
        "ld $31, 56($29)",
        "7:",
        "ld $4, -32744($28)",
        "or $5, $16, $0",
        "or $6, $17, $0",
        "jal fn_57844",
        "daddiu $4, $4, 16656",
        "jal fn_05b30",
        "ld $4, -32736($28)",
        "jal fn_04034",
        "or $18, $2, $0",
        "or $9, $2, $0",
        "lui $10, 0xbfc0",
        "or $8, $0, $0",
        "ori $10, $10, 0x38",
        "or $7, $0, $0",
        "or $6, $18, $0",
        "addiu $5, $17, -65",
        "jalr $10",
        "sll $4, $16, 0x0",
        "jal fn_04884",
        "nop",
        "beq $0, $0, 5b",
        "ld $31, 56($29)",
        "8:",
        "jal fn_32cbc",
        "or $4, $16, $0",
        "beq $0, $0, 1b",
        "or $16, $2, $0",
        "9:",
        "jal fn_5ac1c",
        "nop",
        "ld $6, -30912($28)",
        "ld $4, -32744($28)",
        "ld $6, 0($6)",
        "or $5, $2, $0",
        "daddiu $4, $4, 16560",
        "jal fn_57844",
        "daddiu $6, $6, 65",
        "beq $0, $0, 5b",
        "ld $31, 56($29)",
    )
}

/// 0x1891c: `(a, set)`: with `set` zero prints bit 29 of a global doubleword and two texts; else pops a word with 0x32cbc and sets the bit when it is zero, clears it otherwise.
#[unsafe(export_name = "rb_fn_1891c")]
#[unsafe(link_section = ".text.fn_1891c")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_or_show_flag_a() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -16",
        "sd $16, 0($29)",
        "ld $16, -30904($28)",
        "lui $8, 0x2000",
        "beq $5, $0, 3f",
        "sd $31, 8($29)",
        "jal fn_32cbc",
        "nop",
        "beq $2, $0, 5f",
        "nop",
        "ld $1, 0($16)",
        "lui $2, 0x2000",
        "nor $2, $2, $0",
        "and $1, $1, $2",
        "sd $1, 0($16)",
        "1:",
        "ld $31, 8($29)",
        "2:",
        "ld $16, 0($29)",
        "jr $31",
        "daddiu $29, $29, 16",
        "3:",
        "ld $3, 0($16)",
        "ld $5, -32744($28)",
        "dsll32 $3, $3, 0x2",
        "bgez $3, 4f",
        "daddiu $5, $5, 16512",
        "ld $5, -32744($28)",
        "daddiu $5, $5, 16516",
        "4:",
        "ld $4, -32744($28)",
        "ld $6, 0($16)",
        "daddiu $4, $4, 16520",
        "and $6, $8, $6",
        "jal fn_57844",
        "sltu $6, $0, $6",
        "beq $0, $0, 2b",
        "ld $31, 8($29)",
        "5:",
        "ld $7, 0($16)",
        "lui $8, 0x2000",
        "or $7, $7, $8",
        "beq $0, $0, 1b",
        "sd $7, 0($16)",
    )
}

/// 0x189b8: `(a, set)`: with `set` zero prints whether a global doubleword is zero; else pops a word with 0x32cbc and stores 63 when it is zero, 0 otherwise.
#[unsafe(export_name = "rb_fn_189b8")]
#[unsafe(link_section = ".text.fn_189b8")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_or_show_flag_b() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -16",
        "sd $16, 0($29)",
        "ld $16, -30896($28)",
        "beq $5, $0, 1f",
        "sd $31, 8($29)",
        "jal fn_32cbc",
        "nop",
        "addiu $1, $0, 63",
        ".word 0x0002080a",
        "beq $0, $0, 3f",
        "sd $1, 0($16)",
        "1:",
        "ld $2, 0($16)",
        "ld $5, -32744($28)",
        "beq $2, $0, 2f",
        "daddiu $5, $5, 16516",
        "ld $5, -32744($28)",
        "daddiu $5, $5, 16512",
        "2:",
        "ld $4, -32744($28)",
        "jal fn_57844",
        "daddiu $4, $4, 16488",
        "3:",
        "ld $31, 8($29)",
        "ld $16, 0($29)",
        "jr $31",
        "daddiu $29, $29, 16",
    )
}

/// 0x193a8: `(args, mode)`: mode 1 sets the module number (0x4ec64) when the system controller answers, else prints it (0x46dc0, or the PROM's own config line when
/// the controller is there); returns the last call's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_193a8")]
#[unsafe(link_section = ".text.ovf.fn_193a8")]
pub unsafe extern "C" fn module_command(args: u64, mode: u64) -> u64 {
    unsafe {
        let mut w: u32 = 0;
        let cur = names::get_f5();
        let flag = g!(-30880);
        if mode != 1 {
            if rd32(flag) == 0 {
                let r = names::read_text_byte(cur);
                return names::console_printf(s1(16424), r);
            }
            let n = names::node_number_5ac1c();
            let a1 = if rd32(flag) == 0 { g!(-32720) + 392 } else { g!(-32720) + 376 };
            let mut buf = MaybeUninit::<[u64; 6]>::uninit();
            let b = buf.as_mut_ptr() as u64;
            names::env_lookup(n, a1, b, g!(-32720) + 1320, 0);
            let t = names::parse_decimal(b);
            return names::console_printf(s1(16424), t);
        }
        let val = names::pop_word(args);
        let mut v0 = val;
        if rd32(flag) == 0 {
            let r = names::write_eeprom_byte_after_check(cur, sx32(val as u32));
            v0 = r as u64;
            if r < 0 {
                v0 = names::console_printf(s1(16344));
            }
        }
        let p = rd64(args + 8);
        let empty = rd32(p) == 0;
        let again = rd32(flag);
        if empty {
            if again == 0 {
                return v0;
            }
            return names::console_printf(s1(16368));
        }
        let n = names::node_number_5ac1c();
        let mut slots = MaybeUninit::<[u64; 6]>::uninit();
        let sl = slots.as_mut_ptr() as *mut u64;
        let r = names::chain_boards(n, sl as u64, 6);
        if r < 0 {
            return r as u64;
        }
        let mut name = MaybeUninit::<[u8; 24]>::uninit();
        let nb = name.as_mut_ptr() as u64;
        names::format_string(nb, g!(-32720) + 368, val);
        let mut last = 0u64;
        for i in 0..6 {
            let e = *sl.add(i);
            last = e;
            if e != 0 {
                names::clear_node_flags(sx16(rd16(e + 32)), &mut w as *mut u32 as u64);
                let a1 = if rd32(flag) != 0 { g!(-32720) + 376 } else { g!(-32720) + 392 };
                let e = *sl.add(i);
                names::set_variable(sx16(rd16(e + 32)), a1, nb, 0);
                let e = *sl.add(i);
                last = names::set_node_flags(sx16(rd16(e + 32)), sx32(rd32(&raw mut w as u64)));
            }
        }
        last
    }
}

/// 0x19668: `(arg, set)`: with `set` reads a name from `arg` (0x32560) and writes it with 0x195c8; without, reads it back (0x1957c) and prints it; errors print the controller's text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19668")]
#[unsafe(link_section = ".text.fn_19668")]
pub unsafe extern "C" fn password_command(arg: u64, set: u64) -> u64 {
    unsafe {
        let me = names::get_f5();
        let mut buf = MaybeUninit::<[u8; 40]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        if set != 0 {
            names::pop_bytes_to_buffer(arg, b);
            let r = names::write_name(me, b);
            if r < 0 {
                return crate::console::err_line_piece(s1(16256), r as u64);
            }
            return r as u64;
        }
        let r = names::read_id_string(me, b);
        if r < 0 {
            return crate::console::err_line_piece(s1(16288), r as u64);
        }
        names::console_printf(s1(16320), b)
    }
}

/// 0x1979c: `(arg, set)`: with `set` parses two numbers from `arg` (0x32cbc twice) and writes them as bytes with 0x19724; without, reads them (0x25d0c) and prints both.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1979c")]
#[unsafe(link_section = ".text.fn_1979c")]
pub unsafe extern "C" fn debug_switches_command(arg: u64, set: u64) -> u64 {
    unsafe {
        let me = names::get_f5();
        if set != 0 {
            let a = names::pop_word(arg) as u8;
            let b = names::pop_word(arg) as u8;
            let r = names::write_two_bytes(me, b as u64, a as u64);
            if r < 0 {
                return crate::console::err_line_piece(s1(16168), r as u64);
            }
            return r as u64;
        }
        let mut pair = MaybeUninit::<[u8; 2]>::uninit();
        let p = pair.as_mut_ptr() as *mut u8;
        let r = names::write_device_pair(me, p as u64 + 1, p as u64);
        if r < 0 {
            return crate::console::err_line_piece(s1(16208), r as u64);
        }
        names::console_printf(s1(16248), *p.add(1) as u64, *p as u64)
    }
}

/// 0x19878: `(m)`: a space (0x32d00), then bits 7 to 0 of `m` as two texts ("XX" set, "--" clear).
#[inline(never)]
#[unsafe(export_name = "rb_fn_19878")]
#[unsafe(link_section = ".text.fn_19878")]
pub unsafe extern "C" fn print_bits(m: u64) -> u64 {
    unsafe {
        names::write_console_char(32);
        let mut r = 0;
        for i in (0..8).rev() {
            r = names::console_printf(if m & (1 << i) != 0 { s1(15920) } else { s1(15924) });
        }
        r
    }
}

/// 0x19920: `()`: reads the debug switch pair (0x25d0c) and the hardware switches (0x25c88) and prints the three rows as bits and hex.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19920")]
#[unsafe(link_section = ".text.ovf.fn_19920")]
pub unsafe extern "C" fn show_switches() -> u64 {
    unsafe {
        let me = names::get_f5();
        let mut pair = MaybeUninit::<[u8; 2]>::uninit();
        let p = pair.as_mut_ptr() as *mut u8;
        let mut r = names::write_device_pair(me, p as u64, p as u64 + 1);
        if r >= 0 {
            r = names::read_rsw(me);
        }
        if r < 0 {
            return crate::console::err_line_piece(s1(15928), r as u64);
        }
        let s0 = r as u64;
        let (b0, b1) = (*p as u64, *p.add(1) as u64);
        names::console_printf(s1(15968));
        names::console_printf(s1(16048), b0, b1);
        names::print_bits(b0);
        names::print_bits(b1);
        names::console_printf(s1(16080), s0);
        names::print_bits(s0);
        names::console_printf(s1(16136), b0, s0 ^ b1);
        names::print_bits(b0);
        names::print_bits(s0 ^ b1);
        names::write_console_char(10)
    }
}

/// 0x19a0c: `(arg, n)`: a hex dump of the controller's NVRAM: an optional count (n of 2 or more), a start address, 16 bytes a line with the address first, stopping on the abort check
/// (0x4d61c) or past 0x7ff.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19a0c")]
#[unsafe(link_section = ".text.ovf.fn_19a0c")]
pub unsafe extern "C" fn nvram_dump(arg: u64, n: u64) {
    unsafe {
        let mut count = if n >= 2 { names::pop_word(arg) } else { 1 };
        let mut addr = names::pop_word(arg);
        let me = names::get_f5();
        let mut a32 = addr as u32;
        let nl = g!(-32720) + 1020;
        let abort = arg + 1208;
        let mut col = 0u32;
        let mut b = 0u8;
        loop {
            if count == 0 || names::poll_link(abort) != 0 {
                if col != 0 {
                    names::console_printf(nl);
                }
                return;
            }
            if addr >= 2048 {
                if col != 0 {
                    names::console_printf(nl);
                }
                names::console_printf(s1(15736), addr);
                break;
            }
            let r = names::read_device_bytes(me, sx32(a32), &mut b as *mut u8 as u64, 1);
            if r < 0 {
                if col != 0 {
                    names::console_printf(nl);
                }
                crate::console::err_line_piece(s1(15792), r as u64);
                break;
            }
            if col == 0 {
                names::console_printf(s1(15904), addr);
            }
            names::console_printf(s1(15912), b as u64);
            col += 1;
            if col == 16 {
                names::console_printf(nl);
                col = 0;
            }
            a32 = a32.wrapping_add(1);
            count = count.wrapping_sub(1);
            addr += 1;
        }
        if col != 0 {
            names::console_printf(nl);
        }
    }
}

/// 0x19bc4: `(arg, mode)`: edits the controller's NVRAM: mode 0 or 1 reads hex bytes line by line (0x37f90) and writes each, mode 2 or more fills from a start address with a byte
/// (mode 3 and over also take a count); the first address past 0x7ff or failed write ends it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_19bc4")]
#[unsafe(link_section = ".text.ovf.fn_19bc4")]
pub unsafe extern "C" fn nvram_edit(arg: u64, mode: u64) {
    unsafe {
        let count = if mode >= 3 { names::pop_word(arg) } else { 1 };
        let fill = if mode >= 2 { names::pop_word(arg) } else { 0 };
        let mut addr = names::pop_word(arg);
        let me = names::get_f5();
        let mut a32 = addr as u32;
        let mut b = 0u8;
        if mode < 2 {
            let mut line = MaybeUninit::<[u8; 80]>::uninit();
            let l = line.as_mut_ptr() as *mut u8;
            loop {
                if addr >= 2048 {
                    names::console_printf(s1(15736), addr);
                    return;
                }
                let r = names::read_device_bytes(me, sx32(a32), &mut b as *mut u8 as u64, 1);
                if r < 0 {
                    crate::console::err_line_piece(s1(15792), r as u64);
                    return;
                }
                names::console_printf(s1(15840), addr, b as u64);
                if names::read_console_line(l as u64, 80) == 0 {
                    return;
                }
                let c = *l;
                if c != 0 {
                    if !(c.is_ascii_digit() || (b'A'..=b'F').contains(&c) || (b'a'..=b'f').contains(&c)) {
                        return;
                    }
                    b = names::strtoul(l as u64, 0, 16) as u8;
                    let r = names::eeprom_write(me, sx32(a32), &mut b as *mut u8 as u64, 1);
                    if r < 0 {
                        crate::console::err_line_piece(s1(15856), r as u64);
                        return;
                    }
                }
                a32 = a32.wrapping_add(1);
                addr += 1;
            }
        }
        if count == 0 {
            return;
        }
        let end = count.wrapping_add(addr);
        b = fill as u8;
        loop {
            if addr >= 2048 {
                names::console_printf(s1(15736), addr);
                return;
            }
            let r = names::eeprom_write(me, sx32(a32), &mut b as *mut u8 as u64, 1);
            if r < 0 {
                crate::console::err_line_piece(s1(15856), r as u64);
                return;
            }
            addr += 1;
            a32 = a32.wrapping_add(1);
            if addr == end {
                return;
            }
        }
    }
}

/// 0x1aa54: `(n, set)`: spool command: a CPU selection text from `n` (0x32560, else the default "A"/"B" by the word at gp-30912) and a node number (0x32cbc); dumps the spool for CPU A and B as selected.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1aa54")]
#[unsafe(link_section = ".text.ovf.fn_1aa54")]
pub unsafe extern "C" fn spool_command(n: u64, set: u64) -> u64 {
    unsafe {
        let mut sel = MaybeUninit::<[u8; 32]>::uninit();
        let b = sel.as_mut_ptr() as u64;
        let node;
        if set >= 2 {
            names::pop_bytes_to_buffer(n, b);
            node = names::pop_word(n);
        } else {
            node = names::node_number_5ac1c();
            let a1 = if rd64(g!(-30912)) == 0 { s1(15586) } else { s1(15584) };
            names::copy_cstr(b, a1);
        }
        let pf = g!(-32680);
        let mut v0 = names::find_char(b, 97);
        if v0 == 0 {
            v0 = names::find_char(b, 65);
        }
        if v0 != 0 {
            v0 = names::spool_dump(sx16(node as u16), 0, pf);
        }
        let mut v0b = names::find_char(b, 98);
        if v0b == 0 {
            v0b = names::find_char(b, 66);
        }
        if v0b != 0 {
            return names::spool_dump(sx16(node as u16), 1, pf);
        }
        v0b
    }
}

/// 0x1ab30: `(n, set)`: as 0x1aa54 but sends a non-maskable interrupt: prints a line and sets the node's CPU A or B request word (+112, +120 of the table at gp-30856) to -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ab30")]
#[unsafe(link_section = ".text.ovf.fn_1ab30")]
pub unsafe extern "C" fn nmi_command(n: u64, set: u64) -> u64 {
    unsafe {
        let mut sel = MaybeUninit::<[u8; 32]>::uninit();
        let b = sel.as_mut_ptr() as u64;
        if set >= 2 {
            names::pop_bytes_to_buffer(n, b);
        } else {
            names::copy_cstr(b, s1(11584));
        }
        let node = names::pop_word(n);
        let mut v0 = names::find_char(b, 97);
        if v0 == 0 {
            v0 = names::find_char(b, 65);
        }
        if v0 != 0 {
            v0 = names::console_printf(s1(15520), node);
            wr64(g!(-30856).wrapping_add(node << 32) + 112, u64::MAX);
        }
        v0 = names::find_char(b, 98);
        if v0 == 0 {
            v0 = names::find_char(b, 66);
        }
        if v0 != 0 {
            v0 = names::console_printf(s1(15552), node);
            wr64(g!(-30856).wrapping_add(node << 32) + 120, u64::MAX);
        }
        v0
    }
}

/// 0x1ac18: `(arg)`: soft reset: parses a node number (0x32cbc), prints it and sets that node's request words (+104 of gp-30848's table to 0, +128 of gp-30856's to 1).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ac18")]
#[unsafe(link_section = ".text.ovf.fn_1ac18")]
pub unsafe extern "C" fn reset_command(arg: u64) -> u64 {
    unsafe {
        let node = names::pop_word(arg);
        let r = names::console_printf(s1(15472), node);
        wr64(g!(-30848).wrapping_add(node << 32) + 104, 0);
        wr64(g!(-30856).wrapping_add(node << 32) + 128, 1);
        r
    }
}

/// 0x1b444: `(w, brief)`: prints the fields of a CPU configuration word through printf, the upper ones only when `brief` is zero.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1b444")]
#[unsafe(link_section = ".text.fn_1b444")]
pub unsafe extern "C" fn print_config_fields() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -32",
        "sd $16, 0($29)",
        "or $16, $4, $0",
        "ld $4, -32744($28)",
        "sd $19, 16($29)",
        "or $19, $5, $0",
        "andi $5, $16, 0x7",
        "sd $31, 8($29)",
        "jal fn_57844",
        "daddiu $4, $4, 25136",
        "dsrl $5, $16, 0x3",
        "ld $4, -32744($28)",
        "andi $5, $5, 0x3",
        "jal fn_57844",
        "daddiu $4, $4, 25160",
        "dsrl $5, $16, 0x5",
        "ld $4, -32744($28)",
        "andi $5, $5, 0x1",
        "jal fn_57844",
        "daddiu $4, $4, 25184",
        "dsrl $5, $16, 0x6",
        "ld $4, -32744($28)",
        "andi $5, $5, 0x1",
        "jal fn_57844",
        "daddiu $4, $4, 25216",
        "dsrl $5, $16, 0x7",
        "ld $4, -32744($28)",
        "andi $5, $5, 0x3",
        "jal fn_57844",
        "daddiu $4, $4, 25248",
        "dsrl $5, $16, 0x9",
        "ld $7, -32704($28)",
        "andi $5, $5, 0xf",
        "dsll $8, $5, 0x3",
        "ld $4, -32744($28)",
        "lui $6, 0x6",
        "daddu $7, $7, $8",
        "daddu $6, $6, $7",
        "daddiu $4, $4, 25280",
        "jal fn_57844",
        "ld $6, -12232($6)",
        "addiu $6, $0, 16",
        "addiu $8, $0, 32",
        "dsll32 $7, $16, 0x12",
        "dsrl $5, $16, 0xd",
        "ld $4, -32744($28)",
        "slti $7, $7, 0",
        "andi $5, $5, 0x1",
        "movn $6, $8, $7",
        "jal fn_57844",
        "daddiu $4, $4, 25312",
        "dsrl $5, $16, 0xe",
        "ld $4, -32744($28)",
        "andi $5, $5, 0x1",
        "jal fn_57844",
        "daddiu $4, $4, 25344",
        "dsrl $5, $16, 0xf",
        "ld $4, -32744($28)",
        "andi $5, $5, 0x1",
        "jal fn_57844",
        "daddiu $4, $4, 25368",
        "ld $4, -32744($28)",
        "dsrl $7, $16, 0x10",
        "addiu $6, $0, 1",
        "andi $7, $7, 0x7",
        "daddiu $4, $4, 25392",
        "or $5, $7, $0",
        "addiu $7, $7, -1",
        "jal fn_57844",
        "sllv $6, $6, $7",
        "dsrl $5, $16, 0x13",
        "ld $7, -32704($28)",
        "andi $5, $5, 0x7",
        "dsll $8, $5, 0x3",
        "ld $4, -32744($28)",
        "lui $6, 0x6",
        "daddu $7, $7, $8",
        "daddu $6, $6, $7",
        "daddiu $4, $4, 25424",
        "jal fn_57844",
        "ld $6, -12104($6)",
        "dsrl $5, $16, 0x17",
        "ld $4, -32744($28)",
        "andi $5, $5, 0x1",
        "jal fn_57844",
        "daddiu $4, $4, 25456",
        "beq $19, $0, .Lbc_1b5b8",
        "dsrl $5, $16, 0x12",
        "ld $31, 8($29)",
        ".Lbc_1b5a8:",
        "ld $16, 0($29)",
        "ld $19, 16($29)",
        "jr $31",
        "daddiu $29, $29, 32",
        ".Lbc_1b5b8:",
        "dsrl $6, $16, 0x19",
        "ld $4, -32744($28)",
        "andi $6, $6, 0xf",
        "andi $5, $5, 0x10",
        "or $5, $5, $6",
        "jal fn_57844",
        "daddiu $4, $4, 25480",
        "dsrl $5, $16, 0x1e",
        "ld $4, -32744($28)",
        "andi $5, $5, 0x1",
        "jal fn_57844",
        "daddiu $4, $4, 25512",
        "ld $4, -32744($28)",
        "dsrl $5, $16, 0x1f",
        "jal fn_57844",
        "daddiu $4, $4, 25544",
        "beq $0, $0, .Lbc_1b5a8",
        "ld $31, 8($29)",
        ".set pop",
    )
}

/// 0x1b600: `(p)`: prints the CPU and Hub speeds (the doublewords at +16 and +24 divided by one million), the config register line and has 0x1b444 decode the word at +4.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b600")]
#[unsafe(link_section = ".text.ovf.fn_1b600")]
pub unsafe extern "C" fn print_config(p: u64) -> u64 {
    unsafe {
        let a = rd64(p + 16) / 1_000_000;
        names::console_printf(s1(15192), a);
        let b = rd64(p + 24) / 1_000_000;
        names::console_printf(s1(15216), b);
        names::console_printf(s1(15240), 16, sx32(rd32(p + 4)));
        names::print_config_fields(rd32(p + 4) as u64, 0)
    }
}

/// 0x1b680: `(arg, flags)`: config command: with bit 0 of `flags` takes a node number from `arg` (0x32cbc), else the local one; prints the config flashed in the PROM, and for another node
/// the values loaded from that node's CPU (reading CP0 config through 0x459ec and 0x1c838).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b680")]
#[unsafe(link_section = ".text.ovf.fn_1b680")]
pub unsafe extern "C" fn config_command(arg: u64, flags: u64) -> u64 {
    unsafe {
        let node = if flags & 1 != 0 { names::pop_word(arg) } else { names::node_number_5ac1c() };
        let mut buf = MaybeUninit::<[u64; 10]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        names::move_bytes(b, g!(-30840).wrapping_add(node << 32), 80);
        names::console_printf(s1(15272));
        names::print_config(b);
        let here = names::node_number_5ac1c();
        if here == node {
            let a1 = rd64(g!(-30912));
            let ch = if a1 == 0 { 65 } else { 66 };
            names::console_printf(s1(15320), node, ch);
            let v = names::read_cp0_register(16);
            names::console_printf(s1(15240), 16, v);
            names::print_config_fields(v, 1);
        }
        let n16 = sx16(node as u16);
        let r = names::board_is_ip31(n16, 0, 0);
        if r < 0 {
            return r as u64;
        }
        if names::node_record_nibble(n16, b) < 0 {
            return names::console_printf(s1(15424));
        }
        names::console_printf(s1(15376));
        names::print_config(b)
    }
}

/// 0x26e34: parses a hardware path of the form "/hw/module/N/slot/io<M>" or ".../slot/MotherBoard"
/// into `N << 16 | slot` (25 for the motherboard); 0 for an empty or "default" path, -1 for anything
/// else.
#[inline(never)]
#[unsafe(export_name = "rb_fn_26e34")]
#[unsafe(link_section = ".text.fn_26e34")]
pub unsafe extern "C" fn parse_slot_path(path: *const u8) -> i64 {
    unsafe {
        if path.is_null() {
            return -1;
        }
        if *path == 0 {
            return 0;
        }
        if names::str_compare_unbounded((path as u64), pool_c!(17440)) == 0 {
            return 0;
        }
        let mut buf = MaybeUninit::<[u8; 48]>::uninit();
        let b = buf.as_mut_ptr() as *mut u8;
        *b = 0;
        let prefix = pool_c!(17384);
        if names::strncmp_words((path as u64), prefix, names::string_length(prefix)) != 0 {
            return -1;
        }
        let p = opaque(path.offset(names::string_length(prefix) as isize));
        let slash = names::find_char((p as u64), b'/' as u64);
        if slash == 0 || slash == p as u64 {
            return -1;
        }
        let n = (slash - p as u64) as i32 as i64;
        names::copy_string_by_words(b as u64, p as u64, n as u64);
        *b.offset(n as isize) = 0;
        let module = names::parse_decimal_after_prefix(b);
        if module < 0 {
            return -1;
        }
        *b = 0;
        let p = opaque(p.offset(n as isize));
        let slot_io = pool_c!(17400);
        if names::strncmp_words((p as u64), slot_io, names::string_length(slot_io)) != 0 {
            let slot_mb = pool_c!(17416);
            let mb = names::strncmp_words((p as u64), slot_mb, names::string_length(slot_mb));
            return if mb == 0 { (module << 16).wrapping_add(25) as i64 } else { -1 };
        }
        let p = opaque(p.offset(names::string_length(slot_io) as isize));
        if *p == 0 {
            return -1;
        }
        let mut digits: i64 = 0;
        while *p.offset(digits as isize) >= b'0' && *p.offset(digits as isize) < b':' {
            digits += 1;
        }
        if digits == 0 {
            return -1;
        }
        names::copy_string_by_words(b as u64, p as u64, digits as u64);
        *b.offset(digits as isize) = 0;
        let slot = names::parse_decimal((b as u64)) as u16;
        if slot >= 13 {
            return -1;
        }
        (slot as i32).wrapping_add(module << 16) as i64
    }
}

/// 0x2adfc: `(dev, mode)`: runs 0x2f204 with 0 and, when it returns 0, handles mode 0, 1 or 2 by printing a message, calling 0x32560, or calling 0x32cbc and.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2adfc")]
#[unsafe(link_section = ".text.fn_2adfc")]
pub unsafe extern "C" fn show_pair_status() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -64",
        "sd $17, 48($29)",
        "or $17, $4, $0",
        "sd $16, 40($29)",
        "or $16, $5, $0",
        "sd $31, 32($29)",
        "jal fn_2f204",
        "or $5, $0, $0",
        "bne $2, $0, 2f",
        "addiu $1, $0, 1",
        "beq $16, $0, 3f",
        "ld $5, -32544($28)",
        "beq $1, $16, 4f",
        "addiu $2, $0, 2",
        "beq $16, $2, 5f",
        "or $16, $1, $0",
        "1:",
        "jal fn_03f80",
        "nop",
        "jal fn_03f80",
        "or $17, $2, $0",
        "or $5, $16, $0",
        "daddiu $4, $29, 0",
        "dsrl32 $7, $2, 0x10",
        "dsrl32 $6, $17, 0x11",
        "andi $7, $7, 0x1",
        "andi $6, $6, 0x1",
        "dsll $7, $7, 0x1",
        "or $6, $6, $7",
        "jal fn_47c9c",
        "sll $6, $6, 0x0",
        "2:",
        "ld $31, 32($29)",
        "ld $16, 40($29)",
        "ld $17, 48($29)",
        "jr $31",
        "daddiu $29, $29, 64",
        "3:",
        "daddiu $4, $29, 0",
        "jal fn_4cf50",
        "daddiu $5, $5, 2088",
        "beq $0, $0, 1b",
        "addiu $16, $0, 1",
        "4:",
        "or $4, $17, $0",
        "jal fn_32560",
        "daddiu $5, $29, 0",
        "beq $0, $0, 1b",
        "addiu $16, $0, 1",
        "5:",
        "jal fn_32cbc",
        "or $4, $17, $0",
        "daddiu $5, $29, 0",
        "or $4, $17, $0",
        "jal fn_32560",
        "sll $16, $2, 0x0",
        "beq $0, $0, 1b",
        "nop",
    )
}

/// 0x2aed0: `(dev, flag)`: takes a value from 0x32cbc when `flag` is set (1 otherwise), reads the doubleword 0x3f80 returns, twice and passes bits 48 and 49.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2aed0")]
#[unsafe(link_section = ".text.fn_2aed0")]
pub unsafe extern "C" fn log_status_bits() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -32",
        "sd $16, 0($29)",
        "addiu $16, $0, 1",
        "beq $5, $0, 1f",
        "sd $31, 8($29)",
        "jal fn_32cbc",
        "nop",
        "sll $16, $2, 0x0",
        "1:",
        "jal fn_03f80",
        "sd $30, 16($29)",
        "jal fn_03f80",
        "or $30, $2, $0",
        "or $4, $0, $0",
        "or $5, $16, $0",
        "dsrl32 $7, $2, 0x10",
        "dsrl32 $6, $30, 0x11",
        "andi $7, $7, 0x1",
        "andi $6, $6, 0x1",
        "dsll $7, $7, 0x1",
        "or $6, $6, $7",
        "jal fn_47c9c",
        "sll $6, $6, 0x0",
        "ld $31, 8($29)",
        "ld $16, 0($29)",
        "ld $30, 16($29)",
        "jr $31",
        "daddiu $29, $29, 32",
    )
}

/// 0x2b9ac: `(dev)`: takes a value from 0x32cbc, passes it to 0x30498, looks up the entry its type byte selects in the global table, tests bit 28 of.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2b9ac")]
#[unsafe(link_section = ".text.fn_2b9ac")]
pub unsafe extern "C" fn check_entry_access() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -32",
        "sd $30, 8($29)",
        "sd $31, 0($29)",
        "jal fn_32cbc",
        "or $30, $4, $0",
        "or $5, $2, $0",
        "sd $2, 16($29)",
        "jal fn_30498",
        "or $4, $30, $0",
        "ld $5, 16($29)",
        "dsrl32 $4, $5, 0x0",
        "ld $6, -30808($28)",
        "andi $4, $4, 0xff",
        "dsll32 $4, $4, 0x0",
        "daddu $4, $4, $6",
        "ld $4, 24($4)",
        "lui $7, 0x1000",
        "addiu $6, $0, 1",
        "and $4, $4, $7",
        "ld $30, 8($29)",
        "jal fn_55a98",
        "sltu $4, $0, $4",
        "bltz $2, 2f",
        "ld $5, -32552($28)",
        "daddiu $5, $5, 11856",
        "1:",
        "ld $4, -32552($28)",
        "jal fn_57844",
        "daddiu $4, $4, 11824",
        "ld $31, 0($29)",
        "jr $31",
        "daddiu $29, $29, 32",
        "2:",
        "ld $5, -32552($28)",
        "beq $0, $0, 1b",
        "daddiu $5, $5, 11848",
    )
}

/// 0x2bee0: `(dev)`: pops two values with 0x32cbc, calls 0x3f74 and 0x3f80, prints a diagnostic, and depending on bits of the two values calls.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2bee0")]
#[unsafe(link_section = ".text.fn_2bee0")]
pub unsafe extern "C" fn read_and_check_pair() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -176",
        "sd $31, 144($29)",
        "sd $17, 128($29)",
        "or $17, $4, $0",
        "jal fn_32cbc",
        "sd $16, 152($29)",
        "or $16, $2, $0",
        "or $4, $17, $0",
        "jal fn_32cbc",
        "sd $18, 160($29)",
        "dsrl32 $1, $2, 0x0",
        "or $18, $2, $0",
        "ld $2, -30808($28)",
        "andi $1, $1, 0xff",
        "dsll32 $1, $1, 0x0",
        "daddu $1, $1, $2",
        "ld $1, 24($1)",
        "lui $2, 0x1000",
        "and $1, $1, $2",
        "sltu $1, $0, $1",
        "jal fn_03f80",
        "sd $1, 120($29)",
        "lui $4, 0x1",
        "sd $2, 136($29)",
        "jal fn_03f74",
        "or $4, $2, $4",
        "or $6, $16, $18",
        "andi $6, $6, 0xfff",
        "beq $6, $0, 3f",
        "ld $4, -32552($28)",
        "jal fn_57844",
        "daddiu $4, $4, 11712",
        "1:",
        "ld $16, 152($29)",
        "2:",
        "ld $17, 128($29)",
        "ld $18, 160($29)",
        "jal fn_03f74",
        "ld $4, 136($29)",
        "ld $4, -32552($28)",
        "jal fn_57844",
        "daddiu $4, $4, 11760",
        "ld $31, 144($29)",
        "jr $31",
        "daddiu $29, $29, 176",
        "3:",
        "beq $16, $0, 1b",
        "or $5, $18, $0",
        "ld $9, 8($17)",
        "ld $4, 120($29)",
        "daddiu $8, $29, 0",
        "addiu $7, $0, 1",
        "daddu $6, $16, $18",
        "jal fn_2be74",
        "lw $9, 16($9)",
        "beq $0, $0, 2b",
        "ld $16, 152($29)",
        "daddiu $29, $29, -64",
        "sd $16, 24($29)",
        "sd $31, 16($29)",
        "jal fn_32cbc",
        "or $16, $4, $0",
        "sd $2, 32($29)",
        "or $4, $16, $0",
        "jal fn_32cbc",
        "sd $17, 40($29)",
        "or $17, $2, $0",
        "or $4, $16, $0",
        "or $5, $2, $0",
        "jal fn_30498",
        "sd $18, 48($29)",
        "dsrl32 $5, $17, 0x0",
        "ld $6, -30808($28)",
        "andi $5, $5, 0xff",
        "dsll32 $5, $5, 0x0",
        "daddu $5, $5, $6",
        "ld $4, 24($5)",
        "ld $16, 24($29)",
        "ld $2, 32($29)",
        "dsll32 $1, $4, 0x2",
        "sd $5, 8($29)",
        "lui $6, 0x2000",
        "sd $4, 0($29)",
        "bgez $1, 6f",
        "and $18, $6, $4",
        "4:",
        "or $4, $17, $0",
        "or $5, $0, $0",
        "jal fn_47364",
        "or $6, $2, $0",
        "ld $17, 40($29)",
        "beq $18, $0, 7f",
        "ld $31, 16($29)",
        "5:",
        "ld $18, 48($29)",
        "jr $31",
        "daddiu $29, $29, 64",
        "6:",
        "sd $4, 0($29)",
        "sd $5, 8($29)",
        "or $7, $6, $4",
        "beq $0, $0, 4b",
        "sd $7, 24($5)",
        "7:",
        "ld $9, 8($29)",
        "ld $8, 0($29)",
        "beq $0, $0, 5b",
        "sd $8, 24($9)",
        "daddiu $29, $29, -32",
        "sd $31, 0($29)",
        "sd $23, 8($29)",
        "or $23, $4, $0",
        "jal fn_32cbc",
        "sd $16, 16($29)",
        "or $16, $2, $0",
        "jal fn_32cbc",
        "or $4, $23, $0",
        "dsrl32 $4, $2, 0x0",
        "ld $5, -30808($28)",
        "andi $4, $4, 0xff",
        "dsll32 $4, $4, 0x0",
        "daddu $4, $4, $5",
        "or $5, $16, $2",
        "ld $4, 24($4)",
        "lui $6, 0x1000",
        "andi $5, $5, 0xfff",
        "and $4, $4, $6",
        "beq $5, $0, 8f",
        "sltu $4, $0, $4",
        "ld $4, -32552($28)",
        "jal fn_57844",
        "daddiu $4, $4, 11712",
        "beq $0, $0, 9f",
        "ld $31, 0($29)",
        "8:",
        "beq $16, $0, 9f",
        "ld $31, 0($29)",
        "or $5, $2, $0",
        "jal fn_4d28c",
        "daddu $6, $16, $2",
        "ld $31, 0($29)",
        "9:",
        "ld $16, 16($29)",
        "ld $23, 8($29)",
        "jr $31",
        "daddiu $29, $29, 32",
    )
}

/// 0x2c104: `(dev, flags, a2, a3)`: builds a text in a 768-byte stack buffer: when bit 17 of `flags` is set it lists devices with 0x4cf50 and 0x54e20, then walks.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2c104")]
#[unsafe(link_section = ".text.fn_2c104")]
pub unsafe extern "C" fn scan_and_report() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -768",
        "sd $6, 696($29)",
        "sd $7, 704($29)",
        "sb $0, 0($29)",
        "sd $16, 712($29)",
        "dsll32 $1, $5, 0xf",
        "or $16, $4, $0",
        "sd $20, 720($29)",
        "or $20, $5, $0",
        "bgez $1, 1f",
        "sd $31, 760($29)",
        "ld $5, -32512($28)",
        "daddiu $4, $29, 0",
        "jal fn_4cf50",
        "daddiu $5, $5, 16800",
        "1:",
        "sd $19, 728($29)",
        "sd $18, 736($29)",
        "addiu $6, $0, 1",
        "andi $2, $20, 0xffff",
        "sd $21, 744($29)",
        "addiu $7, $0, 2",
        "beq $2, $6, 9f",
        "sd $17, 752($29)",
        "beq $2, $7, 8f",
        "nop",
        "jal fn_54e20",
        "daddiu $4, $29, 0",
        "ld $5, -32512($28)",
        "daddu $4, $2, $29",
        "jal fn_4cf50",
        "daddiu $5, $5, 16640",
        "ld $5, 696($29)",
        "2:",
        "daddiu $4, $29, 32",
        "jal fn_0adcc",
        "ld $6, 704($29)",
        "jal fn_54e20",
        "daddiu $4, $29, 32",
        "or $17, $2, $0",
        "addiu $4, $0, 12",
        "lui $5, 0x1e",
        "jal fn_546b0",
        "ori $5, $5, 0x8480",
        "addiu $6, $0, 2",
        "or $5, $16, $0",
        // Default layout: SGI's address holds a jump to the body, so call there; a free link moves the function.
        #[cfg(free_link)]
        "jal fn_1bc5c",
        #[cfg(not(free_link))]
        ".word 0x0ff06f17", // jal 0x1bc5c
        "daddiu $4, $29, 544",
        "ld $21, -32512($28)",
        "bltz $2, 10f",
        "or $20, $2, $0",
        "sll $19, $17, 0x0",
        "daddiu $16, $29, 32",
        "daddu $19, $19, $16",
        "daddiu $19, $19, 1",
        "sltu $6, $16, $19",
        "beq $6, $0, 5f",
        "daddiu $17, $29, 0",
        "daddiu $24, $21, 16848",
        "sd $24, 688($29)",
        "daddiu $21, $21, 16880",
        "daddiu $4, $29, 544",
        "3:",
        "or $5, $17, $0",
        "lbu $18, 127($16)",
        "sb $0, 127($16)",
        "jal fn_13434",
        "or $6, $16, $0",
        "bltz $2, 7f",
        "or $20, $2, $0",
        "sb $18, 127($16)",
        "or $17, $21, $0",
        "4:",
        "daddiu $16, $16, 127",
        "sltu $25, $16, $19",
        "bne $25, $0, 3b",
        "daddiu $4, $29, 544",
        "5:",
        "ld $19, 728($29)",
        "6:",
        "ld $18, 736($29)",
        "ld $21, 744($29)",
        "ld $17, 752($29)",
        "ld $16, 712($29)",
        "jal fn_556d8",
        "addiu $4, $0, 12",
        "ld $31, 760($29)",
        "or $2, $20, $0",
        "ld $20, 720($29)",
        "jr $31",
        "daddiu $29, $29, 768",
        "7:",
        "jal fn_164c4",
        "or $4, $2, $0",
        "or $5, $2, $0",
        "jal fn_57844",
        "ld $4, 688($29)",
        "beq $0, $0, 4b",
        "or $16, $19, $0",
        "8:",
        "jal fn_54e20",
        "daddiu $4, $29, 0",
        "ld $5, -32512($28)",
        "daddu $4, $2, $29",
        "jal fn_4cf50",
        "daddiu $5, $5, 16624",
        "beq $0, $0, 2b",
        "ld $5, 696($29)",
        "9:",
        "jal fn_54e20",
        "daddiu $4, $29, 0",
        "ld $5, -32512($28)",
        "daddu $4, $2, $29",
        "jal fn_4cf50",
        "daddiu $5, $5, 16632",
        "beq $0, $0, 2b",
        "ld $5, 696($29)",
        "10:",
        "jal fn_164c4",
        "or $4, $2, $0",
        "ld $4, -32512($28)",
        "or $5, $2, $0",
        "jal fn_57844",
        "daddiu $4, $4, 16816",
        "beq $0, $0, 6b",
        "ld $19, 728($29)",
    )
}

/// 0x2f204: `(dev, code)`: compares `code` with the word the pointer at +8 of `dev` holds, prints a message for an unexpected one, and otherwise reads two.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2f204")]
#[unsafe(link_section = ".text.fn_2f204")]
pub unsafe extern "C" fn read_pair_entry() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "1:",
        "ld $1, 8($4)",
        "lw $1, 0($1)",
        "or $2, $0, $0",
        "addiu $3, $0, 1",
        "bne $1, $5, 3f",
        "daddiu $29, $29, -16",
        "addiu $2, $0, 2",
        "beq $5, $2, 4f",
        "sd $31, 0($29)",
        "beq $5, $3, 5f",
        "ld $5, -32424($28)",
        "daddiu $5, $5, 7768",
        "2:",
        "ld $4, -32424($28)",
        "jal fn_57844",
        "daddiu $4, $4, 7704",
        "ld $31, 0($29)",
        "addiu $2, $0, 1",
        "3:",
        "jr $31",
        "daddiu $29, $29, 16",
        "4:",
        "ld $5, -32424($28)",
        "beq $0, $0, 2b",
        "daddiu $5, $5, 7760",
        "5:",
        "ld $5, -32424($28)",
        "beq $0, $0, 2b",
        "daddiu $5, $5, 7764",
        "daddiu $29, $29, -64",
        "sd $16, 32($29)",
        "or $16, $4, $0",
        "beq $5, $0, 9f",
        "sd $31, 48($29)",
        "jal fn_32560",
        "daddiu $5, $29, 0",
        "or $4, $16, $0",
        "6:",
        "jal 1b",
        "addiu $5, $0, 2",
        "beq $2, $0, 10f",
        "ld $16, 32($29)",
        "7:",
        "ld $31, 48($29)",
        "8:",
        "jr $31",
        "daddiu $29, $29, 64",
        "9:",
        "ld $5, -32424($28)",
        "daddiu $4, $29, 0",
        "jal fn_4cf50",
        "daddiu $5, $5, 11000",
        "beq $0, $0, 6b",
        "or $4, $16, $0",
        "10:",
        "addiu $5, $0, 115",
        "jal fn_5566c",
        "daddiu $4, $29, 0",
        "beq $2, $0, 12f",
        "addiu $5, $0, 105",
        "jal fn_0356c",
        "nop",
        "addiu $4, $0, 1",
        "11:",
        "bne $4, $0, 7b",
        "ld $4, -32424($28)",
        "jal fn_57844",
        "daddiu $4, $4, 11008",
        "beq $0, $0, 8b",
        "ld $31, 48($29)",
        "12:",
        "jal fn_5566c",
        "daddiu $4, $29, 0",
        "bne $2, $0, 14f",
        "or $7, $0, $0",
        "13:",
        "addiu $5, $0, 100",
        "daddiu $4, $29, 0",
        "jal fn_5566c",
        "sd $7, 40($29)",
        "beq $2, $0, 11b",
        "ld $4, 40($29)",
        "jal fn_034ec",
        "nop",
        "beq $0, $0, 11b",
        "addiu $4, $0, 1",
        "14:",
        "jal fn_03470",
        "nop",
        "beq $0, $0, 13b",
        "addiu $7, $0, 1",
        "daddiu $29, $29, -16",
        "sd $31, 0($29)",
        "jal fn_051a0",
        "nop",
        "ld $31, 0($29)",
        "jr $31",
        "daddiu $29, $29, 16",
    )
}

/// 0x3043c: `(p, size)`: returns the value read from `p` for `size` 1 (byte), 2 (halfword), 4 (word) and 8 (doubleword), zero-extended; any other size.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_3043c")]
#[unsafe(link_section = ".text.fn_3043c")]
pub unsafe extern "C" fn load_sized() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $1, $0, 1",
        "addiu $6, $0, 8",
        "beq $5, $1, 3f",
        "daddiu $29, $29, -16",
        "addiu $2, $0, 2",
        "beq $5, $2, 4f",
        "addiu $3, $0, 4",
        "beq $5, $3, 5f",
        "ld $2, 0($29)",
        "beq $5, $6, 2f",
        "nop",
        "1:",
        "jr $31",
        "daddiu $29, $29, 16",
        "2:",
        "beq $0, $0, 1b",
        "ld $2, 0($4)",
        "3:",
        "beq $0, $0, 1b",
        "lbu $2, 0($4)",
        "4:",
        "beq $0, $0, 1b",
        "lhu $2, 0($4)",
        "5:",
        "lw $2, 0($4)",
        "dsll32 $2, $2, 0x0",
        "beq $0, $0, 1b",
        "dsrl32 $2, $2, 0x0",
    )
}

/// 0x30498: `(dev, v)`: when the top byte of `v` is 0xa8 and the word the pointer at +8 of `dev` holds is zero, reads 0x3f80's doubleword, pops with.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_30498")]
#[unsafe(link_section = ".text.fn_30498")]
pub unsafe extern "C" fn check_type_a8() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "1:",
        "addiu $2, $0, 168",
        "dsrl32 $1, $5, 0x18",
        "bne $1, $2, 2f",
        "daddiu $29, $29, -16",
        "ld $3, 8($4)",
        "lw $3, 0($3)",
        "beq $3, $0, 3f",
        "sd $31, 0($29)",
        "2:",
        "jr $31",
        "daddiu $29, $29, 16",
        "3:",
        "jal fn_03f80",
        "nop",
        "dsll32 $4, $2, 0xd",
        "bltz $4, 2b",
        "ld $31, 0($29)",
        "ld $4, -32424($28)",
        "jal fn_57844",
        "daddiu $4, $4, 7776",
        "beq $0, $0, 2b",
        "ld $31, 0($29)",
        "daddiu $29, $29, -112",
        "sd $22, 64($29)",
        "sd $21, 88($29)",
        "sd $20, 80($29)",
        "andi $1, $5, 0xff",
        "sd $17, 56($29)",
        "sltiu $1, $1, 2",
        "or $17, $4, $0",
        "sd $18, 48($29)",
        "or $18, $5, $0",
        "beq $1, $0, 13f",
        "sd $31, 96($29)",
        "addiu $20, $0, 1",
        "4:",
        "or $4, $17, $0",
        "jal fn_32cbc",
        "sd $19, 72($29)",
        "or $5, $2, $0",
        "or $19, $2, $0",
        "or $4, $17, $0",
        "jal 1b",
        "sd $16, 104($29)",
        "addiu $2, $0, 16",
        "dsrl $16, $18, 0x8",
        "ld $22, -32440($28)",
        "addiu $7, $0, 8",
        "daddiu $21, $17, 1208",
        "ld $24, -32424($28)",
        "beq $16, $0, 5f",
        "daddu $3, $16, $16",
        "ddivu $0, $2, $16",
        "teq $16, $0, 0x7",
        "mflo $7",
        "nop",
        "nop",
        "5:",
        "sd $3, 32($29)",
        "sll $2, $7, 0x0",
        "sd $2, 24($29)",
        "daddiu $1, $24, 10760",
        "sd $1, 8($29)",
        "daddiu $31, $24, 10776",
        "sd $31, 40($29)",
        "daddiu $22, $22, 1020",
        "daddiu $25, $24, 10784",
        "sd $25, 0($29)",
        "or $18, $0, $0",
        "daddiu $24, $24, 10792",
        "sd $24, 16($29)",
        "daddiu $20, $20, -1",
        "addiu $17, $0, -1",
        "6:",
        "beq $17, $20, 11f",
        "nop",
        "jal fn_4d61c",
        "or $4, $21, $0",
        "bne $2, $0, 11f",
        "nop",
        "beq $18, $0, 19f",
        "ld $4, 8($29)",
        "7:",
        "beq $16, $0, 15f",
        "or $4, $19, $0",
        "jal fn_3043c",
        "or $5, $16, $0",
        "ld $4, 40($29)",
        "or $6, $2, $0",
        "jal fn_57844",
        "ld $5, 32($29)",
        "8:",
        "ld $4, 24($29)",
        "addiu $18, $18, 1",
        "beq $4, $18, 14f",
        "nop",
        "9:",
        "beq $16, $0, 18f",
        "or $7, $16, $0",
        "10:",
        "daddiu $20, $20, -1",
        "addiu $17, $0, -1",
        "beq $0, $0, 6b",
        "daddu $19, $7, $19",
        "11:",
        "beq $18, $0, 12f",
        "nop",
        "jal fn_57844",
        "or $4, $22, $0",
        "12:",
        "ld $22, 64($29)",
        "ld $19, 72($29)",
        "ld $20, 80($29)",
        "ld $21, 88($29)",
        "ld $31, 96($29)",
        "ld $18, 48($29)",
        "ld $17, 56($29)",
        "ld $16, 104($29)",
        "jr $31",
        "daddiu $29, $29, 112",
        "13:",
        "jal fn_32cbc",
        "nop",
        "beq $0, $0, 4b",
        "or $20, $2, $0",
        "14:",
        "jal fn_57844",
        "or $4, $22, $0",
        "beq $0, $0, 9b",
        "or $18, $0, $0",
        "15:",
        "or $4, $19, $0",
        "jal fn_3043c",
        "addiu $5, $0, 1",
        "sll $5, $2, 0x0",
        "slti $6, $5, 32",
        "ld $4, 0($29)",
        "bne $6, $0, 16f",
        "slti $7, $5, 127",
        "bne $7, $0, 17f",
        "nop",
        "16:",
        "ld $4, 16($29)",
        "17:",
        "jal fn_57844",
        "nop",
        "beq $0, $0, 8b",
        "nop",
        "18:",
        "addiu $7, $0, 1",
        "beq $0, $0, 10b",
        "nop",
        "19:",
        "jal fn_57844",
        "or $5, $19, $0",
        "beq $0, $0, 7b",
        "nop",
    )
}

/// 0x30ab8: `(a0, flags, n)`: prints a text for slot `n` through 0x581b4: from the table at +18904 (or 18952 when the flag at the gp word is clear), with the.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_30ab8")]
#[unsafe(link_section = ".text.fn_30ab8")]
pub unsafe extern "C" fn describe_slot() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "or $13, $0, $0",
        "slti $1, $6, 18",
        "or $12, $5, $0",
        "daddiu $29, $29, -16",
        "or $11, $6, $0",
        "bne $1, $0, 1f",
        "sd $31, 0($29)",
        "slti $2, $6, 36",
        "bne $2, $0, 4f",
        "1:",
        "slti $3, $11, 54",
        "beq $3, $0, 4f",
        "nop",
        "2:",
        "ld $6, -30880($28)",
        "lw $6, 0($6)",
        "dsrl $5, $12, 0x1d",
        "beq $6, $0, 5f",
        "andi $5, $5, 0x7",
        "bltz $11, 6f",
        "daddu $8, $5, $5",
        "addiu $7, $0, 18",
        "div $0, $11, $7",
        "ld $5, -32440($28)",
        "slti $6, $11, 36",
        "daddiu $5, $5, 18904",
        "xori $6, $6, 0x1",
        "daddu $6, $6, $8",
        "andi $8, $12, 0x8",
        "daddiu $6, $6, 1",
        ".word 0x0008380a",
        "addu $7, $13, $7",
        "mfhi $8",
        "jal fn_581b4",
        "daddu $7, $7, $8",
        "ld $31, 0($29)",
        "3:",
        "jr $31",
        "daddiu $29, $29, 16",
        "4:",
        "beq $0, $0, 2b",
        "addiu $13, $0, 36",
        "5:",
        "addiu $8, $0, 89",
        "daddiu $14, $5, 48",
        "addiu $6, $0, 88",
        "sll $14, $14, 0x0",
        "sltiu $7, $5, 4",
        "bltz $11, 7f",
        ".word 0x0107300a",
        "addiu $9, $0, 18",
        "div $0, $11, $9",
        "or $8, $14, $0",
        "addiu $7, $0, 76",
        "slti $10, $11, 36",
        "ld $5, -32440($28)",
        "addiu $11, $0, 72",
        "xori $10, $10, 0x1",
        ".word 0x016a380b",
        "andi $10, $12, 0x8",
        "daddiu $5, $5, 18952",
        ".word 0x000a480a",
        "addu $9, $13, $9",
        "mfhi $10",
        "jal fn_581b4",
        "daddu $9, $9, $10",
        "beq $0, $0, 3b",
        "ld $31, 0($29)",
        "6:",
        "ld $5, -32440($28)",
        "daddiu $7, $8, 2",
        "daddiu $6, $8, 1",
        "jal fn_581b4",
        "daddiu $5, $5, 18872",
        "beq $0, $0, 3b",
        "ld $31, 0($29)",
        "7:",
        "or $7, $14, $0",
        "ld $5, -32440($28)",
        "or $8, $6, $0",
        "or $9, $14, $0",
        "jal fn_581b4",
        "daddiu $5, $5, 18928",
        "beq $0, $0, 3b",
        "ld $31, 0($29)",
    )
}

/// 0x32560: `(dev, buf)`: pops a count from 0x32cbc, then for each eight bytes pops one value, stores it through 0x549dc into `buf` and ends the buffer.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_32560")]
#[unsafe(link_section = ".text.fn_32560")]
pub unsafe extern "C" fn pop_bytes_to_buffer() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -64",
        "sd $20, 24($29)",
        "sd $18, 8($29)",
        "or $18, $4, $0",
        "sd $19, 32($29)",
        "sd $31, 16($29)",
        "jal fn_32cbc",
        "or $19, $5, $0",
        "sll $20, $2, 0x0",
        "sd $16, 48($29)",
        "sd $17, 40($29)",
        "blez $20, 2f",
        "or $17, $20, $0",
        "or $16, $19, $0",
        "1:",
        "jal fn_32cbc",
        "or $4, $18, $0",
        "addiu $6, $0, 8",
        "daddiu $5, $29, 0",
        "or $4, $16, $0",
        "jal fn_549dc",
        "sd $2, 0($29)",
        "addiu $17, $17, -8",
        "bgtz $17, 1b",
        "daddiu $16, $16, 8",
        "2:",
        "ld $18, 8($29)",
        "ld $16, 48($29)",
        "ld $17, 40($29)",
        "ld $31, 16($29)",
        "daddu $1, $20, $19",
        "ld $19, 32($29)",
        "ld $20, 24($29)",
        "daddiu $29, $29, 64",
        "jr $31",
        "sb $0, 0($1)",
    )
}

/// 0x32cbc: `(dev)`: pops one doubleword from the stack of 8-byte slots at +1072 of `dev` (the count is the word at +1200); prints a message and.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_32cbc")]
#[unsafe(link_section = ".text.fn_32cbc")]
pub unsafe extern "C" fn pop_word() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lw $7, 1200($4)",
        "daddiu $29, $29, -16",
        "beq $7, $0, 2f",
        "sd $31, 0($29)",
        "addiu $3, $7, -1",
        "dsll $2, $3, 0x3",
        "sw $3, 1200($4)",
        "daddu $2, $4, $2",
        "ld $2, 1072($2)",
        "1:",
        "jr $31",
        "daddiu $29, $29, 16",
        "2:",
        "ld $4, -32440($28)",
        "jal fn_57844",
        "daddiu $4, $4, 32496",
        "ld $31, 0($29)",
        "beq $0, $0, 1b",
        "or $2, $0, $0",
    )
}

/// `addiu` of 65: the CPU's letter, a 32-bit sum sign-extended.
#[inline(always)]
fn add65(v: u64) -> u64 {
    let o: u64;
    unsafe { asm!("addiu {o}, {i}, 65", o = out(reg) o, i = in(reg) v, options(pure, nomem, nostack)) };
    o
}

/// 0x2c790: `(nasid, cpu, enable, temporary)`: enables or disables CPU `cpu` (A is 0) of a node, naming which in a message. A temporary disable zeroes the CPU's enable register in the node's window (+0x1800050 for A, +0x1800058 for B) and gives 0, a temporary enable gives -1. Otherwise sets the variable `DisableA` or `DisableB` with 0x55220: with a text saying it was enabled from the POD, or disabled, for the disable with a second one too.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2c790")]
#[unsafe(link_section = ".text.fn_2c790")]
pub unsafe extern "C" fn cpu_enable_command(nasid: u64, cpu: u64, enable: u64, temporary: u64) -> u64 {
    unsafe {
        let b1 = gx!(-32544);
        names::console_printf(
            b1 + 11664,
            b1 + if temporary != 0 { 11696 } else { 11712 },
            b1 + if enable != 0 { 11728 } else { 11732 },
            nasid,
            add65(cpu),
        );
        if temporary != 0 {
            if enable != 0 {
                return u64::MAX;
            }
            wr64(gx!(-30856) + (nasid << 32) + if cpu == 0 { 80 } else { 88 }, 0);
            return 0;
        }
        let key = b1 + if cpu == 0 { 1568 } else { 1584 };
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        if enable != 0 {
            names::format_string(b, b1 + 11736, b1 + 11760);
            names::change_disable_setting(nasid, key, 0, b, 0, enable)
        } else {
            names::format_string(b, b1 + 11736, b1 + 11764);
            names::format_string(b + 64, b1 + 11768, 31);
            names::change_disable_setting(nasid, key, b + 64, b, 0, 0)
        }
    }
}



/// Re-derives a stack address at each use, so the compiler does not hold it in a saved register across calls.
#[inline(always)]
fn rem(mut v: u64) -> u64 {
    unsafe { asm!("/* {0} */", inout(reg) v, options(nomem, nostack)) };
    v
}

/// 0x2c988: `(args, flags)`: the CPU disable command. Pops a list of letters (bit 0 of `flags` clear: the default list, else a string from the command line) and a node,
/// refuses the local node, and disables CPU A and B or one memory bank (0 to 7) by the letters. Bit 1 of `flags` makes the change temporary, bit 2 is passed on.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2c988")]
#[unsafe(link_section = ".text.fn_2c988")]
pub unsafe extern "C" fn cpu_disable_command(args: u64, flags: u64) {
    unsafe {
        let mut state = 0u32;
        let mut name = MaybeUninit::<[u8; 32]>::uninit();
        let n = name.as_mut_ptr() as u64;
        let mut bank = MaybeUninit::<[u8; 8]>::uninit();
        let bk = bank.as_mut_ptr() as u64;
        names::bzero(n, 32);
        names::bzero(bk, 8);
        // The barrier keeps this a plain andi; otherwise the compiler truncates first (sll, andi).
        let mut bit0 = flags & 1;
        asm!("/* {0} */", inout(reg) bit0, options(pure, nomem, nostack));
        if bit0 != 0 {
            names::pop_bytes_to_buffer(args, n);
        } else {
            names::copy_cstr(n, gx!(-32552) + 11584);
            let mut p = n + 2;
            let mut c = 0x30u64;
            loop {
                *(p as *mut u8) = c as u8;
                c += 1;
                p += 1;
                if c == 0x38 {
                    break;
                }
            }
        }
        let node = names::pop_word(args);
        if names::node_number_5ac1c() == node && rd32(rd64(args + 8)) == 0 {
            names::console_printf(gx!(-32552) + 11592);
            return;
        }
        let temp = flags & 2;
        let nasid = sx16(node as u16);
        let hold = flags & 4;
        if temp == 0 {
            names::clear_node_flags(nasid, &mut state as *mut u32 as u64);
        }
        if names::find_char(rem(n), 0x61) != 0 || names::find_char(rem(n), 0x41) != 0 {
            names::cpu_enable_command(nasid, 0, hold, temp);
        }
        if names::find_char(rem(n), 0x62) != 0 || names::find_char(rem(n), 0x42) != 0 {
            names::cpu_enable_command(nasid, 1, hold, temp);
        }
        // Counts up to zero so no register holds the loop limit, which saves a callee-saved register.
        let mut left = (-8i64) as u64;
        loop {
            let p = names::find_char(rem(n), left.wrapping_add(0x38));
            if p != 0 {
                names::move_bytes(bk, p, names::string_length(p));
                names::apply_memory_disable_variables(nasid, bk, hold);
                break;
            }
            left = rem(left.wrapping_add(1));
            if left == 0 {
                break;
            }
        }
        if temp == 0 {
            names::set_node_flags(nasid, sx32(rd32(&raw mut state as u64)));
        }
        names::console_printf(gx!(-32552) + 11672);
    }
}

/// 0x2e620: `(args)`: pops an address (0x32cbc) and calls 0x2e6ec on it for way 0 and way 1. Rust is 72 bytes against SGI's 68 (a nop the compiler leaves in a delay slot), so it runs from overflow.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e620")]
#[unsafe(link_section = ".text.ovf.fn_2e620")]
pub unsafe extern "C" fn print_both_cache_ways(args: u64) -> u64 {
    unsafe {
        let addr = names::pop_word(args) as i32 as i64 as u64;
        names::read_print_secondary_line_at(addr, 0, 1);
        names::read_print_secondary_line_at(addr, 1, 1)
    }
}

/// 0x2f358: prints "Resetting the system..." and calls the reset (0x548fc).
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f358")]
#[unsafe(link_section = ".text.fn_2f358")]
pub unsafe extern "C" fn reset_system_command() -> u64 {
    unsafe {
        names::console_printf(g!(-32424) + 10968);
        names::spin_then_store_flag()
    }
}

/// 0x2fda8: `(name)`: the doubleword at +16 of the table entry 0x33078 finds for `name`, or 0 when there is none. Rust is 52 bytes against SGI's 48, so it runs from overflow.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fda8")]
#[unsafe(link_section = ".text.ovf.fn_2fda8")]
pub unsafe extern "C" fn table_entry_field(name: u64) -> u64 {
    unsafe {
        let e = names::find_record_by_name(name);
        if e == 0 { 0 } else { *((e + 16) as *const u64) }
    }
}



/// The text `n` into the pool at 0x65fe8 that SGI's code reaches through `$gp`.
macro_rules! txt { ($n:literal) => { gx!(-32424) + $n }; }

/// 0x2d750: `(node)`: the three setup calls (0x2ced0 twice, then 0x2ce60) before a logic self test runs, stopping at the first that fails (negative).
#[inline(never)]
#[unsafe(export_name = "rb_fn_2d750")]
#[unsafe(link_section = ".text.fn_2d750")]
pub unsafe extern "C" fn prepare_logic_bist(node: u64) -> i64 {
    unsafe {
        let r = names::load_scan_chain(gx!(-32448), node, 3, gx!(-32432) + 28008, 3);
        if r < 0 {
            return r;
        }
        let r = names::load_scan_chain(gx!(-32448), node, 1, gx!(-32432) + 28016, 195);
        if r < 0 {
            return r;
        }
        if names::start_scan(gx!(-32448), node, 1) < 0 {
            return -1;
        }
        0
    }
}

/// 0x2d7dc: `(args, mode)`: the self test command. Mode 0 pops a node, 1 uses this node, 2 pops a pointer and tests remotely (SGI reads stack garbage for other modes; here they run as 2).
/// Letters L logic, A array, E execute, R results, F no prompt pick the test; a local execute asks first unless F.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2d7dc")]
#[unsafe(link_section = ".text.fn_2d7dc")]
pub unsafe extern "C" fn bist_command(args: u64, mode: u64) -> u64 {
    unsafe {
        let mut local = 1u32;
        let mut x = 0u64;
        if mode == 1 {
            x = names::node_number_5ac1c() as i16 as i64 as u64;
        } else if mode == 0 {
            x = names::pop_word(args) as i16 as i64 as u64;
        } else {
            local = 0;
            x = names::pop_word(args);
        }
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let b = buf.as_mut_ptr() as *const u8;
        names::pop_bytes_to_buffer(args, b as u64);
        // Bits 0 to 4: L, A, E, R, F, each in either case.
        let mut m = 0u32;
        let mut letters = 0x66_72_65_61_6cu64;
        for i in 0..5 {
            if names::find_char((b as u64), letters & 0xff) != 0 || names::find_char((b as u64), (letters & 0xff) - 32) != 0 {
                m |= 1 << i;
            }
            letters >>= 8;
        }
        if m & 3 == 3 {
            return names::console_printf(txt!(11376));
        }
        if m & 12 == 12 {
            names::console_printf(txt!(11424));
            return names::console_printf(txt!(11480));
        }
        if m & 20 == 4 && local != 0 {
            names::console_printf(txt!(11512));
            names::read_console_line(b as u64, 32);
            let c = *b;
            if c != 121 && c != 89 {
                return names::console_printf(txt!(11568));
            }
        }
        if local != 0 {
            if m & 1 != 0 {
                if m & 4 != 0 {
                    names::prepare_logic_bist(x);
                }
                if m & 8 != 0 {
                    names::run_hub_lbist(x, 3);
                }
            }
            if m & 2 != 0 {
                if m & 4 != 0 {
                    names::prepare_abist_chains_wide(x);
                }
                if m & 8 != 0 {
                    return names::run_hub_abist(x, 3);
                }
            }
        } else {
            if m & 1 != 0 {
                if m & 4 != 0 {
                    names::wait_link_reset_for_bist(x);
                }
                if m & 8 != 0 {
                    names::print_lbist_results(x, 3);
                }
            }
            if m & 2 != 0 {
                if m & 4 != 0 {
                    names::prepare_abist_chains(x);
                }
                if m & 8 != 0 {
                    return names::print_abist_results(x, 3);
                }
            }
        }
        0
    }
}

/// The two bits of CP0 register 12's reads that the cache and uncached mode switches pass on, read twice as SGI's does.
#[inline(always)]
unsafe fn mode_bits() -> u64 {
    unsafe {
        let a = names::get_f0();
        let b = names::get_f0();
        ((a >> 49) & 1) | (((b >> 48) & 1) << 1)
    }
}

/// 0x2e36c: `(args)`: pops a mode word: `dex` requests Dex mode; with the flag at `args[1]` clear, `unc` and `cac` set up memory and request that mode and `hell` resets.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e36c")]
#[unsafe(link_section = ".text.fn_2e36c")]
pub unsafe extern "C" fn mode_switch_command(args: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let b = buf.as_mut_ptr() as *const u8;
        names::pop_bytes_to_buffer(args, b as u64);
        if names::str_compare_unbounded((b as u64), txt!(11160)) == 0 {
            names::fatal_reset_entry(0, 0, txt!(11168));
        }
        if *(*((args + 8) as *const u64) as *const u32) != 0 {
            return names::console_printf(txt!(11192));
        }
        names::fold_module_id_into_flags(0);
        if names::str_compare_unbounded((b as u64), txt!(11248)) == 0 || names::str_compare_unbounded((b as u64), txt!(11252)) == 0 {
            names::console_printf(txt!(11256));
            names::copy_prom_to_ram(mode_bits());
            names::clear_prom_ranges(mode_bits());
            if names::str_compare_unbounded((b as u64), txt!(11248)) == 0 {
                names::fatal_reset_entry(1, 0, txt!(11288));
            } else {
                names::fatal_reset_entry(2, 0, txt!(11312));
            }
        }
        if names::str_compare_unbounded((b as u64), txt!(11336)) == 0 {
            names::spin_then_store_flag();
        }
        names::console_printf(txt!(11344), b as u64)
    }
}

/// 0x2e50c: `(args, argc)`: pops three words (four, the fourth first, when `argc` is 4), prints them and stores them as a secondary cache tag through 0x3e04.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e50c")]
#[unsafe(link_section = ".text.fn_2e50c")]
pub unsafe extern "C" fn secondary_tag_args_command(args: u64, argc: u64) -> u64 {
    unsafe {
        let fourth = if argc == 4 { names::pop_word(args) } else { 0 };
        let c = names::pop_word(args);
        let b = names::pop_word(args);
        let a = names::pop_word(args);
        names::console_printf(txt!(11120), argc, a, b, c, fourth);
        names::set_taglo_entry(a, b, c, fourth)
    }
}

/// 0x2e5cc: `(args)`: pops three words and stores them as a secondary cache tag through 0x3df4, last pop first.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e5cc")]
#[unsafe(link_section = ".text.fn_2e5cc")]
pub unsafe extern "C" fn store_secondary_tag_command(args: u64) -> u64 {
    unsafe {
        let mut slot = 0u64;
        let a = names::pop_word(args);
        core::ptr::write_volatile(&mut slot, names::pop_word(args));
        let c = names::pop_word(args);
        names::cache_set_tag(c, core::ptr::read_volatile(&slot), a)
    }
}

/// 0x2fcc8: `(table, reg, addr, value, flag)`: prints the register name and address, then the value with the flag's text, then its fields (0x315a0).
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fcc8")]
#[unsafe(link_section = ".text.fn_2fcc8")]
pub unsafe extern "C" fn print_register_value(table: u64, reg: u64, addr: u64, value: u64, flag: u64) -> u64 {
    unsafe {
        let mut keep = [table, reg];
        core::ptr::write_volatile(&mut keep[0], table);
        core::ptr::write_volatile(&mut keep[1], reg);
        let name = *(reg as *const u32) as u64 + *((table + 16) as *const u64);
        names::console_printf(txt!(10944), name, addr);
        let word = *((0x5cfb0 + gx!(-32408) + (flag << 3)) as *const u64);
        names::console_printf(gx!(-32424) + 8160, value, word);
        names::print_register_fields(core::ptr::read_volatile(&keep[0]), core::ptr::read_volatile(&keep[1]), 0, 0, 16, value, gx!(-32400))
    }
}

/// 0x2fd60: `(args, reg)`: pops a value and prints it as the Hub PI register at `reg`'s offset word.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fd60")]
#[unsafe(link_section = ".text.fn_2fd60")]
pub unsafe extern "C" fn print_pi_register_command(args: u64, reg: u64) -> u64 {
    unsafe {
        let v = names::pop_word(args);
        names::print_register_value(gx!(-32432) + 30184, reg, *((reg + 8) as *const u64) + gx!(-30576), v, 0)
    }
}

/// 0x2fdd8: `(args, argc)`: help. With no word, lists the command table (24-byte entries at flash 0xd0d60: flag, name, help) paged, skipping dotted names; with one, prints that command's help.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fdd8")]
#[unsafe(link_section = ".text.fn_2fdd8")]
pub unsafe extern "C" fn help_command(args: u64, argc: u64) -> u64 {
    unsafe {
        if argc != 0 {
            let mut buf = MaybeUninit::<[u8; 48]>::uninit();
            let b = buf.as_mut_ptr() as u64;
            names::pop_bytes_to_buffer(args, b);
            let h = names::table_entry_field(b);
            return if h != 0 { names::console_printf(txt!(10936), h) } else { names::console_printf(txt!(10896), b) };
        }
        let mut pager = 0u32;
        let mut e = gx!(-32392) - 16232;
        loop {
            let name = *((e + 8) as *const u64);
            if name == 0 {
                break;
            }
            let c = (*((name & !3) as *const u32) << ((name & 3) * 8)) >> 24;
            if c != 46 {
                if names::page_output(&mut pager as *mut u32 as u64, 23) == 0 {
                    break;
                }
                let lead = if *(e as *const u32) == 0 { gx!(-32440) + 11648 } else { txt!(10888) };
                names::console_printf(txt!(10880), lead, *((e + 8) as *const u64));
            }
            e += 24;
        }
        0
    }
}

/// 0x2fefc: `(args, argc)`: pops up to four arguments and an address, calls it (through 0x5598 with the gp at `**args + 224` when status bit 18 is set) and stores the result at `**args + 16`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fefc")]
#[unsafe(link_section = ".text.fn_2fefc")]
pub unsafe extern "C" fn call_command(args: u64, argc: u64) -> u64 {
    unsafe {
        let mut v = [0u64; 4];
        if argc >= 5 {
            core::ptr::write_volatile(&mut v[3], names::pop_word(args));
        }
        if argc >= 4 {
            core::ptr::write_volatile(&mut v[2], names::pop_word(args));
        }
        if argc >= 3 {
            core::ptr::write_volatile(&mut v[1], names::pop_word(args));
        }
        if argc >= 2 {
            core::ptr::write_volatile(&mut v[0], names::pop_word(args));
        }
        let f = names::pop_word(args);
        let r = if (names::get_f0() >> 18) & 1 == 0 {
            let f = core::mem::transmute::<u64, extern "C" fn(u64, u64, u64, u64) -> u64>(f);
            f(core::ptr::read_volatile(&v[0]), core::ptr::read_volatile(&v[1]), core::ptr::read_volatile(&v[2]), core::ptr::read_volatile(&v[3]))
        } else {
            names::call_with_gp(core::ptr::read_volatile(&v[0]), core::ptr::read_volatile(&v[1]), core::ptr::read_volatile(&v[2]), core::ptr::read_volatile(&v[3]), f, *(*(args as *const u64) as *const u64).add(28))
        };
        *((*(args as *const u64) + 16) as *mut u64) = r;
        r
    }
}

/// 0x30018: `(addr, a1, a2, ctx)`: jumps to a program, printing the address unless byte 15 of `ctx` is set; kind 2 (word 0) invalidates the secondary cache first and passes 5, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_30018")]
#[unsafe(link_section = ".text.fn_30018")]
pub unsafe extern "C" fn jump_to_address(addr: u64, a1: u64, a2: u64, ctx: u64) -> u64 {
    unsafe {
        let mut saved = MaybeUninit::<[u64; 9]>::uninit();
        let s = saved.as_mut_ptr() as u64;
        if *((ctx + 15) as *const u8) == 0 {
            names::console_printf(gx!(-32440) + 12336, addr);
        }
        names::save_callee_regs(s);
        if *(ctx as *const u32) == 2 {
            names::invalidate_secondary_cache();
        }
        let v = names::jump_to_program(addr, a1, a2, if *(ctx as *const u32) == 2 { 5 } else { 0 }, 0);
        names::load_callee_regs(s);
        v
    }
}

/// 0x300d0: `(args, argc)`: pops up to two extra words and the address, jumps with 0x30018 (context at `args[1]`) and prints the result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_300d0")]
#[unsafe(link_section = ".text.fn_300d0")]
pub unsafe extern "C" fn jump_command(args: u64, argc: u64) -> u64 {
    unsafe {
        let a2 = if argc >= 3 { names::pop_word(args) } else { 0 };
        let a1 = if argc >= 2 { names::pop_word(args) } else { 0 };
        let addr = names::pop_word(args);
        let v = names::jump_to_address(addr, a1, a2, *((args + 8) as *const u64));
        names::console_printf(txt!(10864), v)
    }
}

/// 0x30168: `(args)`: pops a value, then an index (32 reads as 31), and stores the value in that doubleword of the table at `*args`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_30168")]
#[unsafe(link_section = ".text.fn_30168")]
pub unsafe extern "C" fn store_table_word_command(args: u64) -> u64 {
    unsafe {
        let value = names::pop_word(args);
        let i = names::pop_word(args);
        let i = if i == 32 { 31 } else { i };
        *((*(args as *const u64) + (i << 3)) as *mut u64) = value;
        i << 3
    }
}

/// 0x301c0: `(args)`: pops an index and pushes (0x324c0) the doubleword at that index of the table at `*args`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_301c0")]
#[unsafe(link_section = ".text.fn_301c0")]
pub unsafe extern "C" fn push_table_word_command(args: u64) -> u64 {
    unsafe {
        let i = names::pop_word(args);
        names::push_word(args, *((*(args as *const u64) + (i << 3)) as *const u64))
    }
}

/// 0x301fc: `(args)`: the store command: pops a value, then an address, writes the doubleword and prints a line when the read-back differs.
#[inline(never)]
#[unsafe(export_name = "rb_fn_301fc")]
#[unsafe(link_section = ".text.fn_301fc")]
pub unsafe extern "C" fn store_command(args: u64) -> u64 {
    unsafe {
        let value = names::pop_word(args);
        let addr = names::pop_word(args);
        wr64(addr, value);
        let back = rd64(addr);
        if back != value {
            return names::console_printf(txt!(10824), value, addr, back);
        }
        addr
    }
}

/// 0x306c4: `(a0, a1)`: passes both on to the klconfig routine at 0x419cc and returns its result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_306c4")]
#[unsafe(link_section = ".text.fn_306c4")]
pub unsafe extern "C" fn forward_config_lookup(a0: u64, a1: u64) -> u64 {
    unsafe { names::crossbow_widget_to_slot(a0, a1) }
}

/// 0x32418: this node's number as a 9-bit field: bits 16:8 of the Hub's `NI_STATUS_REV_ID`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32418")]
#[unsafe(link_section = ".text.fn_32418")]
pub unsafe extern "C" fn node_number_9bit() -> u64 {
    unsafe { ((rd64(g!(-30624)) as i64 >> 8) as u64) & 0x1ff }
}

/// 0x3025c: `(addr, size, value)`: stores `value` at `addr` as a byte, halfword, word or doubleword for `size` 1, 2, 4 or 8; any other size stores nothing.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3025c")]
#[unsafe(link_section = ".text.ovf.fn_3025c")]
pub unsafe extern "C" fn store_sized(addr: u64, size: u64, value: u64) {
    unsafe {
        if size == 1 {
            wr8(addr, value as u8);
        } else if size == 2 {
            wr16(addr, value as u16);
        } else if size == 4 {
            wr32(addr, value as u32);
        } else if size == 8 {
            wr64(addr, value);
        }
    }
}

/// 0x302b0: `(args, mode)`: the examine and deposit command; the low byte of `mode` is the form, the next the unit size. Forms 0 and 1 show a unit and read a
/// line (hex stores and steps on, empty steps on, anything else ends); 2 stores a popped value, 3 and up a popped count of times.
#[inline(never)]
#[unsafe(export_name = "rb_fn_302b0")]
#[unsafe(link_section = ".text.fn_302b0")]
pub unsafe extern "C" fn examine_deposit_command(args: u64, mode: u64) {
    unsafe {
        let form = mode & 0xff;
        let size = mode >> 8;
        let count = if form >= 3 { names::pop_word(args) } else { 1 };
        let value = if form >= 2 { names::pop_word(args) } else { 0 };
        let mut addr = names::pop_word(args);
        names::check_type_a8(args, addr);
        if form >= 2 {
            let mut i = 0;
            while i != count {
                names::store_sized(addr, size, value);
                i += 1;
                addr += size;
            }
            return;
        }
        let mut line = MaybeUninit::<[u8; 80]>::uninit();
        loop {
            names::console_printf(txt!(10800), addr, size + size, names::load_sized(addr, size));
            if names::read_console_line(line.as_mut_ptr() as u64, 80) == 0 {
                return;
            }
            let c = *(line.as_ptr() as *const u8);
            if c != 0 {
                if !c.is_ascii_hexdigit() {
                    return;
                }
                names::store_sized(addr, size, names::strtoul(line.as_ptr() as u64, 0, 16));
            }
            addr += size;
        }
    }
}

/// 0x30a88: `(crossbow, widget, buf)`: formats the slot label of a crossbow's widget into `buf`, the slot coming from the lookup at 0x306c4.
#[inline(never)]
#[unsafe(export_name = "rb_fn_30a88")]
#[unsafe(link_section = ".text.fn_30a88")]
pub unsafe extern "C" fn format_widget_slot_label(crossbow: u64, widget: u64, buf: *mut u8) -> u64 {
    unsafe { names::format_board_label(names::forward_config_lookup(crossbow, widget), (buf as u64)) }
}

/// 0x30bf0: prints the line that says an address is in MSPEC space.
#[inline(never)]
#[unsafe(export_name = "rb_fn_30bf0")]
#[unsafe(link_section = ".text.fn_30bf0")]
pub unsafe extern "C" fn describe_mspec_address() {
    unsafe {
        names::console_printf(txt!(10632));
    }
}

/// 0x306e0: `(addr)`: prints which range of the low address space `addr` is in: 4 KB windows from 0x20000, eight bytes at 0x30000, then ranges
/// growing to 16 MB; one text covers the gaps and everything above.
#[inline(never)]
#[unsafe(export_name = "rb_fn_306e0")]
#[unsafe(link_section = ".text.fn_306e0")]
pub unsafe extern "C" fn describe_low_address(addr: u64) -> u64 {
    unsafe {
        let off = if addr < 0x1_0000 {
            8936
        } else if addr < 0x2_0000 {
            8976
        } else if addr < 0x2_9000 {
            9016 + 40 * ((addr >> 12) - 0x20)
        } else if (0x3_0000..=0x3_0007).contains(&addr) {
            9368
        } else if addr < 0x8_0000 {
            9760
        } else if addr < 0x10_0000 {
            9400
        } else if addr < 0x20_0000 {
            9432
        } else if addr < 0x40_0000 {
            9464
        } else if addr < 0x60_0000 {
            9496
        } else if addr < 0xc0_0000 {
            9528 + 32 * ((addr - 0x60_0000) >> 20)
        } else if addr < 0x100_0000 {
            9720
        } else {
            9760
        };
        names::console_printf(gx!(-32424) + off)
    }
}

/// 0x30c10: `(addr)`: describes an I/O-space address: node, widget, crossbow and slot label, then, for a present and enabled widget in the node's
/// board entry, what the identity byte at +5 of its window says it is.
#[inline(never)]
#[unsafe(export_name = "rb_fn_30c10")]
#[unsafe(link_section = ".text.fn_30c10")]
pub unsafe extern "C" fn describe_io_address(addr: u64) {
    unsafe {
        names::console_printf(txt!(9792));
        let node = (addr >> 32) & 0xff;
        let crossbow = names::crossbow_number_of_node(node);
        let widget = addr >> 24;
        names::console_printf(txt!(9816), widget & 0xf);
        if (addr >> 29) & 7 != 0 {
            names::console_printf(txt!(9848));
            return;
        }
        let widget = widget & 0xff;
        let mut label = MaybeUninit::<[u8; 24]>::uninit();
        names::format_widget_slot_label(crossbow, widget, label.as_mut_ptr() as *mut u8);
        names::console_printf(txt!(9888), label.as_ptr() as *const u8);
        let mut board = MaybeUninit::<u64>::uninit();
        let mut list = MaybeUninit::<u64>::uninit();
        if names::find_board(node, board.as_mut_ptr(), list.as_mut_ptr()) != 0 {
            names::console_printf(txt!(9920), widget);
            return;
        }
        let entry = rd64(list.as_mut_ptr() as u64) + (widget << 3);
        let flags = rd8(entry - 6);
        if flags & 4 == 0 {
            names::console_printf(txt!(9976));
            return;
        }
        if flags & 2 != 0 {
            names::console_printf(txt!(10032), widget);
            return;
        }
        if flags & 1 == 0 {
            return;
        }
        let hi = rd16(entry - 8) as i16 as i64;
        let lo = rd32(entry - 4) as i32 as i64;
        let window = (((hi << 32) + lo) as u64 & 0xff_ffff_ffff) | 0x9600_0000_0000_0000;
        let id = rd8(window + 5) as u64;
        let (text, low) = match id {
            32 => (10088, false),
            33 => (10056, true),
            34 => (10136, true),
            35 => (10168, true),
            36 => (10200, false),
            38 => (10232, false),
            39 => (10280, false),
            40..=42 => (10312 + 32 * (id - 40), false),
            105 => (10520, false),
            130..=131 => (10408 + 32 * (id - 130), false),
            132 => (10480, false),
            _ if id & 0xf0 == 0x50 => (10552, false),
            _ => (10592, false),
        };
        names::console_printf(txt!(0) + text);
        if low {
            names::describe_low_address(addr & 0xff_ffff);
        }
    }
}

/// 0x323c4: `(args)`: pops an offset, then a widget number, and pushes the I/O-space address (0x92 prefix) of the offset in that widget's window.
#[inline(never)]
#[unsafe(export_name = "rb_fn_323c4")]
#[unsafe(link_section = ".text.fn_323c4")]
pub unsafe extern "C" fn push_widget_address_command(args: u64) -> u64 {
    unsafe {
        let offset = names::pop_word(args);
        let widget = names::pop_word(args);
        names::push_word(args, offset | ((widget << 24).wrapping_add(0x9200_0000_0000_0000)))
    }
}

/// 0x32668: `(args)`: the command that pops a number of seconds and waits that long.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32668")]
#[unsafe(link_section = ".text.fn_32668")]
pub unsafe extern "C" fn delay_seconds_command(args: u64) {
    unsafe { names::delay_usec(names::pop_word(args).wrapping_mul(1_000_000)); }
}

/// 0x326ac: `(args)`: the command that pops a number of microseconds and waits that long.
#[inline(never)]
#[unsafe(export_name = "rb_fn_326ac")]
#[unsafe(link_section = ".text.fn_326ac")]
pub unsafe extern "C" fn delay_usec_command(args: u64) {
    unsafe { names::delay_usec(names::pop_word(args)); }
}

/// The out-parameters 0x992c fills on the caller's stack, at offsets 0, 4, 6 and 8.
#[repr(C)]
struct SlotReq {
    kind: u32,
    node: u16,
    port: u8,
    extra: u32,
}

/// 0x6884: `(dev, args)`: the widget diagnostic command; bits 7:4 of `args` pick the class (4 PCI bus, 5 config space, 6 Bridge, 7 serial DMA, 8 serial
/// loopback) and 0x992c parses the port. Class 7 refuses while the Dex word is zero.
#[inline(never)]
#[unsafe(export_name = "rb_fn_06884")]
#[unsafe(link_section = ".text.fn_06884")]
pub unsafe extern "C" fn widget_diag_command(dev: u64, args: u64) {
    unsafe {
        let class = (args >> 4) & 0xf;
        if class == 7 && rd32(rd64(dev + 8)) == 0 {
            names::console_printf(win(STR_BASE + 18568));
            return;
        }
        let mut req = SlotReq { kind: 0, node: 0, port: 1, extra: 2 };
        req.node = names::node_number_5ac1c() as u16;
        if names::parse_diag_options(dev, args & 0xf, &mut req.kind, &mut req.node, &mut req.port, &mut req.extra) == 0 {
            return;
        }
        let mut kind = req.kind as i32 as i64 as u64;
        if class != 7 && class != 8 && kind == 4 {
            kind = 3;
        }
        kind |= 0x40;
        if !(4..=8).contains(&class) {
            return;
        }
        let w = names::port_widget_code((req.port as i32 - 1) as i64 as u64);
        let addr = (((req.node as i16 as i64) << 32) as u64).wrapping_add(((w as u64) & 0xf) << 24).wrapping_add(0x9200_0000_0000_0000);
        let extra = req.extra as i32 as i64 as u64;
        match class {
            4 => names::pci_bus_walk_diag(kind, addr, extra),
            5 => names::io_config_space_diag(kind, addr) as u64,
            6 => names::bridge_sanity(kind, addr),
            7 => names::serial_dma_diag(kind, addr, extra),
            _ => names::console_serial_loopback_diag(kind, addr, extra),
        };
    }
}

macro_rules! pool1 { ($n:literal) => { gx!(-32440) + $n }; }



/// 0x30f04: `(addr, x)`: prints which part of an HSPEC window `addr` is in. Node 0 splits below 0x30000000 into three 256 MB ranges; from 0x40080000 to
/// 0x7fffffff the node's table entry at 0x9200000001a00000 + 24 picks a formatter (0xfd70 with bit 28, else 0xfc40) that names a memory position.
#[inline(never)]
#[unsafe(export_name = "rb_fn_30f04")]
#[unsafe(link_section = ".text.fn_30f04")]
pub unsafe extern "C" fn describe_hspec_address(addr: u64, x: u64) {
    unsafe {
        names::console_printf(txt!(8632));
        let node = (addr >> 32) & 0xff;
        let off = addr & g!(-30304);
        let low = if node == 0 { off } else { 0x2fff_ffff };
        let text = if low < 0x1000_0000 {
            8656
        } else if low < 0x2000_0000 {
            8688
        } else if off < 0x3000_0000 {
            if node == 0 { 8720 } else { 8792 }
        } else if off < 0x4000_0000 {
            8840
        } else if off < 0x4008_0000 {
            8872
        } else {
            0
        };
        if text != 0 {
            names::console_printf(gx!(-32424) + text);
            return;
        }
        if off >= 0x8000_0000 {
            return;
        }
        let word = rd64(g!(-30808) + (node << 32) + 24);
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let tag = if word << 35 >> 63 != 0 {
            names::format_error_line_alt(b, off, x, (word >> 32) & 3);
            pool1!(1464)
        } else {
            names::format_error_line(b, off, x, (word >> 32) & 3);
            txt!(8920)
        };
        names::console_printf(txt!(8888), tag, x, b);
    }
}

/// 0x3127c: `(args, n)`: the address description command: with `n` of 2 or more it pops a word, then pops the address and prints it and picks the
/// describer by the address's top 24 bits (cached, HSPEC, I/O, MSPEC, the other cached window) or the flash alias and base I/O ranges.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3127c")]
#[unsafe(link_section = ".text.fn_3127c")]
pub unsafe extern "C" fn describe_address_command(args: u64, n: u64) {
    unsafe {
        let x = if n >= 2 { sx32(names::pop_word(args) as u32) } else { 0 };
        let a = names::pop_word(args);
        names::console_printf(txt!(10656), a);
        let low = a & (u64::MAX >> 24);
        if a >= 0xffff_ffff_bfc0_0000 && a < 0xffff_ffff_c000_0000 {
            names::console_printf(txt!(10672));
        } else if a >= 0xc000_0000_0000_0000 && a <= g!(-30248) {
            names::describe_baseio_address(a, x);
        } else {
            match a & 0xffff_ff00_0000_0000 {
                0xa800_0000_0000_0000 => names::describe_cached_address(low, 1, x),
                0x9000_0000_0000_0000 => names::describe_hspec_address(low, x),
                0x9200_0000_0000_0000 => {
                    names::describe_io_address(low);
                }
                0x9400_0000_0000_0000 => {
                    names::describe_mspec_address();
                }
                0x9600_0000_0000_0000 => names::describe_cached_address(low, 0, x),
                _ => {
                    names::console_printf(txt!(10704), a);
                }
            }
        }
    }
}

/// 0x31420: `(args)`: pops a register number and pushes (0x324c0) that floating-point register's value.
#[inline(never)]
#[unsafe(export_name = "rb_fn_31420")]
#[unsafe(link_section = ".text.fn_31420")]
pub unsafe extern "C" fn push_fp_register_command(args: u64) -> u64 {
    unsafe { names::push_word(args, names::read_fpr(names::pop_word(args))) }
}

/// 0x31458: `(args, reg)`: pops a value, and a register number too when `reg` is -1, and sets that floating-point register; a number past 31 prints a line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_31458")]
#[unsafe(link_section = ".text.ovf.fn_31458")]
pub unsafe extern "C" fn set_fp_register_command(args: u64, reg: u64) -> u64 {
    unsafe {
        let value = names::pop_word(args);
        let reg = if reg == u64::MAX { names::pop_word(args) } else { reg };
        if reg >= 32 {
            return names::console_printf(txt!(8208));
        }
        names::set_fp_by_index(reg, value)
    }
}

/// 0x314d0: `(args, one)`: prints floating-point registers: with `one` nonzero the popped register's number and value (a line for a number past 31),
/// otherwise all 32 two to a line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_314d0")]
#[unsafe(link_section = ".text.fn_314d0")]
pub unsafe extern "C" fn print_fp_registers_command(args: u64, one: u64) -> u64 {
    unsafe {
        if one != 0 {
            let reg = names::pop_word(args);
            if reg < 32 { names::console_printf(txt!(8256), reg, names::read_fpr(reg)) } else { names::console_printf(txt!(8208)) }
        } else {
            let mut r = 0;
            let mut i = 0;
            while i < 32 {
                let lo = names::read_fpr(i);
                let hi = names::read_fpr(i + 1);
                r = names::console_printf(txt!(8272), i, lo, i + 1, hi);
                i += 2;
            }
            r
        }
    }
}

/// 0x3242c: `(args)`: pops an offset, then a node number, and pushes (0x324c0) the offset with the node in bits 39:32; a local processor-interface address
/// that names a node other than this one gets bit 23 set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3242c")]
#[unsafe(link_section = ".text.ovf.fn_3242c")]
pub unsafe extern "C" fn push_node_address_command(args: u64) -> u64 {
    unsafe {
        let lo = names::pop_word(args);
        let hi = names::pop_word(args);
        let a = (lo & g!(-30304)) | (hi << 32);
        if a & g!(-30216) == g!(-30576) && names::node_number_9bit() != sx32(hi as u32) {
            return names::push_word(args, a | 0x80_0000);
        }
        names::push_word(args, a)
    }
}

/// 0x32d00: `(c)`: calls the character output entry (offset 32) of the console descriptor the FP register file holds, as 0x32740 does.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32d00")]
#[unsafe(link_section = ".text.fn_32d00")]
pub unsafe extern "C" fn write_console_char(c: u64) -> u64 {
    unsafe {
        let entry: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(rd64(names::get_f3() + 32));
        entry(c)
    }
}

/// 0x333a4: `(out, table, name, list)`: finds the register record of `table` that `name` names (0x32f2c, a unique prefix will do), stores the table at `out`+16 and
/// the record at +24 and gives the record. With none and `list` set it prints each record whose name starts with `name`, a heading first and at most 23 lines to a
/// page (0x32d30 can stop it), and gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_333a4")]
#[unsafe(link_section = ".text.ovf.fn_333a4")]
pub unsafe extern "C" fn lookup_register_name(out: u64, table: u64, name: u64, list: u64) -> u64 {
    unsafe {
        let len = names::string_length(name);
        let rec = names::find_register_record(table, name, 1);
        if rec != 0 {
            wr64(out + 24, rec);
            wr64(out + 16, table);
            return rec;
        }
        if list == 0 {
            return 0;
        }
        let mut buf = MaybeUninit::<[u8; 80]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let mut pager = 1u32;
        names::copy_uppercase(b, name);
        let (mut shown, mut at) = (false, 0u64);
        while rd32(rd64(table) + at) != 0 {
            let text = rd32(rd64(table) + at) as u64 + rd64(table + 16);
            if names::strncmp_words((b as *const u8 as u64), text, (len as i32 as i64 as u64)) == 0 {
                if names::page_output(&mut pager as *mut u32 as u64, 23) == 0 {
                    return 0;
                }
                if !shown {
                    names::console_printf(pool1!(32584));
                    shown = true;
                }
                names::console_printf(pool1!(32632), rd32(rd64(table) + at) as u64 + rd64(table + 16));
            }
            at += 24;
        }
        0
    }
}

/// 0x33240: `(out, name)`: looks a register name up in the table for its prefix, `NI_` or `RR_` in either case, and gives the 21-bit field at +8 of the entry
/// (-1 and a line for a bad prefix or an unknown name).
#[inline(never)]
#[unsafe(export_name = "rb_fn_33240")]
#[unsafe(link_section = ".text.fn_33240")]
pub unsafe extern "C" fn register_offset_by_name(out: u64, name: u64) -> i64 {
    unsafe {
        let up = |c: u8| if (97..123).contains(&c) { c - 32 } else { c };
        let n = name as *const u8;
        let table = match up(*n) {
            b'N' if up(*n.add(1)) == b'I' && *n.add(2) == b'_' => 30184,
            b'R' if up(*n.add(1)) == b'R' && *n.add(2) == b'_' => 30216,
            _ => {
                names::console_printf(pool1!(32640), name);
                return -1;
            }
        };
        let entry = names::lookup_register_name(out, gx!(-32432) + table, name, 1);
        if entry == 0 {
            names::console_printf(pool1!(32696), name);
            return -1;
        }
        (rd64(entry + 8) & 0x1f_ffff) as i64
    }
}

/// 0x335d4: `(rec, kind, value)`: appends the pair to the list of 16-byte entries at `rec`+32 (count at +1056, 64 at most; a full list drops it) and
/// gives the address just before the new entry's slot.
#[inline(never)]
#[unsafe(export_name = "rb_fn_335d4")]
#[unsafe(link_section = ".text.fn_335d4")]
pub unsafe extern "C" fn append_token(rec: u64, kind: u64, value: u64) -> u64 {
    unsafe {
        let n = rd32(rec + 0x420) as i32;
        let next = n.wrapping_add(1);
        let slot = rec.wrapping_add((next as i64 as u64) << 4);
        if n < 64 {
            wr32(rec + 0x420, next as u32);
            wr64(slot + 24, value);
            wr64(slot + 16, kind);
        }
        slot
    }
}

/// 0x36d98: `(s, start)`: sets a scanner's three cursors (+0, +8, +16) to `start`, clears its count (+24) and flag byte (+28) and gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_36d98")]
#[unsafe(link_section = ".text.fn_36d98")]
pub unsafe extern "C" fn init_scanner(s: u64, start: u64) -> u64 {
    unsafe {
        wr8(s + 28, 0);
        wr32(s + 24, 0);
        wr64(s + 16, start);
        wr64(s + 8, start);
        wr64(s, start);
        0
    }
}

/// 0x37f90: `(buf, n)`: reads an edited console line (0x57558) of at most `n` with no timeout and no default.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37f90")]
#[unsafe(link_section = ".text.fn_37f90")]
pub unsafe extern "C" fn read_console_line(buf: u64, n: u64) -> u64 {
    unsafe { names::read_edited_line(buf, n, 0, 0) }
}



/// 0x315a0: `(table, rec, list, entry_value, radix, value, print)`: prints the bit fields of a register record: each field's name, its bit range and its
/// value from `value` (or from the field's own word when `entry_value` is set), as lines or, with `list`, a bracketed one-line list.
#[inline(never)]
#[unsafe(export_name = "rb_fn_315a0")]
#[unsafe(link_section = ".text.fn_315a0")]
pub unsafe extern "C" fn print_register_fields(table: u64, rec: u64, list: u64, entry_value: u64, radix: u64, value: u64, print: u64) {
    unsafe {
        let pf: unsafe extern "C" fn(u64, ...) -> u64 = core::mem::transmute(print);
        let first = rd16(rec + 16) as u64;
        let base = rd64(table + 16);
        let count = rd8(rec + 18) as u64;
        let s = g!(-32368);
        let mut buf = MaybeUninit::<[u8; 80]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let mut range = MaybeUninit::<[u8; 2]>::uninit();
        let r = range.as_mut_ptr() as u64;
        if list != 0 {
            pf(s + 22648, 0x5b);
        }
        if count == 0 {
            return;
        }
        let last = (first + count - 1) << 4;
        let end = (first + count) << 4;
        let mut off = first << 4;
        while off != end {
            let d = rd64(table + 8) + off;
            let name = rd32(d) as u64 + base;
            let hi = rd8(d + 4) as u64;
            let lo = rd8(d + 5) as u64;
            let kind = rd8(d + 6) as u64;
            let present = rd8(d + 7);
            let width = (hi as u32).wrapping_sub(lo as u32).wrapping_add(1) as i32 as u64;
            let v;
            if entry_value == 0 {
                let mut x = value >> (lo & 63);
                if hi != 63 {
                    x &= (1u64 << (width & 63)).wrapping_sub(1);
                }
                names::format_number(b, radix, x, width, 1);
                v = x;
            } else {
                v = rd64(d + 8);
                if present != 0 {
                    names::format_number(b, radix, v, width, 1);
                } else {
                    names::copy_cstr(b, s + 22652);
                }
            }
            if list == 0 {
                if hi == lo {
                    pf(s + 22672, hi);
                } else {
                    pf(s + 22688, hi, lo, s + 22668);
                }
                pf(s + 22704, rd64(g!(-32408) + 0x64b80 + (kind << 4)), name, b);
                if v != 0 {
                    let p = names::find_char((name as *const u8 as u64), 0x3c);
                    if p != 0 && (entry_value == 0 || present != 0) {
                        names::parse_bit_range(p, r, r + 1);
                        let sh = core::ptr::read_volatile((r + 1) as *const u8) as u64;
                        if sh != 0 {
                            names::format_number(b, radix, v << (sh & 63), sh + (hi - lo) + 1, 1);
                            pf(s + 22720, sh, b);
                        }
                    }
                }
                pf(g!(-32440) + 1020);
            } else {
                let sep = if off < last { s + 22664 } else { s + 22668 };
                pf(s + 22656, rd32(d) as u64 + base, b, sep);
            }
            off += 16;
        }
    }
}

/// 0x31948: `(args, spec)`: prints coprocessor-0 register `spec & 0xff` with its fields: from the value popped off the argument stack when bit 8 is set,
/// else the saved Status, Cause, EPC, BadVAddr or ErrorEPC of the stopped program, else a live read (a number past 30 prints a refusal).
#[inline(never)]
#[unsafe(export_name = "rb_fn_31948")]
#[unsafe(link_section = ".text.fn_31948")]
pub unsafe extern "C" fn print_cp0_register(args: u64, spec: u64) -> u64 {
    unsafe {
        let reg = spec & 0xff;
        if reg >= 31 {
            return names::console_printf(txt!(8096));
        }
        let mut kind = (spec & 0x100 != 0) as u64;
        let word;
        if kind != 0 {
            word = names::pop_word(args);
        } else {
            let slot = match reg {
                12 => 256,
                13 => 264,
                14 => 272,
                8 => 280,
                30 => 288,
                _ => 0,
            };
            if slot != 0 {
                word = rd64(rd64(args) + slot);
            } else {
                word = names::read_cp0_register(reg);
                kind = 2;
            }
        }
        names::console_printf(txt!(8136), rd64(0x55388 + gx!(-32408) + (reg << 3)), reg);
        let how = match kind {
            0 => txt!(8184),
            1 => txt!(7592),
            _ => txt!(7624),
        };
        names::console_printf(txt!(8160), word, how);
        let t = gx!(-32360) + 20368;
        names::print_register_fields(t, rd64(t) + reg * 24, 0, 0, 16, word, gx!(-32400));
        0
    }
}

/// 0x31ae4: `(regs)`: prints the saved general registers, two to a line, each with its name and value.
#[inline(never)]
#[unsafe(export_name = "rb_fn_31ae4")]
#[unsafe(link_section = ".text.fn_31ae4")]
pub unsafe extern "C" fn print_saved_registers(regs: u64) -> u64 {
    unsafe {
        let names = 0x55490 + gx!(-32408);
        let mut n = 0u64;
        let mut ret = 0;
        while n < 16 {
            let e = rd64(regs) + (n << 4);
            ret = names::console_printf(txt!(8064), n * 2, rd64(names + (n << 4)), rd64(e), n * 2 + 1, rd64(names + (n << 4) + 8), rd64(e + 8));
            n += 1;
        }
        ret
    }
}

/// 0x334f0: `(name)`: the index of the first name in the monitor's table of 8-byte string pointers that equals `name` ignoring case, or -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_334f0")]
#[unsafe(link_section = ".text.fn_334f0")]
pub unsafe extern "C" fn find_name_index(name: *const u8) -> i64 {
    unsafe {
        let tbl = gx!(-32432);
        let count = rd32(tbl + 21640) as i32;
        let mut i = 0i32;
        while i < count {
            let mut p = rd64(tbl + 21384 + ((i as u64) << 3));
            let mut s = name;
            loop {
                let a = *s as u32;
                s = s.add(1);
                let b = (rd32(p & !3) << ((p & 3) << 3)) >> 24;
                p += 1;
                if a == 0 && b == 0 {
                    return i as i64;
                }
                let fa = if a > 0x60 && a < 0x7b { a - 0x20 } else { a };
                let fb = if b > 0x60 && b < 0x7b { b - 0x20 } else { b };
                if fa != fb || a == 0 {
                    break;
                }
            }
            i += 1;
        }
        -1
    }
}

/// 0x3402c: `(ctx, skip)`: runs the (operator, operand) entries at the cursor in `ctx`+0x428 up to the zero operator: 1 to 6 repeat, loop, branch or time
/// the entries that follow, any other calls the handler it selects. With `skip` set entries are only stepped over; -1 on an aborted entry.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3402c")]
#[unsafe(link_section = ".text.fn_3402c")]
pub unsafe extern "C" fn run_command_list(ctx: u64, skip: u64) -> i64 {
    macro_rules! step { ($f:expr) => { if run_command_list(ctx, $f) < 0 { return -1; } }; }
    unsafe {
        if names::poll_link(ctx + 0x4b8) != 0 {
            return -1;
        }
        let cur = (ctx + 0x428) as *mut u64;
        let mut e = core::ptr::read_volatile(cur);
        core::ptr::write_volatile(cur, e + 16);
        let mut op = rd64(e);
        while op != 0 {
            let after = e + 16;
            match op {
                3 | 4 => {
                    loop {
                        step!(skip);
                        if names::pop_word(ctx) == 0 {
                            break;
                        }
                        if op == 4 {
                            let saved = core::ptr::read_volatile(cur);
                            step!(1);
                            step!(0);
                            core::ptr::write_volatile(cur, saved);
                        }
                        step!(0);
                        core::ptr::write_volatile(cur, after);
                    }
                    step!(1);
                    if op == 4 {
                        step!(1);
                    }
                }
                5 => {
                    step!(0);
                    let v = names::pop_word(ctx);
                    step!((v == 0) as u64);
                }
                2 => {
                    if skip == 0 {
                        loop {
                            step!(0);
                            core::ptr::write_volatile(cur, after);
                        }
                    }
                }
                6 => {
                    let t0 = if skip == 0 { names::usec_now() } else { 0 };
                    step!((skip != 0) as u64);
                    if skip == 0 {
                        let d = names::usec_now().wrapping_sub(t0);
                        if d < 1000 {
                            names::console_printf(g!(-32328) + 32728, d);
                        } else if d < 1_000_000 {
                            names::console_printf(g!(-32328) + 32752, d / 1000, d % 1000);
                        } else {
                            names::console_printf(g!(-32320) + 16, d / 1_000_000, d % 1_000_000);
                        }
                    }
                }
                1 => {
                    let mut n = names::pop_word(ctx);
                    let saved = core::ptr::read_volatile(cur);
                    loop {
                        step!(skip);
                        if skip != 0 || n <= 1 {
                            break;
                        }
                        core::ptr::write_volatile(cur, saved);
                        n -= 1;
                    }
                }
                _ => {
                    if skip == 0 {
                        let h: unsafe extern "C" fn(u64, u64) = core::mem::transmute(names::uncached_if_asid1(rd64(e)));
                        h(ctx, rd64(e + 8));
                    }
                }
            }
            e = core::ptr::read_volatile(cur);
            core::ptr::write_volatile(cur, e + 16);
            op = rd64(e);
        }
        0
    }
}

/// 0x36fa4: `(hook)`: finds the kernel's debug function table by symbol and stores `hook` at offset 0x48 of it, or prints that the table is missing.
#[inline(never)]
#[unsafe(export_name = "rb_fn_36fa4")]
#[unsafe(link_section = ".text.ovf.fn_36fa4")]
pub unsafe extern "C" fn find_debug_table(hook: u64) -> u64 {
    unsafe {
        let mut q = [gx!(-31200) + 19088, 0u64, 0, hook];
        let r = names::look_up_symbol(q.as_mut_ptr() as u64);
        if r == -1 {
            return names::console_printf(gx!(-31200) + 19104);
        }
        wr64(rd64(core::ptr::read_volatile(&q[1])) + 72, core::ptr::read_volatile(&q[3]));
        r as u64
    }
}

/// 0x37fb0: `(text)`: calls the string output entry (offset 40) of the console descriptor the FP register file holds.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37fb0")]
#[unsafe(link_section = ".text.fn_37fb0")]
pub unsafe extern "C" fn write_console_string(text: u64) -> u64 {
    unsafe {
        let entry: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(rd64(names::get_f3() + 40));
        entry(text)
    }
}



/// 0x2614c: `(args)`: pops two words, runs a vector transaction with code 0 (0x25ea0, the second word first, then the first) and prints the data it read as
/// `RdData`. Gives the transaction's failure, else what the print gives.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2614c")]
#[unsafe(link_section = ".text.fn_2614c")]
pub unsafe extern "C" fn vector_read_command(args: u64) -> u64 {
    unsafe {
        let mut t = [0u64; 2];
        t[1] = names::pop_word(args);
        let id = names::pop_word(args);
        let r = names::run_vector_transaction(id, core::ptr::read_volatile(&t[1]), 0, t.as_mut_ptr() as u64);
        if r != 0 {
            return r;
        }
        let d = rd64(t.as_ptr() as u64);
        names::console_printf(g!(-32552) + 12600, d)
    }
}

/// 0x261ac: `(args)`: pops one word and prints it with the `%P` format. Gives the print's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_261ac")]
#[unsafe(link_section = ".text.fn_261ac")]
pub unsafe extern "C" fn print_popped_word(args: u64) -> u64 {
    unsafe {
        let w = names::pop_word(args);
        names::console_printf(g!(-32552) + 12264, w)
    }
}



/// 0x34440: `(msg, scan, ctx)`: reports a command line error. A token at the scanner's cursor (+8) that names a record prints that record's text (+16); otherwise it pads
/// with spaces to the prompt width (`ctx`+0x4b4), then up to the cursor span (+8 to +16), and prints `msg`, or a fixed text when the scanner's flag byte (+28) is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_34440")]
#[unsafe(link_section = ".text.fn_34440")]
pub unsafe extern "C" fn report_command_error(msg: u64, scan: u64, ctx: u64) {
    unsafe {
        let rec = names::find_record_by_name(rd64(scan + 8));
        let (fmt, arg) = if rec != 0 {
            (32520, rd64(rec + 16))
        } else {
            let mut i = 0;
            while (i as i32) < rd32(ctx + 0x4b4) as i32 {
                names::write_console_char(0x20);
                i += 1;
            }
            let mut p = rd64(scan + 8);
            while p < rd64(scan + 16) {
                names::write_console_char(0x20);
                p += 1;
            }
            (32576, if rd8(scan + 28) != 0 { gx!(-32328) + 32552 } else { msg })
        };
        names::console_printf(gx!(-32328) + fmt, arg);
    }
}



/// Appends one token to the list the parser builds.
#[inline(always)]
unsafe fn tk(ctx: u64, text: u64, value: u64) {
    unsafe { names::append_token(ctx, text, value) };
}

/// A word of one of the parser's tables: `base` is the tables' base plus 0x50000 or 0x60000 and `OFF` the table's offset from it. The displacement stays in the load, as in SGI's code,
/// so the compiler does not keep each table's address in a register of its own.
#[inline(always)]
unsafe fn yy<const OFF: i64>(base: u64, i: i64) -> i32 {
    unsafe {
        let v: i32;
        asm!("# leasm: swap", "lw {v}, {off}({a})", v = out(reg) v, a = in(reg) base.wrapping_add((i as u64) << 2), off = const OFF, options(readonly, nostack, preserves_flags));
        v
    }
}

/// 0x34520: `(scan, ctx, flag)`: a table-driven LALR(1) parser of the command line `scan` that appends the tokens of the expression it reads to the list in `ctx`. Gives 0 for an
/// accepted line and 1 after reporting a syntax error (0x34440) or for a line it cannot recover. The state and value stacks hold 20 entries (a deeper line reports an error); each value
/// is four doublewords, the scanner's output. A rule's action (the 344 cases of a `match`; SGI's jump table behind it is not read) appends the token its rule names; a few look names up.
#[inline(never)]
#[unsafe(export_name = "rb_fn_34520")]
#[unsafe(link_section = ".text.fn_34520")]
pub unsafe extern "C" fn parse_command_line(scan: u64, ctx: u64, _flag: u64) -> u64 {
    unsafe {
        const PACT: i64 = -0x6f00;
        const YACT: i64 = 0x7660;
        const YCHK: i64 = -0x54d0;
        const DEF: i64 = -0x4a20;
        const RLEN: i64 = -0x5c58;
        const LHS: i64 = -0x63e0;
        const PGO: i64 = -0x6450;
        const EXCA: i64 = 0x7648;
        const NI: u64 = 30184;
        const RR: u64 = 30216;
        const NAMES: u64 = 30248;
        #[cfg(target_endian = "big")]
        let gpv: u64;
        #[cfg(target_endian = "big")]
        asm!("move {}, $gp", out(reg) gpv, options(pure, nomem, nostack));
        let b5 = g!(-32312) + 0x50000;
        let b6 = g!(-32312) + 0x60000;
        let mut lex = MaybeUninit::<[u64; 4]>::uninit();
        let mut yyval = MaybeUninit::<[u64; 4]>::uninit();
        let mut states = MaybeUninit::<[i32; 20]>::uninit();
        let mut vals = MaybeUninit::<[[u64; 4]; 20]>::uninit();
        let lex_a = lex.as_mut_ptr() as u64;
        let yv = yyval.as_mut_ptr() as u64;
        let sbase = states.as_mut_ptr() as u64;
        let vbase = vals.as_mut_ptr() as u64;
        let mut s1 = sbase.wrapping_sub(4);
        let mut s4 = vbase.wrapping_sub(32);
        let mut errflag = 0i32;
        let mut look = -1i32;
        let mut state = 0i64;
        let t_ni = g!(-32304) + NI;
        let t_rr = g!(-32304) + RR;
        let t_names = g!(-32304) + NAMES;
        let mut symrec = MaybeUninit::<[u64; 2]>::uninit();
        let rec = symrec.as_mut_ptr() as u64;
        macro_rules! look {
            ($t:expr, $n:expr) => {
                names::lookup_register_name(ctx, $t, $n, 1)
            };
        }
        macro_rules! fail {
            ($m:expr) => {{
                names::report_command_error(g!(-32320) + $m, scan, ctx);
                return 1;
            }};
        }
        macro_rules! pick {
            ($n:expr, $a:expr, $b:expr, $c:expr) => {{
                let r = look!(t_ni, $n);
                if r != 0 {
                    ($a, r)
                } else {
                    let r = look!(t_names, $n);
                    if r != 0 {
                        ($b, r)
                    } else {
                        let r = look!(t_rr, $n);
                        if r == 0 {
                            fail!(112);
                        }
                        ($c, r)
                    }
                }
            }};
        }
        loop {
            // push
            s1 = s1.wrapping_add(4);
            if s1 >= sbase + 80 {
                report_command_error(g!(-32320) + 72, scan, ctx);
                return 1;
            }
            wr32(s1, state as u32);
            let a7 = s4.wrapping_add(32);
            for i in 0..4 {
                wr64(a7 + 8 * i, rd64(yv + 8 * i));
            }
            s4 = a7;
            loop {
                let pact = yy::<PACT>(b6, state);
                if pact > -10000000 {
                    if look < 0 {
                        let k = names::scan_command_word(lex_a, scan);
                        look = if k < 0 { 0 } else { k as i32 };
                    }
                    let n = pact.wrapping_add(look);
                    if n >= 0 && n < 0x6a7 {
                        let ns = yy::<YACT>(b5, n as i64);
                        if yy::<YCHK>(b6, ns as i64) == look {
                            look = -1;
                            for i in 0..4 {
                                wr64(yv + 8 * i, rd64(lex_a + 8 * i));
                            }
                            if errflag > 0 {
                                errflag -= 1;
                            }
                            state = ns as i64;
                            break;
                        }
                    }
                }
                let mut rule = yy::<DEF>(b6, state) as i64;
                if rule == -2 {
                    if look < 0 {
                        let k = names::scan_command_word(lex_a, scan);
                        look = if k < 0 { 0 } else { k as i32 };
                    }
                    let mut x = b5 + EXCA as u64;
                    while !(rd32(x) as i32 == -1 && rd32(x + 4) as i32 == state as i32) {
                        x += 8;
                    }
                    loop {
                        x += 8;
                        let t = rd32(x) as i32;
                        if t < 0 || t == look {
                            break;
                        }
                    }
                    rule = rd32(x + 4) as i32 as i64;
                    if rule < 0 {
                        return 0;
                    }
                }
                if rule == 0 {
                    match errflag {
                        0 => {
                            report_command_error(g!(-32320) + 96, scan, ctx);
                        }
                        1 | 2 => {}
                        _ => {
                            if look == 0 {
                                return 1;
                            }
                            look = -1;
                            continue;
                        }
                    }
                    errflag = 3;
                    loop {
                        if s1 < sbase {
                            return 1;
                        }
                        let a = yy::<PACT>(b6, rd32(s1) as i32 as i64);
                        let n = a.wrapping_add(0x100);
                        if n >= 0 && a < 0x5a7 {
                            let ns = yy::<YACT>(b5, n as i64);
                            if yy::<YCHK>(b6, ns as i64) == 0x100 {
                                state = ns as i64;
                                break;
                            }
                        }
                        s1 = s1.wrapping_sub(4);
                        s4 = s4.wrapping_sub(32);
                    }
                    break;
                }
                // reduce
                let w = yy::<RLEN>(b6, rule);
                let n = (w >> 1) as i64 as u64;
                let lhs = yy::<LHS>(b6, rule) as i64;
                let pg = yy::<PGO>(b6, lhs);
                s4 = a7.wrapping_sub(n << 5);
                for i in 0..4 {
                    wr64(yv + 8 * i, rd64(s4 + 32 + 8 * i));
                }
                s1 = s1.wrapping_sub(n << 2);
                let g1 = (rd32(s1) as i32).wrapping_add(pg);
                let mut ns = 0i32;
                if g1 < 0x6a6 {
                    ns = yy::<YACT>(b5, g1 as i64 + 1);
                    if yy::<YCHK>(b6, ns as i64) != lhs.wrapping_neg() as i32 {
                        ns = yy::<YACT>(b5, pg as i64);
                    }
                } else {
                    ns = yy::<YACT>(b5, pg as i64);
                }
                state = ns as i64;
                if w & 1 != 0 && (rule as u64) < 344 {
                    'act: {
                        let (slot, val) = match rule {
                2 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                7 => (-31552, 16),
                8 => (-31552, 10),
                9 => (-31552, 8),
                10 => (-31552, 2),
                11 => (-32112, -1i64 as u64),
                12 => (-32112, rd64(a7)),
                17 => (-31576, 0),
                18 => (-31600, 1),
                19 => (-31600, 0),
                20 => (-32176, 2),
                21 => (-32176, 1),
                22 => (-31640, 258),
                23 => (-31640, 257),
                24 => (-31640, 514),
                25 => (-31640, 513),
                26 => (-31640, 1026),
                27 => (-31640, 1025),
                28 => (-31640, 2050),
                29 => (-31640, 2049),
                30 => (-31640, 2),
                31 => (-31640, 1),
                32 => (-32192, 259),
                33 => (-32192, 258),
                34 => (-32192, 257),
                35 => (-32192, 515),
                36 => (-32192, 514),
                37 => (-32192, 513),
                38 => (-32192, 1027),
                39 => (-32192, 1026),
                40 => (-32192, 1025),
                41 => (-32192, 2051),
                42 => (-32192, 2050),
                43 => (-32192, 2049),
                44 => (-31656, 0),
                45 => (-31944, 0),
                47 => (-32160, -1i64 as u64),
                48 => (-31672, 0),
                49 => (-32216, 0),
                50 => (-31688, 0),
                51 => (-32160, rd64(a7.wrapping_sub(64))),
                52 => (-31944, 0),
                55 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                56 => {
                    tk(ctx, 2, 0);
                    break 'act;
                }
                57 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                58 => {
                    tk(ctx, 3, 0);
                    break 'act;
                }
                59..=60 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                61 => {
                    tk(ctx, 4, 0);
                    break 'act;
                }
                62..=64 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                65 => {
                    tk(ctx, 5, 0);
                    break 'act;
                }
                66..=67 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                68 => (-31992, 0),
                69 => (-31456, 0),
                70 => {
                    tk(ctx, 6, 0);
                    break 'act;
                }
                71 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                72 => (-32016, 3),
                73 => (-32016, 2),
                74 => (-32016, 1),
                75 => (-32208, 3),
                76 => (-32208, 2),
                77 => (-32208, 1),
                78 => (-31680, 5),
                79 => (-31680, 4),
                80 => (-31680, 3),
                81 => (-31680, 2),
                82 => (-31680, 1),
                83 => (-31776, 0),
                84 => (-31240, 0),
                85 => (-31792, 2),
                86 => (-31792, 1),
                87 => (-32224, 1),
                88 => (-32224, 0),
                89 => (-32224, 1),
                90 => (-32224, 0),
                91 => (-31256, 0),
                92 => (-31808, 1),
                93 => (-31808, 0),
                94 => (-31272, 0),
                95 => (-31824, 1),
                96 => (-31824, 0),
                97 => (-31288, 1),
                98 => (-31288, 0),
                99 => (-31840, 1),
                100 => (-31840, 0),
                101 => (-31304, 1),
                102 => (-31304, 0),
                103 => (-31856, 1),
                104 => (-31856, 0),
                105 => (-31320, 0),
                106 => (-31872, 0),
                107 => (-31336, 0),
                108 => (-31888, 0),
                109 => (-31352, 0),
                110 => (-31904, 0),
                111 => (-31368, 0),
                112 => (-31920, 0),
                113 => (-31384, 0),
                114 => (-31936, 0),
                115 => (-31400, 4),
                116 => (-31400, 3),
                117 => (-31960, 0),
                118 => (-31424, 0),
                119 => (-31984, 0),
                120 => (-31448, 0),
                121 => (-32008, 0),
                122 => (-32008, 1),
                123 => (-32008, 2),
                124 => (-31472, 5),
                125 => (-31472, 4),
                126 => (-31472, 1),
                127 => (-31472, 0),
                128 => (-31472, 3),
                129 => (-31472, 2),
                130 => (-32032, 0),
                131 => (-31496, 0),
                132 => (-32056, 0),
                133 => (-31520, 0),
                134 => (-32080, 0),
                135 => (-31544, 0),
                136 => (-32104, 1),
                137 => (-32104, 0),
                138 => (-31568, 2),
                139 => (-31568, 1),
                140 => (-31568, 0),
                141 => (-32128, 0),
                142 => (-31592, 2),
                143 => (-31592, 0),
                144 => (-32152, 0),
                145 => (-31616, 0),
                146 => (-32168, 0),
                147 => (-31632, 0),
                148 => (-32184, 0),
                149 => (-31648, 0),
                150 => (-32200, 0),
                151 => (-32232, 0),
                152 => (-31704, 3),
                153 => (-31704, 2),
                154 => (-31704, 1),
                155 => (-31704, 0),
                156 => (-32248, 2),
                157 => (-32248, 1),
                158 => (-31720, 1),
                159 => (-31720, 0),
                160 => (-32264, 1),
                161 => (-32264, 0),
                162 => (-31736, 2),
                163 => (-31736, 0),
                164 => (-31664, g!(-30744)),
                165 => (-32280, 0),
                166 => (-31664, g!(-30744)),
                167 => (-32280, 1),
                168 => (-31664, g!(-30744)),
                169 => (-32280, 2),
                170 => (-31752, 1),
                171 => (-31752, 0),
                172 => (-32296, 1),
                173 => (-32296, 0),
                174 => (-31768, 1),
                175 => (-31768, 0),
                176 => (-31232, 1),
                177 => (-31232, 0),
                178 => (-31784, 3),
                179 => (-31784, 2),
                180 => (-31784, 1),
                181 => (-31248, 2),
                182 => (-31248, 1),
                183 => (-31264, 2),
                184 => (-31264, 0),
                185 => (-31816, 1),
                186 => (-31816, 0),
                187 => (-31296, 0),
                188 => (-31280, 0),
                189 => (-31280, 1),
                190 => (-31832, 0),
                191 => (-31832, 1),
                192 => (-31800, 0),
                193 => (-31864, 2),
                194 => (-31864, 1),
                195 => (-31864, 0),
                196 => (-31328, 2),
                197 => (-31328, 1),
                198 => (-31880, 0),
                199 => (-31880, 1),
                200 => (-31848, 1),
                201 => (-31848, 0),
                202 => (-31312, 1),
                203 => (-31312, 0),
                204 => (-31344, 1),
                205 => (-31344, 0),
                206 => (-31376, 2),
                207 => (-31376, 0),
                208 => (-31896, 0),
                209 => (-31360, 0),
                210 => (-31360, 1),
                211 => (-31912, 1),
                212 => (-31928, 0),
                213 => (-31912, 0),
                214 => (-31392, 1),
                215 => (-31392, 0),
                216 => (-31952, 0),
                217 => (-31416, 0),
                218 => (-31976, 0),
                219 => (-31976, 1),
                220 => (-31976, 2),
                221 => (-31976, 3),
                222 => (-31440, 2),
                223 => (-31440, 1),
                224 => (-32000, 3),
                225 => (-32000, 2),
                226 => (-32000, 1),
                227 => (-32000, 0),
                228 => (-31464, 1),
                229 => (-31464, 0),
                230 => (-32024, 1),
                231 => (-32024, 0),
                232 => (-31488, 1),
                233 => (-31488, 0),
                234 => (-32048, 0),
                235 => (-31512, 4),
                236 => (-31512, 0),
                237 => (-32072, 0),
                238 => (-31512, 5),
                239 => (-31512, 1),
                240 => (-32072, 1),
                241 => (-31536, 7),
                242 => (-31536, 6),
                243 => (-31536, 3),
                244 => (-31536, 2),
                245 => (-32096, 6),
                246 => (-32096, 2),
                247 => (-31560, 6),
                248 => (-31560, 4),
                249 => (-31560, 2),
                250 => (-31560, 0),
                251 => (-32120, 7),
                252 => (-32120, 6),
                253 => (-32120, 4),
                254 => (-32120, 3),
                255 => (-32120, 2),
                256 => (-32120, 0),
                257 => (-31584, 0),
                258 => (-32144, 0),
                259 => (-32144, 1),
                260 => (-32144, 2),
                261 => (-31608, 128),
                262 => (-31608, 129),
                263 => (-31608, 130),
                264 => (-31608, 131),
                265 => (-31608, 132),
                266 => (-31608, 112),
                267 => (-31608, 113),
                268 => (-31608, 114),
                269 => (-31608, 115),
                270 => (-31608, 116),
                271 => (-31608, 96),
                272 => (-31608, 97),
                273 => (-31608, 98),
                274 => (-31608, 99),
                275 => (-31608, 80),
                276 => (-31608, 81),
                277 => (-31608, 82),
                278 => (-31608, 83),
                279 => (-31608, 64),
                280 => (-31608, 65),
                281 => (-31608, 66),
                282 => (-31608, 67),
                283 => (-31608, 68),
                285..=286 => (-31664, rd64(a7)),
                287 => (-31408, 0),
                288 => (-31624, 0),
                291 => (-31480, 144),
                292 => (-31480, 146),
                293 => (-31480, 148),
                294 => (-31480, 150),
                295 => (-31480, 168),
                296 => (-31480, 0),
                297 => (-31480, -1i64 as u64),
                298 => (-32040, 0),
                299 => (-31504, 0),
                300 => (-32064, 0),
                301 => (-31528, 0),
                302 => (-31528, 1),
                303 => (-31528, 2),
                304 => (-31528, 3),
                307 => (-31664, rd64(a7)),
                310 => (-32088, 0x10000 | rd64(a7.wrapping_sub(32))),
                311 => (-32088, 65641),
                312..=316 => (-32088, 0x10000 | rd64(a7.wrapping_sub(32))),
                317 => (-32088, 65646),
                319..=336 => (-32088, rd64(a7.wrapping_sub(32))),
                343 => (-31664, rd64(a7)),
                13 => {
                    let n = a7.wrapping_sub(32);
                    let k = names::find_name_index(n);
                    if k >= 0 { (-32136, k as u64 | 0x100) } else { pick!(n, -31696, -31744, -31728) }
                }
                14 => {
                    let n = a7.wrapping_sub(32);
                    pick!(n, -32240, -32288, -32272)
                }
                15 => {
                    let k = names::find_name_index(a7);
                    if k >= 0 {
                        (-32136, k as u64)
                    } else {
                        let r = look!(t_ni, a7);
                        if r != 0 {
                            (-31712, r)
                        } else {
                            let r = look!(t_names, a7);
                            if r != 0 {
                                (-31760, r)
                            } else {
                                if look!(t_rr, a7) == 0 {
                                    fail!(112);
                                }
                                fail!(136);
                            }
                        }
                    }
                }
                16 => {
                    let r = look!(t_ni, a7);
                    if r != 0 {
                        (-32256, r)
                    } else {
                        let r = look!(t_names, a7);
                        if r == 0 {
                            fail!(112);
                        }
                        (-31224, r)
                    }
                }
                46 | 53 => {
                    let k = names::find_name_index(a7.wrapping_sub(if rule == 46 { 32 } else { 64 }));
                    if k < 0 {
                        fail!(112);
                    }
                    (-31968, k as u64)
                }
                54 => {
                    if rd64(a7) == 0 {
                        fail!(176);
                    }
                    tk(ctx, 1, 0);
                    break 'act;
                }
                289 => {
                    wr64(rec, a7);
                    let v = names::lookup_register_name(ctx, t_ni, a7, 0);
                    wr64(yv + 8, v);
                    if v != 0 {
                        wr64(yv, t_ni);
                        (-31664, g!(-30576) | rd64(v + 8))
                    } else {
                        let v = names::lookup_register_name(ctx, t_names, a7, 0);
                        wr64(yv + 8, v);
                        if v != 0 {
                            wr64(yv, t_ni);
                            (-31664, (-55i64 as u64) << 57 | rd64(v + 8))
                        } else {
                            let k = names::find_name_index(a7);
                            if k >= 0 {
                                (-31432, k as u64)
                            } else {
                                if names::look_up_symbol(rec) < 0 {
                                    fail!(200);
                                }
                                (-31664, rd64(rec + 8))
                            }
                        }
                    }
                }
                308 => {
                    let r = names::register_offset_by_name(ctx, a7, 1);
                    if r == -1 {
                        return 1;
                    }
                    (-31664, r as u64)
                }
                337 => {
                    names::queue_string_pushes(ctx, a7);
                    break 'act;
                }
                338 => {
                    names::queue_string_pushes(ctx, a7 + 8);
                    break 'act;
                }
                339 => {
                    names::format_string(yv, g!(-32320) + 232, a7.wrapping_sub(160), rd64(a7.wrapping_sub(96)), rd64(a7.wrapping_sub(32)));
                    break 'act;
                }
                340 => {
                    names::format_string(yv, g!(-32320) + 248, a7.wrapping_sub(96), rd64(a7.wrapping_sub(32)));
                    break 'act;
                }
                341 => {
                    names::copy_cstr(yv, a7);
                    break 'act;
                }
                342 => {
                    let r = names::find_record_base(rd32(a7 + 4) as i32 as i64 as u64);
                    names::queue_string_pushes(ctx, rd64(r));
                    break 'act;
                }
                _ => break 'act,
                        };
                        asm!("");
                        #[cfg(target_endian = "big")]
                        tk(ctx, rd64(gpv.wrapping_add(slot as u64)), val);
                        #[cfg(target_endian = "little")]
                        tk(ctx, gp_entry(slot as i64), val);
                    }
                }
                break;
            }
        }
    }
}

/// A signed divide as SGI's code does it: the compiler turns a constant divisor into a multiply chain twice the size.
#[inline(always)]
fn div_mod(n: i32, d: i32) -> (i32, i32) {
    let (q, r);
    unsafe { core::arch::asm!("div $zero, {n}, {d}", "mflo {q}", "mfhi {r}", n = in(reg) n, d = in(reg) d, q = out(reg) q, r = out(reg) r, options(pure, nomem, nostack)) };
    (q, r)
}

/// 0x36db4: `(code, buf)`: writes the code's label into `buf`: nothing (an empty string) for 0xfd and 0xf1, else the PROM's prefix text followed by the code as three decimal digits.
#[inline(never)]
#[unsafe(export_name = "rb_fn_36db4")]
#[unsafe(link_section = ".text.fn_36db4")]
pub unsafe extern "C" fn format_code_label(code: u64, buf: u64) {
    unsafe {
        if code == 0xfd || code == 0xf1 {
            wr8(buf, 0);
            return;
        }
        let mut src = gx!(-31216) + 13024;
        let mut dst = buf;
        loop {
            let c = rd8(src);
            if c == 0 {
                break;
            }
            wr8(dst, c);
            dst += 1;
            src += 1;
        }
        let n = code as i32;
        wr8(dst + 3, 0);
        let (q100, _) = div_mod(n, 100);
        wr8(dst, q100 as u8 + b'0');
        let (q10, r10) = div_mod(n, 10);
        wr8(dst + 2, r10 as u8 + b'0');
        wr8(dst + 1, div_mod(q10, 10).1 as u8 + b'0');
    }
}

/// 0x36e8c: `(rec)`: looks a symbol up with 0x33070, in the kernel's table that the local node's page names (pointers at +0x30 and +0x38, count at +0x2c of the block at +0xd0) when
/// bit 13 of the word 0x3f80 gives is set and the block exists, else in the PROM's own; a first answer of -1 falls back to the PROM's table.
#[inline(never)]
#[unsafe(export_name = "rb_fn_36e8c")]
#[unsafe(link_section = ".text.fn_36e8c")]
pub unsafe extern "C" fn look_up_symbol(rec: u64) -> i64 {
    unsafe {
        fn page(n: u64) -> u64 {
            (0x9600_0000_0000_0000u64.wrapping_add(n << 32)) | 0x2000
        }
        if names::get_f0() & 0x2000 != 0 && rd64(page(names::node_number_5ac1c()) + 0xd0) != 0 && rd64(rd64(page(names::node_number_5ac1c()) + 0xd0) + 0x30) != 0 {
            let n1 = names::node_number_5ac1c();
            let n2 = names::node_number_5ac1c();
            let n3 = names::node_number_5ac1c();
            let c = rd32(rd64(page(n3) + 0xd0) + 0x2c) as i32 as i64 as u64;
            let p2 = rd64(page(n2) + 0xd0);
            let p1 = rd64(page(n1) + 0xd0);
            let end = rd64(p2 + 0x38);
            let start = rd64(p1 + 0x30);
            let r = names::unsupported_d_33070(rec, start, end, c);
            if r != -1 {
                return r;
            }
        }
        let t = gx!(-31208);
        let c = rd32(t + 23232) as i32 as i64 as u64;
        names::unsupported_d_33070(rec, t + 23200, t + 23216, c)
    }
}

/// 0x36ffc: `(sel, rec)`: the address of a register block in the Hub's local space: processor `sel` (node `sel`>>1, slot `sel`&1) when below 0x80, else the local node's slot kept
/// in the doubleword the global table points to. Prints it, stores it at `rec`+0x20 and sets bit 14 of the word 0x3f80 gives.
#[inline(never)]
#[unsafe(export_name = "rb_fn_36ffc")]
#[unsafe(link_section = ".text.fn_36ffc")]
pub unsafe extern "C" fn use_alternate_register_set(sel: u64, rec: u64) {
    unsafe {
        let (node, slot) = if sel < 0x80 { (sel >> 1, sel & 1) } else { (names::node_number_5ac1c(), rd64(gx!(-30912))) };
        let reg = 0x9600_0000_0000_0000u64.wrapping_add(node << 32) | (0x11400 + (slot << 9)) & 0xff_ffff_ffff;
        names::console_printf(gx!(-31200) + 19048, reg);
        wr64(rec + 0x20, reg);
        names::set_f0(names::get_f0() | 0x4000);
    }
}

/// 0x37e54: `(ctx, text, width)`: parses the command line `text` into the token list in `ctx` (0x34520) with `width` as the prompt width. A full list (64 entries) is an error
/// (0x34440); else the list is run from its start (0x3402c).
#[inline(never)]
#[unsafe(export_name = "rb_fn_37e54")]
#[unsafe(link_section = ".text.ovf.fn_37e54")]
pub unsafe extern "C" fn parse_and_run_command(ctx: u64, text: u64, width: u64) {
    unsafe {
        wr64(ctx + 24, 0);
        wr64(ctx + 16, 0);
        wr32(ctx + 0x420, 0);
        let mut scan = MaybeUninit::<[u64; 4]>::uninit();
        let s = scan.as_mut_ptr() as u64;
        names::init_scanner(s, text);
        wr32(ctx + 0x4b4, width as u32);
        wr32(ctx + 0x4b0, 0);
        if names::parse_command_line(s, ctx, 0) != 0 {
            return;
        }
        if rd32(ctx + 0x420) == 0x40 {
            names::report_command_error(gx!(-31200) + 48, s, ctx);
        } else {
            wr64(ctx + 0x428, ctx + 0x20);
            names::run_command_list(ctx, 0);
        }
    }
}



/// 0x325e8: `(dev, count)`: pops `count` 32-byte strings (0x32560, one buffer each, at most four fit) and writes them to the console last popped first.
#[inline(never)]
#[unsafe(export_name = "rb_fn_325e8")]
#[unsafe(link_section = ".text.fn_325e8")]
pub unsafe extern "C" fn print_popped_strings(dev: u64, count: u64) {
    unsafe {
        let mut bufs = MaybeUninit::<[u8; 96]>::uninit();
        let base = bufs.as_mut_ptr() as u64;
        let mut keep = [0u64; 2];
        core::ptr::write_volatile(&mut keep[1], count);
        if count == 0 {
            return;
        }
        core::ptr::write_volatile(&mut keep[0], count << 5);
        let end = base + (count << 5);
        let mut p = base;
        loop {
            names::pop_bytes_to_buffer(dev, p);
            p += 32;
            if p == end {
                break;
            }
        }
        let mut p = opaque((base + core::ptr::read_volatile(&keep[0]) - 32) as *const u8) as u64;
        let stop = opaque((base - 32) as *const u8) as u64;
        loop {
            names::write_console_string(p);
            p -= 32;
            if p == stop {
                break;
            }
        }
    }
}

/// 0x25a40: `(dev, argc)`: the node-ID command. Pops the target node (with two arguments) and the new ID (with one or more), warns it is risky, then with one argument
/// sets the local node's port field to the ID (0x4d320) and otherwise rewrites bits 15:8 of the register 0x600000 on the target through the vector transaction.
#[inline(never)]
#[unsafe(export_name = "rb_fn_25a40")]
#[unsafe(link_section = ".text.ovf.fn_25a40")]
pub unsafe extern "C" fn node_id_command(dev: u64, argc: u64) {
    unsafe {
        let mut id = dev;
        let mut target = 0;
        if argc >= 2 {
            target = names::pop_word(id);
            id = names::pop_word(id);
        } else if argc == 0 {
            id = 0;
        } else {
            id = names::pop_word(id);
        }
        names::console_printf(gx!(-32552) + 12648);
        if argc != 1 {
            names::console_printf(gx!(-32552) + 12768);
            let mut reg = MaybeUninit::<u64>::uninit();
            let p = reg.as_mut_ptr();
            if (names::run_vector_transaction(target, 0x60_0000, 0, p as u64) as i64) >= 0 {
                p.write((p.read_volatile() & gx!(-30592)) | (id << 8));
                names::run_vector_transaction(target, 0x60_0000, 1, p as u64);
            }
        } else {
            let n = names::node_number_5ac1c();
            names::console_printf(gx!(-32552) + 12704, n);
            names::set_port_field(id as i32 as i64 as u64);
        }
    }
}

/// 0x1c12c: `(config)`: asks for the secondary cache size in MB until the answer is one of 1, 2, 4, 8 and 16 (or the first answer matched the `0` text), reading from the
/// prompt with the size now in bits 18:16 of `config` shown as its default. An empty or failed read keeps `config`; else the answer, as 0 to 5, replaces those bits.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c12c")]
#[unsafe(link_section = ".text.fn_1c12c")]
pub unsafe extern "C" fn prompt_cache_size(config: u64) -> u64 {
    unsafe {
        let shown = rd64(g!(-32704) + ((config as u32 >> 16) as u64 & 7) * 8 + 0x5cfd0);
        let mut buf = MaybeUninit::<[u8; 8]>::uninit();
        let b = buf.as_mut_ptr() as *const u8;
        let mut size = -1i64;
        loop {
            names::console_printf(gx!(-32744) + 13376, gx!(-32744) + 13392, shown);
            if names::read_console_line(b as u64, 8) == 0 || names::string_length(b as u64) == 0 {
                return config;
            }
            if names::str_compare_unbounded((b as u64), gx!(-32744) + 7680) == 0 {
                size = 0;
            }
            // 1, 2, 4, 8 and 16 map to 1 to 5 through a table of nibbles indexed by the low four bits.
            let v = names::parse_decimal((b as u64)) as i64 as u64;
            if v.wrapping_sub(1) <= 15 && v & v.wrapping_sub(1) == 0 {
                size = ((0x4_0003_0215u64 >> ((v & 15) * 4)) & 15) as i64;
                break;
            }
            if size != -1 {
                break;
            }
            names::console_printf(gx!(-32744) + 13416);
        }
        ((size as u32) << 16) as i32 as i64 as u64 | (config & !0x7_0000)
    }
}

/// 0x1485c: `(args, argc)`: pops an address and (with two or more arguments) a byte count before it, default 1, and walks the 128-byte lines from the address rounded down
/// to the line, the count rounded up. A run of lines whose two directory words are the same is printed once (0x147c8) with its first address and last words; the link is polled
/// before each line and a pending one stops the walk. Bit 28 of the register at 0x1a00018 on the address's node picks the premium layout.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1485c")]
#[unsafe(link_section = ".text.fn_1485c")]
pub unsafe extern "C" fn scan_directory_runs(args: u64, argc: u64) {
    unsafe {
        let len = if argc > 1 { names::pop_word(args) } else { 1 };
        let addr = names::pop_word(args);
        let first = addr & !0x7f;
        let premium = rd64(0x9200_0000_01A0_0018u64.wrapping_add(addr & (0xFFu64 << 32))) & 0x1000_0000 != 0;
        let end = first.wrapping_add(len.wrapping_add(0x7f) & !0x7f);
        let mut prev = MaybeUninit::<[u64; 2]>::uninit();
        let pp = prev.as_mut_ptr() as *mut u64;
        let mut run = first;
        let mut cur = first;
        while cur < end && names::poll_link(args + 0x4b8) == 0 {
            cur = opaque(cur as *const u8) as u64;
            let w0 = rd64(dir_word(cur, false));
            let w1 = rd64(dir_word(cur, true));
            if first < cur && (w0 != pp.read_volatile() || w1 != pp.add(1).read_volatile()) {
                names::print_directory_line(premium as u64, run, pp.read_volatile(), pp.add(1).read_volatile());
                run = cur;
            }
            cur += 0x80;
            pp.write_volatile(w0);
            pp.add(1).write_volatile(w1);
        }
        names::print_directory_line(premium as u64, run, pp.read_volatile(), pp.add(1).read_volatile());
    }
}





/// 0x992c: `(dev, count, mode, node, slot, pci)`: parses `count` option strings popped from `dev` (0x32560), each a letter and its value: `M` and a mode letter (H 1, M 3, N 0, X 4) into `mode`, `N`
/// a NASID up to 255 into `node`, `S` a slot up to 12 into `slot` and `P` a PCI device up to 7 into `pci` (the last two only when their pointer is set). Gives 1, or 0 after printing which option was bad.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0992c")]
#[unsafe(link_section = ".text.fn_0992c")]
pub unsafe extern "C" fn parse_diag_options(dev: u64, count: u64, mode: *mut u32, node: *mut i16, slot: *mut u8, pci: *mut i32) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let b = buf.as_mut_ptr() as *mut u8;
        let arg = b.add(1);
        let mut end = 0u64;
        let t = opaque(B2 as *const u8) as u64;
        let mut i = 0;
        let bad = 'scan: {
            while i != count {
                names::pop_bytes_to_buffer(dev, b as u64);
                let (c0, c1) = (*b, *arg);
                match c0 | 0x20 {
                    b'm' => match c1 | 0x20 {
                        b'h' => *mode = 1,
                        b'm' => *mode = 3,
                        b'n' => *mode = 0,
                        b'x' => *mode = 4,
                        _ => {
                            break 'scan (18424, c1 as u64);
                        }
                    },
                    b'n' => {
                        let v = names::strtoul(arg as u64, (&raw mut end as u64), 0) as i16;
                        *node = v;
                        if (v == 0 && core::ptr::read_volatile(&end) == arg as u64) || v > 0xff {
                            break 'scan (18448, arg as u64);
                        }
                    }
                    b'p' => {
                        if !pci.is_null() {
                            let v = names::strtoul(arg as u64, (&raw mut end as u64), 0) as i32;
                            *pci = v;
                            if (v == 0 && core::ptr::read_volatile(&end) == arg as u64) || v > 7 {
                                break 'scan (18496, arg as u64);
                            }
                        }
                    }
                    b's' => {
                        if !slot.is_null() {
                            let v = names::strtoul(arg as u64, (&raw mut end as u64), 0) as u8;
                            *slot = v;
                            if (v == 0 && core::ptr::read_volatile(&end) == arg as u64) || v > 12 {
                                break 'scan (18472, arg as u64);
                            }
                        }
                    }
                    _ => {
                        break 'scan (18528, c0 as u64);
                    }
                }
                i += 1;
            }
            return 1;
        };
        names::console_printf(t + bad.0, bad.1);
        0
    }
}

/// 0x9bd4: `(dev, count)`: parses the options into a request that starts with this node, and if they are good runs the crossbow register diagnostic on that node's widget 0 with bit 6 set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_09bd4")]
#[unsafe(link_section = ".text.fn_09bd4")]
pub unsafe extern "C" fn xbow_diag_command(dev: u64, count: u64) {
    unsafe {
        let mut kept = count;
        let mut kind = 0u32;
        let mut node = names::node_number_5ac1c() as u16;
        let c = core::ptr::read_volatile(&mut kept);
        if names::parse_diag_options(dev, c, &mut kind, &mut node, core::ptr::null_mut(), core::ptr::null_mut()) != 0 {
            let flags = (kind as i32 as i64 as u64) | 0x40;
            kind = flags as u32;
            names::xbow_register_diag(flags, ((node as i16 as i64 as u64) << 32).wrapping_add(0x9200_0000_0000_0000));
        }
    }
}

/// All-ones shifted right by `N`, built from -1 as SGI's code builds a low-bit mask (a plain constant takes one more instruction).
#[inline(always)]
fn ones_shr<const N: u32>() -> u64 {
    let mut m = u64::MAX;
    unsafe { asm!("/* {0} */", inout(reg) m, options(pure, nomem, nostack)) };
    m >> N
}

/// 0x24224: `(args, flag)`: with `flag` pops a node and a path and programs that node (0x24128); else, link up and nothing pending, discovers neighbours,
/// calculates NASIDs, builds and distributes the routing tables and sets each found node's chip id, stopping at the first failure.
#[inline(never)]
#[unsafe(export_name = "rb_fn_24224")]
#[unsafe(link_section = ".text.fn_24224")]
pub unsafe extern "C" fn program_network_command(args: u64, flag: u64) {
    unsafe {

        // Without a flag the path is never written and 0x240b8 gets the stale stack word, as SGI's does, from the same slot.
        let mut loc = MaybeUninit::<[u64; 4]>::uninit();
        let path = (opaque(loc.as_mut_ptr() as *const u8) as *mut u64).add(1);
        let mut id = 0u16;
        if flag != 0 {
            id = names::pop_word(args) as u16;
            path.write_volatile(names::pop_word(args));
        }
        if names::link_is_up() == 0 {
            names::console_printf(gx!(-32592) + 12272);
            return;
        }
        if flag != 0 {
            names::program_remote_node_id(id as i16 as i64, path.read_volatile());
            return;
        }
        if names::read_pair_entry(args, 0) != 0 {
            return;
        }
        let local = names::node_number_5ac1c();
        if names::discover_neighbours(2) < 0 {
            return;
        }
        let blk = (local << 32) | g!(-30584);
        if names::calculate_nasids(blk, 0) < 0 {
            return;
        }
        names::console_printf(gx!(-32592) + 13120);
        let mut rec = blk;
        let mut i = 1;
        while i < *((blk + 8) as *const i32) {
            if *((rec + 0x220) as *const u8) == 1 {
                names::console_printf(gx!(-32592) + 13136, *((rec + 0x222) as *const i16) as i64);
            }
            i += 1;
            rec += 512;
        }
        names::console_printf(gx!(-32592) + 13144);
        if names::build_routing_tables(blk) < 0 || names::distribute_routing_tables() < 0 {
            return;
        }
        names::debug_printf(gx!(-32624) + 736);
        let mut rec = blk;
        let mut i = 1;
        while i < *((blk + 8) as *const i32) {
            if *((rec + 0x220) as *const u8) == 1 {
                let r = names::set_chip_id_field(path.read_volatile(), (*((rec + 0x222) as *const i16) as i64 as u64));
                if r < 0 {
                    names::console_printf(gx!(-32592) + 13176, names::vector_error_text(r as u64));
                    return;
                }
            }
            i += 1;
            rec += 512;
        }
        names::console_printf(gx!(-32624) + 22256);
    }
}

/// 0x31084: `(addr, cached, n)`: prints a line naming the window (`cached`), the node in bits 39:32, its count variable (0x58b60, name picked by gp-30880),
/// its slot id's low nibble and the slot text 0x30ab8 builds from the low 32 bits and `n`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_31084")]
#[unsafe(link_section = ".text.fn_31084")]
pub unsafe extern "C" fn describe_cached_address(addr: u64, cached: u64, n: u64) {
    unsafe {

        let mut slot = MaybeUninit::<[u8; 32]>::uninit();
        let mut num = MaybeUninit::<[u8; 8]>::uninit();
        let mut keep = [n, cached, 0u64];
        let k = keep.as_mut_ptr();
        names::describe_slot(slot.as_mut_ptr() as u64, addr & ones_shr::<32>(), n);
        let node = ((addr >> 32) & 0xff) as i16 as i64 as u64;
        k.add(2).write_volatile(names::node_slot_id(node));
        let name = if *(g!(-30880) as *const u32) == 0 { gx!(-32440) + 392 } else { gx!(-32440) + 376 };
        names::env_lookup(node, name, num.as_mut_ptr() as u64, gx!(-32440) + 1320, 0);
        let count = names::parse_decimal(num.as_ptr() as u64);
        let which = if k.add(1).read_volatile() != 0 { gx!(-32440) + 11648 } else { gx!(-32424) + 8624 };
        names::console_printf(gx!(-32424) + 8568, k.read_volatile(), which, node, count, k.add(2).read_volatile() & 0xf, slot.as_ptr() as u64);
    }
}

/// 0x31164: `(addr, x)`: in the range gp-30296 to gp-30288 prints two lines and the slot text from addr plus gp-30280; in gp-30272 to gp-30264 one line and
/// the text from addr plus gp-30256; else the unknown text. 284 bytes against SGI's 280, so overflow.
#[inline(never)]
#[unsafe(export_name = "rb_fn_31164")]
#[unsafe(link_section = ".text.ovf.fn_31164")]
pub unsafe extern "C" fn describe_baseio_address(addr: u64, x: u64) {
    unsafe {

        let mut slot = MaybeUninit::<[u8; 32]>::uninit();
        let s = slot.as_mut_ptr() as u64;
        let first = (addr < g!(-30296)) < (addr < g!(-30288));
        let second = (addr < g!(-30272)) < (addr < g!(-30264));
        if !first && !second {
            names::console_printf(gx!(-32424) + 8536);
        } else if first {
            names::console_printf(gx!(-32424) + 8304);
            names::describe_slot(s, addr.wrapping_add(g!(-30280)) & ones_shr::<32>(), x);
            names::console_printf(gx!(-32424) + 8336);
            names::console_printf(gx!(-32424) + 8392);
            names::console_printf(gx!(-32424) + 8416, x, s);
        } else {
            names::console_printf(gx!(-32424) + 8456);
            names::describe_slot(s, addr.wrapping_add(g!(-30256)) & ones_shr::<32>(), x);
            names::console_printf(gx!(-32424) + 8480, x, s);
        }
    }
}

/// 0x324c0: `(args, v)`: pushes `v` on the argument stack (a count at +1200, slots from +1072) and gives the slot's address; a full stack of 16 prints a line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_324c0")]
#[unsafe(link_section = ".text.ovf.fn_324c0")]
pub unsafe extern "C" fn push_word(args: u64, v: u64) -> u64 {
    unsafe {
        let n = *((args + 1200) as *const i32);
        if n >= 16 {
            return names::console_printf(gx!(-32440) + 32472);
        }
        let slot = args + (((n + 1) as i64 as u64) << 3);
        *((args + 1200) as *mut i32) = n + 1;
        *((slot + 1064) as *mut u64) = v;
        slot
    }
}

/// 0x32504: `(args, tag)`: pops a word and pushes it (0x324c0): sign-extended from 32 bits for a tag of -1, else its low 56 bits under the tag's low byte.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32504")]
#[unsafe(link_section = ".text.fn_32504")]
pub unsafe extern "C" fn push_tagged_word_command(args: u64, tag: u64) -> u64 {
    unsafe {
        let v = names::pop_word(args);
        let w = if tag == u64::MAX { v as i32 as i64 as u64 } else { (v & ones_shr::<8>()) | (tag << 56) };
        names::push_word(args, w)
    }
}



/// A space, tab or newline.
#[inline(always)]
fn is_space(c: u32) -> bool {
    c == 0x20 || c.wrapping_sub(9) < 2
}

/// A letter, digit or underscore: what a word is made of.
#[inline(always)]
fn word_char(c: u32) -> bool {
    (c | 0x20).wrapping_sub(0x61) < 26 || c.wrapping_sub(0x30) < 10 || c == 0x5f
}

/// The register number a word names (`at`, `v0`, `a0`, `ta0`, `s8`, `sp`, `r31`, `gp`, `pc` and the like), or none. Never reads past the first NUL.
#[inline(always)]
unsafe fn register_number(b: *const u8) -> Option<u64> {
    unsafe {
        let c1 = *b.add(1) as u64;
        if c1 == 0 {
            return None;
        }
        let (c0, d) = (*b, c1.wrapping_sub(48));
        let c2 = *b.add(2) as u64;
        if c2 != 0 {
            let e = c2.wrapping_sub(48);
            if *b.add(3) != 0 {
                return None;
            }
            if c0 == b't' && c1 == 0x61 && e < 4 {
                return Some(c2 - 40);
            }
            let n = d * 10 + e;
            return (c0 == b'r' && d < 10 && e < 10 && n < 32).then_some(n);
        }
        match c0 {
            b'A' => (c1 == 0x54).then_some(1),
            b'a' => {
                if d < 8 {
                    Some(c1 - 44)
                } else {
                    (c1 == 0x74).then_some(1)
                }
            }
            b'k' => (d < 2).then(|| c1 - 22),
            b'v' => (d < 2).then(|| c1 - 46),
            b't' => {
                if d < 4 {
                    Some(c1 - 36)
                } else {
                    (c1.wrapping_sub(56) < 2).then(|| c1 - 32)
                }
            }
            b's' => {
                if d < 8 {
                    Some(c1 - 32)
                } else if c1 == 0x70 {
                    Some(29)
                } else {
                    (c1 == 0x38).then_some(30)
                }
            }
            b'r' => {
                if d < 10 {
                    Some(d)
                } else {
                    (c1 == 0x61).then_some(31)
                }
            }
            b'p' => (c1 == 0x63).then_some(32),
            b'j' => (c1 == 0x70).then_some(25),
            b'g' => (c1 == 0x70).then_some(28),
            b'f' => (c1 == 0x70).then_some(30),
            _ => None,
        }
    }
}

/// The token a one-letter label (`h:`, `u:`, ...) stands for; 0x1aa when the letter is not one.
#[inline(always)]
fn label_token(c: u8) -> u64 {
    match c {
        b'h' => 0x19b,
        b'i' => 0x19c,
        b'm' => 0x19d,
        b'u' => 0x19e,
        b'c' => 0x19f,
        b'p' => 0x1a0,
        b's' => 0x1a1,
        b'n' => 0x1a2,
        b'w' => 0x1a3,
        b'b' => 0x1a4,
        b'L' => 0x1a5,
        b'H' => 0x1a6,
        b'P' => 0x1a7,
        b'E' => 0x1a8,
        _ => 0x1aa,
    }
}

/// 0x33600: `(out, st)`: reads one command line token into `out` and gives its kind; `st` holds the cursor, the token start, the read-ahead
/// character (-1 once the line is spent) and a too-long-word flag. It does not read the jump tables SGI's code uses; only 0x34520 shares that base.
#[inline(never)]
#[unsafe(export_name = "rb_fn_33600")]
#[unsafe(link_section = ".text.fn_33600")]
pub unsafe extern "C" fn scan_command_word(out: *mut u64, st: *mut u64) -> u64 {
    unsafe {
        let ahead = st.add(3) as *mut i32;
        let flag = (st as *mut u8).add(28);
        let mut s = *st as *const u8;
        let mut c = *ahead;
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let b = buf.as_mut_ptr() as *mut u8;
        let tok = 'end: {
            if c < 0 {
                out.write_volatile(0);
                break 'end 0;
            }
            if c == 0 {
                c = *s as i32;
                if c != 0 {
                    s = s.add(1);
                }
            } else {
                ahead.write_volatile(0);
            }
            if is_space(c as u32) {
                loop {
                    c = *s as i32;
                    if c == 0 {
                        break;
                    }
                    s = s.add(1);
                    if !is_space(c as u32) {
                        break;
                    }
                }
            }
            if c == 0 || c == 0x23 {
                out.write_volatile(0x1a9);
                ahead.write_volatile(-1);
                break 'end 0x1a9;
            }
            *st.add(2) = s.sub(1) as u64;
            let q = c as u8;
            if q == b'"' || q == b'\'' {
                let mut n = 0usize;
                loop {
                    let mut ch = *s;
                    if ch == 0 {
                        break;
                    }
                    s = s.add(1);
                    if ch == q {
                        break;
                    }
                    if ch == b'\\' {
                        let e = *s;
                        ch = 0;
                        if e != 0 {
                            s = s.add(1);
                            ch = match e {
                                b'b' => 8,
                                b't' => 9,
                                b'n' => 10,
                                b'f' => 12,
                                b'r' => 13,
                                b'0'..=b'7' => {
                                    let mut v = e - 48;
                                    let d1 = *s;
                                    if (b'0'..=b'7').contains(&d1) {
                                        s = s.add(1);
                                        v = v.wrapping_mul(8).wrapping_add(d1 - 48);
                                        let d2 = *s;
                                        if (b'0'..=b'7').contains(&d2) {
                                            s = s.add(1);
                                            v = v.wrapping_mul(8).wrapping_add(d2 - 48);
                                        }
                                    }
                                    v
                                }
                                _ => e,
                            };
                        }
                    }
                    *b.add(n) = ch;
                    n += 1;
                    if n == 32 {
                        out.write_volatile(0x1aa);
                        break 'end 0x1aa;
                    }
                }
                if q == b'\'' {
                    if n >= 9 {
                        out.write_volatile(0x1aa);
                        break 'end 0x1aa;
                    }
                    let mut v = 0u64;
                    let mut i = 0;
                    while i < n {
                        v = v << 8 | *b.add(i) as u64;
                        i += 1;
                    }
                    out.write_volatile(v);
                    break 'end 0x1ab;
                }
                *b.add(n) = 0;
                names::copy_cstr(out as u64, b as u64);
                break 'end 0x1ac;
            }
            let mut t = *s as u32;
            if t != 0 {
                s = s.add(1);
            }
            let op = match (q, t as u8) {
                (b'|', b'|') => 0x190,
                (b'&', b'&') => 0x191,
                (b'<', b'<') => 0x192,
                (b'>', b'>') => 0x193,
                (b'+', b'+') => 0x194,
                (b'-', b'-') => 0x195,
                (b'=', b'=') => 0x196,
                (b'!', b'=') => 0x197,
                (b'<', b'=') => 0x198,
                (b'>', b'=') => 0x199,
                (b'$', b'f') => 0x19a,
                _ => 0,
            };
            if op != 0 {
                out.write_volatile(op);
                break 'end op;
            }
            if !word_char(c as u32) {
                out.write_volatile(c as u64);
                ahead.write_volatile(t as i32);
                break 'end c as u64;
            }
            *b = q;
            let mut n = 1usize;
            while word_char(t) {
                *b.add(n) = t as u8;
                n += 1;
                t = *s as u32;
                if t != 0 {
                    s = s.add(1);
                }
                if n == 32 {
                    out.write_volatile(0x1aa);
                    ahead.write_volatile(-1);
                    flag.write_volatile(1);
                    break 'end 0x1aa;
                }
            }
            *b.add(n) = 0;
            if n == 1 && t == 0x3a {
                let v = label_token(q);
                out.write_volatile(v);
                break 'end v;
            }
            ahead.write_volatile(t as i32);
            if q.wrapping_sub(48) < 10 {
                let mut end: *const u8 = b;
                let mut v = names::strtoul(b as u64, &mut end as *mut *const u8 as u64, 0);
                match *end {
                    b'G' | b'g' => {
                        v <<= 30;
                        end = end.add(1);
                    }
                    b'M' | b'm' => {
                        v <<= 20;
                        end = end.add(1);
                    }
                    b'K' | b'k' => {
                        v <<= 10;
                        end = end.add(1);
                    }
                    _ => {}
                }
                if *end != 0 {
                    out.write_volatile(0x1aa);
                    break 'end 0x1aa;
                }
                out.write_volatile(v);
                break 'end 0x1ab;
            }
            if let Some(r) = register_number(b) {
                out.write_volatile(r);
                names::copy_cstr(out.add(1) as u64, b as u64);
                break 'end 0x1ad;
            }
            names::copy_string_by_words(out as u64, b as u64, 31);
            let r = names::read_named_record_word(b);
            if r == 0 {
                break 'end 0x1ac;
            }
            out.write_volatile(r);
            r
        };
        *st = s as u64;
        tok
    }
}



/// 0x31b9c: `(ctx, n)`: prints saved general register `n` with its name (-1 pops the number, 32 stands for 31); a number past 32 prints a refusal.
#[inline(never)]
#[unsafe(export_name = "rb_fn_31b9c")]
#[unsafe(link_section = ".text.fn_31b9c")]
pub unsafe extern "C" fn print_gp_register(ctx: u64, n: u64) -> u64 {
    unsafe {
        let n = if n == u64::MAX { names::pop_word(ctx) } else { n };
        if n > 32 {
            return names::console_printf(txt!(8016));
        }
        let i = if n == 32 { 31 } else { n };
        names::console_printf(txt!(8048), i, rd64(0x55490 + gx!(-32408) + (i << 3)), rd64(rd64(ctx) + (i << 3)))
    }
}

/// A stack slot that lands at the bottom of the frame, where SGI's code keeps a word it reads without writing.
#[repr(C, align(16))]
struct Aligned16([u64; 2]);

/// 0x31c38: `(args, base)`: pops a word and prints it in base 16, 10, 8 or 2; any other base takes its format from a stack word nobody wrote.
#[inline(never)]
#[unsafe(export_name = "rb_fn_31c38")]
#[unsafe(link_section = ".text.fn_31c38")]
pub unsafe extern "C" fn print_word_in_base(args: u64, base: u64) -> u64 {
    unsafe {
        let mut slot = MaybeUninit::<Aligned16>::uninit();
        let fmt = if base == 16 {
            txt!(7984)
        } else if hide(base) == 10 {
            txt!(7992)
        } else if hide(base) == 8 {
            txt!(8000)
        } else if hide(base) == 2 {
            txt!(8008)
        } else {
            slot.as_ptr().cast::<u64>().read_volatile()
        };
        let v = names::pop_word(args);
        names::console_printf(fmt, v)
    }
}

/// 0x31cc8: `(args, reg)`: pops a value and stores it as saved register 12, 13, 14, 8 or 30 (with a note that the live register is unchanged), else writes coprocessor-0 register `reg`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_31cc8")]
#[unsafe(link_section = ".text.fn_31cc8")]
pub unsafe extern "C" fn set_cp0_register_command(args: u64, reg: u64) -> u64 {
    unsafe {
        let v = names::pop_word(args);
        let slot = match reg {
            12 => 256,
            13 => 264,
            14 => 272,
            8 => 280,
            30 => 288,
            _ => return names::write_cp0_register(reg, v),
        };
        wr64(rd64(args) + slot, v);
        names::console_printf(txt!(7928))
    }
}

/// 0x31d84: `(args, reg)`: pushes saved register 12, 13, 14, 8 or 30, else a live read of coprocessor-0 register `reg`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_31d84")]
#[unsafe(link_section = ".text.fn_31d84")]
pub unsafe extern "C" fn push_cp0_register_command(args: u64, reg: u64) -> u64 {
    unsafe {
        let slot = match reg {
            12 => 256,
            13 => 264,
            14 => 272,
            8 => 280,
            30 => 288,
            _ => return names::push_word(args, names::read_cp0_register(reg)),
        };
        names::push_word(args, rd64(rd64(args) + slot))
    }
}

/// 0x3222c: `(args, mode)`: pops an address and pushes it rebuilt for a directory window: mode 0 and 1 the two directory words, 2 with a second popped offset, 3 the 4-byte entry; any other mode pushes it as it was.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3222c")]
#[unsafe(link_section = ".text.fn_3222c")]
pub unsafe extern "C" fn push_directory_address_command(args: u64, mode: u64) -> u64 {
    unsafe {
        let a = names::pop_word(args);
        let node = a & (0xFF << 32);
        let r = match mode {
            0 => ((a >> 3) & 0x1F0) | node | ((a >> 2) & 0x3FFF_FC00) | g!(-30224),
            1 => ((a >> 3) & 0x1F0) | node | ((a >> 2) & 0x3FFF_FC00) | g!(-30232),
            2 => node | ((a >> 2) & 0x3FFF_FC00) | (names::pop_word(args) << 3) | g!(-30480),
            3 => ((a >> 3) & 3) | node | ((a >> 2) & 0x3FFF_FFF8) | g!(-30240),
            _ => a,
        };
        names::push_word(args, r)
    }
}

/// 0x3237c: `(args)`: pops two words and pushes the first or'd with the second shifted left 29.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3237c")]
#[unsafe(link_section = ".text.fn_3237c")]
pub unsafe extern "C" fn push_packed_words_command(args: u64) -> u64 {
    unsafe {
        let lo = names::pop_word(args);
        let hi = names::pop_word(args);
        names::push_word(args, lo | (hi << 29))
    }
}

/// Hides a value from the optimiser so that a chain of compares stays a chain, as SGI's code has it.
#[inline(always)]
fn hide(mut v: u64) -> u64 {
    unsafe { asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack)) };
    v
}

/// An unsigned divide that traps on a zero divisor, as SGI's compiler emitted it (`REM` picks the remainder).
#[inline(always)]
unsafe fn udiv_trap<const REM: bool>(n: u64, d: u64) -> u64 {
    let r: u64;
    unsafe {
        if REM {
            asm!("ddivu $0, {n}, {d}", "teq {d}, $0, 7", "mfhi {r}", n = in(reg) n, d = in(reg) d, r = lateout(reg) r, options(nomem, nostack));
        } else {
            asm!("ddivu $0, {n}, {d}", "teq {d}, $0, 7", "mflo {r}", n = in(reg) n, d = in(reg) d, r = lateout(reg) r, options(nomem, nostack));
        }
    }
    r
}

/// 0x31e2c: `(args, op)`: pops the right then the left operand (bit 16 skips the right), applies the operator in the low 16 bits and pushes the result unless bit 17 is set.
/// An unknown operator prints its code and pushes the stack word nobody wrote.
#[inline(never)]
#[unsafe(export_name = "rb_fn_31e2c")]
#[unsafe(link_section = ".text.fn_31e2c")]
pub unsafe extern "C" fn apply_operator_command(args: u64, op: u64) {
    unsafe {
        let mut slots = MaybeUninit::<Aligned16>::uninit();
        let p = slots.as_mut_ptr().cast::<u64>();
        // Escaping the slots keeps them one 16-byte object at the bottom of the frame, where SGI's code has them.
        asm!("/* {0} */", in(reg) p, options(nomem, nostack, preserves_flags));
        if op & 0x10000 == 0 {
            p.write_volatile(names::pop_word(args));
        }
        let l = names::pop_word(args);
        macro_rules! r { () => { p.read_volatile() }; }
        let res = match op & 0xFFFF {
            33 => (l == 0) as u64,
            37 => {
                if r!() == 0 {
                    names::console_printf(txt!(7872));
                }
                udiv_trap::<true>(l, r!())
            }
            38 => r!() & l,
            42 => r!().wrapping_mul(l),
            43 => r!().wrapping_add(l),
            45 => l.wrapping_sub(r!()),
            47 => {
                if r!() == 0 {
                    names::console_printf(txt!(7840));
                }
                udiv_trap::<false>(l, r!())
            }
            60 => (l < r!()) as u64,
            62 => (r!() < l) as u64,
            94 => r!() ^ l,
            105 | 267 => rd64(l),
            110 => l.wrapping_neg(),
            124 => r!() | l,
            126 => !l,
            264 => rd8(l) as u64,
            265 => rd16(l) as u64,
            266 => rd32(l) as u64,
            400 => (l != 0 || r!() != 0) as u64,
            401 => (l != 0 && r!() != 0) as u64,
            402 => l << (r!() & 63),
            403 => l >> (r!() & 63),
            406 => (r!() == l) as u64,
            407 => (r!() != l) as u64,
            408 => (r!() >= l) as u64,
            409 => (l >= r!()) as u64,
            code => {
                names::console_printf(txt!(7904), code & 0x7F);
                (p.add(1)).read_volatile()
            }
        };
        if op & 0x20000 == 0 {
            names::push_word(args, res);
        }
    }
}

/// The unsigned quotient of `n` by a divisor the compiler cannot see through, so it stays a divide as in SGI's code.
#[inline(always)]
fn udiv(n: u64, d: u64) -> u64 {
    let q: u64;
    unsafe { asm!("ddivu $0, {n}, {d}", "mflo {q}", n = in(reg) n, d = in(reg) d, q = lateout(reg) q, options(pure, nomem, nostack)) };
    q
}

/// 0x1c8d0: `(node, rec, raw)`: prompts for each setting of the node's 80-byte record `rec` (CPU and Hub frequency, machine type, CPU type and, without `raw`, the
/// cache mode bits one by one; with it the raw mode word), then prints the result and asks to proceed: 0 for `y` or `Y`, else -1. An empty answer keeps the value.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c8d0")]
#[unsafe(link_section = ".text.fn_1c8d0")]
pub unsafe extern "C" fn edit_node_settings(node: u64, rec: u64, raw: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 4]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let mut million = 1_000_000u64;
        asm!("/* {0} */", inout(reg) million, options(pure, nomem, nostack));
        macro_rules! pf { ($($a:expr),+) => { names::console_printf($($a),+) }; }
        // Answers are read into `buf`; `typed!(n)` is true when the line read is not empty.
        macro_rules! typed { ($n:expr) => { names::read_console_line(b, $n) != 0 && names::string_length(b) != 0 }; }
        pf!(gx!(-32744) + 13464, node);
        names::move_bytes(rec, (node << 32).wrapping_add(g!(-30840)), 0x50);
        if names::board_is_ip31(node, 0, 0) >= 0 {
            names::node_record_nibble(node, rec);
        }
        let fmt = gx!(-32744) + 13496;
        pf!(fmt, gx!(-32744) + 13512, udiv(rd64(rec + 16), million));
        if typed!(16) {
            wr64(rec + 16, names::parse_micros(b));
        }
        pf!(fmt, gx!(-32744) + 13536, udiv(rd64(rec + 24), million));
        if typed!(16) {
            wr64(rec + 24, names::parse_micros(b));
        }
        pf!(fmt, gx!(-32744) + 13560, sx32(rd32(rec + 48)));
        if typed!(16) {
            wr32(rec + 48, names::parse_decimal(b) as u32);
        }
        pf!(fmt, gx!(-32744) + 13592, 0);
        let r14k = typed!(16) && names::parse_decimal(b) == 1;
        let fmt_hex = gx!(-32744) + 13624;
        let mut sel: u64;
        if raw == 0 {
            wr32(rec + 4, names::prompt_cache_size(sx32(rd32(rec + 4))) as u32);
            if r14k {
                pf!(fmt, gx!(-32744) + 13680, 0);
                if typed!(16) && names::parse_decimal(b) == 1 {
                    wr32(rec + 4, rd32(rec + 4) | 0x80_0000);
                } else {
                    wr32(rec + 4, rd32(rec + 4) & !0x80_0000);
                }
            }
            pf!(fmt, gx!(-32744) + 13696, ((rd32(rec + 4) >> 14) & 1) as u64);
            if typed!(16) {
                if names::parse_decimal(b) != 0 {
                    wr32(rec + 4, rd32(rec + 4) | 0x4000);
                } else {
                    wr32(rec + 4, rd32(rec + 4) & !0x4000);
                }
            }
            let mut d = udiv_trap::<false>(udiv(rd64(rec + 16), million) * 2, udiv(rd64(rec + 24), million)).wrapping_sub(1) as u32;
            pf!(fmt, gx!(-32744) + 13712, d as i32 as i64 as u64);
            if typed!(16) {
                d = names::parse_decimal(b) as u32;
            }
            wr32(rec + 4, (rd32(rec + 4) & 0xFFFF_E1FF) | ((d << 9) & 0x1E00));
            let mut c = ((rd32(rec + 4) >> 19) & 7) as u64;
            pf!(fmt, gx!(-32744) + 13752, c);
            if typed!(16) {
                c = (names::parse_decimal(b) as u64);
            }
            wr32(rec + 4, (rd32(rec + 4) & !0x38_0000) | (((c as u32) << 19) & 0x38_0000));
            sel = ((rd32(rec + 4) >> 25) & 0xF) as u64;
            pf!(fmt_hex, gx!(-32744) + 13792, sel);
            if typed!(16) {
                sel = names::strtoul(b, 0, 16) as i32 as i64 as u64;
            }
            wr32(rec + 4, (rd32(rec + 4) & !0x1E00_0000) | (((sel as u32) << 25) & 0x1E00_0000));
            pf!(fmt_hex, gx!(-32744) + 13808, 3);
            let mut taps = 3u32;
            if typed!(16) {
                taps = names::strtoul(b, 0, 16) as u32 & 3;
            }
            wr32(rec + 4, (rd32(rec + 4) & 0xFFFF_FE7F) | ((taps << 7) & 0x180));
        } else {
            wr32(rec + 4, 0);
            pf!(fmt_hex, gx!(-32744) + 13648, 0);
            if typed!(32) {
                wr32(rec + 4, names::strtoul(b, 0, 16) as u32);
            }
            sel = ((rd32(rec + 4) >> 25) & 0xF) as u64;
        }
        wr32(rec + 52, 0);
        wr32(rec + 56, rd32(rec + 56).wrapping_add(1));
        pf!(gx!(-32720) + 1020);
        pf!(gx!(-32744) + 13832, udiv(rd64(rec + 16), million));
        pf!(gx!(-32744) + 13856, gx!(-32744) + if r14k { 13872 } else { 13880 });
        pf!(gx!(-32744) + 13896, udiv(rd64(rec + 24), million));
        let v = rd32(rec + 4);
        let mut clk = ((v >> 19) & 7) as u64;
        let m = ((v >> 9) & 0xF) as u64;
        let hub = udiv(rd64(rec + 24), million);
        if r14k {
            if clk == 6 {
                clk = 11;
            }
            let ddr = v & 0x80_0000 != 0;
            if ddr && (clk == 1 || clk == 2 || clk == 4) {
                clk = 3;
            }
            pf!(gx!(-32744) + 13920, gx!(-32744) + if ddr { 13936 } else { 13940 });
            if rd32(rec + 4) & 0x80_0000 != 0 {
                let both = udiv((m + 1) * hub, clk + 1);
                pf!(gx!(-32744) + 13944, both * 2, both);
            } else {
                pf!(gx!(-32744) + 13992, udiv((m + 1) * hub, clk + 1));
            }
        } else {
            pf!(gx!(-32744) + 13992, udiv((m + 1) * hub, clk + 1));
        }
        pf!(gx!(-32744) + 14016, sel);
        let cpu = udiv(rd64(rec + 16), million);
        let q = udiv(udiv_trap::<false>(million, cpu), 12) as u32 as i32 as i64 as u64;
        if sel < 16 {
            let k = match sel {
                0 => 0,
                1..=5 => sel,
                8..=13 => sel - 2,
                _ => 99,
            };
            if k == 0 {
                pf!(gx!(-32744) + 14040);
            } else if k == 99 {
                pf!(gx!(-32744) + 14080);
            } else {
                pf!(gx!(-32744) + 14072, ((q as u32).wrapping_mul(k as u32)) as i32 as i64 as u64);
            }
        } else {
            pf!(gx!(-32744) + 14096, sel);
        }
        pf!(gx!(-32744) + 14112, q);
        pf!(gx!(-32744) + 14136, gx!(-32720) + if rd32(rec + 48) == 1 { 27224 } else { 27232 });
        let w = rd32(rec + 4);
        pf!(gx!(-32744) + 14160, rd64(0x5cfd0 + gx!(-32704) + (((w >> 16) & 7) as u64) * 8));
        pf!(gx!(-32744) + 14184, ((w >> 14) & 1) as u64);
        pf!(gx!(-32744) + 14200, w as i32 as i64 as u64);
        pf!(gx!(-32744) + 14216, udiv(rd64(rec + 32), 1000));
        names::record_checksum_delta(g!(-30768), rec);
        pf!(gx!(-32744) + 14240);
        if names::read_console_line(b, 16) != 0 && (rd8(b) == b'y' || rd8(b) == b'Y') {
            return 0;
        }
        -1
    }
}



/// The record the monitor hands the debug setup and the command parser: the stop code and how this processor stopped.
#[repr(C)]
struct StopRecord {
    arg: u32,
    code: u32,
    reported: u32,
    slot: u8,
    cpu: u8,
    ff: u8,
    zero: u8,
    unknown_16: u32,
    _p: u32,
    saved: u64,
    regs_base: u64,
}

/// The monitor's frame. The parser's context comes first and overlaps the three words SGI's code reads unwritten before the context is
/// built (sp+336 and sp+352 for the stop report, sp+800 for the first prompt's width), so they sit at SGI's stack offsets.
#[repr(C)]
struct MonitorFrame {
    ctx: [u64; 2],
    _c0: [u64; 22],
    stop_word: u64,
    _c1: u64,
    exc_stop_word: u64,
    _c2: [u64; 55],
    width: i32,
    _c3: u32,
    _c4: [u64; 68],
    ctx_end: u64,
    node: i16,
    _p0: [u8; 6],
    spec: [u8; 56],
    regs: [u8; 272],
    rec: StopRecord,
    last: [u8; 192],
    line: [u8; 192],
    prefix: [u8; 16],
    errs: [u8; 32],
    pc: u64,
    _pad: [u64; 8],
}

/// 0x3866c: `(arg, code, pc, saved)`: the POD monitor. Reports the stop (none for codes 0xfd, 0, 0xd1 and 0xd2; 0xd1 and 0xd2 run the node analysis or fault header first),
/// or with code 0xfc and a launch word in this processor's node record does the launch handshake instead; then reads, edits (repeat of the last line or its last word,
/// `^old^new`, backquoted variables) and runs console lines for ever.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3866c")]
#[unsafe(link_section = ".text.fn_3866c")]
pub unsafe extern "C" fn pod_monitor_loop(arg: u64, code: u64, pc: u64, saved: u64) -> ! {
    unsafe {
        let mut fr = MaybeUninit::<MonitorFrame>::uninit();
        let f = fr.as_mut_ptr();
        names::set_led(0x21);
        core::ptr::addr_of_mut!((*f).pc).write_volatile(pc);
        let mut rec = 0u64;
        let mut report = false;
        let mut exc = false;
        let skip = if names::get_f0() & 0x800 != 0 {
            let n = names::node_number_5ac1c();
            (*f).node = n as i16;
            let cpu = names::cpu_number();
            let base = ((n as i16 as i64 as u64) << 32).wrapping_add(0x9600_0000_0000_0000);
            let t = base | 0x2000;
            rec = base | (rd64(t + 0x88).wrapping_add(cpu.wrapping_mul(rd64(t + 0xa8))) & 0xff_ffff_ffff);
            code == 0xfc && rd64(rec + 0x20) != 0
        } else {
            code == 0xfc && rd64(0x20) != 0
        };
        if !skip {
            exc = (0xf7..=0xfc).contains(&code);
            report = (code.wrapping_sub(0xd1) >= 2) & (code != 0) & (code != 0xfd);
        }
        if code == 0xd1 {
            names::run_node_analysis(names::node_number_5ac1c(), g!(-31144));
        }
        if code == 0xd2 {
            names::print_node_fault_header(g!(-31144));
        }
        let s = g!(-31216);
        names::console_select_by_spec(core::ptr::addr_of_mut!((*f).spec) as u64, s + if report { 0x2cc8 } else { 0xed8 }, 0, 1, 0);
        let fp3 = names::set_fp3_if_nonzero(0);
        names::dump_parked_regs(core::ptr::addr_of_mut!((*f).regs) as u64);
        let r = core::ptr::addr_of_mut!((*f).rec);
        (*r).zero = 0;
        (*r).ff = 0xff;
        (*r).code = code as u32;
        (*r).arg = arg as u32;
        (*r).slot = names::slot_nibble() as u8;
        (*r).cpu = names::cpu_number() as u8;
        (*r).regs_base = 0;
        (*r).saved = saved;
        (*r).unknown_16 = 32;
        names::set_f0(names::get_f0() & !0x6000);
        if names::get_f0() & 0x40000 != 0 {
            names::debug_register_setup(r as u64);
        }
        names::console_printf(s + 0x3fc);
        let home = g!(-31176) + 0xf0;
        let mut w = if code == 0xfc && rec != 0 { rd64(rec + 0x20) } else { 0 };
        if w == 0 {
            if rem(fp3) != home {
                names::console_printf(s + 0x2cd0, names::slot_nibble(), names::node_number_5ac1c());
            }
            names::console_printf(s + 0x2ce0, core::ptr::addr_of!((*f).pc).read_volatile(), names::node_number_5ac1c());
            if report {
                if rem(fp3) != home {
                    names::console_printf(s + 0x2cd0, names::slot_nibble(), names::node_number_5ac1c());
                }
                let (t, v) = if exc { (s + 0x2cf8, (*f).exc_stop_word) } else { (s + 0x2d18, (*f).stop_word) };
                names::console_printf(t, v, v);
            }
            names::diagnostic_code_known(code & 0xff);
            (*r).reported = 1;
            if report {
                if rem(fp3) != home {
                    names::console_printf(s + 0x2cd0, names::slot_nibble(), names::node_number_5ac1c());
                }
                names::console_printf(s + 0x2d30);
                names::wait_object_no_deadline();
            }
            if rec != 0 {
                w = rd64(rec + 0x20);
            }
        }
        if w != 0 {
            let n = (*f).node;
            let base = ((n as i32) << 3) as i64 as u64 | g!(-30480);
            wr64(base | ((w >> 2) & 0x3fff_fc00) | (w & 0xff_0000_0000), 6);
            wr16(rd64(rec + 0x20), n as u16);
            let w = rd64(rec + 0x20);
            wr64(base | ((w >> 2) & 0x3fff_fc00) | (w & 0xff_0000_0000), 3);
        }
        let last = core::ptr::addr_of_mut!((*f).last) as u64;
        let line = core::ptr::addr_of_mut!((*f).line) as u64;
        wr8(last, 0);
        names::set_led(0x22);
        let mut width = (*f).width;
        loop {
            let launched = code == 0xfc && rd64(rec + 0x20) != 0;
            let prefix = core::ptr::addr_of_mut!((*f).prefix) as u64;
            if launched || names::set_fp3_if_nonzero(0) != home {
                names::format_string(prefix, s + 0x2cd0, names::slot_nibble(), names::node_number_5ac1c());
            } else {
                wr8(prefix, 0);
            }
            if !launched {
                let errs = core::ptr::addr_of_mut!((*f).errs) as u64;
                names::format_string(errs, s + 0x2d50, (*r).regs_base);
                let x = names::read_fp3_pointer_word();
                let e = names::count_errors(names::node_number_5ac1c(), 0);
                let t1 = if e != 0 { s + 0x2d78 } else { s + 0x2d80 };
                let t2 = if (*r).regs_base != 0 { errs } else { s + 0x2d80 };
                let state = g!(-31176) + ((((*r).arg & 3) << 2) as i32 as i64 as u64) + 0x55690;
                names::format_string(line, s + 0x2d60, prefix, x, state, t1, t2);
                width = names::string_length(line) as i32;
                names::write_console_string(line);
            }
            if names::read_console_line(line, 192) == 0 {
                continue;
            }
            let mut changed = false;
            loop {
                let at = names::find_text(line, s + 0x2d84);
                if at == 0 || (names::string_length(last) + names::string_length(line)).wrapping_sub(2) >= 192 {
                    break;
                }
                names::splice_string(line, (at - line) as i32, 2, last);
                changed = true;
            }
            let mut word = last + names::string_length(last);
            while last < word && rd8(word - 1) != b' ' && rd8(word - 1) != b'\t' {
                word -= 1;
            }
            loop {
                let at = names::find_text(line, s + 0x2d88);
                if at == 0 || (names::string_length(word) + names::string_length(line)).wrapping_sub(2) >= 192 {
                    break;
                }
                names::splice_string(line, (at - line) as i32, 2, word);
                changed = true;
            }
            if rd8(line) == b'^' {
                let q = names::find_char(line + 1, b'^' as u64);
                if q != 0 {
                    wr8(q, 0);
                    let at = names::find_text(last, line + 1);
                    if at != 0 {
                        let new = q + 1;
                        let ln = names::string_length(new);
                        if ln + (names::string_length(last) - names::string_length(line + 1)) < 192 {
                            names::splice_string(last, (at - last) as i32, names::string_length(line + 1) as i32, new);
                            names::copy_cstr(line, last);
                            changed = true;
                        }
                    }
                }
            }
            loop {
                let a = names::find_char(line, b'`' as u64);
                if a == 0 {
                    break;
                }
                let b = names::find_char(a + 1, b'`' as u64);
                if b == 0 {
                    break;
                }
                wr8(b, 0);
                let len = b - a;
                if names::env_lookup(names::node_number_5ac1c(), a + 1, last, 0, 4) < 0
                    || (names::string_length(last) + (names::string_length(line) - len)).wrapping_sub(1) >= 192
                {
                    wr8(last, 0);
                }
                names::splice_string(line, (a - line) as i32, (len + 1) as i32, last);
                changed = true;
            }
            if changed {
                names::console_printf(s + 0x2510, line);
                width = 0;
            }
            if rd8(line) != 0 {
                names::copy_cstr(last, line);
            }
            let base = (*r).regs_base;
            (*f).ctx[0] = if base != 0 { base } else { core::ptr::addr_of_mut!((*f).regs) as u64 };
            (*f).ctx[1] = r as u64;
            (*f).ctx_end = 0;
            names::parse_and_run_command(f as u64, line, width);
        }
    }
}
