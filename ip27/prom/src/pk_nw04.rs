//! Work package cpu-new-04: the RAM pattern test, the error-state walkers and the prom-log commands (flash 0x10a34-0x13e58). Spec: docs/research/specs/spec-ip27prom-nw04.md.

#![allow(dead_code, unused_unsafe)]

use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

unsafe extern "C" {
    fn fn_5ac1c() -> u64;
    fn fn_5aee4(buf: u64, old: u64) -> u64;
    fn fn_5af4c(old: u64);
    fn fn_2b948(node: u64, p: u64);
    fn fn_2b050(rep: u64, a: u64, b: u64);
    fn fn_4d61c(p: u64) -> u64;
    fn fn_0fea4();
    fn fn_08c5c(level: u64, a: u64, ...) -> u64;
    fn fn_08b28(a: u64, b: u64) -> u64;
    fn fn_08998(rec: u64, ctx: u64);
    fn fn_08868(rec: u64, ctx: u64);
    fn fn_0857c(rec: u64, ctx: u64);
    fn fn_0845c(rec: u64, ctx: u64);
    fn fn_09680(node: u64, rec: u64, ctx: u64);
    fn fn_09578(node: u64, rec: u64, ctx: u64);
    fn fn_0947c(node: u64, rec: u64, ctx: u64);
    fn fn_0bc28(a: u64) -> u64;
    fn fn_0adcc(buf: u64, fmt: u64, va: u64);
    fn fn_54ecc(a: u64, b: u64, c: u64) -> u64;
    fn fn_1173c(rec: u64) -> u64;
    fn fn_0f688() -> u64;
    fn fn_45884(a: u64, b: u64) -> u64;
    fn fn_0f3b4(node: u64, req: u64);
    fn fn_0f284(a: u64, req: u64) -> u64;
    fn fn_0f594(req: u64);
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_32560(args: u64, buf: u64);
    fn fn_32cbc(args: u64) -> u64;
    fn fn_16320(ctx: u64, name: u64, a: u64) -> i64;
    fn fn_16194(ctx: u64, name: u64, value: u64) -> i64;
    fn fn_1be78(ctx: u64, a: u64) -> i64;
    fn fn_1be24(ctx: u64, a: u64, b: u64, c: u64) -> i64;
    fn fn_1c09c(e: u64) -> u64;
    fn fn_164c4(e: u64) -> u64;
    fn fn_47364(buf: u64, fill: u64, n: u64);
    fn fn_0a588(ctx: u64, a: u64, b: u64) -> i64;
    fn fn_0a5fc(ctx: u64);
    fn fn_1257c(ctx: u64) -> i64;
    fn fn_03f80() -> u64;
    fn fn_03f74(v: u64) -> u64;
    fn fn_03fa4(v: u64) -> u64;
    fn fn_05464(v: u64) -> u64;
    fn fn_36ffc(a: u64, b: u64) -> u64;
    fn fn_55738(v: u64);
    fn fn_54f1c(v: u64);
    fn fn_05340(a: u64, b: u64, s: u64);
    fn fn_381f0(printer: u64) -> u64;
    fn fn_385b4(node: u64, printer: u64) -> u64;
    fn fn_37f90(buf: u64, n: u64) -> u64;
    fn fn_57558(buf: u64, n: u64, timeout: u64, default: u64) -> u64;
    fn fn_55104(node: u64, name: u64, value: u64, n: u64) -> u64;
    fn fn_55030(node: u64, buf: u64, n: u64) -> u64;
    fn fn_2c8d8(node: u64, p: u64);
    fn fn_2c2d4(node: u64, v: u64) -> u64;
    fn fn_12ec8(a: u64, b: u64, c: u64) -> i64;
    fn fn_11cd8(node: u64, ctx: u64) -> u64;
    fn fn_11f04(node: u64, ctx: u64);
    fn fn_117e8(fmt: u64) -> u64;
    fn fn_11c50(a: u64, b: u64) -> u64;
    fn fn_11c94();
    fn fn_112c4(a: u64, b: u64, ctx: u64) -> u64;
    fn fn_114fc(ctx: u64);
    fn fn_12c94(ctx: u64) -> i64;
    fn fn_13b7c(a: u64) -> u64;
    fn fn_130c0(a: u64, b: u64, c: u64, d: u64, e: u64) -> i64;
}

/// The rebuilt log routines of the flash layer export their own symbols, so calling the symbol would skip SGI's address; these go to the address.
#[inline(always)]
fn laundered(mut f: usize) -> usize {
    unsafe { core::arch::asm!("/* {0} */", inout(reg) f, options(pure, nomem, nostack)) };
    f
}

macro_rules! at_sgi {
    ($name:ident, $off:expr, ($($a:ident),*)) => {
        #[inline(always)]
        unsafe fn $name($($a: u64),*) -> i64 {
            unsafe { core::mem::transmute::<usize, unsafe extern "C" fn($($a: u64),*) -> i64>(laundered(0xc000_0000_1fc0_0000usize + $off))($($a),*) }
        }
    };
}
at_sgi!(fn_0a630, 0x0a630, (ctx, a, b));
at_sgi!(fn_12820, 0x12820, (ctx, a));
at_sgi!(fn_12b14, 0x12b14, (ctx));
at_sgi!(fn_1642c, 0x1642c, (ctx, a));
at_sgi!(fn_1bc5c, 0x1bc5c, (ctx, node, n));
at_sgi!(fn_2ac3c, 0x2ac3c, (ctx, a, b, c));

