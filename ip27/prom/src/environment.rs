//! environment subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::{MaybeUninit, transmute};
use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr64, wr8};

/// Keeps the compiler from merging the tests on either side of it into one branch.
macro_rules! keep_branch {
    () => {
        core::arch::asm!("", options(nomem, nostack, preserves_flags))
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

macro_rules! at_sgi {
    ($name:ident, $off:expr, $sym:path, ($($a:ident),*)) => {
        #[inline(always)]
        unsafe fn $name($($a: u64),*) -> i64 {
            unsafe { core::mem::transmute::<usize, unsafe extern "C" fn($($a: u64),*) -> i64>(laundered_nw04(crate::code_at!($off, $sym)))($($a),*) }
        }
    };
}

/// The 64-bit entry at `$off` in SGI's gp-relative flash table (no side effect). SGI loads every
/// register address and string base this way; so do we, to stay near its sizes.
macro_rules! slot {
    ($off:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {o}($gp)", v = out(reg) v, o = const $off, options(pure, readonly, nostack)) };
        v
    }};
}

/// `ld` from SGI's global-pointer table: slot offsets from `$gp`, each commented with the value the
/// image holds there.
macro_rules! got_m {
    ($slot:expr) => {{
        let v: u64;
        unsafe {
            asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot,
                 options(readonly, nostack, preserves_flags))
        };
        v
    }};
}

/// Lower the stack pointer so it sits where SGI's frame of that function put it: callees then see the
/// same stack addresses SGI's did, and the uninitialised stack words they read hold what they held for
/// SGI. The compiler's own frame (saved registers) stays above; what the body keeps in memory lives at
/// `fb!()` (the lowered stack pointer) plus an offset. Every exit must run `sgi_frame_end!` with the
/// same size.
macro_rules! sgi_frame {
    ($pad:literal) => {
        asm!(concat!("daddiu $sp, $sp, -", $pad))
    };
}

macro_rules! sgi_frame_end {
    ($pad:literal) => {
        asm!(concat!("daddiu $sp, $sp, ", $pad))
    };
}

/// The stack pointer, read where it is used so no register holds it across calls.
macro_rules! fb {
    () => {{
        let r: u64;
        asm!("move {r}, $sp", r = out(reg) r, options(nomem, nostack, preserves_flags));
        r
    }};
}

pub(crate) const CTX_SECTOR: u64 = 104;

pub(crate) const CTX_STAMP: u64 = 108;

pub(crate) const CTX_FLAG: u64 = 112;

pub(crate) const CTX_BANK0_LO: u64 = 116;

pub(crate) const CTX_BANK0_HI: u64 = 120;

pub(crate) const CTX_BANK1_LO: u64 = 124;

pub(crate) const CTX_BANK1_HI: u64 = 128;

pub(crate) const CTX_POS: u64 = 132;

pub(crate) const CTX_HEADER: u64 = 136;

pub(crate) const CTX_SIZE: u64 = 104;

/// "PLOG", the magic word at +16 of each sector header; the sequence number is at +24.
const PLOG_MAGIC: u32 = 0x504c_4f47;

/// Entry kind that matches any entry. Kinds 0 to 3 are the entry types: variable, list, log, end.
const KIND_ANY: u64 = 98;

const FMT_ERROR_READING_ENTRY: u64 = 0xc000_0000_1fc6_fb98;

/// SGI's global pointer, which holds the base of the data the functions below read.
#[cfg(target_endian = "big")]
#[inline(always)]
fn gp() -> u64 {
    let v: u64;
    unsafe { core::arch::asm!("move {}, $gp", out(reg) v, options(nomem, nostack, pure)) };
    v
}

/// The entry of SGI's global-pointer table at `$gp + OFF`. The little-endian image stores that table in the CPU's order
/// (tools/pack/freelink.py), so it is loaded as it is, not through `rd64`.
#[cfg(target_endian = "little")]
#[inline(always)]
unsafe fn gp_entry<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { asm!("ld {v}, {o}($gp)", v = out(reg) v, o = const OFF, options(readonly, nostack, preserves_flags)) };
    v
}
#[cfg(target_endian = "big")]
#[inline(always)]
unsafe fn gp_entry<const OFF: i64>() -> u64 { unsafe { rd64(gp().wrapping_add(OFF as u64)) } }

/// A word of the context, sign-extended the way `lw` leaves it.
#[inline(always)]
unsafe fn word(ctx: u64, off: u64) -> u64 {
    sext32(unsafe { rd32(ctx + off) } as u64)
}

/// Sign-extend the low 32 bits, as MIPS 64-bit word operations do.
#[inline(always)]
fn sext32(x: u64) -> u64 {
    x as u32 as i32 as i64 as u64
}

const MSG_READ_FAIL: u64 = POOL_C + 7256;

const MSG_WRITE_FAIL: u64 = POOL_C + 7304;

const MSG_WRITE_FAIL_A: u64 = POOL_C + 7344;

const MSG_WRITE_FAIL_B: u64 = POOL_C + 7352;

const MSG_LOG_LINE: u64 = POOL_B + 18288;

const MSG_LOG_ERR: u64 = POOL_B + 18304;

/// `fn_2ac3c`: the rebuilt routine never fails, and SGI's callers still test its result.
#[inline(always)]
unsafe fn read_flash_bytes(ctx: u64, pos: u64, dst: u64, len: u64) -> i64 {
    unsafe {
        transmute::<usize, unsafe extern "C" fn(u64, u64, u64, u64) -> i64>(laundered(names::read_bytes as usize))(ctx, pos, dst, len)
    }
}

/// `fn_1bc5c`, the log open routine, called at SGI's address (the rebuilt body sits in the flash tail behind a jump there).
#[inline(always)]
unsafe fn open_log_s(ctx: u64, nasid: u64, flags: u64) -> i64 {
    unsafe { transmute::<usize, unsafe extern "C" fn(u64, u64, u64) -> i64>(laundered(crate::code_at!(0x1bc5c, names::open_promlog)))(ctx, nasid, flags) }
}

/// String bases in flash (the first two entries of the gp table) and the lines the routines print.
const POOL_B: u64 = 0xc000_0000_1fc6_5fe8;

const POOL_C: u64 = 0xc000_0000_1fc6_dfe8;

/// A function address the optimiser cannot see through: a call through it stays a call to SGI's address, so
/// it is neither inlined nor folded to the constant a rebuilt callee that never fails always returns.
#[inline(always)]
fn laundered(mut f: usize) -> usize {
    unsafe { core::arch::asm!("/* {0} */", inout(reg) f, options(pure, nomem, nostack)) };
    f
}

/// `fn_1bc5c`, called at SGI's address (the rebuilt body sits in the flash tail behind a jump there).
#[inline(always)]
unsafe fn open_log_at(ctx: u64, nasid: u64, flags: u64) -> i64 {
    unsafe {
        let mut f: usize = crate::code_at!(0x1bc5c, names::open_promlog);
        asm!("/* {0} */", inout(reg) f, options(pure, nomem, nostack));
        core::mem::transmute::<usize, unsafe extern "C" fn(u64, u64, u64) -> i64>(f)(ctx, nasid, flags)
    }
}

/// Base of the string pool the printf-style calls read their formats from (flash text through the mapped window).
const K: u64 = 0xC000_0000_1FC6_DFE8;

const PLOG_MAGIC_nw02: u32 = 0x504c_4f47;

#[inline(always)]
fn sx(v: u32) -> u64 {
    v as i32 as i64 as u64
}

at_sgi!(fn_0a630_nw04, 0x0a630, names::check_window_offset, (ctx, a, b));

at_sgi!(fn_12820_nw04, 0x12820, names::find_record, (ctx, a));

at_sgi!(fn_12b14_nw04, 0x12b14, names::fetch_header, (ctx));

at_sgi!(fn_1642c_nw04, 0x1642c, names::locate_record, (ctx, a));

at_sgi!(fn_1bc5c, 0x1bc5c, names::open_promlog, (ctx, node, n));

at_sgi!(fn_2ac3c_nw04, 0x2ac3c, names::read_bytes, (ctx, a, b, c));

