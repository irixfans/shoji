//! Work package cpu-new-02: the KLCONFIG component walkers, the memory-bank percent lines and a few promlog and slot helpers
//! (flash 0x08868-0x0c278). Spec: docs/research/specs/spec-ip27prom-nw02.md. Every function here is Rust.

#![allow(dead_code, unused_unsafe)]

use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr64};

/// Base of the string pool the printf-style calls read their formats from (flash text through the mapped window).
const K: u64 = 0xC000_0000_1FC6_DFE8;
/// A second pool base for the strings at 0x1fc6xxxx.
const G: u64 = 0xC000_0000_1FC6_5FE8;
/// The pool base 0x1fc5dfe8, whose offset 1020 holds a lone newline.
const H: u64 = 0xC000_0000_1FC5_DFE8;
/// A node record's component table lives in node memory; entries carry a 32-bit offset that is added to the node's nasid bits.
const TAG: u64 = 0x9600_0000_0000_0000;
const MASK: u64 = 0x0000_00ff_ffff_ffff;
/// The PROM's RAM data block, and the five 168-byte slots at +0xb3a0.
const CELL: u64 = 0xC000_0000_1FCD_DDD0;
const SLOTS: u64 = CELL + 0xb3a0;
const PLOG_MAGIC: u32 = 0x504c_4f47;

unsafe extern "C" {
    fn fn_1be24(ctx: u64, a1: u64, a2: u64, n: u64) -> i64;
    fn fn_1be78(ctx: u64, a1: u64, a2: u64) -> i64;
    fn fn_1c09c(code: u64) -> u64;
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_117e8(fmt: u64, ...) -> u64;
    fn fn_53d30(a: u64, b: u64);
    fn fn_53c2c(a: u64, b: u64);
    fn fn_53b14(a: u64, b: u64);
    fn fn_53a70(a: u64, b: u64);
    fn fn_09124(a: u64, b: u64) -> i64;
    fn fn_5399c(a: u64, b: u64) -> u64;
    fn fn_08ff0(a: u64, b: u64, c: u64);
    fn fn_15be8(a: u64, b: u64, c: u64, d: u64);
    fn fn_158dc(a: u64, b: u64);
    fn fn_54924(a: u64, buf: *mut u8);
    fn fn_08c5c(level: u64, fmt: u64, a2: u64, a3: u64, a4: u64, a5: u64);
    fn fn_09310(nasid: u64, blk: u64, ctx: u64) -> u64;
    fn fn_09418(sub: u64);
    fn fn_091a8(sub: u64);
    fn fn_0817c(a: u64, b: u64, c: u64);
    fn fn_080e4(a: u64, b: u64, c: u64);
    fn fn_0bf00(slot: u64, key: u64) -> u64;
    fn fn_0bf60(key: u64) -> u64;
    fn fn_0c13c(p: u64) -> u64;
    fn fn_0c0ac(p: u64) -> u64;
    fn fn_0ae1c(ctx: u64, i: u64, a2: u64, a3: u64);
    fn fn_0b53c(code: u64, a: u64, b: u64) -> u64;
    fn fn_12c94(ctx: u64) -> i64;
    fn fn_0a630(ctx: u64, i: u64, buf: *mut u32) -> i64;
    fn fn_0a588(ctx: u64, x: u64, buf: *mut u32) -> i64;
    fn fn_0a6a4(ctx: u64);
    fn fn_47364(buf: *mut u32, fill: u64, n: u64);
}

#[inline(always)]
fn sx(v: u32) -> u64 {
    v as i32 as i64 as u64
}

/// The node address a table word names: offset plus the node's own nasid bits, forced into node memory.
#[inline(always)]
unsafe fn comp(base: u64, hi: u64, off: u64) -> u64 {
    (sx(unsafe { rd32(base + off) }).wrapping_add(hi) & MASK) | TAG
}

