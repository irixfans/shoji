//! nic subsystem. Offsets of every function: subsystems.tsv.

#![allow(clippy::missing_safety_doc, dead_code, unsafe_op_in_unsafe_fn, unused_assignments, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use core::ptr::{read_volatile, read_volatile as rv, write_volatile, write_volatile as wv};
use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// Address of message `off` in SGI's string pool.
macro_rules! msg {
    ($off:expr) => {
        gp_slot!("-32688") + $off
    };
}

/// Reserves `N` doublewords in the caller's frame without storing to them, so the frame is as large as
/// SGI's and the routines below it sit at the same stack addresses.
macro_rules! pad_frame {
    ($n:literal) => {
        let mut pad = MaybeUninit::<[u64; $n]>::uninit();
        core::hint::black_box(pad.as_mut_ptr());
    };
}

macro_rules! gp_slot {
    ($off:literal) => {{
        let v: u64;
        unsafe { core::arch::asm!(concat!("ld {v}, ", $off, "($gp)"), v = out(reg) v, options(pure, readonly, nostack)) };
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

/// `ld` from SGI's global-pointer table, which holds every register address and string base.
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

/// The address `$off` above the stack pointer, formed where used so no saved register holds a frame
/// address (that would grow the frame past SGI's).
macro_rules! sp_at {
    ($off:expr) => {{
        let r: u64;
        asm!("daddiu {r}, $sp, {o}", r = out(reg) r, o = const ($off) as i64, options(nomem, nostack, preserves_flags));
        r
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

/// A constant loaded where it is used, so the optimiser cannot hoist it into a saved register.
macro_rules! imm {
    ($v:expr) => {{
        let r: u64;
        asm!("li {r}, {v}", r = out(reg) r, v = const $v as i64, options(nomem, nostack, preserves_flags));
        r
    }};
}

/// The stack pointer, read where it is used so no register holds it across calls.
macro_rules! fb {
    () => {{
        let r: u64;
        asm!("move {r}, $sp", r = out(reg) r, options(nomem, nostack, preserves_flags));
        r
    }};
}

// SGI reaches its string pools and the hub register pointer through slots addressed from gp. The
// message constants are offsets into the pool at gp-32688 (flash 0x6dfe8) and the format ones into
// the pool at gp-32744 (flash 0x65fe8); both are SGI's bytes, read in place.
const MSG_NO_PRESENCE: u64 = 17464;

const MSG_REDIRECT_LOOP: u64 = 17536;

const MSG_BAD_CRC16: u64 = 17584;

const MSG_DATA_UNAVAILABLE: u64 = 17904;

const MSG_PAGE_A_UNAVAILABLE: u64 = 17936;

const MSG_PART: u64 = 17968;

const MSG_NAME: u64 = 17976;

const MSG_SERIAL: u64 = 17984;

const MSG_REVISION: u64 = 18000;

const MSG_GROUP: u64 = 18016;

const MSG_CAPABILITY: u64 = 18024;

const MSG_VARIETY: u64 = 18040;

const MSG_LASER: u64 = 18056;

const MSG_SEMI: u64 = 18064;

// Bus-driver record (NIC): the first two words are the bit-level operation and its context.
const BUS_OP: usize = 0x00;

const BUS_CTX: usize = 0x08;

// 1-wire ROM search state.
const SRCH_LAST_DISCREPANCY: usize = 0x10;

const SRCH_DONE: usize = 0x14;

const SRCH_BIT_NUMBER: usize = 0x18;

const SRCH_LAST_ZERO: usize = 0x1c;

/// Byte per ROM bit, indexed by bit number from 1.
const SRCH_BITS: usize = 0x1f;

/// A value the optimiser cannot see through, so a constant or address built from it is made where it is
/// used instead of being held in a saved register across calls (SGI's frames save few).
#[inline(always)]
fn opaque(mut x: u64) -> u64 {
    unsafe { core::arch::asm!("# {0}", inout(reg) x, options(nomem, nostack)) };
    x
}

type BusOp = unsafe extern "C" fn(ctx: u64, a: u64, b: u64, c: u64) -> i64;

#[inline(always)]
unsafe fn ld8(p: *const u8, off: usize) -> u8 {
    rv(p.add(off))
}

#[inline(always)]
unsafe fn st8(p: *mut u8, off: usize, v: u8) {
    wv(p.add(off), v)
}

#[inline(always)]
unsafe fn ld32(p: *const u8, off: usize) -> i32 {
    rd32(p.add(off) as u64) as i32
}

#[inline(always)]
unsafe fn st32(p: *mut u8, off: usize, v: i32) {
    wr32(p.add(off) as u64, v as u32)
}

#[inline(always)]
fn status_text(status: u64) -> u64 {
    let i = status.wrapping_sub(2);
    let i = if i < 5 { i } else { 5 };
    MSG_NOT_PRESENT + 8 * ((STATUS_MSGS >> (6 * i)) & 63)
}

const MSG_NOT_PRESENT: u64 = 18072;

/// Messages for statuses 2 to 6 and for everything else, as 6-bit steps of 8 bytes from the first
/// (a lookup table here would be data in flash).
const STATUS_MSGS: u64 = {
    let offs = [MSG_READ_FAILED, MSG_CRC_FAILED, MSG_NOT_PRESENT, MSG_REDIRECT_PART, MSG_BAD_PARAM, MSG_CANT_ACCESS];
    let mut p = 0u64;
    let mut i = 0;
    while i < 6 {
        p |= ((offs[i] - MSG_NOT_PRESENT) / 8) << (6 * i);
        i += 1;
    }
    p
};

const MSG_READ_FAILED: u64 = 18120;

const MSG_CRC_FAILED: u64 = 18168;

const MSG_REDIRECT_PART: u64 = 18224;

const MSG_BAD_PARAM: u64 = 18280;

const MSG_CANT_ACCESS: u64 = 18336;

// Tables in SGI's image that the 1-wire CRC code indexes: CRC-16 parity nibbles, CRC-8.
const CRC16_NIBBLES: u64 = FLASH + 0xd9720;

const CRC8_TABLE: u64 = FLASH + 0xd9620;

/// Byte at `p`, read through the aligned word the way SGI's string loops do.
#[inline(always)]
unsafe fn byte_via_word(p: u64) -> u32 {
    unsafe { (rd32(p & !3) << (((p & 3) << 3) as u32)) >> 24 }
}

const FLASH: u64 = 0xc000_0000_1fc0_0000;

/// SGI's code reaches its flash through the mapped window; strings are read in place from there.
const FLASH_i: u64 = 0xc000_0000_1fc0_0000;

// The option-string parser's keys and its table of part-number prefixes (16 bytes apart).
const OPT_NAME: u64 = 0x70fd8;

const OPT_PART: u64 = 0x70fe0;

const OPT_WORDS: u64 = 0x70fe8;

const OPT_FMT_NO_NIC_PART: u64 = 0x71118;

const OPT_FMT_FOUND_NIC: u64 = 0x71148;

const OPT_NONIC_BASEIO: u64 = 0x71170;

const OPT_FMT_NO_NICS: u64 = 0x71180;

/// Word 0x90 of the boot flash window; its value picks which of two console-test styles runs.
const FLASH_CONFIG_WORD: u64 = 0x9000_0000_1000_0090;

/// Hides `v` from the optimiser so a base plus a small offset stays one addressing mode.
#[inline(always)]
fn opaque_i(v: u64) -> u64 {
    let mut v = v;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) v, options(nostack)) };
    v
}

/// A 32-bit device word as a sign-extended register value (`lw`).
#[inline(always)]
fn lw(addr: u64) -> u64 {
    unsafe { rd32(addr) as i32 as i64 as u64 }
}

/// SGI's code reaches its flash through the mapped window; strings are read in place from there.
const FLASH_p: u64 = 0xc000_0000_1fc0_0000;

const MSG_NO_BUFFER: u64 = POOL_C + 17672;

const MSG_BUS_A: u64 = POOL_C + 17712;

const MSG_BUS_B: u64 = POOL_C + 17752;

const MSG_NO_OUT: u64 = POOL_C + 17800;

const MSG_RETRY: u64 = POOL_C + 17848;

/// A halfword CRC of the 1-wire chip's reply that means the reply is intact.
const CRC_GOOD: u16 = 0xb001;

/// String base in flash (the gp table's second entry) and the lines these routines print.
const POOL_C: u64 = 0xc000_0000_1fc6_dfe8;

#[inline(always)]
fn sx16(v: u16) -> u64 {
    v as i16 as i64 as u64
}

/// The text `n` past the first string pool.
#[inline(always)]
unsafe fn s1(n: u64) -> u64 {
    g!(-32744) + n
}

const GOT_POOL_B: i32 = -31000; // flash 0x65fe8, second string base

const GOT_ID_DESC: i32 = -30992; // flash 0x0671c, the node identity record layout

const GOT_MD_ID_WINDOW: i32 = -29736; // 0x9200_0000_01a0_00a8

const B_MARK_IP27: u64 = 21160;

const B_MARK_IP31: u64 = 21168;

const B_MARK_LASER: u64 = 21176;

const B_NIC_NA: u64 = 21184;

const B_FAMILY_0B: u64 = 21216;

const B_PAGE_A_NA: u64 = 21256;

const B_SERIAL: u64 = 21296;

const B_PART: u64 = 21320;

const B_PAGE_B_NA: u64 = 21336;

const B_WORD: u64 = 21376;

const B_REVISION: u64 = 21384;

const B_GROUP: u64 = 21400;

const B_PART_NAME: u64 = 21464;



// 0x05b54: doubleword NIC transfer, as 0x05bc8: store fn_5a908() | a1 << 10 | a2 << 2 to the register a0,
// poll it for bit 1, delay fn_5ad88(a3), return bit 0. SGI's 48-byte frame slots are kept (stale reads).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_05b54")]
#[unsafe(link_section = ".text.fn_05b54")]
pub unsafe extern "C" fn nic_transfer64(reg: u64, hi: u64, lo: u64, delay_us: u64) -> u64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -48",
        "sd $s7, 0($sp)",
        "sd $s0, 8($sp)",
        "move $s0, $a0", // the register
        "sd $s1, 32($sp)",
        "move $s1, $a1",
        "move $s7, $a2",
        "sd $s8, 24($sp)",
        "sd $ra, 16($sp)",
        "jal fn_5a908",
        "move $s8, $a3", // the delay
        "sll $v1, $s7, 2",
        "sll $at, $s1, 10",
        "or $at, $at, $v1",
        "or $at, $v0, $at",
        "sd $at, 0($s0)",
        "1:",
        "ld $s1, 0($s0)",
        "andi $a0, $s1, 2",
        "beqz $a0, 1b",
        "ld $s7, 0($sp)",
        "jal fn_5ad88",
        "move $a0, $s8",
        "ld $ra, 16($sp)",
        "ld $s0, 8($sp)",
        "ld $s8, 24($sp)",
        "andi $v0, $s1, 1",
        "ld $s1, 32($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 48",
        ".set pop",
    )
}

// ---- node-interface helpers ----

/// 0x05bc8: one transfer on a Bridge's number-in-a-can register at `reg`: write `(hi << 10) | (lo << 2)`,
/// poll until bit 1 (done) is set, wait `delay_us`, return bit 0 (the line's value) of the last read.
#[inline(never)]
#[unsafe(export_name = "rb_fn_05bc8")]
#[unsafe(link_section = ".text.fn_05bc8")]
pub unsafe extern "C" fn nic_transfer(reg: u64, hi: u64, lo: u64, delay_us: u64) -> u64 {
    unsafe {
        wr32(reg, ((hi << 10) | (lo << 2)) as u32);
        let status = loop {
            let s = rd32(reg);
            if s & 2 != 0 {
                break s;
            }
        };
        names::delay_usec(delay_us);
        let bit: u64;
        // A plain andi: the compiler's version adds a canonicalising shift SGI's code lacks.
        asm!("andi {b}, {s}, 1", b = out(reg) bit, s = in(reg) status, options(pure, nomem, nostack));
        bit
    }
}

/// 0x18ac8: send one bit through the bus operation (a 1 is a short low pulse, a 0 a long one).
#[inline(never)]
#[unsafe(export_name = "rb_fn_18ac8")]
#[unsafe(link_section = ".text.fn_18ac8")]
pub unsafe extern "C" fn nic_write_bit(nic: *const u8, bit: u64) -> i64 {
    let op: BusOp = core::mem::transmute(rd64(nic.add(BUS_OP) as u64));
    let ctx = rd64(nic.add(BUS_CTX) as u64);
    let one = bit != 0;
    op(ctx, if one { 6 } else { 80 }, if one { 110 } else { 30 }, 0)
}

/// 0x18b08: next device of the 1-wire ROM search. 0 found, 1 no more, 2 none on the bus, 4 reset
/// reply other than presence, negative from the bus.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18b08")]
#[unsafe(link_section = ".text.fn_18b08")]
pub unsafe extern "C" fn nic_search_next(nic: *mut u8) -> i64 {
    if ld32(nic, SRCH_DONE) != 0 {
        return 1;
    }
    let r = nic_reset(nic);
    if r < 0 {
        return r;
    }
    if r != 0 {
        return 4;
    }
    st32(nic, SRCH_LAST_ZERO, 0);
    st32(nic, SRCH_BIT_NUMBER, 1);
    let r = names::onewire_write_byte((nic as u64), 0xf0);
    if r < 0 {
        return r;
    }
    // The first slot read is kept in the frame across the second; nothing else outlives a call.
    let mut spill = MaybeUninit::<u64>::uninit();
    loop {
        let bit = nic_read_bit(nic);
        if bit < 0 {
            return bit;
        }
        wv(spill.as_mut_ptr(), bit as u64);
        let complement = nic_read_bit(nic);
        if complement < 0 {
            return complement;
        }
        let bit = rv(spill.as_ptr()) as i64;
        if (bit.wrapping_sub(1) | complement.wrapping_sub(1)) == 0 {
            return 2;
        }
        let dir: u8;
        if bit != 0 || complement != 0 {
            let n = ld32(nic, SRCH_BIT_NUMBER) as usize;
            st8(nic, n + SRCH_BITS, bit as u8);
            dir = ld8(nic, ld32(nic, SRCH_BIT_NUMBER) as usize + SRCH_BITS);
        } else {
            let last = ld32(nic, SRCH_LAST_DISCREPANCY);
            let n = ld32(nic, SRCH_BIT_NUMBER);
            if last == n {
                st8(nic, n as usize + SRCH_BITS, 1);
                dir = ld8(nic, ld32(nic, SRCH_BIT_NUMBER) as usize + SRCH_BITS);
            } else if last < n {
                st8(nic, n as usize + SRCH_BITS, 0);
                let m = ld32(nic, SRCH_BIT_NUMBER);
                st32(nic, SRCH_LAST_ZERO, m);
                dir = ld8(nic, m as usize + SRCH_BITS);
            } else {
                let mut d = ld8(nic, n as usize + SRCH_BITS);
                if d == 0 {
                    st32(nic, SRCH_LAST_ZERO, n);
                    d = ld8(nic, n as usize + SRCH_BITS);
                }
                dir = d;
            }
        }
        let r = nic_write_bit(nic, dir as u64);
        if r < 0 {
            return r;
        }
        let n = ld32(nic, SRCH_BIT_NUMBER);
        st32(nic, SRCH_BIT_NUMBER, n + 1);
        if n < 64 {
            continue;
        }
        let z = ld32(nic, SRCH_LAST_ZERO);
        st32(nic, SRCH_LAST_DISCREPANCY, z);
        if z == 0 {
            st32(nic, SRCH_DONE, 1);
        }
        return 0;
    }
}

/// 0x18cec: `(a, out)`: 0x3e054 of a scratch block, the slot gp-32712 and `a`, then clears the doubleword at `out` and has 0x3ded8 fill `out`+2; a positive callee answer is -123.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18cec")]
#[unsafe(link_section = ".text.fn_18cec")]
pub unsafe extern "C" fn read_id_block(a: u64, out: u64) -> i64 {
    let mut buf = MaybeUninit::<[u64; 12]>::uninit();
    let b = buf.as_mut_ptr() as u64;
    let r = unsafe { names::reader_init(b, g!(-32712), a) };
    if r != 0 {
        return if r > 0 { -123 } else { r };
    }
    unsafe { wr64(out, 0) };
    let r = unsafe { names::onewire_read_rom(b, out + 2, 0, 0) };
    if r != 0 {
        return if r > 0 { -123 } else { r };
    }
    0
}

/// 0x18d6c: `()`: reads the module NIC of the current node with 0x18cec and prints it, or the error text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18d6c")]
#[unsafe(link_section = ".text.fn_18d6c")]
pub unsafe extern "C" fn show_module_nic() -> u64 {
    unsafe {
        let mut v = MaybeUninit::<u64>::uninit();
        let r = names::read_id_block(names::get_f5(), v.as_mut_ptr() as u64);
        if r < 0 {
            return crate::console::err_line_piece(g!(-32720) + 9304, r as u64);
        }
        names::console_printf(s1(16472), rd64(v.as_mut_ptr() as u64))
    }
}

/// 0x1acec: read one slot from the 1-wire bus (the bus operation with the read timing).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1acec")]
#[unsafe(link_section = ".text.fn_1acec")]
pub unsafe extern "C" fn nic_read_bit(nic: *const u8) -> i64 {
    let op: BusOp = core::mem::transmute(rd64(nic.add(BUS_OP) as u64));
    op(rd64(nic.add(BUS_CTX) as u64), 6, 13, 100)
}

/// 0x1ad18: reset pulse and presence sample (the bus operation with the reset timing). 0 present.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ad18")]
#[unsafe(link_section = ".text.fn_1ad18")]
pub unsafe extern "C" fn nic_reset(nic: *const u8) -> i64 {
    let op: BusOp = core::mem::transmute(rd64(nic.add(BUS_OP) as u64));
    op(rd64(nic.add(BUS_CTX) as u64), 520, 65, 500)
}

/// 0x1ad44: reset, then select one part: Match ROM, family code, the six serial bytes from the last
/// to the first, and the CRC byte. 0 done, 4 no presence pulse, negative from the bus.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ad44")]
#[unsafe(link_section = ".text.fn_1ad44")]
pub unsafe extern "C" fn nic_match_rom(nic: *mut u8, family: *const u8, serial: *const u8, crc: *const u8) -> i64 {
    let r = nic_reset(nic);
    if r < 0 {
        return r;
    }
    if r != 0 {
        names::console_printf(msg!(MSG_NO_PRESENCE));
        return 4;
    }
    let mut r = names::onewire_write_byte((nic as u64), 0x55);
    if r < 0 {
        return r;
    }
    r = names::onewire_write_byte((nic as u64), rv(family) as u64);
    if r < 0 {
        return r;
    }
    let mut i = 6;
    while i > 0 {
        i -= 1;
        r = names::onewire_write_byte((nic as u64), rv(serial.add(i)) as u64);
        if r < 0 {
            return r;
        }
    }
    r = names::onewire_write_byte((nic as u64), rv(crc) as u64);
    if r < 0 {
        return r;
    }
    0
}

/// 0x1ae84: follow the redirection map from page `first`, match the part and read that page (a Read
/// Memory command, address, then 32 bytes with a CRC16 check). 0 ok, 3 bad CRC, 5 redirection loop.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ae84")]
#[unsafe(link_section = ".text.fn_1ae84")]
pub unsafe extern "C" fn nic_read_page(
    nic: *mut u8,
    family: *const u8,
    serial: *const u8,
    crc: *const u8,
    first: u64,
    map: *const u8,
    out: *mut u8,
) -> i64 {
    pad_frame!(2);
    let mut page = first;
    let mut link = rv(map.add(page as usize));
    if link != 0xff {
        let mut hops = 0u64;
        loop {
            page = (!link) as u64 & 0xff;
            if hops == 63 {
                names::console_printf(msg!(MSG_REDIRECT_LOOP));
                return 5;
            }
            link = rv(map.add(page as usize));
            hops += 1;
            if link == 0xff {
                break;
            }
        }
    }
    let r = nic_match_rom(nic, family, serial, crc);
    if r != 0 {
        return r;
    }
    let r = names::onewire_write_byte((nic as u64), 0xf0);
    if r < 0 {
        return r;
    }
    let addr = (page as u32) << 5;
    let r = names::onewire_write_byte((nic as u64), (addr & 0xff) as u64);
    if r < 0 {
        return r;
    }
    let r = names::onewire_write_byte((nic as u64), ((addr >> 8) & 0xff) as u64);
    if r < 0 {
        return r;
    }
    if rv(family) == 9 {
        let r = names::onewire_read_byte((nic as u64));
        if r < 0 {
            return r;
        }
    }
    let mut i = 0usize;
    loop {
        let r = names::onewire_read_byte((nic as u64));
        if r < 0 {
            return r;
        }
        i += 1;
        wv(out.add(i - 1), r as u8);
        if i == 32 {
            break;
        }
    }
    let mut crc16 = MaybeUninit::<u16>::uninit();
    let crc16 = crc16.as_mut_ptr();
    wv(crc16, 0);
    let mut i = 0usize;
    loop {
        names::onewire_crc16_step(rv(out.add(i)) as u64, (crc16 as u64));
        i += 1;
        if i == 32 {
            break;
        }
    }
    if rd16(crc16 as u64) == 0xb001 { 0 } else { 3 }
}

/// 0x1b180: describe the part on the bus as text appended to `out`. 0 ok, 6 no buffer, else the
/// status of the search (1..5) or a read failure.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b180")]
#[unsafe(link_section = ".text.fn_1b180")]
pub unsafe extern "C" fn nic_describe(nic: *mut u8, out: *mut u8) -> i64 {
    if out.is_null() {
        return 6;
    }
    let s0 = out.add(names::string_length((out as u64)) as usize);
    let mut frame = MaybeUninit::<[u8; 72]>::uninit();
    let fp = frame.as_mut_ptr() as u64;
    // Frame layout: ROM bytes 0-5, family 6, CRC 7, first page 8-39, second page 40-71. Each address is
    // rebuilt where used so the routine keeps few saved registers, as SGI's does.
    macro_rules! at {
        ($off:literal) => {
            (opaque(fp) + $off) as *mut u8
        };
    }
    loop {
        let status = names::onewire_read_rom(nic as u64, at!(0) as u64, at!(6) as u64, at!(7) as u64);
        if status != 0 {
            if status == 1 {
                return status;
            }
            names::copy_cstr((s0 as u64), msg!(status_text(status as u64)));
            return status;
        }
        let f = rv(at!(6)) as u64;
        // Family 9 or 11, written as a mask so no constant stays in a saved register.
        if (f ^ opaque(9)) & 0xfffd != 0 {
            continue;
        }
        let r = nic_read_pages(nic, at!(6), at!(0), at!(7), at!(8), at!(40));
        if r == 0 {
            if rv(at!(8)) != 1 {
                names::copy_cstr((s0 as u64), msg!(MSG_PAGE_A_UNAVAILABLE));
            } else {
                names::copy_cstr((s0 as u64), msg!(MSG_PART));
                crate::libc::append_text(s0, at!(19), 19);
                crate::libc::append_text(s0, at!(40), 6);
                names::strcat_bytes(s0, msg!(MSG_NAME));
                crate::libc::append_text(s0, at!(56), 14);
                names::strcat_bytes(s0, msg!(MSG_SERIAL));
                crate::libc::append_text(s0, at!(9), 10);
                names::strcat_bytes(s0, msg!(MSG_REVISION));
                crate::libc::append_text(s0, at!(46), 4);
                names::strcat_bytes(s0, msg!(MSG_GROUP));
                crate::libc::append_hex(s0, at!(50), 1);
                names::strcat_bytes(s0, msg!(MSG_CAPABILITY));
                crate::libc::append_hex(s0, at!(51), 4);
                names::strcat_bytes(s0, msg!(MSG_VARIETY));
                crate::libc::append_hex(s0, at!(55), 1);
            }
        } else if r < 0 {
            return r;
        } else {
            names::copy_cstr((s0 as u64), msg!(MSG_DATA_UNAVAILABLE));
        }
        names::strcat_bytes(s0, msg!(MSG_LASER));
        crate::libc::append_hex(s0, at!(0), 6);
        names::strcat_bytes(s0, msg!(MSG_SEMI));
        return 0;
    }
}

/// 0x1b7a4: `(arg, set)`: prints a router NIC: of the node `arg` names (0x32cbc) when `set`, else of node 0, through 0x216f8; failures print the error text of 0x24008.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b7a4")]
#[unsafe(link_section = ".text.ovf.fn_1b7a4")]
pub unsafe extern "C" fn router_nic_command(arg: u64, set: u64) -> u64 {
    unsafe {
        let n = if set != 0 { names::pop_word(arg) } else { 0 };
        let mut v = MaybeUninit::<u64>::uninit();
        let r = names::read_router_nic(n, v.as_mut_ptr() as u64);
        if r < 0 {
            let e = names::vector_error_text(r as u64);
            return names::console_printf(s1(15160), e);
        }
        names::console_printf(s1(7984), rd64(v.as_mut_ptr() as u64))
    }
}

/// 0x1b80c: read the part's two 32-byte data pages into `page_a` and `page_b`. A family 9 part has
/// no redirection map (all 0xff); any other reads eight 8-byte pages of it first.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1b80c")]
#[unsafe(link_section = ".text.fn_1b80c")]
pub unsafe extern "C" fn nic_read_pages(
    nic: *mut u8,
    family: *mut u8,
    serial: *mut u8,
    crc: *mut u8,
    page_a: *mut u8,
    page_b: *mut u8,
) -> i64 {
    pad_frame!(2);
    let mut map = MaybeUninit::<[u8; 64]>::uninit();
    let map = map.as_mut_ptr() as *mut u8;
    if rv(family) == 9 {
        let mut i = 0;
        while i < 64 {
            wv(map.add(i), 0xff);
            i += 1;
        }
        let r = nic_read_page(nic, family, serial, crc, 0, map, page_a);
        if r != 0 {
            return r;
        }
        return nic_read_page(nic, family, serial, crc, 1, map, page_b);
    }
    let r = nic_match_rom(nic, family, serial, crc);
    if r != 0 {
        return r;
    }
    let r = names::onewire_write_byte((nic as u64), 0xaa);
    if r < 0 {
        return r;
    }
    let r = names::onewire_write_byte((nic as u64), 0);
    if r < 0 {
        return r;
    }
    let r = names::onewire_write_byte((nic as u64), 1);
    if r < 0 {
        return r;
    }
    let mut data = MaybeUninit::<[u8; 10]>::uninit();
    let data = data.as_mut_ptr() as *mut u8;
    let mut crc16 = MaybeUninit::<u16>::uninit();
    let crc16 = crc16.as_mut_ptr();
    let mut page = 0u64;
    let mut dst = map;
    loop {
        let mut j = 0usize;
        loop {
            let r = names::onewire_read_byte((nic as u64));
            if r < 0 {
                return r;
            }
            j += 1;
            wv(data.add(j - 1), r as u8);
            if j == 10 {
                break;
            }
        }
        wv(crc16, 0);
        if page == 0 {
            names::onewire_crc16_step(0xaa, (crc16 as u64));
            names::onewire_crc16_step(0, (crc16 as u64));
            names::onewire_crc16_step(1, (crc16 as u64));
        }
        let mut k = 0usize;
        loop {
            names::onewire_crc16_step(rv(data.add(k)) as u64, (crc16 as u64));
            k += 1;
            if k == 10 {
                break;
            }
        }
        if rd16(crc16 as u64) != 0xb001 {
            names::console_printf(msg!(MSG_BAD_CRC16), page);
            return 3;
        }
        let mut k = 0usize;
        while k < 8 {
            wv(dst.add(k), rv(data.add(k)));
            k += 1;
        }
        page += 1;
        dst = dst.add(8);
        if page == 8 {
            break;
        }
    }
    let r = nic_read_page(nic, family, serial, crc, 0, map, page_a);
    if r != 0 {
        return r;
    }
    let r = nic_read_page(nic, family, serial, crc, 1, map, page_b);
    if r != 0 {
        return r;
    }
    0
}

/// 0x1badc: `(arg, set)`: prints a NIC (the `%y` text) read by 0x562cc for the node `arg` names (0x32cbc) when `set`, else the local one; a failure prints "Could not access NIC.".
#[inline(never)]
#[unsafe(export_name = "rb_fn_1badc")]
#[unsafe(link_section = ".text.fn_1badc")]
pub unsafe extern "C" fn nic_command(arg: u64, set: u64) -> u64 {
    unsafe {
        let node = if set != 0 { names::pop_word(arg) } else { names::node_number_5ac1c() };
        let mut v = MaybeUninit::<u64>::uninit();
        let r = names::read_module_ident(sx16(node as u16), 1, v.as_mut_ptr() as u64);
        if r < 0 {
            return names::console_printf(s1(15136));
        }
        names::console_printf(s1(7984), rd64(v.as_mut_ptr() as u64))
    }
}

/// 0x39f6c: the board-identity reader (`fn_3a980`) over SGI's access table at flash 0x5b54.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39f6c")]
#[unsafe(link_section = ".text.ovf.fn_39f6c")]
pub unsafe extern "C" fn read_identity_with_table(a: u64, b: u64) -> u64 {
    unsafe { core::hint::black_box(names::read_board_identity(crate::code_at!(0x5b54, names::nic_transfer64) as u64, a, b)) }
}

/// 0x3a980: `(table, a, out)`: clears the byte at `out`, starts a reader over `table`, then repeats the describe
/// step until it gives a nonzero answer; a negative start is returned as it is.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a980")]
#[unsafe(link_section = ".text.fn_3a980")]
pub unsafe extern "C" fn read_board_identity(table: u64, a: u64, out: u64) -> u64 {
    // The reader record sits at sp; its address is read from sp at each call, as a copy in a saved register would grow SGI's 112-byte frame.
    let mut reader = MaybeUninit::<[u64; 12]>::uninit();
    asm!("/* {0} */", in(reg) reader.as_mut_ptr(), options(nostack));
    macro_rules! reader_addr {
        () => {{
            let p: u64;
            asm!("daddiu {0}, $sp, 0", out(reg) p, options(nomem, nostack, preserves_flags));
            p
        }};
    }
    wr8(out, 0);
    let started = names::reader_init(reader_addr!(), table, a) as u64;
    if (started as i64) < 0 {
        return started;
    }
    loop {
        let r = names::nic_describe(reader_addr!(), out);
        if r != 0 {
            return r;
        }
    }
}

/// One step of the 1-wire CRC-16 over `byte`, updating the halfword at `crc`; the halfword is
/// stored three times as SGI's step stores it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3dd68")]
#[unsafe(link_section = ".text.fn_3dd68")]
pub unsafe extern "C" fn onewire_crc16_step(byte: u64, crc: u64) {
    unsafe {
        let c = rd16(crc) as u32;
        let idx = (byte as u32 ^ (c & 0xff)) & 0xff;
        let lo = rd32(CRC16_NIBBLES + 4 * (idx & 0xf) as u64);
        let hi = rd32(CRC16_NIBBLES + 4 * (idx >> 4) as u64);
        let mut v = c >> 8;
        wr16(crc, v as u16);
        if hi ^ lo != 0 {
            v ^= 0xc001;
            wr16(crc, v as u16);
        }
        wr16(crc, (v ^ (idx << 6) ^ (idx << 7)) as u16);
    }
}

/// Reads eight bits from a 1-wire port, least significant first; a negative bit read aborts.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ddf0")]
#[unsafe(link_section = ".text.fn_3ddf0")]
pub unsafe extern "C" fn onewire_read_byte(port: u64) -> i64 {
    unsafe {
        let mut acc: i64 = 0;
        let mut i = 0u32;
        while i != 8 {
            let bit = names::nic_read_bit(port);
            if bit < 0 {
                return bit;
            }
            acc |= ((bit as i32) << i) as i64;
            i += 1;
        }
        acc
    }
}

/// Writes the eight bits of `byte` to a 1-wire port, least significant first; stops at a
/// negative status.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3de5c")]
#[unsafe(link_section = ".text.fn_3de5c")]
pub unsafe extern "C" fn onewire_write_byte(port: u64, byte: u64) -> i64 {
    unsafe {
        let mut i = 0u32;
        while i != 8 {
            let r = names::nic_write_bit(port, (byte & (1u64 << i)) & 0xff);
            if r < 0 {
                return r;
            }
            i += 1;
        }
        0
    }
}

/// Reads a 1-wire ROM code through the port record and checks its CRC-8; stores the six serial
/// bytes (reversed), the family code and the CRC byte through the non-null pointers. Returns 0, the
/// reset failure, or 3 for a bad CRC.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ded8")]
#[unsafe(link_section = ".text.fn_3ded8")]
pub unsafe extern "C" fn onewire_read_rom(port: u64, serial: u64, family: u64, crc: u64) -> i64 {
    unsafe {
        let r = names::nic_search_next(port);
        if r != 0 {
            return r;
        }
        let mut rom = MaybeUninit::<[u8; 8]>::uninit();
        let rom_p = rom.as_mut_ptr() as *mut u8;
        let mut i = 0usize;
        while i != 8 {
            write_volatile(rom_p.add(i), 0);
            i += 1;
        }
        let mut n = 0u64;
        while n != 64 {
            let bit = read_volatile((port + 32 + n) as *const u8);
            let slot = rom_p.add((n >> 3) as usize);
            let b = read_volatile(slot);
            write_volatile(slot, (b >> 1) | (bit << 7));
            n += 1;
        }
        let mut c: u32 = 0;
        let mut k = 0usize;
        while k != 8 {
            c = byte_via_word(CRC8_TABLE + (read_volatile(rom_p.add(k)) as u32 ^ c) as u64) & 0xff;
            k += 1;
        }
        if c != 0 {
            return 3;
        }
        let rb = |i: usize| read_volatile(rom_p.add(i));
        let fam = rb(0);
        let crc_byte = rb(7);
        if serial != 0 {
            wr8(serial, rb(6));
            wr8(serial + 5, rb(1));
            let (s5, s4, s3, s2) = (rb(5), rb(4), rb(3), rb(2));
            wr8(serial + 4, s2);
            wr8(serial + 3, s3);
            wr8(serial + 2, s4);
            wr8(serial + 1, s5);
        }
        if family != 0 {
            wr8(family, fam);
        }
        if crc != 0 {
            wr8(crc, crc_byte);
        }
        0
    }
}

/// Fills a reader record: two counters cleared, then pointer and length; calls its start hook.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e054")]
#[unsafe(link_section = ".text.fn_3e054")]
pub unsafe extern "C" fn reader_init(st: u64, ptr: u64, len: u64) -> i64 {
    unsafe {
        wr32(st + 20, 0);
        wr32(st + 16, 0);
        wr64(st + 8, len);
        wr64(st, ptr);
        names::nic_reset(st)
    }
}

/// 0x3e07c: reads the 1-wire chip's 6-byte serial into `out`: probe, chip identifiers of a known family, command 0xf0, 14 bytes,
/// checks (first 141, second 10, CRC 0xb001 twice), else the next chip. Serial = bytes 11 down to 6.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e07c")]
#[unsafe(link_section = ".text.ovf.fn_3e07c")]
pub unsafe extern "C" fn read_serial(bus: u64, a: u64, out: u64) -> i64 {
    unsafe {
        let mut ctx = MaybeUninit::<[u64; 12]>::uninit();
        let mut reply = [0u8; 16];
        let mut id = [0u8; 8];
        let mut crc: u16 = 0;
        let c = ctx.as_mut_ptr() as u64;
        if out == 0 {
            names::console_printf(MSG_NO_BUFFER);
            return 6;
        }
        let r = names::reader_init(c, bus, a);
        if r != 0 {
            if r <= 0 {
                return r;
            }
            names::console_printf(MSG_BUS_A);
            names::console_printf(MSG_BUS_B);
            return 4;
        }
        loop {
            let r = names::onewire_read_rom(c, id.as_mut_ptr() as u64, id.as_mut_ptr().add(6) as u64, id.as_mut_ptr().add(7) as u64);
            if r != 0 {
                return r;
            }
            let family = core::ptr::read_volatile(id.as_ptr().add(6));
            let known = matches!(family, 4 | 6 | 8 | 9 | 10 | 12 | 137 | 145);
            if !known {
                continue;
            }
            let r = names::onewire_write_byte(c, 240);
            if r < 0 {
                return r;
            }
            let r = names::onewire_write_byte(c, 0);
            if r < 0 {
                return r;
            }
            let r = names::onewire_write_byte(c, 0);
            if r < 0 {
                return r;
            }
            let mut i = 0;
            while i < 14 {
                let r = names::onewire_read_byte(c);
                if r < 0 {
                    return r;
                }
                core::ptr::write_volatile(reply.as_mut_ptr().add(i), r as u8);
                i += 1;
            }
            crc = 0;
            let mut p = 0;
            while p < 13 {
                names::onewire_crc16_step(core::ptr::read_volatile(reply.as_ptr().add(p + 1)) as u64, &mut crc as *mut u16 as u64);
                p += 1;
            }
            if core::ptr::read_volatile(reply.as_ptr()) != 141 || rd16(&raw mut crc as u64) != CRC_GOOD || reply[1] != 10 {
                continue;
            }
            crc = 0;
            p = 0;
            while p < 13 {
                names::onewire_crc16_step(core::ptr::read_volatile(reply.as_ptr().add(p + 1)) as u64, &mut crc as *mut u16 as u64);
                p += 1;
            }
            if rd16(&raw mut crc as u64) != CRC_GOOD {
                continue;
            }
            let mut n = 0;
            while n < 6 {
                wr8(out + n, reply[11 - n as usize]);
                n += 1;
            }
            return 0;
        }
    }
}

/// 0x3e34c: writes 8 bytes at `out` from `serial + 0x003b1af409d513c2`, the bytes of that big-endian
/// value taken in the order 4, 3, 5, 2, 6, 1, 7, 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e34c")]
#[unsafe(link_section = ".text.fn_3e34c")]
pub unsafe extern "C" fn scramble_serial(serial: u64, out: u64) {
    unsafe {
        let v = serial.wrapping_add(0x003b_1af4_09d5_13c2).to_be_bytes();
        let put = |i: u64, b: u8| core::ptr::write_volatile((out + i) as *mut u8, b);
        put(0, v[4]);
        put(1, v[3]);
        put(2, v[5]);
        put(3, v[2]);
        put(4, v[6]);
        put(5, v[1]);
        put(6, v[7]);
        put(7, v[0]);
    }
}

/// 0x3e3d8: reads the node's identity chip (0x3e07c on the table at 0x05bc8) into the 6 bytes at `out`, up to twice;
/// gives the last answer. `*out_word` is first set to 0x200000 (a missing pointer prints a line).
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e3d8")]
#[unsafe(link_section = ".text.ovf.fn_3e3d8")]
pub unsafe extern "C" fn read_node_identity(a0: u64, word: u64, a2: u64) -> i64 {
    unsafe {
        if word != 0 {
            wr32(word, 0x20_0000);
        } else {
            names::console_printf(MSG_NO_OUT);
        }
        let mut tries = 0;
        loop {
            let r = names::read_serial(crate::code_at!(0x5bc8, names::nic_transfer) as u64, a0, a2);
            if r == 0 {
                return 0;
            }
            tries += 1;
            if tries == 2 {
                names::console_printf(MSG_RETRY, r as u64);
                return r;
            }
        }
    }
}

/// 0x41538: classifies the part-number string `s`, token by token. The prefixes at flash 0x70fe8
/// (16 bytes apart) are tried in SGI's order; one sets bit 7 of `*flags` and keeps the kind. `out`,
/// when given, receives the "Name" token. Returns a kind code (33 when unknown).
#[unsafe(export_name = "rb_fn_41538")]
#[unsafe(link_section = ".text.fn_41538")]
#[inline(never)]
pub unsafe extern "C" fn nic_part_kind(s: u64, flags: *mut u8, out: *mut u8) -> u64 {
    unsafe {
        let mut key = MaybeUninit::<[u8; 32]>::uninit();
        let mut tok = MaybeUninit::<[u8; 32]>::uninit();
        let key = key.as_mut_ptr() as *mut u8;
        let tok = tok.as_mut_ptr() as *mut u8;
        if !out.is_null() {
            names::copy_cstr((key as u64), FLASH_i + OPT_NAME);
            let mut name = MaybeUninit::<[u8; 32]>::uninit();
            names::find_keyed_field(s, (key as u64), name.as_mut_ptr() as *mut u8);
            names::copy_cstr((out as u64), name.as_ptr() as u64);
        }
        if s == 0 || *(s as *const u8) == 0 {
            return 33;
        }
        names::copy_cstr((key as u64), FLASH_i + OPT_PART);
        let mut rest = MaybeUninit::<[u8; 272]>::uninit();
        let mut p = s;
        let mut r: u64 = 0;
        let words = opaque_i(FLASH_i + OPT_WORDS);
        macro_rules! prefix {
            ($i:expr) => {
                (names::strncmp_words(tok as u64, words + $i * 16, 9) as u64) == 0
            };
        }
        loop {
            *tok = 0;
            p = names::find_keyed_field(p, (key as u64), tok);
            if prefix!(0) || prefix!(1) {
                r = 38;
            } else if prefix!(2) || prefix!(3) {
                r = 33;
            } else if prefix!(4) || prefix!(5) || prefix!(6) {
                r = 34;
            } else if prefix!(7) {
                r = 35;
            } else if prefix!(8) {
                r = 41;
            } else if prefix!(9) {
                r = 38;
            } else if prefix!(10) {
                r = 42;
            } else if prefix!(11) {
                *flags |= 0x80;
            } else if prefix!(12) || prefix!(13) || prefix!(14) || prefix!(15) || prefix!(16) || prefix!(17) {
                r = 33;
            } else if prefix!(18) {
                r = 39;
            } else if r == 0 {
                r = 33;
                if lw(FLASH_CONFIG_WORD) == 0 || names::widget_is_plain_if_enabled(names::node_number_5ac1c()) != 0 {
                    names::console_printf(FLASH_i + OPT_FMT_FOUND_NIC, tok as u64);
                    let n = names::node_number_5ac1c();
                    if names::env_lookup(n, FLASH_i + OPT_NONIC_BASEIO, rest.as_mut_ptr() as u64, 0, 0) < 0 {
                        r = 32;
                    } else {
                        names::console_printf(FLASH_i + OPT_FMT_NO_NICS);
                    }
                } else {
                    names::console_printf(FLASH_i + OPT_FMT_NO_NIC_PART, tok as u64);
                }
            }
            if p == 0 {
                return r;
            }
        }
    }
}

/// 0x49a20: reads a meta router's manufacturing NIC and prints it ("M ROUTER MFG NIC") or the vector read error. SGI's instructions: the rebuild
/// assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_49a20")]
#[unsafe(link_section = ".text.fn_49a20")]
pub unsafe extern "C" fn read_meta_router_nic(blk: u64, a1: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-592",
        "sd $16,584($29)",
        "sd $17,536($29)",
        "sd $19,568($29)",
        "sd $31,544($29)",
        "sb $0,0($29)",
        "lw $8,8($4)",
        "sd $20,576($29)",
        "or $20,$4,$0",
        "sd $21,552($29)",
        "or $21,$5,$0",
        "sd $18,560($29)",
        "blez $8,L49a20_49b34",
        "or $18,$0,$0",
        "addiu $19,$0,2",
        "lui $1,0xc000",
        "lui $2,0x1fc6",
        "daddiu $1,$1,0",
        "daddiu $2,$2,-8216",
        "dsll32 $1,$1,0x0",
        "daddiu $17,$4,32",
        "dadd $1,$1,$2",
        "or $16,$4,$0",
        "daddiu $1,$1,3280",
        "sd $1,528($29)",
        "dsll $2,$8,0x9",
        "daddu $2,$20,$2",
        "L49a20_49a8c:",
        "beq $0,$0,L49a20_49aac",
        "lbu $4,32($16)",
        "L49a20_49a94:",
        "daddiu $16,$16,512",
        "sltu $3,$16,$2",
        "daddiu $17,$17,512",
        "beq $3,$0,L49a20_49b34",
        "addiu $18,$18,1",
        "lbu $4,32($16)",
        "L49a20_49aac:",
        "bne $19,$4,L49a20_49a94",
        "sll $0,$0,0x0",
        "lbu $5,161($16)",
        "bne $21,$5,L49a20_49a94",
        "or $4,$20,$0",
        "or $5,$17,$0",
        "jal fn_3c248",
        "addiu $6,$0,1",
        "beq $2,$0,L49a20_49b14",
        "or $4,$18,$0",
        "jal fn_3ac48",
        "daddiu $5,$29,0",
        "ld $4,528($29)",
        "jal fn_569cc",
        "daddiu $5,$29,0",
        "ld $5,40($16)",
        "daddiu $7,$29,520",
        "daddiu $6,$29,512",
        "sd $0,520($29)",
        "or $4,$20,$0",
        "or $8,$21,$0",
        "sd $0,512($29)",
        "jal fn_3ae4c",
        "or $9,$0,$0",
        "beq $2,$0,L49a20_49b58",
        "ld $2,512($29)",
        "L49a20_49b14:",
        "lw $8,8($20)",
        "L49a20_49b18:",
        "addiu $18,$18,1",
        "daddiu $17,$17,512",
        "slt $6,$18,$8",
        "daddiu $16,$16,512",
        "dsll $2,$8,0x9",
        "bne $6,$0,L49a20_49a8c",
        "daddu $2,$20,$2",
        "L49a20_49b34:",
        "ld $16,584($29)",
        "ld $17,536($29)",
        "ld $18,560($29)",
        "ld $31,544($29)",
        "ld $19,568($29)",
        "ld $20,576($29)",
        "ld $21,552($29)",
        "jr $31",
        "daddiu $29,$29,592",
        "L49a20_49b58:",
        "beq $2,$0,L49a20_49b14",
        "ld $8,520($29)",
        "lh $7,32($2)",
        "daddiu $4,$29,0",
        "jal fn_54e20",
        "sh $7,34($8)",
        "ld $4,512($29)",
        "sll $5,$2,0x0",
        "jal fn_40510",
        "lh $4,32($4)",
        "ld $5,520($29)",
        "beq $2,$0,L49a20_49b14",
        "sw $2,128($5)",
        "ld $7,512($29)",
        "lh $7,32($7)",
        "daddiu $5,$29,0",
        "addiu $4,$0,-53",
        "addiu $6,$0,-1",
        "dsll32 $7,$7,0x0",
        "dsrl $6,$6,0x18",
        "daddu $7,$2,$7",
        "dsll32 $4,$4,0x19",
        "and $6,$6,$7",
        "jal fn_4cf50",
        "or $4,$4,$6",
        "beq $0,$0,L49a20_49b18",
        "lw $8,8($20)",
        ".set pop",
    )
}