const MASK40: u64 = 0xff_ffff_ffff;
/// Where a node's own registers and memory show through an uncached window.
const NODE_IO: u64 = 0x9600_0000_0000_0000;
/// A node's discovery table: count at +8, 512-byte entries from +32.
const DISC: u64 = 0xa800_0000_01b0_0000;
const BAD_ADDR_REG: u64 = 0x9200_0000_0100_0020;

/// A pointer into the PROM's mapped window.
#[inline(always)]
const fn win(p: u64) -> u64 {
    0xc000_0000_0000_0000 + p
}

const MODE: u64 = win(0x1fcd_0000 + 19656 + 21708);
const PRINTER_HOOK: u64 = win(0x1fce_0000 + 24016 + 14056);
const CUR_NODE16: u64 = win(0x1fce_0000 + 24016 + 14192);
const CUR_PTR: u64 = win(0x1fce_0000 + 24016 + 12696);
const FRU_RECS: u64 = win(0x1fce_0000 + 24016 + 13216);
const FRU_FLAG_BYTES: u64 = win(0x1fce_0000 - 8752 + 0x1_0000 - 19504);
const NODE_PTRS: u64 = win(0x1fce_0000 - 8752 + 0x1_0000 - 20312);
const NODE_LIMITS: u64 = win(0x1fce_0000 - 8752 + 0x1_0000 - 18704);
const PRINTF: u64 = win(0x1fc5_0000 + 30788);

const S_NL: u64 = win(0x1fc6_0000 - 8216 + 1020);
const S_BEGIN: u64 = win(0x1fc7_0000 - 8216 + 24168);
const S_PLUS: u64 = win(0x1fc7_0000 - 8216 + 24160);
const S_PLAIN: u64 = win(0x1fc6_0000 - 8216 + 13064);
const S_ERRNODE: u64 = win(0x1fc7_0000 - 8216 + 2080);
const S_REMOTE_A: u64 = win(0x1fc7_0000 - 8216 + 2112);
const S_REMOTE_B: u64 = win(0x1fc7_0000 - 8216 + 1288);
const S_PROMLOG_READ: u64 = win(0x1fc7_0000 - 8216 + 7368);
const S_PROMLOG_FAILED: u64 = win(0x1fc7_0000 - 8216 + 7416);
const S_PROMLOG_DELETE: u64 = win(0x1fc7_0000 - 8216 + 7440);
const STR_BASE: u64 = 0x1fc6_0000 + 24552;
const S_KLCONFIG: u64 = win(STR_BASE + 18328);
const S_INVALID: u64 = win(STR_BASE + 18392);
const S_FRU_BEGIN: u64 = win(STR_BASE + 16888);
const S_FRU_END: u64 = win(STR_BASE + 16936);
const S_CAC: u64 = win(STR_BASE + 18368);
const S_VARFMT: u64 = win(STR_BASE + 18272);
const S_NOT_SET: u64 = win(STR_BASE + 18248);
const S_CANT_UNSET: u64 = win(STR_BASE + 18192);
const S_CANT_SET: u64 = win(STR_BASE + 18120);
const S_SET_TO: u64 = win(STR_BASE + 18176);
const S_NEED_NUMALINK: u64 = win(STR_BASE + 17880);
const S_WILL_CLEAR: u64 = win(STR_BASE + 17952);
const S_IDS: u64 = win(STR_BASE + 18016);
const S_CLEAR_ASK: u64 = win(STR_BASE + 17728);
const S_ENVS: u64 = win(STR_BASE + 17752);
const S_ABORTED: u64 = win(STR_BASE + 17792);
const S_LOG_ERR: u64 = win(STR_BASE + 18064);
const S_ALL_CLEARED: u64 = win(STR_BASE + 18096);
const S_CANT_INIT_ALL: u64 = win(STR_BASE + 17808);
const S_CANT_INIT: u64 = win(STR_BASE + 17672);
const S_VERBOSE: u64 = win(STR_BASE + 17656);
const S_ON: u64 = win(STR_BASE + 16512);
const S_OFF: u64 = win(STR_BASE + 16516);
const S_DONE: u64 = win(0x1fc6_0000 - 8216 + 22256);
const S_EMPTY: u64 = win(0x1fc6_0000 - 8216 + 11648);
const S_DEFAULT_N: u64 = win(0x1fc6_0000 - 8216 + 11952);

#[inline(always)]
fn sx16(v: u64) -> u64 {
    v as i16 as i64 as u64
}

#[inline(always)]
fn sx32(v: u32) -> u64 {
    v as i32 as i64 as u64
}

/// The node's local memory base: its discovery registers' pointer or'd into the node window.
#[inline(always)]
unsafe fn node_mem(node: u64) -> u64 {
    unsafe {
        let io = NODE_IO + (node << 32);
        io | (rd64((io | 0x2000) + 72) & MASK40)
    }
}

/// A 32-bit link word of a record as a pointer on the record's node; zero ends a chain.
#[inline(always)]
fn link(node: u64, w: u32) -> u64 {
    if w == 0 { 0 } else { (sx32(w).wrapping_add(node << 32) & MASK40) | NODE_IO }
}

/// The record after `p` in its chain: its first word read as a link on the node `p` sits on.
#[inline(always)]
unsafe fn next_rec(p: u64) -> u64 {
    unsafe { link((p >> 32) & 0xff, rd32(p)) }
}