const S_PROMLOG_READ: u64 = win(0x1fc7_0000 - 8216 + 7368);

const S_PROMLOG_FAILED: u64 = win(0x1fc7_0000 - 8216 + 7416);

const S_PROMLOG_DELETE: u64 = win(0x1fc7_0000 - 8216 + 7440);

const S_VARFMT: u64 = win(STR_BASE + 18272);

const S_NOT_SET: u64 = win(STR_BASE + 18248);

const S_CANT_UNSET: u64 = win(STR_BASE + 18192);

const S_CANT_SET: u64 = win(STR_BASE + 18120);

const S_SET_TO: u64 = win(STR_BASE + 18176);

const S_NEED_NUMALINK: u64 = win(STR_BASE + 17880);

const S_WILL_CLEAR: u64 = win(STR_BASE + 17952);

const S_IDS: u64 = win(STR_BASE + 18016);

const S_ABORTED: u64 = win(STR_BASE + 17792);

const S_LOG_ERR: u64 = win(STR_BASE + 18064);

const S_ALL_CLEARED: u64 = win(STR_BASE + 18096);

const S_CANT_INIT_ALL: u64 = win(STR_BASE + 17808);

const S_CANT_INIT: u64 = win(STR_BASE + 17672);

const S_DONE: u64 = win(0x1fc6_0000 - 8216 + 22256);

#[inline(always)]
fn sx16(v: u64) -> u64 {
    v as i16 as i64 as u64
}

#[inline(always)]
fn sx32(v: u32) -> u64 {
    v as i32 as i64 as u64
}

/// A discovery table entry as a node's table, `n` entries from its first.
#[inline(always)]
fn disc(node: u64) -> u64 {
    DISC + (node << 32)
}

/// Prints a promlog error line for a failed call, then lets the caller finish with -1.
#[inline(always)]
unsafe fn promlog_error(msg: u64, r: i64) {
    unsafe {
        let e = names::flash_error_text(r as u64);
        names::console_printf(msg, e);
    }
}

/// Asks "Clear all logs?" and reads one answer with a ten-second wait; true for `y` or `Y`.
#[inline(always)]
unsafe fn confirm_clear(only_vars: bool) -> bool {
    unsafe {
        let mut ans = MaybeUninit::<[u8; 4]>::uninit();
        names::console_printf(S_CLEAR_ASK, if only_vars { S_EMPTY } else { S_ENVS });
        let got = names::read_edited_line(ans.as_mut_ptr() as u64, 4, 10_000_000, S_DEFAULT_N);
        let c = core::ptr::read_volatile(ans.as_ptr() as *const u8);
        got != 0 && (c == b'y' || c == b'Y')
    }
}

/// A node's discovery table: count at +8, 512-byte entries from +32.
const DISC: u64 = 0xa800_0000_01b0_0000;

/// A pointer into the PROM's mapped window.
#[inline(always)]
const fn win(p: u64) -> u64 {
    0xc000_0000_0000_0000 + p
}

const STR_BASE: u64 = 0x1fc6_0000 + 24552;

const S_CLEAR_ASK: u64 = win(STR_BASE + 17728);

const S_ENVS: u64 = win(STR_BASE + 17752);

const S_EMPTY: u64 = win(0x1fc6_0000 - 8216 + 11648);

const S_DEFAULT_N: u64 = win(0x1fc6_0000 - 8216 + 11952);

/// The rebuilt log routines of the flash layer export their own symbols, so calling the symbol would skip SGI's address; these go to the address.
#[inline(always)]
fn laundered_nw04(mut f: usize) -> usize {
    unsafe { core::arch::asm!("/* {0} */", inout(reg) f, options(pure, nomem, nostack)) };
    f
}

const S_POOL_B: i64 = -31000; // flash 0x65fe8, base of the strings fn_57a7c and fn_5714c print

/// Zero that the optimiser cannot fold, taken from `x` where it is used (it would otherwise keep a
/// constant in a callee-saved register for a return value, which changes the frame size).
#[inline(always)]
fn zero_after(x: u64) -> u64 {
    opaque(x).wrapping_sub(opaque(x))
}

const GOT_STR3: i32 = -30968; // 0xc00000001fc6dfe8, third string table base

/// The "error reading" format of fn_58b60, in the third string table.
const STR3_ERROR_READING: u64 = 16688;

/// Hide a value from the optimiser so it is computed where it is used instead of being kept in a
/// callee-saved register across calls.
#[inline(always)]
fn opaque(x: u64) -> u64 {
    let y: u64;
    unsafe { asm!("/* {v} */", v = inout(reg) x => y, options(nomem, nostack, preserves_flags)) };
    y
}



/// 0x0a588: `(ctx, x, a2)`: asks 0x1be24 for the record at `(ctx+104 + x) << 16` and prints the promlog error and returns -1 when it fails, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0a588")]
#[unsafe(link_section = ".text.fn_0a588")]
pub unsafe extern "C" fn promlog_read_header(ctx: u64, x: u64, a2: u64) -> i64 {
    let pos = (unsafe { rd32(ctx + 104) }).wrapping_add(x as u32) << 16;
    let r = unsafe { names::program_and_verify(ctx, sx(pos), a2, 28) };
    if r < 0 {
        let t = unsafe { names::flash_error_text(r as u64) };
        unsafe { names::console_printf(K + 7176, x, t) };
        return -1;
    }
    0
}

/// 0x0ab68: `(ctx, flag)`: with `flag` zero asks 0x12c94 twice and returns the first failure or the second result; otherwise reads the two promlog headers, takes the larger valid sequence number, rewrites the header with its successor and reads it back.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0ab68")]
#[unsafe(link_section = ".text.ovf.fn_0ab68")]
pub unsafe extern "C" fn promlog_start(ctx: u64, flag: u64) -> i64 {
    if flag == 0 {
        let r = unsafe { names::compact_prom_log(ctx) };
        if r < 0 {
            return r;
        }
        return unsafe { names::compact_prom_log(ctx) };
    }
    let mut b0 = MaybeUninit::<[u32; 8]>::uninit();
    let mut b1 = MaybeUninit::<[u32; 8]>::uninit();
    let (p0, p1) = (b0.as_mut_ptr() as *mut u32, b1.as_mut_ptr() as *mut u32);
    // The rebuilt 0xa630 is visible to the compiler and always returns 0; hide it so the failure checks stay.
    let rd_header: unsafe extern "C" fn(u64, u64, *mut u32) -> i64 = core::hint::black_box(names::check_window_offset);
    let r = unsafe { rd_header(ctx, 0, p0) };
    if r < 0 {
        return r;
    }
    let r = unsafe { rd_header(ctx, 1, p1) };
    if r < 0 {
        return r;
    }
    let (m0, s0, m1, s1) = unsafe {
        (
            core::ptr::read_volatile(p0.add(4)),
            core::ptr::read_volatile(p0.add(6)),
            core::ptr::read_volatile(p1.add(4)),
            core::ptr::read_volatile(p1.add(6)),
        )
    };
    let seq = if m0 == PLOG_MAGIC_nw02 {
        if m1 == PLOG_MAGIC_nw02 && s1 >= s0 { s1 } else { s0 }
    } else if m1 == PLOG_MAGIC_nw02 {
        s1
    } else {
        0
    };
    unsafe {
        names::memset((p0 as u64), 255, 28);
        core::ptr::write_volatile(p0.add(5), 1);
        core::ptr::write_volatile(p0.add(4), PLOG_MAGIC_nw02);
        core::ptr::write_volatile(p0.add(6), seq.wrapping_add(1));
    }
    let sh = unsafe { rd32(ctx + 104) };
    let size = sx((1u32 << (sh.wrapping_add(2) & 31)).wrapping_sub(1u32 << (sh & 31)));
    let r = unsafe { names::erase_blocks(ctx, size, sx(1u32 << (sh & 31))) };
    if r < 0 {
        let t = unsafe { names::flash_error_text(r as u64) };
        unsafe { names::console_printf(K + 7216, t) };
        return -1;
    }
    unsafe {
        wr32(ctx + 112, 0);
        names::set_window_bases(ctx);
        let v = rd32(ctx + 116);
        wr32(ctx + 132, v);
        let r = names::promlog_read_header(ctx, 0, (p0 as u64));
        if r < 0 {
            return r;
        }
    }
    0
}

