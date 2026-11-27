//! Work package aj: the NASID calculation of slice 5 (flash 0x4def0, with its out-of-line tail 0x4e640). Spec: docs/research/specs/spec-ip27prom-aj.md.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr8};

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

unsafe extern "C" {
    fn fn_569cc(fmt: u64, ...) -> u64;
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_581b4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_58b60(nasid: u64, name: u64, buf: u64, default: u64, flags: u64) -> i64;
    fn fn_57afc(buf: u64, end: u64, base: u64) -> u64;
    fn fn_5ac1c() -> u64;
    fn fn_03f80() -> u64;
    fn fn_21140(blk: u64, idx: u64, ports: u64, extra: u64) -> i64;
    fn fn_20d08(blk: u64, idx: u64) -> i64;
    fn fn_20b84(code: u64, buf: u64);
    fn fn_20ca4(blk: u64, idx: u64, mask: u64, msg: u64);
    fn fn_204d4(blk: u64, hub: u64, ptype: u64, mptype: u64, mdimn: u64) -> i64;
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

#[inline(always)]
unsafe fn lh(a: u64) -> i64 {
    unsafe { rd16(a) as i16 as i64 }
}

/// The PROM's verbose flag, a word in its data. Its own piece: the function tests it ten times and is over its range with the test inlined.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4def0_verbose")]
#[unsafe(link_section = ".text.ovf.fn_4def0.verbose")]
unsafe extern "C" fn verbose() -> bool {
    unsafe { rd32(k!(0xc000_0000_1fcc_4cc8u64) + 28736) != 0 }
}

/// Prints one port's type and its metarouter type (the text of each from 0x20b84). Its own piece, because the function is over its range with this inlined twice.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4def0_show")]
#[unsafe(link_section = ".text.ovf.fn_4def0.show")]
unsafe extern "C" fn show_port(pool: u64, text: u64, ptype: u64, mptype: u64, j: u64) {
    unsafe {
        fn_20b84(rd8(ptype + j + 1) as u64, text);
        fn_569cc(at!(pool, 30168), j + 1, rd8(ptype + j + 1) as u64, text);
        fn_20b84(rd8(mptype + j + 1) as u64, text);
        fn_569cc(at!(pool, 30192), j + 1, rd8(mptype + j + 1) as u64, text);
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
            fn_569cc(at!(pool, 29856));
            fn_569cc(at!(pool, 29880), lw(blk + 20) as u64);
        }
        let me = blk + (hub << 9);
        if rd8(me + 32) != 1 {
            fn_57844(at!(pool, 29904), hub);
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
            fn_57844(at!(pool, 29944), nb as u64, kind as u64);
        }
        let mut count = lw(blk + 8);
        if fn_03f80() >> 63 != 0 && count > 0 {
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
                        fn_569cc(at!(pool, 29984), 6, idx);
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
                    let r = fn_21140(blk, idx, ports, extra);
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
            fn_569cc(at!(pool, 30040), dim as u64);
            count = lw(blk + 8);
        }
        idx = 0;
        e = blk;
        if count > 0 {
            loop {
                if rd8(e + 32) == 2 {
                    let r = fn_20d08(blk, idx);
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
                        fn_581b4(text, at!(pool, 30072), nasid as u64, metaid as u64);
                        let slot = rd8(e + 50) as u32;
                        fn_20ca4(blk, lh(e + 48) as u64, (1u32.wrapping_shl(slot) & 0xff) as u64, text);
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
            fn_569cc(at!(pool, 30128));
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
            fn_569cc(at!(pool, 1020));
            if verbose() {
                if dimn != 0 {
                    fn_569cc(at!(pool, 30216), dimn as u64);
                }
                if mdimn != 0 {
                    fn_569cc(at!(pool, 30248), mdimn as u64);
                }
                fn_569cc(at!(pool, 30280));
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
        if fn_204d4(blk, hub, ptype, mptype, mdimn as u64) < 0 {
            return -1;
        }
        let nasid = fn_5ac1c();
        fn_58b60(nasid, at!(pool, 30328), text, at!(pool, 1320), 0);
        if fn_57afc(text, 0, 0) != 0 {
            fn_57844(at!(pool, 30344));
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
                    if rd8(p + 147) & 0x20 != 0 && (fn_03f80() >> 63 == 0 || lh(p + 144) != -1) {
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