/// A discovery table entry as a node's table, `n` entries from its first.
#[inline(always)]
fn disc(node: u64) -> u64 {
    DISC + (node << 32)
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
        if fn_5aee4(jb.as_mut_ptr() as u64, old_p) != 0 {
            wr64(BAD_ADDR_REG, 0x1111_1111);
            let at = rd64(old_p + 8);
            wr64(rep + 8, 0);
            wr64(rep, at);
            fn_2b948((at >> 32) & 0xff, rep + 40);
            fn_2b050(rep, 1, 1);
            fn_5af4c(rd64(old_p));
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
                                fn_2b948((a >> 32) & 0xff, rep + 40);
                                fn_2b050(rep, 1, 0);
                                count = count.wrapping_add(1);
                                if count as i64 >= max as i64 {
                                    fn_0fea4();
                                    ret = u64::MAX;
                                    break 'outer;
                                }
                                if fn_4d61c(&mut state as *mut u64 as u64) != 0 {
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
                if fn_4d61c(&mut state as *mut u64 as u64) != 0 {
                    ret = u64::MAX;
                    break;
                }
                if cur >= hi {
                    break;
                }
            }
        }
        fn_5af4c(rd64(old_p));
        ret
    }
}

/// The nodes a walker visits when the current node's error table (magic "XFER", up to 64 16-bit node numbers ending at -1) is usable.
#[inline(always)]
unsafe fn visit_table(tbl: u64, ctx: u64, quiet: bool) -> bool {
    unsafe {
        if tbl == 0 || rd32(tbl) != 0x5846_4552 || sx16(rd16(tbl + 130) as u64) == u64::MAX {
            return false;
        }
        let mut i = 0u64;
        while i < 64 {
            let n = sx16(rd16(tbl + 128 + 2 * i) as u64);
            if n == u64::MAX {
                break;
            }
            if quiet { fn_11f04(n, ctx) } else { fn_11cd8(n, ctx); }
            i += 1;
        }
        true
    }
}

/// 0x112c4: `(node, tail, ctx)`: announces `node` (0x8c5c, level 16), then dumps the error state (0x11cd8) of each node the current node's error table
/// lists. Without a table it dumps the current node, then, if the discovery table is valid ("PCFG"), each live entry of the current kind that is
/// another node. Ends with 0x8c5c (level 16, `tail`) and 0x8b28 on the printer record's first doubleword and word at +8.
#[inline(never)]
#[unsafe(export_name = "rb_fn_112c4")]
#[unsafe(link_section = ".text.ovf.fn_112c4")]
pub unsafe extern "C" fn walk_error_nodes(node: u64, tail: u64, ctx: u64) -> u64 {
    unsafe {
        let c0 = fn_5ac1c();
        let tbl = rd64(((NODE_IO + (c0 << 32)) | 0x2000) + 208);
        let c1 = fn_5ac1c();
        let kind = rd8(disc(c1) + 40) as i8 as i64 as u64;
        fn_08c5c(16, node);
        if !visit_table(tbl, ctx, false) {
            fn_11cd8(fn_5ac1c(), ctx);
            if rd32(disc(fn_5ac1c())) == 0x5043_4647 {
                let mut i = 0u64;
                if (i as i64) < rd32(disc(fn_5ac1c()) + 8) as i32 as i64 {
                    loop {
                        let ent = disc(fn_5ac1c()) + (i << 9) + 32;
                        if rd8(ent) == 1 && rd32(ent + 4) & 0x8000_0000 == 0 && sx16(rd16(ent + 2) as u64) != u64::MAX {
                            let other = sx16(rd16(ent + 2) as u64);
                            if fn_5ac1c() != other && kind == rd8(ent + 8) as u64 {
                                fn_11cd8(other, ctx);
                            }
                        }
                        i += 1;
                        if (i as i64) >= rd32(disc(fn_5ac1c()) + 8) as i32 as i64 {
                            break;
                        }
                    }
                }
            }
        }
        fn_08c5c(16, tail);
        let w = sx32(rd32(ctx + 8));
        fn_08b28(rd64(ctx), w)
    }
}

/// 0x114fc: `(ctx)`: the same walk as 0x112c4 with no announcement or tail, through 0x11f04, and without the entry flag test.
#[inline(never)]
#[unsafe(export_name = "rb_fn_114fc")]
#[unsafe(link_section = ".text.ovf.fn_114fc")]
pub unsafe extern "C" fn walk_error_nodes_quiet(ctx: u64) {
    unsafe {
        let c0 = fn_5ac1c();
        let tbl = rd64(((NODE_IO + (c0 << 32)) | 0x2000) + 208);
        let c1 = fn_5ac1c();
        let kind = rd8(disc(c1) + 40) as i8 as i64 as u64;
        if visit_table(tbl, ctx, true) {
            return;
        }
        fn_11f04(fn_5ac1c(), ctx);
        if rd32(disc(fn_5ac1c())) != 0x5043_4647 {
            return;
        }
        let mut i = 0u64;
        if rd32(disc(fn_5ac1c()) + 8) as i32 <= 0 {
            return;
        }
        loop {
            let ent = disc(fn_5ac1c()) + (i << 9) + 32;
            if rd8(ent) == 1 && sx16(rd16(ent + 2) as u64) != u64::MAX {
                let other = sx16(rd16(ent + 2) as u64);
                if fn_5ac1c() != other && kind == rd8(ent + 8) as u64 {
                    fn_11f04(other, ctx);
                }
            }
            i += 1;
            if (i as i64) >= rd32(disc(fn_5ac1c()) + 8) as i32 as i64 {
                break;
            }
        }
    }
}

/// 0x116c0: `(a)`: sets the print mode word to 1 and calls 0xbc28; when that gives 1, sets mode 2 and calls it again. Gives the last answer.
#[inline(never)]
#[unsafe(export_name = "rb_fn_116c0")]
#[unsafe(link_section = ".text.ovf.fn_116c0")]
pub unsafe extern "C" fn run_both_modes(a: u64) -> u64 {
    unsafe {
        wr32(MODE, 1);
        let mut r = fn_0bc28(a);
        if r == 1 {
            wr32(MODE, 2);
            r = fn_0bc28(a);
        }
        r
    }
}

