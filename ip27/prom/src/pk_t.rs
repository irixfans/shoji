//! Work package t: the node's identity chip read and the memory letter-pattern check, and their helpers.
//! Spec: docs/research/specs/spec-ip27prom-t.md.

#![allow(dead_code)]

use core::mem::MaybeUninit;

use crate::hw::{rd32, rd64, wr32, wr64, wr8};

unsafe extern "C" {
    fn fn_3e054(ctx: u64, bus: u64, a: u64) -> i64;
    fn fn_3ded8(ctx: u64, id: u64, family: u64, crc: u64) -> i64;
    fn fn_3de5c(ctx: u64, command: u64) -> i64;
    fn fn_3ddf0(ctx: u64) -> i64;
    fn fn_3dd68(byte: u64, crc: u64);
    fn fn_3e4c0(addr: u64) -> u64;
    fn fn_3e07c(bus: u64, a: u64, out: u64) -> i64;
    fn fn_3e3d8(word: u64, a1: u64, out: u64) -> i64;
    fn fn_57844(fmt: u64, ...) -> u64;
}

/// String base in flash (the gp table's second entry) and the lines these routines print.
const POOL_C: u64 = 0xc000_0000_1fc6_dfe8;
const MSG_NO_BUFFER: u64 = POOL_C + 17672;
const MSG_BUS_A: u64 = POOL_C + 17712;
const MSG_BUS_B: u64 = POOL_C + 17752;
const MSG_NO_OUT: u64 = POOL_C + 17800;
const MSG_RETRY: u64 = POOL_C + 17848;
const MSG_LETTERS_HEAD: u64 = POOL_C + 9144;
const MSG_LETTERS_BAD: u64 = POOL_C + 9192;
const MSG_LETTERS_TAIL: u64 = POOL_C + 9248;
/// The address the identity chip's table lives at (0x05bc8 in the mapped window).
const BUS_TABLE: u64 = 0xc000_0000_1fc0_5bc8;
/// A halfword CRC of the 1-wire chip's reply that means the reply is intact.
const CRC_GOOD: u16 = 0xb001;

/// 0x3e3d8: reads the node's identity chip (0x3e07c on the table at 0x05bc8) into the 6 bytes at `out`, up to twice;
/// gives the last answer. `*out_word` is first set to 0x200000 (a missing pointer prints a line).
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e3d8")]
#[unsafe(link_section = ".text.ovf.fn_3e3d8")]
pub unsafe extern "C" fn read_identity(a0: u64, word: u64, a2: u64) -> i64 {
    unsafe {
        if word != 0 {
            wr32(word, 0x20_0000);
        } else {
            fn_57844(MSG_NO_OUT);
        }
        let mut tries = 0;
        loop {
            let r = fn_3e07c(BUS_TABLE, a0, a2);
            if r == 0 {
                return 0;
            }
            tries += 1;
            if tries == 2 {
                fn_57844(MSG_RETRY, r as u64);
                return r;
            }
        }
    }
}