/// Calls `each(entry, hi)` for every component of `node`; the count is read again after an entry that ran a handler.
#[inline(always)]
unsafe fn walk(node: u64, mut each: impl FnMut(u64, u64) -> bool) {
    let hi = ((node >> 32) & 0xff) << 32;
    let mut n = unsafe { rd8(node + 23) } as u64;
    let mut i = 0u64;
    if n == 0 {
        return;
    }
    loop {
        let e = unsafe { comp(node, hi, 36 + 4 * i) };
        if each(e, hi) {
            n = unsafe { rd8(node + 23) } as u64;
        }
        i += 1;
        if i >= n {
            break;
        }
    }
}

/// 0x0a588: `(ctx, x, a2)`: asks 0x1be24 for the record at `(ctx+104 + x) << 16` and prints the promlog error and returns -1 when it fails, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0a588")]
#[unsafe(link_section = ".text.fn_0a588")]
pub unsafe extern "C" fn promlog_read_header(ctx: u64, x: u64, a2: u64) -> i64 {
    let pos = (unsafe { rd32(ctx + 104) }).wrapping_add(x as u32) << 16;
    let r = unsafe { fn_1be24(ctx, sx(pos), a2, 28) };
    if r < 0 {
        let t = unsafe { fn_1c09c(r as u64) };
        unsafe { fn_57844(K + 7176, x, t) };
        return -1;
    }
    0
}

/// 0x09310: `(nasid, blk, ctx)`: refreshes four Hub register blocks of node `nasid` (-1 is the local node) into `blk` (+392 when bit 0 of `ctx+12` is set), then, if 0x9124 gives 3 or more, writes a record from `blk+788`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_09310")]
#[unsafe(link_section = ".text.fn_09310")]
pub unsafe extern "C" fn hub_blocks_refresh(nasid: u64, blk: u64, ctx: u64) -> u64 {
    let out = if unsafe { rd32(ctx + 12) } & 1 != 0 { blk + 392 } else { blk };
    let hub = if nasid == u64::MAX { 0x9200_0000_0100_0000 } else { (nasid << 32).wrapping_add(0x9200_0000_0180_0000) };
    unsafe {
        fn_53d30(hub, out + 8);
        fn_53c2c(hub, out + 88);
        fn_53b14(hub, out + 168);
        fn_53a70(hub, out + 360);
    }
    let n = (hub >> 32) & 0xff;
    let r = unsafe { fn_09124(n, 17) };
    if r < 3 {
        return r as u64;
    }
    let v = sx(unsafe { rd32(blk + 788) }).wrapping_add(n << 32);
    unsafe { fn_5399c(hub, (v & MASK) | TAG) }
}

/// 0x0947c: `(a0, node, a2)`: for each component of type 4 calls 0x8ff0 with its sub-record at +48.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0947c")]
#[unsafe(link_section = ".text.fn_0947c")]
pub unsafe extern "C" fn walk_type4(a0: u64, node: u64, a2: u64) {
    unsafe {
        walk(node, |e, hi| {
            if rd8(e) != 4 {
                return false;
            }
            fn_08ff0(a0, comp(e, hi, 48), a2);
            true
        })
    }
}

/// 0x09578: `(a0, node, a2)`: for each component of type 5 calls 0x15be8 with its sub-record at +48 and its flags byte at +24 without bit 4.
#[inline(never)]
#[unsafe(export_name = "rb_fn_09578")]
#[unsafe(link_section = ".text.ovf.fn_09578")]
pub unsafe extern "C" fn walk_type5(a0: u64, node: u64, a2: u64) {
    unsafe {
        walk(node, |e, hi| {
            if rd8(e) != 5 {
                return false;
            }
            let sub = comp(e, hi, 48);
            fn_15be8(a0, sub, rd8(e + 24) as u64 & !0x10, a2);
            true
        })
    }
}

