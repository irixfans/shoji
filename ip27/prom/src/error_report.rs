//! error_report subsystem. Offsets of every function: subsystems.tsv.

#![allow(clippy::missing_safety_doc, dead_code, unused_assignments, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// Run `$body` with the bus-error catcher armed; a fault reading the Hub prints `$msg` instead.
macro_rules! guarded {
    ($hub:expr, $msg:expr, $body:block) => {{
        let mut jb = MaybeUninit::<[u64; 13]>::uninit();
        let mut old = MaybeUninit::<u64>::uninit();
        if (names::set_handler(jb.as_mut_ptr() as u64, old.as_mut_ptr() as u64) as i64) == 0 $body else {
            report_read_fault($hub, $msg);
        }
        names::set_handler_plain(rd64(old.as_ptr() as u64));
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

// Hub register offsets from a node's window (the local node's is 0x9200_0000_0100_0000, its nasid in
// bits 32 and up). Names are those of the public SN0 headers, matched by offset (a software
// expectation).
const PI_ERR_INT_PEND: u64 = 0x400;

const PI_ERR_STATUS0_A: u64 = 0x430;

const PI_ERR_STATUS1_A: u64 = 0x440;

const PI_ERR_STATUS0_B: u64 = 0x450;

const PI_ERR_STATUS1_B: u64 = 0x460;

const MD: u64 = 0x20_0000;

const MD_DIR_ERROR: u64 = 0x50;

const MD_MEM_ERROR: u64 = 0x60;

const MD_PROTOCOL_ERR: u64 = 0x70;

const MD_MISC_ERROR: u64 = 0x80;

const IIO: u64 = 0x40_0000;

const IIO_WSTAT: u64 = 0x8;

const IIO_IOPRB_0: u64 = 0x198; // nine, eight bytes apart

const IIO_ICRB_A: u64 = 0x400; // fifteen entries 0x20 apart; B at +8 and C at +0x10 of each

const IIO_ICRB_B: u64 = 0x408;

const IIO_ICRB_C: u64 = 0x410;

const IIO_IBLS_0: u64 = 0x1_0000; // block-transfer engine 0 (IBLS, IBSA, IBDA); engine 1 is +0x10000

const NI: u64 = 0x60_0000;

const NI_VECTOR_STATUS: u64 = 0x300;

const NI_PORT_ERROR: u64 = NI + 0x8008;

const ICRB_COUNT: u64 = 15;

const GOT_PI_ERR_INT_PEND: i64 = -29880; // window + 0x400

const GOT_NI_PORT_ERROR: i64 = -30632; // window + 0x60_8008

const GOT_MD_MEM_ERROR: i64 = -29872; // window + 0x20_0060

const GOT_MD_MISC_ERROR: i64 = -29864; // window + 0x20_0080

const GOT_MD_PROTOCOL_ERR: i64 = -29856; // window + 0x20_0070

const GOT_MD_DIR_ERROR: i64 = -29848; // window + 0x20_0050

const GOT_IIO_BASE: i64 = -29840; // window + 0x40_0000

const GOT_IIO_ICRB_END: i64 = -29832; // window + 0x40_01e0: stops the 0x20-stride ICRB walk

const MSG_IO: (u64, u64) = (1592, 1648);

const MSG_NI: (u64, u64) = (1712, 1768);

const MSG_MD: (u64, u64) = (1472, 1528);

const MSG_PI: (u64, u64) = (1352, 1408);

/// One entry of the PROM's pointer table, addressed from SGI's global pointer: a register address
/// or the start of a text block. Read in place, as SGI's code does.
#[inline(always)]
unsafe fn got<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nostack, readonly, pure)) };
    v
}

/// `v`, hidden from the optimiser so a base address stays in a register and the loads that follow
/// keep their small displacements, as SGI's do.
#[inline(always)]
fn opaque(mut v: u64) -> u64 {
    unsafe { asm!("# {0}", inout(reg) v, options(pure, nomem, nostack)) };
    v
}

#[inline(always)]
fn count_bits(mut v: u64) -> u64 {
    let mut n = 0;
    while v != 0 {
        v &= v - 1;
        n += 1;
    }
    n
}

/// The two lines SGI prints when a Hub register read faults.
#[inline(always)]
unsafe fn report_read_fault(hub: u64, msg: (u64, u64)) {
    unsafe {
        names::console_printf(got::<GOT_MESSAGES>() + msg.0, (hub >> 32) & 0xff);
        names::console_printf(got::<GOT_MESSAGES>() + msg.1, 0);
    }
}

// SGI's text, read in place through the PROM's pointer table (gp-relative): the failure messages
// and the keywords the command-text splitter compares against.
const GOT_MESSAGES: i64 = -31080;

/// SGI's code reaches its flash through the mapped window; strings are read in place from there.
const FLASH: u64 = 0xc000_0000_1fc0_0000;

/// Hub window of node 0 for the memory-and-directory registers; the node number goes in bits 39:32.
const MD_BASE: u64 = 0x9200_0000_01a0_0000;

const STR_ERRORS_AT: u64 = STR_POOL_A + 0x5010;

const STR_ERRORS_AT_VALUE: u64 = STR_POOL_A + 0x4ff0;

const STR_POOL_A: u64 = 0x5dfe8;

/// PROM text and tables are read through the mapped window at 0xc000_0000_1fc0_0000 + flash offset.
const TEXT: u64 = 0xc000_0000_1fc6_dfe8;

const TEXT_B: u64 = 0xc000_0000_1fc5_dfe8;

const TABLE: u64 = 0xc000_0000_1fcd_4cc8;

#[inline(always)]
unsafe fn lw(a: u64) -> u64 {
    unsafe { rd32(a) as i32 as i64 as u64 }
}

/// 0x817c's name loop: prints the table entry (at `TABLE` + `off`) of each of the low `n` bits of `bits`.
#[inline(always)]
unsafe fn bit_names(bits: u64, off: u64, n: u64) {
    unsafe {
        for i in 0..n {
            if bits & (1 << i) != 0 {
                names::log_message_at_level(5, TEXT + 2464, rd64(TABLE + off + 8 * i));
            }
        }
    }
}

/// Base of the string pool the printf-style calls read their formats from (flash text through the mapped window).
const K: u64 = 0xC000_0000_1FC6_DFE8;

/// A second pool base for the strings at 0x1fc6xxxx.
const G: u64 = 0xC000_0000_1FC6_5FE8;

/// The pool base 0x1fc5dfe8, whose offset 1020 holds a lone newline.
const H: u64 = 0xC000_0000_1FC5_DFE8;

/// A node record's component table lives in node memory; entries carry a 32-bit offset that is added to the node's nasid bits.
const TAG: u64 = 0x9600_0000_0000_0000;

const MASK: u64 = 0x0000_00ff_ffff_ffff;

const SLOTS: u64 = CELL + 0xb3a0;

#[inline(always)]
fn sx(v: u32) -> u64 {
    v as i32 as i64 as u64
}

/// The node address a table word names: offset plus the node's own nasid bits, forced into node memory.
#[inline(always)]
unsafe fn comp(base: u64, hi: u64, off: u64) -> u64 {
    (sx(unsafe { rd32(base + off) }).wrapping_add(hi) & MASK) | TAG
}

/// Calls `each(entry, hi)` for every component of `node`; the count is read again after an entry that ran a handler.
#[inline(always)]
unsafe fn walk(node: u64, mut each: impl FnMut(u64, u64) -> bool) {
    let hi = ((node >> 32) & 0xff) << 32;
    let mut n = unsafe { rd8(node + 23) } as u64;
    let mut i = 0u64;
    if n == 0 {
        return;
    }
    loop {
        let e = unsafe { comp(node, hi, 36 + 4 * i) };
        if each(e, hi) {
            n = unsafe { rd8(node + 23) } as u64;
        }
        i += 1;
        if i >= n {
            break;
        }
    }
}

/// The PROM's RAM data block, and the five 168-byte slots at +0xb3a0.
const CELL: u64 = 0xC000_0000_1FCD_DDD0;

/// Where a node's own registers and memory show through an uncached window.
const NODE_IO: u64 = 0x9600_0000_0000_0000;

const MODE: u64 = win(0x1fcd_0000 + 19656 + 21708);

const PRINTER_HOOK: u64 = win(0x1fce_0000 + 24016 + 14056);

const CUR_NODE16: u64 = win(0x1fce_0000 + 24016 + 14192);

const CUR_PTR: u64 = win(0x1fce_0000 + 24016 + 12696);

const FRU_RECS: u64 = win(0x1fce_0000 + 24016 + 13216);

const FRU_FLAG_BYTES: u64 = win(0x1fce_0000 - 8752 + 0x1_0000 - 19504);

const NODE_PTRS: u64 = win(0x1fce_0000 - 8752 + 0x1_0000 - 20312);

const NODE_LIMITS: u64 = win(0x1fce_0000 - 8752 + 0x1_0000 - 18704);

/// 0x57844, which a free link moves.
fn printf() -> u64 {
    crate::code_at!(0x57844, names::console_printf) as u64
}

const S_NL: u64 = win(0x1fc6_0000 - 8216 + 1020);

const S_BEGIN: u64 = win(0x1fc7_0000 - 8216 + 24168);

const S_PLUS: u64 = win(0x1fc7_0000 - 8216 + 24160);

const S_PLAIN: u64 = win(0x1fc6_0000 - 8216 + 13064);

const S_ERRNODE: u64 = win(0x1fc7_0000 - 8216 + 2080);

const S_REMOTE_A: u64 = win(0x1fc7_0000 - 8216 + 2112);

const S_REMOTE_B: u64 = win(0x1fc7_0000 - 8216 + 1288);

const S_KLCONFIG: u64 = win(STR_BASE + 18328);

const S_INVALID: u64 = win(STR_BASE + 18392);

const S_FRU_BEGIN: u64 = win(STR_BASE + 16888);

const S_FRU_END: u64 = win(STR_BASE + 16936);

const S_CAC: u64 = win(STR_BASE + 18368);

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
            if quiet { names::dump_node_records_quiet(n, ctx) } else { names::dump_node_records(n, ctx); }
            i += 1;
        }
        true
    }
}

/// The three records every chain walk reads: type byte at +5, flags at +4 and +9, and a 32-bit link in the first word.
#[inline(always)]
unsafe fn first_record(node: u64) -> u64 {
    unsafe { link(node, rd32(node_mem(node) + 20)) }
}

/// The two flag bits of a pair of 0x3f80 reads, as 0x55738 and 0x54f1c take them: bit 17 of the first and bit 16 of the second.
#[inline(always)]
unsafe fn mode_bits() -> u64 {
    unsafe {
        let a = names::get_f0();
        let b = names::get_f0();
        ((a >> 49) & 1) | (((b >> 48) & 1) << 1)
    }
}

const MASK40: u64 = 0xff_ffff_ffff;

/// A node's discovery table: count at +8, 512-byte entries from +32.
const DISC: u64 = 0xa800_0000_01b0_0000;

/// A pointer into the PROM's mapped window.
#[inline(always)]
const fn win(p: u64) -> u64 {
    0xc000_0000_0000_0000 + p
}

const STR_BASE: u64 = 0x1fc6_0000 + 24552;

const UNCACHED: u64 = 0x9600_0000_0000_0000;

const M40: u64 = 0xFF_FFFF_FFFF;

/// The PROM's RAM data through the mapped window; the settings' pointers sit at fixed offsets from it.
const DATA: u64 = 0xc000_0000_1fce_5dd0;

const NODE: u64 = 0x9600_0000_0000_0000;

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

/// Reads the setting byte at `p` into the record's +48 and has 0x0f594 store the record, when `p` is set.
#[inline(always)]
unsafe fn log_byte(rec: u64, p: u64) {
    unsafe {
        if p != 0 {
            wr8(rec + 48, rd8(p));
            names::store_record(rec);
        }
    }
}



/// 0x6aa0: `(rec, cfg)`: prints a part (at `rec`+88 or `rec`+8 by bit 0 of the config word at +12): its first word's bits by name, then each of eight slots
/// that has flag bit 5 and a nonzero word, and the three words at +12, +4 and +8 when bit 9 of the word at +12 is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_06aa0")]
#[unsafe(link_section = ".text.fn_06aa0")]
pub unsafe extern "C" fn dump_part(rec: u64, cfg: u64) {
    unsafe {
        let p = if rd32(cfg + 12) & 1 != 0 { rec + 88 } else { rec + 8 };
        let names = TEXT_B + 0x109a0;
        names::log_message_at_level(3, TEXT + 6072);
        let w = lw(p);
        if w != 0 {
            names::log_message_at_level(4, TEXT + 6112, w);
            for i in 0..32 {
                if (w >> i) & 1 != 0 {
                    names::log_message_at_level(5, names, rd64(TABLE + 10640 + 8 * i));
                }
            }
        }
        let mut s = p;
        let mut idx = 8;
        loop {
            if rd32(s + 48) & 0x20 != 0 {
                let f = lw(s + 16);
                if f != 0 {
                    if f & !0xf8 != 0 {
                        names::log_message_at_level(4, TEXT + 6152, idx, f);
                        for i in 0..19 {
                            if (f >> i) & 1 != 0 {
                                names::log_message_at_level(5, names, rd64(TABLE + 10896 + 8 * i));
                            }
                        }
                    } else {
                        names::log_message_at_level(52, TEXT + 6152, idx, f);
                    }
                }
            }
            s += 4;
            idx += 1;
            if s == p + 32 {
                break;
            }
        }
        let c = lw(p + 12);
        if c & 0x200 != 0 {
            names::log_message_at_level(20, TEXT + 6192, c);
            names::log_message_at_level(20, TEXT + 6232, lw(p + 4));
            names::log_message_at_level(20, TEXT + 6280, lw(p + 8));
        }
    }
}

/// 0x6e3c: `(rec)`: with bits 63 and 2 of the word at +8 set, prints it and the names of its low four bits; then prints the word at +16 (a mask: byte 0,
/// 1 and 2 as numbers when nonzero, bits 24-37 by name).
#[inline(never)]
#[unsafe(export_name = "rb_fn_06e3c")]
#[unsafe(link_section = ".text.fn_06e3c")]
pub unsafe extern "C" fn dump_mask(rec: u64) {
    unsafe {
        let flags = rd64(rec + 8);
        if flags & 0x8000_0000_0000_0004 == 0x8000_0000_0000_0004 {
            names::log_message_at_level(4, TEXT + 5288, flags);
            for i in 0..4 {
                if flags & (1 << i) != 0 {
                    names::log_message_at_level(5, TEXT + 2464, rd64(TABLE + 10304 + 8 * i));
                }
            }
        }
        let w = rd64(rec + 16);
        if w == 0 {
            return;
        }
        let quiet = w & (0x3eff << 24) == 0;
        names::log_message_at_level(if quiet { 36 } else { 4 }, TEXT + 5328, w);
        if w & 0xff != 0 {
            names::log_message_at_level(37, TEXT + 5368, w & 0xff);
        }
        if (w >> 8) & 0xff != 0 {
            names::log_message_at_level(37, TEXT + 5408, (w >> 8) & 0xff);
        }
        if (w >> 16) & 0xff != 0 {
            names::log_message_at_level(37, TEXT + 5448, (w >> 16) & 0xff);
        }
        let level = if quiet { 37 } else { 5 };
        let names = w >> 24;
        for i in 0..14 {
            if names & (1 << i) != 0 {
                names::log_message_at_level(level, TEXT + 2464, rd64(TABLE + 10336 + 8 * i));
            }
        }
    }
}

/// 0x70a4: `(rec, cfg, nasid)`: prints the widget status word (bit 32 set), each of the 15 CRB entries whose bit 55 is set with its fields, and for a node that 0x9124 rates 3 or more the second word of each at the pointer at `rec`+788; then the two block-transfer status words (bit 16 set) with their address words, and the nine PRB words at that pointer +120.
#[inline(never)]
#[unsafe(export_name = "rb_fn_070a4")]
#[unsafe(link_section = ".text.fn_070a4")]
pub unsafe extern "C" fn print_hub_io_registers(rec: u64, cfg: u64, nasid: u64) {
    unsafe {
        let base = if cfg & 1 != 0 { rec + 392 } else { rec };
        let widget = rd64(base + 176);
        if widget & (1 << 32) != 0 {
            names::log_message_at_level(4, TEXT + 4360, widget);
            names::log_message_at_level(5, TEXT + 4400);
        }
        let hi = ((rec >> 32) & 0xff) << 32;
        for i in 0..15u64 {
            let a = rd64(base + 184 + 8 * i);
            if a & (1 << 55) == 0 {
                continue;
            }
            names::log_message_at_level(4, TEXT + 4432, i, a);
            if a & 1 != 0 {
                names::log_message_at_level(5, TEXT + 4464);
            }
            if a & 2 != 0 {
                names::log_message_at_level(5, TEXT + 4496);
            }
            names::log_message_at_level(5, TEXT + 4520, (u64::MAX >> 26) & (a >> 2));
            names::log_message_at_level(37, TEXT + 4552, (a >> 40) & 0x1f);
            names::log_message_at_level(37, TEXT + 4592, (a >> 45) & 0xf);
            if a & (1 << 49) != 0 {
                names::log_message_at_level(5, TEXT + 4632);
            }
            if a & (1 << 50) != 0 {
                names::log_message_at_level(5, TEXT + 4680);
            }
            if a & (1 << 51) != 0 {
                names::log_message_at_level(5, TEXT + 4720);
            }
            if a & (1 << 50) != 0 {
                names::log_message_at_level(5, TEXT + 4776, (a >> 52) & 7);
            }
            names::log_message_at_level(5, TEXT + 4808);
            if names::board_class(nasid, 17) >= 3 && rd32(rec + 788) != u32::MAX {
                let b = rd64(comp(rec, hi, 788) + 8 * i);
                names::log_message_at_level(20, TEXT + 4840, i, b);
            }
        }
        let b0 = rd64(base + 304);
        if b0 & (1 << 16) != 0 {
            names::log_message_at_level(4, TEXT + 4872, b0);
            names::log_message_at_level(5, TEXT + 4912, b0 & 0xffff);
            names::log_message_at_level(5, TEXT + 4960);
            names::log_message_at_level(52, TEXT + 4984, rd64(base + 320));
            names::log_message_at_level(52, TEXT + 5032, rd64(base + 336));
        }
        let b1 = rd64(base + 312);
        if b1 & (1 << 16) != 0 {
            names::log_message_at_level(4, TEXT + 5088, b1);
            names::log_message_at_level(5, TEXT + 4912, b1 & 0xffff);
            names::log_message_at_level(5, TEXT + 4960);
            names::log_message_at_level(52, TEXT + 5128, rd64(base + 328));
            names::log_message_at_level(52, TEXT + 5176, rd64(base + 344));
        }
        if rd32(rec + 788) != u32::MAX {
            let prb = comp(rec, hi, 788);
            for i in 0..9u64 {
                let w = rd64(prb + 120 + 8 * i);
                names::log_message_at_level(4, TEXT + 5232, i, w);
                if w & (1 << 48) != 0 {
                    names::log_message_at_level(5, TEXT + 5248);
                }
            }
        }
    }
}

/// 0x75d0: `(p)`: prints the Hub memory error word at `p`+8 (when bits 63:61 are set) with its address in node form, the directory error words at +24 and +40
/// (when bit 63 is set) with their fields, and the names of the low ten bits of the word at +56.
#[inline(never)]
#[unsafe(export_name = "rb_fn_075d0")]
#[unsafe(link_section = ".text.fn_075d0")]
pub unsafe extern "C" fn print_hub_memory_registers(p: u64) {
    unsafe {
        let w = rd64(p + 8);
        if w >> 61 != 0 {
            names::log_message_at_level(4, TEXT + 3152, w);
            if ((w << 2) as i64) < 0 && w & 1 != 0 {
                names::log_message_at_level(5, TEXT + 3192);
            }
            if ((w << 1) as i64) < 0 && w & 2 != 0 {
                names::log_message_at_level(5, TEXT + 3232);
            }
            if (w >> 63) != 0 && w & 4 != 0 {
                names::log_message_at_level(5, TEXT + 3272);
            }
            let a = (w >> 3) & 0x7ff_ffff;
            let x = a << 3;
            let mut addr = x;
            if x & 0xf000_0000 == 0x3000_0000 {
                addr = (x & 0x3fff_fc00) << 2;
                if x & 0x200 != 0 {
                    addr |= (x & 0x1f0) << 3;
                }
            }
            names::log_message_at_level(5, TEXT + 3312, a, addr);
            names::log_message_at_level(5, TEXT + 3368, (w >> 32) & 0x7f);
            names::log_message_at_level(5, TEXT + 3408, (w >> 39) & 7);
            if (w >> 63) != 0 {
                names::log_message_at_level(5, TEXT + 3448);
            }
            if ((w << 1) as i64) < 0 {
                names::log_message_at_level(5, TEXT + 3488);
            }
            if ((w << 2) as i64) < 0 {
                names::log_message_at_level(5, TEXT + 3528);
            }
        }
        let w = rd64(p + 24);
        if (w >> 63) != 0 {
            names::log_message_at_level(4, TEXT + 3560, w);
            if w & 1 != 0 {
                names::log_message_at_level(5, TEXT + 3600);
            }
            if w & 2 != 0 {
                names::log_message_at_level(5, TEXT + 3640);
            }
            let a = (w >> 3) & 0x1fff_ffff;
            if a != 0 {
                names::log_message_at_level(5, TEXT + 3688, a, a << 3);
            }
            let b = (w >> 32) & 0xff;
            if b != 0 {
                names::log_message_at_level(5, TEXT + 3736, b);
            }
            if ((w << 1) as i64) < 0 {
                names::log_message_at_level(5, TEXT + 3776);
            }
            names::log_message_at_level(5, TEXT + 3816);
        }
        let w = rd64(p + 40);
        if (w >> 63) != 0 {
            names::log_message_at_level(4, TEXT + 3856, w);
            if w & 1 != 0 {
                names::log_message_at_level(5, TEXT + 3896);
            }
            let a = (w >> 3) & 0x1fff_ffff;
            if a != 0 {
                names::log_message_at_level(5, TEXT + 3944, a, a << 3);
            }
            if w & (1 << 32) != 0 {
                names::log_message_at_level(5, TEXT + 3992);
            } else {
                names::log_message_at_level(5, TEXT + 4032);
            }
            if (w >> 33) & 0xf != 0 {
                names::log_message_at_level(5, TEXT + 4080, rd64(TABLE + 10128 + 8 * ((w >> 34) & 7)));
            }
            if w & (1 << 37) != 0 {
                names::log_message_at_level(37, TEXT + 4112, (w >> 37) & 1);
            }
            let c = (w >> 38) & 3;
            if c != 0 {
                names::log_message_at_level(37, TEXT + 4144, c);
            }
            let d = (w >> 40) & 0xff;
            if d != 0 {
                names::log_message_at_level(5, TEXT + 4176, d);
                names::log_message_at_level(37, TEXT + 4208, d);
            }
            if (w >> 50) & 0x7ff != 0 {
                names::log_message_at_level(5, TEXT + 4240, (w >> 52) & 0x1ff, rd64(TABLE + 10192 + 8 * ((w >> 50) & 3)));
            }
            names::log_message_at_level(5, TEXT + 4288);
        }
        let m = rd64(p + 56) & 0x3ff;
        if m != 0 {
            names::log_message_at_level(4, TEXT + 4320, m);
            for i in 0..10u64 {
                if m & (1 << i) != 0 {
                    names::log_message_at_level(if i < 4 { 37 } else { 5 }, TEXT + 2464, rd64(TABLE + 10224 + 8 * i));
                }
            }
        }
    }
}

