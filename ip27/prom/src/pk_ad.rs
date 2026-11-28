//! Work package ad: the partition variables and the NUMAlink port settings of slice 5 (flash 0x4c61c, 0x4c980, 0x4d320, 0x4d3bc, 0x4d6a4). Spec: docs/research/specs/spec-ip27prom-ad.md.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr64, wr8};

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
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_569cc(fmt: u64, ...) -> u64;
    fn fn_58b60(nasid: u64, name: u64, buf: u64, default: u64, flags: u64) -> i64;
    fn fn_55104(nasid: u64, name: u64, value: u64, flags: u64);
    fn fn_55220(nasid: u64, name: u64, value: u64, msg: u64, a: u64, b: u64) -> i64;
    fn fn_581b4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_58438(rec: u64, nasid: u64);
    fn fn_3d37c(rec: u64) -> i64;
    fn fn_3d334(rec: u64) -> i64;
    fn fn_3d2ec(rec: u64) -> i64;
    fn fn_4667c(p: u64, len: u64) -> u64;
    fn fn_54e20(s: u64) -> u64;
    fn fn_045bc(us: u64);
    fn fn_045d4();
    fn fn_03f80() -> u64;
    fn fn_5ac1c() -> u64;
    fn fn_57afc(buf: u64, end: u64, base: u64) -> u64;
    fn fn_5a7a0(blk: u64, idx: u64, reg: u64, out: u64) -> i64;
    fn fn_5a854(blk: u64, idx: u64, reg: u64, v: u64) -> i64;
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

/// 0x4c61c: `(nasid)`: on an Origin 200 (the machine word at flash 0x10000090 is non-zero) gives `DomainID`, `ClusterID` and
/// `CellID` the value of `PartitionID` (default "0") when they are unset. Otherwise reads the three ids from the node's record
/// (0x58438, then 0x3d37c, 0x3d334 and 0x3d2ec) and stores each that is not negative as a decimal string.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4c61c")]
#[unsafe(link_section = ".text.fn_4c61c")]
pub unsafe extern "C" fn set_partition_ids(nasid: u64) {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 80]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let pool = g!(-31104);
        if rd32(k!(0x9000_0000_1000_0090)) != 0 {
            fn_58b60(nasid, pool + 1304, sp, pool + 1320, 0);
            macro_rules! ensure {
                ($off:expr) => {
                    if fn_58b60(nasid, pool + $off, 0, 0, 0) < 0 {
                        fn_55104(nasid, pool + $off, sp, 0);
                    }
                };
            }
            ensure!(1328);
            ensure!(1344);
            ensure!(1360);
        } else {
            fn_58438(sp + 8, nasid);
            let v = fn_3d37c(sp + 8);
            if v >= 0 {
                fn_581b4(sp, pool + 368, v as u64);
                fn_55104(nasid, pool + 1328, sp, 0);
            }
            let v = fn_3d334(sp + 8);
            if v >= 0 {
                fn_581b4(sp, pool + 368, v as u64);
                fn_55104(nasid, pool + 1344, sp, 0);
            }
            let v = fn_3d2ec(sp + 8);
            if v >= 0 {
                fn_581b4(sp, pool + 368, v as u64);
                fn_55104(nasid, pool + 1360, sp, 0);
            }
        }
    }
}

/// 0x4c980: `(nasid)`: drops the banks whose size character is '0' from the list `DisableMemMask` holds. A list that has lost
/// characters is stored back with 0x55220 (its message is "Enabling empty bank(s)") and that call's answer is the result; 0 otherwise.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4c980")]
#[unsafe(link_section = ".text.fn_4c980")]
pub unsafe extern "C" fn drop_empty_banks(nasid: u64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 7]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let pool = g!(-31104);
        let list = sp;
        let sizes = sp + 16;
        let out = sp + 32;
        if fn_58b60(nasid, pool + 1472, list, 0, 0) < 0 {
            return 0;
        }
        fn_58b60(nasid, pool + 11800, sizes, pool + 11816, 0);
        fn_4667c(out, 9);
        let mut kept = 0u64;
        if fn_54e20(list) != 0 {
            let mut i = 0u64;
            let mut w = out;
            loop {
                let c = rd8(list + i);
                if rd8(sizes + c as u64 - 48) != 48 {
                    wr8(w, c);
                    w += 1;
                    kept += 1;
                }
                i += 1;
                if i >= fn_54e20(list) {
                    break;
                }
            }
        }
        let after = fn_54e20(out);
        if after != fn_54e20(list) {
            wr8(out + kept, 0);
            return fn_55220(nasid, pool + 1472, out, pool + 22648, 0, 1);
        }
        0
    }
}

/// 0x4d320: `(x)`: writes the network interface's port register three times (the old value twice, then the old value with `x` in
/// bits 15:8 and bit 16 clear), each with a barrier before and after and a 20 microsecond wait.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d320")]
#[unsafe(link_section = ".text.fn_4d320")]
pub unsafe extern "C" fn set_port_field(x: u64) {
    unsafe {
        let ni = k!(0x9200_0000_0160_0000);
        let old = rd64(ni);
        let new = (old & !0x1_ff00u64) | (x << 8);
        let mut v = old;
        let mut next = old;
        let mut i = 0;
        while i != 3 {
            fn_045d4();
            wr64(ni, v);
            fn_045d4();
            fn_045bc(20);
            i += 1;
            v = next;
            next = new;
        }
    }
}