/// Builds a log context at `ctx` from the template at `src`, for the sector pair starting at flash
/// sector `sector`, and starts at the sector whose header is current (magic present, larger
/// sequence number). Returns 0, a read error, or -2 when neither sector has a header.
#[unsafe(export_name = "fn_0acdc")]
#[unsafe(link_section = ".text.fn_0acdc")]
#[inline(never)]
pub unsafe extern "C" fn open_log(ctx: u64, src: u64, sector: u64, stamp: u64) -> i64 {
    unsafe {
        let mut hdr = MaybeUninit::<[u32; 16]>::uninit();
        let h = hdr.as_mut_ptr() as u64;
        names::move_bytes(ctx, src, CTX_SIZE);
        wr32(ctx + CTX_FLAG, 0);
        wr32(ctx + CTX_SECTOR, sector as u32);
        wr32(ctx + CTX_STAMP, stamp as u32);
        crate::flash::set_window_bases(ctx);
        let r = crate::flash::check_window_offset(ctx, 0, h);
        if r < 0 {
            return r;
        }
        let r = crate::flash::check_window_offset(ctx, 1, h + 32);
        if r < 0 {
            return r;
        }
        let magic = PLOG_MAGIC as u64;
        let first = word(h, 16) == magic;
        let second = word(h, 48) == magic;
        let switch = if first {
            second && word(h, 24) < word(h, 56)
        } else if second {
            true
        } else {
            return -2;
        };
        if switch {
            // Empty asm stops the successor-block delay-slot search copying this block's first instruction up (+4 bytes).
            core::arch::asm!("", options(nomem, nostack, preserves_flags));
            names::flip_and_swap_pairs(ctx);
        }
        wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
        0
    }
}

/// 0xdfb0: `(key, off, out, name)`: finds the value of the variable `name` through 0x4791c and 0x41e5c and copies its text up to a semicolon into `out`; returns 0 when found, else 1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0dfb0")]
#[unsafe(link_section = ".text.fn_0dfb0")]
pub unsafe extern "C" fn read_variable_value() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-48",
        "sd $6,8($29)",
        "sd $17,24($29)",
        "or $2,$4,$0",
        "or $10,$5,$0",
        "sd $16,16($29)",
        "or $16,$7,$0",
        "beq $5,$0,L0dfb0_e0dc",
        "sd $31,32($29)",
        "addiu $24,$0,-53",
        "or $4,$7,$0",
        "dsll32 $24,$24,0x19",
        "lui $6,0x1fc6",
        "addiu $25,$0,-1",
        "dsrl $25,$25,0x18",
        "lui $5,0xc000",
        "daddiu $5,$5,0",
        "dsrl32 $17,$2,0x0",
        "dsll32 $5,$5,0x0",
        "andi $17,$17,0xff",
        "daddiu $6,$6,24552",
        "dsll32 $17,$17,0x0",
        "dadd $5,$5,$6",
        "daddu $17,$10,$17",
        "daddiu $5,$5,27472",
        "and $17,$17,$25",
        "jal fn_4791c",
        "or $17,$17,$24",
        "beq $2,$0,L0dfb0_e048",
        "lui $5,0xc000",
        "or $4,$17,$0",
        "jal fn_41e5c",
        "or $5,$16,$0",
        "bne $2,$0,L0dfb0_e044",
        "or $17,$2,$0",
        "beq $0,$0,L0dfb0_e0c8",
        "addiu $2,$0,1",
        "L0dfb0_e044:",
        "lui $5,0xc000",
        "L0dfb0_e048:",
        "lui $6,0x1fc6",
        "daddiu $5,$5,0",
        "daddiu $6,$6,24552",
        "dsll32 $5,$5,0x0",
        "or $4,$17,$0",
        "dadd $5,$5,$6",
        "daddiu $5,$5,27464",
        "jal fn_41e5c",
        "sd $5,0($29)",
        "bne $2,$0,L0dfb0_e07c",
        "or $16,$2,$0",
        "beq $0,$0,L0dfb0_e0c8",
        "addiu $2,$0,1",
        "L0dfb0_e07c:",
        "jal fn_54e20",
        "ld $4,0($29)",
        "daddu $5,$16,$2",
        "lbu $11,0($5)",
        "addiu $10,$0,59",
        "ld $7,8($29)",
        "or $4,$0,$0",
        "ld $6,8($29)",
        "beq $10,$11,L0dfb0_e0bc",
        "or $2,$11,$0",
        "L0dfb0_e0a4:",
        "sb $2,0($7)",
        "lbu $2,1($5)",
        "daddiu $7,$7,1",
        "daddiu $5,$5,1",
        "bne $10,$2,L0dfb0_e0a4",
        "addiu $4,$4,1",
        "L0dfb0_e0bc:",
        "daddu $6,$4,$6",
        "or $2,$0,$0",
        "sb $0,0($6)",
        "L0dfb0_e0c8:",
        "ld $31,32($29)",
        "ld $17,24($29)",
        "ld $16,16($29)",
        "jr $31",
        "daddiu $29,$29,48",
        "L0dfb0_e0dc:",
        "beq $0,$0,L0dfb0_e0c8",
        "addiu $2,$0,1",
        ".set pop",
    )
}

/// 0x1257c: moves the log cursor to the start of bank 0 and, unless the entry there is an end marker (kind 3),
/// steps to the first entry of any kind that is not erased (0x12820 with 3).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1257c")]
#[unsafe(link_section = ".text.fn_1257c")]
pub unsafe extern "C" fn rewind_log(ctx: u64) -> i64 {
    unsafe {
        wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
        let r = names::fetch_header(ctx);
        if r < 0 {
            return r;
        }
        if (rd32(ctx + CTX_HEADER) >> 29) & 3 == 3 {
            return 0;
        }
        names::find_record(ctx, 3)
    }
}

/// 0x125e8: lists the log; `flags` bit 0 takes the count, bit 1 the skip and bit 2 the node from 0x32cbc. Prints `A` or `B`, the
/// name and the value per entry; the last callee's answer is the result, and an error other than -5 is printed.
#[inline(never)]
#[unsafe(export_name = "rb_fn_125e8")]
#[unsafe(link_section = ".text.ovf.fn_125e8")]
pub unsafe extern "C" fn list_log(ctx: u64, flags: u64, a2: u64) -> i64 {
    unsafe {
        let mut word = 0u32;
        let mut log = MaybeUninit::<[u64; 18]>::uninit();
        let mut name = MaybeUninit::<[u64; 4]>::uninit();
        let mut value = MaybeUninit::<[u64; 16]>::uninit();
        let c2 = log.as_mut_ptr() as u64;
        let nm = name.as_mut_ptr() as u64;
        let vl = value.as_mut_ptr() as u64;
        let mut last: u64;
        let count: u64 = if flags & 1 != 0 { names::pop_word(ctx) } else { 0x07ff_ffff };
        let skip: i64 = if flags & 2 != 0 { names::pop_word(ctx) as i64 } else { -1 };
        let node = if flags & 4 != 0 { names::pop_word(ctx) } else { names::node_number_5ac1c() };
        let r = open_log_s(c2, ((node << 48) as i64 >> 48) as u64, 4);
        if r < 0 {
            return r;
        }
        let skip = skip as i32;
        let mut s0: i64;
        if skip < 0 {
            s0 = names::locate_record(c2, 2);
            last = s0 as u64;
        } else {
            s0 = names::rewind_log(c2);
            last = s0 as u64;
            if s0 >= 0 && skip > 0 {
                let mut n = 0;
                loop {
                    s0 = names::find_entry_backwards(c2, 2);
                    last = s0 as u64;
                    if s0 < 0 {
                        break;
                    }
                    n += 1;
                    if n == skip {
                        break;
                    }
                }
            }
        }
        if s0 >= 0 {
            let left = count as i32;
            let mut n = 0;
            if left > 0 {
                loop {
                    s0 = names::read_log_entry(c2, nm, vl);
                    last = s0 as u64;
                    if s0 < 0 {
                        break;
                    }
                    last = names::page_output(&mut word as *mut u32 as u64, 23);
                    if last == 0 {
                        break;
                    }
                    let tag = 65 + ((rd32(c2 + 136) >> 28) & 1) as u64;
                    names::console_printf(MSG_LOG_LINE, tag, nm, vl);
                    s0 = names::find_record(c2, 2);
                    last = s0 as u64;
                    if s0 < 0 {
                        break;
                    }
                    n += 1;
                    if n == left {
                        break;
                    }
                }
            }
        }
        if s0 >= 0 || s0 == -5 {
            return last as i64;
        }
        let msg = names::promlog_error_text(s0 as u64);
        names::console_printf(MSG_LOG_ERR, msg) as i64
    }
}

