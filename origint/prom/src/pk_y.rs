//! Work package y: the PROM's start-up sequence after the memory copy (flash 0x514c4-0x53698). Spec: docs/research/specs/spec-ip27prom-y.md.
//!
//! SGI's callees read stale stack words, so every call runs at SGI's 368-byte frame: the frame array below is the whole
//! of this function's stack, and the offsets are SGI's.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// A doubleword of SGI's global-pointer table, which holds the addresses and masks the PROM uses.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

const NODE_RAM: u64 = 0x9600_0000_0000_0000;
const MASK40: u64 = u64::MAX >> 24;
const FLAG35: u64 = 1 << 35;
const M_S3: u64 = 0x200_0000;
const M_S4: u64 = 0x10_0000;

unsafe extern "C" {
    fn fn_03f80() -> u64;
    fn fn_03f74(v: u64);
    fn fn_57384(code: u64);
    fn fn_5862c();
    fn fn_5571c(lock: u64);
    fn fn_556d8(lock: u64);
    fn fn_569cc(fmt: u64, ...) -> u64;
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_05a1c();
    fn fn_585a8() -> u64;
    fn fn_513b0(flag: u64) -> i64;
    fn fn_54ecc(a: u64, b: u64, c: u64);
    fn fn_55918(code: u64);
    fn fn_03aac();
    fn fn_5ac1c() -> u64;
    fn fn_512d8(nasid: u64);
    fn fn_51244(nasid: u64);
    fn fn_51228(v: u64);
    fn fn_549dc(dst: u64, src: u64, len: u64) -> u64;
    fn fn_5aa80() -> u64;
    fn fn_511d4(nasid: u64, index: u64);
    fn fn_50ff8(base: u64, a: u64) -> u64;
    fn fn_569a8() -> u64;
    fn fn_588e0(code: u64, sev: u64);
    fn fn_50fc0(widget: u64) -> u64;
    fn fn_50d6c(base: u64, rec: u64);
    fn fn_50a28(nasid: u64);
    fn fn_50ad4(rec: u64, flags: u64);
    fn fn_50910(rec: u64);
    fn fn_58b60(nasid: u64, name: u64, buf: u64, default: u64, flags: u64) -> i64;
    fn fn_507f4(nasid: u64, slot: u64) -> i64;
    fn fn_504f4(mode: u64) -> u64;
    fn fn_50340(mode: u64) -> u64;
    fn fn_50320(rec: u64, kind: u64) -> u64;
    fn fn_4fe4c(blk: u64, flags: u64) -> u64;
    fn fn_4fd54(blk: u64, x: u64);
    fn fn_4f770(a: u64, b: u64, c: u64) -> i64;
    fn fn_4f414(a: u64);
    fn fn_4f118(a: u64);
    fn fn_04010() -> u64;
    fn fn_4f0d0(a: u64) -> i64;
    fn fn_55590(s: u64) -> u64;
    fn fn_4efcc(blk: u64, x: u64);
    fn fn_4ee80(blk: u64, x: u64) -> i64;
    fn fn_581b4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_55104(nasid: u64, name: u64, value: u64, flags: u64);
    fn fn_57474(a: u64);
    fn fn_4ed34(blk: u64, x: u64) -> i64;
    fn fn_4ecb0(blk: u64, x: u64, y: u64);
    fn fn_4ec64(a: u64, b: u64);
    fn fn_56548() -> u64;
    fn fn_05340(a: u64, b: u64, c: u64);
    fn fn_4ebb8(blk: u64);
    fn fn_4e888(blk: u64, f: u64, x: u64);
    fn fn_4def0(blk: u64, x: u64) -> i64;
    fn fn_57afc(buf: u64, end: u64, base: u64) -> u64;
    fn fn_4dd10(blk: u64) -> i64;
    fn fn_4d8a8() -> i64;
    fn fn_5a7a0(blk: u64, entry: u64, reg: u64, out: u64) -> i64;
    fn fn_5a854(blk: u64, entry: u64, reg: u64, v: u64);
    fn fn_4d6a4() -> i64;
    fn fn_059a0();
    fn fn_0356c();
    fn fn_034ec();
    fn fn_03470();
    fn fn_4d3bc() -> i64;
    fn fn_54e84();
    fn fn_045bc(a: u64);
    fn fn_4d320(a: u64);
    fn fn_04004(a: u64);
    fn fn_58438(a: u64, b: u64);
    fn fn_03fec() -> u64;
    fn fn_03fe0(a: u64);
    fn fn_4d28c(a: u64, b: u64, c: u64);
    fn fn_05a98(a: u64);
    fn fn_4cfa8(blk: u64);
    fn fn_4cf50(dst: u64, src: u64);
    fn fn_4caec(a: u64, b: u64, c: u64, d: u64) -> i64;
    fn fn_5566c(s: u64, c: u64) -> u64;
    fn fn_54d88(a: u64, b: u64);
    fn fn_4c980(a: u64);
    fn fn_4c81c(blk: u64, a: u64);
    fn fn_4c61c(a: u64);
    fn fn_4bccc(a: u64, b: u64);
    fn fn_4bcc4(a: u64);
    fn fn_4b778(a: u64);
    fn fn_4b70c(blk: u64) -> u64;
    fn fn_4b5fc(blk: u64);
    fn fn_4b438(blk: u64) -> u64;
    fn fn_4b33c(blk: u64);
    fn fn_4b1e8(blk: u64);
    fn fn_5ae34() -> u64;
    fn fn_5ae40(v: u64);
    fn fn_4afd0(blk: u64);
    fn fn_4af78(blk: u64);
    fn fn_4add4(blk: u64);
    fn fn_4abb8(blk: u64, a: u64);
    fn fn_4aa70(blk: u64) -> i64;
    fn fn_4a90c(a: u64, b: u64);
    fn fn_4a82c(blk: u64);
    fn fn_4a5e0(blk: u64, a: u64) -> i64;
    fn fn_4a308(blk: u64, a: u64) -> i64;
    fn fn_4a008();
    fn fn_49bc4() -> u64;
    fn fn_49a20(blk: u64, a: u64);
    fn fn_4966c(a: u64);
    fn fn_49634();
    fn fn_492d0(blk: u64, a: u64);
    fn fn_491e8(blk: u64, a: u64);
    fn fn_48b08(blk: u64);
    fn fn_4899c(blk: u64);
    fn fn_48634(blk: u64);
    fn fn_484c0(blk: u64);
    fn fn_482f0();
    fn fn_58b30(a: u64) -> u64;
    fn fn_47c9c(a: u64, b: u64, c: u64);
    fn fn_4791c(a: u64, b: u64) -> u64;
    fn fn_478d0() -> i64;
    fn fn_479f8(blk: u64, a: u64, b: u64, c: u64) -> i64;
    fn fn_4793c(blk: u64);
    fn fn_548fc();
    fn fn_4d61c(state: u64) -> u64;
    fn fn_5ad88(us: u64);
}

