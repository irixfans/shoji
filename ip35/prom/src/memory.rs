//! The memory subsystem (see subsystems.tsv): the pattern fills and checks of the memory test, the DIMM and syndrome
//! text of its reports and two small helpers. Scenarios are in tools/ip27prom-diff/scenarios_ip35_memory1.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd64, rd8, wr64, wr8};

/// The address of a word of the string pool, as the PROM forms it: the mapped flash window plus a pool offset.
const POOL: u64 = 0xC000_0000_1FC7_6FA8;
/// The table area the syndrome decoder's lists sit in.
const SYNDROME_TABLES: u64 = 0xC000_0000_1FD3_A958;
/// A node register the PROM writes `0x11111111` to before it reports a failed access.
const MARK_REG: u64 = 0x9200_0000_0100_0020;
const MARK: u64 = 0x1111_1111;
/// The register whose bits 33:32 (of the doubleword) swap the DIMM numbering.
const DIMM_SWAP_REG: u64 = 0x9200_0000_0178_0008;
/// A pass over the range checks its deadline once per this many bytes.
const BLOCK: u64 = 0x1_0000;
/// The node register whose bit 0 the range set-up holds set while it works (node bits start at 33).
const NODE_ENABLE_REG: u64 = 0x9200_0000_01FE_0000;
/// The node register whose bit 1 the pattern run sets; bit 0 of it swaps the pair numbering in a failure report.
const NODE_MODE_REG: u64 = 0x9200_0000_01FC_0000;
/// The node register whose doubleword +8 holds the bank size and enable fields.
const NODE_BANK_REG: u64 = 0x9200_0000_01F8_0000;
/// The string pool as the environment-variable names see it, 0x8000 below `POOL`.
const ENV_POOL: u64 = POOL - 0x8000;
/// The base of the directory space the range clear works in.
const DIRECTORY_BASE: u64 = 0x9000_0001_4000_0000;