/// 0x127dc: the mode in bits 30:29 of the word at +136 of a record, -6 when its top bit is clear, or the
/// error 0x12b14 gives for the record.
#[inline(never)]
#[unsafe(export_name = "rb_fn_127dc")]
#[unsafe(link_section = ".text.fn_127dc")]
pub unsafe extern "C" fn record_mode(rec: u64) -> i64 {
    unsafe {
        let r = names::fetch_header(rec);
        if r < 0 {
            return r;
        }
        let w = rd32(rec + 136);
        if w >> 31 == 0 { -6 } else { ((w >> 29) & 3) as i64 }
    }
}

/// Walks the log from the cursor to the next live entry of type `kind` (any for `KIND_ANY`),
/// wrapping once from the second sector to the first. Returns 0, a read error, or -5 at the end
/// marker with nothing to wrap to.
#[unsafe(export_name = "fn_12820")]
#[unsafe(link_section = ".text.fn_12820")]
#[inline(never)]
pub unsafe extern "C" fn find_record(ctx: u64, kind: u64) -> i64 {
    unsafe {
        let pos = word(ctx, CTX_POS);
        let any = kind == KIND_ANY;
        let mut can_wrap = pos >= word(ctx, CTX_BANK1_LO) && pos < word(ctx, CTX_BANK1_HI);
        let mut fresh = true;
        if can_wrap && kind != 2 && !any {
            wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
            can_wrap = false;
        }
        loop {
            let r = fetch_header(ctx);
            if r < 0 {
                return r;
            }
            let h = rd32(ctx + CTX_HEADER);
            let ty = ((h >> 29) & 3) as u64;
            if (!h >> 29) & 3 == 0 {
                if fresh && !can_wrap {
                    return -5;
                }
                keep_branch!();
                if any || kind == ty {
                    return 0;
                }
                keep_branch!();
                if !can_wrap {
                    return -5;
                }
                wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
                can_wrap = false;
            } else {
                if !fresh {
                    keep_branch!();
                    if (h as i32) < 0 {
                        keep_branch!();
                        if any || kind == ty {
                            return 0;
                        }
                    }
                }
                let next = rd32(ctx + CTX_POS)
                    .wrapping_add((h >> 24) & 0xf)
                    .wrapping_add((h >> 16) & 0x7f)
                    .wrapping_add(5);
                wr32(ctx + CTX_POS, next & !3);
            }
            fresh = false;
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
            names::pop_bytes_to_buffer(args, n);
        }
        let node = if flags & 4 == 0 { names::node_number_5ac1c() } else { names::pop_word(args) };
        let r = fn_1bc5c(c, sx16(node), 4);
        if r < 0 {
            return r as u64;
        }
        let r = fn_1642c_nw04(c, 0);
        if r < 0 {
            return r as u64;
        }
        if flags & 2 != 0 {
            if names::find_log_entry(c, n, 0) < 0 || names::read_log_entry(c, n, v) < 0 {
                return names::console_printf(S_NOT_SET);
            }
            return names::console_printf(S_VARFMT, n, v);
        }
        loop {
            if names::read_log_entry(c, n, v) >= 0 {
                names::console_printf(S_VARFMT, n, v);
            }
            let r = fn_12820_nw04(c, 0);
            if r < 0 {
                return r as u64;
            }
        }
    }
}

/// Reads the four-byte entry header at the cursor into the context, after checking the cursor is
/// inside one of the two sectors' entry areas. Returns 0, -3 outside both, or -1 on a read error.
#[unsafe(export_name = "fn_12b14")]
#[unsafe(link_section = ".text.fn_12b14")]
#[inline(never)]
pub unsafe extern "C" fn fetch_header(ctx: u64) -> i64 {
    unsafe {
        let pos = word(ctx, CTX_POS);
        let in_bank1 = pos >= word(ctx, CTX_BANK1_LO) && pos < word(ctx, CTX_BANK1_HI);
        if !in_bank1 && !(pos >= word(ctx, CTX_BANK0_LO) && pos < word(ctx, CTX_BANK0_HI)) {
            return -3;
        }
        let r = crate::flash::read_bytes(ctx, pos, ctx + CTX_HEADER, 4);
        if r >= 0 {
            return 0;
        }
        let msg = names::flash_error_text(r as u64);
        names::console_printf(FMT_ERROR_READING_ENTRY, word(ctx, CTX_POS), msg);
        -1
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
        names::pop_bytes_to_buffer(args, n);
        let node = if flags & 4 != 0 { names::pop_word(args) } else { names::node_number_5ac1c() };
        let flag = rd32(rd64(args + 8));
        let node = sx16(node);
        if flag == 0 && names::node_number_5ac1c() == node {
            return names::console_printf(S_CANT_UNSET);
        }
        names::clear_node_flags(node, &mut st as *mut u32 as u64);
        names::unset_variable(node, n, 4);
        names::set_node_flags(node, sx32(rd32(&raw mut st as u64)))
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
        let mut s1 = names::erase_blocks(ctx, ((1u32 << bits) as i32) as i64 as u64);
        if s1 >= 0 {
            let mut s2 = rd32(ctx + 124) as i32;
            wr32(ctx + 132, rd32(ctx + 116));
            loop {
                s1 = fn_12b14_nw04(ctx);
                if s1 < 0 {
                    break;
                }
                let t2 = rd32(ctx + 136);
                let kind = (t2 >> 29) & 3;
                if kind == 3 {
                    s1 = fn_0a630_nw04(ctx, sx32(rd32(ctx + 112)), h);
                    if s1 < 0 {
                        break;
                    }
                    names::memset(o, 255, 28);
                    let counter = rd32(h + 24);
                    wr32(o + 20, 1);
                    wr32(o + 16, 0x504c_4f47);
                    wr32(o + 24, counter.wrapping_add(1));
                    let a = 1i32.wrapping_sub(rd32(ctx + 112) as i32) as i64 as u64;
                    s1 = names::promlog_read_header(ctx, a, o);
                    if s1 < 0 {
                        break;
                    }
                    names::flip_and_swap_pairs(ctx);
                    s1 = names::rewind_log(ctx);
                    break;
                }
                if t2 >> 31 != 0 && kind < 2 {
                    let n = (((t2 >> 16) & 0x7f) + ((t2 >> 24) & 0xf) + 2) as u64;
                    let r = fn_2ac3c_nw04(ctx, sx32(rd32(ctx + 132)), b, n);
                    if r < 0 {
                        promlog_error(S_PROMLOG_READ, r);
                        s1 = -1;
                        break;
                    }
                    let r = names::program_and_verify(ctx, s2 as i64 as u64, b, n);
                    if r < 0 {
                        promlog_error(S_PROMLOG_READ, r);
                        s1 = -1;
                        break;
                    }
                    s2 = (s2.wrapping_add(n as i32).wrapping_add(3)) & -4;
                }
                s1 = fn_12820_nw04(ctx, 98);
                if s1 < 0 {
                    break;
                }
            }
        }
        if s1 < 0 {
            let e = names::promlog_error_text(s1 as u64);
            names::console_printf(S_PROMLOG_FAILED, e);
        }
        s1
    }
}

