//! memory subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use crate::hw::{cell64, rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// Runs `$call`; a negative result leaves the labelled block with -1.
macro_rules! check {
    ($label:lifetime, $call:expr) => {
        if $call < 0 {
            break $label -1;
        }
    };
}

/// `ld` from SGI's global-pointer table, which holds the addresses and strings the PROM uses.
macro_rules! got {
    ($slot:expr) => {{
        let v: u64;
        unsafe {
            asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot,
                 options(readonly, nostack, preserves_flags))
        };
        v
    }};
}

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

/// `ld` from SGI's global-pointer table, which holds every register address and string base.
macro_rules! got_l2 {
    ($slot:expr) => {{
        let v: u64;
        unsafe {
            asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot,
                 options(readonly, nostack, preserves_flags))
        };
        v
    }};
}

/// A call with one instruction in its delay slot, as SGI writes it: a fault there reports Cause.BD and
/// the call as EPC. `$r12` and `$r13` are the delay instruction's registers. Returns `$v0`.
macro_rules! jal_delay {
    ($target:literal, $delay:literal, $a0:expr, $a1:expr, $r12:expr, $r13:expr) => {{
        let v0: u64;
        asm!(concat!(".set push\n.set noreorder\njal ", $target, "\n", $delay, "\n.set pop"),
            inout("$4") $a0 => _, inout("$5") $a1 => _, inout("$12") $r12 => _, inout("$13") $r13 => _,
            lateout("$2") v0, out("$3") _, out("$6") _, out("$7") _, out("$8") _, out("$9") _, out("$10") _,
            out("$11") _, out("$14") _, out("$15") _, out("$24") _, out("$25") _,
            options(nostack));
        v0
    }};
}

/// The address `$off` above the stack pointer, formed where used so no saved register holds a frame
/// address (that would grow the frame past SGI's).
macro_rules! sp_at {
    ($off:expr) => {{
        let r: u64;
        asm!("daddiu {r}, $sp, {o}", r = out(reg) r, o = const ($off) as i64, options(nomem, nostack, preserves_flags));
        r
    }};
}

/// SGI's code reaches its flash through the mapped window; strings are read in place from there.
const FLASH: u64 = 0xc000_0000_1fc0_0000;

/// Hub window of node 0 for the memory-and-directory registers; the node number goes in bits 39:32.
const MD_BASE: u64 = 0x9200_0000_01a0_0000;

/// Hub window of node 0 for the processor interface; the node number goes in bits 39:32.
const PI_BASE: u64 = 0x9200_0000_0180_0000;

/// Where the PROM's directory pages are reached: uncached, physical `0xc0000000`.
const DIR_WINDOW: u64 = 0x9000_0000_c000_0000;

const STR_BANK_TYPES: u64 = 0x74cc8 + 0x56fa0;

const STR_BANK_TYPE_UNKNOWN: u64 = 0x5dfe8 + 0x4e58;

/// The directory address of a memory address: the node bits kept, the page bits moved down by two
/// into the directory window.
#[inline(always)]
fn directory_of(addr: u64) -> u64 {
    DIR_WINDOW | ((addr & 0xff_0000_0000) | ((addr >> 2) & 0x3fff_fc00))
}

#[inline(always)]
fn nasid_of(addr: u64) -> u64 {
    (addr >> 32) & 0xff
}