/// 0x3e07c: reads the 1-wire chip's 6-byte serial into `out`: probe, chip identifiers of a known family, command 0xf0, 14 bytes,
/// checks (first 141, second 10, CRC 0xb001 twice), else the next chip. Serial = bytes 11 down to 6.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e07c")]
#[unsafe(link_section = ".text.ovf.fn_3e07c")]
pub unsafe extern "C" fn read_serial(bus: u64, a: u64, out: u64) -> i64 {
    unsafe {
        let mut ctx = MaybeUninit::<[u64; 12]>::uninit();
        let mut reply = [0u8; 16];
        let mut id = [0u8; 8];
        let mut crc: u16 = 0;
        let c = ctx.as_mut_ptr() as u64;
        if out == 0 {
            fn_57844(MSG_NO_BUFFER);
            return 6;
        }
        let r = fn_3e054(c, bus, a);
        if r != 0 {
            if r <= 0 {
                return r;
            }
            fn_57844(MSG_BUS_A);
            fn_57844(MSG_BUS_B);
            return 4;
        }
        loop {
            let r = fn_3ded8(c, id.as_mut_ptr() as u64, id.as_mut_ptr().add(6) as u64, id.as_mut_ptr().add(7) as u64);
            if r != 0 {
                return r;
            }
            let family = core::ptr::read_volatile(id.as_ptr().add(6));
            let known = matches!(family, 4 | 6 | 8 | 9 | 10 | 12 | 137 | 145);
            if !known {
                continue;
            }
            let r = fn_3de5c(c, 240);
            if r < 0 {
                return r;
            }
            let r = fn_3de5c(c, 0);
            if r < 0 {
                return r;
            }
            let r = fn_3de5c(c, 0);
            if r < 0 {
                return r;
            }
            let mut i = 0;
            while i < 14 {
                let r = fn_3ddf0(c);
                if r < 0 {
                    return r;
                }
                core::ptr::write_volatile(reply.as_mut_ptr().add(i), r as u8);
                i += 1;
            }
            crc = 0;
            let mut p = 0;
            while p < 13 {
                fn_3dd68(core::ptr::read_volatile(reply.as_ptr().add(p + 1)) as u64, &mut crc as *mut u16 as u64);
                p += 1;
            }
            if core::ptr::read_volatile(reply.as_ptr()) != 141 || core::ptr::read_volatile(&crc) != CRC_GOOD || reply[1] != 10 {
                continue;
            }
            crc = 0;
            p = 0;
            while p < 13 {
                fn_3dd68(core::ptr::read_volatile(reply.as_ptr().add(p + 1)) as u64, &mut crc as *mut u16 as u64);
                p += 1;
            }
            if core::ptr::read_volatile(&crc) != CRC_GOOD {
                continue;
            }
            let mut n = 0;
            while n < 6 {
                wr8(out + n, reply[11 - n as usize]);
                n += 1;
            }
            return 0;
        }
    }
}


/// 0x3e4d8: checks the 126 doublewords 0x3e87c wrote at `base + index * 2048 + 1024` (four consecutive letters, low half 0xc0c0c0c0
/// under that mask); stops after four bad ones or, without `go_on`, the first. Gives the count; `verbose` prints.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e4d8")]
#[unsafe(link_section = ".text.ovf.fn_3e4d8")]
pub unsafe extern "C" fn check_letters(verbose: u64, go_on: u64, base: u64, index: u64, id: u64) -> u64 {
    unsafe {
        let mut s0 = base.wrapping_add((((index as u32) << 8) as i32 as i64 as u64) << 3);
        let letter0 = (index as u32).wrapping_add(65) as i32 as i64 as u64;
        if verbose != 0 {
            fn_57844(MSG_LETTERS_HEAD, id, letter0, s0.wrapping_add(1024));
        }
        let end = s0.wrapping_add(1008);
        let mut j: u32 = 0;
        let mut errs: u32 = 0;
        let mut k: u64 = 0;
        loop {
            let x = if k == 12 { 0 } else { k };
            let expected = 0xc0c0_c0c0u64
                | (x + 65) << 32
                | (x + 66) << 40
                | (x + 67) << 48
                | (x + 68) << 56;
            let observed = 0xffff_ffff_c0c0_c0c0u64 & rd64(s0.wrapping_add(1024));
            if observed == expected {
                s0 = s0.wrapping_add(8);
                j = j.wrapping_add(1);
                k = x + 4;
                if !(s0 < end) || !(errs < 4) {
                    break;
                }
                continue;
            }
            errs += 1;
            if verbose == 0 {
                if go_on == 0 {
                    break;
                }
                s0 = s0.wrapping_add(8);
                j = j.wrapping_add(1);
                k = x + 4;
                if !(s0 < end) || !(errs < 4) {
                    break;
                }
                continue;
            }
            fn_57844(MSG_LETTERS_BAD, id, letter0, expected, observed, j as u64);
            if go_on == 0 {
                break;
            }
            k = x + 4;
            j = j.wrapping_add(1);
            if !((j as i32) < 126) {
                break;
            }
            s0 = s0.wrapping_add(8);
            if !(errs < 4) {
                break;
            }
        }
        if errs == 0 {
            return 0;
        }
        if verbose != 0 {
            fn_57844(MSG_LETTERS_TAIL, id, errs as u64, j as u64);
        }
        errs as u64
    }
}

