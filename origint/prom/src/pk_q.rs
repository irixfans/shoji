//! Work package q: the memory pattern tests of the PROM's memory check and the routines that drive them.
//! Spec: docs/research/specs/spec-ip27prom-q.md.

#![allow(dead_code)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd64, wr64};

/// PI register the PROM writes `0x11111111` to before it reports a failed access.
const PI_MARK: u64 = 0x9200_0000_0100_0020;
const MARK: u64 = 0x1111_1111;
/// A pass over the range checks its deadline once per this many bytes.
const BLOCK: u64 = 0x1_0000;

unsafe extern "C" {
    fn fn_5aee4(buf: u64, saved: u64) -> u64;
    fn fn_5af4c(saved: u64);
    fn fn_2b948(nasid: u64, out: u64);
    fn fn_2b050(rec: u64, a1: u64, a2: u64) -> u64;
    fn fn_4d61c(deadline: *mut u64) -> u64;
    fn fn_0fea4();
}

#[inline(always)]
fn nasid_of(addr: u64) -> u64 {
    (addr >> 32) & 0xff
}

/// The error record every pattern test fills in: address, mask, expected, actual, the value read
/// again, then the node's ten error-state words at +40.
#[inline(always)]
unsafe fn report_word(rec: u64, addr: u64, mask: u64, expected: u64, actual: u64) {
    unsafe {
        wr64(rec + 32, rd64(addr));
        wr64(PI_MARK, MARK);
        wr64(rec + 24, actual);
        wr64(rec + 16, expected);
        wr64(rec + 8, mask);
        wr64(rec, addr);
        fn_2b948(nasid_of(addr), rec + 40);
        fn_2b050(rec, 1, 0);
    }
}

/// What the bus-error catcher prints for the address the test was touching.
#[inline(always)]
unsafe fn report_fault(rec: u64, addr: u64) {
    unsafe {
        wr64(PI_MARK, MARK);
        wr64(rec + 8, 0);
        wr64(rec, addr);
        fn_2b948(nasid_of(addr), rec + 40);
        fn_2b050(rec, 1, 1);
    }
}

/// The context every test arms: the catcher's register buffer (13 words), the previous catcher and
/// the address of the access in flight, as the catcher reports it.
type Catch = [u64; 15];
const SAVED: usize = 13;
const FAULT: usize = 14;

/// A count of reported errors that stops the test at `max`, and the deadline.
struct Limits {
    count: i32,
    max: i64,
    deadline: u64,
}

impl Limits {
    /// After a reported error: true when the test must stop with -1.
    #[inline(always)]
    unsafe fn stop_after_error(&mut self) -> bool {
        unsafe {
            self.count += 1;
            if (self.count as i64) >= self.max {
                fn_0fea4();
                return true;
            }
            fn_4d61c(&mut self.deadline) != 0
        }
    }
}

/// The end of the block that starts at `cur`.
#[inline(always)]
fn block_end(cur: u64, end: u64) -> u64 {
    let b = cur.wrapping_add(BLOCK);
    if b < end { b } else { end }
}

// The scan loops are assembly so each takes SGI's instruction count per iteration: the PROM's
// link check fires on a timer, and a loop of another length moves the check to another request.
// A loop stops at the first iteration with a bad word and leaves it to the Rust code, which
// reports it. Each stores the address of the access to the catcher's word first.

