//! Work package nw03: 20 functions no slice runs, in the CPU PROM's flash 0xc4dc-0xf688: byte-limit clamps on the
//! PROM's setting pointers, the node-record log writer and its callers. Spec: docs/research/specs/spec-ip27prom-nw03.md.
//! Every function is Rust, written from the spec, not SGI's instruction sequences.

#![allow(dead_code, unused_unsafe)]

use crate::hw::{rd8, rd32, rd64, wr8, wr32, wr64};

/// The PROM's RAM data through the mapped window; the settings' pointers sit at fixed offsets from it.
const DATA: u64 = 0xc000_0000_1fce_5dd0;
const NODE: u64 = 0x9600_0000_0000_0000;
const MASK40: u64 = 0xff_ffff_ffff;

unsafe extern "C" {
    fn fn_45884(rec: u64, kind: u64) -> u64;
    fn fn_0f1bc(key: u64) -> u64;
    fn fn_0c01c(rec: u64) -> u64;
    fn fn_0c278(arg: u64) -> u64;
    fn fn_0c318(v: u64) -> u64;
    fn fn_0c3c8(key: u64, out0: *mut u64, out1: *mut u64) -> u64;
    fn fn_0d540(a: u64, b: u64) -> i64;
    fn fn_0e49c(i: u64) -> u64;
    fn fn_0f594(rec: u64) -> u64;
    fn fn_0dc20(key: u64, a1: u64, rec: u64) -> u64;
    fn fn_0d8e8(rec: u64) -> u64;
    fn fn_0d70c(rec: u64) -> u64;
    fn fn_0c4dc(x: u64) -> u64;
}

/// The 21-doubleword (168-byte) record the log writers pass by value: copied word by word so the stores keep SGI's order.
#[inline(always)]
unsafe fn copy21(dst: u64, src: u64) {
    unsafe {
        let mut i = 0;
        while i < 21 {
            wr64(dst + 8 * i, rd64(src + 8 * i));
            i += 1;
        }
    }
}

/// 0xd4b0: `(node)`: the record address the node's 0x2000 page names, as 0x45884 and 0x0f1bc resolve it; 0 when either finds none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0d4b0")]
#[unsafe(link_section = ".text.fn_0d4b0")]
pub unsafe extern "C" fn node_record_word(node: u64) -> u64 {
    unsafe {
        let base = NODE.wrapping_add(node << 32);
        let off = rd64((base | 0x2000) + 72) & MASK40;
        let w = rd32((base | off) + 20) as i32 as i64 as u64;
        let key = if w == 0 { 0 } else { NODE | (MASK40 & w.wrapping_add(node << 32)) };
        let r = fn_45884(key, 17);
        if r == 0 {
            return 0;
        }
        let t = fn_0f1bc(r);
        if t == 0 { 0 } else { rd64(t + 504) }
    }
}

/// 0xd540: `(a, b)`: 0, 90 or -1: a check of the address `a` (bits 6 to 22) and the node and address bits of `b` (bits 14 to 35, moved up 4) against the node's record word.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0d540")]
#[unsafe(link_section = ".text.fn_0d540")]
pub unsafe extern "C" fn check_window(a: u64, b: u64) -> i64 {
    unsafe {
        let q = (a & 0x7f_ffc0) | ((b & (0x3f_ffff << 14)) << 4);
        let node = (q >> 32) & 0xff;
        let v = fn_0d4b0(node) as i64;
        let top = a & 0xffff_ffff_c000_0000;
        const WIN: u64 = 0xffff_ffff_8000_0000;
        if v >= 0 && top == WIN {
            return 90;
        }
        let w = (v as u64 & 0xffff_fff8) | node << 32;
        if q & !0x7f != w & !0x7f {
            return if top == WIN { 90 } else { -1 };
        }
        if (v as u64 >> 32) & 0xff == 255 { -1 } else { 0 }
    }
}
unsafe extern "C" {
    fn fn_0d4b0(node: u64) -> u64;
}

/// 0xd634: `(a, _, b, c)`: the larger of the 0xd540 verdicts on `a` against `b` (when bit 26 of `a` is set) and `c` (bit 27), at least 0 when only `c` runs; a negative one becomes 0 when bits 31 and 30 of `a` are both set, else 70.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0d634")]
#[unsafe(link_section = ".text.fn_0d634")]
pub unsafe extern "C" fn two_window_verdict(a: u64, _unused: u64, b: u64, c: u64) -> i64 {
    unsafe {
        let mut s1 = 0;
        if a & (1 << 26) != 0 {
            s1 = fn_0d540(a, b);
        }
        if a & (1 << 27) != 0 {
            let v = fn_0d540(a, c);
            if v >= s1 {
                s1 = v;
            }
        }
        if s1 < 0 {
            return if a | 0x3fff_ffff == u64::MAX { 0 } else { 70 };
        }
        s1
    }
}