/// 0x3e6c8: sets up a node's Hub request block at `rec` from 0x3e4c0 of `addr` and the Hub register at +0x20 of the node's I/O
/// window, plus constants at +204, +184, +232, +212 and +28.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e6c8")]
#[unsafe(link_section = ".text.ovf.fn_3e6c8")]
pub unsafe extern "C" fn setup_request_block(rec: u64, addr: u64) {
    unsafe {
        let a = fn_3e4c0(addr);
        let node = (rec >> 32) & 0xff;
        wr32(rec + 180, a as u32);
        let reg = rd64((node << 32).wrapping_add(0x9200_0000_01c0_0000).wrapping_add(32));
        wr32(rec + 176, (((reg & 0xf) << 28) | ((a >> 32) & 0xff)) as u32);
        wr32(rec + 204, 4095);
        wr32(rec + 184, 0x1012_01ff);
        wr32(rec + 232, 4095);
        wr32(rec + 212, 0x1012_0014);
        wr32(rec + 28, !0);
    }
}

/// String base in flash (the gp table's first entry) for the lines the board-record builders print.
const POOL_B: u64 = 0xc000_0000_1fc6_5fe8;
const MSG_NO_ENTRY_A: u64 = POOL_B + 22632;
const MSG_NO_HEAP_A: u64 = POOL_B + 22688;
const MSG_NO_ENTRY_B: u64 = POOL_B + 22440;
const MSG_NO_HEAP_B: u64 = POOL_B + 22584;
const MSG_MATCH: u64 = POOL_B + 22488;
const MSG_NO_MATCH: u64 = POOL_B + 22536;
const NODE_RAM: u64 = 0x9600_0000_0000_0000;
const MASK40: u64 = u64::MAX >> 24;
/// The Hub I/O window's id register (+0x20008) in the block that `widget` shifted left 12 names.
const IO_ID: u64 = 0x2_0008;

unsafe extern "C" {
    fn fn_41d20(nasid: u64, rec: u64) -> u64;
    fn fn_41b8c(nasid: u64, kind: u64, size: u64) -> i64;
    fn fn_5ac1c() -> u64;
    fn fn_569cc(fmt: u64, ...) -> u64;
}

/// 0x3ed94: a new entry of type `ty` in board record `rec` (0x41d20; none prints a line and gives 0): kind 49, slot, node, the
/// ID byte of the block `base + slot * 4096`, words cleared, and a 32-byte allocation from heap 2 at +48.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ed94")]
#[unsafe(link_section = ".text.ovf.fn_3ed94")]
pub unsafe extern "C" fn new_board_entry(base: u64, rec: u64, slot: u64, ty: u64) -> u64 {
    unsafe {
        let node = core::ptr::read_volatile((rec + 32) as *const i16) as i64 as u64;
        let e = fn_41d20(node, rec);
        if e == 0 {
            fn_57844(MSG_NO_ENTRY_A, node);
            return 0;
        }
        wr8(e + 2, 49);
        wr8(e, ty as u8);
        wr64(e + 16, !0);
        crate::hw::wr16(e + 34, node as u16);
        wr8(e + 24, slot as u8);
        wr8(e + 32, (base >> 24) as u8);
        let id = rd32(base.wrapping_add(((slot as u32) << 12) as i32 as i64 as u64).wrapping_add(IO_ID));
        wr8(e + 64, 0);
        wr64(e + 40, 0);
        wr8(e + 3, id as u8);
        let mut p = e + 4;
        loop {
            wr32(p + 64, 0);
            if p == e + 64 {
                break;
            }
            p += 4;
        }
        let h = fn_41b8c(node, 2, 32);
        wr32(e + 48, h as u32);
        if h as i32 == -1 {
            fn_57844(MSG_NO_HEAP_A, node);
        }
        e
    }
}