/// 18 instructions per pair. Returns the first bad pair (or `limit`) and the series at it.
#[inline(always)]
unsafe fn scan_series(mut p: u64, limit: u64, mut pat: u64, step: u64, mask: u64, fault: *mut u64) -> (u64, u64) {
    unsafe {
        asm!(
            ".set push", ".set noreorder",
            "1:",
            "sd {p}, 0({f})",
            "ld {w}, 0({p})",
            "xor {t}, {pat}, {w}",
            "and {t}, {mask}, {t}",
            "bnez {t}, 3f",
            "nop",
            "daddiu {q}, {p}, 8",
            "sd {q}, 0({f})",
            "daddu {pat}, {pat}, {step}",
            "ld {w}, 8({p})",
            "xor {t}, {pat}, {w}",
            "and {t}, {mask}, {t}",
            "bnez {t}, 2f",
            "nop",
            "daddiu {p}, {p}, 16",
            "sltu {c}, {p}, {limit}",
            "bnez {c}, 1b",
            "daddu {pat}, {pat}, {step}",
            "b 3f",
            "nop",
            "2:",
            "dsubu {pat}, {pat}, {step}",
            "3:",
            ".set pop",
            p = inout(reg) p, pat = inout(reg) pat, limit = in(reg) limit, step = in(reg) step,
            mask = in(reg) mask, f = in(reg) fault, w = out(reg) _, t = out(reg) _, q = out(reg) _, c = out(reg) _,
            options(nostack),
        );
        (p, pat)
    }
}

/// 12 instructions per pair.
#[inline(always)]
unsafe fn store_series(mut p: u64, limit: u64, mut pat: u64, step: u64, bits: u64, fault: *mut u64) -> u64 {
    unsafe {
        asm!(
            ".set push", ".set noreorder",
            "1:",
            "sd {p}, 0({f})",
            "or {t}, {pat}, {bits}",
            "sd {t}, 0({p})",
            "daddiu {q}, {p}, 8",
            "sd {q}, 0({f})",
            "daddu {n}, {pat}, {step}",
            "or {t}, {n}, {bits}",
            "daddu {pat}, {n}, {step}",
            "daddiu {p}, {p}, 16",
            "sltu {c}, {p}, {limit}",
            "bnez {c}, 1b",
            "sd {t}, -8({p})",
            ".set pop",
            p = inout(reg) p, pat = inout(reg) pat, limit = in(reg) limit, step = in(reg) step,
            bits = in(reg) bits, f = in(reg) fault, t = out(reg) _, q = out(reg) _, n = out(reg) _, c = out(reg) _,
            options(nostack),
        );
        p
    }
}

/// 34 instructions per 32 bytes. Returns the first bad group (or `limit`).
#[inline(always)]
unsafe fn scan_alternating(mut p: u64, limit: u64, even: u64, odd: u64, mask: u64, fault: *mut u64) -> u64 {
    unsafe {
        asm!(
            ".set push", ".set noreorder",
            "1:",
            "sd {p}, 0({f})",
            "ld {w}, 0({p})",
            "xor {t}, {w}, {even}",
            "and {t}, {t}, {mask}",
            "bnez {t}, 2f",
            "nop",
            "daddiu {q}, {p}, 8",
            "sd {q}, 0({f})",
            "ld {w}, 8({p})",
            "xor {t}, {w}, {odd}",
            "and {t}, {t}, {mask}",
            "bnez {t}, 2f",
            "nop",
            "daddiu {q}, {p}, 16",
            "sd {q}, 0({f})",
            "ld {w}, 16({p})",
            "xor {t}, {w}, {even}",
            "and {t}, {t}, {mask}",
            "bnez {t}, 2f",
            "nop",
            "daddiu {q}, {p}, 24",
            "sd {q}, 0({f})",
            "ld {w}, 24({p})",
            "xor {t}, {w}, {odd}",
            "and {t}, {t}, {mask}",
            "bnez {t}, 2f",
            "nop",
            "daddiu {p}, {p}, 32",
            "sltu {c}, {p}, {limit}",
            "nop",
            "nop",
            "nop",
            "bnez {c}, 1b",
            "nop",
            "b 3f",
            "nop",
            "2:",
            "3:",
            ".set pop",
            p = inout(reg) p, limit = in(reg) limit, even = in(reg) even, odd = in(reg) odd,
            mask = in(reg) mask, f = in(reg) fault, w = out(reg) _, t = out(reg) _, q = out(reg) _, c = out(reg) _,
            options(nostack),
        );
        p
    }
}