/// 0xe49c: `(i)`: 1 when the table entries of slot `i`, up to the one holding -1, all pass 0x0c278, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0e49c")]
#[unsafe(link_section = ".text.fn_0e49c")]
pub unsafe extern "C" fn slot_entries_pass(i: u64) -> u64 {
    unsafe {
        let v0 = 0xc000_0000_1fc7_4cc8u64 + (i << 3);
        let mut s1 = v0 + 0x6_0000;
        if rd32(s1 + 19552) as i32 == -1 {
            return 1;
        }
        let mut s0 = v0 + 0x6_4c60;
        loop {
            let r = fn_0c278(s0);
            s0 += 8;
            if r != 1 {
                return 0;
            }
            if rd32(s1 + 19560) as i32 == -1 {
                return 1;
            }
            s1 += 8;
        }
    }
}

/// 0xf594: `(rec)`: stores the 168-byte record `rec` over the one 0x0c01c finds for it when that one's byte at +48 is lower; `rec` itself is left as it was; always 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0f594")]
#[unsafe(link_section = ".text.fn_0f594")]
pub unsafe extern "C" fn store_record(rec: u64) -> u64 {
    unsafe {
        let mut save = core::mem::MaybeUninit::<[u64; 21]>::uninit();
        let save_at = save.as_mut_ptr() as u64;
        copy21(save_at, rec);
        let v = fn_0c01c(rec);
        if v != 0 && rd8(v + 48) < rd8(rec + 48) {
            copy21(v, rec);
        }
        copy21(rec, save_at);
        1
    }
}

/// 0xc4dc: `(x)`: the clamps of the byte the first setting pointer addresses by the selector in bits 52 to 54 of `x`, then the node record's two addresses (0x0c3c8) and the second pointer's byte raised to 95; always 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0c4dc")]
#[unsafe(link_section = ".text.fn_0c4dc")]
pub unsafe extern "C" fn set_limit_bytes(x: u64) -> u64 {
    unsafe {
        let p1 = rd64(DATA + 12696);
        let mut b0 = 0u64;
        let mut b8 = 0u64;
        if p1 != 0 {
            let sel = (x >> 52) & 7;
            if (x << 8) as i64 >= 0 {
                let v = rd8(p1);
                wr8(p1, v);
                wr8(p1, v);
            } else {
                let mut v = rd8(p1);
                if (2..=5).contains(&sel) {
                    v = v.max(70);
                    wr8(p1, v);
                }
                wr8(p1, v);
                if sel == 1 {
                    v = v.max(50);
                    wr8(p1, v);
                }
                wr8(p1, v);
            }
        }
        let w = (x & 0xff_ffff_fffc) << 1;
        let key = (w & 0xffff_ffff) | (((w >> 32) & 0xff) << 32);
        fn_0c3c8(key, &mut b0, &mut b8);
        let p2 = rd64(DATA + 12552);
        if p2 != 0 {
            if x >> 58 == 1 && fn_0c318(key >> 7) != 0 {
                let v = rd8(p2).max(95);
                wr8(p2, v);
                wr8(p2, v);
            } else {
                let v = rd8(p2);
                wr8(p2, v);
            }
        }
        1
    }
}

/// Reads the setting byte at `p` into the record's +48 and has 0x0f594 store the record, when `p` is set.
#[inline(always)]
unsafe fn log_byte(rec: u64, p: u64) {
    unsafe {
        if p != 0 {
            wr8(rec + 48, rd8(p));
            fn_0f594(rec);
        }
    }
}

/// A frame slot holding a copy of `rec` (when there is one) that `restore!` puts back over it.
macro_rules! save_rec {
    ($slot:ident, $rec:expr) => {
        let $slot = core::mem::MaybeUninit::<[u64; 21]>::uninit();
        if $rec != 0 {
            copy21(&$slot as *const _ as u64, $rec);
        }
    };
}
macro_rules! restore {
    ($slot:ident, $rec:expr) => {
        if $rec != 0 {
            copy21($rec, &$slot as *const _ as u64);
        }
    };
}

/// 0xc680: `(rec)`: with a record, logs it with code 269 for the byte at the pointer at +12560, restores it and returns 1. Without one, runs the slot check on the word at 0x1fcd4cc8+23284 and raises the byte at the pointer at +12696 to 70 when the flag word at +13120 has bit 63 and a low three bits of 4 to 6; returns 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0c680")]
#[unsafe(link_section = ".text.fn_0c680")]
pub unsafe extern "C" fn log_or_raise(rec: u64) -> u64 {
    unsafe {
        let g = rd64(DATA + 13120);
        if rec != 0 {
            save_rec!(save, rec);
            wr32(rec + 28, 0);
            wr32(rec + 24, 269);
            log_byte(rec, rd64(DATA + 12560));
            restore!(save, rec);
            return 1;
        }
        fn_0e49c(rd32(0xc000_0000_1fcd_4cc8 + 23284) as i32 as i64 as u64);
        let p1 = rd64(DATA + 12696);
        if p1 != 0 {
            let mut v = rd8(p1);
            if g >> 63 != 0 && (4..7).contains(&(g & 7)) {
                v = v.max(70);
                wr8(p1, v);
            }
            wr8(p1, v);
        }
        1
    }
}