/// 0x7d6c: `(rec)`: prints the pending error interrupt word at `rec`+16 and the name of each of its low 25 bits that is set, then for the two status sets at `rec`+40 and +48 (A and B) that have bit 63 set, their two words and every field.
#[inline(never)]
#[unsafe(export_name = "rb_fn_07d6c")]
#[unsafe(link_section = ".text.fn_07d6c")]
pub unsafe extern "C" fn print_hub_error_interrupt_registers(rec: u64) {
    unsafe {
        let pend = rd64(rec + 16);
        if pend != 0 {
            names::log_message_at_level(4, TEXT + 2512, pend);
            bit_names(pend, 9864, 25);
        }
        for k in 0..2u64 {
            let s0 = rd64(rec + 40 + 8 * k);
            if (s0 >> 63) == 0 {
                continue;
            }
            let s1 = rd64(rec + 56 + 8 * k);
            let c = if k != 0 { 66u64 } else { 65 };
            names::log_message_at_level(4, TEXT + 2552, c, s0);
            let t = (s1 << 21) as i64;
            let name = rd64(TABLE + if t < 0 { 10096 } else { 10064 } + 8 * (s0 & 7));
            names::log_message_at_level(5, TEXT + if t < 0 { 2592 } else { 2624 }, name);
            if t >= 0 {
                names::log_message_at_level(37, TEXT + 2656, (s0 >> 3) & 7);
            }
            names::log_message_at_level(37, TEXT + 2696, (s0 >> 6) & 0x7ff);
            names::log_message_at_level(37, TEXT + 2736, (s0 >> 17) & 0xff);
            let addr = (u64::MAX >> 27) & (s0 >> 25);
            names::log_message_at_level(5, TEXT + 2768, addr, addr << 3);
            if s0 & (1 << 62) != 0 {
                names::log_message_at_level(5, TEXT + 2816);
            }
            names::log_message_at_level(5, TEXT + 2840);
            names::log_message_at_level(4, TEXT + 2872, c, s1);
            if s1 & 0x1f_ffff != 0 {
                names::log_message_at_level(5, TEXT + 2912, s1 & 0x1f_ffff);
            }
            names::log_message_at_level(37, TEXT + 2944, (s1 >> 21) & 0xff);
            names::log_message_at_level(37, TEXT + 2984, (s1 >> 29) & 0x3ff);
            if t < 0 {
                names::log_message_at_level(37, TEXT + 3024, (s1 >> 39) & 7);
            } else {
                names::log_message_at_level(37, TEXT + 3056, (s1 >> 39) & 7);
            }
            names::log_message_at_level(37, TEXT + 3088, (s1 >> 43) & 0x3ff);
            names::log_message_at_level(37, TEXT + 3120, s1 >> 53);
        }
    }
}

/// 0x80e4: `(rec, cfg, x)`: prints the heading, then dumps the record's four parts; with bit 0 of the config word at +12 set, parts live at `rec`+392 on.
#[inline(never)]
#[unsafe(export_name = "rb_fn_080e4")]
#[unsafe(link_section = ".text.fn_080e4")]
pub unsafe extern "C" fn dump_record(rec: u64, cfg: u64, x: u64) {
    unsafe {
        let c = lw(cfg + 12);
        let base = if c & 1 != 0 { rec + 392 } else { rec };
        names::log_message_at_level(3, TEXT + 2472);
        names::print_hub_error_interrupt_registers(base + 8);
        names::print_hub_memory_registers(base + 88);
        names::print_hub_io_registers(rec, c, x);
        names::dump_mask(base + 360);
    }
}

/// 0x817c: `(rec, x, cfg)`: the word is at `rec`+32 when bit 0 of the word at `cfg`+12 is set, else at `rec`+8. Prints a heading with `x`, then the word, then by its
/// top two bits one of four decodings: a field, a name table and bit names for 00, 01 and 10 (10 bits of names), and for 11 a wider field and 7 bit names.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0817c")]
#[unsafe(link_section = ".text.fn_0817c")]
pub unsafe extern "C" fn dump_word(rec: u64, x: u64, cfg: u64) {
    unsafe {
        let p = if rd32(cfg + 12) & 1 != 0 { rec + 32 } else { rec + 8 };
        if p == 0 {
            return;
        }
        names::log_message_at_level(3, TEXT + 2208, x);
        let w = lw(p);
        names::log_message_at_level(4, TEXT + 2232, w);
        let top = w & 0xffff_ffff_c000_0000;
        let lo = w as u32;
        match top {
            0 => {
                names::log_message_at_level(5, TEXT + 2264, w & 0x3ff8);
                bit_names(((lo >> 20) & 0xffc) as u64, 9728, 10);
            }
            0x4000_0000 => {
                names::log_message_at_level(5, TEXT + 2304, w & 0x3ff8);
                bit_names((lo >> 20) as u64, 9728, 10);
            }
            0xffff_ffff_8000_0000 => {
                names::log_message_at_level(5, TEXT + 2344, w & 0x7f_ffc0);
                bit_names(((lo >> 20) & 0xff0) as u64, 9728, 10);
            }
            0xffff_ffff_c000_0000 => {
                names::log_message_at_level(5, TEXT + 2384, w & 0x7f_ffc0);
                bit_names((lo >> 23) as u64, 9808, 7);
            }
            _ => {
                let f: unsafe extern "C" fn(u64, u64) = core::mem::transmute(rd64(cfg));
                f(TEXT + 2424, top);
            }
        }
    }
}

/// 0x845c: `(rec, cfg)`: prints the record's id; each of the `rec`+23 count words at +36 is an offset (plus the record's node bits) to an entry in the uncached
/// window, and the entries whose first byte is 4 get 0x6aa0 on the structure at their +48 (the count is read again after each).
#[inline(never)]
#[unsafe(export_name = "rb_fn_0845c")]
#[unsafe(link_section = ".text.fn_0845c")]
pub unsafe extern "C" fn dump_entries(rec: u64, cfg: u64) {
    unsafe {
        names::log_message_at_level(2, TEXT + 6040, TEXT + 6064, rd16(rec + 14) as i16 as i64 as u64);
        let mut n = rd8(rec + 23) as u64;
        if n == 0 {
            return;
        }
        let node = ((rec >> 32) & 0xff) << 32;
        let win = |off: u64| 0x9600_0000_0000_0000 | (off.wrapping_add(node) & 0x00ff_ffff_ffff_ffff);
        let mut i = 0;
        loop {
            let e = win(lw(rec + 36 + 4 * i));
            if rd8(e) == 4 {
                names::dump_part(win(lw(e + 48)), cfg);
                n = rd8(rec + 23) as u64;
            }
            i += 1;
            if i >= n {
                break;
            }
        }
    }
}

/// 0x0857c: `(node)`: prints the router's heading, then for each type 9 component the six error-status doublewords of its sub-record (at +16, +24 ... +56), each as a line and one line per set field. The heading's fourth printed value is whatever register SGI left; this passes 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0857c")]
#[unsafe(link_section = ".text.ovf.fn_0857c")]
pub unsafe extern "C" fn print_router_errors(node: u64) {
    let mut buf = MaybeUninit::<[u8; 104]>::uninit();
    unsafe {
        names::format_board_label(rd8(node + 10) as u64, (buf.as_mut_ptr() as *mut u8 as u64));
        names::log_message_at_level(2, K + 6856, G + 17416, rd16(node + 14) as i16 as i64 as u64, buf.as_mut_ptr() as u64, 0);
        names::log_message_at_level(3, K + 6888, 0, 0, 0, 0);
        walk(node, |e, hi| {
            if rd8(e) != 9 {
                return false;
            }
            let sub = comp(e, hi, 48);
            let mut at = sub;
            let mut port = 1u64;
            loop {
                let v = rd64(at + 16);
                if v != 0 {
                    names::log_message_at_level(4, K + 6928, port, v, 0, 0);
                    if v & (1 << 33) != 0 {
                        names::log_message_at_level(5, K + 6976, port, 0, 0, 0);
                    }
                    if v & (1 << 32) != 0 {
                        names::log_message_at_level(5, K + 7016, port, 0, 0, 0);
                    }
                    if v & 0xf000_0000 != 0 {
                        names::log_message_at_level(5, K + 6416, port, (v >> 28) & 0xf, 0, 0);
                    }
                    if v & 0x0f00_0000 != 0 {
                        names::log_message_at_level(5, K + 6464, port, (v >> 24) & 0xf, 0, 0);
                    }
                    if v & 0x00ff_0000 != 0 {
                        names::log_message_at_level(37, K + 6512, port, (v >> 16) & 0xff, 0, 0);
                    }
                    if v & 0xff00 != 0 {
                        names::log_message_at_level(37, K + 6544, port, (v >> 8) & 0xff, 0, 0);
                    }
                    if v & 0xff != 0 {
                        names::log_message_at_level(37, K + 6584, port, v & 0xff, 0, 0);
                    }
                }
                at += 8;
                port += 1;
                if at == sub + 48 {
                    break;
                }
            }
            true
        })
    }
}

/// 0x08868: `(node, x)`: prints the node's slot line (name from 0x54924, board number at +14), then calls 0x158dc for each type 5 component.
#[inline(never)]
#[unsafe(export_name = "rb_fn_08868")]
#[unsafe(link_section = ".text.ovf.fn_08868")]
pub unsafe extern "C" fn print_node_slot_line(node: u64, x: u64) {
    let mut buf = MaybeUninit::<[u8; 104]>::uninit();
    unsafe {
        names::format_board_label(rd8(node + 10) as u64, (buf.as_mut_ptr() as *mut u8 as u64));
        names::log_message_at_level(2, K + 2176, K + 5488, rd16(node + 14) as i16 as i64 as u64, buf.as_mut_ptr() as u64, 0);
        walk(node, |e, hi| {
            if rd8(e) != 5 {
                return false;
            }
            names::print_bridge_errors(comp(e, hi, 48), x);
            true
        })
    }
}

/// 0x08998: `(node, x)`: prints the node's line, then for each component of type 1 whose sub-record has a nonzero word at +32 calls 0x817c, and for type 2 calls 0x80e4.
#[inline(never)]
#[unsafe(export_name = "rb_fn_08998")]
#[unsafe(link_section = ".text.ovf.fn_08998")]
pub unsafe extern "C" fn print_node_components(node: u64, x: u64) {
    let mut buf = MaybeUninit::<[u8; 104]>::uninit();
    unsafe {
        names::format_board_label(rd8(node + 10) as u64, (buf.as_mut_ptr() as *mut u8 as u64));
        names::log_message_at_level(2, K + 2176, G + 27480, rd16(node + 14) as i16 as i64 as u64, buf.as_mut_ptr() as u64, 0);
        walk(node, |e, hi| match rd8(e) {
            1 => {
                let sub = comp(e, hi, 48);
                if rd32(sub + 32) == 0 {
                    return false;
                }
                names::dump_word(sub, rd8(e + 24) as u64, x);
                true
            }
            2 => {
                names::dump_record(comp(e, hi, 48), x, rd16(node + 32) as i16 as i64 as u64);
                true
            }
            _ => false,
        })
    }
}

/// 0x8b28: `(call, flag)`: hands each line of the node's message buffer to `call`, then clears the buffer's length.
#[unsafe(export_name = "rb_fn_08b28")]
#[unsafe(link_section = ".text.fn_08b28")]
#[unsafe(naked)]
pub unsafe extern "C" fn drain_log() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -80",
        "sd $23, 64($29)",
        "sd $17, 56($29)",
        "sd $16, 48($29)",
        "sd $31, 16($29)",
        "sd $22, 24($29)",
        "or $22, $4, $0",
        "sd $21, 8($29)",
        "or $21, $5, $0",
        "jal fn_5ac1c",
        "sd $20, 0($29)",
        "addiu $17, $0, 10",
        "lui $20, 0x9600",
        "lui $23, 0x1bd",
        "dsll32 $20, $20, 0x0",
        "sd $19, 40($29)",
        "dsll32 $16, $2, 0x0",
        "or $20, $20, $23",
        "sd $18, 32($29)",
        "addiu $23, $0, 33",
        "or $16, $20, $16",
        "lbu $8, 4($16)",
        "beq $0, $0, 3f",
        "daddiu $16, $16, 4",
        "1:",
        "or $4, $21, $0",
        "jalr $22",
        "or $5, $18, $0",
        "or $8, $19, $0",
        "2:",
        "sb $19, 0($16)",
        "3:",
        "beq $8, $0, 6f",
        "or $18, $16, $0",
        "jal fn_5ac1c",
        "nop",
        "jal fn_5ac1c",
        "or $19, $2, $0",
        "dsll32 $24, $19, 0x0",
        "or $24, $20, $24",
        "dsll32 $25, $2, 0x0",
        "lw $24, 0($24)",
        "or $25, $20, $25",
        "daddu $24, $24, $25",
        "daddiu $24, $24, 4",
        "sltu $24, $18, $24",
        "beq $24, $0, 6f",
        "nop",
        "4:",
        "lbu $2, 0($16)",
        "beq $2, $0, 5f",
        "or $8, $2, $0",
        "bne $17, $2, 4b",
        "daddiu $16, $16, 1",
        "lbu $8, 0($16)",
        "5:",
        "or $19, $8, $0",
        "bne $21, $0, 1b",
        "sb $0, 0($16)",
        "lbu $25, 0($18)",
        "beq $23, $25, 2b",
        "or $8, $19, $0",
        "jalr $22",
        "or $4, $18, $0",
        "beq $0, $0, 2b",
        "or $8, $19, $0",
        "6:",
        "jal fn_5ac1c",
        "nop",
        "ld $23, 64($29)",
        "ld $17, 56($29)",
        "ld $16, 48($29)",
        "ld $19, 40($29)",
        "dsll32 $31, $2, 0x0",
        "ld $18, 32($29)",
        "or $31, $20, $31",
        "sw $0, 0($31)",
        "ld $31, 16($29)",
        "ld $21, 8($29)",
        "ld $22, 24($29)",
        "ld $20, 0($29)",
        "jr $31",
        "daddiu $29, $29, 80",
        ".set pop",
    )
}

/// 0x8ff0: `(nasid, out, p)`: reads a node's hub block into the record at `out`, printing two texts when 0x5aee4 fails.
#[unsafe(export_name = "rb_fn_08ff0")]
#[unsafe(link_section = ".text.fn_08ff0")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_hub_record() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -160",
        "sd $6, 112($29)",
        "sd $18, 120($29)",
        "or $18, $5, $0",
        "daddiu $5, $29, 104",
        "sd $17, 136($29)",
        "or $17, $4, $0",
        "sd $31, 128($29)",
        "jal fn_5aee4",
        "daddiu $4, $29, 0",
        "beq $2, $0, 1f",
        "sd $16, 144($29)",
        "lui $4, 0xc000",
        "lui $5, 0x1fc7",
        "daddiu $4, $4, 0",
        "daddiu $5, $5, -8216",
        "dsll32 $4, $4, 0x0",
        "dadd $4, $4, $5",
        "or $5, $17, $0",
        "jal fn_57844",
        "daddiu $4, $4, 1968",
        "lui $4, 0xc000",
        "lui $5, 0x1fc7",
        "daddiu $4, $4, 0",
        "daddiu $5, $5, -8216",
        "dsll32 $4, $4, 0x0",
        "dadd $4, $4, $5",
        "jal fn_57844",
        "daddiu $4, $4, 2024",
        "jal fn_5af4c",
        "ld $4, 104($29)",
        "beq $0, $0, 4f",
        "nop",
        "1:",
        "ld $5, 112($29)",
        "lw $5, 12($5)",
        "andi $5, $5, 0x1",
        "beq $5, $0, 2f",
        "daddiu $16, $18, 8",
        "daddiu $16, $18, 88",
        "2:",
        "or $4, $16, $0",
        "or $5, $0, $0",
        "jal fn_47364",
        "addiu $6, $0, 80",
        "dsll32 $9, $17, 0x0",
        "addiu $8, $0, -55",
        "dsll32 $8, $8, 0x19",
        "daddu $7, $8, $9",
        "lw $12, 12($7)",
        "sw $12, 0($16)",
        "lw $11, 20($7)",
        "sw $11, 4($16)",
        "lw $10, 28($7)",
        "sw $10, 8($16)",
        "or $4, $16, $0",
        "lw $7, 68($7)",
        "addiu $6, $0, 8",
        "addiu $10, $0, 16",
        "sw $7, 12($16)",
        "3:",
        "andi $11, $6, 0x7",
        "sll $11, $11, 0x6",
        "daddu $11, $9, $11",
        "daddu $11, $8, $11",
        "lw $12, 276($11)",
        "addiu $6, $6, 1",
        "sw $12, 16($4)",
        "daddiu $4, $4, 4",
        "lw $11, 316($11)",
        "bne $6, $10, 3b",
        "sw $11, 44($4)",
        "jal fn_5af4c",
        "ld $4, 104($29)",
        "4:",
        "ld $31, 128($29)",
        "ld $18, 120($29)",
        "ld $16, 144($29)",
        "ld $17, 136($29)",
        "jr $31",
        "daddiu $29, $29, 160",
        ".set pop",
    )
}

/// 0x91a8: `(blk)`: takes each recent sample into its empty slot (counter within 90,000,000 ticks of the stamp).
#[unsafe(export_name = "rb_fn_091a8")]
#[unsafe(link_section = ".text.fn_091a8")]
#[unsafe(naked)]
pub unsafe extern "C" fn refresh_samples() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "ld $1, 504($4)",
        "lui $8, 0x9200",
        "beq $1, $0, 8f",
        "lui $7, 0x55d",
        "dsll32 $8, $8, 0x0",
        "lui $9, 0x103",
        "ori $9, $9, 0x100",
        "ori $7, $7, 0x4a80",
        "or $8, $8, $9",
        "1:",
        "ld $9, 488($4)",
        "beq $9, $0, 9f",
        "nop",
        "2:",
        "ld $10, 520($4)",
        "beq $10, $0, 10f",
        "daddiu $9, $4, 16",
        "3:",
        "ld $11, 536($4)",
        "beq $11, $0, 11f",
        "4:",
        "or $6, $4, $0",
        "5:",
        "ld $12, 440($6)",
        "beq $12, $0, 7f",
        "nop",
        "6:",
        "daddiu $6, $6, 8",
        "bne $6, $9, 5b",
        "nop",
        "jr $31",
        "nop",
        "7:",
        "ld $13, 56($4)",
        "beq $13, $0, 6b",
        "nop",
        "ld $15, 32($6)",
        "ld $14, 0($8)",
        "dsubu $14, $14, $15",
        "sltu $14, $14, $7",
        "beq $14, $0, 6b",
        "nop",
        "ld $24, 48($6)",
        "ld $25, 64($6)",
        "sd $25, 456($6)",
        "beq $0, $0, 6b",
        "sd $24, 440($6)",
        "8:",
        "lui $7, 0x55d",
        "ori $7, $7, 0x4a80",
        "ld $6, 112($4)",
        "lui $8, 0x9200",
        "lui $9, 0x103",
        "ori $9, $9, 0x100",
        "dsll32 $8, $8, 0x0",
        "beq $6, $0, 1b",
        "or $8, $8, $9",
        "ld $10, 104($4)",
        "ld $9, 0($8)",
        "dsubu $9, $9, $10",
        "sltu $9, $9, $7",
        "beq $9, $0, 1b",
        "nop",
        "beq $0, $0, 1b",
        "sd $6, 504($4)",
        "9:",
        "ld $6, 96($4)",
        "beq $6, $0, 2b",
        "nop",
        "ld $12, 88($4)",
        "ld $11, 0($8)",
        "dsubu $11, $11, $12",
        "sltu $11, $11, $7",
        "beq $11, $0, 2b",
        "nop",
        "beq $0, $0, 2b",
        "sd $6, 488($4)",
        "10:",
        "ld $6, 128($4)",
        "beq $6, $0, 3b",
        "nop",
        "ld $14, 120($4)",
        "ld $13, 0($8)",
        "dsubu $13, $13, $14",
        "sltu $13, $13, $7",
        "beq $13, $0, 3b",
        "nop",
        "beq $0, $0, 3b",
        "sd $6, 520($4)",
        "11:",
        "ld $6, 144($4)",
        "beq $6, $0, 4b",
        "nop",
        "ld $24, 136($4)",
        "ld $15, 0($8)",
        "dsubu $15, $15, $24",
        "sltu $15, $15, $7",
        "beq $15, $0, 4b",
        "nop",
        "beq $0, $0, 4b",
        "sd $6, 536($4)",
        ".set pop",
    )
}

/// 0x09310: `(nasid, blk, ctx)`: refreshes four Hub register blocks of node `nasid` (-1 is the local node) into `blk` (+392 when bit 0 of `ctx+12` is set), then, if 0x9124 gives 3 or more, writes a record from `blk+788`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_09310")]
#[unsafe(link_section = ".text.fn_09310")]
pub unsafe extern "C" fn hub_blocks_refresh(nasid: u64, blk: u64, ctx: u64) -> u64 {
    let out = if unsafe { rd32(ctx + 12) } & 1 != 0 { blk + 392 } else { blk };
    let hub = if nasid == u64::MAX { 0x9200_0000_0100_0000 } else { (nasid << 32).wrapping_add(0x9200_0000_0180_0000) };
    unsafe {
        names::read_hub_pi_errors(hub, out + 8);
        names::read_hub_md_errors(hub, out + 88);
        names::read_hub_io_state(hub, out + 168);
        names::read_hub_ni_status(hub, out + 360);
    }
    let n = (hub >> 32) & 0xff;
    let r = unsafe { names::board_class(n, 17) };
    if r < 3 {
        return r as u64;
    }
    let v = sx(unsafe { rd32(blk + 788) }).wrapping_add(n << 32);
    unsafe { names::read_hub_io_requests(hub, (v & MASK) | TAG) }
}

/// 0x9418: `(blk)`: when byte +57 is set: copies the three words at +8 to +48 over +32 when the counter is within 90,000,000 ticks of the stamp at +0, else clears the byte.
#[unsafe(export_name = "rb_fn_09418")]
#[unsafe(link_section = ".text.fn_09418")]
#[unsafe(naked)]
pub unsafe extern "C" fn refresh_sample() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lbu $1, 57($4)",
        "lui $3, 0x103",
        "beq $1, $0, 1f",
        "lui $2, 0x9200",
        "ori $3, $3, 0x100",
        "dsll32 $2, $2, 0x0",
        "ld $5, 0($4)",
        "or $2, $2, $3",
        "ld $2, 0($2)",
        "lui $3, 0x55d",
        "ori $3, $3, 0x4a80",
        "dsubu $2, $2, $5",
        "sltu $2, $2, $3",
        "beq $2, $0, 2f",
        "nop",
        "ld $3, 8($4)",
        "ld $5, 16($4)",
        "ld $6, 24($4)",
        "sd $6, 48($4)",
        "sd $5, 40($4)",
        "sd $3, 32($4)",
        "1:",
        "jr $31",
        "nop",
        "2:",
        "jr $31",
        "sb $0, 57($4)",
        ".set pop",
    )
}

/// 0x0947c: `(a0, node, a2)`: for each component of type 4 calls 0x8ff0 with its sub-record at +48.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0947c")]
#[unsafe(link_section = ".text.fn_0947c")]
pub unsafe extern "C" fn walk_type4(a0: u64, node: u64, a2: u64) {
    unsafe {
        walk(node, |e, hi| {
            if rd8(e) != 4 {
                return false;
            }
            names::read_hub_record(a0, comp(e, hi, 48), a2);
            true
        })
    }
}

/// 0x09578: `(a0, node, a2)`: for each component of type 5 calls 0x15be8 with its sub-record at +48 and its flags byte at +24 without bit 4.
#[inline(never)]
#[unsafe(export_name = "rb_fn_09578")]
#[unsafe(link_section = ".text.ovf.fn_09578")]
pub unsafe extern "C" fn walk_type5(a0: u64, node: u64, a2: u64) {
    unsafe {
        walk(node, |e, hi| {
            if rd8(e) != 5 {
                return false;
            }
            let sub = comp(e, hi, 48);
            names::widget_regs_record(a0, sub, rd8(e + 24) as u64 & !0x10, a2);
            true
        })
    }
}

/// 0x09680: `(a0, node, ctx)`: for each type 1 component calls 0x9418 on its sub-record when bit 2 of `ctx+12` is set; for each type 2 calls 0x9310(a0, sub-record, ctx) and then 0x91a8 when that bit is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_09680")]
#[unsafe(link_section = ".text.fn_09680")]
pub unsafe extern "C" fn walk_hub_blocks(a0: u64, node: u64, ctx: u64) {
    unsafe {
        walk(node, |e, hi| match rd8(e) {
            1 => {
                if rd32(ctx + 12) & 4 == 0 {
                    return false;
                }
                names::refresh_sample(comp(e, hi, 48));
                true
            }
            2 => {
                let sub = comp(e, hi, 48);
                names::hub_blocks_refresh(a0, sub, ctx);
                if rd32(ctx + 12) & 4 != 0 {
                    names::refresh_samples(sub);
                }
                true
            }
            _ => false,
        })
    }
}