/// 0x11760: clears byte 48 of each of five 168-byte records and calls 0x1173c on the record.
#[inline(never)]
#[unsafe(export_name = "rb_fn_11760")]
#[unsafe(link_section = ".text.ovf.fn_11760")]
pub unsafe extern "C" fn reset_fru_records() -> u64 {
    unsafe {
        let mut r = 0;
        for i in 0..5u64 {
            wr8(FRU_FLAG_BYTES + 168 * i, 0);
            r = fn_1173c(FRU_RECS + 168 * i);
        }
        r
    }
}

/// 0x117e8: `(fmt, ...)`: formats into a 144-byte buffer (0xadcc). Mode 1 sends it through 0x54ecc with "%s", or "++\t%s" unless it starts with `+`;
/// mode 2 calls the hook word with "%s"; any other mode prints nothing. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_117e8")]
#[unsafe(link_section = ".text.ovf.fn_117e8")]
pub unsafe extern "C" fn print_by_mode(fmt: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 144]>::uninit();
        let va = [a1, a2, a3, a4, a5, a6, a7];
        fn_0adcc(buf.as_mut_ptr() as u64, fmt, va.as_ptr() as u64);
        let mode = rd32(MODE);
        let first = core::ptr::read_volatile(buf.as_ptr() as *const u8);
        let b = buf.as_ptr() as u64;
        if mode == 1 {
            fn_54ecc(0, if first == b'+' { S_PLAIN } else { S_PLUS }, b);
        } else if mode == 2 {
            let hook: unsafe extern "C" fn(u64, u64) = core::mem::transmute(rd64(PRINTER_HOOK));
            hook(S_PLAIN, b);
        }
        0
    }
}

/// 0x11b84: prints two blank lines and the analysis banner through 0x117e8 in mode 1, then again in mode 2.
#[inline(never)]
#[unsafe(export_name = "rb_fn_11b84")]
#[unsafe(link_section = ".text.ovf.fn_11b84")]
pub unsafe extern "C" fn print_banner_both_modes() -> u64 {
    unsafe {
        wr32(MODE, 1);
        fn_117e8(S_NL);
        fn_117e8(S_NL);
        fn_117e8(S_BEGIN);
        wr32(MODE, 2);
        fn_117e8(S_NL);
        fn_117e8(S_NL);
        fn_117e8(S_BEGIN)
    }
}

/// 0x11c50: `(a, b)`: 0x112c4 on (a, b) with a printer record (0x57844, word 0, word 1).
#[inline(never)]
#[unsafe(export_name = "rb_fn_11c50")]
#[unsafe(link_section = ".text.ovf.fn_11c50")]
pub unsafe extern "C" fn walk_error_nodes_printf(a: u64, b: u64) -> u64 {
    unsafe {
        let mut rec = [PRINTF, 1u64];
        fn_112c4(a, b, rec.as_mut_ptr() as u64)
    }
}

/// 0x11c94: 0x114fc on a printer record (0x57844, word 0, word 5).
#[inline(never)]
#[unsafe(export_name = "rb_fn_11c94")]
#[unsafe(link_section = ".text.ovf.fn_11c94")]
pub unsafe extern "C" fn walk_error_nodes_quiet_printf() {
    unsafe {
        let mut rec = [PRINTF, 5u64];
        fn_114fc(rec.as_mut_ptr() as u64)
    }
}

/// The three records every chain walk reads: type byte at +5, flags at +4 and +9, and a 32-bit link in the first word.
#[inline(always)]
unsafe fn first_record(node: u64) -> u64 {
    unsafe { link(node, rd32(node_mem(node) + 20)) }
}

/// 0x11cd8: `(node, ctx)`: node -1 means the current one. Prints a heading (0x8c5c) and walks the chain of component records the node's memory
/// header links to: a record without bit 0 of byte 4 gets the printer's warning text; one with bit 2 of byte 9 is skipped; otherwise type
/// 0x10, 0x20, 0x30 and 0x40 (high nibble of byte 5) call 0x8998, 0x8868, 0x857c and 0x845c. Ends with 0x8b28 on the printer record.
#[inline(never)]
#[unsafe(export_name = "rb_fn_11cd8")]
#[unsafe(link_section = ".text.ovf.fn_11cd8")]
pub unsafe extern "C" fn dump_node_records(node: u64, ctx: u64) -> u64 {
    unsafe {
        let node = if node == u64::MAX { sx16(fn_5ac1c()) } else { node };
        fn_08c5c(1, S_ERRNODE, node, node);
        let mut p = first_record(node);
        while p != 0 {
            if rd8(p + 4) & 1 == 0 {
                let print: unsafe extern "C" fn(u64) = core::mem::transmute(rd64(ctx));
                print(S_REMOTE_A);
            } else if rd8(p + 9) & 4 == 0 {
                match rd8(p + 5) & 0xf0 {
                    0x10 => fn_08998(p, ctx),
                    0x20 => fn_08868(p, ctx),
                    0x30 => fn_0857c(p, ctx),
                    0x40 => fn_0845c(p, ctx),
                    _ => {}
                }
            }
            p = next_rec(p);
        }
        let w = sx32(rd32(ctx + 8));
        fn_08b28(rd64(ctx), w)
    }
}