/// What the bus-error catcher prints for the address the test was touching.
#[inline(always)]
unsafe fn report_fault(rec: u64, addr: u64) {
    unsafe {
        wr64(PI_MARK, MARK);
        wr64(rec + 8, 0);
        wr64(rec, addr);
        names::read_error_state(nasid_of(addr), rec + 40);
        names::show_link_state(rec, 1, 1);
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
                names::print_fixed_text();
                return true;
            }
            names::poll_link((&raw mut self.deadline as u64)) != 0
        }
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
            if names::poll_link((&raw mut lim.deadline as u64)) != 0 {
                return -1;
            }
        }
        if failed { -1 } else { 0 }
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
            if names::poll_link((&raw mut deadline as u64)) != 0 {
                return -1;
            }
        }
        0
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
                p = scan_alternating(p, limit, cell64(even), cell64(odd), cell64(mask), fault);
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
            if names::poll_link((&raw mut lim.deadline as u64)) != 0 {
                return -1;
            }
        }
        if failed { -1 } else { 0 }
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
            store_alternating(cur, limit, cell64(even), cell64(odd), fault);
            cur += ((len + 31) >> 5) << 5;
            if names::poll_link((&raw mut deadline as u64)) != 0 {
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
const MD_BASE_q: u64 = 0x9200_0000_01a0_0000;

const MD_MEMORY_CONFIG: u64 = 0x18;

/// Bit 29 of `MD_MEMORY_CONFIG`, which the setup routine holds set while it tests.
const CONFIG_TEST_BIT: u64 = 0x2000_0000;

/// The mode that skips the tests.
const MODE_SKIP: u64 = 2;

const TOP: u64 = 1 << 63;

/// Prints a progress line when the PROM's diagnostics are on.
#[inline(always)]
unsafe fn say(msg: u64) {
    unsafe { names::debug_printf(POOL + msg) };
}

/// The directory address of `addr`: the node bits kept, the page bits moved down by two.
#[inline(always)]
fn directory_address(addr: u64) -> u64 {
    DIR_SPACE | ((addr >> 2) & 0x3fff_fc00) | (addr & 0xff_0000_0000)
}

/// PI register the PROM writes `0x11111111` to before it reports a failed access.
const PI_MARK: u64 = 0x9200_0000_0100_0020;

const MARK: u64 = 0x1111_1111;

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
        names::read_error_state(nasid_of(addr), rec + 40);
        names::show_link_state(rec, 1, 0);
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
            "# leasm: swap", "# leasm: cpu {f}",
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
            "# leasm: swap", "# leasm: cpu {f}",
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

/// 34 instructions per 32 bytes. Returns the first bad group (or `limit`). The values are in memory order, so the loop reverses nothing.
#[inline(always)]
unsafe fn scan_alternating(mut p: u64, limit: u64, even: u64, odd: u64, mask: u64, fault: *mut u64) -> u64 {
    unsafe {
        asm!(
            ".set push", ".set noreorder",
            "# leasm: raw",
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

/// 14 instructions per 32 bytes, the values in memory order.
#[inline(always)]
unsafe fn store_alternating(mut p: u64, limit: u64, even: u64, odd: u64, fault: *mut u64) -> u64 {
    unsafe {
        asm!(
            ".set push", ".set noreorder",
            "# leasm: raw",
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

const DIR_SPACE: u64 = 0x9000_0000_c000_0000;

/// A pass over the range checks its deadline once per this many bytes.
const BLOCK: u64 = 0x1_0000;

/// The window of a node's RAM through the cached XKPHYS alias: node number in bits 39:32.
const NODE_RAM: u64 = 0x9600_0000_0000_0000;

const MASK40: u64 = u64::MAX >> 24;

const MSG_BAD_ROOT: u64 = POOL_C + 17096;

const MSG_BAD_KIND: u64 = POOL_C + 17072;

const MSG_NODE_TABLE: u64 = POOL_C + 16984;

const MSG_HEAP_OVERLAP: u64 = POOL_C + 17024;

const POOL_C: u64 = 0xc000_0000_1fc6_dfe8;

const NODE_RAM_v: u64 = 0x9600_0000_0000_0000;

const NODE_IO_FLAG: u64 = 0x1000_0000;

const BAD_ADDR_REG: u64 = 0x9200_0000_0100_0020;

// Entries of the gp table and what the 6.156 image holds in each.
const GOT_POOL_A: i32 = -31024; // flash 0x5dfe8, base of the strings these functions print

const GOT_PI_CPU_NUM: i32 = -30912; // LOCAL + 0x20, which processor reads it

const GOT_MD_WINDOW: i32 = -30808; // 0x9200_0000_01a0_0000, the node's memory-controller window

const GOT_DIR_ATTR: i32 = -30480; // 0x9000_0000_c000_0000, uncached directory space

const GOT_DIR_ENTRY_ATTR: i32 = -30224; // 0x9000_0000_c000_0200, ... the 128-byte entry offset

const GOT_STUCK_PAT_A: i32 = -29768; // 0x8000_ffff_ffff_ffff

const GOT_STUCK_PAT_B: i32 = -29760; // 0x8000_0000_0000_ffff

const GOT_DIR_PATTERN: i32 = -29752; // 0xc000_0000_0006

const GOT_MEM_PATTERN: i32 = -29744; // 0xdaed_baef_daed_baef

const A_BANK_LINE: u64 = 19688;

const A_PREMIUM: u64 = 19712;

const A_STANDARD: u64 = 19720;

const A_MIXED: u64 = 19736;

const A_TREAT_STANDARD: u64 = 19776;

const A_NO_MEMORY: u64 = 19808;

const A_MEM_TOTAL: u64 = 19832;

const A_DIR_START: u64 = 20528;

const A_CLEAR_ERR_FAIL: u64 = 20568;

const A_DIR_NOW: u64 = 20608;

const A_DIR_FAULT: u64 = 20640;

const A_CAUSE: u64 = 20712;

const A_DIRTEST_TAG: u64 = 20736;

const A_CAUGHT: u64 = 20744;

const A_DIR_LO_1: u64 = 20768;

const A_STUCK_1: u64 = 20824;

const A_DIR_HI_1: u64 = 20840;

const A_DIR_LO_0: u64 = 20896;

const A_STUCK_0: u64 = 20952;

const A_DIR_HI_0: u64 = 20968;

const A_MEM_NOW: u64 = 21024;

const A_MEM_1: u64 = 21048;

const A_MEMTEST_TAG: u64 = 21104;

const A_MEM_0: u64 = 21112;

const MD_MEMORY_CONFIG_l2: u64 = 24; // offset in the memory-controller window

const MD_DIR_TEST_WINDOW: u64 = 144; // 16 selector words at +144 and +152

const MD_REFRESH: u64 = 32;

const MD_REFRESH_CTL: u64 = 160;



/// 0x3af0: `(src, bytes)`: reads doublewords from `src` while `bytes` is nonzero, 8 bytes at a time. v0 is left at the last one read.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03af0")]
#[unsafe(link_section = ".text.fn_03af0")]
pub unsafe extern "C" fn read_dwords() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "L03af0_3af0:",
        "beq $5,$0,L03af0_3b08",
        "sll $0,$0,0x0",
        "ld $2,0($4)",
        "daddiu $4,$4,8",
        "beq $0,$0,L03af0_3af0",
        "daddiu $5,$5,-8",
        "L03af0_3b08:",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

// 0x055d0: fill a0 up to a1 in 1 KiB blocks: 512 bytes of register 8, then 512 of the pair a2, a3. The
// end is tested once per block.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_055d0")]
#[unsafe(link_section = ".text.fn_055d0")]
pub unsafe extern "C" fn fill_blocks(start: u64, end: u64, odd: u64, even: u64, plain: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "4:",
        "sltu $at, $a0, $a1",
        "beqz $at, 3f",
        "nop",
        "li $v0, 64", // 64 / 4 passes of four doublewords
        "1:",
        "sd $8, 0($a0)",
        "sd $8, 8($a0)",
        "sd $8, 16($a0)",
        "sd $8, 24($a0)",
        "addi $v0, $v0, -4",
        "daddiu $a0, $a0, 32",
        "bnez $v0, 1b",
        "nop",
        "li $v0, 32", // 32 / 2 passes of the alternating pair twice
        "2:",
        "sd $a2, 0($a0)",
        "sd $a3, 8($a0)",
        "sd $a2, 16($a0)",
        "sd $a3, 24($a0)",
        "addi $v0, $v0, -2",
        "daddiu $a0, $a0, 32",
        "bnez $v0, 2b",
        "nop",
        "b 4b",
        "nop",
        "3:",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x5634: `(p, end, v)`: while `p` is below `end` (unsigned), stores the low word of `v` at +0, +8, +16 and +24 of `p` and steps `p` by 32.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_05634")]
#[unsafe(link_section = ".text.fn_05634")]
pub unsafe extern "C" fn fill_words() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "sltu $at, $a0, $a1",
        "beq $at, $zero, 2f",
        "nop",
        "1:",
        "sw $a2, 0($a0)",
        "sw $a2, 8($a0)",
        "sw $a2, 16($a0)",
        "sw $a2, 24($a0)",
        "daddiu $a0, $a0, 32",
        "sltu $at, $a0, $a1",
        "bne $at, $zero, 1b",
        "nop",
        "2:",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

// 0x05668: copy a2 bytes (rounded up to 64) from a0 to a1, eight loads then eight stores per 64 bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_05668")]
#[unsafe(link_section = ".text.fn_05668")]
pub unsafe extern "C" fn copy_blocks(src: *const u8, dst: *mut u8, len: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "# leasm: raw", // a copy keeps the order of what it moves
        "beqz $a2, 2f",
        "nop",
        "daddiu $a2, $a2, 63",
        "li $at, -64",
        "and $a2, $a2, $at",
        "1:",
        "ld $t4, 0($a0)",
        "daddiu $a2, $a2, -64",
        "ld $t5, 8($a0)",
        "daddiu $a0, $a0, 64",
        "ld $t6, -48($a0)",
        "daddiu $a1, $a1, 64",
        "ld $t7, -40($a0)",
        "ld $8, -32($a0)",
        "ld $9, -24($a0)",
        "ld $10, -16($a0)",
        "ld $11, -8($a0)",
        "sd $t4, -64($a1)",
        "sd $t5, -56($a1)",
        "sd $t6, -48($a1)",
        "sd $t7, -40($a1)",
        "sd $8, -32($a1)",
        "sd $9, -24($a1)",
        "sd $10, -16($a1)",
        "bnez $a2, 1b",
        "sd $11, -8($a1)",
        "2:",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

// 0x056e0: compare a0 with a1 (a2 bytes, rounded up to 64); 0 when equal. SGI's loop compares only the
// first 32 bytes; on a difference there it fills the report at a3 (spec) and returns -1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_056e0")]
#[unsafe(link_section = ".text.fn_056e0")]
pub unsafe extern "C" fn compare_blocks(a: *const u8, b: *const u8, len: u64, report: *mut u64) -> i64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "beqz $a2, 7f",
        "nop",
        "daddiu $a2, $a2, 63",
        "li $at, -64",
        "and $a2, $a2, $at",
        "1:",
        "ld $t4, 0($a0)",
        "ld $t5, 8($a0)",
        "ld $t6, 16($a0)",
        "ld $t7, 24($a0)",
        "ld $8, 0($a1)",
        "ld $9, 8($a1)",
        "ld $10, 16($a1)",
        "ld $11, 24($a1)",
        "beq $t4, $8, 2f", // equal: test the next doubleword
        "nop",
        "move $t4, $t4", // no-op: the differing pair is already in t4 and $8 (kept to match SGI's bytes)
        "li $v0, 0",
        "b 8f",
        "move $8, $8", // no-op, as above
        "2:",
        "beq $t5, $9, 3f",
        "nop",
        "move $t4, $t5",
        "li $v0, 8",
        "b 8f",
        "move $8, $9",
        "3:",
        "beq $t6, $10, 4f",
        "nop",
        "move $t4, $t6",
        "li $v0, 16",
        "b 8f",
        "move $8, $10",
        "4:",
        "beq $t7, $11, 5f",
        "nop",
        "move $t4, $t7",
        "li $v0, 24",
        "b 8f",
        "move $8, $11",
        "5:",
        "daddiu $a2, $a2, -32",
        "daddiu $a0, $a0, 32",
        "bnez $a2, 5b",
        "daddiu $a1, $a1, 32",
        "7:",
        "jr $ra",
        "li $v0, 0",
        "8:", // mismatch at doubleword v0 of this 32-byte step: build the report
        "daddu $a1, $a1, $v0",
        "lui $at, 0x9200",
        "ld $v0, 0($a1)",
        "dsll $at, $at, 16",
        "sd $a1, 0($a3)",
        "ori $at, $at, 0x120",
        "sd $t4, 16($a3)",
        "dsll $at, $at, 16",
        "sd $v0, 32($a3)",
        "li $v0, -1",
        "ori $at, $at, 0x78",
        "sd $8, 24($a3)",
        "sd $v0, 8($a3)",
        "ld $v0, 0($at)",
        "lui $at, 0x9200",
        "dsll $at, $at, 16",
        "sd $v0, 40($a3)",
        "ori $at, $at, 0x120",
        "dsll $at, $at, 16",
        "ori $at, $at, 0x58",
        "ld $v0, 0($at)",
        "sd $v0, 48($a3)",
        "jr $ra",
        "li $v0, -1",
        ".set pop",
    )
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
        let result = if names::set_handler(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            verify_series_body(cp.add(FAULT), &mut lim, start, end, pat, step, mask, rec)
        };
        names::set_handler_plain(rd64(cp.add(SAVED) as u64));
        result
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
        let result = if names::set_handler(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            fill_series_body(cp.add(FAULT), start, end, pat, step, bits)
        };
        names::set_handler_plain(rd64(cp.add(SAVED) as u64));
        result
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
        let result = if names::set_handler(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            verify_alternating_body(cp.add(FAULT), &mut lim, start, end, even, odd, mask, rec)
        };
        names::set_handler_plain(rd64(cp.add(SAVED) as u64));
        result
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
        let result = if names::set_handler(cp as u64, cp.add(SAVED) as u64) != 0 {
            report_fault(rec, core::ptr::read_volatile(cp.add(FAULT)));
            -1
        } else {
            fill_alternating_body(cp.add(FAULT), start, end, even | bits, odd | bits)
        };
        names::set_handler_plain(rd64(cp.add(SAVED) as u64));
        result
    }
}

/// Test 0x10a34: `(lo, hi, p1, p2, mask, rep, max)`: writes `p1` then `p2` to each doubleword of `lo..hi`, in 64 KiB steps, and reads each
/// back. A difference under `mask` fills the report at `rep` (address +0, mask +8, expected +16, read +24, re-read +32), calls 0x2b948 and 0x2b050, and
/// counts; `max` errors or a 0x4d61c interrupt end it with -1, and so does a fault under the catcher. Gives 0 when the whole range reads back.
#[inline(never)]
#[unsafe(export_name = "rb_fn_10a34")]
#[unsafe(link_section = ".text.ovf.fn_10a34")]
pub unsafe extern "C" fn ram_pattern_test(lo: u64, hi: u64, p1: u64, p2: u64, mask: u64, rep: u64, max: u64) -> u64 {
    unsafe {
        let mut jb = MaybeUninit::<[u64; 13]>::uninit();
        let mut old = MaybeUninit::<[u64; 2]>::uninit();
        let mut state = 0u64;
        let mut count = 0i32;
        let old_p = old.as_mut_ptr() as u64;
        if names::set_handler(jb.as_mut_ptr() as u64, old_p) != 0 {
            wr64(BAD_ADDR_REG, 0x1111_1111);
            let at = rd64(old_p + 8);
            wr64(rep + 8, 0);
            wr64(rep, at);
            names::read_error_state((at >> 32) & 0xff, rep + 40);
            names::show_link_state(rep, 1, 1);
            names::set_handler_plain(rd64(old_p));
            return u64::MAX;
        }
        let mut cur = lo;
        let mut ret = 0u64;
        if lo < hi {
            'outer: loop {
                let step = cur + 0x1_0000;
                let end = if step < hi { step } else { hi };
                if cur < end {
                    let mut a = cur;
                    loop {
                        for pat in [p1, p2] {
                            wr64(a, pat);
                            let got = rd64(a);
                            if (pat ^ got) & mask != 0 {
                                wr64(rep + 32, rd64(a));
                                wr64(BAD_ADDR_REG, 0x1111_1111);
                                wr64(rep + 24, got);
                                wr64(rep + 16, pat);
                                wr64(rep + 8, mask);
                                wr64(rep, a);
                                names::read_error_state((a >> 32) & 0xff, rep + 40);
                                names::show_link_state(rep, 1, 0);
                                count = count.wrapping_add(1);
                                if count as i64 >= max as i64 {
                                    names::print_fixed_text();
                                    ret = u64::MAX;
                                    break 'outer;
                                }
                                if names::poll_link(&mut state as *mut u64 as u64) != 0 {
                                    ret = u64::MAX;
                                    break 'outer;
                                }
                            }
                        }
                        a += 8;
                        if a >= end {
                            cur = a;
                            break;
                        }
                    }
                }
                if names::poll_link(&mut state as *mut u64 as u64) != 0 {
                    ret = u64::MAX;
                    break;
                }
                if cur >= hi {
                    break;
                }
            }
        }
        names::set_handler_plain(rd64(old_p));
        ret
    }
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
            names::read_error_state(nasid, 0);
            return 0;
        }
        names::read_error_state(nasid, 0);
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
                check!('run, names::ram_pattern_test(start, end, P_A, P_B, mask, rec, max));
            }
            say(MSG_FILL_ALT);
            check!('run, names::fill_alternating(start, end, P_A, P_B, TOP, rec));
            say(MSG_VERIFY_ALT);
            check!('run, names::verify_alternating(start, end, P_5, P_B, mask, rec, max));
            say(MSG_FILL_ALT_SWAPPED);
            check!('run, names::fill_alternating(start, end, P_B, P_A, TOP, rec));
            say(MSG_VERIFY_ALT_SWAPPED);
            check!('run, names::verify_alternating(start, end, P_B, P_5, mask, rec, max));
            if mode != 0 {
                say(MSG_FILL_ALT_2);
                check!('run, names::fill_alternating(start, end, C3, BC, TOP, rec));
                say(MSG_VERIFY_ALT_2);
                check!('run, names::verify_alternating(start, end, C3, T3, mask, rec, max));
                say(MSG_FILL_ALT_2_SWAPPED);
                check!('run, names::fill_alternating(start, end, BC, C3, TOP, rec));
                say(MSG_VERIFY_ALT_2_SWAPPED);
                check!('run, names::verify_alternating(start, end, T3, C3, mask, rec, max));
            }
            say(MSG_FILL_SERIES);
            check!('run, names::fill_series(start, end, SERIES, STEP, TOP, rec));
            say(MSG_VERIFY_SERIES);
            check!('run, names::verify_series(start, end, SERIES, STEP, mask, rec, max));
            if mode != 0 {
                say(MSG_FILL_WALK);
                check!('run, names::fill_series(start, end, start, 8, TOP, rec));
                say(MSG_VERIFY_WALK);
                check!('run, names::verify_series(start, end, start, 8, mask, rec, max));
            }
            0
        };
        names::read_error_state(nasid, 0);
        r
    }
}

/// 0x1ff64: the PROM's bump allocator over the node's first 2 MB: adds `size` to the cursor and gives the address where the old
/// cursor points; a cursor past 2 MB prints a line and carries on.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ff64")]
#[unsafe(link_section = ".text.ovf.fn_1ff64")]
pub unsafe extern "C" fn bump_alloc(size: u64) -> u64 {
    unsafe {
        let cell = g!(-32608) + 28744;
        let mut end = size.wrapping_add(rd64(cell));
        if 0x20_0000 < end {
            names::console_printf(g!(-32624) + 30432);
            end = size.wrapping_add(rd64(g!(-32608) + 28744));
        }
        let base = g!(-30680);
        let r = end.wrapping_sub(size).wrapping_add(base);
        wr64(g!(-32608) + 28744, end);
        r
    }
}

/// 0x2812c: `(addr, flag)`: with bit 28 of the node's register at +24 of the PROM's base (gp-30808) set from `flag` and bit 29 set, and bits 5:0 of its
/// register at +1168 of gp-30856's block cleared, clears 4 KiB at `addr` and at `addr`+64 MiB (0x4d28c on each first), writes 0x55 to the first and 0xaa
/// to the second and gives 1 when the first no longer reads 0x55. Puts both registers back and calls 0x2b948 on the node.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2812c")]
#[unsafe(link_section = ".text.fn_2812c")]
pub unsafe extern "C" fn alias_test(addr: u64, flag: u64) -> u64 {
    unsafe {
        let node = (addr >> 32) & 0xff;
        let a = g!(-30808) + (node << 32) + 24;
        let b = g!(-30856) + (node << 32) + 1168;
        let old_a = rd64(a);
        let old_b = rd64(b);
        let v = if flag == 0 { old_a & !0x1000_0000 } else { old_a | 0x1000_0000 };
        wr64(a, v | 0x2000_0000);
        wr64(b, old_b & !63);
        names::fill_directory(flag, addr, addr + 4096);
        let far = addr + 0x400_0000;
        names::fill_directory(flag, far, addr + 0x400_1000);
        names::memset(addr, 0, 4096);
        names::memset(far, 0, 4096);
        wr64(addr, 0x55);
        wr64(far, 0xaa);
        let r = (rd64(addr) != 0x55) as u64;
        names::read_error_state(node, 0);
        wr64(a, old_a);
        wr64(b, old_b);
        r
    }
}

/// 0x2826c: pattern pair through two directory words; 1 when the first reads back wrong. Assembly:
/// it runs after the Hub counter starts, so it must take SGI's instruction count.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2826c")]
#[unsafe(link_section = ".text.fn_2826c")]
pub unsafe extern "C" fn probe_pair(_first: u64, _second: u64) -> u64 {
    naked_asm!(
        ".set push\n .set noreorder",
        "ld $3, -0x7728($gp)", // 0x800000000000aaaa
        "ld $6, -0x7730($gp)", // 0x8000000000005555
        "sd $6, 0($4)",
        "sd $3, 0($5)",
        "ld $2, 0($4)",
        "andi $2, $2, 0xffff",
        "xori $2, $2, 0x5555",
        "jr $31",
        "sltu $2, $0, $2",
        ".set pop",
    )
}

/// 0x28290: directory-entry probe: 1, 0 or -1 by what reads back. Assembly, for the instruction count.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_28290")]
#[unsafe(link_section = ".text.fn_28290")]
pub unsafe extern "C" fn probe_directory_bits(_p: u64) -> i64 {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "ld $3, -0x7720($gp)", // 0xd555555555555555
        "li $2, -1",
        "sd $3, 0($4)",
        "dsll32 $2, $2, 31", // 0x8000000000000000
        "sd $2, 8($4)",
        "li $1, -1",
        "ld $7, 0($4)",
        "ld $2, -0x7718($gp)", // 0x555555555555
        "dsrl $1, $1, 16", // 0x0000ffffffffffff
        "and $1, $7, $1",
        "andi $4, $7, 0xffff",
        "xori $4, $4, 0x5555",
        "bne $1, $2, 1f",
        "sltiu $4, $4, 1",
        "jr $31",
        "li $2, 1",
        "1: li $2, -1",
        "movn $2, $0, $4",
        "jr $31",
        "nop",
        ".set pop",
    )
}

/// 0x282e0: the five-character name of a memory-bank type (0 to 10), or the "unknown" text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_282e0")]
#[unsafe(link_section = ".text.fn_282e0")]
pub unsafe extern "C" fn bank_type_name(kind: i64) -> u64 {
    if (0..11).contains(&kind) {
        FLASH + STR_BANK_TYPES + 5 * kind as u64
    } else {
        FLASH + STR_BANK_TYPE_UNKNOWN
    }
}

/// 0x28320: 1 when the bank aliases the 32 MB above it: 0x55 written at `bank` no longer reads
/// back after 0xaa goes to `bank + 0x2000000`. Both Hub registers it changes are restored.
#[inline(never)]
#[unsafe(export_name = "rb_fn_28320")]
#[unsafe(link_section = ".text.ovf.fn_28320")]
pub unsafe extern "C" fn bank_aliases(bank: u64, premium: u64) -> u64 {
    unsafe {
        let nasid = (bank >> 32) & 0xff;
        let node = nasid << 32;
        let md = node.wrapping_add(MD_BASE);
        let pi = node.wrapping_add(PI_BASE);
        let config = rd64(md + 0x18);
        let pi490 = rd64(pi + 0x490);
        let cfg = if premium == 0 { config & !0x1000_0000 } else { config | 0x1000_0000 };
        wr64(md + 0x18, cfg | 0x2000_0000);
        wr64(pi + 0x490, pi490 & !0x3f);
        names::fill_directory(premium, bank, bank + 0x1000);
        let far = bank + 0x200_0000;
        names::fill_directory(premium, far, far + 0x1000);
        names::memset(bank, 0, 0x1000);
        names::memset(far, 0, 0x1000);
        wr64(bank, 0x55);
        wr64(far, 0xaa);
        let aliased = (rd64(bank) != 0x55) as u64;
        names::read_error_state(nasid, 0);
        wr64(md + 0x18, config);
        wr64(pi + 0x490, pi490);
        aliased
    }
}

/// 0x28460: the size class of the bank at `bank`, by probing directory entries at 0x200000 << n
/// for n from 7 down to 3; 0 when the first probe fails, 2 when no n passes. Spec has the rules.
#[inline(never)]
#[unsafe(export_name = "rb_fn_28460")]
#[unsafe(link_section = ".text.fn_28460")]
pub unsafe extern "C" fn probe_bank_class(bank: u64, flag: *mut u32) -> u64 {
    unsafe {
        let first = directory_of(bank);
        let code = names::probe_directory_bits(first);
        wr32(flag as u64, code as u32);
        if code < 0 {
            return 0;
        }
        let mut n = 7u64;
        for _ in 0..5 {
            let second = directory_of(bank + (0x20_0000u64 << n));
            if names::probe_pair(first, second) == 0 && names::probe_directory_bits(second) == rd32(flag as u64) as i32 as i64 {
                if n != 7 {
                    return n;
                }
                return if names::alias_test(bank) == 1 { 6 } else { 7 };
            }
            n -= 1;
        }
        2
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
            names::read_error_state(nasid, 0);
            return 0;
        }
        names::read_error_state(nasid, 0);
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
                check!('run, names::ram_pattern_test(start, end, P_A, P_B, ALL, rec, max));
            }
            say(MSG_FILL_ALT);
            check!('run, names::fill_alternating(start, end, P_5, P_B, 0, rec));
            say(MSG_VERIFY_ALT);
            check!('run, names::verify_alternating(start, end, P_5, P_B, ALL, rec, max));
            say(MSG_FILL_ALT_SWAPPED);
            check!('run, names::fill_alternating(start, end, P_B, P_5, 0, rec));
            say(MSG_VERIFY_ALT_SWAPPED);
            check!('run, names::verify_alternating(start, end, P_B, P_5, ALL, rec, max));
            if mode != 0 {
                say(MSG_FILL_ALT_2);
                check!('run, names::fill_alternating(start, end, C3, T3, 0, rec));
                say(MSG_VERIFY_ALT_2);
                check!('run, names::verify_alternating(start, end, C3, T3, ALL, rec, max));
                say(MSG_FILL_ALT_2_SWAPPED);
                check!('run, names::fill_alternating(start, end, T3, C3, 0, rec));
                say(MSG_VERIFY_ALT_2_SWAPPED);
                check!('run, names::verify_alternating(start, end, T3, C3, ALL, rec, max));
            }
            say(MSG_FILL_SERIES);
            check!('run, names::fill_series(start, end, SERIES, STEP, 0, rec));
            say(MSG_VERIFY_SERIES);
            check!('run, names::verify_series(start, end, SERIES, STEP, ALL, rec, max));
            if mode != 0 {
                say(MSG_FILL_WALK);
                check!('run, names::fill_series(start, end, start, 8, 0, rec));
                say(MSG_VERIFY_WALK);
                check!('run, names::verify_series(start, end, start, 8, ALL, rec, max));
            }
            0
        };
        names::read_error_state(nasid, 0);
        r
    }
}

/// 0x2be74: tests the directory entries of the memory `[start, end)` through 0x10d78. Returns -1 or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2be74")]
#[unsafe(link_section = ".text.fn_2be74")]
pub unsafe extern "C" fn test_directory_of(wide: u64, start: u64, end: u64, mode: u64, rec: u64, max: i64) -> i64 {
    unsafe {
        let last = end.wrapping_sub(0x1000);
        let r = names::test_directory(wide, directory_address(start), directory_address(last) + 0x400, mode, rec, max);
        if r < 0 { -1 } else { 0 }
    }
}

/// 0x39f0c: bump allocator in the node's directory memory. Reads two limits from the node's window,
/// takes the word at their sum less 0xbf9 (rounded down to 8) plus 0x10, masked to 40 bits; adds `len`
/// plus 7 to it, rounds down to 8, adds 0x10 and stores the result there. Returns the address.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39f0c")]
#[unsafe(link_section = ".text.ovf.fn_39f0c")]
pub unsafe extern "C" fn directory_bump(nasid: u64, len: u64) -> u64 {
    unsafe {
        let node = nasid << 32;
        let win = (0x9600_0000_0000_0000u64).wrapping_add(node) | 0x2000;
        let end = rd64(win + 0x48).wrapping_add(rd64(win + 0x58)).wrapping_sub(0xbf9) & !7;
        let at = 0x9600_0000_0000_0000u64 | (node.wrapping_add(end).wrapping_add(0x10) & 0xff_ffff_ffff);
        let next = ((rd32(at).wrapping_add(len as u32) as i32 as i64 + 7) as u64 & !7) as u32;
        wr32(at, next.wrapping_add(0x10));
        at
    }
}

/// 0x3e8f4: zeroes `count * 1024` bytes at `base`; nothing when the count of doublewords is not positive.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e8f4")]
#[unsafe(link_section = ".text.ovf.fn_3e8f4")]
pub unsafe extern "C" fn clear_blocks(base: u64, count: u64) {
    unsafe {
        let words = ((count as u32) << 7) as i32 as i64;
        if words > 0 {
            let end = base.wrapping_add((words as u64) << 3);
            let mut p = base;
            while p != end {
                wr64(p, 0);
                p += 8;
            }
        }
    }
}

/// 0x40510: asks the node's allocator (0x39f0c) for `len` bytes when the allocator word plus `len` is below the
/// end of the node's memory. Returns the allocator word as it was before, or 0 when the request does not fit
/// (the allocator's own result is not used).
#[inline(never)]
#[unsafe(export_name = "rb_fn_40510")]
#[unsafe(link_section = ".text.ovf.fn_40510")]
pub unsafe extern "C" fn node_alloc_checked(nasid: u64, len: u64) -> u64 {
    unsafe {
        let nodebits = nasid << 32;
        let page = NODE_RAM.wrapping_add(nodebits) | 0x2000;
        let end = rd64(page + 72).wrapping_add(rd64(page + 88));
        let cell = NODE_RAM | (nodebits.wrapping_add(end.wrapping_sub(3065) & !7).wrapping_add(16) & MASK40);
        let used = rd32(cell) as i32;
        if (used.wrapping_add(len as i32) as i64 as u64) < end {
            names::directory_bump(nasid, len);
            used as i64 as u64
        } else {
            0
        }
    }
}

/// 0x41b8c: takes `size` bytes (rounded up to 8, and 16 for a header) from heap `kind` (0 to 3) of the
/// node `nasid` (-1: the running one). The node's table is found through the word at +0x2048 of its RAM
/// window and starts with the magic 0xbeedbabe; each heap has a limit at +4 and a next-free offset at +8
/// of a 12-byte descriptor. Returns the offset the block starts at, -1 when it does not fit, the kind is
/// unknown or the magic is wrong (that also prints the node).
#[inline(never)]
#[unsafe(export_name = "rb_fn_41b8c")]
#[unsafe(link_section = ".text.ovf.fn_41b8c")]
pub unsafe extern "C" fn heap_alloc(nasid: u64, kind: u64, size: u64) -> i64 {
    unsafe {
        let node = if nasid == !0 { (names::node_number_5ac1c() << 48) as i64 >> 48 } else { nasid as i64 } as u64;
        let nodebits = node << 32;
        let window = NODE_RAM.wrapping_add(nodebits);
        let root = window | (rd64(window | 0x2000 | 72) & MASK40);
        let magic = rd64(root);
        if magic != 0xbeed_babe {
            names::console_printf(MSG_BAD_ROOT, magic, node);
            return -1;
        }
        let table = (rd32(root + 12) as i32 as i64 as u64).wrapping_add(root);
        let desc = match kind {
            0 | 1 | 2 => table + 12 * kind,
            3 => {
                let off = (rd32(table + 16) as i32).wrapping_add(7) & !7;
                NODE_RAM | ((nodebits.wrapping_add(off as i64 as u64).wrapping_add(16)) & MASK40)
            }
            _ => return -1,
        };
        let rounded = (size as i32).wrapping_add(7) & !7;
        let next = rd32(desc + 8) as i32 as i64;
        let limit = rd32(desc + 4) as i32 as i64;
        let want = (rounded.wrapping_add(16) as u32) as i64;
        if !(next.wrapping_add(want) < limit) {
            return -1;
        }
        wr32(desc + 8, (next as i32).wrapping_add(rounded).wrapping_add(16) as u32);
        next
    }
}

/// 0x46360: the size of heap `kind`: 2112 (0), 25344 (1) or 17160 (2); anything else prints the kind and gives -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46360")]
#[unsafe(link_section = ".text.ovf.fn_46360")]
pub unsafe extern "C" fn heap_size(kind: u64) -> i64 {
    unsafe {
        // A table lookup would put a data table in the image; the PROM has none here.
        if kind == 0 {
            return core::hint::black_box(2112);
        }
        if kind == 1 {
            return core::hint::black_box(25344);
        }
        if kind == 2 {
            return core::hint::black_box(17160);
        }
        names::console_printf(MSG_BAD_KIND, kind);
        -1
    }
}

/// 0x46494: sets up the node's heaps (-1: the running node): prints the node's table and clears it (0x4667c),
/// starts the table (0x463d0), gives each of the three heaps its size (0x46360) one after another from the
/// word at +120 of the node's page, printing a heap that would pass the end of memory less 3072, then moves
/// the first heap's limit to its midpoint and places the heap 3 descriptor there.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46494")]
#[unsafe(link_section = ".text.ovf.fn_46494")]
pub unsafe extern "C" fn init_node_heaps(nasid: u64) {
    unsafe {
        let node = if nasid == !0 { (names::node_number_5ac1c() << 48) as i64 >> 48 as i64 } else { nasid as i64 } as u64;
        let nodebits = node << 32;
        let window = NODE_RAM.wrapping_add(nodebits);
        let page = window | 0x2000;
        let root = window | (rd64(page + 72) & MASK40);
        let root_len = rd32(page + 92) as i32;
        names::debug_printf(MSG_NODE_TABLE, node, root, root_len as i64 as u64);
        names::bzero(root, root_len as i64 as u64);
        names::start_node_table(node);
        let base = rd64(page + 72);
        let mut start = base.wrapping_add(120) as u32 as i32;
        let table = (rd32((window | (base & MASK40)) + 12) as i32 as i64 as u64).wrapping_add(window | (base & MASK40));
        let mut d = table;
        for kind in 0..3u64 {
            wr32(d, start as u32);
            wr32(d + 8, start as u32);
            let size = names::heap_size(kind);
            let limit = rd64(page + 88);
            let first = rd32(d) as i32;
            let size = if size < 0 { 0 } else { size };
            let end = (size as i32).wrapping_add(first);
            let space = rd64(page + 72).wrapping_add(limit).wrapping_sub(3072);
            if space < end as i64 as u64 {
                names::console_printf(MSG_HEAP_OVERLAP, kind, size as u64);
                wr32(d + 4, rd32(d));
            } else {
                start = (size as u64).wrapping_add(start as i64 as u64) as u32 as i32;
                wr32(d + 4, end as u32);
            }
            d += 12;
        }
        let lo = rd32(table + 12) as i32;
        let hi = rd32(table + 16) as i32;
        let mid = lo.wrapping_add(hi.wrapping_sub(lo) / 2);
        wr32(table + 16, mid as u32);
        let v1 = (mid.wrapping_add(7) & !7) as i64 as u64;
        let q = NODE_RAM | (v1.wrapping_add(nodebits).wrapping_add(16) & MASK40);
        let v = (v1 as u32).wrapping_add(144);
        wr32(q, v);
        wr32(q + 8, v);
        wr32(q + 4, (rd32(table + 24) as i32).wrapping_sub(16) as u32);
    }
}

/// 0x46790: `(nasid, list)`: settles the memory-disable variables for the node. For each bank digit '0' to '7' that `list` names, the
/// size and reason strings (`DisableMemSz`, `MemDisReason`, eight characters each) take the bank's size code and a reason ('1' for a
/// size code other than zero, '4' for code 6 on a 180 or 195 MHz node); the mask (`DisableMemMask`) is checked against `list` and
/// the three variables are written back, or removed when `list` is empty. A Hub register field above 1 sets `SwapBank`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46790")]
#[unsafe(link_section = ".text.fn_46790")]
pub unsafe extern "C" fn memory_disable_list(nasid: u64, list: u64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 8]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let pool = g!(-31104);
        let size = sp;
        let reason = sp + 16;
        let codes = sp + 32;
        let mask = sp + 40;
        let name_size = pool + 11800;
        let name_reason = pool + 11832;
        let name_mask = pool + 1472;
        names::env_lookup(nasid, name_size, size, pool + 11816, 0);
        names::env_lookup(nasid, name_reason, reason, pool + 11816, 0);
        wr8(sp + 24, 0);
        wr8(sp + 8, 0);
        names::read_bank_size_fields(nasid, codes);
        let swap = (rd64(k!(0x9200_0000_01a0_0000) + (nasid << 32) + 24) >> 32) & 3;
        names::env_lookup(nasid, name_mask, mask, 0, 0);
        let mhz = (rd64(k!(0x9000_0000_3000_0000) + (nasid << 32) + 112) / 1_000_000) as u32 as i32 as i64;
        let mut i = 0u64;
        while i < 8 {
            let c = 48 + i;
            if names::find_char(list, c) == 0 {
                wr8(reason + i, 48);
                wr8(size + i, 48);
            } else {
                let named = names::find_char(mask, c);
                let code = rd8(codes + i);
                if named == 0 {
                    wr8(size + i, code.wrapping_add(48));
                }
                if code != 0 && (4u32 << (code & 31)) == 256 && (mhz == 180 || mhz == 195) {
                    wr8(reason + i, 52);
                } else if rd8(reason + i) == 48 {
                    wr8(reason + i, 49);
                }
            }
            i += 1;
        }
        let ret;
        if names::string_length(list) != 0 {
            let bad = names::letters_differ(list, mask);
            let mut r = rd32(sp + 56) as i32 as i64;
            if bad != 0 {
                r = (names::change_disable_setting(nasid, name_mask, list, names::error_code_text(43), 0, 0) as i64);
            }
            names::set_variable(nasid, name_size, size, 0);
            names::set_variable(nasid, name_reason, reason, 0);
            ret = r;
        } else {
            names::unset_variable(nasid, name_mask, 0);
            names::unset_variable(nasid, name_size, 0);
            names::unset_variable(nasid, name_reason, 0);
            ret = rd32(sp + 56) as i32 as i64;
        }
        if swap >= 2 {
            names::format_string(size, pool + 368, swap);
            names::set_variable(nasid, pool + 11848, size, 0);
        }
        ret
    }
}

/// 0x46a90: swaps the 3-bit fields of each 6-bit group of the low 24 bits unless bits 33:32 are 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46a90")]
#[unsafe(link_section = ".text.fn_46a90")]
pub unsafe extern "C" fn swap_size_fields(v: u64) -> u64 {
    if (v >> 32) & 3 == 0 {
        return v;
    }
    let mut v = v;
    let mut hi = 3u32;
    let mut lo = 0u32;
    for _ in 0..4 {
        let m_hi = 7u64 << hi;
        let m_lo = 7u64 << lo;
        let moved_down = (v & m_hi) >> hi;
        let moved_up = ((v & m_lo) >> lo) << hi;
        v = (v & !m_lo & !m_hi) | moved_up | (moved_down << lo);
        hi += 6;
        lo += 6;
    }
    v
}

/// 0x475d0: the node's memory size from the registers in its page (+408 and +396): `*size` gets the word at +396
/// rounded to half of the power of two that the bit length of the doubleword at +408 shifted right 13 selects, and
/// `*shift` that bit length (less one when the word was rounded).
#[inline(never)]
#[unsafe(export_name = "rb_fn_475d0")]
#[unsafe(link_section = ".text.ovf.fn_475d0")]
pub unsafe extern "C" fn node_memory_shape(nasid: u64, size: u64, shift: u64) {
    unsafe {
        let page = NODE_RAM.wrapping_add(nasid << 32) | 0x2000;
        let mut t1 = rd64(page + 408) >> 13;
        let mut t2 = rd32(page + 396);
        let mut bits: u32 = 0;
        if t1 != 0 {
            loop {
                t1 >>= 1;
                bits += 1;
                if t1 == 0 {
                    break;
                }
            }
        }
        let mut t0 = bits;
        if bits == 0 {
            if t2 != 0 {
                t2 = 0;
            }
        } else {
            let a3 = 4096u32 << ((bits - 1) & 31);
            if t2 & a3.wrapping_sub(1) != 0 {
                let half = a3 >> 1;
                t2 = t2.wrapping_add(half).wrapping_sub(1) & !half.wrapping_sub(1);
                t0 = bits - 1;
            }
        }
        wr32(size, t2);
        wr32(shift, t0);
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
        let md = MD_BASE_q + (nasid << 32);
        let config = rd64(md + MD_MEMORY_CONFIG);
        let held = config & CONFIG_TEST_BIT;
        if config & CONFIG_TEST_BIT == 0 {
            wr64(md + MD_MEMORY_CONFIG, config | CONFIG_TEST_BIT);
        }
        let mut dest = dest;
        let mut len = (len + 4095) & !4095;
        if names::node_number_5ac1c() != nasid && dest & 0xffff_ffff == 0 {
            len -= 4096;
            dest += 4096;
        }
        names::lock_bit(10);
        names::debug_printf(POOL + MSG_SETUP, name, dest, len);
        names::clear_perf_cnt0_bit(10);
        let end = dest + len;
        if mode != MODE_SKIP {
            names::lock_bit(10);
            names::debug_printf(POOL + MSG_SETUP_TEST_DIR);
            names::clear_perf_cnt0_bit(10);
            if names::test_directory_of(premium, dest, end, mode, rec, 4) < 0 {
                return -1;
            }
        }
        names::lock_bit(10);
        names::debug_printf(POOL + MSG_SETUP_FILL_DIR);
        names::clear_perf_cnt0_bit(10);
        names::fill_directory(premium, dest, end);
        if mode != MODE_SKIP {
            names::lock_bit(10);
            names::debug_printf(POOL + MSG_SETUP_TEST_MEM);
            names::clear_perf_cnt0_bit(10);
            if names::test_memory(dest, end, mode, rec, 4) < 0 {
                return -1;
            }
        }
        names::lock_bit(10);
        names::debug_printf(POOL + MSG_SETUP_ZERO);
        names::clear_perf_cnt0_bit(10);
        names::memset(dest, 0, len);
        if dest >> 56 == 0xa8 {
            names::invalidate_secondary_cache();
        }
        if held == 0 {
            wr64(md + MD_MEMORY_CONFIG, config);
        }
        names::read_error_state(nasid, 0);
        0
    }
}

/// 0x4b778: `(nasid)`: settles the bank-enable variables of a node against the Hub's memory configuration. Compares the two CPU
/// slots' presence characters ('1' or '2' for each of the node's two processor slots) with the variable of the same name, reporting
/// a difference, and stores them. Then writes the bank variables (`DisableMemMask`, `DisableMemSz` and the ones beside them): for
/// each of the eight banks a character built from the Hub's three-bit field and the mask, compared with the variable's, each
/// difference reported (0x3d0b4 and a line) and the built string stored with 0x55104.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4b778")]
#[unsafe(link_section = ".text.ovf.fn_4b778")]
pub unsafe extern "C" fn settle_bank_variables(nasid: u64) {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 17]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let pool = g!(-31104);
        names::bzero(sp, 4);
        names::bzero(sp + 4, 4);
        let hub = k!(0x9200_0000_0180_0000) + (nasid << 32);
        if rd64(hub + 64) != 0 {
            wr8(sp, if rd64(hub + 80) != 0 { b'2' } else { b'1' });
        }
        if rd64(hub + 72) != 0 {
            wr8(sp + 1, if rd64(hub + 88) != 0 { b'2' } else { b'1' });
        }
        let name_cpu = pool + 12448;
        if names::env_lookup(nasid, name_cpu, sp + 4, 0, 0) >= 0 {
            if rd8(sp) != rd8(sp + 4) {
                let a = names::table_for_mode(rd8(sp + 4) as u64 - 48);
                let b = names::table_for_mode(rd8(sp) as u64 - 48);
                names::call_scan_with_stacked_args(nasid, 0, pool + 12456, a, b, 0);
                let a = names::table_for_mode(rd8(sp + 4) as u64 - 48);
                let b = names::table_for_mode(rd8(sp) as u64 - 48);
                names::console_printf(pool + 12496, nasid, a, b);
            }
            if rd8(sp + 1) != rd8(sp + 5) {
                let a = names::table_for_mode(rd8(sp + 5) as u64 - 48);
                let b = names::table_for_mode(rd8(sp + 1) as u64 - 48);
                names::call_scan_with_stacked_args(nasid, 0, pool + 12552, a, b, 0);
                let a = names::table_for_mode(rd8(sp + 5) as u64 - 48);
                let b = names::table_for_mode(rd8(sp + 1) as u64 - 48);
                names::console_printf(pool + 12592, nasid, a, b);
            }
        }
        names::set_variable(nasid, name_cpu, sp, 0);
        let cfg = names::swap_size_fields(rd64(k!(0x9200_0000_01a0_0000) + (nasid << 32) + 24));
        let mask = sp + 8;
        let built = sp + 24;
        let given = sp + 40;
        names::bzero(mask, 16);
        names::bzero(built, 16);
        names::bzero(given, 16);
        names::env_lookup(nasid, pool + 1472, mask, 0, 0);
        let mut i = 0u64;
        while i < 8 {
            let field = (cfg >> (3 * i)) & 7;
            let c = if field != 0 {
                b'2'
            } else if names::find_char(mask, 48 + i) != 0 {
                b'1'
            } else {
                b'0'
            };
            wr8(built + i, c);
            i += 1;
        }
        let name_mask = pool + 12648;
        let r = names::env_lookup(nasid, name_mask, given, 0, 0);
        if r >= 0 {
            let mut i = 0u64;
            while i < 8 {
                let p = rd8(given + i);
                let c = rd8(built + i);
                if p != c {
                    let x = names::table_for_mode(p as u64 - 48);
                    let y = names::table_for_mode(c as u64 - 48);
                    names::call_scan_with_stacked_args(nasid, 0, pool + 12656, i, x, y);
                    let x = names::table_for_mode(rd8(given + i) as u64 - 48);
                    let y = names::table_for_mode(rd8(built + i) as u64 - 48);
                    names::console_printf(pool + 12704, nasid, i, x, y);
                }
                i += 1;
            }
        }
        names::set_variable(nasid, name_mask, built, 0);
        let size_var = sp + 56;
        let size_built = sp + 72;
        let sizes_var = sp + 88;
        names::bzero(size_var, 16);
        names::bzero(size_built, 16);
        names::bzero(sizes_var, 16);
        names::env_lookup(nasid, pool + 11800, size_var, 0, 0);
        let mut i = 0u64;
        while i < 8 {
            let field = (cfg >> (3 * i)) & 7;
            let c = if field != 0 {
                (field + 48) as u8
            } else if names::find_char(mask, 48 + i) != 0 {
                rd8(size_var + i)
            } else {
                b'0'
            };
            wr8(size_built + i, c);
            i += 1;
        }
        let name_order = pool + 12768;
        if names::env_lookup(nasid, name_order, sizes_var, 0, 0) >= 0 {
            let mut i = 0u64;
            while i < 8 {
                let c = rd8(size_built + i);
                let p = rd8(sizes_var + i);
                if c != p {
                    let size = |ch: u8| -> u64 { if ch == b'0' { 0 } else { (4u32 << ((ch as u32).wrapping_sub(48) & 31)) as u64 } };
                    names::call_scan_with_stacked_args(nasid, 0, pool + 12784, i, size(p), size(c));
                    names::console_printf(pool + 12848, nasid, i, size(rd8(sizes_var + i)), size(rd8(size_built + i)));
                }
                i += 1;
            }
        }
        names::set_variable(nasid, name_order, size_built, 0);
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
        if names::env_lookup(nasid, pool + 1472, list, 0, 0) < 0 {
            return 0;
        }
        names::env_lookup(nasid, pool + 11800, sizes, pool + 11816, 0);
        names::bzero(out, 9);
        let mut kept = 0u64;
        if names::string_length(list) != 0 {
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
                if i >= names::string_length(list) {
                    break;
                }
            }
        }
        let after = names::string_length(out);
        if after != names::string_length(list) {
            wr8(out + kept, 0);
            return (names::change_disable_setting(nasid, pool + 1472, out, pool + 22648, 0, 1) as i64);
        }
        0
    }
}

/// 0x4caec: `(nasid, local, list, extra)`: tests the node's memory banks. For each bank 0 to 7 (printing a dot each time; a bank
/// `list` names is tested only with bit 56 of the control word set) it asks the bank's base and size (0x55e9c) and runs the memory test
/// (0x47668) on the bank: on the local node's bank `local` selects, 32 MB are left out; a 256 MB bank is tested in four pieces unless the
/// node's clock reads 180 or 195 MHz, when a line is printed (0x54ecc, 0x57844) and the bank counts as failed. A failed bank has its
/// digit appended to `list`. Gives -1 when any failed, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4caec")]
#[unsafe(link_section = ".text.fn_4caec")]
pub unsafe extern "C" fn test_banks(nasid: u64, local: u64, list: u64, extra: u64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 86]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let hub = k!(0x9200_0000_01a0_0000) + (nasid << 32);
        let flag840 = (rd64(hub + 24) & 0x1000_0000 != 0) as u64;
        let end0 = list + (names::string_length(list) as u32 as i32 as i64 as u64);
        let mut cur = end0;
        let s6 = (rd64(hub + 24) >> 32) & 3;
        let half = (s6 as i64 / 2) as u64;
        let mut bank = 0u64;
        while bank < 8 {
            let digit = 48 + bank;
            names::console_printf(g!(-31104) + 22392);
            let listed = names::find_char(list, digit) != 0;
            if listed && (names::get_f0() << 7) as i64 >= 0 {
                bank += 1;
                continue;
            }
            names::bank_address_and_size(nasid, bank, sp, sp + 8);
            let size0 = rd64(sp + 8);
            let is256 = size0 == 0x1000_0000;
            if local != 0 && bank == half {
                wr64(sp, rd64(sp) + 0x200_0000);
                wr64(sp + 8, size0.wrapping_add(k!(0xffff_ffff_fe00_0000)));
            }
            let size = rd64(sp + 8);
            if (size as i64) <= 0 {
                bank += 1;
                continue;
            }
            if local != 0 && bank == half {
                names::format_string(sp + 16, g!(-31104) + 22400, bank, g!(-31104) + 22424);
            } else {
                names::format_string(sp + 16, g!(-31104) + 22432, bank);
            }
            let mut bad = false;
            if !is256 {
                bad = names::prepare_destination(sp + 16, (nasid << 32) + k!(0xa800_0000_0000_0000) | (k!(0xff_ffff_ffff) & rd64(sp)), rd64(sp + 8), flag840, extra) < 0;
            } else {
                let mhz = (rd64(nasid.wrapping_shl(32) + k!(0x9000_0000_3000_0000) + 112) / 1_000_000) as u32 as i32 as i64;
                if mhz == 180 || mhz == 195 {
                    let slot = names::node_slot_id(nasid);
                    let me = names::node_number_5ac1c();
                    let nic = if nasid == me {
                        rd64(k!(0x9200_0000_0160_0108)) >> 56
                    } else {
                        names::init_node_context(sp + 56, nasid);
                        names::read_text_byte(sp + 56)
                    };
                    names::report_with_local_node(0, g!(-31104) + 22440, nic, slot, bank);
                    names::console_printf(g!(-31104) + 22544, nic, slot, bank);
                    if (names::get_f0() << 7) as i64 >= 0 {
                        names::console_printf(g!(-31104) + 5120, bank, nic, slot);
                    }
                    bad = true;
                } else {
                    let base = rd64(sp);
                    let size = rd64(sp + 8);
                    let tests = [
                        (base, size.wrapping_add(k!(0xffff_ffff_f400_0000))),
                        (base.wrapping_add(size).wrapping_add(k!(0xffff_ffff_f800_0000)), 0x400_0000u64),
                        (base.wrapping_add(size), 0x400_0000u64),
                        (base.wrapping_add(size).wrapping_add(0x800_0000), 0x400_0000u64),
                    ];
                    for (a, n) in tests {
                        if names::prepare_destination(sp + 16, (nasid << 32) + k!(0xa800_0000_0000_0000) | (k!(0xff_ffff_ffff) & a), n, flag840, extra) < 0 {
                            bad = true;
                            break;
                        }
                    }
                }
            }
            if bad {
                wr8(cur, digit as u8);
                cur += 1;
            }
            bank += 1;
        }
        wr8(cur, 0);
        if cur != end0 { -1 } else { 0 }
    }
}

/// 0x4d28c: fills the directory entries for `[start, end)` through `fill_blocks_p`; `premium` picks
/// the patterns.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d28c")]
#[unsafe(link_section = ".text.fn_4d28c")]
pub unsafe extern "C" fn fill_directory(premium: u64, start: u64, end: u64) {
    const PAGE_BITS: u64 = 0x3fff_fc00;
    const NODE: u64 = 0xff_0000_0000;
    let last = end.wrapping_sub(0x1000);
    let (odd, plain) = if premium != 0 { (0xe080, 0xc000_0000_0006) } else { (0x3a0, 6) };
    let lo = DIR_WINDOW | (((start >> 2) & PAGE_BITS) | (start & NODE));
    let hi = DIR_WINDOW | (((last >> 2) & PAGE_BITS) | (last & NODE));
    unsafe { names::fill_blocks(lo, hi + 0x400, odd, 0, plain) }
}

/// 0x51228: runs 0x46494 with the caller's arguments and returns its result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_51228")]
#[unsafe(link_section = ".text.fn_51228")]
pub unsafe extern "C" fn init_node_heaps_for_caller(a0: u64, a1: u64, a2: u64, a3: u64) -> u64 {
    unsafe { names::init_node_heaps(a0, a1, a2, a3) }
}

/// 0x51244: files the node's memory size and shift (0x475d0) in three PROM globals, the first two under their enable words;
/// the second gets the size plus 4 KB shifted left by the shift less one.
#[inline(never)]
#[unsafe(export_name = "rb_fn_51244")]
#[unsafe(link_section = ".text.ovf.fn_51244")]
pub unsafe extern "C" fn file_memory_shape(nasid: u64) {
    unsafe {
        let mut shape = core::mem::MaybeUninit::<[u32; 2]>::uninit();
        let p = shape.as_mut_ptr() as *mut u32;
        names::node_memory_shape(nasid, p as u64, p.add(1) as u64);
        let size = rd32(p as u64);
        let shift = rd32(p.add(1) as u64);
        let flag_a = got!(-30032);
        let out_a = got!(-30024);
        let flag_b = got!(-30016);
        let out_b = got!(-30008);
        let out_c = got!(-30000);
        if rd64(flag_a) != 0 {
            crate::hw::wr64(out_a, size as u64);
        }
        let step = if shift != 0 { 4096u32 << (shift.wrapping_sub(1) & 31) } else { 0 };
        if rd64(flag_b) != 0 {
            crate::hw::wr64(out_b, step.wrapping_add(size) as u64);
        }
        crate::hw::wr64(out_c, shift as u64);
    }
}

/// 0x512d8: fills the node's page registers (+0x2000) with the memory layout the PROM sets up, in SGI's store order; the global
/// at slot -29992 goes in six of them.
#[inline(never)]
#[unsafe(export_name = "rb_fn_512d8")]
#[unsafe(link_section = ".text.ovf.fn_512d8")]
pub unsafe extern "C" fn fill_page_registers(nasid: u64) {
    unsafe {
        use crate::hw::wr64;
        let page = (nasid << 32).wrapping_add(NODE_RAM_v) | 0x2000;
        let g = got!(-29992);
        wr64(page + 296, 0);
        wr64(page + 288, 1);
        wr64(page + 280, !0);
        wr64(page + 264, 0x1_9000);
        wr64(page + 256, g);
        wr64(page + 360, 28672);
        wr64(page + 352, 2);
        wr64(page + 344, 0xe000);
        wr64(page + 328, 0x2_5000);
        wr64(page + 320, g);
        wr64(page + 424, 0);
        wr64(page + 416, 1);
        wr64(page + 408, 16384);
        wr64(page + 392, 0x1_2000);
        wr64(page + 384, g);
        wr64(page + 104, 0);
        wr64(page + 96, 1);
        wr64(page + 88, 0xc000);
        wr64(page + 72, 16384);
        wr64(page + 64, g);
        wr64(page + 168, 64);
        wr64(page + 160, 2);
        wr64(page + 152, 64);
        wr64(page + 136, 12288);
        wr64(page + 128, g);
        wr64(page + 40, 512);
        wr64(page + 32, 2);
        wr64(page + 24, 1024);
        wr64(page + 8, 9216);
        wr64(page, g);
    }
}

/// 0x513b0: clears three of the PROM's ranges in the node's RAM with 0x47668 (uncached load area, text end, a global pair);
/// -1 when one fails. Arguments as 0x54f1c.
#[inline(never)]
#[unsafe(export_name = "rb_fn_513b0")]
#[unsafe(link_section = ".text.ovf.fn_513b0")]
pub unsafe extern "C" fn clear_load_ranges(flag: u64) -> i64 {
    unsafe {
        let node = (((names::node_number_5ac1c() << 48) as i64) >> 48 << 32) as u64;
        let io = (rd64(node.wrapping_add(got!(-30808)) + 24) & NODE_IO_FLAG != 0) as u64;
        let pool = got!(-31104);
        let a1 = node | 0xa800_0000_0000_0000;
        let a2 = (node | got!(-29984)).wrapping_sub(a1);
        if names::prepare_destination(pool + 22304, a1, a2, io, flag) < 0 {
            return -1;
        }
        let text = got!(-31064).wrapping_sub(got!(-31056)).wrapping_add(got!(-29976)) & !4095;
        let b1 = node | text;
        let b2 = (node | got!(-29968)).wrapping_sub(b1);
        if names::prepare_destination(pool + 22328, b1, b2, io, flag) < 0 {
            return -1;
        }
        let c1 = node | got!(-29960);
        let c2 = (node | got!(-29952)).wrapping_sub(c1);
        if names::prepare_destination(pool + 22360, c1, c2, io, flag) < 0 {
            return -1;
        }
        0
    }
}

/// 0x54d88: for each of the eight digits '0' to '7' that `list` (a string) contains, 0x46728 marks that index of `table`.
/// Gives 0x46790's answer for the table.
#[inline(never)]
#[unsafe(export_name = "rb_fn_54d88")]
#[unsafe(link_section = ".text.fn_54d88")]
pub unsafe extern "C" fn mark_listed(table: u64, list: u64) -> u64 {
    unsafe {
        let mut pad = MaybeUninit::<[u64; 2]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
        let r = names::memory_disable_list(table);
        let mut i = 0u64;
        while i < 8 {
            if names::find_char(list, 48 + i) != 0 {
                names::clear_disable_field(table, i);
            }
            i += 1;
        }
        r
    }
}

/// 0x54f1c: clears the PROM's text and data ranges in the node's RAM with 0x47668 (page-aligned), then prints; -1 when one fails.
/// The node's I/O flag (bit 28 of +24 of its table) and `flag` are the routine's last arguments.
#[inline(never)]
#[unsafe(export_name = "rb_fn_54f1c")]
#[unsafe(link_section = ".text.ovf.fn_54f1c")]
pub unsafe extern "C" fn clear_prom_ranges(flag: u64) -> i64 {
    unsafe {
        let node = (((names::node_number_5ac1c() << 48) as i64) >> 48 << 32) as u64;
        let io = (rd64(node.wrapping_add(got!(-30808)) + 24) & NODE_IO_FLAG != 0) as u64;
        let pool = got!(-31104);
        let base = got!(-31056);
        let load = got!(-29984);
        let start = NODE_RAM_v | (load.wrapping_add(got!(-31064).wrapping_sub(base)) & MASK40);
        let end = NODE_RAM_v | (load.wrapping_add(got!(-31032).wrapping_sub(base)) & MASK40);
        let lo = node | (start.wrapping_add(4095) & !4095);
        let hi = node | (end.wrapping_add(4095) & !4095);
        if names::prepare_destination(pool + 22264, hi, lo.wrapping_sub(hi), io, flag) < 0 {
            return -1;
        }
        let d_lo = node | got!(-30048);
        let d_hi = node | got!(-29792);
        if names::prepare_destination(pool + 22280, d_lo, d_hi.wrapping_sub(d_lo), io, flag) < 0 {
            return -1;
        }
        names::debug_printf(pool + 22256);
        0
    }
}

/// 0x55a98: stuck-bit test of the directory entry and then the memory word of physical address `addr`,
/// under bus-error catchers. Returns 0, or -1 after a failure (or'd with the cache-maintenance results).
#[unsafe(export_name = "rb_fn_55a98")]
#[unsafe(link_section = ".text.ovf.fn_55a98")]
#[inline(never)]
pub unsafe extern "C" fn test_directory_and_memory(wide: u64, addr: u64, verbose: u64) -> i64 {
    // Frame offsets of SGI's routine; its four spilled values sit after the buffers.
    const STATE: u64 = 0; // node error state filled in by fn_2b948_l2 and read by fn_37fe0
    const JMP: u64 = 80; // bus-error catcher context
    const SAVED: u64 = 184; // the previous catcher, restored on exit
    const CAUSE_TEXT: u64 = 192;
    const ADDR_COPY: u64 = 272;
    const FAULT_ADDR: u64 = 280; // {address, 0} pair given to fn_2b050_l2
    const STATE2: u64 = 320;
    const RAW_NASID: u64 = 400;
    const UPPER: u64 = 408;
    const WIDE: u64 = 416;
    const IS_WIDE: u64 = 424;
    unsafe {
        let mut f = MaybeUninit::<[u64; 54]>::uninit();
        asm!("/* {0} */", in(reg) f.as_mut_ptr(), options(nostack));
        let mut result: i64 = 0;
        if verbose != 0 {
            names::console_printf(got_l2!(GOT_POOL_A) + A_DIR_START);
        }
        wr64(sp_at!(RAW_NASID), (addr >> 32) & 0xff);
        let nasid = rd64(sp_at!(RAW_NASID)) as i16 as i64 as u64;
        wr64(sp_at!(WIDE), wide);
        names::read_error_state(nasid, 0);
        names::read_error_state(nasid, sp_at!(STATE));
        if names::count_errors(nasid, sp_at!(STATE)) != 0 {
            names::console_printf(got_l2!(GOT_POOL_A) + A_CLEAR_ERR_FAIL);
            names::decode_register_fields(nasid, sp_at!(STATE));
            result = -1;
        }
        if verbose != 0 {
            names::console_printf(got_l2!(GOT_POOL_A) + A_DIR_NOW);
        }
        'end: {
            if names::set_handler(sp_at!(JMP), sp_at!(SAVED)) != 0 {
                let slot = names::slot_nibble();
                names::console_printf(got_l2!(GOT_POOL_A) + A_DIR_FAULT, rd64(sp_at!(RAW_NASID)), slot);
                let cause = names::read_cp0_register(13);
                names::format_word(cause, sp_at!(CAUSE_TEXT));
                names::console_printf(got_l2!(GOT_POOL_A) + A_CAUSE, cause, sp_at!(CAUSE_TEXT));
                names::report_diag_failure(got_l2!(GOT_POOL_A) + A_DIRTEST_TAG, 44, got_l2!(GOT_POOL_A) + A_CAUGHT);
                result = -1;
                break 'end;
            }
            wr64(sp_at!(UPPER), (addr & (0xff << 32)) | ((addr >> 2) & 0x3fff_fc00));
            let entry = ((addr >> 3) & 0x1f0) | rd64(sp_at!(UPPER)) | got_l2!(GOT_DIR_ENTRY_ATTR);
            wr64(entry, 1 << 63);
            wr64(entry + 8, 1 << 63);
            let mask: u64 = if rd64(sp_at!(WIDE)) == 0 { 0xffff } else { u64::MAX >> 16 };
            wr64(sp_at!(IS_WIDE), (rd64(sp_at!(WIDE)) != 0) as u64);
            let v = rd64(entry) & mask;
            if v != 0 {
                names::console_printf(got_l2!(GOT_POOL_A) + A_DIR_LO_1, v, 0);
                names::report_diag_failure(got_l2!(GOT_POOL_A) + A_DIRTEST_TAG, 44, got_l2!(GOT_POOL_A) + A_STUCK_1);
                result = -1;
            }
            let v = rd64(entry + 8) & mask;
            if v != 0 {
                names::console_printf(got_l2!(GOT_POOL_A) + A_DIR_HI_1, v, 0);
                names::report_diag_failure(got_l2!(GOT_POOL_A) + A_DIRTEST_TAG, 44, got_l2!(GOT_POOL_A) + A_STUCK_1);
                result = -1;
            }
            let pattern = if rd64(sp_at!(IS_WIDE)) == 0 { got_l2!(GOT_STUCK_PAT_B) } else { got_l2!(GOT_STUCK_PAT_A) };
            wr64(entry, pattern);
            wr64(entry + 8, pattern);
            let v = rd64(entry) & mask;
            if v != mask {
                names::console_printf(got_l2!(GOT_POOL_A) + A_DIR_LO_0, v, mask);
                names::report_diag_failure(got_l2!(GOT_POOL_A) + A_DIRTEST_TAG, 44, got_l2!(GOT_POOL_A) + A_STUCK_0);
                result = -1;
            }
            let v = rd64(entry + 8) & mask;
            if v != mask {
                names::console_printf(got_l2!(GOT_POOL_A) + A_DIR_HI_0, v, mask);
                names::report_diag_failure(got_l2!(GOT_POOL_A) + A_DIRTEST_TAG, 44, got_l2!(GOT_POOL_A) + A_STUCK_0);
                result = -1;
            }
            let (low, state) = if rd64(sp_at!(IS_WIDE)) == 0 { (928, 6) } else { (0xe080, got_l2!(GOT_DIR_PATTERN)) };
            wr64(entry, low);
            wr64(entry + 8, 0);
            // In SGI's delay slot of the branch over the progress line.
            asm!(".set push\n.set noreorder\nb 1f\nsd {v}, 0({a})\n1:\n.set pop",
                v = in(reg) state, a = in(reg) rd64(sp_at!(UPPER)) | got_l2!(GOT_DIR_ATTR), options(nostack));
            if verbose != 0 {
                names::console_printf(got_l2!(GOT_POOL_A) + A_MEM_NOW);
            }
            names::set_handler_plain(rd64(sp_at!(SAVED)));
            wr64(sp_at!(ADDR_COPY), addr);
            if names::set_handler(sp_at!(JMP), sp_at!(SAVED)) != 0 {
                wr64(got_l2!(GOT_PI_CPU_NUM), 0x1111_1111);
                let a = rd64(sp_at!(ADDR_COPY));
                wr64(sp_at!(FAULT_ADDR + 8), 0);
                wr64(sp_at!(FAULT_ADDR), a);
                names::read_error_state((((a >> 32) & 0xff) as i16) as i64 as u64, sp_at!(STATE2));
                names::show_link_state(sp_at!(FAULT_ADDR), 1, 1);
                result = -1;
                break 'end;
            }
            jal_delay!("fn_2b948", "sd $12, 0($13)", nasid, 0u64, got_l2!(GOT_MEM_PATTERN), addr);
            wr64(addr, 0);
            result |= names::report_errors_with(addr, 0) as i64;
            let v = rd64(addr);
            result |= names::report_errors(addr) as i64;
            if v != 0 {
                names::console_printf(got_l2!(GOT_POOL_A) + A_MEM_1, v, 0);
                names::report_diag_failure(got_l2!(GOT_POOL_A) + A_MEMTEST_TAG, 43, got_l2!(GOT_POOL_A) + A_STUCK_1);
                result = -1;
            }
            wr64(addr, !0);
            result |= names::report_errors_with(addr, 0) as i64;
            let v = rd64(addr);
            result |= names::report_errors(addr) as i64;
            if v != !0 {
                names::console_printf(got_l2!(GOT_POOL_A) + A_MEM_0, v, !0);
                names::report_diag_failure(got_l2!(GOT_POOL_A) + A_MEMTEST_TAG, 43, got_l2!(GOT_POOL_A) + A_STUCK_0);
                result = -1;
            }
            names::read_error_state(nasid, 0);
        }
        names::set_handler_plain(rd64(sp_at!(SAVED)));
        result
    }
}

/// 0x55e9c: address (`*addr`) and size (`*size`) of bank `bank` on node `nasid`; either pointer may be
/// null. Returns the size, or the decoded memory configuration when `size` is null.
#[unsafe(export_name = "rb_fn_55e9c")]
#[unsafe(link_section = ".text.ovf.fn_55e9c")]
#[inline(never)]
pub unsafe extern "C" fn bank_address_and_size(nasid: u64, bank: u64, addr: u64, size: u64) -> u64 {
    unsafe {
        let mut slot = MaybeUninit::<u64>::uninit();
        let node = nasid << 32;
        wr64(slot.as_mut_ptr() as u64, node);
        let window = node.wrapping_add(got_l2!(GOT_MD_WINDOW));
        let sizes = names::swap_size_fields(rd64(window + MD_MEMORY_CONFIG_l2));
        let interleave = ((rd64(window + MD_MEMORY_CONFIG_l2) >> 32) & 3) >> 1;
        let sel = ((bank ^ interleave) as i32) as i64 as u64;
        let node = rd64(slot.as_ptr() as u64);
        if addr != 0 {
            wr64(addr, node | (sel << 29));
        }
        let mut v = sizes;
        if size != 0 {
            let field = (sizes >> (((bank << 2) as i32).wrapping_sub(bank as i32) as u64 & 63)) & 7;
            v = if field == 0 { 0 } else { 0x40_0000u64 << (field & 63) };
            wr64(size, v);
        }
        v
    }
}

/// 0x55fd8: the eight 3-bit bank size fields of node `nasid`'s memory configuration, a byte each into `out`.
#[unsafe(export_name = "rb_fn_55fd8")]
#[unsafe(link_section = ".text.fn_55fd8")]
#[inline(never)]
pub unsafe extern "C" fn read_bank_size_fields(nasid: u64, out: u64) -> u64 {
    unsafe {
        let window = (nasid << 32).wrapping_add(got_l2!(GOT_MD_WINDOW));
        let sizes = names::swap_size_fields(rd64(window + MD_MEMORY_CONFIG_l2));
        let mut i = 0;
        while i < 8 {
            wr8(out + i, ((sizes & (7 << (3 * i))) >> (3 * i)) as u8);
            i += 1;
        }
        sizes
    }
}

/// 0x566c8: probes the 8 banks of node `nasid`; `*out` gets a bit per premium bank and the memory
/// configuration the bank types (bit 28 when all memory is premium).
#[unsafe(export_name = "rb_fn_566c8")]
#[unsafe(link_section = ".text.ovf.fn_566c8")]
#[inline(never)]
pub unsafe extern "C" fn probe_memory_banks(nasid: u64, out: u64) {
    const PREMIUM_ALL: u64 = 0x1000_0000;
    unsafe {
        wr16(out, 0);
        let mut flag = MaybeUninit::<[u64; 1]>::uninit();
        let flag_at = flag.as_mut_ptr() as u64;
        names::set_led(75);
        let node = nasid << 32;
        let window = node.wrapping_add(got_l2!(GOT_MD_WINDOW));
        let pool = got_l2!(GOT_POOL_A);
        let premium_text = pool + A_PREMIUM;
        let standard_text = pool + A_STANDARD;
        let cfg = rd64(window + MD_MEMORY_CONFIG_l2);
        let mut types = cfg & 0xffff_ffff_ef00_0000;
        wr64(window + MD_MEMORY_CONFIG_l2, cfg | 0x10ff_ffff);
        let mut standard_seen = false;
        let mut premium_seen = false;
        let mut total: u64 = 0;
        let mut bank = 0u64;
        while bank != 8 {
            let addr = 0x9600_0000_0000_0000u64.wrapping_add(node.wrapping_add(bank << 29));
            let found = names::probe_bank_class(addr, flag_at);
            if found != 0 {
                let mut ty = found;
                if found == 4 && names::bank_aliases(addr, rd32(flag_at) as i32 as i64 as u64) != 0 {
                    ty = 3;
                }
                let size = names::bank_type_name(ty);
                let premium = rd32(flag_at) as i32 != 0;
                names::debug_printf(pool + A_BANK_LINE, bank, size, if premium { premium_text } else { standard_text });
                if rd32(flag_at) as i32 != 0 {
                    premium_seen = true;
                    wr16(out, rd16(out) | (1u32 << (bank & 31)) as u16);
                } else {
                    standard_seen = true;
                }
                types |= ((ty as u32) << ((bank * 3) & 31)) as i32 as i64 as u64;
                if ty != 0 {
                    total = total.wrapping_add(0x40_0000u64 << (ty & 63));
                }
            }
            bank += 1;
        }
        if standard_seen {
            if premium_seen {
                names::console_printf(pool + A_MIXED);
                names::console_printf(pool + A_TREAT_STANDARD);
            }
        } else if premium_seen {
            types |= PREMIUM_ALL;
        } else {
            names::console_printf(pool + A_NO_MEMORY);
        }
        wr64(window + MD_MEMORY_CONFIG_l2, types);
        let kind = if types & PREMIUM_ALL != 0 { premium_text } else { standard_text };
        names::debug_printf(pool + A_MEM_TOTAL, (total >> 20) as i32 as i64 as u64, kind, 0);
    }
}

/// 0x568ec: loads the 16 directory selector pairs of node `nasid`, sets the refresh counter from `period`,
/// waits 156 us and writes the refresh control register.
#[unsafe(export_name = "rb_fn_568ec")]
#[unsafe(link_section = ".text.fn_568ec")]
#[inline(never)]
pub unsafe extern "C" fn md_refresh_setup(nasid: u64, period: u64) -> u64 {
    unsafe {
        names::set_led(74);
        let window = (nasid << 32).wrapping_add(got_l2!(GOT_MD_WINDOW));
        let mut i = 0u64;
        while i != 16 {
            let sel = (i << 32) | 0x29;
            i += 1;
            wr64(window + MD_DIR_TEST_WINDOW, sel);
            wr64(window + MD_DIR_TEST_WINDOW + 8, sel);
        }
        wr64(window + MD_REFRESH, (period.wrapping_mul(15620) / 1_000_000_000) | (1 << 63));
        let r = names::delay_usec(156);
        let _ = rd64(window + MD_REFRESH_CTL);
        wr64(window + MD_REFRESH_CTL, 0x3212);
        r
    }
}



/// 0x16728: `(args, has_node)`: the `memory` monitor command. Prints each of node `nasid`'s eight banks with its size, `4 << code` MB
/// where the code is the Hub's field for the bank, or the variable `DisableMemSz`'s digit when the bank is in `DisableMemMask`,
/// and "Enabled" or the reason digit of `MemDisReason`. The node is the command's first word (16 bits, signed) or the running one.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16728")]
#[unsafe(link_section = ".text.fn_16728")]
pub unsafe extern "C" fn memory_config_command(args: u64, has_node: u64) {
    unsafe {
        let mut lists = MaybeUninit::<[[u64; 4]; 3]>::uninit();
        let mut pad = MaybeUninit::<[u64; 2]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
        let sp = lists.as_mut_ptr() as *mut u64 as u64;
        let (mask_list, size_list, reason_list) = (sp, sp + 32, sp + 64);
        let node = if has_node == 0 { names::node_number_5ac1c() } else { names::pop_word(args) };
        let node = ((node << 48) as i64 >> 48) as u64;
        let mask = names::swap_size_fields(rd64(MD_BASE + (node << 32) + MD_MEMORY_CONFIG));
        wr8(mask_list, 0);
        names::env_lookup(node, FLASH + 0x60e00, size_list, FLASH + 0x60e10, 0);
        names::env_lookup(node, FLASH + 0x60e20, reason_list, FLASH + 0x60e10, 0);
        names::env_lookup(node, FLASH + 0x5e5a8, mask_list, 0, 0);
        names::console_printf(FLASH + 0x6a118, node);
        let mut bank = 0u64;
        while bank != 8 {
            let mut code = ((mask & (7 << (3 * bank))) >> (3 * bank)) as u32 as i32;
            let listed = names::find_char(mask_list, 48 + bank) != 0;
            let mut reason = 0;
            if listed {
                if code == 0 {
                    code = (rd8(size_list + bank) as i32).wrapping_sub(48);
                }
                reason = (rd8(reason_list + bank) as i32).wrapping_sub(48);
            }
            let size = if code == 0 { 0 } else { 4u32 << (code & 31) } as i32 as i64 as u64;
            names::console_printf(FLASH + 0x6a138, bank, size);
            if !listed {
                names::console_printf(FLASH + 0x6a1a8);
            } else if reason == 2 || reason == 1 || reason == 4 {
                let sign = match reason { 2 => 45, 1 => 43, _ => 47 };
                names::console_printf(FLASH + 0x6a168, names::error_code_text(sign));
            } else {
                names::console_printf(FLASH + 0x6a188);
            }
            bank += 1;
        }
    }
}

/// 0x2c394: `(nasid, list, remove)`: adds the banks `list` names (digits '0' to '7', at most 8 characters) to the memory-disable
/// variables of node `nasid`, or removes them when `remove` is set, and writes `DisableMemSz`, `MemDisReason` and `DisableMemMask`
/// back. A new bank gets reason '2' and the size code the Hub reports for it. Disabling bank 0 (and bank 1, if its size code
/// is 0) asks first and gives 0 on an 'n'; removing bank 0 clears `SwapBank`. Gives the mask variable's write status.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2c394")]
#[unsafe(link_section = ".text.fn_2c394")]
pub unsafe extern "C" fn apply_memory_disable_variables(nasid: u64, list: u64, remove: u64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 15]>::uninit();
        let sp = frame.as_mut_ptr() as *mut u64 as u64;
        let (banks, sizes, reasons, answer, message) = (sp, sp + 16, sp + 32, sp + 48, sp + 56);
        let pool = got!(-32544);
        let mask = names::swap_size_fields(rd64(got!(-30808) + (nasid << 32) + 24));
        names::bzero(banks, 9);
        let (name_size, name_reason, name_mask) = (pool + 11800, pool + 11832, pool + 1472);
        names::env_lookup(nasid, name_size, sizes, pool + 11816, 0);
        names::env_lookup(nasid, name_reason, reasons, pool + 11816, 0);
        let have = names::env_lookup(nasid, name_mask, banks, 0, 0);
        let count = if names::string_length(list) < 9 { names::string_length(list) as i32 as i64 } else { 8 };
        if count > 0 && (have >= 0 || remove == 0) {
            let end = list + count as u64;
            let mut at = list;
            let mut next = banks;
            while at != end {
                let c = rd8(at);
                at += 1;
                if remove != 0 {
                    let p = names::find_char(banks, c as u64);
                    if p != 0 && rd8(p) != 0 {
                        let mut q = p;
                        loop {
                            let b = rd8(q + 1);
                            wr8(q, b);
                            q += 1;
                            if b == 0 {
                                break;
                            }
                        }
                    }
                } else if (48..56).contains(&c) {
                    let d = (c as u64) - 48;
                    if have < 0 {
                        wr8(next, c);
                        next += 1;
                    } else if names::find_char(banks, c as u64) == 0 {
                        wr8(banks + names::string_length(banks), c);
                    } else {
                        continue;
                    }
                    wr8(reasons + d, 50);
                    wr8(sizes + d, (((mask & (7 << (3 * d))) >> (3 * d)) as u8).wrapping_add(48));
                }
            }
        }
        if remove != 0 {
            if names::find_char(banks, 48) == 0 {
                names::unset_variable(nasid, pool + 11848, 0);
            }
        } else if names::find_char(banks, 48) != 0 && (names::find_char(banks, 49) != 0 || (mask >> 3) & 7 == 0) {
            names::console_printf(pool + 11864);
            names::read_edited_line(answer, 8, 5_000_000, pool + 11952);
            if rd8(answer) | 0x20 == b'n' {
                names::console_printf(pool + 11960);
                return 0;
            }
        }
        names::set_variable(nasid, name_size, sizes, 0);
        names::set_variable(nasid, name_reason, reasons, 0);
        names::format_string(message, pool + 11736, if remove == 0 { pool + 11764 } else { pool + 11760 });
        let status = (names::change_disable_setting(nasid, name_mask, banks, message, 0, remove) as i64);
        names::console_printf(pool + 11984, banks, if remove == 0 { pool + 11732 } else { pool + 11728 });
        (status as i64)
    }
}

/// 0x46728: `(node, i)`: clears 3-bit field `i` of the node's memory register at +0x1a00018, working on its size fields swapped (0x46a90).
#[inline(never)]
#[unsafe(export_name = "rb_fn_46728")]
#[unsafe(link_section = ".text.ovf.fn_46728")]
pub unsafe extern "C" fn clear_disable_field(node: u64, i: u64) {
    unsafe {
        let hi = opaque_u64(0xffff_ffff_9200_0000) << 32;
        let reg = (node << 32) + (hi | opaque_u64(0x01a0_0000));
        let slot = [reg];
        let v = names::swap_size_fields(rd64(reg + 24));
        let m = 7u64 << (i * 3);
        wr64(core::ptr::read_volatile(&slot[0]) + 24, names::swap_size_fields(v & !m));
    }
}

/// `x`, opaque to the optimiser, so SGI's two-short-constants way of building an address survives.
#[inline(always)]
fn opaque_u64(x: u64) -> u64 {
    let mut v = x;
    unsafe { asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack, preserves_flags)) };
    v
}