/// 0x0ae1c: `(ctx, i, a2, a3)`: prints the percent line for entry `i` (code at +8, count at +12) of a memory-bank report: the code 271 names a bank pair or a DIMM bank list by the machine's mode word, -1 a bare name.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0ae1c")]
#[unsafe(link_section = ".text.fn_0ae1c")]
pub unsafe extern "C" fn print_bank_percent(ctx: u64, i: u64, a2: u64, a3: u64) {
    let e = ctx + 8 * i;
    let code = unsafe { rd32(e + 8) };
    let n = sx(unsafe { rd32(e + 12) });
    let pct = unsafe { rd8(ctx + 48) } as u64;
    if code == 271 {
        let small = (n as i64) < 4;
        if unsafe { rd32(0x9000_0000_1000_0090) } == 0 {
            unsafe {
                let name = names::find_record_by_key(sx(code), a2, a3);
                names::print_by_mode(K + 23256, name, sx(unsafe { rd32(e + 12) }));
                let c = if small { 88 } else { 89 };
                names::print_by_mode(K + 23272, c, n, c, n, c, n);
                names::print_by_mode(K + 23304, pct);
            }
        } else if !small {
            unsafe {
                let name = names::find_record_by_key(sx(code), a2, a3);
                names::print_by_mode(K + 23232, name, sx(rd32(e + 12)), pct);
            }
        } else {
            unsafe {
                let name = names::find_record_by_key(sx(code), a2, a3);
                let d = (n as u32).wrapping_add(n as u32);
                names::print_by_mode(K + 23176, name, sx(rd32(e + 12)), sx(d.wrapping_add(1)), sx(d.wrapping_add(2)), pct);
            }
        }
    } else if code == u32::MAX {
        unsafe {
            let name = names::find_record_by_key(sx(rd32(e)), a2, a3);
            names::print_by_mode(K + 23096, name, pct);
        }
    } else {
        unsafe { names::print_by_mode(K + 23136) };
    }
}

/// 0x0b034: `(ctx, i, a2, a3)`: prints the percent line for entry `i` by its code: 291 a named slot, 292 a bridge name, 288 a bare name, -1 the bridge itself.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0b034")]
#[unsafe(link_section = ".text.fn_0b034")]
pub unsafe extern "C" fn print_slot_percent(ctx: u64, i: u64, a2: u64, a3: u64) {
    let e = ctx + 8 * i;
    let code = unsafe { rd32(e + 8) };
    let pct = unsafe { rd8(ctx + 48) } as u64;
    unsafe {
        match code {
            291 => {
                let name = names::find_record_by_key(sx(code), a2, a3);
                names::print_by_mode(K + 23056, name, sx(rd32(e + 12)), pct);
            }
            292 => {
                let name = names::find_record_by_key(sx(code), a2, a3);
                names::print_by_mode(K + 23072, name, pct);
            }
            288 => {
                let name = names::find_record_by_key(sx(code), a2, a3);
                names::print_by_mode(K + 23096, name, pct);
            }
            u32::MAX => {
                names::print_by_mode(K + 23112, pct);
            }
            _ => {
                names::print_by_mode(K + 23136);
            }
        }
    }
}

/// 0x0b19c: `(ctx, i, a2, a3)`: the percent line for entry `i` by its code: 266, 268 and 269 a hub name, 267 the bank line of 0xae1c when the next entry's code is 270 (a hub name when it is -1), -1 a bare name, and 293, 295 and 296 a blank line and a fixed fault text; any other prints the undefined text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0b19c")]
#[unsafe(link_section = ".text.fn_0b19c")]
pub unsafe extern "C" fn print_hub_percent(ctx: u64, i: u64, a2: u64, a3: u64) {
    let e = ctx + 8 * i;
    let code = unsafe { rd32(e + 8) } as i32;
    let pct = unsafe { rd8(ctx + 48) } as u64;
    unsafe {
        match code {
            266 | 268 | 269 => {
                let name = names::find_record_by_key(code as i64 as u64, a2, a3);
                names::print_by_mode(K + 23392, name, pct);
            }
            267 => {
                let next = rd32(e + 16) as i32;
                if next == 270 {
                    names::print_bank_percent(ctx, i + 2, a2, a3);
                } else if next == -1 {
                    let name = names::find_record_by_key(267, a2, a3);
                    names::print_by_mode(K + 23392, name, pct);
                } else {
                    names::print_by_mode(K + 23136);
                }
            }
            -1 => {
                let name = names::find_record_by_key(sx(rd32(e)), a2, a3);
                names::print_by_mode(K + 23640, name, pct);
            }
            293 => {
                names::print_by_mode(H + 1020);
                names::print_by_mode(K + 23336, pct);
            }
            295 => {
                names::print_by_mode(H + 1020);
                names::print_by_mode(K + 23416, pct);
            }
            296 => {
                names::print_by_mode(H + 1020);
                names::print_by_mode(K + 23528, pct);
            }
            _ => {
                names::print_by_mode(K + 23136);
            }
        }
    }
}

/// 0x0b460: `(ctx, i, a2, a3)`: prints the CPU percent line for entry `i`: the letter is `a` when the word at +4 is zero, else `b`; a code of -1 prints no name.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0b460")]
#[unsafe(link_section = ".text.fn_0b460")]
pub unsafe extern "C" fn print_cpu_percent(ctx: u64, i: u64, a2: u64, a3: u64) {
    let e = ctx + 8 * i;
    let letter = if unsafe { rd32(e + 4) } != 0 { 98 } else { 97 };
    unsafe { names::print_by_mode(K + 23152, letter) };
    let code = sx(unsafe { rd32(e + 8) });
    let pct = unsafe { rd8(ctx + 48) } as u64;
    unsafe {
        if code == u64::MAX {
            names::print_by_mode(K + 23160, pct);
        } else {
            let name = names::find_record_by_key(code, a2, a3);
            names::print_by_mode(K + 23096, name, pct);
        }
    }
}

/// 0xb53c: `(key, table, n)`: the record in `n` 36-byte records whose first word is `key`, as a pointer past that word; else a default record in flash at 0x6c9c8 (also for `n` of 0 or less).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0b53c")]
#[unsafe(link_section = ".text.fn_0b53c")]
pub unsafe extern "C" fn find_record_by_key() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "blez $6,L0b53c_b570",
        "lui $2,0xc000",
        "dsll $2,$6,0x3",
        "daddu $2,$2,$6",
        "dsll $2,$2,0x2",
        "daddu $2,$2,$5",
        "lw $3,0($5)",
        "L0b53c_b558:",
        "beq $3,$4,L0b53c_b590",
        "sll $0,$0,0x0",
        "daddiu $5,$5,36",
        "bnel $5,$2,L0b53c_b558",
        "lw $3,0($5)",
        "lui $2,0xc000",
        "L0b53c_b570:",
        "lui $3,0x1fc6",
        "daddiu $2,$2,0",
        "daddiu $3,$3,24552",
        "dsll32 $2,$2,0x0",
        "dadd $2,$2,$3",
        "daddiu $2,$2,27104",
        "jr $31",
        "sll $0,$0,0x0",
        "L0b53c_b590:",
        "jr $31",
        "daddiu $2,$5,4",
        ".set pop",
    )
}

/// 0xb598: `(rec)`: prints the decoded line of a link error record by its tag at +0: 286 and 1000 a name line (1000 first prints the name at +64 when it has one), 287 a label and the byte at +48, 49, 279, 17 and the 0x2x family a label and name followed by a second line chosen by the tag at +16 (a percent line, a byte line or the undefined text), -1 nothing, any other the undefined text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0b598")]
#[unsafe(link_section = ".text.fn_0b598")]
pub unsafe extern "C" fn print_link_error_bits(rec: u64) {
    let tbl = TABLE + 21720;
    let mut buf = MaybeUninit::<[u8; 16]>::uninit();
    let buf = buf.as_mut_ptr() as *mut u8;
    unsafe {
        let pct = rd8(rec + 48) as u64;
        match rd32(rec) as i32 {
            286 => {
                names::print_by_mode(TEXT + 23656, names::find_record_by_key(286, tbl, 43), pct);
                return;
            }
            1000 => {
                if rd8(rec + 64) != 0 {
                    names::print_by_mode(TEXT + 23680, rec + 64);
                }
                names::print_by_mode(TEXT + 23712, names::find_record_by_key(1000, tbl, 43), lw(rec + 4));
            }
            -1 => return,
            _ => {
                names::print_by_mode(TEXT + 23136);
            }
        }
        let kind = rd32(rec + 8) as i32;
        if kind == 287 {
            names::format_board_label(rd8(rec + 15) as u64, (buf as u64));
            names::print_by_mode(TEXT + 23912, buf, pct);
            return;
        }
        if kind != 49 && kind != 279 && kind != 17 && kind & 0xf0 != 0x20 {
            names::print_by_mode(TEXT + 23136);
            return;
        }
        names::format_board_label(rd8(rec + 15) as u64, (buf as u64));
        names::print_by_mode(TEXT + 23728, buf, names::find_record_by_key(kind as i64 as u64, tbl, 43));
        let sub = rd32(rec + 16) as i32;
        match (kind, sub) {
            (49 | 279, 280) => {
                names::print_by_mode(TEXT + 23744, names::find_record_by_key(280, tbl, 43), lw(rec + 20), pct);
            }
            (49 | 279, -1) => {
                names::print_by_mode(TEXT + 23768, pct);
            }
            (17, 256) => {
                names::print_cpu_percent(rec, 2, tbl, 43);
            }
            (17, 264) => {
                names::print_by_mode(TEXT + 23640, names::find_record_by_key(264, tbl, 43), pct);
            }
            (17, 265) => {
                names::print_hub_percent(rec, 2, tbl, 43);
            }
            (17, 294) => {
                names::print_by_mode(TEXT_B + 1020);
                names::print_by_mode(TEXT + 23784, pct);
            }
            (17, -1) => {
                names::print_by_mode(TEXT + 23896, pct);
            }
            (k, 289) if k & 0xf0 == 0x20 => {
                names::print_slot_percent(rec, 2, tbl, 43);
            }
            (k, -1) if k & 0xf0 == 0x20 => {
                names::print_by_mode(TEXT + 23160, pct);
            }
            _ => {
                names::print_by_mode(TEXT + 23136);
            }
        }
    }
}

/// 0xbb0c: no arguments: orders the five 168-byte records at the PROM's RAM data (window address 0x1fce8170) by the byte at +48, swapping a pair when the earlier one's byte is smaller.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0bb0c")]
#[unsafe(link_section = ".text.fn_0bb0c")]
pub unsafe extern "C" fn sort_slot_records() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-176",
        "addiu $25,$0,5",
        "addiu $15,$0,4",
        "addiu $13,$0,1",
        "lui $12,0xc000",
        "lui $14,0x1fce",
        "daddiu $12,$12,0",
        "daddiu $14,$14,-8752",
        "dsll32 $12,$12,0x0",
        "lui $24,0x1",
        "dadd $12,$12,$14",
        "or $14,$0,$0",
        "daddu $9,$24,$12",
        "L0bb0c_bb40:",
        "slti $1,$13,5",
        "beq $1,$0,L0bb0c_bc0c",
        "or $10,$9,$0",
        "addu $1,$14,$15",
        "dsll $11,$1,0x2",
        "daddu $11,$11,$1",
        "dsll $11,$11,0x2",
        "daddu $11,$11,$1",
        "dsll $11,$11,0x3",
        "daddu $11,$12,$11",
        "daddu $11,$24,$11",
        "or $5,$0,$0",
        "L0bb0c_bb70:",
        "lbu $2,-19336($9)",
        "lbu $1,-19504($10)",
        "slt $1,$1,$2",
        "daddiu $8,$29,0",
        "daddiu $7,$9,-19384",
        "beq $1,$0,L0bb0c_bc00",
        "addiu $6,$0,21",
        "L0bb0c_bb8c:",
        "addiu $6,$6,-1",
        "daddu $3,$5,$7",
        "ld $3,0($3)",
        "daddu $4,$5,$8",
        "addiu $5,$5,8",
        "bgtz $6,L0bb0c_bb8c",
        "sd $3,0($4)",
        "addiu $6,$0,21",
        "or $5,$0,$0",
        "daddiu $7,$9,-19384",
        "daddiu $8,$10,-19552",
        "L0bb0c_bbb8:",
        "addiu $6,$6,-1",
        "daddu $4,$5,$8",
        "daddu $1,$5,$7",
        "ld $4,0($4)",
        "addiu $5,$5,8",
        "bgtz $6,L0bb0c_bbb8",
        "sd $4,0($1)",
        "addiu $6,$0,21",
        "or $5,$0,$0",
        "daddiu $7,$10,-19552",
        "daddiu $8,$29,0",
        "L0bb0c_bbe4:",
        "addiu $6,$6,-1",
        "daddu $1,$5,$8",
        "ld $1,0($1)",
        "daddu $2,$5,$7",
        "addiu $5,$5,8",
        "bgtz $6,L0bb0c_bbe4",
        "sd $1,0($2)",
        "L0bb0c_bc00:",
        "daddiu $9,$9,168",
        "bne $9,$11,L0bb0c_bb70",
        "or $5,$0,$0",
        "L0bb0c_bc0c:",
        "addiu $13,$13,1",
        "addiu $15,$15,-1",
        "daddiu $9,$10,168",
        "bne $13,$25,L0bb0c_bb40",
        "addiu $14,$14,1",
        "jr $31",
        "daddiu $29,$29,176",
        ".set pop",
    )
}

/// 0xbc28: `(n)`: prints the analysis heading, then for the first `n` slots of the sorted fault records (and any that follow with the same byte at +48 as the one before) calls 0xb598 when that byte is at most 90 or is 95; empty or all-equal tables print a short note instead. Gives 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0bc28")]
#[unsafe(link_section = ".text.fn_0bc28")]
pub unsafe extern "C" fn print_fault_analysis(n: u64) -> u64 {
    unsafe {
        names::sort_slot_records();
        let rule = K + 23952;
        names::print_by_mode(rule);
        names::print_by_mode(rule);
        names::print_by_mode(K + 23960);
        names::print_by_mode(rule);
        let first = rd8(SLOTS + 48);
        let mut same = 1;
        while same < 5 && rd8(SLOTS + 168 * same + 48) == first {
            same += 1;
        }
        if rd32(SLOTS) == u32::MAX || same == 5 {
            names::print_by_mode(K + 23992);
            names::print_by_mode(rule);
            names::print_by_mode(K + 24040);
            return 1;
        }
        let last = SLOTS.wrapping_add(168u64.wrapping_mul(n.wrapping_sub(1)));
        if (n.wrapping_sub(1) as i64) >= 0 || rd8(SLOTS - 120) == first {
            let mut s = SLOTS;
            loop {
                let b = rd8(s + 48);
                if b <= 90 || b == 95 {
                    names::print_link_error_bits(s);
                }
                s += 168;
                if s >= SLOTS + 840 || rd32(s) == u32::MAX {
                    break;
                }
                if last < s && rd8(s + 48) != rd8(s - 120) {
                    break;
                }
            }
        }
        names::print_by_mode(rule);
        names::print_by_mode(K + 24040);
        1
    }
}

/// 0xbf00: `(x, y)`: 0 when the first 48 bytes of two records differ, else 1 when `y`'s byte at +48 is below `x`'s, else 2.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0bf00")]
#[unsafe(link_section = ".text.fn_0bf00")]
pub unsafe extern "C" fn records_equal() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $8,$4,$0",
        "daddiu $9,$4,48",
        "or $2,$5,$0",
        "L0bf00_bf0c:",
        "lw $3,0($2)",
        "lw $1,0($8)",
        "bne $1,$3,L0bf00_bf54",
        "sll $0,$0,0x0",
        "lw $7,4($2)",
        "lw $6,4($8)",
        "daddiu $2,$2,8",
        "bne $6,$7,L0bf00_bf54",
        "daddiu $8,$8,8",
        "bne $8,$9,L0bf00_bf0c",
        "sll $0,$0,0x0",
        "lbu $10,48($4)",
        "lbu $8,48($5)",
        "addiu $9,$0,2",
        "addiu $2,$0,1",
        "slt $8,$8,$10",
        "jr $31",
        "movz $2,$9,$8",
        "L0bf00_bf54:",
        "or $2,$0,$0",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x0bf60: `(key)`: finds the first of the five 168-byte slots 0xbf00 reports as 2 for `key` and overwrites it with the 168 bytes at `key`; 1 then, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0bf60")]
#[unsafe(link_section = ".text.fn_0bf60")]
pub unsafe extern "C" fn slot_replace(key: u64) -> u64 {
    let mut k = 0;
    while k < 5 {
        let slot = SLOTS + 168 * k;
        if unsafe { names::records_equal(slot, key) } == 2 {
            for j in 0..21 {
                unsafe { wr64(slot + 8 * j, rd64(key + 8 * j)) };
            }
            return 1;
        }
        k += 1;
    }
    0
}

/// 0x0c01c: `(key)`: 0 when 0xbf60 replaced a slot; else the slot whose byte at +48 is largest (the first of equals).
#[inline(never)]
#[unsafe(export_name = "rb_fn_0c01c")]
#[unsafe(link_section = ".text.fn_0c01c")]
pub unsafe extern "C" fn slot_highest(key: u64) -> u64 {
    if unsafe { names::slot_replace(key) } != 0 {
        return 0;
    }
    let mut best = SLOTS;
    for k in 0..5 {
        let e = SLOTS + 168 * k;
        if unsafe { rd8(best + 48) } < unsafe { rd8(e + 48) } {
            best = e;
        }
    }
    best
}

/// 0xc0ac: `(list)`: for each 12-byte entry (a word of -1 ends the list) whose first word is 0, raises the byte its second word's pointer in the PROM's table addresses to at least its third word; returns 1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0c0ac")]
#[unsafe(link_section = ".text.fn_0c0ac")]
pub unsafe extern "C" fn check_entry_list() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lw $9,0($4)",
        "addiu $8,$0,-1",
        "beq $9,$8,L0c0ac_c134",
        "or $6,$4,$0",
        "lui $11,0x1fce",
        "lui $10,0x1",
        "lui $7,0xc000",
        "or $5,$9,$0",
        "daddiu $7,$7,0",
        "daddiu $11,$11,-8752",
        "dsll32 $7,$7,0x0",
        "beq $0,$0,L0c0ac_c0f4",
        "dadd $7,$7,$11",
        "L0c0ac_c0e0:",
        "or $9,$11,$0",
        "L0c0ac_c0e4:",
        "sb $9,0($5)",
        "L0c0ac_c0e8:",
        "lw $5,12($6)",
        "beq $5,$8,L0c0ac_c134",
        "daddiu $6,$6,12",
        "L0c0ac_c0f4:",
        "bne $5,$0,L0c0ac_c0e8",
        "sll $0,$0,0x0",
        "lw $5,4($6)",
        "dsll $5,$5,0x3",
        "daddu $5,$7,$5",
        "daddu $5,$10,$5",
        "ld $5,-20312($5)",
        "beq $5,$0,L0c0ac_c0e8",
        "sll $0,$0,0x0",
        "lw $11,8($6)",
        "lbu $9,0($5)",
        "slt $12,$9,$11",
        "bne $12,$0,L0c0ac_c0e0",
        "sll $0,$0,0x0",
        "beq $0,$0,L0c0ac_c0e4",
        "sll $0,$0,0x0",
        "L0c0ac_c134:",
        "jr $31",
        "addiu $2,$0,1",
        ".set pop",
    )
}

/// 0xc13c: `(list)`: a postfix list of 24-byte entries ended by a word of -1: an operand pushes a mask from the PROM's table anded with its doubleword at +16; an entry of type 1 is a logical and (0), or (1) or not (2) of the stack; returns the bottom value, or 0 when the stack runs short.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0c13c")]
#[unsafe(link_section = ".text.fn_0c13c")]
pub unsafe extern "C" fn evaluate_postfix_list() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lw $10,0($4)",
        "addiu $13,$0,-1",
        "daddiu $29,$29,-80",
        "beq $10,$13,L0c13c_c1e8",
        "or $2,$4,$0",
        "lui $8,0x1fce",
        "daddiu $7,$29,-8",
        "or $9,$13,$0",
        "addiu $12,$0,1",
        "lui $11,0x1",
        "lui $6,0xc000",
        "addiu $14,$0,2",
        "daddiu $6,$6,0",
        "daddiu $8,$8,-8752",
        "dsll32 $6,$6,0x0",
        "beq $0,$0,L0c13c_c1b0",
        "dadd $6,$6,$8",
        "L0c13c_c180:",
        "dsll $10,$8,0x3",
        "daddu $10,$6,$10",
        "ld $15,16($2)",
        "daddu $10,$11,$10",
        "ld $10,-19912($10)",
        "daddiu $7,$7,8",
        "addiu $9,$9,1",
        "and $10,$10,$15",
        "sd $10,0($7)",
        "L0c13c_c1a4:",
        "lw $10,24($2)",
        "beq $10,$13,L0c13c_c1e8",
        "daddiu $2,$2,24",
        "L0c13c_c1b0:",
        "bne $10,$12,L0c13c_c180",
        "lw $8,8($2)",
        "beq $8,$0,L0c13c_c1f4",
        "sll $0,$0,0x0",
        "beq $8,$12,L0c13c_c220",
        "sll $0,$0,0x0",
        "bne $8,$14,L0c13c_c1a4",
        "sll $0,$0,0x0",
        "bltz $9,L0c13c_c268",
        "sll $0,$0,0x0",
        "ld $15,0($7)",
        "sltiu $15,$15,1",
        "beq $0,$0,L0c13c_c1a4",
        "sd $15,0($7)",
        "L0c13c_c1e8:",
        "ld $2,0($29)",
        "L0c13c_c1ec:",
        "jr $31",
        "daddiu $29,$29,80",
        "L0c13c_c1f4:",
        "blez $9,L0c13c_c260",
        "sll $0,$0,0x0",
        "ld $24,-8($7)",
        "beq $24,$0,L0c13c_c244",
        "addiu $9,$9,-1",
        "ld $25,0($7)",
        "beq $25,$0,L0c13c_c244",
        "addiu $8,$0,1",
        "L0c13c_c214:",
        "daddiu $7,$7,-8",
        "beq $0,$0,L0c13c_c1a4",
        "sd $8,0($7)",
        "L0c13c_c220:",
        "blez $9,L0c13c_c270",
        "sll $0,$0,0x0",
        "ld $1,-8($7)",
        "beq $1,$0,L0c13c_c24c",
        "addiu $9,$9,-1",
        "addiu $8,$0,1",
        "L0c13c_c238:",
        "daddiu $7,$7,-8",
        "beq $0,$0,L0c13c_c1a4",
        "sd $8,0($7)",
        "L0c13c_c244:",
        "beq $0,$0,L0c13c_c214",
        "or $8,$0,$0",
        "L0c13c_c24c:",
        "ld $3,0($7)",
        "bne $3,$0,L0c13c_c238",
        "addiu $8,$0,1",
        "beq $0,$0,L0c13c_c238",
        "or $8,$0,$0",
        "L0c13c_c260:",
        "beq $0,$0,L0c13c_c1ec",
        "or $2,$0,$0",
        "L0c13c_c268:",
        "beq $0,$0,L0c13c_c1ec",
        "or $2,$0,$0",
        "L0c13c_c270:",
        "beq $0,$0,L0c13c_c1ec",
        "or $2,$0,$0",
        ".set pop",
    )
}

/// 0x0c278: `(p)`: 1 unless 0xc13c accepts the 24-byte record indexed by `p[0]` and 0xc0ac then rejects the 12-byte record indexed by `p[1]`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0c278")]
#[unsafe(link_section = ".text.fn_0c278")]
pub unsafe extern "C" fn pair_check(p: u64) -> u64 {
    const B: u64 = 0xC000_0000_1FC7_4CC8;
    let i = sx(unsafe { rd32(p) });
    if unsafe { names::evaluate_postfix_list(B.wrapping_add(i.wrapping_mul(24)).wrapping_add(0x64ce8)) } == 0 {
        return 1;
    }
    let j = sx(unsafe { rd32(p + 4) });
    (unsafe { names::check_entry_list(B.wrapping_add(j.wrapping_mul(12)).wrapping_add(0x65348)) } == 1) as u64
}

