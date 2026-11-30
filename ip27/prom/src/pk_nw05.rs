//! Work package nw05: the directory dump, memory compare and router table commands, flash 0x13e58-0x15774 in part. Spec: docs/research/specs/spec-ip27prom-nw05.md.

#![allow(dead_code, unused_unsafe)]

use crate::hw::{rd32, rd64, wr32};

/// PROM text and tables in the node window, by the flash offset of the three bases the code builds addresses from.
const B1: u64 = 0xC000_0000_1FC5_DFE8;
const B2: u64 = 0xC000_0000_1FC6_5FE8;
const B3: u64 = 0xC000_0000_1FC6_DFE8;
/// The 8-entry owner-state and 4-entry owner-kind name tables.
const STATE_NAMES: u64 = 0xC000_0000_1FCC_BCA0;
const KIND_NAMES: u64 = 0xC000_0000_1FCC_BCE0;

unsafe extern "C" {
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_14244() -> u64;
    fn fn_32d30(state: u64, lines: u64) -> u64;
    fn fn_32cbc(ctx: u64) -> u64;
    fn fn_5ac1c() -> u64;
    fn fn_14a18(a: u64, b: u64, n: u64) -> i64;
    fn fn_47364(a: u64, b: u64, c: u64) -> u64;
    fn fn_549dc(a: u64, b: u64, c: u64) -> u64;
    fn fn_2a840(a: u64, b: u64) -> u64;
    fn fn_13e58(sel: i64, addr: u64, len: u64) -> i64;
    fn fn_14078(sel: i64, addr: u64, len: u64) -> i64;
    fn fn_1517c(ctx: u64) -> u64;
    fn fn_53954(h: u64, a: u64, reg: u64, out: u64) -> i64;
    fn fn_5390c(h: u64, a: u64, reg: u64, v: u64) -> i64;
    fn fn_24008(err: u64) -> u64;
}

/// The address of a memory line's directory word through the uncached node window: the node's bits 39:32, the line bits 29:10 and the 128-byte slot.
#[inline(always)]
fn dir_word(a: u64, second: bool) -> u64 {
    let base = 0x9000_0000_C000_0200u64 | if second { 8 } else { 0 };
    base | ((a >> 3) & 0x1F0) | ((a >> 2) & 0x3FFF_FC00) | (a & (0xFFu64 << 32))
}