/// 0x08868: `(node, x)`: prints the node's slot line (name from 0x54924, board number at +14), then calls 0x158dc for each type 5 component.
#[inline(never)]
#[unsafe(export_name = "rb_fn_08868")]
#[unsafe(link_section = ".text.ovf.fn_08868")]
pub unsafe extern "C" fn print_node_walk5(node: u64, x: u64) {
    let mut buf = MaybeUninit::<[u8; 104]>::uninit();
    unsafe {
        fn_54924(rd8(node + 10) as u64, buf.as_mut_ptr() as *mut u8);
        fn_08c5c(2, K + 2176, K + 5488, rd16(node + 14) as i16 as i64 as u64, buf.as_mut_ptr() as u64, 0);
        walk(node, |e, hi| {
            if rd8(e) != 5 {
                return false;
            }
            fn_158dc(comp(e, hi, 48), x);
            true
        })
    }
}

/// 0x08998: `(node, x)`: prints the node's line, then for each component of type 1 whose sub-record has a nonzero word at +32 calls 0x817c, and for type 2 calls 0x80e4.
#[inline(never)]
#[unsafe(export_name = "rb_fn_08998")]
#[unsafe(link_section = ".text.ovf.fn_08998")]
pub unsafe extern "C" fn print_node_walk12(node: u64, x: u64) {
    let mut buf = MaybeUninit::<[u8; 104]>::uninit();
    unsafe {
        fn_54924(rd8(node + 10) as u64, buf.as_mut_ptr() as *mut u8);
        fn_08c5c(2, K + 2176, G + 27480, rd16(node + 14) as i16 as i64 as u64, buf.as_mut_ptr() as u64, 0);
        walk(node, |e, hi| match rd8(e) {
            1 => {
                let sub = comp(e, hi, 48);
                if rd32(sub + 32) == 0 {
                    return false;
                }
                fn_0817c(sub, rd8(e + 24) as u64, x);
                true
            }
            2 => {
                fn_080e4(comp(e, hi, 48), x, rd16(node + 32) as i16 as i64 as u64);
                true
            }
            _ => false,
        })
    }
}

/// 0x0ae1c: `(ctx, i, a2, a3)`: prints the percent line for entry `i` (code at +8, count at +12) of a memory-bank report: the code 271 names a bank pair or a DIMM bank list by the machine's mode word, -1 a bare name.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0ae1c")]
#[unsafe(link_section = ".text.fn_0ae1c")]
pub unsafe extern "C" fn print_bank_percent(ctx: u64, i: u64, a2: u64, a3: u64) {
    let e = ctx + 8 * i;
    let code = unsafe { rd32(e + 8) };
    let n = sx(unsafe { rd32(e + 12) });
    let pct = unsafe { rd8(ctx + 48) } as u64;
    if code == 271 {
        let small = (n as i64) < 4;
        if unsafe { rd32(0x9000_0000_1000_0090) } == 0 {
            unsafe {
                let name = fn_0b53c(sx(code), a2, a3);
                fn_117e8(K + 23256, name, sx(unsafe { rd32(e + 12) }));
                let c = if small { 88 } else { 89 };
                fn_117e8(K + 23272, c, n, c, n, c, n);
                fn_117e8(K + 23304, pct);
            }
        } else if !small {
            unsafe {
                let name = fn_0b53c(sx(code), a2, a3);
                fn_117e8(K + 23232, name, sx(rd32(e + 12)), pct);
            }
        } else {
            unsafe {
                let name = fn_0b53c(sx(code), a2, a3);
                let d = (n as u32).wrapping_add(n as u32);
                fn_117e8(K + 23176, name, sx(rd32(e + 12)), sx(d.wrapping_add(1)), sx(d.wrapping_add(2)), pct);
            }
        }
    } else if code == u32::MAX {
        unsafe {
            let name = fn_0b53c(sx(rd32(e)), a2, a3);
            fn_117e8(K + 23096, name, pct);
        }
    } else {
        unsafe { fn_117e8(K + 23136) };
    }
}