/// 0x11f04: `(node, ctx)`: the chain walk of 0x11cd8 with no heading or tail; types 0x10, 0x20 and 0x40 call 0x9680, 0x9578 and 0x947c with the node,
/// the record and `ctx`; type 0x30 does nothing.
#[inline(never)]
#[unsafe(export_name = "rb_fn_11f04")]
#[unsafe(link_section = ".text.ovf.fn_11f04")]
pub unsafe extern "C" fn dump_node_records_quiet(node: u64, ctx: u64) {
    unsafe {
        let node = if node == u64::MAX { sx16(fn_5ac1c()) } else { node };
        let mut p = first_record(node);
        while p != 0 {
            if rd8(p + 4) & 1 == 0 {
                let print: unsafe extern "C" fn(u64) = core::mem::transmute(rd64(ctx));
                print(S_REMOTE_B);
            } else if rd8(p + 9) & 4 == 0 {
                match rd8(p + 5) & 0xf0 {
                    0x10 => { fn_09680(node, p, ctx); }
                    0x20 => { fn_09578(node, p, ctx); }
                    0x40 => { fn_0947c(node, p, ctx); }
                    _ => {}
                }
            }
            p = next_rec(p);
        }
    }
}

/// 0x11910: `(node, req)`: needs the node's header word to read 0xbeedbabe (else prints a warning and gives 0) and 0xf688 to agree. Walks the
/// node's chain (0x45884 gives its head, 0xf284 visits each record); a visit that gives anything but 1 ends with that answer. With `req` zero it
/// first clears the bytes listed in a 31-pointer table and raises the byte at the current-pointer word to at least 90 when the node's limit
/// halfword is zero; with `req` set it fills the request record (type 286 when the pointer's byte is set, then 1000) instead. Gives 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_11910")]
#[unsafe(link_section = ".text.ovf.fn_11910")]
pub unsafe extern "C" fn probe_node_chain(node: u64, req: u64) -> u64 {
    unsafe {
        let hdr = rd64(node_mem(node));
        wr16(CUR_NODE16, node as u16);
        if hdr != 0xbeed_babe {
            fn_57844(S_KLCONFIG);
            return 0;
        }
        if fn_0f688() == 0 {
            return 0;
        }
        let head = fn_45884(link(node, rd32(node_mem(node) + 20)), 17);
        let cur = rd64(CUR_PTR);
        if req == 0 {
            for i in 0..31u64 {
                let p = rd64(NODE_PTRS + 8 * i);
                if p != 0 {
                    wr8(p, 0);
                }
            }
            if cur != 0 {
                let lim = rd16(NODE_LIMITS + 2 * node) as i16;
                let mut v = rd8(cur);
                if lim == 0 {
                    if v < 90 {
                        v = 90;
                    }
                    wr8(cur, v);
                }
                wr8(cur, v);
            }
        } else {
            wr8(req + 64, 0);
            wr64(req + 56, 0);
            wr16(req + 50, node as u16);
            if cur != 0 && rd8(cur) != 0 {
                wr32(req + 4, 0);
                wr32(req, 286);
                wr8(req + 48, rd8(cur));
                fn_0f594(req);
            }
            wr32(req, 1000);
            let h = rd16(head + 14) as i16 as i32;
            wr8(req + 48, 0);
            wr32(req + 4, h as u32);
        }
        fn_0f3b4(node, req);
        if head == 0 {
            return 1;
        }
        let mut p = head;
        loop {
            let r = fn_0f284(p, req);
            if r != 1 {
                return r;
            }
            p = next_rec(p);
            if p == 0 {
                return 1;
            }
        }
    }
}

/// The two flag bits of a pair of 0x3f80 reads, as 0x55738 and 0x54f1c take them: bit 17 of the first and bit 16 of the second.
#[inline(always)]
unsafe fn mode_bits() -> u64 {
    unsafe {
        let a = fn_03f80();
        let b = fn_03f80();
        ((a >> 49) & 1) | (((b >> 48) & 1) << 1)
    }
}

/// 0x12100: `(args)`: the forced error dump command. Option 1 (0x32cbc) dumps the current node through 0x11f04 and 0x11cd8 between two printed
/// lines, option 2 walks all nodes (0x11c94, 0x11c50). With the argument block's flag word zero it passes the mode bits to 0x55738 and 0x54f1c
/// and prints the cache-mode line (0x5340); option 1 ends in 0x385b4 and option 2 in 0x381f0. Any other option prints a usage line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_12100")]
#[unsafe(link_section = ".text.ovf.fn_12100")]
pub unsafe extern "C" fn force_error_dump(args: u64) -> u64 {
    unsafe {
        let opt = fn_32cbc(args);
        if opt == 1 {
            let n = sx16(fn_5ac1c());
            if rd64(node_mem(n)) != 0xbeed_babe {
                return fn_57844(S_KLCONFIG);
            }
            let mut rec = [PRINTF, 5u64];
            let r = rec.as_mut_ptr() as u64;
            fn_57844(S_FRU_BEGIN);
            fn_11f04(n, r);
            fn_11cd8(n, r);
            fn_57844(S_FRU_END);
            if rd32(rd64(args + 8)) == 0 {
                fn_55738(mode_bits());
                fn_54f1c(mode_bits());
                fn_05340(2, 209, S_CAC);
            }
            fn_385b4(n, PRINTF)
        } else if opt == 2 {
            fn_11c94();
            fn_11c50(S_FRU_BEGIN, S_FRU_END);
            if rd32(rd64(args + 8)) == 0 {
                fn_55738(mode_bits());
                fn_54f1c(mode_bits());
                fn_05340(2, 210, S_CAC);
            }
            fn_381f0(PRINTF)
        } else {
            fn_57844(S_INVALID)
        }
    }
}