/// 0x13e58: `(state, addr, len)`: prints a header, then for each 128-byte line of the `len` bytes from `addr` (40 bits, a 4,096-byte page at a time) reads
/// the directory word and, when `state` is -1 (or above 7) or the word's bits 9:7 equal it, asks 0x32d30 whether to go on (-1 if it says no) and prints the line. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13e58")]
#[unsafe(link_section = ".text.fn_13e58")]
pub unsafe extern "C" fn dir_std_dump(state: i64, addr: u64, len: u64) -> i64 {
    unsafe {
        let sel = if state > 7 { -1 } else { state };
        fn_57844(B1 + 20176, sel as u64, addr, len);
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
                    if fn_32d30(&mut pager as *mut u32 as u64, 23) == 0 {
                        return -1;
                    }
                    fn_57844(B1 + 20240, (p >> 32) & 0xFF, p & 0xFFFF_FFFF, w >> 12, rd64(KIND_NAMES + 8 * ((w >> 10) & 3)), rd64(STATE_NAMES + 8 * ((w >> 7) & 7)), w);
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
        fn_57844(B1 + 20064, state as u64, addr, len);
        if len == 0 {
            return 0;
        }
        let mut pager = 0u32;
        let mut done = 0u64;
        let mut p = addr & 0xFF_FFFF_FFFF;
        loop {
            let w = rd64(dir_word(p, false));
            if state == -1 || ((w >> 13) & 7) as i64 == state {
                if fn_32d30(&mut pager as *mut u32 as u64, 23) == 0 {
                    return -1;
                }
                fn_57844(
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

#[inline(always)]
fn sext32(v: u64) -> u64 {
    v as i32 as i64 as u64
}

/// 0x142c8: `(args, mode)`: the directory dump command. Pops a state (mode 3 and up), a length (2 and up) and a start address (1 and up) from `args`; mode 0
/// dumps every state from the start of memory. Walks the node's 512 MB banks the memory register at +0x1a0018 lists, dumping each populated bank's span
/// through 0x13e58, or 0x14078 when the register's bit 28 is set; only the first span is cut to the length. Gives the last call's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_142c8")]
#[unsafe(link_section = ".text.fn_142c8")]
pub unsafe extern "C" fn dir_dump_cmd(args: u64, mode: u64) -> u64 {
    unsafe {
        let local = fn_5ac1c();
        let mut nasid = local as u16 as i16 as i64;
        let sel = if mode >= 3 { sext32(fn_32cbc(args)) } else { u64::MAX };
        let len_arg = if mode >= 2 { fn_32cbc(args) } else { 0 };
        let mut limit = sext32(len_arg);
        let mut start = 0u64;
        if mode != 0 {
            start = fn_32cbc(args);
            nasid = (((start >> 32) & 0xFF) as u16 as i16) as i64;
        } else {
            fn_57844(B2 + 17560);
            fn_14244();
        }
        let node = (nasid as u64) << 32;
        let reg = rd64(node + 0x9200_0000_0000_0000 + 0x1A0_0000 + 24);
        let first: i64 = if start != 0 { sext32((start & 0xFFFF_FFFF) >> 29) as i64 } else { 0 };
        let end: i64 = if limit == 0 { 8 } else { sext32(((limit & 0xFFFF_FFFF) >> 29) + first as u64 + 1) as i64 };
        let mut ret = fn_57844(B2 + 17600);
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
                let r = if premium { fn_14078(sel as i64, start, limit) } else { fn_13e58(sel as i64, start, limit) };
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

/// 0x14a8c: `(args, mode)`: the memory compare and checksum commands. Pops a first value (not in mode 3), then two more, and with the last two as `(a, b)`: mode 0
/// calls 0x47364, mode 1 0x549dc, mode 2 0x14a18 and prints `Same` or the address that differs, mode 3 prints the sum 0x2a840 gives. Gives the last call's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_14a8c")]
#[unsafe(link_section = ".text.fn_14a8c")]
pub unsafe extern "C" fn mem_cmd(args: u64, mode: u64) -> u64 {
    unsafe {
        let first = if mode != 3 { fn_32cbc(args) } else { 0 };
        let b = fn_32cbc(args);
        let a = fn_32cbc(args);
        match mode {
            0 => fn_47364(a, b as i32 as i64 as u64, first),
            1 => fn_549dc(a, b, first),
            2 => {
                let r = fn_14a18(a, b, first);
                if r == -1 { fn_57844(B2 + 17488) } else { fn_57844(B2 + 17496, r as u64) }
            }
            3 => {
                let s = fn_2a840(a, b);
                fn_57844(B2 + 17528, s)
            }
            _ => a,
        }
    }
}

/// 0x14bdc: prints the PROM's banner line with the text at the start of the PROM's data table.
#[inline(never)]
#[unsafe(export_name = "rb_fn_14bdc")]
#[unsafe(link_section = ".text.fn_14bdc")]
pub unsafe extern "C" fn print_banner() -> u64 {
    unsafe { fn_57844(B2 + 17464, rd64(0xC000_0000_1FC7_4CC8)) }
}

/// 0x1517c: `(args)`: the router port counters. Reads the router's status through 0x53954 (the handle `args` names); a destination that is not a router
/// (low nibble not 1) is refused. Otherwise prints the status nibble and a table of ports 1 to 6: the port's fields from its two registers (0x88 and 0x10 of the port),
/// then clears the second through 0x5390c. A failed access prints the text 0x24008 gives for its code.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1517c")]
#[unsafe(link_section = ".text.fn_1517c")]
pub unsafe extern "C" fn router_ports(h: u64) -> u64 {
    unsafe {
        match router_body(h) {
            Ok(r) => r,
            Err(e) => fn_57844(B3 + 25688, fn_24008(e as u64)),
        }
    }
}

#[inline(always)]
unsafe fn read_code(h: u64, reg: u64) -> (i64, u64) {
    unsafe {
        let mut v = 0u64;
        let r = fn_53954(h, 0, reg, &mut v as *mut u64 as u64);
        (r, v)
    }
}

#[inline(always)]
unsafe fn read_reg(h: u64, reg: u64) -> Result<u64, i64> {
    unsafe {
        let (r, v) = read_code(h, reg);
        if r < 0 { Err(r) } else { Ok(v) }
    }
}

#[inline(always)]
unsafe fn router_body(h: u64) -> Result<u64, i64> {
    unsafe {
        let st = read_reg(h, 0)?;
        if st & 0xF != 1 {
            return Ok(fn_57844(B3 + 25720));
        }
        fn_57844(B3 + 25752, (st >> 24) & 0xF);
        fn_57844(B3 + 25784);
        let mut ret = 0;
        let mut shift = 28u64;
        for port in 1u64..7 {
            let w0 = read_reg(h, (port << 16) | 0x88)?;
            let w1 = read_reg(h, (port << 16) | 0x10)?;
            fn_57844(
                B3 + 25864,
                port,
                (st & (7u64 << shift)) >> shift,
                (w0 >> 33) & 1,
                (w0 >> 32) & 1,
                (w0 >> 28) & 0xF,
                (w0 >> 24) & 0xF,
                (w0 >> 16) & 0xFF,
                (w0 >> 8) & 0xFF,
                w0 & 0xFF,
                w1 >> 48,
                (w1 >> 32) & 0xFFFF,
                (w1 >> 16) & 0xFFFF,
                w1 & 0xFFFF,
            );
            let r = fn_5390c(h, 0, (port << 16) | 0x10, 0);
            ret = r as u64;
            if r < 0 {
                return Err(r);
            }
            shift += 3;
        }
        Ok(ret)
    }
}

/// 0x153a0: `(args)`: pops a handle and runs 0x1517c on it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_153a0")]
#[unsafe(link_section = ".text.fn_153a0")]
pub unsafe extern "C" fn router_ports_cmd(args: u64) -> u64 {
    unsafe { fn_1517c(fn_32cbc(args)) }
}

/// 0x153c4: `(args, remote)`: prints a router's or hub's local register table (16 words from 0x638100 or 0x70100) and its meta table (32 words from 0x638000 or 0x70000),
/// four to a line as the low 24 bits of each. With `remote` zero it reads the node's own hub through the window; otherwise it pops a handle and reads through 0x53954,
/// deciding hub or router from the low nibble of the register at 0x600000. A failed read in the second table reports the code the last good read of the first left, as SGI's does. SGI's code reads two stack words nobody wrote on the local path; they only feed a handle that path never uses.
#[inline(never)]
#[unsafe(export_name = "rb_fn_153c4")]
#[unsafe(link_section = ".text.fn_153c4")]
pub unsafe extern "C" fn reg_tables(args: u64, remote: u64) -> u64 {
    unsafe {
        match tables_body(args, remote != 0) {
            Ok(r) => r,
            Err(e) => fn_57844(B2 + 17352, fn_24008(e as u64)),
        }
    }
}

#[inline(always)]
unsafe fn tables_body(args: u64, remote: bool) -> Result<u64, i64> {
    unsafe {
        let mut h = 0u64;
        let mut hub = true;
        let mut stored = 0i64;
        if remote {
            h = fn_32cbc(args);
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
            fn_57844(if table == 0 { B2 + 17384 } else { B2 + 17448 }, which);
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
                ret = fn_57844(B2 + 17424, pre, i, v & 0xFF_FFFF, post);
            }
        }
        Ok(ret)
    }
}

/// 0x15770: `(args, set)`: with `set`, pops a value into the 32-bit field at +16 of the record `args` points to at +8; otherwise prints it as `maxerr`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_15770")]
#[unsafe(link_section = ".text.fn_15770")]
pub unsafe extern "C" fn max_errors(args: u64, set: u64) -> u64 {
    unsafe {
        if set != 0 {
            let v = fn_32cbc(args);
            wr32(rd64(args + 8) + 16, v as u32);
            v
        } else {
            fn_57844(B2 + 17336, rd32(rd64(args + 8) + 16) as i32 as i64 as u64)
        }
    }
}
