//! The memory subsystem (see subsystems.tsv): the pattern fills and checks of the memory test, the DIMM and syndrome
//! text of its reports and two small helpers. Scenarios are in tools/promdiff/scenarios_ip35_memory1.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr64, wr8, SgiPtr as _, SgiPtrMut as _};
use crate::c64;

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
/// The base the pattern test's directory-space addresses are formed on.
const DIRECTORY_PATTERN_BASE: u64 = 0x9000_0001_C000_0000;
/// The size of the PROM image the flash copy puts in RAM.
const PAYLOAD_SIZE: u64 = 0x16_86A8;
/// The base of the directory space the range clear works in.
const DIRECTORY_BASE: u64 = 0x9000_0001_4000_0000;

unsafe extern "C" {
    fn fn_10268();
    fn fn_03084();
    fn fn_30f0c(rec: u64, a1: u64, a2: u64) -> u64;
    fn fn_3288c(start: u64, end: u64, mode: u64, buf: u64, n: i32) -> i64;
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
    fn fn_1113c(wide: u64, start: u64, end: u64, verbose: u64, rec: u64, max: u64) -> i64;
    fn fn_11740(name: u64, addr: u64, len: u64, ctx: u64, mode: u64) -> i64;
    fn fn_03a14(v: u64) -> i64;
    fn fn_03a20() -> u64;
    fn fn_3a4c0(dev: u64, addr: u64);
    fn fn_2338c(size: u64, cursor: *mut u64) -> u64;
    fn fn_21914(p: *mut i32);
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
    fn fn_3a71c(addr: u64);
    fn fn_675a0(s: u64) -> u64;
    fn fn_3abd4(addr: u64);
    fn fn_3abf8(addr: u64);
    fn fn_3af1c(addr: u64, arg: u64);
    fn fn_3b130(addr: u64, cached: u64, bit: u64);
    fn fn_3b1e8(addr: u64, bit: u64);
    fn fn_55940(out: u64, fmt: u64, ...) -> i64;
    fn fn_5573c(node: u64, a1: u64, a2: u64, a3: u64, a4: u64);
    fn fn_4f89c(node: u64, first: u64, second: u64) -> i64;
    fn fn_67518(s: u64) -> u64;
    fn fn_3c7a4(args: u64, buf: u64);
    fn fn_667f0(a: u64, b: u64) -> i64;
    fn fn_05608(a0: u64, a1: u64, a2: u64);
    fn fn_68964();
    fn fn_642b8();
    fn fn_35240(mode: u64) -> i64;
    fn fn_353e8(mode: u64) -> i64;
    fn fn_65204(mode: u64);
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
            #[cfg(target_endian = "big")]
            asm!("sh {v}, 0({p})", "sh {v}, 2({p})", "sh {v}, 4({p})", "sh {v}, 6({p})", p = in(reg) start, v = in(reg) value, options(nostack));
            #[cfg(target_endian = "little")]
            for k in 0..4 {
                crate::hw::wr16(start + 2 * k, value as u16);
            }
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
            report_fault(rec, crate::hw::sgi_read(cp.add(FAULT)));
            -1
        } else {
            verify_series_body(cp.add(FAULT), start, end, pat, step, mask, rec, max)
        };
        fn_6b99c(crate::hw::sgi_read(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn verify_series_body(fault: *mut u64, start: u64, end: u64, mut pat: u64, step: u64, mask: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let mut count = 0i32;
        let mut deadline = c64!(0u64);
        let mut failed = false;
        let mut cur = start;
        while cur < end {
            let limit = block_end(cur, end);
            let len = limit - cur;
            let mut p = cur;
            loop {
                for _ in 0..2 {
                    crate::hw::sgi_write(fault, p);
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
            report_fault(rec, crate::hw::sgi_read(cp.add(FAULT)));
            -1
        } else {
            fill_series_body(cp.add(FAULT), start, end, pat, step, bits)
        };
        fn_6b99c(crate::hw::sgi_read(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn fill_series_body(fault: *mut u64, start: u64, end: u64, mut pat: u64, step: u64, bits: u64) -> i64 {
    unsafe {
        let mut deadline = c64!(0u64);
        let mut cur = start;
        while cur < end {
            let limit = block_end(cur, end);
            let len = limit - cur;
            let mut p = cur;
            loop {
                crate::hw::sgi_write(fault, p);
                wr64(p, pat | bits);
                pat = pat.wrapping_add(step);
                crate::hw::sgi_write(fault, p + 8);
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
            report_fault(rec, crate::hw::sgi_read(cp.add(FAULT)));
            -1
        } else {
            verify_alternating_body(cp.add(FAULT), start, end, even, odd, mask, rec, max)
        };
        fn_6b99c(crate::hw::sgi_read(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn verify_alternating_body(fault: *mut u64, start: u64, end: u64, even: u64, odd: u64, mask: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let mut count = 0i32;
        let mut deadline = c64!(0u64);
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
                        crate::hw::sgi_write(fault, p + 8 * k);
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
            report_fault(rec, crate::hw::sgi_read(cp.add(FAULT)));
            -1
        } else {
            fill_alternating_body(cp.add(FAULT), start, end, even | bits, odd | bits)
        };
        fn_6b99c(crate::hw::sgi_read(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn fill_alternating_body(fault: *mut u64, start: u64, end: u64, even: u64, odd: u64) -> i64 {
    unsafe {
        let mut deadline = c64!(0u64);
        let mut cur = start;
        while cur < end {
            let limit = block_end(cur, end);
            let len = limit - cur;
            let mut p = cur;
            loop {
                crate::hw::sgi_write(fault, p);
                wr64(p, even);
                crate::hw::sgi_write(fault, p + 8);
                wr64(p + 8, odd);
                crate::hw::sgi_write(fault, p + 16);
                wr64(p + 16, even);
                crate::hw::sgi_write(fault, p + 24);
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
            report_fault(rec, crate::hw::sgi_read(cp.add(FAULT)));
            -1
        } else {
            ram_pattern_test_body(cp.add(FAULT), start, end, p1, p2, mask, rec, max)
        };
        fn_6b99c(crate::hw::sgi_read(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn ram_pattern_test_body(fault: *mut u64, start: u64, end: u64, p1: u64, p2: u64, mask: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let mut count = 0i32;
        let mut deadline = c64!(0u64);
        let mut failed = false;
        let mut cur = start;
        while cur < end {
            let limit = block_end(cur, end);
            let len = limit - cur;
            let mut p = cur;
            if p < limit {
                loop {
                    for pat in [p1, p2] {
                        crate::hw::sgi_write(fault, p);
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
            crate::hw::sgi_put(base, node | ((bank as i64 as u64 ^ ((config >> 32) & 3)) << 30));
        }
        if !size.is_null() {
            let byte = (((bank >> 1) & 3) << 3) as u32;
            let present = (config >> ((byte + (bank as u32 & 1)) & 63)) & 1;
            let code = (config >> ((byte + 4) & 63)) & 0xF;
            crate::hw::sgi_put(size, if present == 0 || code == 0 { 0 } else { 0x200_0000u64 << code });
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
        let base = crate::hw::sgi_get(r);
        (base < addr && addr < base.wrapping_add(crate::hw::sgi_get(r.add(1)))) as u64
    }
}

/// 0x32e38: Runs the memory test's patterns (0x1113c) over the directory-space image of `[start, end)`. 0, or -1 when a pattern fails.
/// The mode, buffer and count are passed on untouched.
#[unsafe(export_name = "rb_fn_32e38")]
#[unsafe(link_section = ".text.fn_32e38")]
#[inline(never)]
pub unsafe extern "C" fn run_patterns_on_directory_range(ctx: u64, start: u64, end: u64, mode: u64, buf: u64, n: u64) -> i64 {
    unsafe {
        let last = end.wrapping_sub(0x4000);
        let at = |v: u64| DIRECTORY_PATTERN_BASE | ((v >> 3) & 0x3FFF_FFF0) | (v & (0x7F << 33));
        if fn_1113c(ctx, at(start), at(last) + 2048, mode, buf, n) < 0 { -1 } else { 0 }
    }
}

/// 0x32db0: Pops a length and a start address from the monitor's stack and runs 0x3288c over that range in mode 1 with the verbose
/// bit (16) of `$f0` set, then restores `$f0`. The result of 0x3288c.
#[unsafe(export_name = "rb_fn_32db0")]
#[unsafe(link_section = ".text.fn_32db0")]
#[inline(never)]
pub unsafe extern "C" fn monitor_test_memory_range(dev: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 16]>::uninit();
        // Stack slots, as SGI's: callee-saved registers for these cost two more instructions each.
        let mut keep = [0u64; 2];
        let len = fn_3d28c(dev);
        core::ptr::write_volatile(&mut keep[0], fn_3d28c(dev));
        fn_3a4c0(dev, core::ptr::read_volatile(&keep[0]));
        let saved = fn_03a20();
        core::ptr::write_volatile(&mut keep[1], saved);
        fn_03a14(saved | 0x10000);
        let start = core::ptr::read_volatile(&keep[0]);
        let n = crate::hw::sgi_read((rd64(dev + 8) + 16) as *const i32);
        fn_3288c(start, start + len, 1, buf.as_mut_ptr() as u64, n);
        // 0x3a14 leaves v0 alone, so the result above comes back through it.
        fn_03a14(core::ptr::read_volatile(&keep[1]))
    }
}

/// 0x3ab28: Writes at `out` the name of the DIMM that holds bit `n` of the doubleword at `addr` (`DIMM%lld`), or for a negative `n` the
/// names of both DIMMs of its pair (`DIMM%lld and/or DIMM%lld`). Bit 3 of `addr` picks which of two bit patterns says which DIMM of the pair.
#[unsafe(export_name = "rb_fn_3ab28")]
#[unsafe(link_section = ".text.fn_3ab28")]
#[inline(never)]
pub unsafe extern "C" fn format_dimm_of_bit(out: u64, addr: u64, n: i64) -> u64 {
    unsafe {
        let swap = (rd64(g!(-32288)) >> 32) & 3;
        let pair = ((((addr & 0x1_FFFF_FFFF) ^ (swap << 30)) >> 31) & 3) << 1;
        let print: unsafe extern "C" fn(u64, u64, u64, u64) -> u64 = core::mem::transmute(g!(-30696));
        if n < 0 {
            print(out, g!(-31400) + 14376, pair, pair + 1)
        } else {
            let pattern: u32 = if addr & 8 == 0 { 426 } else { 30 };
            let dimm = (pattern >> ((n as i32 >> 3) & 31)) & 1;
            print(out, g!(-31400) + 14408, pair | dimm as u64, 0)
        }
    }
}

/// 0x353e8: Tests and zeroes the memory that holds the PROM's text and data copy (16 KiB-rounded payload size at `0x1a00000`
/// of the local node) through 0x11740. 0, or -1 on failure.
#[unsafe(export_name = "rb_fn_353e8")]
#[unsafe(link_section = ".text.fn_353e8")]
#[inline(never)]
pub unsafe extern "C" fn initialize_prom_text_data(mode: u64) -> i64 {
    unsafe {
        let node = ((fn_6b5d0() as i16 as i64 as u64) << 33);
        let size = (PAYLOAD_SIZE + 0x3FFF) & !0x3FFF;
        let flag = rd64(NODE_MODE_REG + node) & 1;
        if fn_11740(POOL + 17760, 0x9600_0000_01A0_0000 | node, size, flag, mode) < 0 { -1 } else { 0 }
    }
}

/// 0x35240: Tests and zeroes the local node's memory for the PROM's bss and for its stack and structures through 0x11740, then
/// prints `Done`. 0, or -1 when either fails.
#[unsafe(export_name = "rb_fn_35240")]
#[unsafe(link_section = ".text.fn_35240")]
#[inline(never)]
pub unsafe extern "C" fn initialize_prom_bss_and_stack(mode: u64) -> i64 {
    unsafe {
        let node = (fn_6b5d0() as i16 as i64 as u64) << 33;
        let flag = rd64(NODE_MODE_REG + node) & 1;
        if fn_11740(POOL + 18152, 0x9600_0000_01B6_C000 | node, 0x8000, flag, mode) < 0 {
            return -1;
        }
        if fn_11740(POOL + 18168, 0x9600_0000_020D_0000 | node, 0x12000, flag, mode) < 0 {
            return -1;
        }
        fn_67d4c(POOL + 7560);
        0
    }
}

/// Reads the word at `base + 4 * index` (the index sign-extended, as the PROM's 64-bit address arithmetic does).
#[inline(always)]
unsafe fn word(base: u64, index: i64) -> i32 {
    unsafe { rd32(base.wrapping_add((index << 2) as u64)) as i32 }
}

#[inline(always)]
unsafe fn set_word(base: u64, index: i64, v: i32) {
    unsafe { wr32(base.wrapping_add((index << 2) as u64), v as u32) }
}

/// 0x21970: For each group of nodes in `groups` not yet done: seeds one neighbor per member (chosen by `seed` modulo the count),
/// spreads breadth first through flagged then unflagged neighbors, and fills the `routes` rows (256 words each) and the roots.
/// Scratch comes from `cursor` through the bump allocator (0x2338c).
#[unsafe(export_name = "rb_fn_21970")]
#[unsafe(link_section = ".text.fn_21970")]
#[inline(never)]
pub unsafe extern "C" fn spread_routes_by_group(rec: u64, groups: u64, routes: u64, seed: u64, cursor: u64) {
    unsafe {
        let mut cursor = c64!(cursor);
        let cp = &mut cursor as *mut u64;
        let queue = fn_2338c(1064, cp);
        let claimed = fn_2338c(1024, cp);
        let done = fn_2338c(1024, cp);
        let root = fn_2338c(1024, cp);
        let n = rd32(rec + 8) as i32 as i64;
        let flag = g!(-31576);
        let mut ht = [0i32; 2];
        let head = ht.as_mut_ptr();
        let tail = head.add(1);
        let ent = |k: i64| rec.wrapping_add((k << 10) as u64);
        let row = |k: i64| routes.wrapping_add((k << 10) as u64);
        for k in 0..n {
            set_word(done, k, 0);
        }
        for i in 0..n {
            let g = word(groups, i);
            if g == -1 || word(done, i) != 0 {
                continue;
            }
            for k in 0..n {
                set_word(claimed, k, 0);
                set_word(root, k, -1);
            }
            head.sgi_write(0);
            tail.sgi_write(0);
            for j in 0..n {
                if word(groups, j) != g {
                    continue;
                }
                let f = rd32(flag);
                let mut list = MaybeUninit::<[i32; 8]>::uninit();
                let lp = list.as_mut_ptr() as *mut i32;
                let mut count = 0usize;
                for r in 0..8u64 {
                    let le = ent(j) + 16 * r;
                    let nb = rd16(le + 64) as i16 as i64;
                    if nb == -1 || rd8(le + 66) == 255 {
                        continue;
                    }
                    let ne = ent(nb);
                    if rd8(ne + 32) != 2 || f != 0 || rd16(ne + 38) & 1 == 0 || word(claimed, nb) != 0 {
                        continue;
                    }
                    crate::hw::sgi_put(lp.add(count), nb as i32);
                    count += 1;
                }
                if count != 0 {
                    let c = crate::hw::sgi_get(lp.offset((seed as i32).checked_rem(count as i32).unwrap_unchecked() as isize)) as i64;
                    set_word(queue, tail.sgi_read() as i64, c as i32);
                    set_word(claimed, c, 1);
                    fn_21914(tail);
                    for k in 0..n {
                        if word(groups, k) == g {
                            set_word(row(c), k, j as i32);
                        }
                    }
                    set_word(root, c, c as i32);
                }
                set_word(claimed, j, 1);
            }
            let mut phase = 0;
            while phase < 2 {
                if phase == 1 {
                    for k in 0..n {
                        set_word(root, k, -1);
                    }
                    head.sgi_write(0);
                    tail.sgi_write(0);
                    for k in 0..n {
                        if word(claimed, k) != 0 {
                            set_word(queue, tail.sgi_read() as i64, k as i32);
                            fn_21914(tail);
                        }
                    }
                }
                while head.sgi_read() != tail.sgi_read() {
                    let cur = word(queue, head.sgi_read() as i64) as i64;
                    let r = word(root, cur) as i64;
                    fn_21914(head);
                    for rr in 0..8u64 {
                        let le = ent(cur) + 16 * rr;
                        let nb = rd16(le + 64) as i16 as i64;
                        let f = rd32(flag);
                        if nb == -1 || rd8(le + 66) == 255 {
                            continue;
                        }
                        let ne = ent(nb);
                        if rd8(ne + 32) != 2 || word(claimed, nb) != 0 {
                            continue;
                        }
                        if phase == 0 {
                            let ce = ent(cur);
                            if f != 0 || rd16(ne + 38) & 1 == 0 {
                                continue;
                            }
                            if rd8(ce + 32) == 2 && rd16(ce + 38) & 1 != 0 && (rd8(ce + 36) != 0 || rd8(ne + 36) != 0) {
                                continue;
                            }
                        } else if f == 0 && rd16(ne + 38) & 1 != 0 {
                            continue;
                        }
                        set_word(claimed, nb, 1);
                        set_word(queue, tail.sgi_read() as i64, nb as i32);
                        fn_21914(tail);
                        if phase == 0 {
                            for k in 0..n {
                                if word(groups, k) == g {
                                    set_word(row(nb), k, word(row(nb), r));
                                }
                            }
                            set_word(root, nb, r as i32);
                        } else {
                            for k in 0..n {
                                if word(groups, k) == g {
                                    if r != -1 {
                                        set_word(root, nb, r as i32);
                                        set_word(row(nb), k, word(row(nb), r));
                                    } else {
                                        set_word(root, nb, nb as i32);
                                        set_word(row(nb), k, cur as i32);
                                    }
                                }
                            }
                        }
                    }
                }
                phase += 1;
            }
            for k in 0..n {
                if word(groups, k) == g {
                    set_word(done, k, 1);
                }
            }
        }
    }
}

/// 0x3288c: Runs the memory test's pattern passes (0x10df8 to 0x1029c) over `[start, end)`, announcing each with 0x67d4c: 0, or -1 at the first
/// failure. Mode 2 runs none; mode 0 runs the 0x55/0xAA and series passes, any other mode adds the first pass, the 0xC3/0x3C pair and an address series.
#[unsafe(export_name = "rb_fn_3288c")]
#[unsafe(link_section = ".text.fn_3288c")]
#[inline(never)]
pub unsafe extern "C" fn test_memory_range(start: u64, end: u64, mode: u64, buf: u64, n: u64) -> i64 {
    unsafe {
        let node = node_of(start);
        let mut ok = true;
        if mode != 2 {
            fn_55b34(node, 0);
            ok = test_patterns(start, end, mode != 0, buf, n);
        }
        fn_55b34(node, 0);
        if ok { 0 } else { -1 }
    }
}

/// The passes of 0x3288c, `all` for the ones a plain mode 1 adds. False at the first that fails.
#[inline(always)]
unsafe fn test_patterns(start: u64, end: u64, all: bool, buf: u64, n: u64) -> bool {
    unsafe {
        const ODD: u64 = 0xAAAA_AAAA_AAAA_AAAA;
        const EVEN: u64 = 0x5555_5555_5555_5555;
        const HIGH: u64 = 0xC3C3_C3C3_C3C3_C3C3;
        const LOW: u64 = 0x3C3C_3C3C_3C3C_3C3C;
        const SERIES: u64 = 0x9E0D_E51C_090D_DE55;
        const STEP: u64 = 0xC0FF_EE0C_0C0A_0B19;
        let say = |off: u64| {
            fn_67d4c(POOL + off);
        };
        if all {
            say(20296);
            if fn_10df8(start, end, EVEN, ODD, !0, buf, n) < 0 {
                return false;
            }
        }
        say(20312);
        if fn_10c50(start, end, EVEN, ODD, 0, buf, n) < 0 {
            return false;
        }
        say(20328);
        if fn_10784(start, end, EVEN, ODD, !0, buf, n) < 0 {
            return false;
        }
        say(20344);
        if fn_10c50(start, end, ODD, EVEN, 0, buf, n) < 0 {
            return false;
        }
        say(20360);
        if fn_10784(start, end, ODD, EVEN, !0, buf, n) < 0 {
            return false;
        }
        if all {
            say(20376);
            if fn_10c50(start, end, HIGH, LOW, 0, buf, n) < 0 {
                return false;
            }
            say(20392);
            if fn_10784(start, end, HIGH, LOW, !0, buf, n) < 0 {
                return false;
            }
            say(20408);
            if fn_10c50(start, end, LOW, HIGH, 0, buf, n) < 0 {
                return false;
            }
            say(20424);
            if fn_10784(start, end, LOW, HIGH, !0, buf, n) < 0 {
                return false;
            }
        }
        say(20440);
        if fn_105f8(start, end, SERIES, STEP, 0, buf, n) < 0 {
            return false;
        }
        say(20456);
        if fn_1029c(start, end, SERIES, STEP, !0, buf, n) < 0 {
            return false;
        }
        if all {
            say(20480);
            if fn_105f8(start, end, start, 8, 0, buf, n) < 0 {
                return false;
            }
            say(20496);
            if fn_1029c(start, end, start, 8, !0, buf, n) < 0 {
                return false;
            }
        }
        true
    }
}

/// Bits 49 and 48 of `$f0` as the memory initializers' mode (bit 0, bit 1); each is read from its own call.
#[inline(always)]
unsafe fn f0_memory_mode() -> u64 {
    unsafe {
        let first = fn_03a20();
        let second = fn_03a20();
        ((first >> 49) & 1) | (((second >> 48) & 1) << 1)
    }
}

/// 0x354c0: The go command, on one word popped from the monitor's stack. `dex` asks for DEX mode and, if the monitor block's flag word is set, refuses
/// to go on; `unc` and `cac` test and initialize the PROM's memory (0x353e8, 0x65204, 0x35240) and ask for that mode; `hell` runs 0x642b8.
#[unsafe(export_name = "rb_fn_354c0")]
#[unsafe(link_section = ".text.fn_354c0")]
#[inline(never)]
pub unsafe extern "C" fn go_command(args: u64) {
    unsafe {
        let mut word = MaybeUninit::<[u8; 32]>::uninit();
        let text = word.as_mut_ptr() as u64;
        fn_3c7a4(args, text);
        let is = |name: u64| fn_667f0(text, POOL + name) == 0;
        if is(5456) {
            fn_05608(0, 0, POOL + 5464);
        }
        if rd32(rd64(args + 8)) != 0 {
            fn_680cc(POOL + 5488);
            return;
        }
        fn_68964();
        if is(5544) || is(5548) {
            fn_680cc(POOL + 5552);
            fn_353e8(f0_memory_mode());
            fn_65204(f0_memory_mode());
            fn_35240(f0_memory_mode());
            if is(5544) {
                fn_05608(1, 0, POOL + 5584);
            } else {
                fn_05608(2, 0, POOL + 5608);
            }
        }
        if is(5632) {
            fn_642b8();
        }
        fn_680cc(POOL + 5640, text);
    }
}

/// 0x3abf8: Says an address is in I/O space and decodes its widget (bits 27:24; bits 31:29 set is a big window, not implemented) from the node's
/// widget table (0x4f89c): a hub, an unusable port, or a board named by the byte at offset 5 of the memory its entry points at.
#[unsafe(export_name = "rb_fn_3abf8")]
#[unsafe(link_section = ".text.fn_3abf8")]
#[inline(never)]
pub unsafe extern "C" fn describe_io_address(addr: u64) {
    unsafe {
        fn_680cc(g!(-31400) + 2928);
        let widget = addr >> 24;
        fn_680cc(g!(-31400) + 2952, widget & 0xF);
        if (addr >> 29) & 7 != 0 {
            fn_680cc(g!(-31400) + 2984);
            return;
        }
        let mut found = MaybeUninit::<[u64; 2]>::uninit();
        let p = found.as_mut_ptr() as *mut u64;
        if fn_4f89c(node_of(addr), p as u64, p.add(1) as u64) != 0 {
            fn_680cc(g!(-31400) + 3024);
            return;
        }
        let index = widget & 0xFF;
        let entry = (crate::hw::sgi_get(p.add(1))).wrapping_add(index << 3);
        let flags = rd8(entry - 6);
        if flags & 4 == 0 {
            fn_680cc(g!(-31400) + 3080);
            return;
        }
        if flags & 2 != 0 {
            fn_680cc(g!(-31400) + 3136, index);
            return;
        }
        if flags & 1 == 0 {
            return;
        }
        let high = (rd16(entry - 8) as u64) << 33;
        let low = rd32(entry - 4) as i32 as i64 as u64;
        let at = (low.wrapping_add(high) & 0xFF_FFFF_FFFF) | 0x9600_0000_0000_0000;
        let (msg, address_space) = match rd8(at + 5) {
            33 => (3160, true),
            34 => (3240, true),
            35 => (3272, true),
            36 => (3304, false),
            38 => (3336, false),
            39 => (3384, false),
            40 => (3416, false),
            41 => (3448, false),
            42 => (3480, false),
            105 => (3624, false),
            112 => (3192, false),
            130 => (3512, false),
            131 => (3544, false),
            132 => (3584, false),
            b if b & 0xF0 == 0x50 => (3656, false),
            _ => (3696, false),
        };
        fn_680cc(g!(-31400) + msg);
        if address_space {
            fn_3a71c(addr & 0xFF_FFFF);
        }
    }
}

/// 0x3b130: Reports that bit `bit` of the doubleword at `addr` is in cached (`cached` non-zero) or uncached memory on its node, with the
/// node's LastModule variable and the DIMM name (0x3ab28) of the bit.
#[unsafe(export_name = "rb_fn_3b130")]
#[unsafe(link_section = ".text.fn_3b130")]
#[inline(never)]
pub unsafe extern "C" fn describe_cached_memory(addr: u64, cached: u64, bit: u64) {
    unsafe {
        let mut dimm = MaybeUninit::<[u8; 32]>::uninit();
        let mut module = MaybeUninit::<[u8; 8]>::uninit();
        // Stack slots, as SGI's: callee-saved registers for these cost two more instructions each.
        let mut keep = [0u64; 3];
        let node = node_of(addr);
        core::ptr::write_volatile(&mut keep[0], cached);
        core::ptr::write_volatile(&mut keep[1], bit);
        core::ptr::write_volatile(&mut keep[2], node);
        fn_3ab28(dimm.as_mut_ptr() as u64, addr & 0x1_FFFF_FFFF, bit);
        fn_697ec(node, g!(-31376) + 1936, module.as_mut_ptr() as u64, g!(-31376) + 3488, 0);
        let number = fn_67518(module.as_mut_ptr() as u64);
        let prefix = if core::ptr::read_volatile(&keep[0]) == 0 { g!(-31400) + 1632 } else { g!(-31376) + 11232 };
        let bit = core::ptr::read_volatile(&keep[1]);
        let node = core::ptr::read_volatile(&keep[2]);
        fn_680cc(g!(-31400) + 1576, bit, prefix, node, number, dimm.as_mut_ptr() as u64);
    }
}

/// 0x3a71c: Says which part of a widget's address space `addr` (an offset below 2^24) is in: the crossbar registers, the PCI config
/// pages, the PCI and PCI/GIO windows, flash, else unknown.
#[unsafe(export_name = "rb_fn_3a71c")]
#[unsafe(link_section = ".text.fn_3a71c")]
#[inline(never)]
pub unsafe extern "C" fn describe_address_space(addr: u64) {
    unsafe {
        let a = addr;
        let msg = if a < 0x1_0000 {
            2072
        } else if a < 0x2_0000 {
            2112
        } else if a < 0x2_9000 {
            2152 + 40 * ((a - 0x2_0000) >> 12)
        } else if a.wrapping_sub(0x3_0000) < 8 {
            2504
        } else if a.wrapping_sub(0x8_0000) < 0x8_0000 {
            2536
        } else if a.wrapping_sub(0x10_0000) < 0x10_0000 {
            2568
        } else if a < 0x20_0000 {
            2896
        } else if a < 0x40_0000 {
            2600
        } else if a < 0x60_0000 {
            2632
        } else if a < 0xC0_0000 {
            2664 + 32 * ((a - 0x60_0000) >> 20)
        } else if a <= 0xFF_FFFF {
            2856
        } else {
            2896
        };
        fn_680cc(g!(-31400) + msg);
    }
}

/// 0x3af1c: Says `addr` is in the hub-specific space and which part, by its offset without the node bits (node 0 has its own list
/// below 768 MB). In the directory space bit 0 of the node's register picks premium (0x101b0 with `arg`) or standard (0x1013c).
#[unsafe(export_name = "rb_fn_3af1c")]
#[unsafe(link_section = ".text.fn_3af1c")]
#[inline(never)]
pub unsafe extern "C" fn describe_hspec_address(addr: u64, arg: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let bp = buf.as_mut_ptr() as u64;
        fn_680cc(g!(-31400) + 1640);
        let node = node_of(addr);
        let off = addr & g!(-32280);
        let msg = if node == 0 && off < 0x3000_0000 {
            if off < 0x1000_0000 {
                1664
            } else if off < 0x1800_0000 {
                1696
            } else if off < 0x2000_0000 {
                1728
            } else {
                1760
            }
        } else if off < 0x3000_0000 {
            1832
        } else if off < 0x3800_0000 {
            1880
        } else if off < 0x4000_0000 {
            1912
        } else if off < 0x1_0000_0000 {
            1944
        } else if off < 0x1_8000_0000 {
            2008
        } else if off < 0x2_0000_0000 {
            let premium = rd64(g!(-32272) + (node << 33)) & 1 != 0;
            if premium {
                fn_101b0(bp, off, arg);
            } else {
                fn_1013c(bp, off);
            }
            let kind = if premium { g!(-31376) + 1696 } else { g!(-31400) + 2056 };
            fn_680cc(g!(-31400) + 2024, kind, arg, bp);
            return;
        } else {
            return;
        };
        fn_680cc(g!(-31400) + msg);
    }
}

/// 0x3b1e8: Says whether `addr` is in the PROM window or the cached memory window (else unknown mapped space); each names the DIMM
/// of bit `bit` (0x3ab28) at the address less the window's base, 33 bits.
#[unsafe(export_name = "rb_fn_3b1e8")]
#[unsafe(link_section = ".text.fn_3b1e8")]
#[inline(never)]
pub unsafe extern "C" fn describe_prom_address(addr: u64, bit: u64) {
    unsafe {
        const MASK: u64 = 0x1_FFFF_FFFF;
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let bp = buf.as_mut_ptr() as u64;
        if addr >= g!(-32264) && addr < g!(-32256) {
            fn_680cc(g!(-31400) + 1312);
            fn_3ab28(bp, addr.wrapping_add(g!(-32248)) & MASK, bit);
            fn_680cc(g!(-31400) + 1344);
            fn_680cc(g!(-31400) + 1400);
            fn_680cc(g!(-31400) + 1424, bit, bp);
        } else if addr >= g!(-32240) && addr < g!(-32232) {
            fn_680cc(g!(-31400) + 1464);
            fn_3ab28(bp, addr.wrapping_add(g!(-32224)) & MASK, bit);
            fn_680cc(g!(-31400) + 1488, bit, bp);
        } else {
            fn_680cc(g!(-31400) + 1544);
        }
    }
}

/// 0x3b324: Pops an address from `args` (0x3d28c; a bit number first when `count` is 2 or more) and says which space it is in:
/// the CPU PROM, the PROM and mapped windows or, by bits 63:40, the hub, I/O, memory-specific or cached memory space.
#[unsafe(export_name = "rb_fn_3b324")]
#[unsafe(link_section = ".text.fn_3b324")]
#[inline(never)]
pub unsafe extern "C" fn describe_node_address(args: u64, count: u64) {
    unsafe {
        const LOW40: u64 = 0xFF_FFFF_FFFF;
        let bit = if count >= 2 { fn_3d28c(args) as i32 as i64 as u64 } else { 0 };
        let addr = fn_3d28c(args);
        fn_680cc(g!(-31400) + 3760, addr);
        if addr.wrapping_sub(0xFFFF_FFFF_BFC0_0000) < 0x40_0000 {
            fn_680cc(g!(-31400) + 3776);
        } else if addr >= 0xC000_0000_0000_0000 && addr <= g!(-32216) {
            fn_3b1e8(addr, bit);
        } else {
            let low = addr & LOW40;
            match addr ^ low {
                0xA800_0000_0000_0000 => fn_3b130(low, 1, bit),
                0x9000_0000_0000_0000 => fn_3af1c(low, bit),
                0x9200_0000_0000_0000 => fn_3abf8(low),
                0x9400_0000_0000_0000 => fn_3abd4(low),
                0x9600_0000_0000_0000 => fn_3b130(low, 0, bit),
                _ => {
                    fn_680cc(g!(-31400) + 3808, addr);
                }
            }
        }
    }
}

/// 0x54e2c: 1 when the lists `a` and `b` differ in length or `a` holds a byte `b` lacks, else 0 (bank digit lists).
#[unsafe(export_name = "rb_fn_54e2c")]
#[unsafe(link_section = ".text.fn_54e2c")]
#[inline(never)]
pub unsafe extern "C" fn bank_lists_differ(a: u64, b: u64) -> u64 {
    unsafe {
        let n = fn_675a0(a) as i32 as i64;
        if n as u64 != fn_675a0(b) {
            return 1;
        }
        for i in 0..n.max(0) as u64 {
            if fn_57264(b, rd8(a + i) as u64) == 0 {
                return 1;
            }
        }
        0
    }
}

/// 0x54ebc: Clears the enable bit of memory bank `bank` in the bank register of `node` (negative: this node) and sets bits 58:56 of it.
#[unsafe(export_name = "rb_fn_54ebc")]
#[unsafe(link_section = ".text.fn_54ebc")]
#[inline(never)]
pub unsafe extern "C" fn disable_bank(node: i64, bank: u64) {
    unsafe {
        let node = if node < 0 { fn_6b5d0() as i16 as i64 } else { node };
        let reg = g!(-32104) + ((node as u64) << 33) + 8;
        let bit = (bank & 1) + ((bank >> 1) & 3) * 8;
        wr64(reg, (rd64(reg) & !(1u64 << bit)) | (7 << 56));
    }
}

/// 0x55a04: Prints the directory memory error record `rec` to `out` (0x55940): the masked difference of its words as 16 hex digits
/// with dots for zeros, standard or premium by the word at +44, and the DIMM numbers; then the short location (0x5573c). Returns the print result.
#[unsafe(export_name = "rb_fn_55a04")]
#[unsafe(link_section = ".text.fn_55a04")]
#[inline(never)]
pub unsafe extern "C" fn print_directory_memory_error(out: u64, rec: u64) -> i64 {
    unsafe {
        let words = rec as *const u64;
        let halves = rec as *const i32;
        let mut text = MaybeUninit::<[u8; 24]>::uninit();
        let tp = text.as_mut_ptr() as *mut u8;
        let mask = crate::hw::sgi_get(words.add(1)) & crate::hw::sgi_get(words.add(2));
        let diff = crate::hw::sgi_get(words.add(3)) ^ mask;
        fn_675f4(tp as u64, g!(-28944) + 20768, diff);
        let mut p = tp;
        while *p != 0 {
            *p = if *p == b'0' { b'.' } else { *p };
            p = p.add(1);
        }
        let node = crate::hw::sgi_get(((rec + 56)) as *mut i16) as i64 as u64;
        let reg = (rd64(g!(-32016) + (node << 33) - 0x7FF8) >> 43) as u16 as i16 as i64 as u64;
        let kind = if crate::hw::sgi_get(halves.add(11)) == 0 { g!(-28944) + 20944 } else { g!(-28944) + 20928 };
        let pair = (crate::hw::sgi_get(halves.add(12))).wrapping_add(crate::hw::sgi_get(halves.add(12)));
        let r = fn_55940(
            out,
            g!(-28944) + 20776,
            kind,
            reg,
            pair as i64 as u64,
            pair.wrapping_add(1) as i64 as u64,
            crate::hw::sgi_get(words),
            crate::hw::sgi_get(words.add(4)),
            c64!(mask),
            c64!(crate::hw::sgi_get(words.add(3))),
            c64!(tp as u64));
        if r >= 0 {
            fn_5573c(crate::hw::sgi_get(((rec + 56)) as *mut i16) as i64 as u64, pair as i64 as u64, crate::hw::sgi_get(halves.add(13)) as i64 as u64, diff, crate::hw::sgi_get(halves.add(11)) as i64 as u64);
        }
        r
    }
}

/// 0x56d94: Reports that bank 0 of the node `node` is swapped with bank `bank` on its module (the module from the field at
/// bits 58:43 of the register at slot -32016 less 0x7ff8), then sets the bank register at slot -32104 (+8) to its old value with
/// bits 33:32 cleared, `bank` in bits 63:32 and 7 in bits 58:56. Gives 0.
#[unsafe(export_name = "rb_fn_56d94")]
#[unsafe(link_section = ".text.fn_56d94")]
#[inline(never)]
pub unsafe extern "C" fn swap_banks(node: u64, bank: u64) -> u64 {
    unsafe {
        let reg = (node << 33).wrapping_add(g!(-32104)) + 8;
        let mut old = rd64(reg);
        core::ptr::write_volatile(&mut old, old);
        let module = (rd64((node << 33).wrapping_add(g!(-32016)).wrapping_sub(0x7ff8)) >> 43) & 0xffff;
        fn_680cc(g!(-28944) + 17440, bank, module, node);
        let v = core::ptr::read_volatile(&old) & g!(-32008) | (bank << 32) | (7 << 56);
        wr64(reg, v);
        0
    }
}

/// 0x3a4c0: Warns that an access to cached memory is illegal here: only for an address in the cached window (top byte 0xa8) when the
/// word the record at +8 of `args` points to is zero and bit 18 of $f0 (0x3a20) is clear.
/// Overflow code: 12 bytes over SGI's.
#[unsafe(export_name = "rb_fn_3a4c0")]
#[unsafe(link_section = ".text.ovf.fn_3a4c0")]
#[inline(never)]
pub unsafe extern "C" fn warn_cached_access(args: u64, address: u64) {
    unsafe {
        if address >> 56 != 0xa8 || rd32(rd64(args + 8)) != 0 {
            return;
        }
        let mode: u64 = {
            let f: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-30800));
            f()
        };
        if (mode << 45) as i64 >= 0 {
            let print: unsafe extern "C" fn(u64, ...) -> u64 = core::mem::transmute(g!(-31392));
            print(g!(-31400) + 696);
        }
    }
}

/// Copies `n` doublewords to the stack as SGI's code copies a constant table, one volatile pair at a time so the compiler
/// keeps a loop where `memcpy` would otherwise be called.
#[inline(always)]
unsafe fn copy_table(dst: *mut u64, src: u64, n: usize) {
    unsafe {
        let mut i = 0;
        while i < n {
            wr64(dst.add(i) as u64, rd64(src + i as u64 * 8));
            i += 1;
        }
    }
}

/// 0x55180: Prints the memory modules a failed address can lie in. Walks a table of 24-byte entries (bit mask, kind, name) picked
/// by bit `bank / 2 * 8 + 3` of the node's bank register: for each entry whose mask meets `mask`, a separator when an even number
/// were printed already, then the module number (the entry's kind plus `bank`) and its name, the standard or the premium text
/// by `premium`. A kind of 2 or 3 switches the mask to `mask2` or `mask3`; a kind of 4 or more ends the table.
#[unsafe(export_name = "rb_fn_55180")]
#[unsafe(link_section = ".text.fn_55180")]
#[inline(never)]
pub unsafe extern "C" fn print_dimm_location(node: u64, bank: i32, premium: u64, mask: u64, mask2: u64, mask3: u64) {
    unsafe {
        let mut tall = MaybeUninit::<[u64; 117]>::uninit();
        let mut small = MaybeUninit::<[u64; 63]>::uninit();
        copy_table(tall.as_mut_ptr() as *mut u64, g!(-28904), 117);
        copy_table(small.as_mut_ptr() as *mut u64, g!(-28904) + 936, 63);
        fn_680cc(g!(-28952) + 1092);
        fn_680cc(g!(-28944) + 18424);
        let swapped = rd64((node << 33).wrapping_add(g!(-32104)) + 8) & 1u64.wrapping_shl((bank / 2 * 8 + 3) as u32) != 0;
        let mut e = if swapped { tall.as_mut_ptr() as *const u64 } else { small.as_mut_ptr() as *const u64 };
        let kind = |e: *const u64| crate::hw::sgi_get(e.add(1) as *mut i32);
        let mut printed = 0i32;
        let mut mask = mask;
        if kind(e) < 4 {
            loop {
                if crate::hw::sgi_get(e) & mask != 0 {
                    if printed != 0 && printed % 2 == 0 {
                        fn_680cc(g!(-28944) + 18448);
                    }
                    let name = if premium != 0 { g!(-28944) + 18490 } else { g!(-28944) + 18488 };
                    fn_680cc(g!(-28944) + 18640, (kind(e) + bank) as i64, crate::hw::sgi_get(e.add(2)), name);
                    printed += 1;
                }
                mask = match kind(e) {
                    2 => mask2,
                    3 => mask3,
                    _ => mask,
                };
                let next = e.add(3);
                if kind(next) >= 4 {
                    break;
                }
                e = next;
            }
        }
        fn_680cc(g!(-28944) + 18492);
    }
}

/// 0x5573c: The short form of 0x55180: the same walk over a table of 24-byte entries (a three-entry or a five-entry one, by
/// bit `bank / 2 * 8 + 3` of the node's bank register) with one mask, printing the module number and its name; the standard
/// text unless `premium` is set and `kind` is not 1.
#[unsafe(export_name = "rb_fn_5573c")]
#[unsafe(link_section = ".text.fn_5573c")]
#[inline(never)]
pub unsafe extern "C" fn print_dimm_location_short(node: u64, bank: i32, kind: i64, mask: u64, premium: u64) {
    unsafe {
        let mut small = MaybeUninit::<[u64; 9]>::uninit();
        let mut large = MaybeUninit::<[u64; 15]>::uninit();
        copy_table(small.as_mut_ptr() as *mut u64, g!(-28904) + 1440, 9);
        copy_table(large.as_mut_ptr() as *mut u64, g!(-28904) + 1512, 15);
        let swapped = rd64((node << 33).wrapping_add(g!(-32104)) + 8) & 1u64.wrapping_shl((bank / 2 * 8 + 3) as u32) != 0;
        let mut e = if swapped { large.as_mut_ptr() as *const u64 } else { small.as_mut_ptr() as *const u64 };
        fn_680cc(g!(-28952) + 1092);
        fn_680cc(g!(-28944) + 18424);
        let mut printed = 0i32;
        if crate::hw::sgi_get(e.add(1) as *mut i32) < 4 {
            loop {
                if crate::hw::sgi_get(e) & mask != 0 {
                    if printed != 0 && printed % 2 == 0 {
                        fn_680cc(g!(-28944) + 18448);
                    }
                    let (module, name) = if premium != 0 && kind != 1 {
                        ((crate::hw::sgi_get(e.add(1) as *mut i32) + bank) as i64, g!(-28944) + 18488)
                    } else if premium != 0 {
                        ((crate::hw::sgi_get(e.add(1) as *mut i32) + bank) as i64, g!(-28944) + 18490)
                    } else {
                        ((bank + kind as i32) as i64, g!(-28944) + 18490)
                    };
                    fn_680cc(g!(-28944) + 18472, module, crate::hw::sgi_get(e.add(2)), name);
                    printed += 1;
                }
                let next = e.add(3);
                if crate::hw::sgi_get(next.add(1) as *mut i32) >= 4 {
                    break;
                }
                e = next;
            }
        }
        fn_680cc(g!(-28944) + 18492);
    }
}