/// 0x129a4: `(args, flags)`: shows PROM variables. Bit 1 of `flags` reads a variable name (0x32560), bit 2 a node (0x32cbc, else the current one).
/// Opens the node's log (0x1bc5c, 0x1642c); with a name it looks it up (0x16320, 0x16194) and prints "name value" or "Variable not set"; without one it
/// prints every entry, stepping with 0x12820, and gives the step's negative end. A failed open gives its error.
#[inline(never)]
#[unsafe(export_name = "rb_fn_129a4")]
#[unsafe(link_section = ".text.ovf.fn_129a4")]
pub unsafe extern "C" fn show_prom_variables(args: u64, flags: u64) -> u64 {
    unsafe {
        let mut name = MaybeUninit::<[u8; 32]>::uninit();
        let mut value = MaybeUninit::<[u8; 160]>::uninit();
        let mut ctx = MaybeUninit::<[u64; 18]>::uninit();
        let (n, v, c) = (name.as_mut_ptr() as u64, value.as_mut_ptr() as u64, ctx.as_mut_ptr() as u64);
        if flags & 2 != 0 {
            fn_32560(args, n);
        }
        let node = if flags & 4 == 0 { fn_5ac1c() } else { fn_32cbc(args) };
        let r = fn_1bc5c(c, sx16(node), 4);
        if r < 0 {
            return r as u64;
        }
        let r = fn_1642c(c, 0);
        if r < 0 {
            return r as u64;
        }
        if flags & 2 != 0 {
            if fn_16320(c, n, 0) < 0 || fn_16194(c, n, v) < 0 {
                return fn_57844(S_NOT_SET);
            }
            return fn_57844(S_VARFMT, n, v);
        }
        loop {
            if fn_16194(c, n, v) >= 0 {
                fn_57844(S_VARFMT, n, v);
            }
            let r = fn_12820(c, 0);
            if r < 0 {
                return r as u64;
            }
        }
    }
}

/// 0x12bc4: `(args, flags)`: removes a PROM variable: reads a name (0x32560) and a node as 0x129a4 does. When the argument block's flag word is zero and the node is
/// the current one it prints a refusal and gives that print's answer; otherwise 0x2c8d8, 0x55030 and 0x2c2d4 do the removal.
#[inline(never)]
#[unsafe(export_name = "rb_fn_12bc4")]
#[unsafe(link_section = ".text.ovf.fn_12bc4")]
pub unsafe extern "C" fn unset_prom_variable(args: u64, flags: u64) -> u64 {
    unsafe {
        let mut st = 0u32;
        let mut name = MaybeUninit::<[u8; 32]>::uninit();
        let n = name.as_mut_ptr() as u64;
        fn_32560(args, n);
        let node = if flags & 4 != 0 { fn_32cbc(args) } else { fn_5ac1c() };
        let flag = rd32(rd64(args + 8));
        let node = sx16(node);
        if flag == 0 && fn_5ac1c() == node {
            return fn_57844(S_CANT_UNSET);
        }
        fn_2c8d8(node, &mut st as *mut u32 as u64);
        fn_55030(node, n, 4);
        fn_2c2d4(node, sx32(core::ptr::read_volatile(&st)))
    }
}

/// Prints a promlog error line for a failed call, then lets the caller finish with -1.
#[inline(always)]
unsafe fn promlog_error(msg: u64, r: i64) {
    unsafe {
        let e = fn_1c09c(r as u64);
        fn_57844(msg, e);
    }
}

/// 0x12c94: `(ctx)`: compacts the PROM log: frees a window of entries (0x1be78), then copies each live entry (kinds 0 and 1 of bits 30:29 of the entry's
/// header word) to a new place (0x2ac3c reads, 0x1be24 writes), dropping the rest (0x12820). A header of kind 3 ends the log: it is rewritten from the
/// descriptor (0xa630) with the magic "PLOG" and the counter plus one (0xa588), then 0xa5fc and 0x1257c finish. A failure prints a line and
/// 0x164c4's text; gives the last status, negative on failure.
#[inline(never)]
#[unsafe(export_name = "rb_fn_12c94")]
#[unsafe(link_section = ".text.ovf.fn_12c94")]
pub unsafe extern "C" fn compact_prom_log(ctx: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 144]>::uninit();
        let mut hdr = MaybeUninit::<[u8; 32]>::uninit();
        let mut out = MaybeUninit::<[u8; 32]>::uninit();
        let (b, h, o) = (buf.as_mut_ptr() as u64, hdr.as_mut_ptr() as u64, out.as_mut_ptr() as u64);
        let lo = rd32(ctx + 112) as i32;
        let hi = rd32(ctx + 104) as i32;
        let bits = hi.wrapping_sub(lo).wrapping_add(1) as u32 & 31;
        let mut s1 = fn_1be78(ctx, ((1u32 << bits) as i32) as i64 as u64);
        if s1 >= 0 {
            let mut s2 = rd32(ctx + 124) as i32;
            wr32(ctx + 132, rd32(ctx + 116));
            loop {
                s1 = fn_12b14(ctx);
                if s1 < 0 {
                    break;
                }
                let t2 = rd32(ctx + 136);
                let kind = (t2 >> 29) & 3;
                if kind == 3 {
                    s1 = fn_0a630(ctx, sx32(rd32(ctx + 112)), h);
                    if s1 < 0 {
                        break;
                    }
                    fn_47364(o, 255, 28);
                    let counter = rd32(h + 24);
                    wr32(o + 20, 1);
                    wr32(o + 16, 0x504c_4f47);
                    wr32(o + 24, counter.wrapping_add(1));
                    let a = 1i32.wrapping_sub(rd32(ctx + 112) as i32) as i64 as u64;
                    s1 = fn_0a588(ctx, a, o);
                    if s1 < 0 {
                        break;
                    }
                    fn_0a5fc(ctx);
                    s1 = fn_1257c(ctx);
                    break;
                }
                if t2 >> 31 != 0 && kind < 2 {
                    let n = (((t2 >> 16) & 0x7f) + ((t2 >> 24) & 0xf) + 2) as u64;
                    let r = fn_2ac3c(ctx, sx32(rd32(ctx + 132)), b, n);
                    if r < 0 {
                        promlog_error(S_PROMLOG_READ, r);
                        s1 = -1;
                        break;
                    }
                    let r = fn_1be24(ctx, s2 as i64 as u64, b, n);
                    if r < 0 {
                        promlog_error(S_PROMLOG_READ, r);
                        s1 = -1;
                        break;
                    }
                    s2 = (s2.wrapping_add(n as i32).wrapping_add(3)) & -4;
                }
                s1 = fn_12820(ctx, 98);
                if s1 < 0 {
                    break;
                }
            }
        }
        if s1 < 0 {
            let e = fn_164c4(s1 as u64);
            fn_57844(S_PROMLOG_FAILED, e);
        }
        s1
    }
}