/// 0x12ec8: makes room for the entry (`name`, `value`): 0 when it fits behind the cursor, else walks bank 0 to the end marker:
/// -8 when the other bank would take it, -9 when not.
#[inline(never)]
#[unsafe(export_name = "rb_fn_12ec8")]
#[unsafe(link_section = ".text.ovf.fn_12ec8")]
pub unsafe extern "C" fn make_room_in_log(ctx: u64, name: u64, value: u64) -> i64 {
    unsafe {
        let r = names::rewind_log(ctx);
        if r < 0 {
            return r;
        }
        let need = (names::string_length(name) as i32 as i64 as u64)
            .wrapping_add(names::string_length(value))
            .wrapping_add(2) as u32 as i32;
        let pos = rd32(ctx + CTX_POS) as i32;
        let here = need.wrapping_add(pos);
        let limit = (rd32(ctx + CTX_BANK0_HI) as i32).wrapping_sub(4);
        if !((limit as u32) < here as u32) {
            return 0;
        }
        let mut used: i32 = 0;
        wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
        loop {
            let r = names::fetch_header(ctx);
            if r < 0 {
                return r;
            }
            let hdr = rd32(ctx + CTX_HEADER);
            let kind = (hdr >> 29) & 3;
            if kind == 3 {
                let lo = rd32(ctx + CTX_BANK1_LO) as i32;
                let hi = (rd32(ctx + CTX_BANK1_HI) as i32).wrapping_sub(4);
                let at = need.wrapping_add(used.wrapping_add(lo));
                return if (hi as u32) < (at as u32) { -9 } else { -8 };
            }
            if hdr >> 31 != 0 && kind < 2 {
                let size = ((hdr >> 24) & 0xf) + ((hdr >> 16) & 0x7f);
                used = used.wrapping_add(size as i32).wrapping_add(5) & !3;
            }
            let r = names::find_record(ctx, 98);
            if r < 0 {
                return r;
            }
        }
    }
}

/// 0x13010: `(ctx)`: deletes the current promlog entry: gives the status of 0x12b14 when negative, -6 for a header of kind 3, otherwise clears the
/// header's top bit and writes it back (0x1be24) and gives 0; a failed write prints a line and gives -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13010")]
#[unsafe(link_section = ".text.ovf.fn_13010")]
pub unsafe extern "C" fn delete_prom_log_entry(ctx: u64) -> i64 {
    unsafe {
        let r = fn_12b14_nw04(ctx);
        if r < 0 {
            return r;
        }
        let w = rd32(ctx + 136);
        if (w >> 29) & 3 == 3 {
            return -6;
        }
        let a = sx32(rd32(ctx + 132));
        wr32(ctx + 136, w & 0x7fff_ffff);
        let r = names::program_and_verify(ctx, a, ctx + 136, 2);
        if r < 0 {
            promlog_error(S_PROMLOG_DELETE, r);
            return -1;
        }
        0
    }
}

/// 0x130c0: writes (or, with `write` clear, checks) one entry at the cursor: header word, name, value (name under 16, value under
/// 128, else -10). A failed step prints and gives -1, except -3 on a check (0); a clean check gives 1, a write 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_130c0")]
#[unsafe(link_section = ".text.ovf.fn_130c0")]
pub unsafe extern "C" fn write_log_entry(ctx: u64, name: u64, value: u64, kind: u64, write: u64) -> i64 {
    unsafe {
        let nlen = names::string_length(name) as i32;
        let vlen = names::string_length(value) as i32;
        let step: unsafe extern "C" fn(u64, u64, u64, u64) -> i64 =
            if write == 0 { names::flash_check_programmable } else { names::program_and_verify };
        if !(nlen < 16) || !(vlen < 128) {
            return -10;
        }
        let hdr = (rd32(ctx + CTX_HEADER) | 0x8000_0000) & !0x6000_0000 | ((kind as u32 & 3) << 29);
        let hdr = (hdr & !0x1000_0000) | ((rd32(ctx + CTX_STAMP) & 1) << 28);
        let hdr = (hdr & !0x0f00_0000) | ((nlen as u32 & 0xf) << 24);
        let hdr = (hdr & !0x007f_0000) | ((vlen as u32 & 0x7f) << 16);
        wr32(ctx + CTX_HEADER, hdr);
        let mut r = step(ctx, rd32(ctx + CTX_POS) as i32 as i64 as u64, ctx + CTX_HEADER, 2);
        if r >= 0 {
            r = step(ctx, (rd32(ctx + CTX_POS) as u64).wrapping_add(2) as u32 as i32 as i64 as u64, name, nlen as i64 as u64);
        }
        if r >= 0 {
            let at = (nlen as u32).wrapping_add(rd32(ctx + CTX_POS)).wrapping_add(2);
            r = step(ctx, at as i32 as i64 as u64, value, vlen as i64 as u64);
        }
        if r >= 0 {
            return (write == 0) as i64;
        }
        let what = if write != 0 {
            MSG_WRITE_FAIL_A
        } else {
            if r == -3 {
                return 0;
            }
            MSG_WRITE_FAIL_B
        };
        let msg = names::flash_error_text(r as u64);
        names::console_printf(MSG_WRITE_FAIL, what, msg);
        -1
    }
}

/// 0x132e8: sets log variable `name` to `value`: rewritten in place when it fits, else appended after cleaning the bank
/// (0x13010, 0x12ec8, and 0x12c94 when full).
#[inline(never)]
#[unsafe(export_name = "rb_fn_132e8")]
#[unsafe(link_section = ".text.ovf.fn_132e8")]
pub unsafe extern "C" fn set_log_variable(ctx: u64, name: u64, value: u64) -> i64 {
    unsafe {
        let mut r = names::locate_record(ctx, 0);
        if r < 0 && r != -5 {
            return r;
        }
        if r >= 0 {
            let r2 = names::find_log_entry(ctx, name, 0);
            if r2 < 0 && r2 != -5 {
                return r2;
            }
            r = r2;
        }
        if r >= 0 {
            let c = names::write_log_entry(ctx, name, value, 0, 0);
            if c < 0 {
                return c;
            }
            if c != 0 {
                return names::write_log_entry(ctx, name, value, 0, 1);
            }
            let r5 = names::delete_prom_log_entry(ctx);
            if r5 < 0 {
                return r5;
            }
        }
        let r6 = names::make_room_in_log(ctx, name, value);
        if r6 != 0 {
            if r6 != -8 {
                return r6;
            }
            let r7 = names::compact_prom_log(ctx);
            if r7 < 0 {
                return r7;
            }
        }
        names::write_log_entry(ctx, name, value, 0, 1)
    }
}

/// 0x13434: `(a, b, c)`: runs 0x12ec8; on 0 or -8 (after 0x12c94 has compacted the log without error) it finishes with 0x130c0 (a, b, c, 2, 1).
/// Any other answer is the result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13434")]
#[unsafe(link_section = ".text.ovf.fn_13434")]
pub unsafe extern "C" fn write_prom_log(a: u64, b: u64, c: u64) -> i64 {
    unsafe {
        let r = names::make_room_in_log(a, b, c);
        if r != 0 {
            if r != -8 {
                return r;
            }
            let v = names::compact_prom_log(a);
            if v < 0 {
                return v;
            }
        }
        names::write_log_entry(a, b, c, 2, 1)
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
            names::pop_bytes_to_buffer(args, v);
        }
        if flags & 2 != 0 {
            names::pop_bytes_to_buffer(args, n);
        }
        let node = if flags & 4 == 0 { names::node_number_5ac1c() } else { names::pop_word(args) };
        if rd32(rd64(args + 8)) == 0 && names::node_number_5ac1c() == sx16(node) {
            return names::console_printf(S_CANT_SET);
        }
        if flags & 1 == 0 {
            names::console_printf(S_SET_TO, n);
            let r = names::read_console_line(v, 128);
            if r == 0 {
                return 0;
            }
        }
        let node = sx16(node);
        names::clear_node_flags(node, &mut st as *mut u32 as u64);
        names::set_variable(node, n, v, 4);
        names::set_node_flags(node, sx32(rd32(&raw mut st as u64)))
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
        let me = names::node_number_5ac1c();
        if rd32(rd64(args + 8)) == 0 {
            return names::console_printf(S_CANT_INIT_ALL);
        }
        names::console_printf(S_NEED_NUMALINK);
        names::console_printf(S_WILL_CLEAR);
        names::console_printf(S_IDS);
        let only = flags & 1 != 0;
        if !confirm_clear(only) {
            return names::console_printf(S_ABORTED);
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
                    names::clear_node_flags(nd, &mut st as *mut u32 as u64);
                    if fn_1bc5c(ctx.as_mut_ptr() as u64, nd, words) < 0 {
                        names::console_printf(S_LOG_ERR, rd8(e + 44) as u64);
                    }
                    names::set_node_flags(nd, sx32(rd32(&raw mut st as u64)));
                    count = rd32(blk + 8) as i32 as i64;
                }
                i += 1;
                if i >= count {
                    break;
                }
                e += 512;
            }
        }
        names::console_printf(S_ALL_CLEARED)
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
        let node = if flags & 4 != 0 { names::pop_word(args) } else { names::node_number_5ac1c() };
        if rd32(rd64(args + 8)) == 0 && names::node_number_5ac1c() == sx16(node) {
            return names::console_printf(S_CANT_INIT);
        }
        let only = flags & 1 != 0;
        if !confirm_clear(only) {
            return names::console_printf(S_ABORTED);
        }
        let node = sx16(node);
        names::clear_node_flags(node, &mut st as *mut u32 as u64);
        if fn_1bc5c(ctx.as_mut_ptr() as u64, node, if only { 20 } else { 5 }) >= 0 {
            names::console_printf(S_DONE);
        }
        names::set_node_flags(node, sx32(rd32(&raw mut st as u64)))
    }
}