/// 0x49bc4: "Reading module NIC": the midplane board's NIC, serial and module ID, with the barrier-sync and missing-component warnings. SGI's
/// instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_49bc4")]
#[unsafe(link_section = ".text.fn_49bc4")]
pub unsafe extern "C" fn read_module_nic() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-1120",
        "sd $31,1064($29)",
        "jal fn_04010",
        "sll $0,$0,0x0",
        "or $4,$2,$0",
        "jal fn_46dc0",
        "sd $16,1104($29)",
        "sd $21,1112($29)",
        "or $16,$2,$0",
        "jal fn_5ac1c",
        "sd $19,1096($29)",
        "lui $8,0xa800",
        "lui $9,0x1b0",
        "dsll32 $8,$8,0x0",
        "dsll32 $21,$2,0x0",
        "or $8,$8,$9",
        "or $21,$8,$21",
        "lw $24,24($21)",
        "dsll $24,$24,0x9",
        "daddu $21,$21,$24",
        "lh $21,34($21)",
        "dsll32 $19,$21,0x0",
        "or $8,$8,$19",
        "lw $10,8($8)",
        "sd $17,1088($29)",
        "sd $20,1080($29)",
        "sd $18,1072($29)",
        "blez $10,L49bc4_49cc0",
        "or $9,$0,$0",
        "or $20,$0,$0",
        "lui $4,0x8000",
        "lui $12,0x1",
        "addiu $11,$0,1",
        "beq $0,$0,L49bc4_49c58",
        "addiu $17,$0,1024",
        "L49bc4_49c50:",
        "beq $13,$0,L49bc4_49cc8",
        "daddiu $8,$8,512",
        "L49bc4_49c58:",
        "addiu $9,$9,1",
        "lbu $14,32($8)",
        "bne $11,$14,L49bc4_49c50",
        "slt $13,$9,$10",
        "lbu $15,44($8)",
        "bne $16,$15,L49bc4_49c50",
        "sll $0,$0,0x0",
        "lbu $24,43($8)",
        "beq $11,$24,L49bc4_49ca8",
        "sll $0,$0,0x0",
        "lh $2,34($8)",
        "L49bc4_49c84:",
        "slt $25,$2,$17",
        "beq $25,$0,L49bc4_49c50",
        "sll $0,$0,0x0",
        "lw $31,36($8)",
        "and $31,$12,$31",
        "bne $31,$0,L49bc4_49c50",
        "sll $0,$0,0x0",
        "beq $0,$0,L49bc4_49c50",
        "or $17,$2,$0",
        "L49bc4_49ca8:",
        "lw $1,36($8)",
        "and $1,$4,$1",
        "beq $1,$0,L49bc4_49fdc",
        "addiu $20,$0,1",
        "beq $0,$0,L49bc4_49c84",
        "lh $2,34($8)",
        "L49bc4_49cc0:",
        "or $20,$0,$0",
        "addiu $17,$0,1024",
        "L49bc4_49cc8:",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "bne $2,$17,L49bc4_49e5c",
        "addiu $18,$0,-53",
        "dsll32 $18,$18,0x19",
        "daddu $2,$18,$19",
        "ori $16,$2,0x2000",
        "addiu $17,$0,-1",
        "ld $3,72($16)",
        "dsrl $17,$17,0x18",
        "and $3,$3,$17",
        "sd $2,1056($29)",
        "or $2,$2,$3",
        "lw $2,20($2)",
        "beq $2,$0,L49bc4_49ed4",
        "daddu $4,$2,$19",
        "and $4,$17,$4",
        "or $4,$18,$4",
        "L49bc4_49d10:",
        "jal fn_45884",
        "addiu $5,$0,65",
        "beq $2,$0,L49bc4_49ee4",
        "lui $4,0xc000",
        "lbu $5,23($2)",
        "dsll $5,$5,0x2",
        "dsrl32 $6,$2,0x0",
        "daddu $5,$2,$5",
        "andi $6,$6,0xff",
        "lw $5,36($5)",
        "dsll32 $6,$6,0x0",
        "daddu $5,$5,$6",
        "and $5,$17,$5",
        "or $5,$18,$5",
        "sd $16,1040($29)",
        "beq $5,$0,L49bc4_49f0c",
        "sd $5,1048($29)",
        "lui $16,0xc000",
        "daddiu $16,$16,0",
        "lui $24,0x1fc6",
        "dsll32 $16,$16,0x0",
        "daddiu $24,$24,-8216",
        "dadd $16,$16,$24",
        "jal fn_57844",
        "daddiu $4,$16,9264",
        "jal fn_04010",
        "sll $0,$0,0x0",
        "or $4,$2,$0",
        "addiu $6,$0,1",
        "jal fn_3ac20",
        "daddiu $5,$29,0",
        "bltz $2,L49bc4_49fb8",
        "ld $3,1040($29)",
        "ld $3,72($3)",
        "ld $2,1056($29)",
        "and $3,$3,$17",
        "or $2,$2,$3",
        "lw $2,20($2)",
        "beq $2,$0,L49bc4_49edc",
        "daddu $4,$2,$19",
        "and $4,$17,$4",
        "or $4,$18,$4",
        "L49bc4_49db8:",
        "jal fn_45884",
        "addiu $5,$0,17",
        "beq $2,$0,L49bc4_49f38",
        "daddiu $4,$16,9152",
        "beq $20,$0,L49bc4_49f48",
        "L49bc4_49dcc:",
        "daddiu $5,$16,9376",
        "L49bc4_49dd0:",
        "jal fn_41e5c",
        "daddiu $4,$29,0",
        "bne $2,$0,L49bc4_49e64",
        "or $4,$2,$0",
        "daddiu $5,$16,9400",
        "L49bc4_49de4:",
        "jal fn_41e5c",
        "daddiu $4,$29,0",
        "beq $2,$0,L49bc4_49e28",
        "or $5,$2,$0",
        "lbu $6,0($2)",
        "addiu $8,$0,59",
        "beq $8,$6,L49bc4_49e10",
        "sll $0,$0,0x0",
        "L49bc4_49e04:",
        "lbu $7,-1($5)",
        "bne $8,$7,L49bc4_49e04",
        "daddiu $5,$5,-1",
        "L49bc4_49e10:",
        "jal fn_3a9d8",
        "daddiu $4,$5,-3",
        "sll $17,$2,0x0",
        "slti $8,$17,9",
        "beq $0,$0,L49bc4_49e2c",
        "movn $17,$0,$8",
        "L49bc4_49e28:",
        "or $17,$0,$0",
        "L49bc4_49e2c:",
        "jal fn_57844",
        "daddiu $4,$16,2392",
        "or $2,$17,$0",
        "L49bc4_49e38:",
        "ld $21,1112($29)",
        "ld $16,1104($29)",
        "ld $19,1096($29)",
        "ld $31,1064($29)",
        "ld $17,1088($29)",
        "ld $20,1080($29)",
        "ld $18,1072($29)",
        "jr $31",
        "daddiu $29,$29,1120",
        "L49bc4_49e5c:",
        "beq $0,$0,L49bc4_49e38",
        "or $2,$0,$0",
        "L49bc4_49e64:",
        "jal fn_41e5c",
        "daddiu $5,$16,9392",
        "lbu $9,7($2)",
        "addiu $8,$0,59",
        "beq $8,$9,L49bc4_49fd4",
        "or $4,$0,$0",
        "daddiu $11,$29,1024",
        "daddiu $10,$11,10",
        "beq $0,$0,L49bc4_49ff4",
        "or $5,$11,$0",
        "L49bc4_49e8c:",
        "lbu $9,7($2)",
        "daddiu $2,$2,1",
        "daddiu $5,$5,1",
        "beq $8,$9,L49bc4_49eac",
        "slt $12,$5,$10",
        "addiu $4,$4,1",
        "L49bc4_49ea4:",
        "bne $12,$0,L49bc4_49e8c",
        "sb $9,-1($5)",
        "L49bc4_49eac:",
        "slti $13,$4,10",
        "beq $13,$0,L49bc4_49ebc",
        "L49bc4_49eb4:",
        "daddu $14,$4,$11",
        "sb $0,0($14)",
        "L49bc4_49ebc:",
        "ld $5,1048($29)",
        "daddiu $4,$29,1024",
        "jal fn_41df4",
        "daddiu $5,$5,56",
        "beq $0,$0,L49bc4_49de4",
        "daddiu $5,$16,9400",
        "L49bc4_49ed4:",
        "beq $0,$0,L49bc4_49d10",
        "or $4,$0,$0",
        "L49bc4_49edc:",
        "beq $0,$0,L49bc4_49db8",
        "or $4,$0,$0",
        "L49bc4_49ee4:",
        "lui $5,0x1fc6",
        "daddiu $4,$4,0",
        "daddiu $5,$5,-8216",
        "dsll32 $4,$4,0x0",
        "dadd $4,$4,$5",
        "or $5,$21,$0",
        "jal fn_57844",
        "daddiu $4,$4,9152",
        "beq $0,$0,L49bc4_49e38",
        "or $2,$0,$0",
        "L49bc4_49f0c:",
        "lui $4,0xc000",
        "lui $5,0x1fc6",
        "daddiu $4,$4,0",
        "daddiu $5,$5,-8216",
        "dsll32 $4,$4,0x0",
        "dadd $4,$4,$5",
        "or $5,$21,$0",
        "jal fn_57844",
        "daddiu $4,$4,9192",
        "beq $0,$0,L49bc4_49e38",
        "or $2,$0,$0",
        "L49bc4_49f38:",
        "jal fn_57844",
        "or $5,$21,$0",
        "beq $0,$0,L49bc4_49e38",
        "or $2,$0,$0",
        "L49bc4_49f48:",
        "or $4,$2,$0",
        "or $5,$0,$0",
        "jal fn_474a8",
        "addiu $6,$0,2",
        "beq $2,$0,L49bc4_49dcc",
        "or $20,$2,$0",
        "lw $2,80($2)",
        "beq $2,$0,L49bc4_49fe4",
        "daddiu $4,$16,9336",
        "daddu $5,$2,$19",
        "daddiu $4,$29,0",
        "and $5,$17,$5",
        "jal fn_3aaf0",
        "or $5,$18,$5",
        "L49bc4_49f80:",
        "jal fn_54e20",
        "daddiu $4,$29,0",
        "or $4,$21,$0",
        "jal fn_40510",
        "sll $5,$2,0x0",
        "beq $2,$0,L49bc4_49dcc",
        "sw $2,80($20)",
        "daddu $4,$2,$19",
        "daddiu $5,$29,0",
        "and $4,$17,$4",
        "jal fn_4cf50",
        "or $4,$18,$4",
        "beq $0,$0,L49bc4_49dd0",
        "daddiu $5,$16,9376",
        "L49bc4_49fb8:",
        "jal fn_3ab30",
        "or $4,$2,$0",
        "or $5,$2,$0",
        "jal fn_57844",
        "daddiu $4,$16,9304",
        "beq $0,$0,L49bc4_49e38",
        "or $2,$0,$0",
        "L49bc4_49fd4:",
        "beq $0,$0,L49bc4_49eb4",
        "daddiu $11,$29,1024",
        "L49bc4_49fdc:",
        "beq $0,$0,L49bc4_49e38",
        "or $2,$0,$0",
        "L49bc4_49fe4:",
        "jal fn_57844",
        "or $5,$21,$0",
        "beq $0,$0,L49bc4_49f80",
        "sll $0,$0,0x0",
        "L49bc4_49ff4:",
        "daddiu $5,$5,1",
        "daddiu $2,$2,1",
        "slt $12,$5,$10",
        "beq $0,$0,L49bc4_49ea4",
        "addiu $4,$4,1",
        ".set pop",
    )
}