unsafe extern "C" {
    fn fn_10268();
    fn fn_03084();
    fn fn_30f0c(rec: u64, a1: u64, a2: u64) -> u64;
    fn fn_3288c(start: u64, end: u64, mode: u64, buf: u64, n: u64) -> i64;
    fn fn_32e38(ctx: u64, start: u64, end: u64, mode: u64, buf: u64, n: u64) -> i64;
    fn fn_568f4(node: u64, a1: u64, a2: u64, limit: u64, mode: u64) -> i64;
    fn fn_58948(dst: u64, c: u64, n: u64);
    fn fn_5c2c0(ctx: u64, start: u64, end: u64);
    fn fn_116c0(unused: u64, first: u64, last: u64);
    fn fn_67d4c(fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b5d0() -> u64;
    fn fn_55b34(node: u64, out: u64);
    fn fn_058dc(start: u64, end: u64, value: u64);
    fn fn_076c4(nasid: u64, bank: i32, base: *mut u64, size: *mut u64);
    fn fn_5c3c4(deadline: *mut u64) -> u64;
    fn fn_674d8(dst: u64, src: u64) -> u64;
    fn fn_675c8(dst: u64, src: u64) -> u64;
    fn fn_675f4(out: u64, fmt: u64, ...) -> u64;
    fn fn_6b934(buf: u64, saved: u64) -> u64;
    fn fn_6b99c(saved: u64);
    fn fn_10df8(start: u64, end: u64, p1: u64, p2: u64, mask: u64, rec: u64, max: u64) -> i64;
    fn fn_10c50(start: u64, end: u64, even: u64, odd: u64, bits: u64, rec: u64, max: u64) -> i64;
    fn fn_10784(start: u64, end: u64, even: u64, odd: u64, mask: u64, rec: u64, max: u64) -> i64;
    fn fn_105f8(start: u64, end: u64, pat: u64, step: u64, bits: u64, rec: u64, max: u64) -> i64;
    fn fn_1029c(start: u64, end: u64, pat: u64, step: u64, mask: u64, rec: u64, max: u64) -> i64;
    fn fn_1013c(out: u64, addr: u64) -> u64;
    fn fn_101b0(out: u64, addr: u64, flags: u64) -> u64;
    fn fn_3ab28(out: u64, addr: u64, n: u64) -> u64;
    fn fn_038d8(v: u64) -> u64;
    fn fn_038fc(v: u64, unused: u64) -> u64;
    fn fn_03c40(n: u64) -> u64;
    fn fn_31264(cause: u64, out: u64);
    fn fn_313dc(node: u64, rec: u64);
    fn fn_439b8(node: u64, rec: u64) -> u64;
    fn fn_3d28c(args: u64) -> u64;
    fn fn_57264(s: u64, c: u64) -> u64;
    fn fn_69728(c: u64) -> u64;
    fn fn_697ec(node: u64, name: u64, out: u64, default: u64, flags: u64) -> u64;
}

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// The catcher's context: 13 register words, the previous catcher and the address of the access in flight.
type Catch = [u64; 15];
const SAVED: usize = 13;
const FAULT: usize = 14;

#[inline(always)]
fn node_of(addr: u64) -> u64 {
    (addr >> 33) & 0x7F
}

/// The error record of a failed word: actual, the word read again, expected, mask and address, then the node's words at +40.
#[inline(always)]
unsafe fn report_word(rec: u64, addr: u64, mask: u64, expected: u64, actual: u64) {
    unsafe {
        wr64(rec + 24, actual);
        let again = rd64(addr);
        wr64(MARK_REG, MARK);
        wr64(rec + 16, expected);
        wr64(rec + 8, mask);
        wr64(rec, addr);
        wr64(rec + 32, again);
        fn_55b34(node_of(addr), rec + 40);
        fn_30f0c(rec, 1, 0);
    }
}

/// What the bus-error catcher reports for the address the test was touching.
#[inline(always)]
unsafe fn report_fault(rec: u64, addr: u64) {
    unsafe {
        wr64(MARK_REG, MARK);
        wr64(rec + 8, 0);
        wr64(rec, addr);
        fn_55b34(node_of(addr), rec + 40);
        fn_30f0c(rec, 1, 1);
    }
}

/// The end of the block that starts at `cur`.
#[inline(always)]
fn block_end(cur: u64, end: u64) -> u64 {
    let b = cur.wrapping_add(BLOCK);
    if b < end { b } else { end }
}

/// 0x58dc: Stores the low 16 bits of `value` in each halfword of every group of four from `start`, while the group starts below `end`.
#[unsafe(export_name = "rb_fn_058dc")]
#[unsafe(link_section = ".text.fn_058dc")]
#[inline(never)]
pub unsafe extern "C" fn fill_halfwords(mut start: u64, end: u64, value: u64) {
    unsafe {
        while start < end {
            // One asm block: four volatile stores make the compiler copy `value` first, a word over SGI's 52 bytes.
            asm!("sh {v}, 0({p})", "sh {v}, 2({p})", "sh {v}, 4({p})", "sh {v}, 6({p})", p = in(reg) start, v = in(reg) value, options(nostack));
            start += 8;
        }
    }
}

/// 0xfe70: Writes `0x%02llx (`, the reading of syndrome `code` (`good`, `forced_multi`, `multi`, `check_N`, `data_NN` or
/// `dir_NN`) and `)` at `out`; `kind` 0 gives `forced_multi` for any code but 0 and 127. Kinds above 2 read stack junk in SGI's code.
#[unsafe(export_name = "rb_fn_0fe70")]
#[unsafe(link_section = ".text.fn_0fe70")]
#[inline(never)]
pub unsafe extern "C" fn format_syndrome_text(out: u64, kind: u64, code: u64) -> i64 {
    unsafe {
        let (table, name, base) = match kind {
            0 => (SYNDROME_TABLES + 23112, POOL + 14280, 8u32),
            2 => (SYNDROME_TABLES + 23264, POOL + 14288, 0),
            1 => (SYNDROME_TABLES + 23400, POOL + 14288, 0),
            _ => (0, POOL + 14288, 0),
        };
        fn_675f4(out, POOL + 14296, code);
        let mut end = out;
        while rd8(end) != 0 {
            end += 1;
        }
        let ret: i64;
        if code == 0 {
            fn_675c8(end, POOL + 14312);
            ret = -1;
        } else if code == 127 || kind == 0 {
            fn_675c8(end, POOL + 14320);
            ret = -1;
        } else {
            let mut entry = table;
            let mut found = false;
            if entry != 0 {
                loop {
                    let c = rd8(entry) as u64;
                    if c == 0 {
                        break;
                    }
                    if c == code {
                        found = true;
                        break;
                    }
                    entry += 2;
                }
            }
            if !found {
                fn_675c8(end, POOL + 14336);
                ret = -1;
            } else {
                let v = rd8(entry + 1) as u32;
                if v & 0x80 != 0 {
                    fn_675f4(end, POOL + 14344, (v & 0x7F) as u64);
                    ret = (v & 0x7F) as i64;
                } else {
                    fn_675f4(end, POOL + 14360, name, v.wrapping_sub(base) as i32 as i64 as u64);
                    ret = v as i64;
                }
            }
        }
        fn_674d8(end, POOL + 14368);
        ret
    }
}

/// The slot number in bits 32:30 of `addr` after the swap bits of the register are folded in.
#[inline(always)]
unsafe fn dimm_slot(addr: u64) -> u64 {
    unsafe {
        let swap = (rd64(DIMM_SWAP_REG) >> 32) & 3;
        (((addr & 0x1_FFFF_FFFF) ^ (swap << 30)) >> 30) & 7
    }
}

/// 0x1013c: Writes `DIMM%lld` at `out` for the slot `addr` selects.
#[unsafe(export_name = "rb_fn_1013c")]
#[unsafe(link_section = ".text.fn_1013c")]
#[inline(never)]
pub unsafe extern "C" fn format_dimm_name(out: u64, addr: u64) -> u64 {
    unsafe { fn_675f4(out, POOL + 14408, dimm_slot(addr)) }
}

/// 0x101b0: Writes at `out` the DIMM name for `addr`: when bit 63 of `flags` is set `DIMM%lld and/or DIMM%lld` for the two
/// slots of the pair, else `DIMM%lld` with the low slot number raised by one when bit 4 of `flags` is set.
#[unsafe(export_name = "rb_fn_101b0")]
#[unsafe(link_section = ".text.fn_101b0")]
#[inline(never)]
pub unsafe extern "C" fn format_dimm_pair_name(out: u64, addr: u64, flags: u64) -> u64 {
    unsafe {
        let swap = (rd64(DIMM_SWAP_REG) >> 32) & 3;
        let pair = ((((addr & 0x1_FFFF_FFFF) ^ (swap << 30)) >> 31) & 3) << 1;
        if (flags as i64) < 0 {
            fn_675f4(out, POOL + 14376, pair, pair + 1)
        } else {
            fn_675f4(out, POOL + 14408, (((flags & 0x10) != 0) as u64) | pair)
        }
    }
}

/// 0x1029c: Checks that each doubleword of `[start, end)` equals the series that starts at `pat` and steps by `step`, under
/// `mask`, reporting each bad one through `rec`. Returns 0, or -1 after `max` errors, a late deadline or a bus error.
#[unsafe(export_name = "rb_fn_1029c")]
#[unsafe(link_section = ".text.fn_1029c")]
#[inline(never)]
pub unsafe extern "C" fn verify_series(start: u64, end: u64, pat: u64, step: u64, mask: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let mut c = MaybeUninit::<Catch>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let result = if fn_6b934(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            verify_series_body(cp.add(FAULT), start, end, pat, step, mask, rec, max)
        };
        fn_6b99c(core::ptr::read_volatile(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn verify_series_body(fault: *mut u64, start: u64, end: u64, mut pat: u64, step: u64, mask: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let mut count = 0i32;
        let mut deadline = 0u64;
        let mut failed = false;
        let mut cur = start;
        while cur < end {
            let limit = block_end(cur, end);
            let len = limit - cur;
            let mut p = cur;
            loop {
                for _ in 0..2 {
                    core::ptr::write_volatile(fault, p);
                    let w = rd64(p);
                    if (pat ^ w) & mask != 0 {
                        report_word(rec, p, mask, pat, w);
                        failed = true;
                        count += 1;
                        if count as i64 >= max {
                            fn_10268();
                            return -1;
                        }
                        if fn_5c3c4(&mut deadline) != 0 {
                            return -1;
                        }
                    }
                    pat = pat.wrapping_add(step);
                    p += 8;
                }
                if p >= limit {
                    break;
                }
            }
            cur += ((len + 15) >> 4) << 4;
            if fn_5c3c4(&mut deadline) != 0 {
                return -1;
            }
        }
        if failed { -1 } else { 0 }
    }
}

/// 0x105f8: Stores the series that starts at `pat` and steps by `step`, each value OR `bits`, over `[start, end)`. Returns
/// 0, or -1 after a late deadline or a bus error.
#[unsafe(export_name = "rb_fn_105f8")]
#[unsafe(link_section = ".text.fn_105f8")]
#[inline(never)]
pub unsafe extern "C" fn fill_series(start: u64, end: u64, pat: u64, step: u64, bits: u64, rec: u64) -> i64 {
    unsafe {
        let mut c = MaybeUninit::<Catch>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let result = if fn_6b934(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            fill_series_body(cp.add(FAULT), start, end, pat, step, bits)
        };
        fn_6b99c(core::ptr::read_volatile(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn fill_series_body(fault: *mut u64, start: u64, end: u64, mut pat: u64, step: u64, bits: u64) -> i64 {
    unsafe {
        let mut deadline = 0u64;
        let mut cur = start;
        while cur < end {
            let limit = block_end(cur, end);
            let len = limit - cur;
            let mut p = cur;
            loop {
                core::ptr::write_volatile(fault, p);
                wr64(p, pat | bits);
                pat = pat.wrapping_add(step);
                core::ptr::write_volatile(fault, p + 8);
                wr64(p + 8, pat | bits);
                pat = pat.wrapping_add(step);
                p += 16;
                if p >= limit {
                    break;
                }
            }
            cur += ((len + 15) >> 4) << 4;
            if fn_5c3c4(&mut deadline) != 0 {
                return -1;
            }
        }
        0
    }
}

/// 0x10784: Checks that doublewords 0 and 2 of every 32 bytes of `[start, end)` equal `even` and 1 and 3 equal `odd`, under
/// `mask`, reporting each bad one through `rec`. Returns 0, or -1 after `max` errors, a late deadline or a bus error.
#[unsafe(export_name = "rb_fn_10784")]
#[unsafe(link_section = ".text.fn_10784")]
#[inline(never)]
pub unsafe extern "C" fn verify_alternating(start: u64, end: u64, even: u64, odd: u64, mask: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let mut c = MaybeUninit::<Catch>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let result = if fn_6b934(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            verify_alternating_body(cp.add(FAULT), start, end, even, odd, mask, rec, max)
        };
        fn_6b99c(core::ptr::read_volatile(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn verify_alternating_body(fault: *mut u64, start: u64, end: u64, even: u64, odd: u64, mask: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let mut count = 0i32;
        let mut deadline = 0u64;
        let mut failed = false;
        let mut cur = start;
        while cur < end {
            let limit = block_end(cur, end);
            let len = limit - cur;
            let mut p = cur;
            if p < limit {
                loop {
                    for k in 0..4u64 {
                        let want = if k & 1 == 0 { even } else { odd };
                        core::ptr::write_volatile(fault, p + 8 * k);
                        let w = rd64(p + 8 * k);
                        if (want ^ w) & mask != 0 {
                            report_word(rec, p + 8 * k, mask, want, w);
                            failed = true;
                            count += 1;
                            if count as i64 >= max {
                                fn_10268();
                                return -1;
                            }
                            if fn_5c3c4(&mut deadline) != 0 {
                                return -1;
                            }
                        }
                    }
                    p += 32;
                    if p >= limit {
                        break;
                    }
                }
                cur += ((len + 31) >> 5) << 5;
            }
            if fn_5c3c4(&mut deadline) != 0 {
                return -1;
            }
        }
        if failed { -1 } else { 0 }
    }
}

/// 0x10c50: Stores `even | bits` in doublewords 0 and 2 and `odd | bits` in 1 and 3 of every 32 bytes of `[start, end)`.
/// Returns 0, or -1 after a late deadline or a bus error.
#[unsafe(export_name = "rb_fn_10c50")]
#[unsafe(link_section = ".text.fn_10c50")]
#[inline(never)]
pub unsafe extern "C" fn fill_alternating(start: u64, end: u64, even: u64, odd: u64, bits: u64, rec: u64) -> i64 {
    unsafe {
        let mut c = MaybeUninit::<Catch>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let result = if fn_6b934(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            fill_alternating_body(cp.add(FAULT), start, end, even | bits, odd | bits)
        };
        fn_6b99c(core::ptr::read_volatile(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn fill_alternating_body(fault: *mut u64, start: u64, end: u64, even: u64, odd: u64) -> i64 {
    unsafe {
        let mut deadline = 0u64;
        let mut cur = start;
        while cur < end {
            let limit = block_end(cur, end);
            let len = limit - cur;
            let mut p = cur;
            loop {
                core::ptr::write_volatile(fault, p);
                wr64(p, even);
                core::ptr::write_volatile(fault, p + 8);
                wr64(p + 8, odd);
                core::ptr::write_volatile(fault, p + 16);
                wr64(p + 16, even);
                core::ptr::write_volatile(fault, p + 24);
                wr64(p + 24, odd);
                p += 32;
                if p >= limit {
                    break;
                }
            }
            cur += ((len + 31) >> 5) << 5;
            if fn_5c3c4(&mut deadline) != 0 {
                return -1;
            }
        }
        0
    }
}

/// 0x10df8: Writes `p1` and then `p2` to each doubleword of `[start, end)`, in 64 KiB blocks, reading each back at once and
/// checking it under `mask`; each bad one is reported through `rec`. Returns 0, or -1 after `max` errors, a late deadline or a bus error.
#[unsafe(export_name = "rb_fn_10df8")]
#[unsafe(link_section = ".text.fn_10df8")]
#[inline(never)]
pub unsafe extern "C" fn ram_pattern_test(start: u64, end: u64, p1: u64, p2: u64, mask: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let mut c = MaybeUninit::<Catch>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let result = if fn_6b934(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            ram_pattern_test_body(cp.add(FAULT), start, end, p1, p2, mask, rec, max)
        };
        fn_6b99c(core::ptr::read_volatile(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn ram_pattern_test_body(fault: *mut u64, start: u64, end: u64, p1: u64, p2: u64, mask: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let mut count = 0i32;
        let mut deadline = 0u64;
        let mut failed = false;
        let mut cur = start;
        while cur < end {
            let limit = block_end(cur, end);
            let len = limit - cur;
            let mut p = cur;
            if p < limit {
                loop {
                    for pat in [p1, p2] {
                        core::ptr::write_volatile(fault, p);
                        wr64(p, pat);
                        let w = rd64(p);
                        if (pat ^ w) & mask != 0 {
                            report_word(rec, p, mask, pat, w);
                            failed = true;
                            count += 1;
                            if count as i64 >= max {
                                fn_10268();
                                return -1;
                            }
                            if fn_5c3c4(&mut deadline) != 0 {
                                return -1;
                            }
                        }
                    }
                    p += 8;
                    if p >= limit {
                        break;
                    }
                }
                cur += ((len + 7) >> 3) << 3;
            }
            if fn_5c3c4(&mut deadline) != 0 {
                return -1;
            }
        }
        if failed { -1 } else { 0 }
    }
}

/// 0x1113c: Runs the memory test's fills and checks over `[start, end)` in turn, logging each: store and load, A5 and 5A
/// (and, when `verbose` is set, C3 and 3C), a pseudo-random series, and with `verbose` the address series. `wide` makes
/// the check mask 64 bits, else 32. 0 when all pass, -1 at the first failure; `verbose` 2 only clears the node's records.
#[unsafe(export_name = "rb_fn_1113c")]
#[unsafe(link_section = ".text.fn_1113c")]
#[inline(never)]
pub unsafe extern "C" fn run_memory_patterns(wide: u64, start: u64, end: u64, verbose: u64, rec: u64, max: u64) -> i64 {
    unsafe {
        let node = node_of(start);
        if verbose == 2 {
            fn_55b34(node, 0);
            return 0;
        }
        fn_55b34(node, 0);
        let reg = NODE_MODE_REG + (node << 33);
        wr64(reg, rd64(reg) | 2);
        let mask = if wide != 0 { !0 } else { 0xFFFF_FFFF };
        let (a5, c3, series, step) = (0x5555_5555_5555_5555u64, 0xC3C3_C3C3_C3C3_C3C3u64, 0x9E0D_E51C_090D_DE55u64, 0xC0FF_EE0C_0C0A_0B19u64);
        let (p5, c3n) = (!a5, !c3);
        macro_rules! run {
            ($msg:expr, $f:ident, $x:expr, $y:expr, $z:expr) => {
                fn_67d4c(POOL + $msg);
                if $f(start, end, $x, $y, $z, rec, max) < 0 {
                    fn_55b34(node, 0);
                    return -1;
                }
            };
        }
        if verbose != 0 {
            run!(20296, fn_10df8, a5, p5, mask);
        }
        run!(20312, fn_10c50, a5, p5, 0);
        run!(20328, fn_10784, a5, p5, mask);
        run!(20344, fn_10c50, p5, a5, 0);
        run!(20360, fn_10784, p5, a5, mask);
        if verbose != 0 {
            run!(20376, fn_10c50, c3, c3n, 0);
            run!(20392, fn_10784, c3, c3n, mask);
            run!(20408, fn_10c50, c3n, c3, 0);
            run!(20424, fn_10784, c3n, c3, mask);
        }
        run!(20440, fn_105f8, series, step, 0);
        run!(20456, fn_1029c, series, step, mask);
        if verbose != 0 {
            run!(20480, fn_105f8, start, 8, 0);
            run!(20496, fn_1029c, start, 8, mask);
        }
        fn_55b34(node, 0);
        0
    }
}

/// 0x11740: Tests and initializes the directory of `[addr, addr + len)`, then tests and zeroes the memory, logging each step
/// (mode 2 skips both tests). Holds bit 0 of the node's register at +0x1fe0000 set meanwhile. 0, or -1 when a test fails.
#[unsafe(export_name = "rb_fn_11740")]
#[unsafe(link_section = ".text.fn_11740")]
#[inline(never)]
pub unsafe extern "C" fn initialize_memory_range(name: u64, addr: u64, len: u64, ctx: u64, mode: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 16]>::uninit();
        let bp = buf.as_mut_ptr() as u64;
        let node = node_of(addr);
        let reg = NODE_ENABLE_REG + (node << 33);
        let saved = rd64(reg);
        let was_set = saved & 1;
        if was_set == 0 {
            wr64(reg, saved | 1);
        }
        let mut addr = addr;
        let mut len = len.wrapping_add(4095) & !4095;
        if fn_6b5d0() != node && addr & 0x1_FFFF_FFFF == 0 {
            len = len.wrapping_sub(4096);
            addr = addr.wrapping_add(4096);
        }
        fn_67d4c(POOL + 17608, name, addr, len);
        let end = addr.wrapping_add(len);
        if mode != 2 {
            fn_67d4c(POOL + 17640);
            if fn_32e38(ctx, addr, end, mode, bp, 4) < 0 {
                return -1;
            }
        }
        fn_67d4c(POOL + 17664);
        fn_5c2c0(ctx, addr, end);
        fn_67d4c(POOL + 17688);
        fn_116c0(ctx, addr, end);
        if mode != 2 {
            fn_67d4c(POOL + 17712);
            if fn_3288c(addr, end, mode, bp, 4) < 0 {
                return -1;
            }
        }
        fn_67d4c(POOL + 17736);
        fn_58948(addr, 0, len);
        if addr >> 56 == 0xA8 {
            fn_03084();
        }
        if was_set == 0 {
            wr64(reg, saved);
        }
        fn_55b34(node, 0);
        0
    }
}

/// 0x116c0: Zeroes the directory-space halfwords for the memory range `first` to `last`; the addresses are formed by
/// XORing with 0x38, keeping bits 39:33 and XORing the word number with 7.
#[unsafe(export_name = "rb_fn_116c0")]
#[unsafe(link_section = ".text.fn_116c0")]
#[inline(never)]
pub unsafe extern "C" fn clear_directory_range(_unused: u64, first: u64, last: u64) {
    unsafe {
        let x = first ^ 0x38;
        let y = (last ^ 0x38).wrapping_sub(64);
        let at = |v: u64| DIRECTORY_BASE | (v & (0x7F << 33)) | (((v >> 3) & 0x3FFF_FFFF) ^ 7);
        fn_058dc(at(x), at(y) + 8, 0);
    }
}

/// 0x2d13c: Decodes the one-hot byte at +31 of the record: 0x80 gives 4, 0x40 gives 3, 0x20 gives 2, 0x10 gives 1, 0x01
/// gives 5 and anything else 0.
#[unsafe(export_name = "rb_fn_2d13c")]
#[unsafe(link_section = ".text.fn_2d13c")]
#[inline(never)]
pub unsafe extern "C" fn decode_record_flag_byte(rec: u64) -> i32 {
    unsafe {
        // Selects: branches leave their delay slots empty and outgrow SGI's 80 bytes.
        let b = rd8(rec + 31);
        let mut r = 0;
        r = core::hint::select_unpredictable(b == 0x01, 5, r);
        r = core::hint::select_unpredictable(b == 0x10, 1, r);
        r = core::hint::select_unpredictable(b == 0x20, 2, r);
        r = core::hint::select_unpredictable(b == 0x40, 3, r);
        core::hint::select_unpredictable(b == 0x80, 4, r)
    }
}

/// 0x3abd4: Prints the fixed text that says an address is in MSPEC space through the printf routine in the pointer table.
#[unsafe(export_name = "rb_fn_3abd4")]
#[unsafe(link_section = ".text.fn_3abd4")]
#[inline(never)]
pub unsafe extern "C" fn describe_mspec_address() -> u64 {
    unsafe {
        let print: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(g!(-31392));
        print(g!(-31400) + 3736)
    }
}

/// 0x2d89c: 1 when the low byte of the sum of the first 63 bytes of the record equals the byte at +63, else 0.
#[unsafe(export_name = "rb_fn_2d89c")]
#[unsafe(link_section = ".text.fn_2d89c")]
#[inline(never)]
pub unsafe extern "C" fn check_record_sum(rec: u64) -> i32 {
    unsafe {
        let want = rd8(rec + 63) as u32;
        let mut sum = 0u32;
        let mut p = rec;
        while p != rec + 63 {
            sum = sum.wrapping_add(rd8(p) as u32);
            p += 1;
        }
        // One sltiu: the compiler widens a bool result with two shifts, over SGI's 48 bytes.
        let r: i32;
        asm!("sltiu {r}, {x}, 1", r = out(reg) r, x = in(reg) (sum ^ want) & 0xFF, options(pure, nomem, nostack));
        r
    }
}

/// 0x30cd4: Runs the memory and directory self-test (0x568f4) for the node, bits 32:31 and bit 30 of `addr`, printing
/// its banner first when `verbose` is set. Returns 0 when its result is neither negative nor above `limit`, else -1.
#[unsafe(export_name = "rb_fn_30cd4")]
#[unsafe(link_section = ".text.fn_30cd4")]
#[inline(never)]
pub unsafe extern "C" fn run_memory_self_test(addr: u64, verbose: u64, limit: i64) -> i64 {
    unsafe {
        if verbose != 0 {
            fn_680cc(POOL + 19328);
        }
        let r = fn_568f4(node_of(addr), (addr >> 31) & 3, (addr >> 30) & 1, limit as u64, 3);
        if r >= 0 && limit >= r { 0 } else { -1 }
    }
}

/// 0x18830: Prints the memory configuration of the node (`which` nonzero: the one `args` names, else this one): for each of
/// the eight banks its size and whether it is enabled, or disabled and why, from the node register, the `DisableMemSz`,
/// `MemDisReason` and `DisableMemMask` variables.
#[unsafe(export_name = "rb_fn_18830")]
#[unsafe(link_section = ".text.fn_18830")]
#[inline(never)]
pub unsafe extern "C" fn print_memory_config(args: u64, which: u64) {
    unsafe {
        let node = (if which != 0 { fn_3d28c(args) } else { fn_6b5d0() }) as i16 as i64 as u64;
        let mut sizes = MaybeUninit::<[u8; 32]>::uninit();
        let mut reasons = MaybeUninit::<[u8; 32]>::uninit();
        let mut mask = MaybeUninit::<[u8; 32]>::uninit();
        let (sz, rs, mk) = (sizes.as_mut_ptr() as u64, reasons.as_mut_ptr() as u64, mask.as_mut_ptr() as u64);
        let reg = NODE_BANK_REG + (node << 33) + 8;
        let word = rd64(reg);
        wr8(mk, 0);
        fn_697ec(node, ENV_POOL + 11384, sz, ENV_POOL + 11400, 0);
        fn_697ec(node, ENV_POOL + 11416, rs, ENV_POOL + 11400, 0);
        fn_697ec(node, ENV_POOL + 1704, mk, 0, 0);
        fn_680cc(POOL + 11720, node);
        for bank in 0..8u64 {
            let shift = ((bank >> 1) & 3) * 8;
            let swap = (rd64(reg) >> 32) & 3;
            let mut code = (word >> (shift + 4)) & 0xF;
            let masked = fn_57264(mk, 48 + bank) != 0;
            let present = (word >> (shift + (bank & 1))) & 1 != 0;
            let mut reason = 0u64;
            if masked || !present {
                if code == 0 {
                    code = (rd8(sz + bank) as u64).wrapping_sub(48);
                }
                reason = (rd8(rs + bank) as u64).wrapping_sub(48);
            }
            let size = if code == 0 { 0 } else { (32u32 << (code & 31)) as i32 as i64 as u64 };
            fn_680cc(POOL + 11752, bank, bank ^ swap, size);
            if masked || !present {
                let c = if reason as u32 == 2 { 45 } else { 43 };
                fn_680cc(POOL + 11800, fn_69728(c));
            } else {
                fn_680cc(POOL + 11832);
            }
        }
    }
}

/// 0x30f0c: Prints a memory failure report from the record `rec` (address, mask, actual, expected and reread words): the
/// node, the hub's memory errors when `show_hub` is set, the Cause register when `caught` says a bus error, the words
/// that differ under the mask and, for a single wrong bit, the module it belongs to.
#[unsafe(export_name = "rb_fn_30f0c")]
#[unsafe(link_section = ".text.fn_30f0c")]
#[inline(never)]
pub unsafe extern "C" fn report_memory_failure(rec: u64, show_hub: u64, caught: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 14]>::uninit();
        let bp = buf.as_mut_ptr() as u64;
        let why = if caught != 0 { POOL + 19984 } else { POOL + 20008 };
        fn_680cc(POOL + 19936, why, fn_6b5d0());
        if show_hub != 0 {
            let node = node_of(rd64(rec));
            if fn_439b8(node, rec + 40) != 0 {
                fn_313dc(node, rec + 40);
            } else {
                fn_680cc(POOL + 20024);
            }
        }
        if caught != 0 {
            let cause = fn_03c40(13);
            fn_31264(cause, bp);
            fn_680cc(POOL + 20056, cause, bp);
        }
        fn_680cc(POOL + 20080, rd64(rec));
        let mask = rd64(rec + 8);
        if mask == 0 {
            return;
        }
        if mask != !0 {
            fn_680cc(POOL + 20104, mask);
        }
        fn_680cc(POOL + 20128, rd64(rec + 24) & rd64(rec + 8));
        let (mask, actual, expected) = (rd64(rec + 8), rd64(rec + 24), rd64(rec + 16));
        let diff = (actual ^ expected) & mask;
        if diff != 0 {
            fn_680cc(POOL + 20152, mask & expected);
            fn_680cc(POOL + 20176, diff);
            if fn_038d8(diff) == 1 {
                let off = (rd64(rec) >> 33 & 0x7F) << 33;
                let swap = rd64(NODE_MODE_REG + off);
                let bit = fn_038fc(diff, rd64(NODE_BANK_REG + off + 8)) as i32 as i64 as u64;
                let addr = rd64(rec);
                if addr >> 56 == 0x90 {
                    if swap & 1 == 0 {
                        fn_1013c(bp + 80, addr);
                    } else {
                        fn_101b0(bp + 80, addr, bit + 7);
                    }
                } else {
                    fn_3ab28(bp + 80, addr, bit + 8);
                }
                fn_680cc(POOL + 20200, bp + 80);
            }
        }
        let (mask, actual, again) = (rd64(rec + 8), rd64(rec + 24), rd64(rec + 32));
        if (actual ^ again) & mask != 0 {
            fn_680cc(POOL + 20224, mask & again);
        }
    }
}

/// 0x5850: Fills `[start, end)` in 2048-byte blocks while a block starts below `end`. Per block: four doublewords of
/// `a, b, a, b` twice over 64 bytes, then fifteen runs of `a` at offsets 0, 16, 32 and 48 of 64 bytes (the doublewords
/// between are left alone), then thirty-two runs of `a, c, a, c` over 32 bytes.
#[unsafe(export_name = "rb_fn_05850")]
#[unsafe(link_section = ".text.fn_05850")]
#[inline(never)]
pub unsafe extern "C" fn fill_pattern_blocks(mut start: u64, end: u64, a: u64, b: u64, c: u64) {
    unsafe {
        while start < end {
            for _ in 0..2 {
                wr64(start, a);
                wr64(start + 8, b);
                wr64(start + 16, a);
                wr64(start + 24, b);
                start += 32;
            }
            for _ in 0..15 {
                wr64(start, a);
                wr64(start + 16, a);
                wr64(start + 32, a);
                wr64(start + 48, a);
                start += 64;
            }
            for _ in 0..32 {
                wr64(start, a);
                wr64(start + 8, c);
                wr64(start + 16, a);
                wr64(start + 24, c);
                start += 32;
            }
        }
    }
}

/// 0x76c4: For bank `bank` (0 to 7) of node `nasid`, reads the node's memory configuration doubleword (at +8 of the
/// register block at 0x1f80000) and stores the bank's base address in `*base` and its size in `*size`, each when its
/// pointer is not null. The base is the node's window plus the bank number xor bits 33:32 of the configuration, in
/// gigabytes. Banks pair up (`bank >> 1`, a byte of the word each): bit `bank & 1` of the byte says the bank is present,
/// and the nibble at bit 4 of the byte is its size, 32 MiB shifted left by it (0 for 0).
#[unsafe(export_name = "rb_fn_076c4")]
#[unsafe(link_section = ".text.fn_076c4")]
#[inline(never)]
pub unsafe extern "C" fn bank_base_and_size(nasid: u64, bank: i32, base: *mut u64, size: *mut u64) {
    unsafe {
        let node = nasid << 33;
        let config = rd64(0x9200_0000_01F8_0008u64.wrapping_add(node));
        if !base.is_null() {
            *base = node | ((bank as i64 as u64 ^ ((config >> 32) & 3)) << 30);
        }
        if !size.is_null() {
            let byte = (((bank >> 1) & 3) << 3) as u32;
            let present = (config >> ((byte + (bank as u32 & 1)) & 63)) & 1;
            let code = (config >> ((byte + 4) & 63)) & 0xF;
            *size = if present == 0 || code == 0 { 0 } else { 0x200_0000u64 << code };
        }
    }
}

/// 0x7968: 1 when `addr` lies strictly inside the bank (0x76c4) its node bits (40:33) and bank bits (32:30) name: above
/// the bank's base and below base plus size. Else 0.
#[unsafe(export_name = "rb_fn_07968")]
#[unsafe(link_section = ".text.fn_07968")]
#[inline(never)]
pub unsafe extern "C" fn address_in_bank(addr: u64) -> u64 {
    unsafe {
        let mut range = MaybeUninit::<[u64; 2]>::uninit();
        let r = range.as_mut_ptr() as *mut u64;
        fn_076c4((addr >> 33) & 0x7F, ((addr >> 30) & 7) as i32, r, r.add(1));
        let base = *r;
        (base < addr && addr < base.wrapping_add(*r.add(1))) as u64
    }
}