/// 0xc318: `(v)`: 1 when `v` fits in 32 bits, is not zero and its set bits form one run; else 0.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0c318")]
#[unsafe(link_section = ".text.fn_0c318")]
pub unsafe extern "C" fn mask_is_valid() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dsrl32 $1,$4,0x0",
        "beq $1,$0,L0c318_c32c",
        "or $2,$0,$0",
        "jr $31",
        "sll $0,$0,0x0",
        "L0c318_c32c:",
        "beq $4,$0,L0c318_c3c0",
        "addiu $8,$0,3",
        "addiu $9,$0,1",
        "addiu $7,$0,2",
        "beq $0,$0,L0c318_c358",
        "or $2,$0,$0",
        "L0c318_c344:",
        "andi $2,$4,0x1",
        "sltu $2,$0,$2",
        "L0c318_c34c:",
        "dsrl $4,$4,0x1",
        "beq $4,$0,L0c318_c394",
        "sll $0,$0,0x0",
        "L0c318_c358:",
        "beq $2,$0,L0c318_c344",
        "sll $0,$0,0x0",
        "beq $9,$2,L0c318_c380",
        "sll $0,$0,0x0",
        "beq $7,$2,L0c318_c3ac",
        "sll $0,$0,0x0",
        "bne $8,$2,L0c318_c34c",
        "sll $0,$0,0x0",
        "beq $0,$0,L0c318_c34c",
        "addiu $2,$0,3",
        "L0c318_c380:",
        "or $2,$7,$0",
        "and $3,$9,$4",
        "movn $2,$9,$3",
        "beq $0,$0,L0c318_c34c",
        "andi $2,$2,0xff",
        "L0c318_c394:",
        "beq $8,$2,L0c318_c3c0",
        "sll $0,$0,0x0",
        "beq $2,$0,L0c318_c3c0",
        "sll $0,$0,0x0",
        "jr $31",
        "addiu $2,$0,1",
        "L0c318_c3ac:",
        "or $2,$7,$0",
        "andi $3,$4,0x1",
        "movn $2,$8,$3",
        "beq $0,$0,L0c318_c34c",
        "andi $2,$2,0xff",
        "L0c318_c3c0:",
        "jr $31",
        "or $2,$0,$0",
        ".set pop",
    )
}

/// 0xc3c8: `(key, out0, out1)`: for the node in bits 39:32 of `key`, finds its record through 0x45884 and stores two addresses in it (+0x221 and +0x222 plus bits 31:29 of `key`) to `out0` and `out1`; returns 1, or stores zeros and returns 0.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0c3c8")]
#[unsafe(link_section = ".text.fn_0c3c8")]
pub unsafe extern "C" fn find_node_entry() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-48",
        "sd $18,32($29)",
        "addiu $18,$0,-53",
        "dsrl32 $2,$4,0x0",
        "dsll32 $18,$18,0x19",
        "andi $2,$2,0xff",
        "dsll32 $2,$2,0x10",
        "dsra32 $2,$2,0x10",
        "dsll32 $2,$2,0x0",
        "daddu $9,$18,$2",
        "sd $19,8($29)",
        "ori $11,$9,0x2000",
        "addiu $19,$0,-1",
        "ld $11,72($11)",
        "dsrl $19,$19,0x18",
        "and $11,$11,$19",
        "or $9,$9,$11",
        "lw $9,20($9)",
        "or $10,$4,$0",
        "sd $16,16($29)",
        "or $16,$5,$0",
        "sd $17,24($29)",
        "beq $9,$0,L0c3c8_c4cc",
        "or $17,$6,$0",
        "daddu $4,$9,$2",
        "and $4,$19,$4",
        "or $4,$18,$4",
        "sd $10,0($29)",
        "beq $4,$0,L0c3c8_c4cc",
        "sd $31,40($29)",
        "jal fn_45884",
        "addiu $5,$0,17",
        "ld $31,40($29)",
        "bne $2,$0,L0c3c8_c464",
        "or $5,$2,$0",
        "sd $0,0($17)",
        "sd $0,0($16)",
        "beq $0,$0,L0c3c8_c4b4",
        "or $2,$0,$0",
        "L0c3c8_c464:",
        "dsrl32 $7,$2,0x0",
        "lw $6,44($2)",
        "andi $7,$7,0xff",
        "dsll32 $7,$7,0x0",
        "daddu $6,$6,$7",
        "and $6,$19,$6",
        "or $6,$18,$6",
        "lw $6,48($6)",
        "daddu $6,$6,$7",
        "ld $7,0($29)",
        "and $6,$19,$6",
        "dsrl $7,$7,0x1d",
        "or $6,$18,$6",
        "andi $7,$7,0x7",
        "daddiu $8,$6,545",
        "sd $8,0($16)",
        "daddu $6,$6,$7",
        "addiu $2,$0,1",
        "daddiu $6,$6,546",
        "sd $6,0($17)",
        "L0c3c8_c4b4:",
        "ld $19,8($29)",
        "ld $16,16($29)",
        "ld $17,24($29)",
        "ld $18,32($29)",
        "jr $31",
        "daddiu $29,$29,48",
        "L0c3c8_c4cc:",
        "sd $0,0($17)",
        "sd $0,0($16)",
        "beq $0,$0,L0c3c8_c4b4",
        "or $2,$0,$0",
        ".set pop",
    )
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
        names::find_node_entry(key, &mut b0, &mut b8);
        let p2 = rd64(DATA + 12552);
        if p2 != 0 {
            if x >> 58 == 1 && names::mask_is_valid(key >> 7) != 0 {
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
        names::slot_entries_pass(rd32(0xc000_0000_1fcd_4cc8 + 23284) as i32 as i64 as u64);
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
                names::set_limit_bytes(rd64(0xc000_0000_1fce_9098 + 8 * i));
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
            names::store_record(rec);
        }
        restore!(save, rec);
        1
    }
}

/// Raises the setting byte at `p` to at least `floor` when `raise` is set, writing it back as SGI's code does (a second, unconditional store).
#[inline(always)]
unsafe fn raise_byte(p: u64, raise: bool, floor: u8) {
    unsafe {
        let mut v = rd8(p);
        if raise {
            v = v.max(floor);
            wr8(p, v);
        }
        wr8(p, v);
    }
}

/// 0xc9d0, with the routine SGI's list splits off at 0xca54: `(rec)`: with a record, logs it for the setting bytes (codes 295, 267, 270, 271), restores it and returns 1;
/// without one, runs the slot check and raises the bytes the flag words at +12912, +12920 and +12928 select to 80, 40, 70, 90 or 95; returns 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0c9d0")]
#[unsafe(link_section = ".text.fn_0c9d0")]
pub unsafe extern "C" fn log_limit_bytes(rec: u64) -> u64 {
    unsafe {
        if rec == 0 {
            names::slot_entries_pass(lw(TABLE + 23280));
            let w = rd64(DATA + 12912);
            let p = rd64(NODE_PTRS + 120 + 8 * ((w >> 27) & 7));
            if p != 0 {
                raise_byte(p, w >> 62 != 0, 80);
            }
            let p = rd64(DATA + 12696);
            if p != 0 {
                raise_byte(p, w >> 62 != 0, 40);
            }
            let w = rd64(DATA + 12920);
            let p = rd64(NODE_PTRS + 120 + 8 * ((w >> 29) & 7));
            if p != 0 {
                raise_byte(p, w >> 63 != 0, if (w >> 32) & 0xff == 0xff { 70 } else { 90 });
            }
            let p = rd64(DATA + 12544);
            if p != 0 {
                raise_byte(p, rd64(DATA + 12928) >> 63 != 0, 95);
            }
            return 1;
        }
        // SGI's two 168-byte slots: the logged copy at sp and the saved record above it.
        let slots = MaybeUninit::<[u64; 42]>::uninit();
        let f = slots.as_ptr() as u64;
        let save = f + 168;
        let mut p = rd64(DATA + 12544);
        if p != 0 && rd8(p) == 95 {
            copy21(f, rec);
            wr32(f + 28, 0);
            wr32(f + 24, 295);
            log_byte(f, p);
            p = rd64(DATA + 12544);
        }
        copy21(save, rec);
        wr32(rec + 28, 0);
        wr32(rec + 24, 267);
        if p != 0 {
            let v = rd8(p);
            wr8(rec + 48, if v == 95 { 0 } else { v });
            names::store_record(rec);
        }
        let p = rd64(DATA + 12568);
        wr32(rec + 36, 0);
        wr32(rec + 32, 270);
        log_byte(rec, p);
        for i in 0..8u64 {
            wr32(rec + 44, i as u32);
            wr32(rec + 40, 271);
            log_byte(rec, rd64(NODE_PTRS + 120 + 8 * i));
        }
        copy21(rec, save);
        1
    }
}

/// A node word that names this node (id in bits 54 to 61) and has its valid bit 63 set.
#[inline(always)]
unsafe fn word_is_mine(w: u64, me: i64) -> bool {
    ((w >> 54) & 0xff) as i64 == me && w >> 63 != 0
}

/// 0xcd64, with the code SGI's list splits off at 0xcfbc (its out-of-line blocks sit inside that routine): `(rec)`: with a record, logs it with code 266 for the byte at the pointer at +12536,
/// restores it and returns 1; without one, runs the slot check and raises the setting bytes the two node words at +12880 and +12888 select to 40, 70 or 80; returns 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0cd64")]
#[unsafe(link_section = ".text.fn_0cd64")]
pub unsafe extern "C" fn log_or_clamp_limits(rec: u64) -> u64 {
    unsafe {
        if rec != 0 {
            let slots = MaybeUninit::<[u64; 21]>::uninit();
            let save = slots.as_ptr() as u64;
            copy21(save, rec);
            wr32(rec + 28, 0);
            wr32(rec + 24, 266);
            let p = rd64(DATA + 12536);
            if p != 0 {
                wr8(rec + 48, rd8(p));
                names::store_record(rec);
            }
            copy21(rec, save);
            return 1;
        }
        names::slot_entries_pass(lw(TABLE + 23276));
        let w1 = rd64(DATA + 12880);
        let w2 = rd64(DATA + 12888);
        let x1 = rd64(DATA + 12896);
        let x2 = rd64(DATA + 12904);
        let me = rd16(CUR_NODE16) as i16 as i64;
        let p = rd64(DATA + 12696);
        if p != 0 {
            let a = w1 >> 63 != 0 && w1 & 3 == 0 && (x1 >> 42) & 1 != 0;
            let b = w2 >> 63 != 0 && w2 & 3 == 0 && (x2 >> 42) & 1 != 0;
            raise_byte(p, a || b, 80);
        }
        let pa = rd64(NODE_PTRS + 120 + 8 * ((w1 >> 51) & 7));
        let pb = rd64(NODE_PTRS + 120 + 8 * ((w2 >> 51) & 7));
        let ma = word_is_mine(w1, me);
        let mb = word_is_mine(w2, me);
        if pa != 0 {
            raise_byte(pa, ma && w1 & 3 == 0 && (x1 >> 42) & 1 != 0, 70);
        }
        if pb != 0 {
            raise_byte(pb, mb && w2 & 3 == 0 && (x2 >> 42) & 1 != 0, 70);
        }
        if pa != 0 {
            raise_byte(pa, ma && w1 & 3 == 1, 70);
        }
        if pb != 0 {
            raise_byte(pb, mb && w2 & 3 == 1, 70);
        }
        if pa != 0 {
            raise_byte(pa, ma && w1 & 3 == 2, 70);
        }
        if pb != 0 {
            raise_byte(pb, mb && w2 & 3 == 2, 70);
        }
        let p = rd64(DATA + 12528);
        if p != 0 {
            raise_byte(p, (w1 >> 63 != 0 && w1 & 3 == 3) || (w2 >> 63 != 0 && w2 & 3 == 3), 40);
        }
        let p = rd64(DATA + 12568);
        if p != 0 {
            let pick = |x: u64| x & (1 << 45) != 0 || ((x >> 42) & 1 == 0 && x & (1 << 46) != 0);
            let first = (ma && pick(x1)) || (mb && pick(x2));
            let second = (ma && x1 & (1 << 48) != 0) || (mb && x2 & (1 << 48) != 0);
            let mut v = rd8(p);
            if first {
                v = v.max(70);
                wr8(p, v);
            }
            wr8(p, v);
            if second {
                v = v.max(70);
                wr8(p, v);
            }
            wr8(p, v);
        }
        1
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
        let r = names::find_in_list(key, 17);
        if r == 0 {
            return 0;
        }
        let t = names::board_record_address_typed(r);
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
        let v = names::node_record_word(node) as i64;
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

/// 0xd634: `(a, _, b, c)`: the larger of the 0xd540 verdicts on `a` against `b` (when bit 26 of `a` is set) and `c` (bit 27), at least 0 when only `c` runs; a negative one becomes 0 when bits 31 and 30 of `a` are both set, else 70.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0d634")]
#[unsafe(link_section = ".text.fn_0d634")]
pub unsafe extern "C" fn two_window_verdict(a: u64, _unused: u64, b: u64, c: u64) -> i64 {
    unsafe {
        let mut s1 = 0;
        if a & (1 << 26) != 0 {
            s1 = names::check_window(a, b);
        }
        if a & (1 << 27) != 0 {
            let v = names::check_window(a, c);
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

/// 0xd8e8: `(rec)`: with a record, logs it (code 265 for the byte at the pointer at +12528; a copy with code 294 and a label line first when that byte is 95; code 293 for the byte at the pointer at +12752), then runs the three byte-limit routines 0xcd64, 0xc9d0, 0xc7f8 and 0xc680 for as long as each returns 1 and puts the record back; without one, counts the Hub's 15 I/O request entries in states 11 or 6 over two passes and raises the byte at +12528 to 95 when all 30 are, then runs 0xcd64 on its own. Returns the last routine's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0d8e8")]
#[unsafe(link_section = ".text.fn_0d8e8")]
pub unsafe extern "C" fn log_slot_records(rec: u64) -> u64 {
    unsafe {
        save_rec!(save, rec);
        if rec != 0 {
            let mut p = rd64(DATA + 12528);
            wr32(rec + 20, 0);
            wr32(rec + 16, 265);
            if p != 0 {
                if rd8(p) == 95 {
                    let copy = MaybeUninit::<[u64; 21]>::uninit();
                    let c = copy.as_ptr() as u64;
                    copy21(c, rec);
                    wr32(c + 16, 294);
                    wr32(c + 20, 0);
                    wr8(c + 48, rd8(p));
                    names::store_record(c);
                    let mut buf = MaybeUninit::<[u8; 16]>::uninit();
                    names::format_board_label(rd8(c + 15) as u64, (buf.as_mut_ptr() as *mut u8 as u64));
                    names::report_with_local_node(2, TEXT + 24728, lw(c + 4), buf.as_ptr() as u64);
                    p = rd64(DATA + 12528);
                }
                if p != 0 {
                    let v = rd8(p);
                    if v != 95 {
                        wr8(rec + 48, v);
                        names::store_record(rec);
                    }
                }
            }
            let q = rd64(DATA + 12752);
            if q != 0 {
                save_rec!(held, rec);
                wr32(rec + 28, 0);
                wr32(rec + 24, 293);
                log_byte(rec, q);
                restore!(held, rec);
            }
        } else {
            // The Hub's 15 request entries, word B, through the 0x01c0_0000 window.
            let hub = 0x9200_0000_01c0_0000u64.wrapping_add((rd16(CUR_NODE16) as i16 as i64 as u64) << 32);
            let mut busy = 0;
            for _ in 0..2 {
                let mut e = hub;
                loop {
                    let state = (rd64(e + 1032) >> 25) & 0x1f;
                    if state == 11 || state == 6 {
                        busy += 1;
                    }
                    e += 32;
                    if e == hub + 480 {
                        break;
                    }
                }
            }
            if busy == 30 {
                let p = rd64(DATA + 12528);
                if p != 0 {
                    wr8(p, rd8(p).max(95));
                }
            }
        }
        let r = names::log_or_clamp_limits(rec);
        if r != 1 {
            return r;
        }
        let r = names::log_limit_bytes(rec);
        if r != 1 {
            return r;
        }
        let r = names::log_limits(rec);
        if r != 1 {
            return r;
        }
        let r = names::log_or_raise(rec);
        restore!(save, rec);
        r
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
                names::log_or_raise_side_bytes((a0 & MASK40) | NODE, rd32(p + 28) as i32 as i64 as u64, rec)
            }
            2 => {
                if rec != 0 {
                    wr32(rec + 8, 17);
                    wr32(rec + 12, rd8(x + 10) as u32);
                }
                names::log_slot_records(rec)
            }
            9 => {
                if rec != 0 {
                    wr32(rec + 12, rd8(x + 10) as u32);
                }
                names::log_six(rec)
            }
            _ => 1,
        };
        restore!(save, rec);
        r
    }
}

/// 0xe2b0: returns -1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0e2b0")]
#[unsafe(link_section = ".text.fn_0e2b0")]
pub unsafe extern "C" fn unsupported_d() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $31",
        "addiu $2,$0,-1",
        ".set pop",
    )
}

/// 0xdc20: `(x, side, rec)`: with a record, logs it for the four setting bytes of side `side & 1` (codes 256, 258, 260, 262), restores it and returns 1. Without one, when the byte at `x`+57 is 1,
/// raises those bytes to 90 as the flag word at `x`+32 selects, the third to the larger verdict of 0x0d634, and the two bytes at +12520 and +12528 to 70; returns 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0dc20")]
#[unsafe(link_section = ".text.fn_0dc20")]
pub unsafe extern "C" fn log_or_raise_side_bytes(x: u64, side: u64, rec: u64) -> u64 {
    unsafe {
        save_rec!(save, rec);
        let s = side & 1;
        if rec != 0 {
            wr32(rec + 20, s as u32);
            wr32(rec + 16, 256);
            log_byte(rec, rd64(NODE_PTRS + 8 * s));
            for (k, code) in [(2, 258), (4, 260), (6, 262)] {
                let p = rd64(NODE_PTRS + 8 * (s + k));
                if p != 0 {
                    wr32(rec + 28, s as u32);
                    wr32(rec + 24, code);
                    log_byte(rec, p);
                }
            }
            restore!(save, rec);
            return 1;
        }
        if rd8(x + 57) != 1 {
            return 1;
        }
        const TOP: u64 = 0xffff_ffff_c000_0000;
        let p = rd64(NODE_PTRS + 8 * (s + 2));
        let w = lw(x + 32);
        if p != 0 {
            raise_byte(p, w & TOP == 0, 90);
        }
        let p = rd64(NODE_PTRS + 8 * (s + 4));
        if p != 0 {
            raise_byte(p, w & TOP == 0x4000_0000, 90);
        }
        let c = rd64(x + 48);
        let b = rd64(x + 40);
        let a = rd64(x + 32);
        let v = names::two_window_verdict(w, a, b, c);
        let p = rd64(NODE_PTRS + 8 * (s + 6));
        if p != 0 {
            let mut t = rd8(p) as i64;
            if v != 0 {
                if t < v {
                    t = v;
                }
                wr8(p, t as u8);
            }
            wr8(p, t as u8);
        }
        let both = w & TOP == TOP && w & 0x0380_0000 != 0;
        let p = rd64(DATA + 12520);
        if p != 0 {
            raise_byte(p, both, 70);
        }
        let p = rd64(DATA + 12528);
        if p != 0 {
            raise_byte(p, both, 70);
        }
        1
    }
}

/// 0xe2b8: `(board, out)`: copies a default text into `out`, then by the board's class (byte +5, high nibble 1, 2, 3 or 5) looks the board's name variable up through 0x0dfb0 at the offset
/// its table entry of kind 2, 5, 9 or 10 holds (class 1 tries two variables). Returns 0 when one was found, else 1; 1 at once for a null `board` or `out`, and 0 for any other class.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0e2b8")]
#[unsafe(link_section = ".text.fn_0e2b8")]
pub unsafe extern "C" fn read_board_text(board: u64, out: u64) -> u64 {
    unsafe {
        if board == 0 || out == 0 {
            return 1;
        }
        let dflt = G + 27472;
        names::copy_cstr(out, dflt);
        let (kind, off) = match rd8(board + 5) & 0xf0 {
            0x10 => {
                let e = names::first_entry(board, 2);
                if e == 0 {
                    return 1;
                }
                if names::read_variable_value(board, lw(e + 80), out, G + 27480) == 0 {
                    return 0;
                }
                return (names::read_variable_value(board, lw(e + 80), out, G + 27488) != 0) as u64;
            }
            0x20 => (5, 136),
            0x30 => (9, 128),
            0x50 => (10, 92),
            _ => {
                names::copy_cstr(out, dflt);
                return 0;
            }
        };
        let e = names::first_entry(board, kind);
        if e == 0 {
            return 1;
        }
        (names::read_variable_value(board, lw(e + off), out, dflt) != 0) as u64
    }
}

/// 0xe530: `(x, p, rec)`: points the setting pointers at +12712, +12720, +12728, +12736 and +12744 of the data block at bytes of the node entry whose offset is the word at `p`+48 and stores the entry's
/// flag word at +13208. With a record, logs it for the bytes (codes 289, 292, 288, 291) and returns 1. Without one, clears the entry's bytes 88 to 98 and raises the bytes the flag words select to 90 or 80; returns what 0x0e49c says.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0e530")]
#[unsafe(link_section = ".text.fn_0e530")]
pub unsafe extern "C" fn bind_entry_settings(x: u64, p: u64, rec: u64) -> u64 {
    unsafe {
        let e = NODE | (lw(p + 48).wrapping_add(((x >> 32) & 0xff) << 32) & MASK40);
        let w72 = rd32(e + 72);
        let w76 = rd32(e + 76);
        let mut w84 = rd32(e + 84);
        if rec == 0 {
            wr8(e + 98, 0);
            wr8(e + 97, 0);
            wr8(e + 88, 0);
            for i in 1..=8 {
                wr8(e + 88 + i, 0);
            }
        }
        wr64(DATA + 12712, e + 98);
        wr64(DATA + 12744, e + 97);
        wr64(DATA + 12720, e + 88);
        if rd16(p + 10) == 0xc002 {
            let k = rd8(p + 3);
            if k == 1 {
                w84 &= 0xfbfb_f7ff;
            }
            if k < 3 {
                w84 &= !0x1000_0000;
            }
        }
        let b20 = w76 & (1 << 20) != 0;
        let q = if b20 { e + 89 + ((w76 >> 16) & 7) as u64 } else { e + 88 };
        wr64(DATA + 12728, q);
        wr64(DATA + 13208, w84 as u64);
        if rec != 0 {
            let f = MaybeUninit::<[u64; 21]>::uninit();
            let f = f.as_ptr() as u64;
            copy21(f, rec);
            names::read_board_text(x, f + 64);
            let p = rd64(DATA + 12720);
            if rd8(p) != 0 {
                copy21(f, rec);
                wr32(f + 16, 289);
                wr8(f + 48, rd8(p));
                names::store_record(f);
            }
            let p = rd64(DATA + 12744);
            if rd8(p) != 0 {
                copy21(f, rec);
                wr32(f + 16, 289);
                wr32(f + 24, 292);
                wr32(f + 28, 0);
                wr8(f + 48, rd8(p));
                names::store_record(f);
            }
            let p = rd64(DATA + 12712);
            if rd8(p) != 0 {
                copy21(f, rec);
                wr32(f + 16, 289);
                wr32(f + 8, rd8(x + 5) as u32);
                wr32(f + 12, rd8(x + 10) as u32);
                wr32(f + 24, 288);
                wr8(f + 48, rd8(p));
                names::store_record(f);
            }
            for i in 0..8u64 {
                if rd8(e + 89 + i) != 0 {
                    copy21(f, rec);
                    wr32(f + 28, i as u32);
                    wr32(f + 24, 291);
                    wr32(f + 16, 289);
                    wr8(f + 48, rd8(e + 89 + i));
                    names::store_record(f);
                }
            }
            return 1;
        }
        if w84 & (1 << 16) != 0 {
            if w72 & (1 << 28) != 0 {
                if !b20 {
                    let p = rd64(DATA + 12696);
                    if p != 0 {
                        wr8(p, rd8(p).max(90));
                    }
                } else if q != 0 {
                    wr8(q, rd8(q).max(90));
                }
            } else {
                raise_byte(e + 97, w72 & 0xff_0000 != 0, 90);
            }
        }
        if x != -148i64 as u64 {
            raise_byte(x + 148, w84 & 0x7000 != 0, 80);
        }
        if q != 0 {
            raise_byte(q, b20 && w84 & 0x3000 != 0, 80);
        }
        let out = MaybeUninit::<u64>::uninit();
        let r = names::unsupported_d_0e2b0(x, out.as_ptr() as u64);
        if r != -1 {
            if r == 1 {
                let v = lw(out.as_ptr() as u64).wrapping_add(e);
                wr64(DATA + 12736, v.wrapping_add(89));
                if v != -89i64 as u64 {
                    raise_byte(v + 89, w84 & 0x8c00 != 0, 90);
                }
            } else {
                let p = rd64(DATA + 12696);
                if p != 0 {
                    raise_byte(p, w84 & 0xc00 != 0, 90);
                }
            }
        }
        names::slot_entries_pass(lw(TABLE + 23292))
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
            let r = names::pair_check(s0);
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

/// The board a table entry at `q` names: its halfword at +0 carries the node, its word at +4 the offset.
#[inline(always)]
unsafe fn entry_board(q: u64, tag: u64, m: u64) -> u64 {
    unsafe { tag | (m & lw(q + 4).wrapping_add((rd16(q) as i16 as i64 as u64) << 32)) }
}

/// 0xeb00: `(x, p, rec)`: points +12704 of the data block at byte +168 of the node entry `p`+48 names and stores two words at +13184 and +13192, then binds the settings of each class 2 board in slots 8 to 15
/// through 0x0e530. With a record it logs it (code 287) and returns the last bind's answer; without one it raises the limit bytes the slots' flag words select and returns what 0x0e49c says.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0eb00")]
#[unsafe(link_section = ".text.fn_0eb00")]
pub unsafe extern "C" fn apply_slot_settings(x: u64, p: u64, req: u64) -> u64 {
    unsafe {
        let d = opaque(DATA);
        let (tag, m) = (opaque(NODE), opaque(MASK40));
        let e = tag | (m & lw(p + 48).wrapping_add(((x >> 32) & 0xff) << 32));
        let w88 = lw(e + 88);
        let w100 = lw(e + 100);
        let f = MaybeUninit::<[u64; 21]>::uninit();
        let f = f.as_ptr() as u64;
        if req == 0 {
            wr8(e + 168, 0);
            wr64(d + 13184, w88 as u32 as u64);
            wr64(d + 12704, e + 168);
        } else {
            let b = rd8(e + 168);
            wr64(d + 12704, e + 168);
            wr64(d + 13184, w88 as u32 as u64);
            if b != 0 {
                copy21(f, req);
                wr32(f + 8, 287);
                let q = p + (lw(p + 184) << 3);
                wr32(f + 12, rd8(entry_board(q - 8, tag, m) + 10) as u32);
                wr8(f + 48, rd8(e + 168));
                names::store_record(f);
            }
        }
        let mut result = 1;
        // SGI reads a stale stack word here when no slot qualifies, which the nibble test below cannot reach.
        let mut board = 0;
        let (mut next1, mut next2) = (p, e);
        let mut n = 8;
        while n != 0 {
            n -= 1;
            let (s1, s2) = (next1, next2);
            next1 += 8;
            next2 += 4;
            if rd8(s1 + 58) & 4 == 0 {
                continue;
            }
            wr64(d + 13192, rd32(s2 + 136) as u64);
            board = entry_board(s1 + 56, tag, m);
            if req != 0 {
                copy21(f, req);
            }
            let c = rd8(board + 5);
            if c == 0x11 || c == 0x50 || c & 0xf0 != 0x20 {
                continue;
            }
            let v = names::first_entry(board, 5);
            if req != 0 {
                wr32(f + 8, rd8(board + 5) as u32);
                wr32(f + 12, rd8(board + 10) as u32);
                result = names::bind_entry_settings(board, v, f);
                if rd8(board + 148) != 0 && rd8(board + 5) != 0x11 {
                    copy21(f, req);
                    wr32(f + 8, rd8(board + 5) as u32);
                    wr32(f + 12, rd8(board + 10) as u32);
                    wr8(f + 48, rd8(board + 148));
                    names::store_record(f);
                }
                continue;
            }
            names::bind_entry_settings(board, v, 0);
            let w = lw(s2 + 104);
            let side = board.wrapping_add(148);
            let low = rd8(p + 1) < 3;
            let q = rd64(d + 12704);
            if low && q != 0 {
                raise_byte(q, w & 0x10010 == 0x10010, 95);
            }
            if side != 0 {
                raise_byte(side, w & 0x2_0000 != 0, 70);
            }
            let q = rd64(d + 12696);
            if q != 0 {
                raise_byte(q, w & 0x2_0000 != 0, 60);
            }
            if side != 0 {
                raise_byte(side, w & 0x1_0000 != 0, 70);
            }
            if q != 0 {
                raise_byte(q, w & 0x1_0000 != 0, 60);
            }
            let q = rd64(d + 12712);
            if q != 0 {
                raise_byte(q, w & 0x20 != 0, 80);
            }
            if e != -168i64 as u64 {
                raise_byte(e + 168, w & 2 != 0, 90);
            }
            if side != 0 {
                raise_byte(side, w & 1 != 0, 70);
            }
            if q != 0 {
                raise_byte(q, w & 1 != 0, 70);
            }
        }
        if req != 0 {
            return result;
        }
        let n = ((w100 as u32) >> 24) & 0xf;
        if w88 & 2 != 0 && (8..16).contains(&n) {
            let a = p + 8 * n as u64;
            if rd8(a - 6) & 4 != 0 {
                let s0 = entry_board(a - 8, tag, m);
                if s0 != -148i64 as u64 {
                    wr8(s0 + 148, rd8(s0 + 148).max(70));
                }
                if rd8(board + 5) & 0xf0 == 0x20 {
                    let v = names::first_entry(s0, 5);
                    let q = tag | (m & lw(v + 48).wrapping_add(((s0 >> 32) & 0xff) << 32));
                    if q != -98i64 as u64 {
                        wr8(q + 98, rd8(q + 98).max(70));
                    }
                }
            }
        }
        names::slot_entries_pass(lw(TABLE + 23288))
    }
}

/// 0xf14c: `(key)`: the address of the record 0x50320 gives for the board 0x45884 finds on the node in `key`; 0 when there is none.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0f14c")]
#[unsafe(link_section = ".text.fn_0f14c")]
pub unsafe extern "C" fn board_record_address() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-16",
        "sd $31,0($29)",
        "addiu $5,$0,49",
        "jal fn_45884",
        "sd $16,8($29)",
        "bne $2,$0,L0f14c_f180",
        "or $16,$2,$0",
        "or $7,$0,$0",
        "L0f14c_f16c:",
        "ld $31,0($29)",
        "or $2,$7,$0",
        "ld $16,8($29)",
        "jr $31",
        "daddiu $29,$29,16",
        "L0f14c_f180:",
        "or $4,$2,$0",
        "jal fn_50320",
        "addiu $5,$0,9",
        "addiu $9,$0,-1",
        "dsrl32 $8,$16,0x0",
        "dsrl $9,$9,0x18",
        "lw $7,48($2)",
        "andi $8,$8,0xff",
        "dsll32 $8,$8,0x0",
        "daddu $7,$7,$8",
        "addiu $8,$0,-53",
        "dsll32 $8,$8,0x19",
        "and $7,$7,$9",
        "beq $0,$0,L0f14c_f16c",
        "or $7,$7,$8",
        ".set pop",
    )
}

/// 0xf1bc: `(key)`: the address of the record 0x50320 gives for `key` with 2, placed on the node in `key`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0f1bc")]
#[unsafe(link_section = ".text.fn_0f1bc")]
pub unsafe extern "C" fn board_record_address_typed() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-16",
        "addiu $5,$0,2",
        "sd $30,8($29)",
        "sd $31,0($29)",
        "jal fn_50320",
        "or $30,$4,$0",
        "dsrl32 $3,$30,0x0",
        "ld $30,8($29)",
        "addiu $4,$0,-1",
        "dsrl $4,$4,0x18",
        "lw $2,48($2)",
        "andi $3,$3,0xff",
        "ld $31,0($29)",
        "daddiu $29,$29,16",
        "dsll32 $3,$3,0x0",
        "daddu $2,$2,$3",
        "addiu $3,$0,-53",
        "dsll32 $3,$3,0x19",
        "and $2,$2,$4",
        "jr $31",
        "or $2,$2,$3",
        ".set pop",
    )
}