/// 0x4a008: reads each router's manufacturing NIC and prints it ("ROUTER MFG NIC") or the vector read error. SGI's instructions: the rebuild assembles to
/// SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4a008")]
#[unsafe(link_section = ".text.fn_4a008")]
pub unsafe extern "C" fn read_router_nics() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-592",
        "sd $31,560($29)",
        "jal fn_5ac1c",
        "sd $16,568($29)",
        "lui $11,0xa800",
        "sb $0,16($29)",
        "lui $12,0x1b0",
        "dsll32 $11,$11,0x0",
        "sd $0,8($29)",
        "dsll32 $10,$2,0x0",
        "or $11,$11,$12",
        "sd $0,0($29)",
        "or $10,$10,$11",
        "lw $7,8($10)",
        "or $4,$0,$0",
        "addiu $16,$0,-1",
        "addiu $15,$0,2",
        "addiu $8,$0,1",
        "sd $17,576($29)",
        "blez $7,L4a008_4a074",
        "or $2,$10,$0",
        "L4a008_4a05c:",
        "addiu $4,$4,1",
        "lbu $12,32($2)",
        "beq $8,$12,L4a008_4a088",
        "slt $13,$4,$7",
        "bne $13,$0,L4a008_4a05c",
        "daddiu $2,$2,512",
        "L4a008_4a074:",
        "ld $31,560($29)",
        "L4a008_4a078:",
        "ld $17,576($29)",
        "ld $16,568($29)",
        "jr $31",
        "daddiu $29,$29,592",
        "L4a008_4a088:",
        "addiu $9,$0,1",
        "lh $4,48($2)",
        "addiu $12,$0,-1",
        "beq $4,$16,L4a008_4a074",
        "dsll $11,$4,0x9",
        "daddu $11,$10,$11",
        "lbu $14,32($11)",
        "daddiu $13,$11,128",
        "daddiu $17,$11,32",
        "bne $14,$15,L4a008_4a074",
        "or $7,$17,$0",
        "beq $0,$0,L4a008_4a0c8",
        "lh $11,32($7)",
        "L4a008_4a0bc:",
        "beq $7,$13,L4a008_4a0f8",
        "addiu $9,$9,1",
        "lh $11,32($7)",
        "L4a008_4a0c8:",
        "slt $15,$12,$9",
        "daddiu $7,$7,16",
        "dsll $14,$11,0x9",
        "beq $11,$16,L4a008_4a0bc",
        "daddu $14,$10,$14",
        "lbu $14,32($14)",
        "bne $8,$14,L4a008_4a0bc",
        "sll $0,$0,0x0",
        "beq $15,$0,L4a008_4a0bc",
        "sll $0,$0,0x0",
        "beq $0,$0,L4a008_4a0bc",
        "or $12,$9,$0",
        "L4a008_4a0f8:",
        "beq $12,$16,L4a008_4a078",
        "ld $31,560($29)",
        "lbu $24,50($2)",
        "bne $12,$24,L4a008_4a078",
        "ld $31,560($29)",
        "beq $4,$16,L4a008_4a078",
        "ld $31,560($29)",
        "jal fn_3ac48",
        "daddiu $5,$29,16",
        "lui $4,0xc000",
        "lui $6,0x1fc6",
        "daddiu $4,$4,0",
        "daddiu $6,$6,-8216",
        "dsll32 $4,$4,0x0",
        "daddiu $5,$29,16",
        "dadd $4,$4,$6",
        "jal fn_569cc",
        "daddiu $4,$4,3256",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "or $4,$2,$0",
        "daddiu $7,$29,0",
        "daddiu $6,$29,528",
        "jal fn_3ba14",
        "ld $5,8($17)",
        "bne $2,$0,L4a008_4a078",
        "ld $31,560($29)",
        "ld $6,528($29)",
        "ld $5,0($29)",
        "beq $5,$0,L4a008_4a078",
        "ld $31,560($29)",
        "lbu $6,9($6)",
        "andi $6,$6,0x4",
        "beq $6,$0,L4a008_4a290",
        "sd $17,544($29)",
        "L4a008_4a184:",
        "beq $0,$0,L4a008_4a1c8",
        "or $17,$0,$0",
        "L4a008_4a18c:",
        "ld $7,552($29)",
        "lh $7,32($7)",
        "daddiu $5,$29,16",
        "addiu $4,$0,-53",
        "addiu $6,$0,-1",
        "dsll32 $7,$7,0x0",
        "dsrl $6,$6,0x18",
        "daddu $7,$2,$7",
        "dsll32 $4,$4,0x19",
        "and $6,$6,$7",
        "jal fn_4cf50",
        "or $4,$4,$6",
        "L4a008_4a1bc:",
        "daddiu $17,$17,8",
        "L4a008_4a1c0:",
        "addiu $8,$0,48",
        "beq $8,$17,L4a008_4a288",
        "L4a008_4a1c8:",
        "ld $9,0($29)",
        "daddu $9,$9,$17",
        "lh $9,80($9)",
        "beq $9,$16,L4a008_4a1bc",
        "sll $0,$0,0x0",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "ld $4,0($29)",
        "daddu $4,$4,$17",
        "lh $7,80($4)",
        "addiu $6,$0,-53",
        "addiu $8,$0,-1",
        "beq $2,$7,L4a008_4a1bc",
        "dsll32 $10,$7,0x0",
        "addiu $5,$0,17",
        "lw $9,84($4)",
        "dsrl $8,$8,0x18",
        "daddu $9,$9,$10",
        "dsll32 $6,$6,0x19",
        "and $8,$8,$9",
        "or $6,$6,$8",
        "sd $6,552($29)",
        "lbu $6,5($6)",
        "bne $5,$6,L4a008_4a1bc",
        "ld $5,544($29)",
        "ld $4,552($29)",
        "daddiu $7,$29,8",
        "ld $5,8($5)",
        "daddiu $6,$29,536",
        "jal fn_3ba14",
        "lh $4,32($4)",
        "bne $2,$0,L4a008_4a1bc",
        "ld $2,8($29)",
        "beq $2,$0,L4a008_4a1bc",
        "ld $6,552($29)",
        "lh $6,32($6)",
        "daddiu $4,$29,16",
        "jal fn_54e20",
        "sh $6,34($2)",
        "ld $4,552($29)",
        "sll $5,$2,0x0",
        "jal fn_40510",
        "lh $4,32($4)",
        "ld $5,8($29)",
        "bne $2,$0,L4a008_4a18c",
        "sw $2,128($5)",
        "beq $0,$0,L4a008_4a1c0",
        "daddiu $17,$17,8",
        "L4a008_4a288:",
        "beq $0,$0,L4a008_4a078",
        "ld $31,560($29)",
        "L4a008_4a290:",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "ld $6,0($29)",
        "jal fn_5ac1c",
        "sh $2,34($6)",
        "or $17,$2,$0",
        "jal fn_54e20",
        "daddiu $4,$29,16",
        "or $4,$17,$0",
        "jal fn_40510",
        "sll $5,$2,0x0",
        "ld $7,0($29)",
        "beq $2,$0,L4a008_4a184",
        "sw $2,128($7)",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "ld $7,0($29)",
        "daddiu $5,$29,16",
        "addiu $4,$0,-53",
        "lw $7,128($7)",
        "dsll32 $8,$2,0x0",
        "addiu $6,$0,-1",
        "dsrl $6,$6,0x18",
        "daddu $7,$7,$8",
        "dsll32 $4,$4,0x19",
        "and $6,$6,$7",
        "jal fn_4cf50",
        "or $4,$4,$6",
        "beq $0,$0,L4a008_4a184",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x562cc: reads and, with `detail`, prints the node's board identity record; `*out` gets the Laser