/// 0x0b034: `(ctx, i, a2, a3)`: prints the percent line for entry `i` by its code: 291 a named slot, 292 a bridge name, 288 a bare name, -1 the bridge itself.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0b034")]
#[unsafe(link_section = ".text.fn_0b034")]
pub unsafe extern "C" fn print_slot_percent(ctx: u64, i: u64, a2: u64, a3: u64) {
    let e = ctx + 8 * i;
    let code = unsafe { rd32(e + 8) };
    let pct = unsafe { rd8(ctx + 48) } as u64;
    unsafe {
        match code {
            291 => {
                let name = fn_0b53c(sx(code), a2, a3);
                fn_117e8(K + 23056, name, sx(rd32(e + 12)), pct);
            }
            292 => {
                let name = fn_0b53c(sx(code), a2, a3);
                fn_117e8(K + 23072, name, pct);
            }
            288 => {
                let name = fn_0b53c(sx(code), a2, a3);
                fn_117e8(K + 23096, name, pct);
            }
            u32::MAX => {
                fn_117e8(K + 23112, pct);
            }
            _ => {
                fn_117e8(K + 23136);
            }
        }
    }
}

/// 0x0b460: `(ctx, i, a2, a3)`: prints the CPU percent line for entry `i`: the letter is `a` when the word at +4 is zero, else `b`; a code of -1 prints no name.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0b460")]
#[unsafe(link_section = ".text.fn_0b460")]
pub unsafe extern "C" fn print_cpu_percent(ctx: u64, i: u64, a2: u64, a3: u64) {
    let e = ctx + 8 * i;
    let letter = if unsafe { rd32(e + 4) } != 0 { 98 } else { 97 };
    unsafe { fn_117e8(K + 23152, letter) };
    let code = sx(unsafe { rd32(e + 8) });
    let pct = unsafe { rd8(ctx + 48) } as u64;
    unsafe {
        if code == u64::MAX {
            fn_117e8(K + 23160, pct);
        } else {
            let name = fn_0b53c(code, a2, a3);
            fn_117e8(K + 23096, name, pct);
        }
    }
}

/// 0x0bf60: `(key)`: finds the first of the five 168-byte slots 0xbf00 reports as 2 for `key` and overwrites it with the 168 bytes at `key`; 1 then, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0bf60")]
#[unsafe(link_section = ".text.fn_0bf60")]
pub unsafe extern "C" fn slot_replace(key: u64) -> u64 {
    let mut k = 0;
    while k < 5 {
        let slot = SLOTS + 168 * k;
        if unsafe { fn_0bf00(slot, key) } == 2 {
            for j in 0..21 {
                unsafe { wr64(slot + 8 * j, rd64(key + 8 * j)) };
            }
            return 1;
        }
        k += 1;
    }
    0
}

/// 0x0c01c: `(key)`: 0 when 0xbf60 replaced a slot; else the slot whose byte at +48 is largest (the first of equals).
#[inline(never)]
#[unsafe(export_name = "rb_fn_0c01c")]
#[unsafe(link_section = ".text.fn_0c01c")]
pub unsafe extern "C" fn slot_highest(key: u64) -> u64 {
    if unsafe { fn_0bf60(key) } != 0 {
        return 0;
    }
    let mut best = SLOTS;
    for k in 0..5 {
        let e = SLOTS + 168 * k;
        if unsafe { rd8(best + 48) } < unsafe { rd8(e + 48) } {
            best = e;
        }
    }
    best
}

/// 0x0c278: `(p)`: 1 unless 0xc13c accepts the 24-byte record indexed by `p[0]` and 0xc0ac then rejects the 12-byte record indexed by `p[1]`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0c278")]
#[unsafe(link_section = ".text.fn_0c278")]
pub unsafe extern "C" fn pair_check(p: u64) -> u64 {
    const B: u64 = 0xC000_0000_1FC7_4CC8;
    let i = sx(unsafe { rd32(p) });
    if unsafe { fn_0c13c(B.wrapping_add(i.wrapping_mul(24)).wrapping_add(0x64ce8)) } == 0 {
        return 1;
    }
    let j = sx(unsafe { rd32(p + 4) });
    (unsafe { fn_0c0ac(B.wrapping_add(j.wrapping_mul(12)).wrapping_add(0x65348)) } == 1) as u64
}

