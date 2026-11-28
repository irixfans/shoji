//! Work package s: the node flash layer's write, verify and identify routines and the promlog's
//! variable writer. Spec: docs/research/specs/spec-ip27prom-s.md.

#![allow(dead_code)]

use core::mem::{transmute, MaybeUninit};

use crate::hw::{rd16, rd32, rd64, wr16, wr32, wr64, wr8};
use crate::pk_d::{
    CTX_BANK0_HI, CTX_BANK0_LO, CTX_BANK1_HI, CTX_BANK1_LO, CTX_HEADER, CTX_POS, CTX_SCRAMBLED, CTX_STAMP,
};

unsafe extern "C" {
    fn fn_0a6dc(ctx: u64, index: u64, value: u64);
    fn fn_0adac(ctx: u64);
    fn fn_0a164(ctx: u64, index: u64, want: u64) -> i64;
    fn fn_09c4c(ctx: u64, off: u64, src: u64, len: u64) -> i64;
    fn fn_09e64(ctx: u64, off: u64, src: u64, len: u64) -> i64;
    fn fn_05c10(ctx: u64, off: u64, src: u64, len: u64) -> i64;
    fn fn_1be24(ctx: u64, off: u64, src: u64, len: u64) -> i64;
    fn fn_0a888(ctx: u64, id_a: u64, id_b: u64) -> i64;
    fn fn_127dc(ctx: u64) -> i64;
    fn fn_12820(ctx: u64, kind: u64) -> i64;
    fn fn_12b14(ctx: u64) -> i64;
    fn fn_12c94(ctx: u64) -> i64;
    fn fn_12ec8(ctx: u64, name: u64, value: u64) -> i64;
    fn fn_1240c(ctx: u64, kind: u64) -> i64;
    fn fn_1257c(ctx: u64) -> i64;
    fn fn_130c0(ctx: u64, name: u64, value: u64, kind: u64, write: u64) -> i64;
    fn fn_13010(ctx: u64) -> i64;
    fn fn_16194(ctx: u64, name: u64, value: u64) -> i64;
    fn fn_1642c(ctx: u64, a1: u64) -> i64;
    fn fn_16320(ctx: u64, name: u64, kind: u64) -> i64;
    fn fn_164c4(code: u64) -> u64;
    fn fn_1c09c(code: u64) -> u64;
    fn fn_2ac3c(ctx: u64, pos: u64, dst: u64, len: u64) -> i64;
    fn fn_32cbc(ctx: u64) -> u64;
    fn fn_32d30(word: u64, bit: u64) -> u64;
    fn fn_4791c(a: u64, b: u64) -> i64;
    fn fn_54e20(s: u64) -> u64;
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_5ac1c() -> u64;
}

const CTX_KIND: u64 = 8;
const CTX_HOOK: u64 = 16;
const CTX_ID_A: u64 = 92;
const CTX_ID_B: u64 = 96;
const CTX_NEXT_STAMP: u64 = 108;

/// String bases in flash (the first two entries of the gp table) and the lines the routines print.
const POOL_B: u64 = 0xc000_0000_1fc6_5fe8;
const POOL_C: u64 = 0xc000_0000_1fc6_dfe8;
const MSG_READ_FAIL: u64 = POOL_C + 7256;
const MSG_WRITE_FAIL: u64 = POOL_C + 7304;
const MSG_WRITE_FAIL_A: u64 = POOL_C + 7344;
const MSG_WRITE_FAIL_B: u64 = POOL_C + 7352;
const MSG_LOG_LINE: u64 = POOL_B + 18288;
const MSG_LOG_ERR: u64 = POOL_B + 18304;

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

/// A function address the optimiser cannot see through: a call through it stays a call to SGI's address, so
/// it is neither inlined nor folded to the constant a rebuilt callee that never fails always returns.
#[inline(always)]
fn laundered(mut f: usize) -> usize {
    unsafe { core::arch::asm!("/* {0} */", inout(reg) f, options(pure, nomem, nostack)) };
    f
}