/// 0x13010: `(ctx)`: deletes the current promlog entry: gives the status of 0x12b14 when negative, -6 for a header of kind 3, otherwise clears the
/// header's top bit and writes it back (0x1be24) and gives 0; a failed write prints a line and gives -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13010")]
#[unsafe(link_section = ".text.ovf.fn_13010")]
pub unsafe extern "C" fn delete_prom_log_entry(ctx: u64) -> i64 {
    unsafe {
        let r = fn_12b14(ctx);
        if r < 0 {
            return r;
        }
        let w = rd32(ctx + 136);
        if (w >> 29) & 3 == 3 {
            return -6;
        }
        let a = sx32(rd32(ctx + 132));
        wr32(ctx + 136, w & 0x7fff_ffff);
        let r = fn_1be24(ctx, a, ctx + 136, 2);
        if r < 0 {
            promlog_error(S_PROMLOG_DELETE, r);
            return -1;
        }
        0
    }
}

/// 0x13434: `(a, b, c)`: runs 0x12ec8; on 0 or -8 (after 0x12c94 has compacted the log without error) it finishes with 0x130c0 (a, b, c, 2, 1).
/// Any other answer is the result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13434")]
#[unsafe(link_section = ".text.ovf.fn_13434")]
pub unsafe extern "C" fn write_prom_log(a: u64, b: u64, c: u64) -> i64 {
    unsafe {
        let r = fn_12ec8(a, b, c);
        if r != 0 {
            if r != -8 {
                return r;
            }
            let v = fn_12c94(a);
            if v < 0 {
                return v;
            }
        }
        fn_130c0(a, b, c, 2, 1)
    }
}

/// 0x135a0: `(args, flags)`: sets a PROM variable. Bit 0 of `flags` reads the value (0x32560), bit 1 the name, bit 2 the node. With the argument block's flag word
/// zero and the current node it refuses (prints and gives the print's answer). Without a value it prompts and reads one (0x37f90; nothing read gives 0);
/// then 0x2c8d8, 0x55104 and 0x2c2d4 store it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_135a0")]
#[unsafe(link_section = ".text.ovf.fn_135a0")]
pub unsafe extern "C" fn set_prom_variable(args: u64, flags: u64) -> u64 {
    unsafe {
        let mut st = 0u32;
        let mut value = MaybeUninit::<[u8; 128]>::uninit();
        let mut name = MaybeUninit::<[u8; 56]>::uninit();
        let (v, n) = (value.as_mut_ptr() as u64, name.as_mut_ptr() as u64);
        if flags & 1 != 0 {
            fn_32560(args, v);
        }
        if flags & 2 != 0 {
            fn_32560(args, n);
        }
        let node = if flags & 4 == 0 { fn_5ac1c() } else { fn_32cbc(args) };
        if rd32(rd64(args + 8)) == 0 && fn_5ac1c() == sx16(node) {
            return fn_57844(S_CANT_SET);
        }
        if flags & 1 == 0 {
            fn_57844(S_SET_TO, n);
            let r = fn_37f90(v, 128);
            if r == 0 {
                return 0;
            }
        }
        let node = sx16(node);
        fn_2c8d8(node, &mut st as *mut u32 as u64);
        fn_55104(node, n, v, 4);
        fn_2c2d4(node, sx32(core::ptr::read_volatile(&st)))
    }
}

/// Asks "Clear all logs?" and reads one answer with a ten-second wait; true for `y` or `Y`.
#[inline(always)]
unsafe fn confirm_clear(only_vars: bool) -> bool {
    unsafe {
        let mut ans = MaybeUninit::<[u8; 4]>::uninit();
        fn_57844(S_CLEAR_ASK, if only_vars { S_EMPTY } else { S_ENVS });
        let got = fn_57558(ans.as_mut_ptr() as u64, 4, 10_000_000, S_DEFAULT_N);
        let c = core::ptr::read_volatile(ans.as_ptr() as *const u8);
        got != 0 && (c == b'y' || c == b'Y')
    }
}