/// 0x0ab68: `(ctx, flag)`: with `flag` zero asks 0x12c94 twice and returns the first failure or the second result; otherwise reads the two promlog headers, takes the larger valid sequence number, rewrites the header with its successor and reads it back.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0ab68")]
#[unsafe(link_section = ".text.ovf.fn_0ab68")]
pub unsafe extern "C" fn promlog_start(ctx: u64, flag: u64) -> i64 {
    if flag == 0 {
        let r = unsafe { fn_12c94(ctx) };
        if r < 0 {
            return r;
        }
        return unsafe { fn_12c94(ctx) };
    }
    let mut b0 = MaybeUninit::<[u32; 8]>::uninit();
    let mut b1 = MaybeUninit::<[u32; 8]>::uninit();
    let (p0, p1) = (b0.as_mut_ptr() as *mut u32, b1.as_mut_ptr() as *mut u32);
    // The rebuilt 0xa630 is visible to the compiler and always returns 0; hide it so the failure checks stay.
    let rd_header: unsafe extern "C" fn(u64, u64, *mut u32) -> i64 = core::hint::black_box(fn_0a630);
    let r = unsafe { rd_header(ctx, 0, p0) };
    if r < 0 {
        return r;
    }
    let r = unsafe { rd_header(ctx, 1, p1) };
    if r < 0 {
        return r;
    }
    let (m0, s0, m1, s1) = unsafe {
        (
            core::ptr::read_volatile(p0.add(4)),
            core::ptr::read_volatile(p0.add(6)),
            core::ptr::read_volatile(p1.add(4)),
            core::ptr::read_volatile(p1.add(6)),
        )
    };
    let seq = if m0 == PLOG_MAGIC {
        if m1 == PLOG_MAGIC && s1 >= s0 { s1 } else { s0 }
    } else if m1 == PLOG_MAGIC {
        s1
    } else {
        0
    };
    unsafe {
        fn_47364(p0, 255, 28);
        core::ptr::write_volatile(p0.add(5), 1);
        core::ptr::write_volatile(p0.add(4), PLOG_MAGIC);
        core::ptr::write_volatile(p0.add(6), seq.wrapping_add(1));
    }
    let sh = unsafe { rd32(ctx + 104) };
    let size = sx((1u32 << (sh.wrapping_add(2) & 31)).wrapping_sub(1u32 << (sh & 31)));
    let r = unsafe { fn_1be78(ctx, size, sx(1u32 << (sh & 31))) };
    if r < 0 {
        let t = unsafe { fn_1c09c(r as u64) };
        unsafe { fn_57844(K + 7216, t) };
        return -1;
    }
    unsafe {
        wr32(ctx + 112, 0);
        fn_0a6a4(ctx);
        let v = rd32(ctx + 116);
        wr32(ctx + 132, v);
        let r = fn_0a588(ctx, 0, p0);
        if r < 0 {
            return r;
        }
    }
    0
}

/// 0x0b19c: `(ctx, i, a2, a3)`: the percent line for entry `i` by its code: 266, 268 and 269 a hub name, 267 the bank line of 0xae1c when the next entry's code is 270 (a hub name when it is -1), -1 a bare name, and 293, 295 and 296 a blank line and a fixed fault text; any other prints the undefined text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0b19c")]
#[unsafe(link_section = ".text.fn_0b19c")]
pub unsafe extern "C" fn print_hub_percent(ctx: u64, i: u64, a2: u64, a3: u64) {
    let e = ctx + 8 * i;
    let code = unsafe { rd32(e + 8) } as i32;
    let pct = unsafe { rd8(ctx + 48) } as u64;
    unsafe {
        match code {
            266 | 268 | 269 => {
                let name = fn_0b53c(code as i64 as u64, a2, a3);
                fn_117e8(K + 23392, name, pct);
            }
            267 => {
                let next = rd32(e + 16) as i32;
                if next == 270 {
                    fn_0ae1c(ctx, i + 2, a2, a3);
                } else if next == -1 {
                    let name = fn_0b53c(267, a2, a3);
                    fn_117e8(K + 23392, name, pct);
                } else {
                    fn_117e8(K + 23136);
                }
            }
            -1 => {
                let name = fn_0b53c(sx(rd32(e)), a2, a3);
                fn_117e8(K + 23640, name, pct);
            }
            293 => {
                fn_117e8(H + 1020);
                fn_117e8(K + 23336, pct);
            }
            295 => {
                fn_117e8(H + 1020);
                fn_117e8(K + 23416, pct);
            }
            296 => {
                fn_117e8(H + 1020);
                fn_117e8(K + 23528, pct);
            }
            _ => {
                fn_117e8(K + 23136);
            }
        }
    }
}