/// 0x16194: reads the entry at the log cursor: name and value into the buffers, each zero-ended (0 skips one). -6 when the
/// entry is not live; a failed read prints the error and gives -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16194")]
#[unsafe(link_section = ".text.ovf.fn_16194_s")]
pub unsafe extern "C" fn read_log_entry(ctx: u64, name: u64, value: u64) -> i64 {
    unsafe {
        let r = names::fetch_header(ctx);
        if r < 0 {
            return r;
        }
        let hdr = rd32(ctx + CTX_HEADER);
        if hdr >> 31 == 0 || (hdr >> 29) & 3 == 3 {
            return -6;
        }
        if name != 0 {
            let nlen = ((hdr >> 24) & 0xf) as u64;
            let pos = rd32(ctx + CTX_POS);
            let r = read_flash_bytes(ctx, (pos as u64).wrapping_add(2) as u32 as i32 as i64 as u64, name, nlen);
            if r < 0 {
                let msg = names::flash_error_text(r as u64);
                let pos = rd32(ctx + CTX_POS);
                names::console_printf(MSG_READ_FAIL, pos.wrapping_add(2) as i32 as i64 as u64, msg);
                return -1;
            }
            wr8(name + ((rd32(ctx + CTX_HEADER) >> 24) & 0xf) as u64, 0);
        }
        if value == 0 {
            return 0;
        }
        let hdr = rd32(ctx + CTX_HEADER);
        let nlen = (hdr >> 24) & 0xf;
        let vlen = ((hdr >> 16) & 0x7f) as u64;
        let at = rd32(ctx + CTX_POS).wrapping_add(nlen).wrapping_add(2);
        let r = read_flash_bytes(ctx, at as i32 as i64 as u64, value, vlen);
        if r < 0 {
            let msg = names::flash_error_text(r as u64);
            let at = rd32(ctx + CTX_POS).wrapping_add((rd32(ctx + CTX_HEADER) >> 24) & 0xf).wrapping_add(2);
            names::console_printf(MSG_READ_FAIL, at as i32 as i64 as u64, msg);
            return -1;
        }
        wr8(value + ((rd32(ctx + CTX_HEADER) >> 16) & 0x7f) as u64, 0);
        0
    }
}

/// 0x16320: steps to the next entry of `kind` (98: any) whose name matches, first wrapping the cursor to bank 0 from bank 1.
/// 0 on a match, -5 at the end of the log, or a step's error.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16320")]
#[unsafe(link_section = ".text.ovf.fn_16320_s")]
pub unsafe extern "C" fn find_log_entry(ctx: u64, name: u64, kind: u64) -> i64 {
    unsafe {
        let pos = rd32(ctx + CTX_POS);
        if !(pos < rd32(ctx + CTX_BANK1_LO)) && pos < rd32(ctx + CTX_BANK1_HI) && kind != 2 && kind != 98 {
            wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
        }
        let here = names::record_mode(ctx);
        let mut buf = MaybeUninit::<[u64; 2]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        if here == 3 {
            return -5;
        }
        if here == 99 || (kind != 98 && here != kind as i64) {
            let r = names::find_record(ctx, kind);
            if r < 0 {
                return r;
            }
        }
        loop {
            let r = names::read_log_entry(ctx, b, 0);
            if r < 0 {
                return r;
            }
            if names::str_compare_unbounded(b, name) == 0 {
                return 0;
            }
            let r = names::find_record(ctx, kind);
            if r < 0 {
                return r;
            }
        }
    }
}

/// Puts the cursor at the start of the second sector for kind 2 and the first otherwise, and
/// finds the first live entry of `kind` from there (the one at the start when it matches).
#[unsafe(export_name = "fn_1642c")]
#[unsafe(link_section = ".text.fn_1642c")]
#[inline(never)]
pub unsafe extern "C" fn locate_record(ctx: u64, kind: u64) -> i64 {
    unsafe {
        let start = if kind == 2 { rd32(ctx + CTX_BANK1_LO) } else { rd32(ctx + CTX_BANK0_LO) };
        wr32(ctx + CTX_POS, start);
        let r = fetch_header(ctx);
        if r < 0 {
            return r;
        }
        let h = rd32(ctx + CTX_HEADER);
        let ty = ((h >> 29) & 3) as u64;
        if (h >> 31) != 0 && (kind == KIND_ANY || kind == ty) {
            return 0;
        }
        find_record(ctx, kind)
    }
}

/// 0x164c4: `(code)`: the address of the PROM log's message for error `code` (-10 to 0), through the entry table at flash 0x5b3c0.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_164c4")]
#[unsafe(link_section = ".text.fn_164c4")]
pub unsafe extern "C" fn promlog_error_text() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "addiu $v1, $a0, 10",
        "lui $v0, 0xc000",
        "lui $a1, 0x1fc6",
        "daddiu $v0, $v0, 0",
        "daddiu $a1, $a1, -19616",
        "dsll32 $v0, $v0, 0x0",
        "sltiu $a0, $v1, 11",
        "dadd $v0, $v0, $a1",
        "dsll $v1, $v1, 0x3",
        "daddiu $v0, $v0, 96",
        "beq $a0, $zero, 1f",
        "daddu $v0, $v0, $v1",
        "ld $v1, 0($v0)",
        "jr $v1",
        "lui $v0, 0xc000",
        "1:",
        "lui $v0, 0xc000",
        "lui $v1, 0x1fc7",
        "daddiu $v0, $v0, 0",
        "daddiu $v1, $v1, -8216",
        "dsll32 $v0, $v0, 0x0",
        "dadd $v0, $v0, $v1",
        "daddiu $v0, $v0, 7896",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x16524: the address of the PROM log's message for no error.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16524")]
#[unsafe(link_section = ".text.fn_16524")]
pub unsafe extern "C" fn promlog_text_none() -> u64 {
    0xc000_0000_1fc6_5e38
}

/// 0x16544: the message for error -1 (a flash PROM error).
#[inline(never)]
#[unsafe(export_name = "rb_fn_16544")]
#[unsafe(link_section = ".text.fn_16544")]
pub unsafe extern "C" fn promlog_text_flash() -> u64 {
    0xc000_0000_1fc6_fdc0
}

/// 0x16564: the message for error -2 (the PROM holds no valid log).
#[inline(never)]
#[unsafe(export_name = "rb_fn_16564")]
#[unsafe(link_section = ".text.fn_16564")]
pub unsafe extern "C" fn promlog_text_no_log() -> u64 {
    0xc000_0000_1fc6_fdd8
}