/// Whether this processor is the console master (0x585a8).
macro_rules! master {
    () => {
        fn_585a8() != 0
    };
}

/// The master with an option bit set in the Hub's scratch register.
macro_rules! option {
    ($m:expr) => {
        (fn_585a8() != 0 && rd64(g!(-30920)) & ($m) != 0)
    };
}

/// A failing step: the time (0x569a8) goes into the message with `a`, then the error code.
#[inline(always)]
unsafe fn report(fmt: u64, a: u64, code: u64, sev: u64) {
    unsafe {
        let t = fn_569a8();
        fn_57844(g!(-31104) + fmt, a, t);
        fn_588e0(code, sev);
    }
}

#[inline(always)]
fn blk(nasid: u64) -> u64 {
    (nasid << 32) | g!(-30584)
}

#[inline(always)]
unsafe fn i32_at(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

#[inline(always)]
unsafe fn i16_at(a: u64) -> i64 {
    unsafe { rd16(a) as i16 as i64 }
}

/// Whether a later step runs: with bit 25 of the control word set, the master and option bit 20; with it clear, the master and option bit 35.
macro_rules! step_on {
    () => {{
        let v = fn_03f80();
        if v & M_S3 != 0 { option!(M_S4) } else { option!(FLAG35) }
    }};
}

/// 0x514c4: the start-up sequence run after the PROM has copied itself to RAM: discovers the node's I/O and the NUMAlink,
/// sizes memory, runs the diagnostics the control word selects and reports.
#[inline(never)]
#[unsafe(export_name = "rb_fn_514c4")]
#[unsafe(link_section = ".text.ovf.fn_514c4")]
pub unsafe extern "C" fn startup_sequence(count: u64, mode: u64) {
    unsafe {
        // 26 doublewords: with the compiler's own spills and saved registers the frame comes to SGI's 368 bytes.
        let mut frame = MaybeUninit::<[u64; 26]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let fb = frame.as_mut_ptr() as u64;
        macro_rules! sp {
            ($o:expr) => {
                fb + ($o)
            };
        }
        let pool = g!(-31104);
        // Progress code 65, then the control word, the Hub's I/O status and the link's port register.
        fn_57384(65);
        wr64(sp!(0), 0);
        let ctl0 = fn_03f80();
        let hub_a = rd64(g!(-30904));
        let ni = rd64(g!(-30608));
        let mut s3v = ni >> 56;
        let flag0 = (hub_a & 0x1000_0000 != 0) as u64;
        wr64(sp!(200), ctl0);
        fn_5862c();
        fn_5571c(10);
        fn_569cc(pool + 6248);
        fn_556d8(10);
        fn_57384(62);
        fn_05a1c();
        fn_57384(63);
        fn_5571c(10);
        fn_569cc(pool + 6296);
        fn_556d8(10);
        fn_5862c();
        if master!() && fn_513b0(mode) < 0 {
            fn_57844(pool + 6320);
            let r = rd64(g!(-30904));
            fn_54ecc(2, pool + 6360, r);
            fn_55918(152);
        }
        fn_5862c();
        fn_03aac();
        fn_5862c();
        if master!() {
            fn_569cc(pool + 6416);
            let v = fn_5ac1c();
            fn_512d8(v);
            fn_569cc(pool + 6440);
            let v = fn_5ac1c();
            fn_51244(v);
            fn_569cc(pool + 6472);
            fn_51228(u64::MAX);
            if count as i64 > 0 {
                let c1 = fn_5ac1c();
                let c2 = fn_5ac1c();
                let c3 = fn_5ac1c();
                let c4 = fn_5ac1c();
                let c5 = fn_5ac1c();
                let w0 = rd64(((NODE_RAM.wrapping_add(c2 << 32)) | 0x2000) + 72);
                let w3 = rd64(((NODE_RAM.wrapping_add(c4 << 32)) | 0x2000) + 72);
                let a0 = (w0 & MASK40) | NODE_RAM.wrapping_add(c3 << 32);
                let len = i32_at(a0 + 16) as u64;
                let a3 = (w3 & MASK40) | NODE_RAM.wrapping_add(c5 << 32);
                fn_549dc(len.wrapping_add(a3), (c1 << 32) | g!(-29944), 56);
            }
            fn_569cc(pool + 6496);
        }
        fn_5862c();
        fn_57384(91);
        wr64(sp!(192), flag0);
        let nasid0 = fn_5ac1c();
        let cpu = fn_5aa80();
        fn_511d4(nasid0, cpu);
        fn_5862c();
        let v = fn_03f80();
        fn_03f74(v | 0x800);
        if master!() {
            let n = fn_5ac1c();
            let rec = fn_50ff8((n << 32).wrapping_add(g!(-30856)), 0);
            wr64(sp!(8), rec);
            if rec == 0 {
                report(6528, s3v, 161, 1);
            }
            if rd32(g!(-30880)) != 0 || rd32(g!(-30688)) & 1 != 0 {
                let w = i16_at(rec + 32) as u64;
                if fn_50fc0(w) == 0 {
                    let w = i16_at(rec + 32) as u64;
                    fn_50d6c((w << 32).wrapping_add(0x9200_0000_0000_0000), rec);
                }
            }
            if count as i64 <= 0 {
                let n = fn_5ac1c();
                fn_50a28(n);
            } else {
                let s4 = rd64(sp!(200));
                fn_57384(79);
                let fl = if ((s4 << 13) as i64) < 0 { 16 } else { 0 };
                fn_50ad4(rec, mode | fl);
                fn_57384(90);
            }
            fn_50910(rec);
        }
        fn_5862c();
        if master!() {
            let sel = rd64(g!(-30912)) as i32 as i64;
            let n = fn_5ac1c();
            let r1 = fn_58b60(n, pool + 1568, sp!(16), 0, 0);
            let n = fn_5ac1c();
            let r2 = fn_58b60(n, pool + 1584, sp!(18), 0, 0);
            if sel == 0 {
                if !(r2 < 0 && rd64(g!(-30016)) != 0) {
                    let n = fn_5ac1c();
                    fn_507f4(n, 1);
                }
            } else if sel == 1 && !(r1 < 0 && rd64(g!(-30032)) != 0) {
                let n = fn_5ac1c();
                fn_507f4(n, 0);
            }
        } else {
            let n = fn_5ac1c();
            let w = rd64(g!(-30912)) as i32 as i64 as u64;
            fn_507f4(n, w);
        }
        fn_5862c();
        let me = fn_5ac1c();
        if master!() && mode != 2 {
            fn_57844(pool + 6560);
            if fn_504f4(mode) != 0 {
                let t = fn_569a8();
                fn_57844(pool + 6576, s3v, t);
            }
        }
        fn_5862c();
        if master!() {
            if mode != 2 {
                let s0 = fn_50340(mode);
                let rec = rd64(sp!(8));
                if rec != 0 {
                    let v = fn_50320(rec, 2);
                    if v != 0 {
                        wr16(v + 4, s0 as u16);
                    }
                }
            }
            let s2 = blk(me);
            if fn_4fe4c(s2, mode) != 0 {
                report(6608, s3v, 171, 2);
            }
            fn_4fd54(s2, 0);
        }
        fn_5862c();
        if master!() {
            let s2 = blk(me);
            let t3 = i32_at(s2 + 8);
            if t3 > 0 {
                let v = i16_at(s2 + 48);
                let mut go = 0;
                if v != -1 && rd8(s2 + ((v as u64) << 9) + 32) == 2 {
                    go = 1;
                }
                if go == 0 && t3 == 2 {
                    go = 2;
                }
                if go == 1 {
                    let n = fn_5ac1c();
                    if fn_4f770(rd8(s2 + 50) as u64, n, 0) < 0 {
                        fn_57844(pool + 6656);
                        fn_588e0(181, 2);
                    }
                } else if go == 2 {
                    wr64(g!(-30176), (rd64(g!(-30176)) & !0x3ffu64) | 0x12);
                }
            }
        }
        fn_5862c();
        if master!() {
            fn_4f414(1);
            let s2 = blk(me);
            let idx = i32_at(s2 + 24) as u64;
            let e = s2.wrapping_add(idx << 9);
            let (t0, a3, a2) = (rd8(e + 43) as u64, rd8(e + 44) as u64, rd64(e + 64));
            fn_569cc(pool + 6712, idx, a2, a3, t0);
            let idx = i32_at(s2 + 24) as u64;
            let e = s2.wrapping_add(idx << 9);
            fn_57844(pool + 6760, rd8(e + 44) as u64, rd8(e + 43) as u64);
            fn_4f118(4418);
            let a3 = rd64(g!(-30608)) | 0xffff;
            wr64(g!(-30608), a3);
            let s4a = pool + 1304;
            let mut s0: u64;
            let mut redo = false;
            if rd32(g!(-30880)) != 0 {
                let n = fn_5ac1c();
                fn_58b60(n, s4a, sp!(24), pool + 1320, 0);
                s0 = fn_55590(sp!(24));
            } else {
                let v = fn_04010();
                let r = fn_4f0d0(v);
                s0 = r as u64;
                if r < 0 {
                    redo = true;
                    let n = fn_5ac1c();
                    fn_58b60(n, s4a, sp!(24), pool + 1320, 0);
                    s0 = fn_55590(sp!(24));
                }
            }
            wr8(s2 + 40, s0 as u8);
            let t0 = (rd64(g!(-30616)) & g!(-29936)) | (s0 << 48);
            wr64(g!(-30616), t0);
            fn_4f118(4446);
            fn_4efcc(s2, 0);
            if redo {
                s0 = fn_4ee80(s2, 0) as u64;
            }
            if (s0 as i64) < 0 {
                fn_57844(pool + 6784, rd8(s2 + 44) as u64, rd8(s2 + 43) as u64);
                s0 = 0;
            }
            fn_581b4(sp!(24), pool + 368, s0);
            let n = fn_5ac1c();
            fn_55104(n, s4a, sp!(24), 0);
            wr8(s2 + 40, s0 as u8);
        }
        if master!() {
            let v = fn_03f80();
            let s2 = blk(me);
            let t3 = i32_at(s2 + 8);
            let mut t5 = 0x40_0000 | v;
            if t3 > 0 {
                let mut a0 = s2;
                let mut t2 = 0;
                loop {
                    let kind = rd8(a0 + 32);
                    t2 += 1;
                    if kind == 1 {
                        let t4 = rd32(a0 + 36) as u64;
                        if t4 & 0x1_0000 == 0 {
                            if t4 & 0x80_0000 != 0 {
                                t5 |= 0x10_0000;
                            }
                            if t4 & 0x100_0000 != 0 {
                                t5 |= 0x20_0000;
                            }
                            if t4 & 0x40_0000 != 0 {
                                t5 |= 0x8_0000;
                            }
                            if t4 & 0x800_0000 == 0 {
                                t5 &= !0x40_0000u64;
                            }
                        }
                    }
                    if t2 == t3 {
                        break;
                    }
                    a0 += 512;
                }
            }
            fn_03f74(t5);
        }
        fn_57474(0x78_0000);
        if master!() && rd64(g!(-30608)) & (1 << 55) != 0 {
            let s2 = blk(me);
            let s0 = fn_4ed34(s2, 0);
            s3v = s0 as u64;
            fn_57844(pool + 6824, s0 as u64);
            if s0 < 0 {
                report(6864, 0, 177, 2);
            } else {
                let t9 = (rd64(g!(-30608)) & (u64::MAX >> 8)) | ((s0 as u64) << 56);
                wr64(g!(-30608), t9);
                fn_4ecb0(s2, 0, s0 as u64);
                fn_581b4(sp!(32), pool + 368, s0 as u64);
                let n = fn_5ac1c();
                let off = if rd32(g!(-30880)) == 0 { 392 } else { 376 };
                fn_55104(n, pool + off, sp!(32), 0);
                let v = fn_04010();
                fn_4ec64(v, s0 as u64);
            }
        }
        if master!() && fn_56548() == 0 {
            fn_57844(pool + 4688);
            fn_05340(0, 253, pool + 4720);
        }
        fn_5862c();
        if !master!() && fn_56548() == 0 {
            fn_57844(pool + 4688);
            fn_05340(0, 253, pool + 4720);
        }
        fn_5862c();
        fn_5862c();
        let flag296 = if master!() && rd64(g!(-30920)) & FLAG35 != 0 {
            fn_4ebb8(blk(me));
            1
        } else {
            0
        };
        if option!(FLAG35) {
            fn_569cc(pool + 6920);
            let s2 = blk(me);
            fn_4e888(s2, g!(-31048), 0);
            if fn_4def0(s2, 0) < 0 {
                report(6976, s3v, 172, 2);
            }
            let v = fn_03f80();
            let adj: i64;
            if ((v << 10) as i64) < 0 {
                adj = 0;
            } else {
                let n = fn_5ac1c();
                fn_58b60(n, pool + 7016, sp!(40), pool + 1320, 0);
                let r = fn_57afc(sp!(40), 0, 0);
                adj = r as i16 as i64;
                if adj != 0 {
                    fn_57844(pool + 7032, adj as u64);
                }
            }
            wr64(sp!(184), s3v);
            let mut s5 = 0i64;
            let mut t3 = i32_at(s2 + 8);
            if t3 > 0 {
                let mut p = s2;
                loop {
                    if rd8(p + 32) == 1 {
                        let v = (i16_at(p + 34) as i32).wrapping_add(adj as i32) as i16;
                        wr16(p + 34, v as u16);
                        if v as i64 >= 64 {
                            let c = fn_03f80();
                            fn_03f74(0x100_0000 | c);
                        }
                        t3 = i32_at(s2 + 8);
                    }
                    s5 += 1;
                    if s5 >= t3 {
                        break;
                    }
                    p += 512;
                }
            }
            fn_569cc(pool + 7072);
            fn_4e888(s2, g!(-31048), 0);
            if fn_4dd10(s2) < 0 {
                report(7104, s3v, 173, 2);
            }
            if fn_4d8a8() < 0 {
                report(7152, s3v, 174, 2);
            }
            let v = fn_03f80();
            if ((v << 41) as i64) >= 0 {
                let mut t3 = i32_at(s2 + 8);
                if t3 > 0 {
                    let mut i = 0i64;
                    loop {
                        let a3 = s2.wrapping_add((i as u64) << 9);
                        if rd8(a3 + 32) == 1 {
                            let t0 = i16_at(a3 + 34) >> 4;
                            i += 1;
                            if t0 != 0 {
                                fn_57844(pool + 7200);
                                t3 = i32_at(s2 + 8);
                                let mut s5 = 0i64;
                                if t3 > 0 {
                                    let mut p = s2;
                                    loop {
                                        if rd8(p + 32) == 1 {
                                            if rd32(p + 36) & 0x800_0000 == 0 {
                                                let a2 = rd8(p + 43) as u64;
                                                fn_57844(pool + 7272, rd8(p + 44) as u64, a2);
                                            }
                                            t3 = i32_at(s2 + 8);
                                        }
                                        s5 += 1;
                                        if s5 >= t3 {
                                            break;
                                        }
                                        p += 512;
                                    }
                                }
                                fn_57844(pool + 7296);
                                fn_588e0(147, 1);
                                t3 = i32_at(s2 + 8);
                                i = s5 + 1;
                            }
                        } else {
                            i += 1;
                        }
                        if i >= t3 {
                            break;
                        }
                    }
                }
            }
            let a3 = rd64(g!(-30608)) | (1 << 51);
            wr64(sp!(104), a3);
            wr64(g!(-30608), a3);
            let mut t3 = i32_at(s2 + 8);
            if t3 > 0 {
                let mut s5 = 0i64;
                let mut p = s2;
                loop {
                    if rd8(p + 32) == 1 {
                        let t2 = rd32(p + 36);
                        if t2 & 0x1_0000 != 0 && t2 & 0x1000_0000 == 0 {
                            if fn_5a7a0(s2, s5 as u64, 0x60_0108, sp!(104)) < 0 {
                                fn_57844(pool + 7320);
                            } else {
                                fn_5a854(s2, s5 as u64, 0x60_0108, (1 << 51) | rd64(sp!(104)));
                            }
                            t3 = i32_at(s2 + 8);
                        }
                    }
                    s5 += 1;
                    if s5 >= t3 {
                        break;
                    }
                    p += 512;
                }
            }
            if fn_4d6a4() < 0 {
                report(7352, s3v, 175, 2);
            }
        } else if !master!() {
            fn_569cc(pool + 7464);
        } else {
            fn_569cc(pool + 7392);
            fn_4e888(blk(me), g!(-31048), 0);
            let a3 = rd64(g!(-30608)) | (1 << 51);
            wr64(g!(-30608), a3);
            fn_569cc(pool + 7424);
            if rd64(g!(-30608)) & 0xffff == 0xffff {
                loop {
                    if fn_4d61c(sp!(0)) != 0 {
                        break;
                    }
                    fn_5ad88(100_000);
                    if rd64(g!(-30608)) & 0xffff != 0xffff {
                        break;
                    }
                }
            }
        }
        fn_5862c();
        let mut s0 = rd64(g!(-30608)) as i16 as i64;
        if master!() {
            if s0 < 0 {
                fn_57844(pool + 7504);
                fn_588e0(176, 2);
                s0 = 0;
            } else {
                fn_569cc(pool + 7544, s0 as u64);
            }
            fn_581b4(sp!(112), pool + 368, s0 as u64);
            let n = fn_5ac1c();
            fn_55104(n, pool + 7576, sp!(112), 0);
            if option!(FLAG35) {
                fn_4fd54(blk(me), 1);
            }
        } else if s0 < 0 {
            s0 = 0;
        }
        let s0 = s0 as u64;
        fn_5862c();
        fn_5571c(10);
        fn_569cc(pool + 5640);
        fn_556d8(10);
        fn_57384(60);
        fn_059a0();
        fn_57384(61);
        fn_5571c(10);
        fn_569cc(pool + 7584);
        fn_556d8(10);
        fn_5571c(10);
        fn_569cc(pool + 7616);
        fn_556d8(10);
        fn_03aac();
        fn_0356c();
        fn_034ec();
        fn_03470();
        let v = fn_03f80();
        fn_03f74(v & !2u64);
        if option!(FLAG35) && fn_4d3bc() < 0 {
            report(7664, s3v, 174, 2);
        }
        if master!() {
            fn_569cc(pool + 7712, s0);
            fn_54e84();
            fn_4f118(4908);
        }
        fn_5862c();
        if !master!() {
            fn_045bc(8480);
        } else {
            fn_045bc(4240);
            fn_4d320(s0);
            fn_045bc(4240);
        }
        fn_5862c();
        wr64(sp!(184), s3v);
        if master!() && s0 != 0 {
            let v = fn_04010();
            let n = fn_5ac1c();
            fn_04004(v | (n << 32));
            let v = fn_04010();
            let n = fn_5ac1c();
            fn_58438(v, n);
            let a = fn_03fec();
            let n = fn_5ac1c();
            fn_03fe0(a | (n << 32));
            fn_569cc(pool + 7736);
            let c1 = fn_5ac1c();
            let c2 = fn_5ac1c();
            let flag = rd64(sp!(192));
            fn_4d28c(flag, NODE_RAM.wrapping_add(c1 << 32), M_S3 | NODE_RAM.wrapping_add(c2 << 32));
        }
        fn_5862c();
        let s5 = fn_5ac1c();
        if !master!() && s0 != 0 {
            let v = fn_04010();
            let n = fn_5ac1c();
            fn_04004(v | (n << 32));
            let v = fn_04010();
            let n = fn_5ac1c();
            fn_58438(v, n);
            let a = fn_03fec();
            let n = fn_5ac1c();
            fn_03fe0(a | (n << 32));
        }
        fn_5862c();
        fn_4f118(4981);
        let v = fn_03f80();
        fn_03f74(v | 0x400_0000);
        fn_5862c();
        fn_5571c(10);
        fn_569cc(pool + 7776, s0);
        fn_556d8(10);
        fn_57384(62);
        fn_05a98(s0);
        fn_57384(63);
        let fmt = pool + 6296;
        fn_5571c(10);
        fn_569cc(fmt);
        fn_556d8(10);
        fn_5862c();
        if master!() {
            let v = fn_03f80();
            if ((v << 39) as i64) < 0 {
                fn_4cfa8(blk(s5));
            }
            let n = fn_5ac1c();
            fn_58b60(n, pool + 1472, sp!(120), 0, 0);
            fn_4cf50(sp!(136), sp!(120));
            fn_57844(pool + 7816);
            let n = fn_5ac1c();
            if fn_4caec(n, 1, sp!(120), mode) < 0 {
                fn_57844(pool + 1020);
                let msg = if fn_5566c(sp!(120), 48) == 0 {
                    false
                } else if fn_5566c(sp!(120), 49) != 0 {
                    true
                } else {
                    fn_5566c(sp!(136), 48) == 0
                };
                if msg {
                    fn_57844(pool + 5416);
                    fn_57844(pool + 5496);
                    let r = rd64(g!(-30904));
                    fn_54ecc(2, pool + 7856, r);
                    fn_55918(152);
                }
            }
            fn_57844(pool + 7912);
            let v = fn_03f80();
            if ((v << 7) as i64) >= 0 {
                let n = fn_5ac1c();
                fn_54d88(n, sp!(120));
            }
            let n = fn_5ac1c();
            fn_4c980(n);
        }
        fn_5862c();
        if master!() && !option!(FLAG35) {
            let s2 = g!(-30584) | (s5 << 32);
            let a1 = i32_at(s2 + 24) as u64;
            if fn_5a7a0(s2, a1, 0x60_0000, sp!(152)) == -1 {
                fn_57844(pool + 7920);
            } else {
                let a1 = (rd64(sp!(152)) >> 8) & 0x1ff;
                fn_4c81c(s2, g!(-30584) | (a1 << 32));
            }
        }
        if master!() {
            let n = fn_5ac1c();
            fn_4c61c(n);
        }
        if option!(FLAG35) {
            let n = fn_5ac1c();
            fn_4bccc(n, mode);
        } else {
            let n = fn_5ac1c();
            fn_4bcc4(n);
        }
        fn_5862c();
        if master!() {
            let n = fn_5ac1c();
            fn_4b778(n);
        }
        fn_4f118(5108);
        if master!() {
            let s2 = blk(s5);
            let r = fn_4b70c(s2);
            wr32(sp!(160), r as u32);
            if r != 0 {
                fn_4efcc(s2, 1);
                fn_4b5fc(s2);
                let q = fn_4b438(s2);
                if q == 0 {
                    let v = fn_03f80();
                    fn_03f74(M_S3 | v);
                    fn_4b33c(s2);
                    fn_4f414(2);
                    let a3 = s2.wrapping_add((i32_at(s2 + 28) as u64) << 9);
                    if rd8(a3 + 40) > 0 {
                        let a2 = rd8(a3 + 43) as u64;
                        fn_57844(pool + 7960, rd8(a3 + 44) as u64, a2);
                    }
                    fn_569cc(pool + 7984);
                    fn_4e888(s2, g!(-31048), 0);
                } else if q == 1 {
                    fn_57844(pool + 8016, rd8(s2 + 44) as u64, rd8(s2 + 43) as u64);
                    fn_57844(pool + 8056);
                    fn_4b1e8(s2);
                    let v = fn_5ae34();
                    fn_5ae40((v & !0xf0u64) | 0x0ead_0030);
                }
            }
        }
        fn_57474(M_S3);
        let v = fn_03f80();
        if M_S3 & v != 0 && option!(FLAG35) {
            fn_4afd0(blk(s5));
        }
        if master!() && rd32(sp!(160)) == 0 {
            fn_4af78(blk(s5));
        }
        if step_on!() && flag296 == 0 {
            fn_4ebb8(blk(s5));
        }
        if step_on!() {
            let s2 = blk(s5);
            fn_4add4(s2);
            let a1 = s2.wrapping_add((i32_at(s2 + 28) as u64) << 9);
            fn_4abb8(s2, rd8(a1 + 40) as i8 as i64 as u64);
            if fn_4aa70(s2) < 0 {
                fn_57844(pool + 8096);
                fn_588e0(178, 1);
            }
        }
        if master!() {
            let n = fn_5ac1c();
            fn_4a90c(n, 0);
        }
        fn_5862c();
        if step_on!() {
            fn_569cc(pool + 8168);
            fn_57384(81);
            let s2 = blk(s5);
            fn_4a82c(s2);
            if fn_4a5e0(s2, rd8(s2 + 40) as i8 as i64 as u64) == -1 {
                report(8216, rd64(sp!(184)), 159, 1);
            }
            fn_569cc(pool + 8272);
            fn_57384(80);
            if fn_4a308(s2, rd8(s2 + 40) as i8 as i64 as u64) < 0 {
                report(8320, rd64(sp!(184)), 158, 1);
            }
        }
        fn_5862c();
        if master!() {
            fn_4a008();
        }
        fn_5862c();
        if master!() {
            wr32(sp!(164), fn_49bc4() as u32);
        }
        fn_5862c();
        if step_on!() {
            let a0 = blk(s5);
            fn_49a20(a0, rd8(a0 + 40) as i8 as i64 as u64);
        }
        fn_5862c();
        fn_5571c(10);
        fn_569cc(pool + 8368);
        fn_556d8(10);
        fn_03aac();
        fn_5862c();
        if master!() {
            fn_4966c(i32_at(sp!(164)) as u64);
        }
        fn_5862c();
        if step_on!() {
            let v = fn_03f80();
            if ((v << 3) as i64) < 0 {
                let v = fn_03f80();
                if ((v << 44) as i64) >= 0 {
                    fn_49634();
                } else {
                    fn_57844(pool + 8392);
                }
            }
        }
        if step_on!() {
            let s2 = blk(s5);
            fn_492d0(s2, rd8(s2 + 40) as i8 as i64 as u64);
            fn_491e8(s2, rd8(s2 + 40) as i8 as i64 as u64);
            fn_48b08(s2);
            fn_4899c(s2);
            fn_48634(s2);
            fn_484c0(s2);
        }
        if master!() {
            fn_482f0();
        }
        fn_4f118(5355);
        fn_5862c();
        if master!() {
            let v0 = rd8(g!(-31096) + 8) as u64;
            let t9 = rd64(g!(-30608));
            let ra = rd8(g!(-31096) + 9) as u64;
            let t9 = (((t9 & g!(-29928)) | (v0 << 24)) & g!(-30304)) | (ra << 32);
            wr64(g!(-30608), t9);
        }
        let v = fn_03f80();
        let on = if M_S3 & v != 0 { option!(M_S4) } else { option!(FLAG35) };
        if on {
            let s2 = blk(s5);
            let mut n = i32_at(s2 + 8);
            if n > 0 {
                let mut t3 = 0i64;
                let mut t2 = s2;
                loop {
                    let k = rd8(t2 + 32);
                    t3 += 1;
                    if k == 1 && 0x1_0000 & rd32(t2 + 36) != 0 {
                        let a3 = rd8(s2 + 40);
                        if rd8(t2 + 40) == a3 {
                            let t4 = i16_at(t2 + 34) as u64;
                            let t4 = t4 << 32;
                            let t1 = g!(-30664).wrapping_add(t4);
                            let t0 = rd64(t1 + 264);
                            let b = g!(-30824).wrapping_add(t4);
                            let t5 = rd32(b + 160) as u64;
                            let t4b = rd32(b + 164) as u64;
                            wr64(t1 + 264, t0 | (t5 << 24) | (t4b << 32));
                            n = i32_at(s2 + 8);
                        }
                    }
                    if t3 >= n {
                        break;
                    }
                    t2 += 512;
                }
            }
        }
        let v = fn_03f80();
        let mut go_5340 = false;
        if M_S4 & v != 0 {
            go_5340 = fn_58b30(0) == g!(-31096) + 240 || master!();
        } else {
            let v = fn_03f80();
            if ((v << 42) as i64) >= 0 {
                let v = fn_03f80();
                let on = if M_S3 & v != 0 { option!(M_S4) } else { option!(FLAG35) };
                if on {
                    let v = fn_03f80();
                    if ((v << 1) as i64) < 0 {
                        fn_57844(pool + 8456, 15);
                        fn_47c9c(pool + 2088, 4, mode);
                    }
                    if count as i64 > 0 {
                        let s0b = pool + 2088;
                        if rd64(g!(-30920)) & (1 << 33) != 0 {
                            let s2 = if fn_4791c(s0b, s0b) == 0 { pool + 2096 } else { s0b };
                            if fn_478d0() == -1 {
                                fn_57844(pool + 8992, s2);
                                let a1 = rd32(g!(-30880));
                                fn_47c9c(s0b, if a1 != 0 { 4 } else { 5 }, mode);
                            } else {
                                fn_57844(pool + 9032, s2);
                                fn_47c9c(s0b, 5, mode);
                            }
                            fn_57844(pool + 9072);
                        } else {
                            fn_57844(pool + 8728);
                            let s2 = blk(s5);
                            if fn_479f8(s2, sp!(168), sp!(172), sp!(176)) < 0 {
                                fn_57844(pool + 8888);
                                fn_57844(pool + 8944);
                            } else {
                                let a2 = i32_at(sp!(172)) as u64;
                                let a1 = i16_at(sp!(168)) as u64;
                                fn_57844(pool + 8776, a1, a2);
                                fn_57844(pool + 8824);
                                fn_55104(i16_at(sp!(176)) as u64, pool + 4872, pool + 8880, 0);
                                fn_5ad88(2_000_000);
                                fn_4793c(s2);
                                fn_548fc();
                            }
                        }
                    } else {
                        let v = (rd64(g!(-29920)) as i64 >> 12) & 3;
                        if v == 0 {
                            fn_57844(pool + 8528);
                            fn_57844(pool + 8568);
                            fn_588e0(167, 1);
                        } else if v == 1 {
                            fn_57844(pool + 8616);
                            fn_57844(pool + 8568);
                            fn_588e0(168, 1);
                        } else {
                            fn_57844(pool + 8664);
                        }
                    }
                    go_5340 = true;
                }
            } else {
                let v = fn_03f80();
                go_5340 = if M_S3 & v != 0 { option!(M_S4) } else { option!(FLAG35) };
            }
        }
        if go_5340 {
            fn_05340(-2i64 as u64, 0, pool + 9096);
        }
        fn_5571c(10);
        let a1 = if master!() { pool + 912 } else { pool + 920 };
        fn_57844(pool + 9120, a1);
        fn_556d8(10);
        let f: extern "C" fn() = core::mem::transmute(0xffff_ffff_bfc0_0010u64);
        f();
    }
}