/// 0x0857c: `(node)`: prints the router's heading, then for each type 9 component the six error-status doublewords of its sub-record (at +16, +24 ... +56), each as a line and one line per set field. The heading's fourth printed value is whatever register SGI left; this passes 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0857c")]
#[unsafe(link_section = ".text.ovf.fn_0857c")]
pub unsafe extern "C" fn print_router_errors(node: u64) {
    let mut buf = MaybeUninit::<[u8; 104]>::uninit();
    unsafe {
        fn_54924(rd8(node + 10) as u64, buf.as_mut_ptr() as *mut u8);
        fn_08c5c(2, K + 6856, G + 17416, rd16(node + 14) as i16 as i64 as u64, buf.as_mut_ptr() as u64, 0);
        fn_08c5c(3, K + 6888, 0, 0, 0, 0);
        walk(node, |e, hi| {
            if rd8(e) != 9 {
                return false;
            }
            let sub = comp(e, hi, 48);
            let mut at = sub;
            let mut port = 1u64;
            loop {
                let v = rd64(at + 16);
                if v != 0 {
                    fn_08c5c(4, K + 6928, port, v, 0, 0);
                    if v & (1 << 33) != 0 {
                        fn_08c5c(5, K + 6976, port, 0, 0, 0);
                    }
                    if v & (1 << 32) != 0 {
                        fn_08c5c(5, K + 7016, port, 0, 0, 0);
                    }
                    if v & 0xf000_0000 != 0 {
                        fn_08c5c(5, K + 6416, port, (v >> 28) & 0xf, 0, 0);
                    }
                    if v & 0x0f00_0000 != 0 {
                        fn_08c5c(5, K + 6464, port, (v >> 24) & 0xf, 0, 0);
                    }
                    if v & 0x00ff_0000 != 0 {
                        fn_08c5c(37, K + 6512, port, (v >> 16) & 0xff, 0, 0);
                    }
                    if v & 0xff00 != 0 {
                        fn_08c5c(37, K + 6544, port, (v >> 8) & 0xff, 0, 0);
                    }
                    if v & 0xff != 0 {
                        fn_08c5c(37, K + 6584, port, v & 0xff, 0, 0);
                    }
                }
                at += 8;
                port += 1;
                if at == sub + 48 {
                    break;
                }
            }
            true
        })
    }
}

/// 0x09680: `(a0, node, ctx)`: for each type 1 component calls 0x9418 on its sub-record when bit 2 of `ctx+12` is set; for each type 2 calls 0x9310(a0, sub-record, ctx) and then 0x91a8 when that bit is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_09680")]
#[unsafe(link_section = ".text.fn_09680")]
pub unsafe extern "C" fn walk_hub_blocks(a0: u64, node: u64, ctx: u64) {
    unsafe {
        walk(node, |e, hi| match rd8(e) {
            1 => {
                if rd32(ctx + 12) & 4 == 0 {
                    return false;
                }
                fn_09418(comp(e, hi, 48));
                true
            }
            2 => {
                let sub = comp(e, hi, 48);
                fn_09310(a0, sub, ctx);
                if rd32(ctx + 12) & 4 != 0 {
                    fn_091a8(sub);
                }
                true
            }
            _ => false,
        })
    }
}