/// 0xf210: `(key, cursor)`: advances the cursor through 0x474a8, stores it, and returns the next record's address on the node in `key`, or 0 at the end.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0f210")]
#[unsafe(link_section = ".text.fn_0f210")]
pub unsafe extern "C" fn advance_board_cursor() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-32",
        "sd $4,8($29)",
        "sd $31,0($29)",
        "addiu $6,$0,1",
        "sd $19,16($29)",
        "or $19,$5,$0",
        "jal fn_474a8",
        "ld $5,0($5)",
        "addiu $4,$0,-1",
        "ld $31,0($29)",
        "or $6,$2,$0",
        "bne $2,$0,L0f210_f24c",
        "sd $2,0($19)",
        "beq $0,$0,L0f210_f278",
        "or $2,$0,$0",
        "L0f210_f24c:",
        "dsrl $4,$4,0x18",
        "ld $3,8($29)",
        "dsrl32 $3,$3,0x0",
        "lw $2,48($2)",
        "andi $3,$3,0xff",
        "dsll32 $3,$3,0x0",
        "daddu $2,$2,$3",
        "addiu $3,$0,-53",
        "dsll32 $3,$3,0x19",
        "and $2,$2,$4",
        "or $2,$2,$3",
        "L0f210_f278:",
        "ld $19,16($29)",
        "jr $31",
        "daddiu $29,$29,32",
        ".set pop",
    )
}

/// 0xf284: `(x, rec)`: with a record, reads the board's name text into `rec`+64; returns 1 at once when bit 2 of the board's byte +9 is set. Otherwise hands each of its `x`+23 entries (offsets at +36
/// on the board's node) to 0x0e0e4 and returns the first answer other than 1; else puts `rec` back and returns 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0f284")]
#[unsafe(link_section = ".text.ovf.fn_0f284")]
pub unsafe extern "C" fn dispatch_board_entries(x: u64, rec: u64) -> u64 {
    unsafe {
        save_rec!(save, rec);
        if rec != 0 {
            names::read_board_text(x, rec + 64);
        }
        if rd8(x + 9) & 4 != 0 {
            return 1;
        }
        let node = ((x >> 32) & 0xff) << 32;
        let mut i = 0;
        while i < rd8(x + 23) as u64 {
            let r = names::dispatch_tag(x, NODE | (MASK40 & lw(x + 36 + 4 * i).wrapping_add(node)), rec);
            if r != 1 {
                return r;
            }
            i += 1;
        }
        restore!(save, rec);
        1
    }
}

/// 0xf3b4: `(node, rec)`: finds the node's type 0x41 board and, unless its byte +9 has bit 2, applies its two kind 4 entries through 0x0eb00; with none, binds the settings of the type 0x21 board
/// through 0x0e530 with a copy of `rec` that names type 33. Returns the last call's answer, or 1 when no board is found.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0f3b4")]
#[unsafe(link_section = ".text.fn_0f3b4")]
pub unsafe extern "C" fn apply_node_board_settings(node: u64, rec: u64) -> u64 {
    unsafe {
        let nb = node << 32;
        let base = NODE.wrapping_add(nb);
        let find = |kind: u64| {
            let off = rd64((base | 0x2000) + 72) & MASK40;
            let w = lw((base | off) + 20);
            let key = if w == 0 { 0 } else { NODE | (MASK40 & w.wrapping_add(nb)) };
            names::find_in_list(key, kind)
        };
        let b = find(65);
        if b != 0 {
            if rd8(b + 9) & 4 != 0 {
                return 1;
            }
            let e1 = names::first_entry(b, 4);
            if e1 != 0 {
                let e2 = names::next_board_entry(b, e1, 4);
                let r = names::apply_slot_settings(b, e1, rec);
                if e2 == 0 {
                    return r;
                }
                return names::apply_slot_settings(b, e2, rec);
            }
        }
        let s = find(33);
        if s == 0 {
            return 1;
        }
        let v = names::first_entry(s, 5);
        wr64(DATA + 12704, 0);
        if rec == 0 {
            return names::bind_entry_settings(s, v, 0);
        }
        let f = MaybeUninit::<[u64; 21]>::uninit();
        let f = f.as_ptr() as u64;
        copy21(f, rec);
        wr32(f + 8, 33);
        wr32(f + 12, rd8(s + 10) as u32);
        names::bind_entry_settings(s, v, f)
    }
}

/// 0xf594: `(rec)`: stores the 168-byte record `rec` over the one 0x0c01c finds for it when that one's byte at +48 is lower; `rec` itself is left as it was; always 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0f594")]
#[unsafe(link_section = ".text.fn_0f594_nw03")]
pub unsafe extern "C" fn store_record(rec: u64) -> u64 {
    unsafe {
        let mut save = core::mem::MaybeUninit::<[u64; 21]>::uninit();
        let save_at = save.as_mut_ptr() as u64;
        copy21(save_at, rec);
        let v = names::slot_highest(rec);
        if v != 0 && rd8(v + 48) < rd8(rec + 48) {
            copy21(v, rec);
        }
        copy21(rec, save_at);
        1
    }
}

/// 0xf688: `(node)`: points the data block's setting pointers at bytes of the node's two kind 0x11 board entries and copies the settings' words and byte pointers out of the type 2 board record
/// 0xf1bc finds (not checked for none) and the record 0xf14c finds; returns 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0f688")]
#[unsafe(link_section = ".text.fn_0f688")]
pub unsafe extern "C" fn bind_node_board_pointers(node: u64) -> u64 {
    unsafe {
        let d = opaque(DATA);
        let s = names::find_in_list(first_record(node), 17);
        let mut cur = 0u64;
        let cursor = &mut cur as *mut u64 as u64;
        let a = names::advance_board_cursor(s, cursor);
        if a != 0 {
            wr64(d + 12504, a + 61);
            wr64(d + 12488, a + 60);
            wr64(d + 12472, a + 59);
            wr64(d + 12456, a + 58);
            wr64(d + 12856, rd32(a + 32) as u64);
        }
        let b = names::advance_board_cursor(s, cursor);
        if b != 0 {
            wr64(d + 12512, b + 61);
            wr64(d + 12496, b + 60);
            wr64(d + 12480, b + 59);
            wr64(d + 12464, b + 58);
            wr64(d + 12864, rd32(b + 32) as u64);
        }
        let r = names::board_record_address_typed(s);
        wr64(d + 12904, rd64(r + 0x1d0));
        wr64(d + 12912, rd64(r + 0x1e8));
        wr64(d + 12920, rd64(r + 0x1f8));
        wr64(d + 12928, rd64(r + 0x208));
        wr64(d + 12872, rd64(r + 0x1a0));
        wr64(d + 12944, rd64(r + 0x238));
        wr64(d + 12888, rd64(r + 0x1c0));
        wr64(d + 12936, rd64(r + 0x218));
        wr64(d + 12896, rd64(r + 0x1c8));
        wr64(d + 12880, rd64(r + 0x1b8));
        let tbl = d + 0x8000;
        for i in 1..=15 {
            wr64(tbl - 19776 + 8 * i, rd64(r + 0x238 + 8 * i));
        }
        wr64(d + 12568, r + 545);
        wr64(d + 12560, r + 776);
        wr64(d + 12552, r + 744);
        wr64(d + 12528, r + 784);
        wr64(d + 12520, r + 473);
        wr64(d + 13128, rd64(r + 0x300));
        wr64(d + 13120, rd64(r + 0x2f8));
        wr64(d + 12992, rd64(r + 0x2e0));
        wr64(d + 12984, rd64(r + 0x2d8));
        wr64(d + 12976, rd64(r + 0x2d0));
        wr64(d + 12968, rd64(r + 0x2c8));
        wr64(d + 12960, rd64(r + 0x2c0));
        wr64(d + 12952, rd64(r + 0x2b8));
        wr64(d + 12544, r + 544);
        wr64(d + 12536, r + 472);
        wr64(d + 12752, r + 785);
        for k in 0..8 {
            wr64(tbl - 20192 + 8 * k, r + 546 + k);
        }
        let c = names::board_record_address(s);
        if c != 0 {
            wr64(d + 12640, c + 56);
            for j in 0..6 {
                wr64(tbl - 20120 + 8 * j, c + 57 + j);
                wr64(tbl - 19632 + 8 * j, rd64(c + 8 + 8 * j));
            }
        }
        wr64(d + 12696, TABLE + 21684);
        1
    }
}

/// 0xf99c: `(buf, mode, v)`: writes `v` into `buf`, then looks it up in the byte-pair table for `mode` 1 or 2 and appends its name; mode 0, a `v` of 0 or 127 and a missing entry report an error through 0x4cf50 and return -1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0f99c")]
#[unsafe(link_section = ".text.fn_0f99c")]
pub unsafe extern "C" fn text_for_value() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-64",
        "sd $31,48($29)",
        "sd $17,32($29)",
        "lui $24,0x1fc6",
        "or $17,$4,$0",
        "sd $19,24($29)",
        "or $19,$5,$0",
        "sd $18,40($29)",
        "or $18,$6,$0",
        "daddiu $24,$24,-8216",
        "beq $5,$0,L0f99c_fafc",
        "sd $16,56($29)",
        "addiu $1,$0,2",
        "lui $16,0xc000",
        "beq $5,$1,L0f99c_fb48",
        "daddiu $16,$16,0",
        "addiu $2,$0,1",
        "beq $5,$2,L0f99c_fb94",
        "dsll32 $16,$16,0x0",
        "dadd $16,$16,$24",
        "L0f99c_f9ec:",
        "or $4,$17,$0",
        "daddiu $5,$16,18792",
        "jal fn_581b4",
        "or $6,$18,$0",
        "lbu $24,0($17)",
        "beq $24,$0,L0f99c_fa14",
        "sll $0,$0,0x0",
        "L0f99c_fa08:",
        "lbu $25,1($17)",
        "bne $25,$0,L0f99c_fa08",
        "daddiu $17,$17,1",
        "L0f99c_fa14:",
        "beq $18,$0,L0f99c_fc18",
        "addiu $31,$0,127",
        "beq $18,$31,L0f99c_fbe4",
        "or $4,$17,$0",
        "beq $19,$0,L0f99c_fbe4",
        "or $4,$17,$0",
        "ld $4,0($29)",
        "addiu $5,$0,-4",
        "andi $3,$4,0x3",
        "and $2,$5,$4",
        "lw $2,0($2)",
        "dsll $3,$3,0x3",
        "sll $3,$3,0x0",
        "sllv $2,$2,$3",
        "srl $2,$2,0x18",
        "bne $2,$0,L0f99c_fa88",
        "sll $0,$0,0x0",
        "beq $0,$0,L0f99c_fa8c",
        "sll $0,$0,0x0",
        "L0f99c_fa60:",
        "daddiu $4,$4,2",
        "andi $3,$4,0x3",
        "and $2,$5,$4",
        "lw $2,0($2)",
        "dsll $3,$3,0x3",
        "sll $3,$3,0x0",
        "sllv $2,$2,$3",
        "srl $2,$2,0x18",
        "beq $2,$0,L0f99c_fa90",
        "daddiu $11,$4,1",
        "L0f99c_fa88:",
        "bne $2,$18,L0f99c_fa60",
        "L0f99c_fa8c:",
        "daddiu $11,$4,1",
        "L0f99c_fa90:",
        "and $10,$5,$11",
        "andi $11,$11,0x3",
        "lw $10,0($10)",
        "dsll $11,$11,0x3",
        "sll $11,$11,0x0",
        "sllv $10,$10,$11",
        "sra $10,$10,0x18",
        "beq $2,$0,L0f99c_fc2c",
        "andi $10,$10,0xff",
        "andi $12,$10,0x80",
        "beq $12,$0,L0f99c_fbf4",
        "daddiu $5,$16,18840",
        "or $4,$17,$0",
        "andi $6,$10,0x7f",
        "jal fn_581b4",
        "or $18,$6,$0",
        "L0f99c_fad0:",
        "or $4,$17,$0",
        "L0f99c_fad4:",
        "ld $19,24($29)",
        "jal fn_3aaf0",
        "daddiu $5,$16,18864",
        "ld $31,48($29)",
        "ld $16,56($29)",
        "ld $17,32($29)",
        "or $2,$18,$0",
        "ld $18,40($29)",
        "jr $31",
        "daddiu $29,$29,64",
        "L0f99c_fafc:",
        "addiu $15,$0,8",
        "lui $14,0x1fcc",
        "lui $24,0x1fc6",
        "daddiu $14,$14,19656",
        "daddiu $24,$24,-8216",
        "lui $16,0xc000",
        "lui $13,0xc000",
        "daddiu $16,$16,0",
        "daddiu $13,$13,0",
        "dsll32 $16,$16,0x0",
        "sw $15,16($29)",
        "dsll32 $13,$13,0x0",
        "dadd $16,$16,$24",
        "dadd $13,$13,$14",
        "daddiu $15,$16,18776",
        "sd $15,8($29)",
        "daddiu $13,$13,28200",
        "beq $0,$0,L0f99c_f9ec",
        "sd $13,0($29)",
        "L0f99c_fb48:",
        "addiu $31,$0,7",
        "lui $16,0xc000",
        "lui $24,0x1fc6",
        "daddiu $16,$16,0",
        "daddiu $24,$24,-8216",
        "dsll32 $16,$16,0x0",
        "dadd $16,$16,$24",
        "lui $24,0xc000",
        "lui $25,0x1fcc",
        "daddiu $24,$24,0",
        "sw $31,16($29)",
        "daddiu $25,$25,19656",
        "dsll32 $24,$24,0x0",
        "daddiu $31,$16,18784",
        "sd $31,8($29)",
        "dadd $24,$24,$25",
        "daddiu $24,$24,28352",
        "beq $0,$0,L0f99c_f9ec",
        "sd $24,0($29)",
        "L0f99c_fb94:",
        "addiu $31,$0,5",
        "lui $16,0xc000",
        "lui $24,0x1fc6",
        "daddiu $16,$16,0",
        "daddiu $24,$24,-8216",
        "dsll32 $16,$16,0x0",
        "dadd $16,$16,$24",
        "lui $24,0xc000",
        "lui $25,0x1fcc",
        "daddiu $24,$24,0",
        "sw $31,16($29)",
        "daddiu $25,$25,19656",
        "dsll32 $24,$24,0x0",
        "daddiu $31,$16,18784",
        "sd $31,8($29)",
        "dadd $24,$24,$25",
        "daddiu $24,$24,28456",
        "beq $0,$0,L0f99c_f9ec",
        "sd $24,0($29)",
        "or $4,$17,$0",
        "L0f99c_fbe4:",
        "jal fn_4cf50",
        "daddiu $5,$16,18816",
        "beq $0,$0,L0f99c_fad0",
        "addiu $18,$0,-1",
        "L0f99c_fbf4:",
        "or $18,$10,$0",
        "lw $7,16($29)",
        "or $4,$17,$0",
        "daddiu $5,$16,18856",
        "ld $6,8($29)",
        "jal fn_581b4",
        "subu $7,$10,$7",
        "beq $0,$0,L0f99c_fad4",
        "or $4,$17,$0",
        "L0f99c_fc18:",
        "or $4,$17,$0",
        "jal fn_4cf50",
        "daddiu $5,$16,18808",
        "beq $0,$0,L0f99c_fad0",
        "addiu $18,$0,-1",
        "L0f99c_fc2c:",
        "or $4,$17,$0",
        "jal fn_4cf50",
        "daddiu $5,$16,18832",
        "beq $0,$0,L0f99c_fad0",
        "addiu $18,$0,-1",
        ".set pop",
    )
}

