//! Work package am: the board lookup and the link walk of slice 6 (flash 0x3a2d0, 0x3b844). Spec: docs/research/specs/spec-ip27prom-am.md.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr64};

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

unsafe extern "C" {
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_45884(rec: u64, kind: u64) -> u64;
    fn fn_474a8(a: u64, b: u64, c: u64) -> u64;
    fn fn_3b6d0(a: u64, b: u64);
    fn fn_3b094(blk: u64, a: u64, b: u64, port: u64);
    fn fn_3b564(blk: u64, a: u64, b: u64, port: u64);
}

/// 0x3a2d0: `(nasid, out1, out2)`: looks up the node's board of kind 65 in the list its range's table names (0x45884), then that board's own record
/// (0x474a8, kind 4). Stores the first at `*out1` and the second at `*out2` when the pointer is not null. Gives 0, or -1 when either is missing.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a2d0")]
#[unsafe(link_section = ".text.fn_3a2d0")]
pub unsafe extern "C" fn find_board(nasid: u64, out1: u64, out2: u64) -> i64 {
    unsafe {
        let node = nasid << 32;
        let base = 0x9600_0000_0000_0000u64.wrapping_add(node);
        let tbl = rd64((base | 0x2000) + 72) & 0xff_ffff_ffff;
        let w = rd32((base | tbl) + 20) as i32 as i64 as u64;
        let list = if w != 0 { 0x9600_0000_0000_0000 | (w.wrapping_add(node) & 0xff_ffff_ffff) } else { 0 };
        let board = fn_45884(list, 65);
        if board == 0 {
            return -1;
        }
        let rec = fn_474a8(board, 0, 4);
        if rec == 0 {
            return -1;
        }
        if out1 != 0 {
            wr64(out1, board);
        }
        if out2 != 0 {
            wr64(out2, rec);
        }
        0
    }
}

/// 0x3b844: `(blk, key)`: walks the table's entries. A hub (kind 1) whose byte +40 equals `key`, with bit 31 of its flag word clear, a neighbour (+48) and
/// bit 1 of byte +51 clear, goes to 0x3b6d0 with its own base and the neighbour's. A router (kind 2) whose byte +161 equals `key` goes through its six
/// port records (16 bytes apart from its own base, a neighbour halfword at +64 and flags at +67): a neighbour that is a hub with bit 31 clear goes to 0x3b564
/// and one that is a router to 0x3b094, with the port's number, and one of another kind prints a line. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3b844")]
#[unsafe(link_section = ".text.ovf.fn_3b844")]
pub unsafe extern "C" fn walk_links(blk: u64, key: u64) -> i64 {
    unsafe {
        let mut i = 0i64;
        let mut count = rd32(blk + 8) as i32 as i64;
        let mut e = blk;
        while i < count {
            let kind = rd8(e + 32);
            if kind == 1 {
                let b = rd8(e + 40) as u64;
                let nb = rd16(e + 48) as i16 as i64;
                if key == b && rd32(e + 36) & 0x8000_0000 == 0 && nb != -1 && rd8(e + 51) & 2 == 0 {
                    fn_3b6d0(e + 32, blk + ((nb as u64) << 9) + 32);
                }
            } else if kind == 2 && key == rd8(e + 161) as u64 {
                let mut port = 1u64;
                let mut p = e;
                while p != e + 96 {
                    let nb = rd16(p + 64) as i16 as i64;
                    if nb != -1 && rd8(p + 67) & 2 == 0 {
                        let n = blk + ((nb as u64) << 9);
                        match rd8(n + 32) {
                            1 => {
                                if rd32(n + 36) & 0x8000_0000 == 0 {
                                    fn_3b564(blk, e + 32, n + 32, port);
                                }
                            }
                            2 => fn_3b094(blk, e + 32, n + 32, port),
                            _ => {
                                fn_57844(g!(-31200) + 24024);
                            }
                        }
                    }
                    p += 16;
                    port += 1;
                }
            }
            count = rd32(blk + 8) as i32 as i64;
            i += 1;
            e += 512;
        }
        0
    }
}