/// 0x16584: the message for error -3 (the log is inconsistent).
#[inline(never)]
#[unsafe(export_name = "rb_fn_16584")]
#[unsafe(link_section = ".text.fn_16584")]
pub unsafe extern "C" fn promlog_text_inconsistent() -> u64 {
    0xc000_0000_1fc6_fdf8
}

/// 0x165a4: the message for error -4; entered from the table with `v0` already set by the dispatcher's delay slot.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_165a4")]
#[unsafe(link_section = ".text.fn_165a4")]
pub unsafe extern "C" fn promlog_text_at_start() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lui $v1, 0x1fc7",
        "daddiu $v0, $v0, 0",
        "daddiu $v1, $v1, -8216",
        "dsll32 $v0, $v0, 0x0",
        "dadd $v0, $v0, $v1",
        "jr $ra",
        "daddiu $v0, $v0, 7720",
        ".set pop",
    )
}

/// 0x165c0: the message for error -5 (the end of the log was reached).
#[inline(never)]
#[unsafe(export_name = "rb_fn_165c0")]
#[unsafe(link_section = ".text.fn_165c0")]
pub unsafe extern "C" fn promlog_text_at_end() -> u64 {
    0xc000_0000_1fc6_fe30
}

/// 0x165e0: the message for error -6 (an illegal position).
#[inline(never)]
#[unsafe(export_name = "rb_fn_165e0")]
#[unsafe(link_section = ".text.fn_165e0")]
pub unsafe extern "C" fn promlog_text_bad_position() -> u64 {
    0xc000_0000_1fc6_fe48
}

/// 0x16600: the message for error -7 (an illegal replacement).
#[inline(never)]
#[unsafe(export_name = "rb_fn_16600")]
#[unsafe(link_section = ".text.fn_16600")]
pub unsafe extern "C" fn promlog_text_bad_replacement() -> u64 {
    0xc000_0000_1fc6_fe60
}

/// 0x16620: the message for error -8 (the log needs compaction).
#[inline(never)]
#[unsafe(export_name = "rb_fn_16620")]
#[unsafe(link_section = ".text.fn_16620")]
pub unsafe extern "C" fn promlog_text_compaction() -> u64 {
    0xc000_0000_1fc6_fe80
}

/// 0x16640: the message for error -9 (the log is full).
#[inline(never)]
#[unsafe(export_name = "rb_fn_16640")]
#[unsafe(link_section = ".text.fn_16640")]
pub unsafe extern "C" fn promlog_text_full() -> u64 {
    0xc000_0000_1fc6_fe98
}

/// 0x16660: the message for error -10 (an invalid argument).
#[inline(never)]
#[unsafe(export_name = "rb_fn_16660")]
#[unsafe(link_section = ".text.fn_16660")]
pub unsafe extern "C" fn promlog_text_bad_argument() -> u64 {
    0xc000_0000_1fc6_fea8
}

/// Looks up entry `a1` of the log and reads its value into `out`. When that fails and `out` is
/// set, leaves the string at `fallback` there, or an empty one.
#[unsafe(export_name = "fn_16680")]
#[unsafe(link_section = ".text.ovf.fn_16680")]
#[inline(never)]
pub unsafe extern "C" fn read_entry(ctx: u64, a1: u64, out: u64, fallback: u64) -> i64 {
    unsafe {
        // SGI keeps these two in stack slots across the calls.
        let mut keep = [fallback, a1];
        core::ptr::write_volatile(&mut keep[0], fallback);
        core::ptr::write_volatile(&mut keep[1], a1);
        let r = 'read: {
            let r = locate_record(ctx, 0);
            let a1v = core::ptr::read_volatile(&keep[1]);
            if r < 0 {
                break 'read r;
            }
            let r = names::find_log_entry(ctx, a1v, 0);
            if r < 0 {
                break 'read r;
            }
            names::read_log_entry(ctx, 0, out)
        };
        keep_branch!();
        let fb = core::ptr::read_volatile(&keep[0]);
        if r < 0 && out != 0 {
            if fb != 0 {
                crate::libc::copy_cstr(out, fb);
            } else {
                wr8(out, 0);
            }
        }
        r
    }
}

/// Opens the log for `node` (negative or the local node: the local flash), filling the context at
/// `ctx`. `flags`: 8 starts from a copy of `ctx` instead of a blank context for the node; 0x13
/// probes the flash chip first; 1 accepts a log with no header and 0x11 runs the sector header
/// writer (fn_0ab68, with bit 0 passed on); 4 prints errors. Returns 0 or the first error.
#[unsafe(export_name = "fn_1bc5c")]
#[unsafe(link_section = ".text.ovf.fn_1bc5c")]
#[inline(never)]
pub unsafe extern "C" fn open_promlog(ctx: u64, node: u64, flags: u64) -> i64 {
    unsafe {
        let mut tmpl = MaybeUninit::<[u64; 14]>::uninit();
        let t = tmpl.as_mut_ptr() as u64;
        if flags & 8 == 0 {
            // SGI leaves the rest of this blank context as stack garbage, which is zero on its
            // stack; the flash writes below read the scrambled-lines word at +88.
            for i in 0..14 {
                wr64(t + i * 8, 0);
            }
            let base = if (node as i64) < 0 || node == names::node_number_5ac1c() {
                gp_entry::<-30832>()
            } else {
                (node << 32).wrapping_add(gp_entry::<-30824>())
            };
            wr64(t + 24, 0);
            wr64(t + 16, 0);
            wr32(t + 8, 0);
            wr64(t, base);
        } else {
            for i in 0..13 {
                wr64(t + i * 8, rd64(ctx + i * 8));
            }
        }
        crate::flash::flash_reset(t);
        // The failing step's result, the offset of its message format and how to describe it.
        let (r, fmt, how) = 'steps: {
            if flags & 0x13 != 0 {
                let r = names::identify_either_bus(t, t + 104, t + 108);
                keep_branch!();
                if r < 0 {
                    break 'steps (r, 16472, 0);
                }
            }
            let stamp = names::cpu_number();
            let r = open_log(ctx, t, 14, stamp);
            keep_branch!();
            if r < 0 {
                if r != -2 {
                    break 'steps (r, 16504, 1);
                }
                if flags & 1 == 0 {
                    break 'steps (r, 16536, 2);
                }
            }
            if flags & 0x11 == 0 {
                return 0;
            }
            let r = names::promlog_start(ctx, flags & 1);
            keep_branch!();
            if r >= 0 {
                return 0;
            }
            (r, 16592, 1)
        };
        if flags & 4 != 0 {
            let arg = match how {
                0 => names::flash_error_text(r as u64),
                1 => names::promlog_error_text(r as u64),
                _ => 4,
            };
            names::console_printf(gp_entry::<-32688>().wrapping_add(fmt), arg, arg);
        }
        r
    }
}

/// 0x39508: `(nasid)`: 0x55030 on the node with the variable named at gp-31200 plus 27888 (the same name 0x2a614 reads).
#[inline(never)]
#[unsafe(export_name = "rb_fn_39508")]
#[unsafe(link_section = ".text.fn_39508")]
pub unsafe extern "C" fn clear_node_variable(nasid: u64) -> u64 {
    unsafe { names::unset_variable(nasid, g!(-31200) + 27888, 0) }
}

/// 0x55030: removes the log variable `name` (0x1bc5c on the node `a0` with `flags | 2`, find 0x1642c and 0x16320, delete
/// 0x13010). An error is the result, printed with the name when bit 2 of `flags` is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_55030")]
#[unsafe(link_section = ".text.ovf.fn_55030")]
pub unsafe extern "C" fn unset_variable(nasid: u64, name: u64, flags: u64) -> i64 {
    unsafe {
        let mut log = core::mem::MaybeUninit::<[u64; 18]>::uninit();
        let ctx = log.as_mut_ptr() as u64;
        let r = open_log_at(ctx, nasid, flags | 2);
        if r < 0 {
            return r;
        }
        let mut err = names::locate_record(ctx, 0);
        if err >= 0 {
            err = names::find_log_entry(ctx, name, 0);
            if err >= 0 {
                let r = names::delete_prom_log_entry(ctx);
                if r >= 0 {
                    return 0;
                }
                if flags & 4 != 0 {
                    let msg = names::promlog_error_text(r as u64);
                    names::console_printf(got!(-31080) + 16768, name, msg);
                }
                return r;
            }
        }
        if flags & 4 != 0 {
            names::console_printf(got!(-31080) + 16720, name);
        }
        err
    }
}