/// number or -1. Returns 0, or -1 when no board marker is found or a read or parse fails.
#[unsafe(export_name = "rb_fn_562cc")]
#[unsafe(link_section = ".text.ovf.fn_562cc")]
#[inline(never)]
pub unsafe extern "C" fn read_module_ident(nasid: u64, detail: u64, out: u64) -> i64 {
    // Frame offsets: the controller's text at 0, then the parsed record, its three bytes, two pages, a scratch string.
    const REC: u64 = 1024;
    const REC_A: u64 = 1120;
    const REC_B: u64 = 1121;
    const REC_C: u64 = 1122;
    const PAGE_A: u64 = 1128;
    const PAGE_B: u64 = 1160;
    const TEXT: u64 = 1192;
    const ID_ADDR: u64 = 1256;
    const DETAIL: u64 = 1264;
    unsafe {
        let mut f = MaybeUninit::<[u64; 159]>::uninit();
        asm!("/* {0} */", in(reg) f.as_mut_ptr(), options(nostack));
        let mut result: i64 = 0;
        wr64(sp_at!(DETAIL), detail);
        wr8(sp_at!(0), 0);
        names::lock_bit(18);
        wr64(sp_at!(ID_ADDR), (nasid << 32).wrapping_add(got!(GOT_MD_ID_WINDOW)));
        names::read_identity_with_table(rd64(sp_at!(ID_ADDR)), sp_at!(0));
        let pool = got!(GOT_POOL_B);
        let mut marker = names::find_text(sp_at!(0), pool + B_MARK_IP27);
        if marker == 0 {
            marker = names::find_text(sp_at!(0), pool + B_MARK_IP31);
        }
        'end: {
            if marker == 0 {
                wr64(out, !0);
                result = -1;
                break 'end;
            }
            let laser = names::find_text(marker, got!(GOT_POOL_B) + B_MARK_LASER);
            if laser != 0 {
                wr64(out, names::strtoul(laser + 6, 0, 16));
            }
            if rd64(sp_at!(DETAIL)) == 0 {
                break 'end;
            }
            result = -1;
            if names::reader_init(sp_at!(REC), got!(GOT_ID_DESC), rd64(sp_at!(ID_ADDR))) != 0 {
                break 'end;
            }
            wr64(out, 0);
            if names::onewire_read_rom(sp_at!(REC), out + 2, sp_at!(REC_A), sp_at!(REC_B)) != 0 {
                wr64(out, !0);
                break 'end;
            }
            if names::nic_read_pages(sp_at!(REC), sp_at!(REC_A), sp_at!(REC_C), sp_at!(REC_B), sp_at!(PAGE_A), sp_at!(PAGE_B)) != 0 {
                names::console_printf(got!(GOT_POOL_B) + B_NIC_NA);
                result = 0;
                break 'end;
            }
            names::console_printf(got!(GOT_POOL_B) + B_FAMILY_0B);
            let kind = rd8(sp_at!(PAGE_A)) as u64;
            if kind == 1 {
                names::move_bytes(sp_at!(TEXT), sp_at!(PAGE_A + 1), 10);
                wr8(sp_at!(TEXT + 10), 0);
                names::console_printf(got!(GOT_POOL_B) + B_SERIAL, sp_at!(TEXT));
                names::move_bytes(sp_at!(TEXT), sp_at!(PAGE_A + 11), 19);
                wr8(sp_at!(TEXT + 19), 0);
                names::console_printf(got!(GOT_POOL_B) + B_PART, sp_at!(TEXT));
            } else {
                names::console_printf(got!(GOT_POOL_B) + B_PAGE_A_NA, kind, 10);
            }
            let kind = rd8(sp_at!(PAGE_B)) as u64;
            if kind == 32 {
                names::move_bytes(sp_at!(TEXT), sp_at!(PAGE_B), 6);
                wr8(sp_at!(TEXT + 6), 0);
                names::console_printf(got!(GOT_POOL_B) + B_WORD, sp_at!(TEXT));
                names::move_bytes(sp_at!(TEXT), sp_at!(PAGE_B + 6), 6);
                wr8(sp_at!(TEXT + 6), 0);
                names::console_printf(got!(GOT_POOL_B) + B_REVISION, sp_at!(TEXT));
                let b = |o: u64| rd8(sp_at!(PAGE_B) + o) as u64;
                names::console_printf(got!(GOT_POOL_B) + B_GROUP, b(10), b(11), b(12), b(13), b(14), b(15));
                names::move_bytes(sp_at!(TEXT), sp_at!(PAGE_B + 16), 14);
                wr8(sp_at!(TEXT + 14), 0);
                names::console_printf(got!(GOT_POOL_B) + B_PART_NAME, sp_at!(TEXT));
            } else {
                names::console_printf(got!(GOT_POOL_B) + B_PAGE_B_NA, kind, 32);
            }
            result = 0;
        }
        names::clear_perf_cnt0_bit(18);
        result
    }
}