/// 0xc7f8: `(rec)`: with a record, logs a copy of it with code 296 when the byte at the pointer at +12552 is 95, then the record itself with code 268 for that byte (0 for 95), restores it and returns 1. Without one, raises the byte at the pointer at +12752 to 80 when bit 32 of the word at +12944 is set, then runs 0xc4dc on the 15 doublewords at 0x1fce9098.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0c7f8")]
#[unsafe(link_section = ".text.fn_0c7f8")]
pub unsafe extern "C" fn log_limits(rec: u64) -> u64 {
    unsafe {
        if rec == 0 {
            let p3 = rd64(DATA + 12752);
            if p3 != 0 {
                let mut v = rd8(p3);
                if rd64(DATA + 12944) << 31 >> 63 != 0 {
                    v = v.max(80);
                    wr8(p3, v);
                }
                wr8(p3, v);
            }
            let mut i = 0;
            while i < 15 {
                fn_0c4dc(rd64(0xc000_0000_1fce_9098 + 8 * i));
                i += 1;
            }
            return 1;
        }
        let mut p2 = rd64(DATA + 12552);
        if p2 != 0 && rd8(p2) == 95 {
            save_rec!(frame, rec);
            let f = &frame as *const _ as u64;
            wr32(f + 28, 0);
            wr32(f + 24, 296);
            log_byte(f, p2);
            p2 = rd64(DATA + 12552);
        }
        save_rec!(save, rec);
        wr32(rec + 28, 0);
        wr32(rec + 24, 268);
        if p2 != 0 {
            let v = rd8(p2);
            wr8(rec + 48, if v == 95 { 0 } else { v });
            fn_0f594(rec);
        }
        restore!(save, rec);
        1
    }
}

/// 0xd70c: `(rec)`: with a record, logs it for each of six setting bytes (codes 279 and 280 with the index at +20); without one, raises each of the six bytes the pointer table at 0x1fce8f38 addresses to 60 when its flag word at 0x1fce9120 has a bit in 33:24, and the byte at the pointer at +12696 to 70 when that flag word has bit 33. Returns 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0d70c")]
#[unsafe(link_section = ".text.fn_0d70c")]
pub unsafe extern "C" fn log_six(rec: u64) -> u64 {
    unsafe {
        save_rec!(save, rec);
        if rec != 0 {
            wr32(rec + 8, 279);
            log_byte(rec, rd64(DATA + 12640));
        }
        let mut i = 0;
        while i < 6 {
            let a = rd64(0xc000_0000_1fce_8f38 + 8 * i);
            if rec != 0 {
                if a != 0 {
                    wr32(rec + 20, i as u32);
                    wr32(rec + 16, 280);
                    log_byte(rec, a);
                }
            } else {
                if a != 0 {
                    let mut v = rd8(a);
                    if rd64(0xc000_0000_1fce_9120 + 8 * i) & (1023 << 24) != 0 {
                        v = v.max(60);
                        wr8(a, v);
                    }
                    wr8(a, v);
                }
                let p1 = rd64(DATA + 12696);
                if p1 != 0 {
                    let mut v = rd8(p1);
                    if rd64(0xc000_0000_1fce_9120 + 8 * i) & (1 << 33) != 0 {
                        v = v.max(70);
                        wr8(p1, v);
                    }
                    wr8(p1, v);
                }
            }
            i += 1;
        }
        restore!(save, rec);
        1
    }
}

/// 0xe0e4: `(x, p, rec)`: by the tag byte at `p`: 1 logs the node's entry (code 264 for the byte at the pointer at +12520) and goes on to 0x0dc20 with the word at `p`+48 plus the node, 2 to 0x0d8e8, 9 to 0x0d70c, any other tag returns 1. `rec` is put back before the return.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0e0e4")]
#[unsafe(link_section = ".text.fn_0e0e4")]
pub unsafe extern "C" fn dispatch_tag(x: u64, p: u64, rec: u64) -> u64 {
    unsafe {
        save_rec!(save, rec);
        let r = match rd8(p) {
            1 => {
                if rec != 0 {
                    let pe = rd64(DATA + 12520);
                    wr32(rec + 8, 17);
                    wr32(rec + 12, rd8(x + 10) as u32);
                    if pe != 0 {
                        wr32(rec + 20, 0);
                        wr32(rec + 16, 264);
                        log_byte(rec, pe);
                        wr8(rec + 48, 0);
                        wr32(rec + 20, u32::MAX);
                        wr32(rec + 16, u32::MAX);
                    }
                }
                let a0 = (rd32(p + 48) as i32 as i64 as u64).wrapping_add(((x >> 32) & 0xff) << 32);
                fn_0dc20((a0 & MASK40) | NODE, rd32(p + 28) as i32 as i64 as u64, rec)
            }
            2 => {
                if rec != 0 {
                    wr32(rec + 8, 17);
                    wr32(rec + 12, rd8(x + 10) as u32);
                }
                fn_0d8e8(rec)
            }
            9 => {
                if rec != 0 {
                    wr32(rec + 12, rd8(x + 10) as u32);
                }
                fn_0d70c(rec)
            }
            _ => 1,
        };
        restore!(save, rec);
        r
    }
}