/// 0x55104: sets the log variable `name` to `value` under the PROM's lock; three special names go through 0x13434, the rest
/// 0x132e8. The error is the result and, with bit 2 of `flags`, printed.
#[inline(never)]
#[unsafe(export_name = "rb_fn_55104")]
#[unsafe(link_section = ".text.ovf.fn_55104")]
pub unsafe extern "C" fn set_variable(nasid: u64, name: u64, value: u64, flags: u64) -> i64 {
    unsafe {
        let mut log = core::mem::MaybeUninit::<[u64; 18]>::uninit();
        let ctx = log.as_mut_ptr() as u64;
        names::acquire_lock(12, 2_000_000);
        let mut r = open_log_at(ctx, nasid, flags | 2);
        if r >= 0 {
            let pool = got!(-31080);
            let special = names::str_compare_unbounded(name, pool + 16624) == 0 || names::str_compare_unbounded(name, pool + 16632) == 0 || names::str_compare_unbounded(name, pool + 16640) == 0;
            r = if special { names::write_prom_log(ctx, name, value) } else { names::set_log_variable(ctx, name, value) };
            if r < 0 {
                if flags & 4 != 0 {
                    let msg = names::promlog_error_text(r as u64);
                    names::console_printf(got!(-31080) + 16648, name, value, msg);
                }
            } else {
                r = 0;
            }
        }
        names::clear_perf_cnt0_bit(12);
        r
    }
}



/// 0x55220: `(nasid, name, value, reason, temporary, enable)`: for the CPU "DisableA"/"DisableB" or "DisableMemMask"
/// setting `name`, bumps the node's change counter, prints the "En/Dis" line and then stores the setting: permanent
/// ones in the log, temporary CPU ones as the Hub's enable flag. For the memory mask `enable` merges `value` into the
/// stored mask text (characters of `value` already stored are dropped). Returns the store's status, 0 for a temporary one.
#[inline(never)]
#[unsafe(export_name = "rb_fn_55220")]
#[unsafe(link_section = ".text.fn_55220")]
pub unsafe extern "C" fn change_disable_setting(nasid: u64, name: u64, value: u64, reason: u64, temporary: u64, enable: u64) -> i64 {
    unsafe {
        let mut text = MaybeUninit::<[u8; 64]>::uninit();
        let mut old = MaybeUninit::<[u8; 16]>::uninit();
        let mut num = MaybeUninit::<[u8; 64]>::uninit();
        let mut slot = MaybeUninit::<[u8; 16]>::uninit();
        let mut label = MaybeUninit::<[u8; 16]>::uninit();
        let (text, old, num, slot, label) = (text.as_mut_ptr() as u64, old.as_mut_ptr() as u64, num.as_mut_ptr() as u64, slot.as_mut_ptr() as u64, label.as_mut_ptr() as u64);
        let strs = slot!(-31088);
        let (kind, counter);
        if names::str_compare_unbounded(name, strs + 24888) == 0 {
            kind = strs + 24968;
            counter = strs + 24952;
            if enable == 0 {
                names::copy_cstr(text, value);
            } else if value == 0 || names::string_length(value) == 0 {
                names::env_lookup(nasid, name, text, 0, 0);
            } else if names::env_lookup(nasid, name, old, 0, 0) < 0 {
                names::copy_cstr(text, value);
            } else {
                let mut out = text;
                if names::string_length(old) != 0 {
                    let mut i = 0u64;
                    loop {
                        let c = rd8(old + i);
                        if names::find_char(value, c as u64) == 0 {
                            wr8(out, c);
                            out += 1;
                        }
                        i += 1;
                        if i >= names::string_length(old) {
                            break;
                        }
                    }
                }
                wr8(out, 0);
            }
        } else {
            kind = strs + 24920;
            counter = strs + 24904;
            names::copy_cstr(text, strs + if names::str_compare_unbounded(name, strs + 24928) == 0 { 24944 } else { 24946 });
        }
        let pool = slot!(-31104);
        names::env_lookup(nasid, counter, num, pool + 1320, 0);
        let seq = (names::parse_decimal(num) as i64 + 1) as i32 as i64 as u64;
        names::format_string(num, pool + 368, seq);
        names::set_variable(nasid, counter, num, 0);
        let module = if rd32(slot!(-30880)) != 0 { pool + 376 } else { pool + 392 };
        names::env_lookup(nasid, module, slot, pool + 1320, 0);
        let module_no = names::parse_decimal(slot) as i64 as u64;
        names::format_board_label(names::node_slot_id(nasid), label);
        let how = if temporary != 0 { pool + 11696 } else { pool + 11712 };
        let verb = if enable != 0 { pool + 11760 } else { pool + 11764 };
        names::call_scan_with_stacked_args(nasid, 0, strs + 24984, seq, module_no, label, how, verb, kind, text, reason);
        if temporary == 0 {
            if enable == 0 || (value != 0 && names::string_length(value) != 0) {
                names::set_variable(nasid, name, value, 4) as i64
            } else {
                names::unset_variable(nasid, name, 4) as i64
            }
        } else {
            if names::str_compare_unbounded(kind, strs + 24920) == 0 {
                let reg = if rd8(text) == b'A' { 0x50 } else { 0x58 };
                wr64((nasid << 32) + reg + slot!(-30856), (enable != 0) as u64);
            }
            0
        }
    }
}

/// 0x57a7c: reads the node's hex environment setting. Returns a negative status from the first two
/// steps as they gave it, else the value parsed from the text the second one filled in.
#[unsafe(export_name = "rb_fn_57a7c")]
#[unsafe(link_section = ".text.fn_57a7c")]
#[inline(never)]
pub unsafe extern "C" fn env_hex_setting(ctx: u64) -> i64 {
    unsafe {
        let mut text = MaybeUninit::<[u8; 96]>::uninit();
        names::format_string(ctx + 440, slot!(S_POOL_B) + 26088);
        let r = names::l1_exchange(ctx, 0);
        if r < 0 {
            return r;
        }
        let r = names::parse_command_words(ctx, text.as_mut_ptr().cast(), 0, 0);
        if r < 0 {
            return r;
        }
        crate::libc::strtoul(text.as_ptr().cast(), core::ptr::null_mut(), 16) as i32 as i64
    }
}

/// 0x58b60: read the PROM environment variable `name` of node `nasid` into `buf`. `flags` bit 2 asks
/// for an error message on failure. `default` (when nonzero) is copied in place of a missing value and
/// turns the failure into success; with neither a default nor a buffer the lookup's error comes back.
/// Returns 0 or a negative error.
#[inline(never)]
#[unsafe(export_name = "rb_fn_58b60")]
#[unsafe(link_section = ".text.ovf.fn_58b60")]
pub unsafe extern "C" fn env_lookup(nasid: u64, name: u64, buf: u64, default: u64, flags: u64) -> i64 {
    // The lookup state the helpers fill, then the flags; the frame is 160 so the flags sit below the compiler's saved registers.
    const FLAGS: u64 = 144;
    unsafe {
        sgi_frame!(160);
        wr64(fb!() + FLAGS, flags);
        let mut r = names::open_promlog(fb!(), nasid, flags);
        let ret = 'out: {
            if r >= 0 {
                r = names::read_entry(fb!(), name, buf, 0);
                if r >= 0 {
                    break 'out zero_after(r as u64) as i64;
                }
                if default == 0 && rd64(fb!() + FLAGS) & 4 != 0 {
                    let msg = names::promlog_error_text(r as u64);
                    names::console_printf(got_m!(GOT_STR3) + STR3_ERROR_READING, name, msg, 0);
                }
            }
            if buf == 0 {
                break 'out r;
            }
            if default != 0 {
                names::copy_cstr(buf, default);
                break 'out zero_after(r as u64) as i64;
            }
            wr8(buf, 0);
            r
        };
        sgi_frame_end!(160);
        ret
    }
}
