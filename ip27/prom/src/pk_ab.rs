//! Work package ab: the widget 0 probe, the neighbour probe, the global barrier and the master election of slice 5 (flash 0x46f64, 0x470a0, 0x4f118, 0x4f414). Spec: docs/research/specs/spec-ip27prom-ab.md.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd32, rd64, rd8, wr32, wr64};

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

unsafe extern "C" {
    fn fn_46f64(nasid: u64) -> u64;
    fn fn_5aee4(buf: u64, old: u64) -> u64;
    fn fn_5af4c(old: u64);
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_569cc(fmt: u64, ...) -> u64;
    fn fn_18eb4(nasid: u64, a: u64);
    fn fn_44c94(nasid: u64) -> u64;
    fn fn_18e78(base: u64, n: u64) -> u64;
    fn fn_437e0(base: u64, n: u64) -> u64;
    fn fn_5485c(nasid: u64) -> u64;
    fn fn_46f2c(a: u64, b: u64) -> u64;
    fn fn_53954(a: u64, b: u64, reg: u64, out: u64) -> i64;
    fn fn_585a8() -> u64;
    fn fn_5ac1c() -> u64;
    fn fn_39124(blk: u64, idx: u64, flag: u64, arg: u64) -> i64;
    fn fn_581b4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_55104(nasid: u64, name: u64, value: u64, flags: u64);
}

/// 0x46f64: `(nasid)`: reads the part number of widget 0's identification register under the fault catcher (a fault prints a line,
/// resets the node's link state and gives 0). Part 0, 0xd000 and 0xd100 go on: 0x437e0 on the widget's base with 10, or 9 when
/// 0x44c94 gives 9, once 0x18e78 accepts it; anything else, and a refusal, give 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46f64")]
#[unsafe(link_section = ".text.fn_46f64")]
pub unsafe extern "C" fn probe_widget0(nasid: u64) -> u64 {
    unsafe {
        let mut jb = MaybeUninit::<[u64; 13]>::uninit();
        let mut saved = 0u64;
        let base = k!(0x9200_0000_0000_0000) + (nasid << 32);
        if fn_5aee4(jb.as_mut_ptr() as u64, &mut saved as *mut u64 as u64) != 0 {
            fn_57844(g!(-32512) + 21320, base + 4);
            fn_18eb4(nasid, 0);
            fn_5af4c(core::ptr::read_volatile(&saved));
            return 0;
        }
        let id = rd32(base + 4);
        fn_5af4c(core::ptr::read_volatile(&saved));
        let part = (id >> 12) & 0xffff;
        if part == 0 || part == 0xd000 || part == 0xd100 {
            let n = if fn_44c94(nasid) == 9 { 10 } else { 9 };
            if fn_18e78(base, n) == 0 {
                return 0;
            }
            return fn_437e0(base, n);
        }
        0
    }
}

/// 0x470a0: `(nasid)`: 0 when the widget 0 probe fails. Otherwise reads a register of the neighbour (0x53954) chosen by the slot
/// identity (0x5485c twice: bit 0 of the first, the high nibble of the second, 5 meaning a Router) and gives 1 when that read fails.
#[inline(never)]
#[unsafe(export_name = "rb_fn_470a0")]
#[unsafe(link_section = ".text.fn_470a0")]
pub unsafe extern "C" fn probe_neighbour(nasid: u64) -> u64 {
    unsafe {
        let mut out = 0u64;
        let outp = &mut out as *mut u64 as u64;
        if fn_46f64(nasid) == 0 {
            return 0;
        }
        let low = fn_5485c(nasid) & 1;
        let ident = fn_5485c(nasid);
        let a;
        if ident & 0xf0 == 0x50 {
            if fn_53954(0, 0, k!(0x60_0000), outp) < 0 {
                return 1;
            }
            if rd64(outp) & 0xf == 0 {
                return 0;
            }
            a = if low != 0 { 4 } else { 5 };
        } else {
            a = fn_46f2c(6, if low != 0 { 5 } else { 4 });
        }
        (fn_53954(a, 0, k!(0x60_0100), outp) < 0) as u64
    }
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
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
        if fn_585a8() == 0 {
            return 0;
        }
        let pool = g!(-31104);
        fn_569cc(pool + 1192, a);
        let node = fn_5ac1c();
        if fn_585a8() != 0 && rd64(g!(-30920)) & k!(1u64 << 35) != 0 {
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
            let r = fn_39124(blk, lw(blk + 24) as u64, 1, a);
            if r < 0 {
                return r;
            }
            wr64(ni, rd64(ni) | 0x2_0000);
            let r = fn_39124(blk, lw(blk + 24) as u64, 0, u64::MAX);
            if r < 0 {
                return r;
            }
            wr64(ni, rd64(ni) & !0x2_0000u64);
        }
        fn_57844(pool + 1272);
        fn_569cc(pool + 1280);
        0
    }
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
                    let r = fn_39124(blk, i, flag, arg);
                    if r < 0 {
                        return r;
                    }
                    if rd32(e + 36) & 0x4000_0000 != 0 {
                        let b = rd8(e + 43);
                        if b != 0 {
                            fn_57844(g!(-31104) + 1224, rd8(e + 44) as u64, b as u64);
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
        let blk = (fn_5ac1c() << 32) | g!(-30584);
        let n = lw(blk + 8);
        let pool = g!(-31104);
        let label = if mode == 1 { pool + 240 } else { pool + 248 };
        let mut best: i64 = -1;
        if n < 2 {
            fn_57844(pool + 144, if mode == 1 { pool + 192 } else { pool + 200 });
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
        fn_569cc(pool + 216, label, rd64(s5 + 64));
        let mut f = rd32(s5 + 36);
        if f & 0x20_0000 != 0 {
            let b43 = rd8(s5 + 43) as u64;
            fn_57844(pool + 264, label, rd8(s5 + 44) as u64, b43);
            f = rd32(s5 + 36);
        }
        if f & 0x10_0000 == 0 {
            let b43 = rd8(s5 + 43) as u64;
            fn_57844(pool + 320, label, rd8(s5 + 44) as u64, b43);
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
        fn_581b4(text, pool + 368, 1);
        let node = fn_5ac1c();
        let name = if rd32(flag) != 0 { pool + 376 } else { pool + 392 };
        fn_55104(node, name, text, 0);
    }
}