/// 0x4d3bc: gives 0 or -1: the coarse protection mode. With bit 21 of the control word clear it reads the variable `force_coarse` (0x58b60,
/// 0x57afc) and prints it when non-zero; a non-zero value, or bit 24 of the control word, sends it on. It prints the mode line and, for each hub
/// entry from index 1 whose flag word has bit 28 clear, the entry, reads the neighbour's port register (0x5a7a0, register 0x600000), puts the entry's
/// halfword +34 in bits 15:8 when bit 16 of the flag word is set, clears bit 17 and writes it back (0x5a854). A failed read or write gives -1.
/// Every exit but the first prints the closing line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d3bc")]
#[unsafe(link_section = ".text.fn_4d3bc")]
pub unsafe extern "C" fn set_neighbour_ports() -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 9]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let pool = g!(-31104);
        let mut count = 0i64;
        let mut go = false;
        if (fn_03f80() << 10) as i64 >= 0 {
            let node = fn_5ac1c();
            fn_58b60(node, pool + 9728, sp, 0, 0);
            count = fn_57afc(sp, 0, 0) as u32 as i32 as i64;
            if count != 0 {
                fn_57844(pool + 9744, count as u64);
                go = true;
            }
        }
        if !go && (fn_03f80() << 39) as i64 >= 0 {
            return 0;
        }
        fn_57844(pool + 9776);
        let blk = (fn_5ac1c() << 32) | k!(0xa800_0000_01b0_0000);
        let ni = k!(0x9200_0000_0160_0000);
        let reg = rd64(ni) & k!(!0x2_0000u64);
        wr64(sp + 64, reg);
        wr64(ni, reg);
        let r: i64 = 'run: {
        if lw(blk + 8) >= 2 {
            let mut i = 1u64;
            let mut e = blk + 512;
            loop {
                if rd8(e + 32) as u64 == k!(1) && rd32(e + 36) as u64 & k!(0x1000_0000) == 0 {
                    fn_569cc(pool + 9816, i, rd64(e + 64), rd16(e + 34) as i16 as i64 as u64);
                    if fn_5a7a0(blk, i, k!(0x60_0000), sp + 64) < 0 {
                        break 'run -1;
                    }
                    let mut v = rd64(sp + 64);
                    if rd32(e + 36) as u64 & k!(0x1_0000) != 0 {
                        fn_569cc(pool + 760, i, rd64(e + 64), rd16(e + 34) as i16 as i64 as u64);
                        v = (rd64(sp + 64) & k!(!0x1_ff00u64)) | ((rd16(e + 34) as i16 as i64 as u64) << 8);
                        wr64(sp + 64, v);
                    }
                    let w = v & k!(!0x2_0000u64);
                    wr64(sp + 64, w);
                    if fn_5a854(blk, i, k!(0x60_0000), w) < 0 {
                        break 'run -1;
                    }
                }
                i += 1;
                e += 512;
                if i as i64 >= lw(blk + 8) {
                    break;
                }
            }
        }
        0
        };
        fn_57844(pool + 9872);
        r
    }
}

/// 0x4d6a4: `Distributing NASIDs`: gives 0 or -1. Sets the network interface's low halfword from the local table's +34 halfword, then for each hub
/// entry from index 1 sets the neighbour's register: with bit 16 of the entry's flag word (printing the entry) register 0x600000 gets its halfword
/// +34 in bits 15:8, without it register 0x600108 gets that halfword in its low 16 bits.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d6a4")]
#[unsafe(link_section = ".text.fn_4d6a4")]
pub unsafe extern "C" fn set_neighbour_ids() -> i64 {
    unsafe {
        let mut out = 0u64;
        let outp = &mut out as *mut u64 as u64;
        let mut pad = MaybeUninit::<[u64; 2]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
        fn_569cc(g!(-31104) + 736);
        let blk = (fn_5ac1c() << 32) | k!(0xa800_0000_01b0_0000);
        let ni = k!(0x9200_0000_0160_0108);
        wr64(ni, (rd16(blk + 34) as i16 as i64 as u64) | (rd64(ni) & k!(!0xffffu64)));
        if lw(blk + 8) < 2 {
            return 0;
        }
        let mut i = 1u64;
        let mut e = blk + 512;
        loop {
            if rd8(e + 32) as u64 == k!(1) {
                if rd32(e + 36) as u64 & k!(0x1_0000) != 0 {
                    fn_569cc(g!(-31104) + 760, i, rd64(e + 64), rd16(e + 34) as i16 as i64 as u64);
                    if fn_5a7a0(blk, i, k!(0x60_0000), outp) < 0 {
                        return -1;
                    }
                    let w = (rd64(outp) & k!(!0x1_ff00u64)) | ((rd16(e + 34) as i16 as i64 as u64) << 8);
                    wr64(outp, w);
                    if fn_5a854(blk, i, k!(0x60_0000), w) < 0 {
                        return -1;
                    }
                } else {
                    fn_569cc(g!(-31104) + 808, i);
                    if fn_5a7a0(blk, i, k!(0x60_0108), outp) < 0 {
                        return -1;
                    }
                    let w = (rd16(e + 34) as i16 as i64 as u64) | (rd64(outp) & k!(!0xffffu64));
                    wr64(outp, w);
                    if fn_5a854(blk, i, k!(0x60_0108), w) < 0 {
                        return -1;
                    }
                }
            }
            i += 1;
            e += 512;
            if i as i64 >= lw(blk + 8) {
                return 0;
            }
        }
    }
}