/// 0xfc40: `(buf, word, count, parity)`: writes through 0x581b4 one line naming a memory position decoded from `word` (bits 29:27, and a parity of its bits 20, 18, 10 and bit 1 of `parity`), in one of two formats by the machine word at 0x9000000010000090 and one more for a negative `count`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0fc40")]
#[unsafe(link_section = ".text.fn_0fc40")]
pub unsafe extern "C" fn format_error_line() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dsrl $11,$5,0x1b",
        "dsrl $15,$5,0xa",
        "or $9,$6,$0",
        "sra $12,$7,0x1",
        "lui $1,0x9000",
        "lui $2,0x1000",
        "ori $2,$2,0x90",
        "dsll32 $1,$1,0x0",
        "dsrl $14,$5,0x14",
        "or $1,$1,$2",
        "daddiu $29,$29,-16",
        "dsrl $13,$5,0x12",
        "lw $1,0($1)",
        "xor $13,$13,$14",
        "xor $12,$12,$15",
        "andi $11,$11,0x7",
        "xor $12,$12,$13",
        "sd $31,0($29)",
        "beq $1,$0,L0fc40_fcd0",
        "andi $12,$12,0x1",
        "daddu $6,$11,$11",
        "daddu $6,$12,$6",
        "bltz $9,L0fc40_fd20",
        "daddiu $6,$6,1",
        "lui $5,0xc000",
        "lui $7,0x1fc6",
        "daddiu $5,$5,0",
        "daddiu $7,$7,-8216",
        "dsll32 $5,$5,0x0",
        "dadd $5,$5,$7",
        "or $7,$9,$0",
        "jal fn_581b4",
        "daddiu $5,$5,19056",
        "ld $31,0($29)",
        "L0fc40_fcc8:",
        "jr $31",
        "daddiu $29,$29,16",
        "L0fc40_fcd0:",
        "addiu $13,$0,89",
        "addiu $14,$0,76",
        "daddiu $8,$11,48",
        "addiu $7,$0,72",
        "sll $8,$8,0x0",
        "addiu $6,$0,88",
        "movz $7,$14,$12",
        "sltiu $10,$11,4",
        "bltz $9,L0fc40_fd48",
        "movz $6,$13,$10",
        "lui $5,0xc000",
        "lui $10,0x1fc6",
        "daddiu $5,$5,0",
        "daddiu $10,$10,-8216",
        "dsll32 $5,$5,0x0",
        "dadd $5,$5,$10",
        "jal fn_581b4",
        "daddiu $5,$5,19000",
        "beq $0,$0,L0fc40_fcc8",
        "ld $31,0($29)",
        "L0fc40_fd20:",
        "lui $5,0xc000",
        "lui $7,0x1fc6",
        "daddiu $5,$5,0",
        "daddiu $7,$7,-8216",
        "dsll32 $5,$5,0x0",
        "dadd $5,$5,$7",
        "jal fn_581b4",
        "daddiu $5,$5,19040",
        "beq $0,$0,L0fc40_fcc8",
        "ld $31,0($29)",
        "L0fc40_fd48:",
        "lui $5,0xc000",
        "lui $9,0x1fc6",
        "daddiu $5,$5,0",
        "daddiu $9,$9,-8216",
        "dsll32 $5,$5,0x0",
        "dadd $5,$5,$9",
        "jal fn_581b4",
        "daddiu $5,$5,19080",
        "beq $0,$0,L0fc40_fcc8",
        "ld $31,0($29)",
        ".set pop",
    )
}

/// 0xfd70: `(buf, word, count, parity)`: as 0xfc40, with a format each for a negative `count`, one below 16 and one of 16 and over (printed less 16).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0fd70")]
#[unsafe(link_section = ".text.fn_0fd70")]
pub unsafe extern "C" fn format_error_line_alt() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $13,$5,$0",
        "or $9,$6,$0",
        "or $14,$7,$0",
        "dsrl $1,$5,0x1b",
        "addiu $2,$0,89",
        "andi $1,$1,0x7",
        "addiu $12,$0,88",
        "daddiu $10,$1,48",
        "daddiu $29,$29,-16",
        "sll $10,$10,0x0",
        "sd $31,0($29)",
        "sltiu $1,$1,4",
        "bltz $6,L0fd70_fe44",
        "movz $12,$2,$1",
        "slti $2,$6,16",
        "beq $2,$0,L0fd70_fe10",
        "sra $8,$7,0x1",
        "addiu $7,$0,76",
        "or $6,$12,$0",
        "lui $12,0x1fc6",
        "dsrl $14,$5,0xa",
        "daddiu $12,$12,-8216",
        "dsrl $11,$5,0x12",
        "dsrl $13,$5,0x14",
        "lui $5,0xc000",
        "xor $11,$11,$13",
        "xor $8,$8,$14",
        "daddiu $5,$5,0",
        "xor $8,$8,$11",
        "addiu $11,$0,72",
        "dsll32 $5,$5,0x0",
        "andi $8,$8,0x1",
        "dadd $5,$5,$12",
        "daddiu $5,$5,19000",
        "movn $7,$11,$8",
        "jal fn_581b4",
        "or $8,$10,$0",
        "ld $31,0($29)",
        "L0fd70_fe08:",
        "jr $31",
        "daddiu $29,$29,16",
        "L0fd70_fe10:",
        "or $7,$10,$0",
        "addiu $8,$6,-16",
        "lui $5,0xc000",
        "lui $9,0x1fc6",
        "daddiu $5,$5,0",
        "daddiu $9,$9,-8216",
        "dsll32 $5,$5,0x0",
        "or $6,$12,$0",
        "dadd $5,$5,$9",
        "jal fn_581b4",
        "daddiu $5,$5,19024",
        "beq $0,$0,L0fd70_fe08",
        "ld $31,0($29)",
        "L0fd70_fe44:",
        "dsrl $14,$5,0xa",
        "dsrl $9,$5,0x12",
        "or $6,$12,$0",
        "sra $8,$7,0x1",
        "addiu $7,$0,76",
        "dsrl $11,$5,0x14",
        "lui $5,0xc000",
        "xor $8,$8,$14",
        "xor $9,$9,$11",
        "lui $11,0x1fc6",
        "daddiu $5,$5,0",
        "daddiu $11,$11,-8216",
        "dsll32 $5,$5,0x0",
        "xor $8,$8,$9",
        "addiu $9,$0,72",
        "dadd $5,$5,$11",
        "andi $8,$8,0x1",
        "daddiu $5,$5,18976",
        "movn $7,$9,$8",
        "or $8,$10,$0",
        "jal fn_581b4",
        "or $9,$12,$0",
        "beq $0,$0,L0fd70_fe08",
        "ld $31,0($29)",
        ".set pop",
    )
}

/// 0xfea4: prints the string at flash 0x633d0 through 0x57844.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0fea4")]
#[unsafe(link_section = ".text.fn_0fea4")]
pub unsafe extern "C" fn print_fixed_text() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lui $4,0xc000",
        "lui $5,0x1fc6",
        "daddiu $4,$4,0",
        "daddiu $5,$5,-8216",
        "dsll32 $4,$4,0x0",
        "daddiu $29,$29,-16",
        "dadd $4,$4,$5",
        "sd $31,0($29)",
        "jal fn_57844",
        "daddiu $4,$4,21480",
        "ld $31,0($29)",
        "jr $31",
        "daddiu $29,$29,16",
        ".set pop",
    )
}

/// 0x112c4: `(node, tail, ctx)`: announces `node` (0x8c5c, level 16), then dumps the error state (0x11cd8) of each node the current node's error table
/// lists. Without a table it dumps the current node, then, if the discovery table is valid ("PCFG"), each live entry of the current kind that is
/// another node. Ends with 0x8c5c (level 16, `tail`) and 0x8b28 on the printer record's first doubleword and word at +8.
#[inline(never)]
#[unsafe(export_name = "rb_fn_112c4")]
#[unsafe(link_section = ".text.ovf.fn_112c4")]
pub unsafe extern "C" fn walk_error_nodes(node: u64, tail: u64, ctx: u64) -> u64 {
    unsafe {
        let c0 = names::node_number_5ac1c();
        let tbl = rd64(((NODE_IO + (c0 << 32)) | 0x2000) + 208);
        let c1 = names::node_number_5ac1c();
        let kind = rd8(disc(c1) + 40) as i8 as i64 as u64;
        names::log_message_at_level(16, node);
        if !visit_table(tbl, ctx, false) {
            names::dump_node_records(names::node_number_5ac1c(), ctx);
            if rd32(disc(names::node_number_5ac1c())) == 0x5043_4647 {
                let mut i = 0u64;
                if (i as i64) < rd32(disc(names::node_number_5ac1c()) + 8) as i32 as i64 {
                    loop {
                        let ent = disc(names::node_number_5ac1c()) + (i << 9) + 32;
                        if rd8(ent) == 1 && rd32(ent + 4) & 0x8000_0000 == 0 && sx16(rd16(ent + 2) as u64) != u64::MAX {
                            let other = sx16(rd16(ent + 2) as u64);
                            if names::node_number_5ac1c() != other && kind == rd8(ent + 8) as u64 {
                                names::dump_node_records(other, ctx);
                            }
                        }
                        i += 1;
                        if (i as i64) >= rd32(disc(names::node_number_5ac1c()) + 8) as i32 as i64 {
                            break;
                        }
                    }
                }
            }
        }
        names::log_message_at_level(16, tail);
        let w = sx32(rd32(ctx + 8));
        names::drain_log(rd64(ctx), w)
    }
}

/// 0x114fc: `(ctx)`: the same walk as 0x112c4 with no announcement or tail, through 0x11f04, and without the entry flag test.
#[inline(never)]
#[unsafe(export_name = "rb_fn_114fc")]
#[unsafe(link_section = ".text.ovf.fn_114fc")]
pub unsafe extern "C" fn walk_error_nodes_quiet(ctx: u64) {
    unsafe {
        let c0 = names::node_number_5ac1c();
        let tbl = rd64(((NODE_IO + (c0 << 32)) | 0x2000) + 208);
        let c1 = names::node_number_5ac1c();
        let kind = rd8(disc(c1) + 40) as i8 as i64 as u64;
        if visit_table(tbl, ctx, true) {
            return;
        }
        names::dump_node_records_quiet(names::node_number_5ac1c(), ctx);
        if rd32(disc(names::node_number_5ac1c())) != 0x5043_4647 {
            return;
        }
        let mut i = 0u64;
        if rd32(disc(names::node_number_5ac1c()) + 8) as i32 <= 0 {
            return;
        }
        loop {
            let ent = disc(names::node_number_5ac1c()) + (i << 9) + 32;
            if rd8(ent) == 1 && sx16(rd16(ent + 2) as u64) != u64::MAX {
                let other = sx16(rd16(ent + 2) as u64);
                if names::node_number_5ac1c() != other && kind == rd8(ent + 8) as u64 {
                    names::dump_node_records_quiet(other, ctx);
                }
            }
            i += 1;
            if (i as i64) >= rd32(disc(names::node_number_5ac1c()) + 8) as i32 as i64 {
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
        let mut r = names::print_fault_analysis(a);
        if r == 1 {
            wr32(MODE, 2);
            r = names::print_fault_analysis(a);
        }
        r
    }
}

/// 0x1173c: `(p)`: sets the 48 bytes at `p` to 0xff.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1173c")]
#[unsafe(link_section = ".text.fn_1173c")]
pub unsafe extern "C" fn fill_record_ones() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $6,$4,$0",
        "addiu $8,$0,-1",
        "daddiu $7,$4,48",
        "L1173c_11748:",
        "daddiu $6,$6,8",
        "sw $8,-4($6)",
        "bne $6,$7,L1173c_11748",
        "sw $8,-8($6)",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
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
            r = names::fill_record_ones(FRU_RECS + 168 * i);
        }
        r
    }
}

/// 0x117e8: `(fmt, ...)`: formats into a 144-byte buffer (0xadcc). Mode 1 sends it through 0x54ecc with "%s", or "++\t%s" unless it starts with `+`;
/// mode 2 calls the hook word with "%s"; any other mode prints nothing. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_117e8")]
#[unsafe(link_section = ".text.ovf.fn_117e8_nw04")]
pub unsafe extern "C" fn print_by_mode(fmt: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 144]>::uninit();
        let va = [a1, a2, a3, a4, a5, a6, a7];
        names::format_at_cursor(buf.as_mut_ptr() as u64, fmt, va.as_ptr() as u64);
        let mode = rd32(MODE);
        let first = core::ptr::read_volatile(buf.as_ptr() as *const u8);
        let b = buf.as_ptr() as u64;
        if mode == 1 {
            names::report_with_local_node(0, if first == b'+' { S_PLAIN } else { S_PLUS }, b);
        } else if mode == 2 {
            let hook: unsafe extern "C" fn(u64, u64) = core::mem::transmute(rd64(PRINTER_HOOK));
            hook(S_PLAIN, b);
        }
        0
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
            names::console_printf(S_KLCONFIG);
            return 0;
        }
        if names::bind_node_board_pointers(node) == 0 {
            return 0;
        }
        let head = names::find_in_list(link(node, rd32(node_mem(node) + 20)), 17);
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
                names::store_record(req);
            }
            wr32(req, 1000);
            let h = rd16(head + 14) as i16 as i32;
            wr8(req + 48, 0);
            wr32(req + 4, h as u32);
        }
        names::apply_node_board_settings(node, req);
        if head == 0 {
            return 1;
        }
        let mut p = head;
        loop {
            let r = names::dispatch_board_entries(p, req);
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

/// 0x11b84: prints two blank lines and the analysis banner through 0x117e8 in mode 1, then again in mode 2.
#[inline(never)]
#[unsafe(export_name = "rb_fn_11b84")]
#[unsafe(link_section = ".text.ovf.fn_11b84")]
pub unsafe extern "C" fn print_banner_both_modes() -> u64 {
    unsafe {
        wr32(MODE, 1);
        names::print_by_mode(S_NL);
        names::print_by_mode(S_NL);
        names::print_by_mode(S_BEGIN);
        wr32(MODE, 2);
        names::print_by_mode(S_NL);
        names::print_by_mode(S_NL);
        names::print_by_mode(S_BEGIN)
    }
}

/// 0x11c50: `(a, b)`: 0x112c4 on (a, b) with a printer record (0x57844, word 0, word 1).
#[inline(never)]
#[unsafe(export_name = "rb_fn_11c50")]
#[unsafe(link_section = ".text.ovf.fn_11c50")]
pub unsafe extern "C" fn walk_error_nodes_printf(a: u64, b: u64) -> u64 {
    unsafe {
        let mut rec = [printf(), 1u64];
        names::walk_error_nodes(a, b, rec.as_mut_ptr() as u64)
    }
}

/// 0x11c94: 0x114fc on a printer record (0x57844, word 0, word 5).
#[inline(never)]
#[unsafe(export_name = "rb_fn_11c94")]
#[unsafe(link_section = ".text.ovf.fn_11c94")]
pub unsafe extern "C" fn walk_error_nodes_quiet_printf() {
    unsafe {
        let mut rec = [printf(), 5u64];
        names::walk_error_nodes_quiet(rec.as_mut_ptr() as u64);
    }
}

/// 0x11cd8: `(node, ctx)`: node -1 means the current one. Prints a heading (0x8c5c) and walks the chain of component records the node's memory
/// header links to: a record without bit 0 of byte 4 gets the printer's warning text; one with bit 2 of byte 9 is skipped; otherwise type
/// 0x10, 0x20, 0x30 and 0x40 (high nibble of byte 5) call 0x8998, 0x8868, 0x857c and 0x845c. Ends with 0x8b28 on the printer record.
#[inline(never)]
#[unsafe(export_name = "rb_fn_11cd8")]
#[unsafe(link_section = ".text.ovf.fn_11cd8")]
pub unsafe extern "C" fn dump_node_records(node: u64, ctx: u64) -> u64 {
    unsafe {
        let node = if node == u64::MAX { sx16(names::node_number_5ac1c()) } else { node };
        names::log_message_at_level(1, S_ERRNODE, node, node);
        let mut p = first_record(node);
        while p != 0 {
            if rd8(p + 4) & 1 == 0 {
                let print: unsafe extern "C" fn(u64) = core::mem::transmute(rd64(ctx));
                print(S_REMOTE_A);
            } else if rd8(p + 9) & 4 == 0 {
                match rd8(p + 5) & 0xf0 {
                    0x10 => names::print_node_components(p, ctx),
                    0x20 => names::print_node_slot_line(p, ctx),
                    0x30 => names::print_router_errors(p, ctx),
                    0x40 => names::dump_entries(p, ctx),
                    _ => {}
                }
            }
            p = next_rec(p);
        }
        let w = sx32(rd32(ctx + 8));
        names::drain_log(rd64(ctx), w)
    }
}

/// 0x11f04: `(node, ctx)`: the chain walk of 0x11cd8 with no heading or tail; types 0x10, 0x20 and 0x40 call 0x9680, 0x9578 and 0x947c with the node,
/// the record and `ctx`; type 0x30 does nothing.
#[inline(never)]
#[unsafe(export_name = "rb_fn_11f04")]
#[unsafe(link_section = ".text.ovf.fn_11f04")]
pub unsafe extern "C" fn dump_node_records_quiet(node: u64, ctx: u64) {
    unsafe {
        let node = if node == u64::MAX { sx16(names::node_number_5ac1c()) } else { node };
        let mut p = first_record(node);
        while p != 0 {
            if rd8(p + 4) & 1 == 0 {
                let print: unsafe extern "C" fn(u64) = core::mem::transmute(rd64(ctx));
                print(S_REMOTE_B);
            } else if rd8(p + 9) & 4 == 0 {
                match rd8(p + 5) & 0xf0 {
                    0x10 => { names::walk_hub_blocks(node, p, ctx); }
                    0x20 => { names::walk_type5(node, p, ctx); }
                    0x40 => { names::walk_type4(node, p, ctx); }
                    _ => {}
                }
            }
            p = next_rec(p);
        }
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
        let opt = names::pop_word(args);
        if opt == 1 {
            let n = sx16(names::node_number_5ac1c());
            if rd64(node_mem(n)) != 0xbeed_babe {
                return names::console_printf(S_KLCONFIG);
            }
            let mut rec = [printf(), 5u64];
            let r = rec.as_mut_ptr() as u64;
            names::console_printf(S_FRU_BEGIN);
            names::dump_node_records_quiet(n, r);
            names::dump_node_records(n, r);
            names::console_printf(S_FRU_END);
            if rd32(rd64(args + 8)) == 0 {
                names::copy_prom_to_ram(mode_bits());
                names::clear_prom_ranges(mode_bits());
                names::fatal_reset_entry(2, 209, S_CAC);
            }
            names::run_node_analysis(n, printf())
        } else if opt == 2 {
            names::walk_error_nodes_quiet_printf();
            names::walk_error_nodes_printf(S_FRU_BEGIN, S_FRU_END);
            if rd32(rd64(args + 8)) == 0 {
                names::copy_prom_to_ram(mode_bits());
                names::clear_prom_ranges(mode_bits());
                names::fatal_reset_entry(2, 210, S_CAC);
            }
            names::print_node_fault_header(printf())
        } else {
            names::console_printf(S_INVALID)
        }
    }
}

/// 0x1a890: `(w, _, pf)`: prints one Hub error spool entry through `pf`: the entry number line, the command fields of `w` (0x1a828 spells a field) and the cache line address.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a890")]
#[unsafe(link_section = ".text.ovf.fn_1a890")]
pub unsafe extern "C" fn spool_entry(w: u64, _idx: u64, pf: u64) -> u64 {
    unsafe {
        let pf: unsafe extern "C" fn(u64, ...) -> u64 = core::mem::transmute(pf);
        pf(g!(-32688) + 9472);
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        names::flag_string(b, (w >> 13) & 0x3ff);
        let kind = if (w << 51) as i64 >= 0 { g!(-32688) + 9548 } else { g!(-32688) + 9544 };
        pf(g!(-32688) + 9488, (w >> 23) & 0xff, kind, b, (w >> 9) & 7, (w >> 6) & 7, (w >> 3) & 7);
        let v = names::table_word(w);
        pf(g!(-32688) + 9552, v, (w >> 31) << 7)
    }
}

/// 0x1a948: `(nasid, cpu, pf)`: dumps a node's error spool through `pf`: the heading with the CPU letter, then each doubleword of the spool aligned down to its size (0x1a890), then the trailer.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1a948")]
#[unsafe(link_section = ".text.ovf.fn_1a948")]
pub unsafe extern "C" fn spool_dump(nasid: u64, cpu: u64, pf: u64) -> u64 {
    unsafe {
        let pfn: unsafe extern "C" fn(u64, ...) -> u64 = core::mem::transmute(pf);
        let t0 = g!(-30856);
        let hi = nasid << 32;
        let a7 = t0.wrapping_add(hi);
        let size = if rd64(a7 + 1064) != 0 {
            let s = rd64(a7 + 1064).wrapping_sub(1) as u32;
            sx32(4096u32.wrapping_shl(s & 31))
        } else {
            0
        };
        let s5 = UNCACHED.wrapping_add(hi);
        let end = s5 | (rd64(t0.wrapping_add(hi.wrapping_add(sx32((cpu as u32).wrapping_shl(3)))) + 1048) & M40);
        pfn(g!(-32688) + 9592, nasid, sx32((cpu as u32).wrapping_add(65)));
        let mask = !sx32((size as u32).wrapping_sub(1));
        let start = s5 | (M40 & (end & mask));
        if start < end {
            let mut p = start;
            let mut i = 0u32;
            loop {
                names::spool_entry(rd64(p), i as u64, pf);
                p += 8;
                if p >= end {
                    break;
                }
                i += 1;
            }
        }
        pfn(g!(-32688) + 9624)
    }
}

/// 0x288cc: `(rec, aux)`: prints eight fields of the record at `rec` (offsets 32, 232, 248, 256, 280, 288, 296 and the 272 word twice over), formats its.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_288cc")]
#[unsafe(link_section = ".text.fn_288cc")]
pub unsafe extern "C" fn dump_node_record() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "1:",
        "daddiu $29, $29, -112",
        "sd $16, 80($29)",
        "ld $6, 272($4)",
        "sd $17, 104($29)",
        "or $16, $4, $0",
        "ld $17, -32544($28)",
        "sd $18, 88($29)",
        "or $18, $5, $0",
        "or $5, $6, $0",
        "sd $31, 96($29)",
        "jal fn_57844",
        "daddiu $4, $17, 11240",
        "ld $6, 288($16)",
        "daddiu $4, $17, 11264",
        "jal fn_57844",
        "or $5, $6, $0",
        "ld $5, 296($16)",
        "jal fn_57844",
        "daddiu $4, $17, 11288",
        "ld $5, 256($16)",
        "jal fn_57844",
        "daddiu $4, $17, 11304",
        "ld $6, 280($16)",
        "daddiu $4, $17, 11320",
        "jal fn_57844",
        "or $5, $6, $0",
        "ld $6, 248($16)",
        "daddiu $4, $17, 11344",
        "jal fn_57844",
        "or $5, $6, $0",
        "ld $5, 232($16)",
        "jal fn_57844",
        "daddiu $4, $17, 11368",
        "ld $5, 32($16)",
        "jal fn_57844",
        "daddiu $4, $17, 11384",
        "daddiu $5, $29, 0",
        "jal fn_2b2a4",
        "ld $4, 264($16)",
        "daddiu $6, $29, 0",
        "ld $5, 264($16)",
        "jal fn_57844",
        "daddiu $4, $17, 11400",
        "ld $2, 264($16)",
        "dsrl $2, $2, 0x2",
        "addiu $1, $0, 4",
        "andi $2, $2, 0x1f",
        "addiu $3, $0, 5",
        "beq $2, $1, 4f",
        "addiu $4, $0, 7",
        "beq $2, $3, 4f",
        "nop",
        "beq $2, $4, 4f",
        "nop",
        "2:",
        "ld $16, 80($29)",
        "3:",
        "lw $5, 4($18)",
        "jal fn_287ec",
        "daddiu $4, $29, 0",
        "daddiu $6, $29, 0",
        "lw $5, 4($18)",
        "jal fn_57844",
        "daddiu $4, $17, 11440",
        "ld $31, 96($29)",
        "ld $18, 88($29)",
        "ld $17, 104($29)",
        "jr $31",
        "daddiu $29, $29, 112",
        "4:",
        "jal fn_28820",
        "or $4, $16, $0",
        "beq $2, $0, 2b",
        "daddiu $4, $17, 11424",
        "jal fn_57844",
        "or $5, $2, $0",
        "beq $0, $0, 3b",
        "ld $16, 80($29)",
        "ld $5, 8($4)",
        "daddiu $29, $29, -16",
        "sd $31, 0($29)",
        "sd $16, 8($29)",
        "or $16, $4, $0",
        "jal 1b",
        "ld $4, 0($4)",
        "ld $6, 8($16)",
        "ld $4, -32552($28)",
        "ld $6, 24($6)",
        "daddiu $4, $4, 11864",
        "jal fn_57844",
        "or $5, $6, $0",
        "ld $31, 0($29)",
        "ld $6, 8($16)",
        "ld $16, 8($29)",
        "daddiu $29, $29, 16",
        "addiu $5, $0, 1",
        "jr $31",
        "sw $5, 8($6)",
    )
}