/// 0x582e8: read the 16 bytes at 0x700..0x70f of the node's ID device (the bus device at 0x50 plus the
/// address's bits 10:8) into `out`, one transfer per byte under the 5,000,000-tick bus lock.
#[inline(never)]
#[unsafe(export_name = "rb_fn_582e8")]
#[unsafe(link_section = ".text.ovf.fn_582e8")]
pub unsafe extern "C" fn read_module_id_bytes(ctx: u64, out: u64) {
    // Frame offsets: the address byte, two out parameters of the transfer, the data byte, then this
    // function's own state. The transfer's three stack arguments sit below, at 0..24.
    const ADDR: u64 = 32;
    const OUT4: u64 = 48;
    const DATA: u64 = 56;
    const OUT7: u64 = 72;
    const CTX: u64 = 80;
    const OUT: u64 = 88;
    const A: u64 = 96;
    // How many failed reads the whole record may repeat.
    let mut more_tries = 64;
    unsafe {
        sgi_frame!(128);
        wr64(fb!() + CTX, ctx);
        wr64(fb!() + OUT, out);
        wr64(fb!() + A, 0x700);
        while rd64(fb!() + A) != 0x710 {
            wr8(fb!() + ADDR, rd64(fb!() + A) as u8);
            names::acquire_lock(15, imm!(5_000_000));
            // Three stack arguments (an int at +4, a long at +8, an int at +20), written as SGI does. A little-endian
            // callee reads whole slots at +0, +8 and +16, in the CPU's order.
            #[cfg(target_endian = "big")]
            {
                wr32(fb!() + 20, 0);
                wr64(fb!() + 8, imm!(1_000_000));
                wr32(fb!() + 4, imm!(-1) as u32);
            }
            #[cfg(target_endian = "little")]
            {
                core::ptr::write_volatile((fb!() + 16) as *mut u64, 0);
                core::ptr::write_volatile((fb!() + 8) as *mut u64, imm!(1_000_000));
                core::ptr::write_volatile(fb!() as *mut u64, imm!(-1));
            }
            let result = names::i2c_transfer(
                rd64(fb!() + CTX),
                (rd64(fb!() + A) >> 8 & 7 | 0x50) & 0xff,
                fb!() + ADDR,
                1,
                fb!() + OUT4,
                fb!() + DATA,
                1,
                fb!() + OUT7,
            );
            names::clear_perf_cnt0_bit(15);
            // SGI stores the previous byte again here, which can set the switch that skips the I/O scan.
            if result < 0 && more_tries > 0 {
                more_tries -= 1;
                continue;
            }
            wr8(rd64(fb!() + OUT) + (rd64(fb!() + A) - 0x700), rd8(fb!() + DATA));
            wr64(fb!() + A, rd64(fb!() + A) + 1);
        }
        sgi_frame_end!(128);
    }
}