/// 0x3f1a8: a pair of new entries (types 6 and 18) for board record `rec`, with the fields 0x3ed94 sets and a line, and bit 4 of
/// `rec`[9], when the node's table already holds a live node of this widget. Gives the entry or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3f1a8")]
#[unsafe(link_section = ".text.ovf.fn_3f1a8")]
pub unsafe extern "C" fn new_board_entry_pair(base: u64, rec: u64, slot: u64) -> u64 {
    unsafe {
        let node = core::ptr::read_volatile((rec + 32) as *const i16) as i64 as u64;
        let e = fn_41d20(node, rec);
        if e == 0 {
            fn_57844(MSG_NO_ENTRY_B, node);
            return 0;
        }
        let r1 = fn_5ac1c();
        let r2 = fn_5ac1c();
        let r3 = fn_5ac1c();
        let r4 = fn_5ac1c();
        let page = |n: u64| NODE_RAM.wrapping_add(n << 32) | 0x2000;
        let root = (rd64(page(r1) + 72) & MASK40) | NODE_RAM.wrapping_add(r2 << 32);
        let area = (rd64(page(r3) + 72) & MASK40) | NODE_RAM.wrapping_add(r4 << 32);
        let p = (rd32(root + 16) as i32 as i64 as u64).wrapping_add(area);
        let hi = base >> 24;
        if rd64(p) != 0 && core::ptr::read_volatile((p + 34) as *const u8) as u64 == hi & 0xff {
            fn_569cc(MSG_MATCH, hi & 0xff);
            let b = core::ptr::read_volatile((rec + 9) as *const u8);
            wr8(rec + 9, b | 0x10);
        } else {
            fn_569cc(MSG_NO_MATCH, hi & 0xff);
        }
        wr64(e + 16, !0);
        wr8(e + 2, 17);
        wr8(e, 6);
        wr8(e + 24, slot as u8);
        let id = rd32(base.wrapping_add(((slot as u32) << 12) as i32 as i64 as u64).wrapping_add(IO_ID));
        wr8(e + 3, id as u8);
        let n = |at: u64| core::ptr::read_volatile((rec + at) as *const i16) as u16;
        crate::hw::wr16(e + 76, 0);
        wr32(e + 100, !0);
        wr8(e + 96, 0);
        wr64(e + 88, !0);
        wr8(e + 74, 17);
        wr8(e + 72, 19);
        wr8(e + 32, hi as u8);
        crate::hw::wr16(e + 34, n(32));
        crate::hw::wr16(e + 132, 0);
        wr32(e + 156, !0);
        wr8(e + 152, 0);
        wr64(e + 144, !0);
        wr8(e + 130, 17);
        wr8(e + 128, 18);
        wr8(e + 75, 255);
        wr8(e + 104, hi as u8);
        crate::hw::wr16(e + 106, n(32));
        wr8(e + 131, id as u8);
        wr8(e + 160, hi as u8);
        crate::hw::wr16(e + 162, n(32));
        let h = fn_41b8c(node, 2, 32);
        wr32(e + 176, h as u32);
        if h as i32 == -1 {
            fn_57844(MSG_NO_HEAP_B, node);
        }
        e
    }
}

const MSG_NO_RECORD: u64 = POOL_B + 24840;
const MSG_NOT_A_BOARD: u64 = POOL_B + 24800;
const MSG_NO_SERIAL: u64 = POOL_B + 24728;
const MSG_NO_BOARD: u64 = POOL_B + 22032;
/// The machine word in the boot flash (offset 0x90, through the uncached window) and the option flags word at 0xa8.
const MACHINE_WORD: u64 = 0x9000_0000_1000_0090;
const OPTION_FLAGS: u64 = 0x9000_0000_1000_00a8;