/// 0x2af60: reports and clears the node's errors, returning -1, when it has any flag set; else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2af60")]
#[unsafe(link_section = ".text.ovf.fn_2af60")]
pub unsafe extern "C" fn report_errors(a0: u64) -> i64 {
    unsafe {
        let nasid = (a0 >> 32) & 0xff;
        if names::count_errors(nasid, 0) == 0 {
            return 0;
        }
        names::console_printf(FLASH + STR_ERRORS_AT, a0);
        names::decode_register_fields(nasid, 0);
        names::read_error_state(nasid, 0);
        -1
    }
}

/// 0x2afd4: `report_errors` with a second value in the message.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2afd4")]
#[unsafe(link_section = ".text.ovf.fn_2afd4")]
pub unsafe extern "C" fn report_errors_with(a0: u64, a1: u64) -> i64 {
    unsafe {
        let nasid = (a0 >> 32) & 0xff;
        if names::count_errors(nasid, 0) == 0 {
            return 0;
        }
        names::console_printf(FLASH + STR_ERRORS_AT_VALUE, a1, a0);
        names::decode_register_fields(nasid, 0);
        names::read_error_state(nasid, 0);
        -1
    }
}

/// 0x2b050: `(rec, ref, verbose)`: flags the console state with 0x5571c (10), prints a header with 0x569a8's value, optionally looks up `ref` through 0x37fe0 and.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2b050")]
#[unsafe(link_section = ".text.fn_2b050")]
pub unsafe extern "C" fn show_link_state() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -160",
        "sd $21, 128($29)",
        "or $21, $5, $0",
        "sd $18, 112($29)",
        "or $18, $6, $0",
        "sd $16, 120($29)",
        "or $16, $4, $0",
        "sd $31, 136($29)",
        "jal fn_5571c",
        "addiu $4, $0, 10",
        "sd $19, 144($29)",
        "beq $18, $0, 8f",
        "sd $17, 152($29)",
        "ld $17, -32544($28)",
        "daddiu $19, $17, 21216",
        "1:",
        "jal fn_569a8",
        "nop",
        "or $6, $2, $0",
        "daddiu $4, $17, 21168",
        "jal fn_57844",
        "or $5, $19, $0",
        "beq $21, $0, 2f",
        "nop",
        "ld $4, 0($16)",
        "dsrl32 $4, $4, 0x0",
        "andi $4, $4, 0xff",
        "daddiu $19, $16, 40",
        "dsll32 $4, $4, 0x10",
        "or $5, $19, $0",
        "jal fn_37fe0",
        "dsra32 $4, $4, 0x10",
        "beq $2, $0, 9f",
        "nop",
        "ld $4, 0($16)",
        "dsrl32 $4, $4, 0x0",
        "andi $4, $4, 0xff",
        "dsll32 $4, $4, 0x10",
        "or $5, $19, $0",
        "jal fn_2b3e0",
        "dsra32 $4, $4, 0x10",
        "2:",
        "beq $18, $0, 3f",
        "nop",
        "jal fn_0411c",
        "addiu $4, $0, 13",
        "or $18, $2, $0",
        "or $4, $2, $0",
        "jal fn_2b2a4",
        "daddiu $5, $29, 0",
        "daddiu $6, $29, 0",
        "or $5, $18, $0",
        "jal fn_57844",
        "daddiu $4, $17, 21288",
        "3:",
        "ld $5, 0($16)",
        "jal fn_57844",
        "daddiu $4, $17, 21312",
        "ld $2, 8($16)",
        "beq $2, $0, 7f",
        "ld $19, 144($29)",
        "addiu $5, $0, -1",
        "beq $2, $5, 4f",
        "daddiu $4, $17, 21336",
        "jal fn_57844",
        "or $5, $2, $0",
        "ld $2, 8($16)",
        "4:",
        "ld $5, 24($16)",
        "daddiu $4, $17, 21360",
        "jal fn_57844",
        "and $5, $5, $2",
        "ld $6, 16($16)",
        "ld $4, 24($16)",
        "ld $2, 8($16)",
        "xor $18, $4, $6",
        "and $18, $2, $18",
        "beq $18, $0, 6f",
        "and $5, $2, $6",
        "jal fn_57844",
        "daddiu $4, $17, 21384",
        "daddiu $4, $17, 21408",
        "jal fn_57844",
        "or $5, $18, $0",
        "jal fn_03e68",
        "or $4, $18, $0",
        "addiu $24, $0, 1",
        "beq $2, $24, 10f",
        "nop",
        "ld $4, 24($16)",
        "5:",
        "ld $2, 8($16)",
        "6:",
        "ld $6, 32($16)",
        "xor $25, $4, $6",
        "and $25, $2, $25",
        "beq $25, $0, 7f",
        "ld $19, 144($29)",
        "and $5, $2, $6",
        "jal fn_57844",
        "daddiu $4, $17, 21456",
        "ld $19, 144($29)",
        "7:",
        "ld $18, 112($29)",
        "ld $16, 120($29)",
        "ld $17, 152($29)",
        "ld $21, 128($29)",
        "jal fn_556d8",
        "addiu $4, $0, 10",
        "ld $31, 136($29)",
        "jr $31",
        "daddiu $29, $29, 160",
        "8:",
        "ld $17, -32544($28)",
        "beq $0, $0, 1b",
        "daddiu $19, $17, 21240",
        "9:",
        "jal fn_57844",
        "daddiu $4, $17, 21256",
        "beq $0, $0, 2b",
        "nop",
        "10:",
        "ld $19, 0($16)",
        "dsrl32 $19, $19, 0x0",
        "ld $24, -30808($28)",
        "andi $19, $19, 0xff",
        "dsll32 $19, $19, 0x0",
        "daddu $19, $19, $24",
        "or $4, $18, $0",
        "jal fn_03e8c",
        "ld $19, 24($19)",
        "ld $5, 0($16)",
        "addiu $25, $0, 144",
        "dsrl32 $24, $5, 0x18",
        "beq $24, $25, 12f",
        "sll $10, $2, 0x0",
        "addiu $6, $10, 8",
        "jal fn_30ab8",
        "daddiu $4, $29, 80",
        "daddiu $5, $29, 80",
        "11:",
        "jal fn_57844",
        "daddiu $4, $17, 21432",
        "beq $0, $0, 5b",
        "ld $4, 24($16)",
        "12:",
        "dsll32 $8, $19, 0x3",
        "dsrl32 $7, $19, 0x0",
        "sll $7, $7, 0x0",
        "bgez $8, 13f",
        "andi $7, $7, 0x3",
        "addiu $6, $10, 7",
        "jal fn_0fd70",
        "daddiu $4, $29, 80",
        "beq $0, $0, 11b",
        "daddiu $5, $29, 80",
        "13:",
        "addiu $6, $10, 5",
        "jal fn_0fc40",
        "daddiu $4, $29, 80",
        "beq $0, $0, 11b",
        "daddiu $5, $29, 80",
    )
}

/// 0x2b2a4: `(word, buf)`: writes a text for `word` at `buf`: a flag text when bit 31 is set, a number from bits 29:28 when set, a fixed tag, an.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2b2a4")]
#[unsafe(link_section = ".text.fn_2b2a4")]
pub unsafe extern "C" fn format_word() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "ori $1, $zero, 0x8000",
        "daddiu $29, $29, -32",
        "dsll $1, $1, 0x10",
        "sd $17, 8($29)",
        "and $1, $4, $1",
        "or $17, $4, $0",
        "sd $16, 0($29)",
        "or $16, $5, $0",
        "beq $1, $0, 1f",
        "sd $31, 16($29)",
        "ld $5, -32544($28)",
        "or $4, $16, $0",
        "jal fn_581b4",
        "daddiu $5, $5, 11208",
        "jal fn_54e20",
        "or $4, $16, $0",
        "daddu $16, $2, $16",
        "1:",
        "lui $6, 0x3000",
        "and $6, $17, $6",
        "beq $6, $0, 2f",
        "dsrl $6, $17, 0x1c",
        "ld $5, -32544($28)",
        "or $4, $16, $0",
        "andi $6, $6, 0x3",
        "jal fn_581b4",
        "daddiu $5, $5, 11216",
        "jal fn_54e20",
        "or $4, $16, $0",
        "daddu $16, $2, $16",
        "2:",
        "ld $5, -32544($28)",
        "or $4, $16, $0",
        "jal fn_4cf50",
        "daddiu $5, $5, 11224",
        "jal fn_54e20",
        "or $4, $16, $0",
        "addiu $4, $0, -1",
        "addiu $12, $0, 1",
        "addiu $9, $0, 56",
        "dsrl $11, $17, 0x8",
        "addiu $8, $0, 7",
        "daddu $13, $2, $16",
        "beq $0, $0, 5f",
        "or $10, $13, $0",
        "3:",
        "or $5, $9, $0",
        "4:",
        "addiu $9, $9, -1",
        "beq $8, $4, 6f",
        "sb $5, -1($10)",
        "5:",
        "sllv $6, $12, $8",
        "and $6, $11, $6",
        "andi $6, $6, 0xff",
        "addiu $8, $8, -1",
        "daddiu $10, $10, 1",
        "bne $6, $0, 3b",
        "addiu $5, $0, 45",
        "beq $0, $0, 4b",
        "nop",
        "6:",
        "dsrl $8, $17, 0x2",
        "andi $8, $8, 0x1f",
        "beq $8, $0, 7f",
        "sb $0, 8($13)",
        "daddiu $16, $13, 8",
        "ld $7, -32536($28)",
        "dsll $8, $8, 0x3",
        "lui $6, 0x5",
        "ld $5, -32544($28)",
        "ori $6, $6, 0x5590",
        "daddu $7, $7, $8",
        "or $4, $16, $0",
        "daddu $6, $6, $7",
        "daddiu $5, $5, 11232",
        "jal fn_581b4",
        "ld $6, 0($6)",
        "jal fn_54e20",
        "or $4, $16, $0",
        "7:",
        "ld $31, 16($29)",
        "ld $16, 0($29)",
        "ld $17, 8($29)",
        "jr $31",
        "daddiu $29, $29, 32",
    )
}

/// 0x2b3e0: `(kind, rec)`: decodes a record the register tables describe: prints the fields it finds for each of several classes (the case chosen by the.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2b3e0")]
#[unsafe(link_section = ".text.fn_2b3e0")]
pub unsafe extern "C" fn decode_register_fields() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -112",
        "sd $16, 56($29)",
        "sd $19, 64($29)",
        "sd $20, 72($29)",
        "sd $31, 80($29)",
        "sd $17, 88($29)",
        "sd $23, 96($29)",
        "sd $22, 40($29)",
        "ld $22, -30808($28)",
        "sd $21, 48($29)",
        "dsll32 $21, $4, 0x0",
        "sd $18, 32($29)",
        "daddu $21, $21, $22",
        "or $18, $5, $0",
        "beq $5, $0, 1f",
        "ld $22, 24($21)",
        "beq $0, $0, 2f",
        "ld $16, 8($5)",
        "1:",
        "ld $16, 80($21)",
        "2:",
        "lui $24, 0x7ff",
        "dsrl $19, $16, 0x3",
        "ori $24, $24, 0xffff",
        "and $19, $19, $24",
        "ori $24, $zero, 0xf000",
        "dsll $24, $24, 0x10",
        "dsll $19, $19, 0x3",
        "lui $25, 0x3000",
        "and $24, $19, $24",
        "bne $24, $25, 4f",
        "dsrl32 $6, $16, 0x1f",
        "andi $4, $19, 0x200",
        "lui $3, 0x3fff",
        "addiu $2, $0, 255",
        "ori $3, $3, 0xfc00",
        "dsll32 $2, $2, 0x0",
        "and $3, $19, $3",
        "and $2, $19, $2",
        "dsll $3, $3, 0x2",
        "beq $4, $0, 24f",
        "or $2, $2, $3",
        "andi $5, $19, 0x1f0",
        "dsll $5, $5, 0x3",
        "or $5, $2, $5",
        "3:",
        "or $19, $5, $0",
        "dsrl32 $6, $16, 0x1f",
        "4:",
        "ld $17, -32544($28)",
        "dsll $8, $16, 0x2",
        "beq $6, $0, 18f",
        "ld $20, -32536($28)",
        "dsrl $6, $16, 0x2",
        "ld $20, -32536($28)",
        "andi $6, $6, 0x1",
        "lui $5, 0x5",
        "dsll $6, $6, 0x3",
        "ld $17, -32544($28)",
        "ori $5, $5, 0x6f50",
        "daddu $6, $20, $6",
        "daddu $5, $5, $6",
        "daddiu $4, $17, 19096",
        "jal fn_57844",
        "ld $5, 0($5)",
        "daddiu $4, $17, 19136",
        "jal fn_57844",
        "or $5, $19, $0",
        "daddiu $4, $29, 0",
        "addiu $5, $0, 1",
        "addiu $8, $0, 2",
        "dsrl32 $6, $16, 0x0",
        "andi $6, $6, 0x7f",
        "dsll32 $23, $22, 0x3",
        "slti $7, $23, 0",
        "jal fn_0f99c",
        ".word 0x0107280b",
        "or $16, $2, $0",
        "daddiu $5, $29, 0",
        "jal fn_57844",
        "daddiu $4, $17, 19168",
        "bltz $23, 5f",
        "ld $10, -32472($28)",
        "ld $10, -32464($28)",
        "5:",
        "or $6, $16, $0",
        "or $5, $19, $0",
        "daddiu $4, $29, 0",
        "dsrl32 $7, $22, 0x0",
        "jalr $10",
        "andi $7, $7, 0x3",
        "daddiu $5, $29, 0",
        "jal fn_57844",
        "daddiu $4, $17, 19192",
        "bne $18, $0, 20f",
        "addiu $16, $0, 1",
        "6:",
        "ld $19, 112($21)",
        "7:",
        "dsrl32 $8, $19, 0x1f",
        "beq $8, $0, 21f",
        "dsll $9, $19, 0x1",
        "dsrl $6, $19, 0x1",
        "andi $6, $6, 0x1",
        "lui $5, 0x5",
        "dsll $6, $6, 0x3",
        "ori $5, $5, 0x6f50",
        "daddu $6, $20, $6",
        "daddu $5, $5, $6",
        "daddiu $4, $17, 19320",
        "jal fn_57844",
        "ld $5, 0($5)",
        "lui $24, 0x1fff",
        "dsrl $22, $19, 0x3",
        "ori $24, $24, 0xffff",
        "and $22, $22, $24",
        "daddiu $4, $17, 19360",
        "dsll $22, $22, 0x3",
        "jal fn_57844",
        "or $5, $22, $0",
        "or $5, $0, $0",
        "daddiu $4, $29, 0",
        "dsrl32 $6, $19, 0x0",
        "jal fn_0f99c",
        "andi $6, $6, 0xff",
        "or $19, $2, $0",
        "daddiu $5, $29, 0",
        "jal fn_57844",
        "daddiu $4, $17, 19168",
        "daddiu $4, $29, 0",
        "or $5, $22, $0",
        "jal fn_30ab8",
        "or $6, $19, $0",
        "daddiu $5, $29, 0",
        "jal fn_57844",
        "daddiu $4, $17, 19192",
        "bne $18, $0, 23f",
        "addiu $16, $16, 1",
        "8:",
        "ld $19, 96($21)",
        "9:",
        "dsrl32 $7, $19, 0x1f",
        "beq $7, $0, 10f",
        "andi $6, $19, 0x1",
        "lui $5, 0x5",
        "dsll $6, $6, 0x3",
        "ori $5, $5, 0x6f50",
        "daddu $6, $20, $6",
        "daddu $5, $5, $6",
        "daddiu $4, $17, 19424",
        "jal fn_57844",
        "ld $5, 0($5)",
        "daddiu $4, $17, 19456",
        "lui $6, 0x1fff",
        "dsrl $5, $19, 0x3",
        "ori $6, $6, 0xffff",
        "and $5, $5, $6",
        "jal fn_57844",
        "dsll $5, $5, 0x3",
        "addiu $16, $16, 1",
        "10:",
        "beq $18, $0, 11f",
        "nop",
        "beq $0, $0, 12f",
        "ld $19, 56($18)",
        "11:",
        "ld $19, 128($21)",
        "12:",
        "dsrl $2, $19, 0x8",
        "andi $7, $2, 0x2",
        "beq $7, $0, 13f",
        "ld $18, 32($29)",
        "andi $6, $2, 0x1",
        "lui $5, 0x5",
        "dsll $6, $6, 0x3",
        "ori $5, $5, 0x6f50",
        "daddu $6, $20, $6",
        "daddu $5, $5, $6",
        "daddiu $4, $17, 19512",
        "jal fn_57844",
        "ld $5, 0($5)",
        "addiu $16, $16, 1",
        "13:",
        "dsrl $2, $19, 0x6",
        "andi $7, $2, 0x2",
        "beq $7, $0, 14f",
        "andi $6, $2, 0x1",
        "lui $5, 0x5",
        "dsll $6, $6, 0x3",
        "ori $5, $5, 0x6f50",
        "daddu $6, $20, $6",
        "daddu $5, $5, $6",
        "daddiu $4, $17, 19544",
        "jal fn_57844",
        "ld $5, 0($5)",
        "addiu $16, $16, 1",
        "14:",
        "dsrl $2, $19, 0x4",
        "andi $7, $2, 0x2",
        "beq $7, $0, 15f",
        "andi $6, $2, 0x1",
        "lui $5, 0x5",
        "dsll $6, $6, 0x3",
        "ori $5, $5, 0x6f50",
        "daddu $6, $20, $6",
        "daddu $5, $5, $6",
        "daddiu $4, $17, 19584",
        "jal fn_57844",
        "ld $5, 0($5)",
        "addiu $16, $16, 1",
        "15:",
        "dsrl $2, $19, 0x2",
        "andi $7, $2, 0x2",
        "beq $7, $0, 16f",
        "andi $6, $2, 0x1",
        "lui $5, 0x5",
        "dsll $6, $6, 0x3",
        "ori $5, $5, 0x6f50",
        "daddu $6, $20, $6",
        "daddu $5, $5, $6",
        "daddiu $4, $17, 19616",
        "jal fn_57844",
        "ld $5, 0($5)",
        "addiu $16, $16, 1",
        "16:",
        "andi $7, $19, 0x2",
        "beq $7, $0, 17f",
        "andi $6, $19, 0x1",
        "lui $5, 0x5",
        "dsll $6, $6, 0x3",
        "ori $5, $5, 0x6f50",
        "daddu $6, $20, $6",
        "daddu $5, $5, $6",
        "daddiu $4, $17, 19648",
        "jal fn_57844",
        "ld $5, 0($5)",
        "addiu $16, $16, 1",
        "17:",
        "ld $19, 64($29)",
        "ld $22, 40($29)",
        "ld $20, 72($29)",
        "ld $21, 48($29)",
        "ld $31, 80($29)",
        "ld $17, 88($29)",
        "ld $23, 96($29)",
        "or $2, $16, $0",
        "ld $16, 56($29)",
        "jr $31",
        "daddiu $29, $29, 112",
        "18:",
        "dsll $7, $16, 0x1",
        "bltz $7, 25f",
        "dsrl $6, $16, 0x1",
        "bltz $8, 27f",
        "dsrl $6, $16, 0x1",
        "or $16, $0, $0",
        "19:",
        "beq $18, $0, 6b",
        "nop",
        "20:",
        "beq $0, $0, 7b",
        "ld $19, 24($18)",
        "21:",
        "bltz $9, 26f",
        "andi $6, $19, 0x1",
        "22:",
        "beq $18, $0, 8b",
        "nop",
        "23:",
        "beq $0, $0, 9b",
        "ld $19, 40($18)",
        "24:",
        "beq $0, $0, 3b",
        "or $5, $2, $0",
        "25:",
        "ld $20, -32536($28)",
        "andi $6, $6, 0x1",
        "lui $5, 0x5",
        "dsll $6, $6, 0x3",
        "ld $17, -32544($28)",
        "ori $5, $5, 0x6f50",
        "daddu $6, $20, $6",
        "daddu $5, $5, $6",
        "daddiu $4, $17, 19216",
        "jal fn_57844",
        "ld $5, 0($5)",
        "daddiu $4, $17, 19136",
        "jal fn_57844",
        "or $5, $19, $0",
        "daddiu $4, $17, 19248",
        "dsrl32 $5, $16, 0x7",
        "jal fn_57844",
        "andi $5, $5, 0x7",
        "beq $0, $0, 19b",
        "addiu $16, $0, 1",
        "26:",
        "lui $5, 0x5",
        "dsll $6, $6, 0x3",
        "ori $5, $5, 0x6f50",
        "daddu $6, $20, $6",
        "daddu $5, $5, $6",
        "daddiu $4, $17, 19392",
        "jal fn_57844",
        "ld $5, 0($5)",
        "lui $24, 0x1fff",
        "dsrl $22, $19, 0x3",
        "ori $24, $24, 0xffff",
        "and $22, $22, $24",
        "daddiu $4, $17, 19360",
        "dsll $22, $22, 0x3",
        "jal fn_57844",
        "or $5, $22, $0",
        "or $5, $0, $0",
        "daddiu $4, $29, 0",
        "dsrl32 $6, $19, 0x0",
        "jal fn_0f99c",
        "andi $6, $6, 0xff",
        "or $19, $2, $0",
        "daddiu $5, $29, 0",
        "jal fn_57844",
        "daddiu $4, $17, 19168",
        "daddiu $4, $29, 0",
        "or $5, $22, $0",
        "jal fn_30ab8",
        "or $6, $19, $0",
        "daddiu $5, $29, 0",
        "jal fn_57844",
        "daddiu $4, $17, 19192",
        "beq $0, $0, 22b",
        "addiu $16, $16, 1",
        "27:",
        "ld $20, -32536($28)",
        "andi $6, $6, 0x1",
        "lui $5, 0x5",
        "dsll $6, $6, 0x3",
        "ld $17, -32544($28)",
        "ori $5, $5, 0x6f50",
        "daddu $6, $20, $6",
        "daddu $5, $5, $6",
        "daddiu $4, $17, 19280",
        "jal fn_57844",
        "ld $5, 0($5)",
        "daddiu $4, $17, 19136",
        "jal fn_57844",
        "or $5, $19, $0",
        "daddiu $4, $29, 0",
        "addiu $5, $0, 1",
        "addiu $8, $0, 2",
        "dsrl32 $6, $16, 0x0",
        "andi $6, $6, 0x7f",
        "dsll32 $23, $22, 0x3",
        "slti $7, $23, 0",
        "jal fn_0f99c",
        ".word 0x0107280b",
        "or $16, $2, $0",
        "daddiu $5, $29, 0",
        "jal fn_57844",
        "daddiu $4, $17, 19168",
        "bltz $23, 29f",
        "ld $10, -32464($28)",
        "28:",
        "or $6, $16, $0",
        "or $5, $19, $0",
        "daddiu $4, $29, 0",
        "dsrl32 $7, $22, 0x0",
        "jalr $10",
        "andi $7, $7, 0x3",
        "daddiu $5, $29, 0",
        "jal fn_57844",
        "daddiu $4, $17, 19192",
        "beq $0, $0, 19b",
        "addiu $16, $0, 1",
        "29:",
        "beq $0, $0, 28b",
        "ld $10, -32472($28)",
    )
}

/// 0x2b948: reads four Hub error registers into a ten-word frame array and copies all ten to `out`,
/// the six unwritten ones included, as SGI's does. Assembly: instruction count and stack contents.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2b948")]
#[unsafe(link_section = ".text.fn_2b948")]
pub unsafe extern "C" fn read_error_state(_nasid: u64, _out: *mut u64) {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "ld $6, -0x7858($gp)", // MD_BASE
        "dsll32 $4, $4, 0",
        "daddu $4, $4, $6",
        "ld $1, 0x58($4)",
        "ld $2, 0x78($4)",
        "ld $3, 0x68($4)",
        "daddiu $29, $29, -0x50",
        "ld $4, 0x88($4)",
        "sd $4, 0x38($29)",
        "sd $3, 0x28($29)",
        "sd $2, 0x18($29)",
        "beqz $5, 2f",
        "sd $1, 8($29)",
        "daddiu $8, $29, 0",
        "move $7, $0",
        "li $6, 10",
        "1: addiu $6, $6, -1",
        "daddu $9, $7, $8",
        "ld $9, 0($9)",
        "daddu $10, $7, $5",
        "addiu $7, $7, 8",
        "bgtz $6, 1b",
        "sd $9, 0($10)",
        "2: jr $31",
        "daddiu $29, $29, 0x50",
        ".set pop",
    )
}