/// 0x136e4: `(args, flags)`: clears every node's PROM log. With the argument block's flag word zero it refuses. Otherwise it prints three warning
/// lines and asks (bit 0 of `flags` limits it to variables), then for each discovery entry of the current kind (type 1, same byte 8 as the first
/// entry's) opens the node's log (0x1bc5c, 20 words with bit 0, else 5), reports a failure with the entry's byte 44, and closes (0x2c8d8, 0x2c2d4).
#[inline(never)]
#[unsafe(export_name = "rb_fn_136e4")]
#[unsafe(link_section = ".text.ovf.fn_136e4")]
pub unsafe extern "C" fn clear_all_prom_logs(args: u64, flags: u64) -> u64 {
    unsafe {
        let me = fn_5ac1c();
        if rd32(rd64(args + 8)) == 0 {
            return fn_57844(S_CANT_INIT_ALL);
        }
        fn_57844(S_NEED_NUMALINK);
        fn_57844(S_WILL_CLEAR);
        fn_57844(S_IDS);
        let only = flags & 1 != 0;
        if !confirm_clear(only) {
            return fn_57844(S_ABORTED);
        }
        let blk = disc(me);
        let mut count = rd32(blk + 8) as i32 as i64;
        let kind = rd8(blk + 40) as i8 as i64;
        if count > 0 {
            let mut st = 0u32;
            let mut ctx = MaybeUninit::<[u64; 18]>::uninit();
            let words = if only { 20 } else { 5 };
            let mut e = blk;
            let mut i = 0i64;
            loop {
                if rd8(e + 32) == 1 && kind == rd8(e + 40) as i64 {
                    let nd = sx16(rd16(e + 34) as u64);
                    fn_2c8d8(nd, &mut st as *mut u32 as u64);
                    if fn_1bc5c(ctx.as_mut_ptr() as u64, nd, words) < 0 {
                        fn_57844(S_LOG_ERR, rd8(e + 44) as u64);
                    }
                    fn_2c2d4(nd, sx32(core::ptr::read_volatile(&st)));
                    count = rd32(blk + 8) as i32 as i64;
                }
                i += 1;
                if i >= count {
                    break;
                }
                e += 512;
            }
        }
        fn_57844(S_ALL_CLEARED)
    }
}

/// 0x139b0: `(args, flags)`: clears one node's PROM log (node by bit 2 of `flags`, else the current one). With the flag word zero and the current
/// node it refuses; otherwise it asks as 0x136e4 does and, on `y`, opens the log (20 words with bit 0, else 5) and prints "Done" when that works.
#[inline(never)]
#[unsafe(export_name = "rb_fn_139b0")]
#[unsafe(link_section = ".text.ovf.fn_139b0")]
pub unsafe extern "C" fn clear_prom_log(args: u64, flags: u64) -> u64 {
    unsafe {
        let mut st = 0u32;
        let mut ctx = MaybeUninit::<[u64; 18]>::uninit();
        let node = if flags & 4 != 0 { fn_32cbc(args) } else { fn_5ac1c() };
        if rd32(rd64(args + 8)) == 0 && fn_5ac1c() == sx16(node) {
            return fn_57844(S_CANT_INIT);
        }
        let only = flags & 1 != 0;
        if !confirm_clear(only) {
            return fn_57844(S_ABORTED);
        }
        let node = sx16(node);
        fn_2c8d8(node, &mut st as *mut u32 as u64);
        if fn_1bc5c(ctx.as_mut_ptr() as u64, node, if only { 20 } else { 5 }) >= 0 {
            fn_57844(S_DONE);
        }
        fn_2c2d4(node, sx32(core::ptr::read_volatile(&st)))
    }
}

/// 0x13b7c: `(p)`: sets bit 18 of the status register (0x3f80, 0x3f74) and calls 0x5464 on `p`. With `p` zero it builds one from the current node:
/// its window at 0xa800000000000000 or'd with 0x3fff000, less 0x10000 when the register at 0x9200000001000020 is non-zero.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13b7c")]
#[unsafe(link_section = ".text.ovf.fn_13b7c")]
pub unsafe extern "C" fn set_status_and_call(p: u64) -> u64 {
    unsafe {
        let mut p = p;
        if p == 0 {
            let n = fn_5ac1c();
            let r = rd64(BAD_ADDR_REG);
            p = ((n << 32).wrapping_add(0xa800_0000_0000_0000)) | 0x03ff_f000;
            if r != 0 {
                p = p.wrapping_add(0xffff_ffff_ffff_0000);
            }
        }
        let sr = fn_03f80();
        fn_03f74(sr | 0x4_0000);
        fn_05464(p)
    }
}

/// 0x13c08: `(args, flag)`: 0x13b7c on the node 0x32cbc reads from `args`, or on 0 when `flag` is zero.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13c08")]
#[unsafe(link_section = ".text.ovf.fn_13c08")]
pub unsafe extern "C" fn set_status_command(args: u64, flag: u64) -> u64 {
    unsafe {
        let a = if flag != 0 { fn_32cbc(args) } else { 0 };
        fn_13b7c(a)
    }
}

/// 0x13d64: `(args, flag)`: with `flag` calls 0x36ffc on the node 0x32cbc reads and the block's second word; without it zeroes the word at +32 of
/// that block's pointer and clears bit 14 of the status register.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13d64")]
#[unsafe(link_section = ".text.ovf.fn_13d64")]
pub unsafe extern "C" fn status_bit_command(args: u64, flag: u64) -> u64 {
    unsafe {
        if flag != 0 {
            let n = fn_32cbc(args);
            return fn_36ffc(n, rd64(args + 8));
        }
        let p = rd64(args + 8);
        wr64(p + 32, 0);
        let sr = fn_03f80();
        fn_03f74(sr & 0xffff_ffff_ffff_bfff)
    }
}

/// 0x13dbc: `(args, flag)`: with `flag` calls 0x3fa4 on the node 0x32cbc reads; without it prints whether bit 16 of the status register is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13dbc")]
#[unsafe(link_section = ".text.ovf.fn_13dbc")]
pub unsafe extern "C" fn verbose_command(args: u64, flag: u64) -> u64 {
    unsafe {
        if flag != 0 {
            let n = fn_32cbc(args);
            return fn_03fa4(sx32(n as u32));
        }
        let sr = fn_03f80();
        fn_57844(S_VERBOSE, if (sr >> 16) & 1 == 0 { S_OFF } else { S_ON })
    }
}