/// `fn_2ac3c`: the rebuilt routine never fails, and SGI's callers still test its result.
#[inline(always)]
unsafe fn read_flash_bytes(ctx: u64, pos: u64, dst: u64, len: u64) -> i64 {
    unsafe {
        transmute::<usize, unsafe extern "C" fn(u64, u64, u64, u64) -> i64>(laundered(fn_2ac3c as usize))(ctx, pos, dst, len)
    }
}

/// `fn_1bc5c`, the log open routine, called at SGI's address (the rebuilt body sits in the flash tail behind a jump there).
#[inline(always)]
unsafe fn open_log(ctx: u64, nasid: u64, flags: u64) -> i64 {
    unsafe { transmute::<usize, unsafe extern "C" fn(u64, u64, u64) -> i64>(laundered(0xc000_0000_1fc1_bc5c))(ctx, nasid, flags) }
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
                        fn_0a6dc(ctx, 0x5555, 0xaa);
                        fn_0a6dc(ctx, 0x2aaa, 0x55);
                        fn_0a6dc(ctx, 0x5555, 0xa0);
                        wr64(rd64(ctx).wrapping_add(i << 3), want);
                        let r = fn_0a164(ctx, i, want);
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
                        let r = fn_0a164(ctx, i, want);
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
                        let r = fn_0a164(ctx, i, core::ptr::read_volatile((s + 1) as *const u8) as u64);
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

/// 0x1be24: programs the range and then verifies it; the first negative answer is the result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1be24")]
#[unsafe(link_section = ".text.ovf.fn_1be24")]
pub unsafe extern "C" fn program_and_verify(ctx: u64, off: u64, src: u64, len: u64) -> i64 {
    unsafe {
        let r = fn_09e64(ctx, off, src, len);
        if r < 0 {
            return r;
        }
        let r = fn_09c4c(ctx, off, src, len);
        if r < 0 { r } else { 0 }
    }
}

/// 0x0a888: reads the chip's manufacturer and device codes (autoselect) into `*id_a`, `*id_b` and the context, bit-reversed on a
/// scrambled bus; known parts give 0 (some set bus kind 2), others -6.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0a888")]
#[unsafe(link_section = ".text.ovf.fn_0a888")]
pub unsafe extern "C" fn identify_flash(ctx: u64, id_a: u64, id_b: u64) -> i64 {
    unsafe {
        fn_0adac(ctx);
        fn_0a6dc(ctx, 0x5555, 0xaa);
        fn_0a6dc(ctx, 0x2aaa, 0x55);
        fn_0a6dc(ctx, 0x5555, 0x90);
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
        fn_0adac(ctx);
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

/// 0x2ad8c: identifies the chip on an unscrambled bus, then on a scrambled one; the scrambled flag stays
/// set only when that worked. Gives the first attempt's answer when both fail.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ad8c")]
#[unsafe(link_section = ".text.ovf.fn_2ad8c")]
pub unsafe extern "C" fn identify_either_bus(ctx: u64, id_a: u64, id_b: u64) -> i64 {
    unsafe {
        wr32(ctx + CTX_SCRAMBLED, 0);
        let first = fn_0a888(ctx, id_a, id_b);
        if first == 0 {
            return 0;
        }
        wr32(ctx + CTX_SCRAMBLED, 1);
        if fn_0a888(ctx, id_a, id_b) == 0 {
            return 0;
        }
        wr32(ctx + CTX_SCRAMBLED, 0);
        first
    }
}

/// 0x16194: reads the entry at the log cursor: name and value into the buffers, each zero-ended (0 skips one). -6 when the
/// entry is not live; a failed read prints the error and gives -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16194")]
#[unsafe(link_section = ".text.ovf.fn_16194")]
pub unsafe extern "C" fn read_log_entry(ctx: u64, name: u64, value: u64) -> i64 {
    unsafe {
        let r = fn_12b14(ctx);
        if r < 0 {
            return r;
        }
        let hdr = rd32(ctx + CTX_HEADER);
        if hdr >> 31 == 0 || (hdr >> 29) & 3 == 3 {
            return -6;
        }
        if name != 0 {
            let nlen = ((hdr >> 24) & 0xf) as u64;
            let pos = rd32(ctx + CTX_POS);
            let r = read_flash_bytes(ctx, (pos as u64).wrapping_add(2) as u32 as i32 as i64 as u64, name, nlen);
            if r < 0 {
                let msg = fn_1c09c(r as u64);
                let pos = rd32(ctx + CTX_POS);
                fn_57844(MSG_READ_FAIL, pos.wrapping_add(2) as i32 as i64 as u64, msg);
                return -1;
            }
            wr8(name + ((rd32(ctx + CTX_HEADER) >> 24) & 0xf) as u64, 0);
        }
        if value == 0 {
            return 0;
        }
        let hdr = rd32(ctx + CTX_HEADER);
        let nlen = (hdr >> 24) & 0xf;
        let vlen = ((hdr >> 16) & 0x7f) as u64;
        let at = rd32(ctx + CTX_POS).wrapping_add(nlen).wrapping_add(2);
        let r = read_flash_bytes(ctx, at as i32 as i64 as u64, value, vlen);
        if r < 0 {
            let msg = fn_1c09c(r as u64);
            let at = rd32(ctx + CTX_POS).wrapping_add((rd32(ctx + CTX_HEADER) >> 24) & 0xf).wrapping_add(2);
            fn_57844(MSG_READ_FAIL, at as i32 as i64 as u64, msg);
            return -1;
        }
        wr8(value + ((rd32(ctx + CTX_HEADER) >> 16) & 0x7f) as u64, 0);
        0
    }
}

/// 0x16320: steps to the next entry of `kind` (98: any) whose name matches, first wrapping the cursor to bank 0 from bank 1.
/// 0 on a match, -5 at the end of the log, or a step's error.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16320")]
#[unsafe(link_section = ".text.ovf.fn_16320")]
pub unsafe extern "C" fn find_log_entry(ctx: u64, name: u64, kind: u64) -> i64 {
    unsafe {
        let pos = rd32(ctx + CTX_POS);
        if !(pos < rd32(ctx + CTX_BANK1_LO)) && pos < rd32(ctx + CTX_BANK1_HI) && kind != 2 && kind != 98 {
            wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
        }
        let here = fn_127dc(ctx);
        let mut buf = MaybeUninit::<[u64; 2]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        if here == 3 {
            return -5;
        }
        if here == 99 || (kind != 98 && here != kind as i64) {
            let r = fn_12820(ctx, kind);
            if r < 0 {
                return r;
            }
        }
        loop {
            let r = fn_16194(ctx, b, 0);
            if r < 0 {
                return r;
            }
            if fn_4791c(b, name) == 0 {
                return 0;
            }
            let r = fn_12820(ctx, kind);
            if r < 0 {
                return r;
            }
        }
    }
}

/// 0x1257c: moves the log cursor to the start of bank 0 and, unless the entry there is an end marker (kind 3),
/// steps to the first entry of any kind that is not erased (0x12820 with 3).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1257c")]
#[unsafe(link_section = ".text.fn_1257c")]
pub unsafe extern "C" fn rewind_log(ctx: u64) -> i64 {
    unsafe {
        wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
        let r = fn_12b14(ctx);
        if r < 0 {
            return r;
        }
        if (rd32(ctx + CTX_HEADER) >> 29) & 3 == 3 {
            return 0;
        }
        fn_12820(ctx, 3)
    }
}

/// 0x125e8: lists the log; `flags` bit 0 takes the count, bit 1 the skip and bit 2 the node from 0x32cbc. Prints `A` or `B`, the
/// name and the value per entry; the last callee's answer is the result, and an error other than -5 is printed.
#[inline(never)]
#[unsafe(export_name = "rb_fn_125e8")]
#[unsafe(link_section = ".text.ovf.fn_125e8")]
pub unsafe extern "C" fn list_log(ctx: u64, flags: u64, a2: u64) -> i64 {
    unsafe {
        let mut word = 0u32;
        let mut log = MaybeUninit::<[u64; 18]>::uninit();
        let mut name = MaybeUninit::<[u64; 4]>::uninit();
        let mut value = MaybeUninit::<[u64; 16]>::uninit();
        let c2 = log.as_mut_ptr() as u64;
        let nm = name.as_mut_ptr() as u64;
        let vl = value.as_mut_ptr() as u64;
        let mut last: u64;
        let count: u64 = if flags & 1 != 0 { fn_32cbc(ctx) } else { 0x07ff_ffff };
        let skip: i64 = if flags & 2 != 0 { fn_32cbc(ctx) as i64 } else { -1 };
        let node = if flags & 4 != 0 { fn_32cbc(ctx) } else { fn_5ac1c() };
        let r = open_log(c2, ((node << 48) as i64 >> 48) as u64, 4);
        if r < 0 {
            return r;
        }
        let skip = skip as i32;
        let mut s0: i64;
        if skip < 0 {
            s0 = fn_1642c(c2, 2);
            last = s0 as u64;
        } else {
            s0 = fn_1257c(c2);
            last = s0 as u64;
            if s0 >= 0 && skip > 0 {
                let mut n = 0;
                loop {
                    s0 = fn_1240c(c2, 2);
                    last = s0 as u64;
                    if s0 < 0 {
                        break;
                    }
                    n += 1;
                    if n == skip {
                        break;
                    }
                }
            }
        }
        if s0 >= 0 {
            let left = count as i32;
            let mut n = 0;
            if left > 0 {
                loop {
                    s0 = fn_16194(c2, nm, vl);
                    last = s0 as u64;
                    if s0 < 0 {
                        break;
                    }
                    last = fn_32d30(&mut word as *mut u32 as u64, 23);
                    if last == 0 {
                        break;
                    }
                    let tag = 65 + ((rd32(c2 + 136) >> 28) & 1) as u64;
                    fn_57844(MSG_LOG_LINE, tag, nm, vl);
                    s0 = fn_12820(c2, 2);
                    last = s0 as u64;
                    if s0 < 0 {
                        break;
                    }
                    n += 1;
                    if n == left {
                        break;
                    }
                }
            }
        }
        if s0 >= 0 || s0 == -5 {
            return last as i64;
        }
        let msg = fn_164c4(s0 as u64);
        fn_57844(MSG_LOG_ERR, msg) as i64
    }
}

/// 0x12ec8: makes room for the entry (`name`, `value`): 0 when it fits behind the cursor, else walks bank 0 to the end marker:
/// -8 when the other bank would take it, -9 when not.
#[inline(never)]
#[unsafe(export_name = "rb_fn_12ec8")]
#[unsafe(link_section = ".text.ovf.fn_12ec8")]
pub unsafe extern "C" fn make_room_in_log(ctx: u64, name: u64, value: u64) -> i64 {
    unsafe {
        let r = fn_1257c(ctx);
        if r < 0 {
            return r;
        }
        let need = (fn_54e20(name) as i32 as i64 as u64)
            .wrapping_add(fn_54e20(value))
            .wrapping_add(2) as u32 as i32;
        let pos = rd32(ctx + CTX_POS) as i32;
        let here = need.wrapping_add(pos);
        let limit = (rd32(ctx + CTX_BANK0_HI) as i32).wrapping_sub(4);
        if !((limit as u32) < here as u32) {
            return 0;
        }
        let mut used: i32 = 0;
        wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
        loop {
            let r = fn_12b14(ctx);
            if r < 0 {
                return r;
            }
            let hdr = rd32(ctx + CTX_HEADER);
            let kind = (hdr >> 29) & 3;
            if kind == 3 {
                let lo = rd32(ctx + CTX_BANK1_LO) as i32;
                let hi = (rd32(ctx + CTX_BANK1_HI) as i32).wrapping_sub(4);
                let at = need.wrapping_add(used.wrapping_add(lo));
                return if (hi as u32) < (at as u32) { -9 } else { -8 };
            }
            if hdr >> 31 != 0 && kind < 2 {
                let size = ((hdr >> 24) & 0xf) + ((hdr >> 16) & 0x7f);
                used = used.wrapping_add(size as i32).wrapping_add(5) & !3;
            }
            let r = fn_12820(ctx, 98);
            if r < 0 {
                return r;
            }
        }
    }
}

/// 0x130c0: writes (or, with `write` clear, checks) one entry at the cursor: header word, name, value (name under 16, value under
/// 128, else -10). A failed step prints and gives -1, except -3 on a check (0); a clean check gives 1, a write 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_130c0")]
#[unsafe(link_section = ".text.ovf.fn_130c0")]
pub unsafe extern "C" fn write_log_entry(ctx: u64, name: u64, value: u64, kind: u64, write: u64) -> i64 {
    unsafe {
        let nlen = fn_54e20(name) as i32;
        let vlen = fn_54e20(value) as i32;
        let step: unsafe extern "C" fn(u64, u64, u64, u64) -> i64 =
            if write == 0 { fn_05c10 } else { fn_1be24 };
        if !(nlen < 16) || !(vlen < 128) {
            return -10;
        }
        let hdr = (rd32(ctx + CTX_HEADER) | 0x8000_0000) & !0x6000_0000 | ((kind as u32 & 3) << 29);
        let hdr = (hdr & !0x1000_0000) | ((rd32(ctx + CTX_STAMP) & 1) << 28);
        let hdr = (hdr & !0x0f00_0000) | ((nlen as u32 & 0xf) << 24);
        let hdr = (hdr & !0x007f_0000) | ((vlen as u32 & 0x7f) << 16);
        wr32(ctx + CTX_HEADER, hdr);
        let mut r = step(ctx, rd32(ctx + CTX_POS) as i32 as i64 as u64, ctx + CTX_HEADER, 2);
        if r >= 0 {
            r = step(ctx, (rd32(ctx + CTX_POS) as u64).wrapping_add(2) as u32 as i32 as i64 as u64, name, nlen as i64 as u64);
        }
        if r >= 0 {
            let at = (nlen as u32).wrapping_add(rd32(ctx + CTX_POS)).wrapping_add(2);
            r = step(ctx, at as i32 as i64 as u64, value, vlen as i64 as u64);
        }
        if r >= 0 {
            return (write == 0) as i64;
        }
        let what = if write != 0 {
            MSG_WRITE_FAIL_A
        } else {
            if r == -3 {
                return 0;
            }
            MSG_WRITE_FAIL_B
        };
        let msg = fn_1c09c(r as u64);
        fn_57844(MSG_WRITE_FAIL, what, msg);
        -1
    }
}

/// 0x132e8: sets log variable `name` to `value`: rewritten in place when it fits, else appended after cleaning the bank
/// (0x13010, 0x12ec8, and 0x12c94 when full).
#[inline(never)]
#[unsafe(export_name = "rb_fn_132e8")]
#[unsafe(link_section = ".text.ovf.fn_132e8")]
pub unsafe extern "C" fn set_log_variable(ctx: u64, name: u64, value: u64) -> i64 {
    unsafe {
        let mut r = fn_1642c(ctx, 0);
        if r < 0 && r != -5 {
            return r;
        }
        if r >= 0 {
            let r2 = fn_16320(ctx, name, 0);
            if r2 < 0 && r2 != -5 {
                return r2;
            }
            r = r2;
        }
        if r >= 0 {
            let c = fn_130c0(ctx, name, value, 0, 0);
            if c < 0 {
                return c;
            }
            if c != 0 {
                return fn_130c0(ctx, name, value, 0, 1);
            }
            let r5 = fn_13010(ctx);
            if r5 < 0 {
                return r5;
            }
        }
        let r6 = fn_12ec8(ctx, name, value);
        if r6 != 0 {
            if r6 != -8 {
                return r6;
            }
            let r7 = fn_12c94(ctx);
            if r7 < 0 {
                return r7;
            }
        }
        fn_130c0(ctx, name, value, 0, 1)
    }
}