unsafe extern "C" {
    fn fn_45884(rec: u64, kind: u64) -> u64;
    fn fn_3e34c(serial: u64, out: u64);
    fn fn_4629c(nasid: u64) -> u64;
    fn fn_50fc0(widget: u64) -> u64;
    fn fn_5485c(nasid: u64) -> u64;
    fn fn_41b68(nasid: u64) -> u64;
    fn fn_419cc(a: u64, b: u64) -> u64;
    fn fn_458ec(nasid: u64, rec: u64) -> i64;
}

/// 0x3f4e4: with the machine word set, reads the identity chip of widget `x`'s block `sel` and files its serial through 0x3e34c
/// into the node's first 'A' board entry, which must be of kind 26; a failed read files 0 and prints.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3f4e4")]
#[unsafe(link_section = ".text.ovf.fn_3f4e4")]
pub unsafe extern "C" fn file_identity(x: u64, sel: u64) {
    unsafe {
        if rd32(MACHINE_WORD) == 0 {
            return;
        }
        let off: i64 = if (sel as i64) < 2 {
            ((sel as u32) << 21).wrapping_add(0x20_0000) as i32 as i64
        } else {
            ((sel as u32) << 20).wrapping_add(0x40_0000) as i32 as i64
        };
        let t = (off as u64).wrapping_add(x);
        let mut serial = [0u8; 8];
        let read = fn_3e3d8(t + 48, t + 52, serial.as_mut_ptr() as u64);
        let n32 = (((x >> 32) & 0xff) as u16 as i16 as i64 as u64) << 32;
        let node = NODE_RAM.wrapping_add(n32);
        let root = node | (rd64(node | 0x2000 | 72) & MASK40);
        let w = rd32(root + 20);
        let a0 = if w != 0 { NODE_RAM | ((w as i32 as i64 as u64).wrapping_add(n32) & MASK40) } else { 0 };
        let rec = fn_45884(a0, 65);
        if rec == 0 || rd32(rec + 36) == 0 {
            fn_57844(MSG_NO_RECORD);
            return;
        }
        let first = rd32(rec + 36 + 4 * core::ptr::read_volatile((rec + 23) as *const u8) as u64) as i32 as i64 as u64;
        let q = NODE_RAM | (first.wrapping_add(((rec >> 32) & 0xff) << 32) & MASK40);
        if core::ptr::read_volatile(q as *const u8) != 26 {
            fn_57844(MSG_NOT_A_BOARD);
            return;
        }
        let mut v: u64 = 0;
        if read != 0 {
            fn_57844(MSG_NO_SERIAL);
        } else {
            for b in &serial[..6] {
                v = (v << 8) | core::ptr::read_volatile(b) as u64;
            }
        }
        fn_3e34c(v, q + 56);
    }
}

/// 0x41410: a new board record for the node of `x` (0x4629c; none prints and gives 0) with its board number from 0x5485c or
/// 0x419cc, then 0x458ec's answer for it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_41410")]
#[unsafe(link_section = ".text.ovf.fn_41410")]
pub unsafe extern "C" fn new_board_record(x: u64) -> i64 {
    unsafe {
        let node = (((x >> 32) & 0xff) as u16 as i16) as i64 as u64;
        let rec = fn_4629c(node);
        if rec == 0 {
            fn_57844(MSG_NO_BOARD);
            return 0;
        }
        wr8(rec + 5, 33);
        let number: u8;
        if rd32(MACHINE_WORD) != 0 && fn_50fc0(node) == 0 {
            number = fn_5485c(node) as u8;
        } else if rd32(OPTION_FLAGS) & 1 != 0 {
            number = ((fn_5485c(node) & 0xf) | 0x20) as u8;
        } else {
            let a = fn_41b68(node);
            number = fn_419cc(a, ((x >> 24) & 0xff) as u32 as i32 as i64 as u64) as u8;
        }
        wr8(rec + 10, number);
        fn_458ec(node, rec)
    }
}