/// 14 instructions per 32 bytes.
#[inline(always)]
unsafe fn store_alternating(mut p: u64, limit: u64, even: u64, odd: u64, fault: *mut u64) -> u64 {
    unsafe {
        asm!(
            ".set push", ".set noreorder",
            "1:",
            "sd {p}, 0({f})",
            "sd {even}, 0({p})",
            "daddiu {q}, {p}, 8",
            "sd {q}, 0({f})",
            "sd {odd}, 8({p})",
            "daddiu {q}, {p}, 16",
            "sd {q}, 0({f})",
            "sd {even}, 16({p})",
            "daddiu {q}, {p}, 24",
            "sd {q}, 0({f})",
            "daddiu {p}, {p}, 32",
            "sltu {c}, {p}, {limit}",
            "bnez {c}, 1b",
            "sd {odd}, -8({p})",
            ".set pop",
            p = inout(reg) p, limit = in(reg) limit, even = in(reg) even, odd = in(reg) odd,
            f = in(reg) fault, q = out(reg) _, c = out(reg) _,
            options(nostack),
        );
        p
    }
}

/// 0x0fed8: checks that each doubleword of `[start, end)` equals the series that starts at `pat` and
/// steps by `step`, under `mask`. Returns 0, or -1 after `max` errors, a late deadline or a bus error.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0fed8")]
#[unsafe(link_section = ".text.fn_0fed8")]
pub unsafe extern "C" fn verify_series(start: u64, end: u64, pat: u64, step: u64, mask: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let mut c = MaybeUninit::<Catch>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let mut lim = Limits { count: 0, max, deadline: 0 };
        let result = if fn_5aee4(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            verify_series_body(cp.add(FAULT), &mut lim, start, end, pat, step, mask, rec)
        };
        fn_5af4c(core::ptr::read_volatile(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn verify_series_body(fault: *mut u64, lim: &mut Limits, start: u64, end: u64, mut pat: u64, step: u64, mask: u64, rec: u64) -> i64 {
    unsafe {
        let mut failed = false;
        let mut cur = start;
        while cur < end {
            let limit = block_end(cur, end);
            let len = limit - cur;
            let mut p = cur;
            loop {
                (p, pat) = scan_series(p, limit, pat, step, mask, fault);
                if p >= limit {
                    break;
                }
                for _ in 0..2 {
                    core::ptr::write_volatile(fault, p);
                    let w = rd64(p);
                    if (pat ^ w) & mask != 0 {
                        report_word(rec, p, mask, pat, w);
                        failed = true;
                        if lim.stop_after_error() {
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
            if fn_4d61c(&mut lim.deadline) != 0 {
                return -1;
            }
        }
        if failed { -1 } else { 0 }
    }
}

/// 0x10234: stores the series that starts at `pat` and steps by `step`, OR `bits`, over `[start, end)`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_10234")]
#[unsafe(link_section = ".text.ovf.fn_10234")]
pub unsafe extern "C" fn fill_series(start: u64, end: u64, pat: u64, step: u64, bits: u64, rec: u64) -> i64 {
    unsafe {
        let mut c = MaybeUninit::<Catch>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let result = if fn_5aee4(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            fill_series_body(cp.add(FAULT), start, end, pat, step, bits)
        };
        fn_5af4c(core::ptr::read_volatile(cp.add(SAVED)));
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
            let p = store_series(cur, limit, pat, step, bits, fault);
            pat = pat.wrapping_add(step.wrapping_mul((p - cur) >> 3));
            cur += ((len + 15) >> 4) << 4;
            if fn_4d61c(&mut deadline) != 0 {
                return -1;
            }
        }
        0
    }
}

/// 0x103c0: checks that doublewords 0 and 2 of every 32 bytes of `[start, end)` equal `even` and 1 and 3
/// equal `odd`, under `mask`. Returns as 0x0fed8 does.
#[inline(never)]
#[unsafe(export_name = "rb_fn_103c0")]
#[unsafe(link_section = ".text.fn_103c0")]
pub unsafe extern "C" fn verify_alternating(start: u64, end: u64, even: u64, odd: u64, mask: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let mut c = MaybeUninit::<Catch>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let mut lim = Limits { count: 0, max, deadline: 0 };
        let result = if fn_5aee4(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            verify_alternating_body(cp.add(FAULT), &mut lim, start, end, even, odd, mask, rec)
        };
        fn_5af4c(core::ptr::read_volatile(cp.add(SAVED)));
        result
    }
}

#[inline(always)]
unsafe fn verify_alternating_body(fault: *mut u64, lim: &mut Limits, start: u64, end: u64, even: u64, odd: u64, mask: u64, rec: u64) -> i64 {
    unsafe {
        let mut failed = false;
        let mut cur = start;
        while cur < end {
            let limit = block_end(cur, end);
            let len = limit - cur;
            let mut p = cur;
            loop {
                p = scan_alternating(p, limit, even, odd, mask, fault);
                if p >= limit {
                    break;
                }
                for k in 0..4u64 {
                    let want = if k & 1 == 0 { even } else { odd };
                    core::ptr::write_volatile(fault, p + 8 * k);
                    let w = rd64(p + 8 * k);
                    if (want ^ w) & mask != 0 {
                        report_word(rec, p + 8 * k, mask, want, w);
                        failed = true;
                        if lim.stop_after_error() {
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
            if fn_4d61c(&mut lim.deadline) != 0 {
                return -1;
            }
        }
        if failed { -1 } else { 0 }
    }
}

/// 0x1088c: stores `even | bits` in doublewords 0 and 2 and `odd | bits` in 1 and 3 of every 32 bytes
/// of `[start, end)`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1088c")]
#[unsafe(link_section = ".text.fn_1088c")]
pub unsafe extern "C" fn fill_alternating(start: u64, end: u64, even: u64, odd: u64, bits: u64, rec: u64) -> i64 {
    unsafe {
        let mut c = MaybeUninit::<Catch>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let result = if fn_5aee4(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            fill_alternating_body(cp.add(FAULT), start, end, even | bits, odd | bits)
        };
        fn_5af4c(core::ptr::read_volatile(cp.add(SAVED)));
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
            store_alternating(cur, limit, even, odd, fault);
            cur += ((len + 31) >> 5) << 5;
            if fn_4d61c(&mut deadline) != 0 {
                return -1;
            }
        }
        0
    }
}

// The drivers of the pattern tests.

/// The first string base of the PROM; the progress lines below are byte offsets from it.
const POOL: u64 = 0xc000_0000_1fc5_dfe8;
const MSG_EXTRA_PASS: u64 = 21528;
const MSG_FILL_ALT: u64 = 21544;
const MSG_VERIFY_ALT: u64 = 21560;
const MSG_FILL_ALT_SWAPPED: u64 = 21576;
const MSG_VERIFY_ALT_SWAPPED: u64 = 21592;
const MSG_FILL_ALT_2: u64 = 21608;
const MSG_VERIFY_ALT_2: u64 = 21624;
const MSG_FILL_ALT_2_SWAPPED: u64 = 21640;
const MSG_VERIFY_ALT_2_SWAPPED: u64 = 21656;
const MSG_FILL_SERIES: u64 = 21672;
const MSG_VERIFY_SERIES: u64 = 21688;
const MSG_FILL_WALK: u64 = 21712;
const MSG_VERIFY_WALK: u64 = 21728;
const MSG_SETUP: u64 = 21752;
const MSG_SETUP_TEST_DIR: u64 = 21784;
const MSG_SETUP_FILL_DIR: u64 = 21808;
const MSG_SETUP_TEST_MEM: u64 = 21832;
const MSG_SETUP_ZERO: u64 = 21856;
/// Memory-controller window of node 0 (the node goes in bits 39:32) and the directory space.
const MD_BASE: u64 = 0x9200_0000_01a0_0000;
const DIR_SPACE: u64 = 0x9000_0000_c000_0000;
const MD_MEMORY_CONFIG: u64 = 0x18;
/// Bit 29 of `MD_MEMORY_CONFIG`, which the setup routine holds set while it tests.
const CONFIG_TEST_BIT: u64 = 0x2000_0000;
/// The mode that skips the tests.
const MODE_SKIP: u64 = 2;
const TOP: u64 = 1 << 63;

unsafe extern "C" {
    fn fn_569cc(fmt: u64, ...) -> u64;
    fn fn_10a34(start: u64, end: u64, a: u64, b: u64, mask: u64, rec: u64, max: i64) -> i64;
    fn fn_5ac1c() -> u64;
    fn fn_5571c(lock: u64) -> u64;
    fn fn_556d8(lock: u64);
    fn fn_4d28c(premium: u64, start: u64, end: u64);
    fn fn_47364(dst: u64, value: u64, len: u64);
    fn fn_03aac();
    fn fn_0fed8(start: u64, end: u64, pat: u64, step: u64, mask: u64, rec: u64, max: i64) -> i64;
    fn fn_10234(start: u64, end: u64, pat: u64, step: u64, bits: u64, rec: u64) -> i64;
    fn fn_103c0(start: u64, end: u64, even: u64, odd: u64, mask: u64, rec: u64, max: i64) -> i64;
    fn fn_1088c(start: u64, end: u64, even: u64, odd: u64, bits: u64, rec: u64) -> i64;
    fn fn_10d78(wide: u64, start: u64, end: u64, mode: u64, rec: u64, max: i64) -> i64;
    fn fn_2ba34(start: u64, end: u64, mode: u64, rec: u64, max: i64) -> i64;
    fn fn_2be74(wide: u64, start: u64, end: u64, mode: u64, rec: u64, max: i64) -> i64;
}

/// Prints a progress line when the PROM's diagnostics are on.
#[inline(always)]
unsafe fn say(msg: u64) {
    unsafe { fn_569cc(POOL + msg) };
}

/// Runs `$call`; a negative result leaves the labelled block with -1.
macro_rules! check {
    ($label:lifetime, $call:expr) => {
        if $call < 0 {
            break $label -1;
        }
    };
}

/// 0x10d78: the pattern tests over `[start, end)` of directory space; `wide` is set for 48-bit
/// directory words, clear for 16-bit. Mode 2 does nothing; mode 0 runs the quick set and any other
/// mode adds the 0x10a34 pass and the two further pattern pairs. Returns 0 or -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_10d78")]
#[unsafe(link_section = ".text.fn_10d78")]
pub unsafe extern "C" fn test_directory(wide: u64, start: u64, end: u64, mode: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let nasid = nasid_of(start);
        if mode == MODE_SKIP {
            fn_2b948(nasid, 0);
            return 0;
        }
        fn_2b948(nasid, 0);
        const P_A: u64 = 0xd555_5555_5555_5555;
        const P_B: u64 = 0xaaaa_aaaa_aaaa_aaaa;
        const P_5: u64 = 0x5555_5555_5555_5555;
        const C3: u64 = 0xc3c3_c3c3_c3c3_c3c3;
        const BC: u64 = 0xbc3c_3c3c_3c3c_3c3c;
        const T3: u64 = 0x3c3c_3c3c_3c3c_3c3c;
        const SERIES: u64 = 0x9e0d_e51c_090d_de55;
        const STEP: u64 = 0xc0ff_ee0c_0c0a_0b19;
        let mask = if wide != 0 { 0xffff_ffff_ffff } else { 0xffff };
        let r = 'run: {
            if mode != 0 {
                say(MSG_EXTRA_PASS);
                check!('run, fn_10a34(start, end, P_A, P_B, mask, rec, max));
            }
            say(MSG_FILL_ALT);
            check!('run, fn_1088c(start, end, P_A, P_B, TOP, rec));
            say(MSG_VERIFY_ALT);
            check!('run, fn_103c0(start, end, P_5, P_B, mask, rec, max));
            say(MSG_FILL_ALT_SWAPPED);
            check!('run, fn_1088c(start, end, P_B, P_A, TOP, rec));
            say(MSG_VERIFY_ALT_SWAPPED);
            check!('run, fn_103c0(start, end, P_B, P_5, mask, rec, max));
            if mode != 0 {
                say(MSG_FILL_ALT_2);
                check!('run, fn_1088c(start, end, C3, BC, TOP, rec));
                say(MSG_VERIFY_ALT_2);
                check!('run, fn_103c0(start, end, C3, T3, mask, rec, max));
                say(MSG_FILL_ALT_2_SWAPPED);
                check!('run, fn_1088c(start, end, BC, C3, TOP, rec));
                say(MSG_VERIFY_ALT_2_SWAPPED);
                check!('run, fn_103c0(start, end, T3, C3, mask, rec, max));
            }
            say(MSG_FILL_SERIES);
            check!('run, fn_10234(start, end, SERIES, STEP, TOP, rec));
            say(MSG_VERIFY_SERIES);
            check!('run, fn_0fed8(start, end, SERIES, STEP, mask, rec, max));
            if mode != 0 {
                say(MSG_FILL_WALK);
                check!('run, fn_10234(start, end, start, 8, TOP, rec));
                say(MSG_VERIFY_WALK);
                check!('run, fn_0fed8(start, end, start, 8, mask, rec, max));
            }
            0
        };
        fn_2b948(nasid, 0);
        r
    }
}

/// 0x2ba34: the same tests over `[start, end)` of memory, with plain words and no high bit; the
/// patterns come from SGI's table of constants. Mode 2 does nothing, mode 0 runs the quick set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ba34")]
#[unsafe(link_section = ".text.ovf.fn_2ba34")]
pub unsafe extern "C" fn test_memory(start: u64, end: u64, mode: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let nasid = nasid_of(start);
        if mode == MODE_SKIP {
            fn_2b948(nasid, 0);
            return 0;
        }
        fn_2b948(nasid, 0);
        const ALL: u64 = !0;
        const P_A: u64 = 0xd555_5555_5555_5555;
        const P_B: u64 = 0xaaaa_aaaa_aaaa_aaaa;
        const P_5: u64 = 0x5555_5555_5555_5555;
        const C3: u64 = 0xc3c3_c3c3_c3c3_c3c3;
        const T3: u64 = 0x3c3c_3c3c_3c3c_3c3c;
        const SERIES: u64 = 0x9e0d_e51c_090d_de55;
        const STEP: u64 = 0xc0ff_ee0c_0c0a_0b19;
        let r = 'run: {
            if mode != 0 {
                say(MSG_EXTRA_PASS);
                check!('run, fn_10a34(start, end, P_A, P_B, ALL, rec, max));
            }
            say(MSG_FILL_ALT);
            check!('run, fn_1088c(start, end, P_5, P_B, 0, rec));
            say(MSG_VERIFY_ALT);
            check!('run, fn_103c0(start, end, P_5, P_B, ALL, rec, max));
            say(MSG_FILL_ALT_SWAPPED);
            check!('run, fn_1088c(start, end, P_B, P_5, 0, rec));
            say(MSG_VERIFY_ALT_SWAPPED);
            check!('run, fn_103c0(start, end, P_B, P_5, ALL, rec, max));
            if mode != 0 {
                say(MSG_FILL_ALT_2);
                check!('run, fn_1088c(start, end, C3, T3, 0, rec));
                say(MSG_VERIFY_ALT_2);
                check!('run, fn_103c0(start, end, C3, T3, ALL, rec, max));
                say(MSG_FILL_ALT_2_SWAPPED);
                check!('run, fn_1088c(start, end, T3, C3, 0, rec));
                say(MSG_VERIFY_ALT_2_SWAPPED);
                check!('run, fn_103c0(start, end, T3, C3, ALL, rec, max));
            }
            say(MSG_FILL_SERIES);
            check!('run, fn_10234(start, end, SERIES, STEP, 0, rec));
            say(MSG_VERIFY_SERIES);
            check!('run, fn_0fed8(start, end, SERIES, STEP, ALL, rec, max));
            if mode != 0 {
                say(MSG_FILL_WALK);
                check!('run, fn_10234(start, end, start, 8, 0, rec));
                say(MSG_VERIFY_WALK);
                check!('run, fn_0fed8(start, end, start, 8, ALL, rec, max));
            }
            0
        };
        fn_2b948(nasid, 0);
        r
    }
}

/// The directory address of `addr`: the node bits kept, the page bits moved down by two.
#[inline(always)]
fn directory_address(addr: u64) -> u64 {
    DIR_SPACE | ((addr >> 2) & 0x3fff_fc00) | (addr & 0xff_0000_0000)
}

/// 0x2be74: tests the directory entries of the memory `[start, end)` through 0x10d78. Returns -1 or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2be74")]
#[unsafe(link_section = ".text.fn_2be74")]
pub unsafe extern "C" fn test_directory_of(wide: u64, start: u64, end: u64, mode: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let last = end.wrapping_sub(0x1000);
        let r = fn_10d78(wide, directory_address(start), directory_address(last) + 0x400, mode, rec, max);
        if r < 0 { -1 } else { 0 }
    }
}

/// 0x47668: tests and clears the destination `[dest, dest + len)` of the PROM's copy to RAM.
/// `name` is the text its progress lines show, `premium` the directory format and `mode` the
/// pattern tests' (2 skips them). Returns 0, or -1 when a test fails.
#[inline(never)]
#[unsafe(export_name = "rb_fn_47668")]
#[unsafe(link_section = ".text.ovf.fn_47668")]
pub unsafe extern "C" fn prepare_destination(name: u64, dest: u64, len: u64, premium: u64, mode: u64) -> i64 {
    unsafe {
        let mut rec = MaybeUninit::<[u64; 15]>::uninit();
        let rec = rec.as_mut_ptr() as u64;
        let nasid = nasid_of(dest);
        let md = MD_BASE + (nasid << 32);
        let config = rd64(md + MD_MEMORY_CONFIG);
        let held = config & CONFIG_TEST_BIT;
        if config & CONFIG_TEST_BIT == 0 {
            wr64(md + MD_MEMORY_CONFIG, config | CONFIG_TEST_BIT);
        }
        let mut dest = dest;
        let mut len = (len + 4095) & !4095;
        if fn_5ac1c() != nasid && dest & 0xffff_ffff == 0 {
            len -= 4096;
            dest += 4096;
        }
        fn_5571c(10);
        fn_569cc(POOL + MSG_SETUP, name, dest, len);
        fn_556d8(10);
        let end = dest + len;
        if mode != MODE_SKIP {
            fn_5571c(10);
            fn_569cc(POOL + MSG_SETUP_TEST_DIR);
            fn_556d8(10);
            if fn_2be74(premium, dest, end, mode, rec, 4) < 0 {
                return -1;
            }
        }
        fn_5571c(10);
        fn_569cc(POOL + MSG_SETUP_FILL_DIR);
        fn_556d8(10);
        fn_4d28c(premium, dest, end);
        if mode != MODE_SKIP {
            fn_5571c(10);
            fn_569cc(POOL + MSG_SETUP_TEST_MEM);
            fn_556d8(10);
            if fn_2ba34(dest, end, mode, rec, 4) < 0 {
                return -1;
            }
        }
        fn_5571c(10);
        fn_569cc(POOL + MSG_SETUP_ZERO);
        fn_556d8(10);
        fn_47364(dest, 0, len);
        if dest >> 56 == 0xa8 {
            fn_03aac();
        }
        if held == 0 {
            wr64(md + MD_MEMORY_CONFIG, config);
        }
        fn_2b948(nasid, 0);
        0
    }
}