/// 0x37fe0: the number of error flags set in the node's four Hub error registers, or in the same
/// words of `rec` when non-null.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37fe0")]
#[unsafe(link_section = ".text.fn_37fe0")]
pub unsafe extern "C" fn count_errors(nasid: u64, rec: *const u64) -> u64 {
    unsafe {
        let md = (nasid << 32).wrapping_add(MD_BASE);
        let word = |i: usize, reg: u64| if rec.is_null() { rd64(md + reg) } else { rec.add(i).read() };
        let w0 = word(1, 0x50);
        let mut n = (w0 >> 61 != 0) as u64;
        let w1 = word(3, 0x70);
        n += (w1 >> 62 != 0) as u64;
        let w2 = word(5, 0x60);
        n += (w2 >> 63) as u64;
        let w3 = word(7, 0x80);
        n += ((w3 >> 9) & 1) + ((w3 >> 7) & 1) + ((w3 >> 5) & 1) + ((w3 >> 3) & 1) + ((w3 >> 1) & 1);
        n
    }
}

/// 0x5399c: copy the Hub's fifteen I/O request-buffer entries (ICRB_B) and nine pending-request
/// registers (IOPRB) into `out`, a 192-byte record.
#[unsafe(export_name = "rb_fn_5399c")]
#[unsafe(link_section = ".text.fn_5399c")]
#[inline(never)]
pub unsafe extern "C" fn read_hub_io_requests(hub: u64, out: u64) {
    unsafe {
        guarded!(hub, MSG_IO, {
            names::memset(out, 0, 192);
            let iio = opaque(hub + IIO);
            for i in 0..ICRB_COUNT {
                wr64(out + 8 * i, rd64(iio + IIO_ICRB_B + 0x20 * i));
            }
            for i in 0..9 {
                wr64(out + 120 + 8 * i, rd64(iio + IIO_IOPRB_0 + 8 * i));
            }
        });
    }
}

/// 0x53a70: read the network interface's vector status and port error registers into words 1 and
/// 2 of a 32-byte record.
#[unsafe(export_name = "rb_fn_53a70")]
#[unsafe(link_section = ".text.fn_53a70")]
#[inline(never)]
pub unsafe extern "C" fn read_hub_ni_status(hub: u64, out: u64) {
    unsafe {
        guarded!(hub, MSG_NI, {
            names::memset(out, 0, 32);
            // One base, so both offsets fit the load's 16-bit displacement.
            let ni = opaque(hub + NI + 0x8000);
            wr64(out + 8, rd64(ni - 0x8000 + NI_VECTOR_STATUS));
            wr64(out + 16, rd64(ni + (NI_PORT_ERROR - NI - 0x8000)));
        });
    }
}

/// 0x53b14: snapshot the I/O interface's write status, the six block-transfer registers and
/// fifteen request-buffer entries (A, with bit 58 added when C's bit 48 is set) into a 192-byte
/// record.
#[unsafe(export_name = "rb_fn_53b14")]
#[unsafe(link_section = ".text.fn_53b14")]
#[inline(never)]
pub unsafe extern "C" fn read_hub_io_state(hub: u64, out: u64) {
    unsafe {
        guarded!(hub, MSG_IO, {
            names::memset(out, 0, 192);
            let iio = opaque(hub + IIO);
            wr64(out + 8, rd64(iio + IIO_WSTAT));
            let e0 = opaque(iio + IIO_IBLS_0);
            wr64(out + 136, rd64(e0));
            wr64(out + 152, rd64(e0 + 8));
            wr64(out + 168, rd64(e0 + 16));
            let e1 = opaque(e0 + 0x1_0000);
            wr64(out + 144, rd64(e1));
            wr64(out + 160, rd64(e1 + 8));
            wr64(out + 176, rd64(e1 + 16));
            for i in 0..ICRB_COUNT {
                let a = rd64(iio + IIO_ICRB_A + 0x20 * i);
                wr64(out + 16 + 8 * i, a);
                let c = rd64(iio + IIO_ICRB_C + 0x20 * i);
                let flag = if ((c << 15) as i64) < 0 { 1u64 << 58 } else { 0 };
                wr64(out + 16 + 8 * i, a | flag);
            }
        });
    }
}

/// 0x53c2c: read the memory/directory error registers into an 80-byte record, keeping each only
/// when its top bits mark it valid (any of the top three, two, one bits; the last just non-zero).
#[unsafe(export_name = "rb_fn_53c2c")]
#[unsafe(link_section = ".text.fn_53c2c")]
#[inline(never)]
pub unsafe extern "C" fn read_hub_md_errors(hub: u64, out: u64) {
    unsafe {
        guarded!(hub, MSG_MD, {
            names::memset(out, 0, 80);
            let v = rd64(hub + MD + MD_DIR_ERROR);
            if v >> 61 != 0 {
                wr64(out + 8, v);
            }
            let v = rd64(hub + MD + MD_PROTOCOL_ERR);
            if v >> 62 != 0 {
                wr64(out + 24, v);
            }
            let v = rd64(hub + MD + MD_MEM_ERROR);
            if v >> 63 != 0 {
                wr64(out + 40, v);
            }
            let v = rd64(hub + MD + MD_MISC_ERROR);
            if v != 0 {
                wr64(out + 56, v);
            }
        });
    }
}

/// 0x53d30: read the processor interface's error registers into an 80-byte record. A processor's
/// status words are kept only when valid and not the one address field SGI treats as benign.
#[unsafe(export_name = "rb_fn_53d30")]
#[unsafe(link_section = ".text.fn_53d30")]
#[inline(never)]
pub unsafe extern "C" fn read_hub_pi_errors(hub: u64, out: u64) {
    const BENIGN: u64 = 0x48_0041;
    unsafe {
        guarded!(hub, MSG_PI, {
            names::memset(out, 0, 80);
            wr64(out + 16, rd64(hub + PI_ERR_INT_PEND));
            let s = rd64(hub + PI_ERR_STATUS0_A);
            if s >> 63 != 0 && (s >> 25) & 0x1f_ffff_ffff != BENIGN {
                wr64(out + 40, rd64(hub + PI_ERR_STATUS0_A));
                wr64(out + 56, rd64(hub + PI_ERR_STATUS1_A));
            }
            let s = rd64(hub + PI_ERR_STATUS0_B);
            if s >> 63 != 0 && (s >> 25) & 0x1f_ffff_ffff != BENIGN {
                wr64(out + 48, rd64(hub + PI_ERR_STATUS0_B));
                wr64(out + 64, rd64(hub + PI_ERR_STATUS1_B));
            }
        });
    }
}

/// 0x53e3c: count the local Hub's error indications; returns 1 when there are fewer than sixteen.
#[unsafe(export_name = "rb_fn_53e3c")]
#[unsafe(link_section = ".text.fn_53e3c")]
#[inline(never)]
pub unsafe extern "C" fn hub_error_count_ok() -> u64 {
    unsafe {
        let mut n = count_bits(rd64(got::<GOT_PI_ERR_INT_PEND>()));
        n += count_bits(rd64(got::<GOT_NI_PORT_ERROR>()) & (0x3fff << 24));
        if rd64(got::<GOT_MD_MEM_ERROR>()) >> 63 != 0 {
            n += 1;
        }
        if rd64(got::<GOT_MD_MISC_ERROR>()) & 0x3ff != 0 {
            n += 1;
        }
        if rd64(got::<GOT_MD_PROTOCOL_ERR>()) >> 63 != 0 {
            n += 1;
        }
        if rd64(got::<GOT_MD_DIR_ERROR>()) >> 62 != 0 {
            n += 1;
        }
        let mut a = got::<GOT_IIO_BASE>();
        let end = got::<GOT_IIO_ICRB_END>();
        loop {
            if ((rd64(a + IIO_ICRB_A) << 8) as i64) < 0 {
                n += 1;
            }
            a += 0x20;
            if a == end {
                break;
            }
        }
        (n < 16) as u64
    }
}

/// 0x158dc: `(rec, cfg)`: prints the Bridge's error registers of the part at `rec`+8 (`rec`+48 when bit 0 of the word at `cfg`+12 is set) when its status word at +36 has bits 8 to 30 set: the
/// interrupt status and the name of each pending bit, the error command and address words when bit 9 of the words at +8 and +12 allows, the SSRAM parity word, and the PCI/GIO address words when a bit was named.
#[inline(never)]
#[unsafe(export_name = "rb_fn_158dc")]
#[unsafe(link_section = ".text.fn_158dc")]
pub unsafe extern "C" fn print_bridge_errors(rec: u64, cfg: u64) {
    unsafe {
        let p = if rd32(cfg + 12) & 1 != 0 { rec + 48 } else { rec + 8 };
        if rd32(p + 36) & 0x7fff_ff00 == 0 {
            return;
        }
        names::log_message_at_level(3, TEXT + 5504);
        let status = lw(p + 36);
        let mut named = false;
        if status != 0 {
            names::log_message_at_level(4, TEXT + 5528, status);
            names::log_message_at_level(5, TEXT + 5568, status & 0xff);
            for i in 0..24 {
                if (status >> 8) & (1 << i) != 0 {
                    names::log_message_at_level(5, TEXT + 2464, rd64(TABLE + 10448 + 8 * i));
                    named = true;
                }
            }
        }
        let w8 = lw(p + 8);
        if w8 & 0x200 != 0 {
            names::log_message_at_level(20, TEXT + 5592, w8);
            names::log_message_at_level(20, TEXT + 5640, lw(p));
            names::log_message_at_level(20, TEXT + 5688, lw(p + 4));
        }
        let w12 = lw(p + 12);
        if w12 & 0x200 != 0 {
            names::log_message_at_level(20, TEXT + 5736, w12);
            names::log_message_at_level(20, TEXT + 5784, lw(p + 16));
            names::log_message_at_level(20, TEXT + 5840, lw(p + 20));
        }
        names::log_message_at_level(20, TEXT + 5896, lw(p + 24));
        if named {
            names::log_message_at_level(20, TEXT + 5944, lw(p + 28));
            names::log_message_at_level(20, TEXT + 5992, lw(p + 32));
        }
    }
}

/// 0x381f0: `(printer)`: sets the print hook to `printer` and the 64 node limit halfwords to -1, prints the banner and the nodes of the current node's error table (else the node and the discovery
/// table's nodes) that 0x11910 answers 0 for; clears the request records and does it again with a request record; returns 1 after 0x116c0 for 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_381f0")]
#[unsafe(link_section = ".text.fn_381f0")]
pub unsafe extern "C" fn print_node_fault_header(printer: u64) -> u64 {
    unsafe {
        let node = names::node_number_5ac1c();
        wr64(g!(-31160) + 14056, printer);
        let list = rd64((NODE.wrapping_add(node << 32) | 0x2000) + 0xd0);
        names::print_banner_both_modes();
        let (p, e): (u64, u64);
        asm!(
            "daddiu {p}, {b}, 28000",
            "daddiu {e}, {p}, 128",
            ".set push",
            ".set noreorder",
            "1:",
            "daddiu {p}, {p}, 2",
            "bne {p}, {e}, 1b",
            "sh {v}, 18830({p})",
            ".set pop",
            b = in(reg) g!(-31152), v = in(reg) 0xffffu64, p = out(reg) p, e = out(reg) e,
            options(nostack),
        );
        let fmt = g!(-31184) + 23000;
        let usable = || list != 0 && rd32(list) == 0x5846_4552 && rd16(list + 130) != 0xffff;
        let req = MaybeUninit::<[u64; 21]>::uninit();
        let req = req.as_ptr() as u64;
        // The discovery table's entries: byte +32 is 1 and halfword +34 names another node; returns the count walked.
        let walk = |rq: u64| -> u64 {
            let tbl = g!(-30584);
            let mut i = 0u64;
            let mut off = 0u64;
            if lw((tbl | (names::node_number_5ac1c() << 32)) + 8) as i64 > 0 {
                loop {
                    let ent = off + (tbl | (names::node_number_5ac1c() << 32));
                    if rd8(ent + 32) == 1 {
                        let h = sx16(rd16(ent + 34) as u64);
                        if h != u64::MAX && h != names::node_number_5ac1c() {
                            if rq != 0 {
                                names::fill_record_ones(rq);
                            }
                            if names::probe_node_chain(h, rq) == 0 {
                                names::print_by_mode(fmt, i, h);
                            }
                        }
                    }
                    let n = lw((tbl | (names::node_number_5ac1c() << 32)) + 8) as i64;
                    i += 1;
                    off += 512;
                    if (i as i64) >= n {
                        break;
                    }
                }
            }
            i
        };
        let mut seen = 64u64;
        if usable() {
            for i in 0..64 {
                let h = sx16(rd16(list + 128 + 2 * i) as u64);
                if h != u64::MAX && names::probe_node_chain(h, 0) == 0 {
                    names::print_by_mode(fmt, i, h);
                }
            }
        } else {
            if names::probe_node_chain(names::node_number_5ac1c(), 0) == 0 {
                names::print_by_mode(fmt, 64, names::node_number_5ac1c());
            }
            seen = walk(0);
        }
        names::reset_fru_records();
        if usable() {
            for i in 0..64 {
                let h = sx16(rd16(list + 128 + 2 * i) as u64);
                if h != u64::MAX {
                    names::fill_record_ones(req);
                    if names::probe_node_chain(h, req) == 0 {
                        names::print_by_mode(fmt, i, h);
                    }
                }
            }
        } else {
            names::fill_record_ones(req);
            if names::probe_node_chain(names::node_number_5ac1c(), req) == 0 {
                names::print_by_mode(fmt, seen, names::node_number_5ac1c());
            }
            walk(req);
        }
        names::run_both_modes(1);
        1
    }
}

/// 0x385b4: `(node, hook)`: sets the 64 node limit halfwords to -1 and the print hook to `hook`, prints the banner and walks the node's chain (0x11910);
/// gives 0 with a warning when that fails, else clears the request records, walks again with a request (warning on failure) and gives 0x116c0's answer for 5.
#[inline(never)]
#[unsafe(export_name = "rb_fn_385b4")]
#[unsafe(link_section = ".text.fn_385b4")]
pub unsafe extern "C" fn run_node_analysis(node: u64, hook: u64) -> u64 {
    unsafe {
        // The limit halfwords' store sits in the loop branch's delay slot, as SGI's does (size).
        let (p, e): (u64, u64);
        asm!(
            "daddiu {p}, {b}, 28000",
            "daddiu {e}, {p}, 128",
            ".set push",
            ".set noreorder",
            "1:",
            "daddiu {p}, {p}, 2",
            "bne {p}, {e}, 1b",
            "sh {v}, 18830({p})",
            ".set pop",
            b = in(reg) g!(-31152), v = in(reg) 0xffffu64, p = out(reg) p, e = out(reg) e,
            options(nostack),
        );
        wr64(g!(-31160) + 14056, hook);
        names::print_banner_both_modes();
        if names::probe_node_chain(node, 0) != 0 {
            names::reset_fru_records();
            // The request record is at sp; its address is taken from sp each time so no saved register holds it.
            let req = MaybeUninit::<[u64; 21]>::uninit();
            let at_sp = || {
                let r: u64;
                asm!("daddiu {r}, $sp, 0", r = out(reg) r, options(nomem, nostack, preserves_flags));
                r
            };
            asm!("# {0}", in(reg) req.as_ptr(), options(nomem, nostack, preserves_flags));
            names::fill_record_ones(at_sp());
            if names::probe_node_chain(node, at_sp()) == 0 {
                names::print_by_mode(g!(-31184) + 24112, node);
            }
            // Empty asm stops the successor-block delay-slot search copying this block's first instruction up (+4 bytes).
            core::arch::asm!("", options(nomem, nostack, preserves_flags));
            return names::run_both_modes(5);
        }
        names::print_by_mode(g!(-31184) + 24064, node)
    }
}

/// 0x280d0: decodes the register fields of the local node (0x2b3e0 with the node number and no fields selected).
#[inline(never)]
#[unsafe(export_name = "rb_fn_280d0")]
#[unsafe(link_section = ".text.fn_280d0")]
pub unsafe extern "C" fn decode_local_node_fields() -> u64 {

    unsafe { names::decode_register_fields(names::node_number_5ac1c(), 0) }
}

/// The PROM's console printer, as SGI's code hands it to its dumps.
type Printer = unsafe extern "C" fn(u64, ...) -> u64;

/// Text offsets (from the text block at gp-32568) of the names for the type 1 request byte (a power of two up to 64), else 0.
#[inline(always)]
fn request_name(t: u64, i: u64) -> u64 {
    match i {
        1 => t + 10736,
        2 => t + 10744,
        4 => t + 10752,
        8 => t + 10760,
        16 => t + 10768,
        32 => t + 10776,
        64 => t + 10784,
        _ => 0,
    }
}

/// The same for the type 2 request byte, whose names come in runs of eight-byte strings.
#[inline(always)]
fn response_name(t: u64, i: u64) -> u64 {
    match i {
        0..=6 => t + 10904 + 8 * i,
        8..=12 => t + 10960 + 8 * (i - 8),
        15..=24 => t + 11000 + 8 * (i - 15),
        47..=56 => t + 11080 + 8 * (i - 47),
        64..=65 => t + 11160 + 8 * (i - 64),
        80 => t + 11176,
        81 => t + 10704,
        97..=98 => t + 10800 + 8 * (i - 97),
        100 => t + 10816,
        128..=160 => t + 11184 + 8 * (i - 128),
        163..=164 => t + 11448 + 8 * (i - 163),
        167..=168 => t + 11464 + 8 * (i - 167),
        176..=179 => t + 11480 + 8 * (i - 176),
        192..=194 => t + 11512 + 8 * (i - 192),
        196..=202 => t + 11536 + 8 * (i - 196),
        204..=206 => t + 11592 + 8 * (i - 204),
        216..=219 => t + 11616 + 8 * (i - 216),
        233..=234 => t + 10824 + 8 * (i - 233),
        236 => t + 10840,
        249..=255 => t + 10848 + 8 * (i - 249),
        _ => 0,
    }
}

/// The same for the command field (5 bits): ten names in a row, then two apart from it.
#[inline(always)]
fn command_name(t: u64, i: u64) -> u64 {
    match i {
        0..=9 => t + 11688 + 8 * i,
        16 => t + 11768,
        17 => t + 11776,
        _ => 0,
    }
}

/// 0x2444c: `(node, print)`: prints the node's error heading, then each of the 15 I/O request buffer entries of its Hub (four doublewords at +0x400 of a 0x20 stride in the window at +0x400000)
/// as four lines through `print`, with the request, response, command and source named from the entry's fields.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2444c")]
#[unsafe(link_section = ".text.fn_2444c")]
pub unsafe extern "C" fn dump_node_error_state(node: u64, print: Printer) {
    unsafe {
        let t = g!(-32568);
        let sources = [t + 9648, t + 9652, t + 9656, g!(-32624) + 20056];
        print(t + 9664, node);
        print(t + 9680);
        print(t + 9816);
        print(t + 9952);
        print(t + 10088);
        print(t + 10224);
        print(t + 10360);
        print(t + 10496);
        // Four text buffers in a row, as SGI's frame has them: request at 0, response at 8, command at 16, source at 22.
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let a = buf.as_mut_ptr() as u64;
        let mut ent = (node << 32) + g!(-30888) + 0x400;
        let mut i = 0u64;
        loop {
            let w0 = rd64(ent);
            let w1 = rd64(ent + 8);
            let w2 = rd64(ent + 16);
            let w3 = rd64(ent + 24);
            let kind = (w1 >> 41) & 3;
            let code = (w1 >> 33) & 0xff;
            let named = |name: u64, dst: u64, arg: u64, other: u64| {
                if name != 0 {
                    names::copy_cstr(dst, name);
                } else {
                    names::format_string(dst, t + other, arg);
                }
            };
            let who = match kind {
                0 => t + 10632,
                1 => t + 10728,
                2 => t + 10792,
                _ => t + 11648,
            };
            names::copy_cstr(a, who);
            let b = a + 8;
            match kind {
                0 => {
                    let k = code & 0xaf;
                    let off = match k {
                        0 => t + 10640,
                        2 => t + 10656,
                        6 => t + 10672,
                        8 => t + 10680,
                        0x20 => t + 10648,
                        0x22 => t + 10664,
                        0x80 => t + 10688,
                        0x82 => t + 10696,
                        0xa2 => t + 10704,
                        _ => 0,
                    };
                    named(off, b, code, 10712);
                }
                1 => named(if code < 0x41 { request_name(t, code) } else { 0 }, b, code, 10712),
                2 => named(response_name(t, code), b, code, 10712),
                _ => {
                    let off = match code {
                        0 => t + 11652,
                        1 => t + 11656,
                        2 => t + 11664,
                        4 => t + 11672,
                        8 => t + 11680,
                        _ => 0,
                    };
                    named(off, b, code, 10712);
                }
            }
            let cmd = (w1 >> 25) & 0x1f;
            named(command_name(t, cmd), a + 16, cmd, 11784);
            let src = (w1 >> 30) & 7;
            let off = match src {
                0 => t + 11792,
                1 => t + 11800,
                2 => t + 11808,
                3 => t + 11816,
                5 => t + 11824,
                _ => 0,
            };
            named(off, a + 22, src, 11832);
            print(
                t + 11840, i,
                (w0 >> 57) & 1, (w0 >> 56) & 1, (w0 >> 55) & 1, (w0 >> 52) & 7, (w0 >> 51) & 1, (w0 >> 50) & 1,
                (w0 >> 49) & 1, (w0 >> 45) & 0xf, (w0 >> 40) & 0x1f, ((w0 >> 2) & (u64::MAX >> 26)) << 3, (w0 >> 1) & 1, w0 & 1,
            );
            print(
                t + 11896, (w1 >> 58) & 1, (w1 >> 57) & 1, sources[((w1 >> 55) & 3) as usize], (w1 >> 46) & 0x1ff, (w1 >> 43) & 1,
                a, a + 8, a + 22, a + 16,
            );
            print(t + 11928, (w1 >> 7) & 0x7ff, (w1 >> 6) & 1, (w1 >> 5) & 1, (w1 >> 4) & 1, (w1 >> 3) & 1, (w1 >> 2) & 1, (w1 >> 1) & 1, w1 & 1);
            print(
                t + 11960, (w2 >> 53) & 0xf, (w2 >> 49) & 0xf, (w2 >> 48) & 1, (w2 >> 14) & (u64::MAX >> 30), (w2 >> 3) & 0x7ff, (w2 >> 2) & 1, (w2 >> 1) & 1,
                w2 & 1, (w3 >> 25) & 1, (w3 >> 24) & 1, (w3 >> 8) & 0x7fff, w3 & 0xff,
            );
            i += 1;
            if i == 15 {
                return;
            }
            ent += 0x20;
        }
    }
}

/// 0x2594c: `(args, argc)`: the error state command: takes the node from the argument stack as a signed halfword (with an argument, else the current node) and dumps it through the console printer.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2594c")]
#[unsafe(link_section = ".text.fn_2594c")]
pub unsafe extern "C" fn error_state_command(args: u64, argc: u64) {
    unsafe {
        let node = if argc != 0 { names::pop_word(args) } else { names::node_number_5ac1c() };
        names::dump_node_error_state(node as i16 as i64 as u64, g!(-32560));
    }
}

/// 0x25990: `(args, argc)`: prints a heading and the four raw doublewords of each of the 15 I/O request buffer entries of a node's Hub: the halfword node on the argument stack with an argument, else the local node's window.
#[inline(never)]
#[unsafe(export_name = "rb_fn_25990")]
#[unsafe(link_section = ".text.fn_25990")]
pub unsafe extern "C" fn dump_io_request_words(args: u64, argc: u64) {
    unsafe {
        let hub = if argc != 0 {
            (((names::pop_word(args) as i16 as i64 as u64) << 32) + g!(-30856)) as u64
        } else {
            g!(-30576)
        };
        let text = g!(-32552);
        names::console_printf(text + 12808);
        let mut ent = hub + 0x40_0000;
        for i in 0..15u64 {
            names::console_printf(text + 12880, i, rd64(ent + 0x400), rd64(ent + 0x408), rd64(ent + 0x410), rd64(ent + 0x418));
            ent += 0x20;
        }
    }
}