/// 0x216f8: `(node, out)`: reads the 1-wire part on the router at `node` into `out` (two bytes of header,
/// then the six serial bytes) and stamps `out` with the time when the read failed or left it empty.
#[inline(never)]
#[unsafe(export_name = "rb_fn_216f8")]
#[unsafe(link_section = ".text.ovf.fn_216f8")]
pub unsafe extern "C" fn read_router_nic_impl(node: u64, out: *mut u64) -> i64 {

    unsafe {
        let mut kind = MaybeUninit::<u64>::uninit();
        let mut ctx = MaybeUninit::<[u64; 12]>::uninit();
        let mut slot = node;
        core::ptr::write_volatile(&mut slot, node);
        let r = 'done: {
            let r = names::hub_block_read_local(node, 0, 0, (kind.as_mut_ptr() as u64));
            if r < 0 {
                break 'done r;
            }
            if rd64(kind.as_mut_ptr() as u64) & 0xf != 1 {
                break 'done -8;
            }
            let r = names::reader_init((ctx.as_mut_ptr() as *mut u64 as u64), g!(-32600), core::ptr::read_volatile(&slot));
            if r < 0 {
                break 'done r;
            }
            wr64(out as u64, 0);
            names::onewire_read_rom(ctx.as_mut_ptr() as u64, (out as *mut u8).add(2) as u64, 0, 0)
        };
        if (r != 0) | (rd64(out as u64) == 0) {
            wr64(out as u64, names::usec_now());
        }
        r
    }
}
