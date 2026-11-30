//! The configuration record subsystem (see subsystems.tsv): record lookups and the router path search over them.
//! Scenarios are in tools/ip27prom-diff/scenarios_ip35_klconfig1.py, scenarios_ip35_klconfig_2.py and scenarios_ip35_klconfig_r5.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// A string of the pool, as the PROM forms the address: the mapped flash window plus an offset from a base the
/// instructions name.
const POOL: u64 = 0xC000_0000_1FC7_EFA8;
/// The text pool at flash 0x76fa8 (board model names and an empty string).
const NAMES: u64 = 0xC000_0000_1FC7_6FA8;
const KSEG: u64 = 0x9600_0000_0000_0000;
const OFFSET_MASK: u64 = 0x00FF_FFFF_FFFF;

unsafe extern "C" {
    fn fn_0ac34(level: u64, fmt: u64, ...);
    fn fn_0b1ec(node: u64, path: u64, rec: u64);
    fn fn_20920(path: u64) -> u64;
    fn fn_294ec() -> u64;
    fn fn_58268(port: u64, path: u64) -> u64;
    fn fn_5442c(head: u64, kind: u64) -> u64;
    fn fn_5f778(rec: u64, kind: u64) -> u64;
    fn fn_06dac(node: u64, field: u64, buf: u64, name: u64) -> u64;
    fn fn_06024() -> u64;
    fn fn_06000() -> u64;
    fn fn_6b54c(code: u64);
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_0b020(rec: u64, target: u64, depth: u64, path: u64, hops: *mut u32) -> u64;
    fn fn_0b370(from: u64, to: u64, hops: u64) -> u64;
}

/// The address a 32-bit offset (sign-extended) names within the node whose number sits in bits 39:33 of `node_bits`.
#[inline(always)]
fn at_node(offset: u32, node_bits: u64) -> u64 {
    at_node64(offset as i32 as i64 as u64, node_bits)
}

/// The address a 64-bit offset names within the node whose number sits in bits 39:33 of `node_bits`.
#[inline(always)]
fn at_node64(offset: u64, node_bits: u64) -> u64 {
    // Two instructions each for the window and the mask, where the compiler's constants take three.
    let (window, mask): (u64, u64);
    unsafe {
        asm!("daddiu {w}, $zero, -53", "dsll32 {w}, {w}, 25", "daddiu {m}, $zero, -1", "dsrl {m}, {m}, 24",
            w = out(reg) window, m = out(reg) mask, options(pure, nomem, nostack));
    }
    window | (offset.wrapping_add(node_bits) & mask)
}

/// 0x6000: The low byte of the doubleword at the start of the block 0x294ec returns.
#[unsafe(export_name = "rb_fn_06000")]
#[unsafe(link_section = ".text.fn_06000")]
#[inline(never)]
pub unsafe extern "C" fn read_status_byte() -> u64 {
    unsafe { rd64(fn_294ec()) & 0xFF }
}

/// 0x60dc: Polls 0x6024 up to 2000 times, then writes the progress code 0xc0 (then 0xf3, 0xc0, ...) through 0x6b54c and polls
/// again, until 0x6024 gives non-zero; returns 0x6000's byte.
#[unsafe(export_name = "rb_fn_060dc")]
#[unsafe(link_section = ".text.fn_060dc")]
#[inline(never)]
pub unsafe extern "C" fn wait_status_ready() -> u64 {
    unsafe {
        let mut code = 0xC0;
        loop {
            for _ in 0..2000 {
                if fn_06024() != 0 {
                    return fn_06000();
                }
            }
            fn_6b54c(code);
            code ^= 0x33;
        }
    }
}

/// 0x44d68: Clears bit 0 of the byte at +9 of the record.
#[unsafe(export_name = "rb_fn_44d68")]
#[unsafe(link_section = ".text.fn_44d68")]
#[inline(never)]
pub unsafe extern "C" fn clear_record_flag(rec: u64) {
    unsafe { wr8(rec + 9, rd8(rec + 9) & !1) }
}

/// 0x1c924: The name of the component with type `code`: the text of the first table entry (16 bytes: word id, doubleword
/// text) with that id, else a fixed text for the 0x300 class of codes and another for the rest.
#[unsafe(export_name = "rb_fn_1c924")]
#[unsafe(link_section = ".text.fn_1c924")]
#[inline(never)]
pub unsafe extern "C" fn component_name(code: u64) -> u64 {
    unsafe {
        let mut p = 0xC000_0000_1FD5_2958u64 + 2728;
        while rd32(p) != 0 {
            if rd32(p) as i32 as i64 as u64 == code {
                return rd64(p + 8);
            }
            p += 16;
        }
        if code & 0xF00 == 0x300 { POOL + 21048 } else { POOL + 21096 }
    }
}

/// 0x7474: Prints the text for each of bits 48 to 51 of `reg` that is set, then, for each of the six two-bit fields from bit 52
/// up that is not zero, a line naming it with the text of its value.
#[unsafe(export_name = "rb_fn_07474")]
#[unsafe(link_section = ".text.fn_07474")]
#[inline(never)]
pub unsafe extern "C" fn print_pi_error_bits(reg: u64) {
    unsafe {
        let names = 0xC000_0000_1FD5_A958u64 - 31944;
        for i in 0..4 {
            if (reg >> 48) >> i & 0xF & 1 != 0 {
                fn_0ac34(5, POOL + 11808, rd64(names + 8 * i));
            }
        }
        let fields = [(52, 13144), (54, 13200), (56, 13264), (58, 13312), (60, 13360), (62, 13416)];
        for (shift, text) in fields {
            let v = if shift == 62 { reg >> 62 } else { (reg >> shift) & 3 };
            if v != 0 {
                fn_0ac34(5, POOL + text, rd64(names + 32 + 8 * v));
            }
        }
    }
}

/// 0x9ed4: Prints a heading and then the five blocks of a hub's error registers through 0x970c (twice), 0x8ca0, 0x8720, 0x80b8,
/// 0x7d14 and 0x79dc; they are at +8 from `base`, or from `base + 632` when bit 0 of the word at +12 of `rec` is set.
#[unsafe(export_name = "rb_fn_09ed4")]
#[unsafe(link_section = ".text.fn_09ed4")]
#[inline(never)]
pub unsafe extern "C" fn print_hub_error_blocks(base: u64, rec: u64, level: u64) {
    unsafe {
        let mut b = base;
        if rd32(rec + 12) & 1 != 0 {
            b += 632;
        }
        fn_0ac34(3, POOL + 11816);
        fn_0970c(b + 8, level, 0);
        fn_0970c(b + 104, level, 1);
        fn_08ca0(b + 288);
        fn_08720(base, rd32(rec + 12) as i32 as i64 as u64, level);
        fn_080b8(b + 584);
        fn_07d14(b + 200);
        fn_079dc(b + 256);
    }
}
unsafe extern "C" {
    fn fn_0970c(p: u64, level: u64, which: u64);
    fn fn_08ca0(p: u64);
    fn fn_08720(base: u64, flags: u64, level: u64);
    fn fn_080b8(p: u64);
    fn fn_07d14(p: u64);
    fn fn_079dc(p: u64);
}

/// 0xb020: Searches the eight ports of the router record `rec` (neighbour node at +136 - 8 * n, offset at +140 - 8 * n)
/// for a neighbour whose key (doubleword at +24) is the target's, going into neighbours of kind 3 to `depth`. A match is
/// counted down in `*hops` and is the answer when that reaches -1: the path word `path` with the port number added
/// (0x58268). -1 when there is none.
#[unsafe(export_name = "rb_fn_0b020")]
#[unsafe(link_section = ".text.fn_0b020")]
#[inline(never)]
pub unsafe extern "C" fn find_router_path(rec: u64, target: u64, depth: u64, path: u64, hops: *mut u32) -> u64 {
    unsafe {
        let ports = fn_5f778(rec, 9);
        if ports == 0 {
            return u64::MAX;
        }
        let mut visited = MaybeUninit::<[u64; 8]>::uninit();
        let seen = visited.as_mut_ptr() as *mut u64;
        let mut n = 0;
        let deeper = 1 < depth as i64;
        let next_depth = (depth as i32).wrapping_sub(1) as i64 as u64;
        for j in 0..8 {
            let e = ports - 8 * j;
            let node = rd16(e + 136) as i16;
            if node == -1 {
                continue;
            }
            let port = 8 - j;
            let nb = at_node(rd32(e + 140), (node as i64 as u64) << 33);
            let key = rd64(nb + 24);
            if rd64(target + 24) == key {
                let left = (rd32(hops as u64) as i32).wrapping_sub(1);
                wr32(hops as u64, left as u32);
                if left == -1 {
                    return fn_58268(port, path);
                }
            }
            if (0..n).any(|k| *seen.add(k) == key) {
                continue;
            }
            *seen.add(n) = key;
            n += 1;
            if !deeper || rd8(nb + 5) & 0xF0 != 0x30 {
                continue;
            }
            let found = fn_0b020(nb, target, next_depth, fn_58268(port, path), hops);
            if found != u64::MAX {
                return found;
            }
        }
        u64::MAX
    }
}

/// 0xb370: The path from the record `from` to the record `to`: 0 when their keys are the same, else the first path
/// 0xb020 finds, trying depths 1 to 14 (a record of kind 17 stands for the record its hub block points to); -1 when
/// there is none or a match is used up on the way.
#[unsafe(export_name = "rb_fn_0b370")]
#[unsafe(link_section = ".text.fn_0b370")]
#[inline(never)]
pub unsafe extern "C" fn find_path_between_records(from: u64, to: u64, hops: u64) -> u64 {
    unsafe {
        let key = rd64(to + 24);
        if rd64(from + 24) == key {
            return 0;
        }
        let mut rec = from;
        if rd8(from + 5) == 17 {
            let blk = fn_5f778(from, 2);
            if blk == 0 {
                fn_680cc(0xC000_0000_1FC8_6FA8u64 + 9328, rd16(from + 32) as i16 as i64 as u64);
                return u64::MAX;
            }
            let node = rd16(blk + 60) as i16;
            if node == -1 {
                return u64::MAX;
            }
            rec = at_node(rd32(blk + 64), (node as i64 as u64) << 33);
        }
        if rd64(rec + 24) == key && hops == 0 {
            return 0;
        }
        if rd8(rec + 5) == 17 {
            return u64::MAX;
        }
        let mut depth = 1;
        // 0xb020 only counts it down, and a count that moved ends the search, so one store serves every round.
        let mut left = MaybeUninit::<u32>::uninit();
        wr32(left.as_mut_ptr() as u64, hops as u32);
        loop {
            let path = fn_0b020(rec, to, depth, 0, left.as_mut_ptr());
            depth += 1;
            // The compare against -1 as an add and a test of zero: held as a constant it costs a saved register.
            let wrapped: u64;
            asm!("daddiu {w}, {p}, 1", w = out(reg) wrapped, p = in(reg) path, options(pure, nomem, nostack));
            if wrapped != 0 {
                return fn_20920(path);
            }
            if (left.assume_init() as i32 as i64) < hops as i64 || depth == 15 {
                return u64::MAX;
            }
        }
    }
}

/// 0xb9e0: For each entry of the list `list` (count at +23, 32-bit offsets from +36) that points to a record whose first byte is 9,
/// takes the record of kind 17 its node's table names (0x5442c), finds its path to the list's record (0xb370) and, when there is
/// one, passes it with the entry's doubleword at +48 to 0xb1ec.
#[unsafe(export_name = "rb_fn_0b9e0")]
#[unsafe(link_section = ".text.fn_0b9e0")]
#[inline(never)]
pub unsafe extern "C" fn route_list_entries(nasid: u64, list: u64) {
    unsafe {
        let list_node = ((list >> 33) & 0x7F) << 33;
        let node_bits = nasid << 33;
        let mut i = 0u64;
        while (i as i64) < rd8(list + 23) as i64 {
            let entry = at_node(rd32(list + 36 + 4 * i), list_node);
            if rd8(entry) == 9 {
                let blk = KSEG.wrapping_add(node_bits);
                let reg = rd64((blk | 0x2000) + 72);
                let w = rd32((blk | (reg & OFFSET_MASK)) + 20) as i32 as i64 as u64;
                let first = if w == 0 { 0 } else { at_node(w as u32, node_bits) };
                let rec = fn_5442c(first, 17);
                if rec != 0 {
                    let path = fn_0b370(rec, list, 0);
                    if path != u64::MAX {
                        fn_0b1ec(nasid, path, at_node(rd32(entry + 48), list_node));
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe extern "C" {
    fn fn_0a52c(rec: u64, out: u64);
    fn fn_0a64c(rec: u64, out: u64);
    fn fn_0a8c0(rec: u64, out: u64);
    fn fn_0aa4c(rec: u64, out: u64);
    fn fn_0b8e4(node: u64, rec: u64, ctx: u64);
    fn fn_0b9e0(node: u64, rec: u64, ctx: u64);
    fn fn_0bb60(node: u64, rec: u64, ctx: u64);
    fn fn_0bc68(node: u64, rec: u64, ctx: u64);
    fn fn_17440(call: u64, ctx: u64) -> u64;
    fn fn_1c840(dst: u64, src: u64, n: u64, flag: u64);
    fn fn_1c924(code: u64) -> u64;
    fn fn_6b5d0() -> u64;
    fn fn_675a0(s: u64) -> u64;
    fn fn_675c8(dst: u64, src: u64);
    fn fn_675f4(dst: u64, fmt: u64, ...);
}

/// The first board record of the node whose number is in bits 39:33 of `node_bits`, 0 when its table has none.
#[inline(always)]
unsafe fn first_board(node_bits: u64) -> u64 {
    unsafe {
        let blk = KSEG.wrapping_add(node_bits);
        let reg = rd64((blk | 0x2000) + 72);
        let w = rd32((blk | (reg & OFFSET_MASK)) + 20);
        if w == 0 { 0 } else { at_node(w, node_bits) }
    }
}

/// The record after `rec` in its chain (32-bit offset at +0 within the record's node), 0 at the end.
#[inline(always)]
unsafe fn next_board(rec: u64) -> u64 {
    unsafe {
        let w = rd32(rec);
        if w == 0 { 0 } else { at_node(w, ((rec >> 33) & 0x7F) << 33) }
    }
}

/// A node argument as the callers pass it: -1 means the local node.
#[inline(always)]
unsafe fn node_or_local(node: u64) -> u64 {
    unsafe { if node == u64::MAX { fn_6b5d0() as i16 as i64 as u64 } else { node } }
}

/// 0x11e50: Prints the node's number (the local node's for -1) and calls the error report of each of its board records that is
/// enabled (bit 0 of +4) and not skipped (bit 2 of +9), by class (the high nibble of +5): 1 0xaa4c, 2, 7 and 8 0xa8c0, 3
/// 0xa64c, 4 0xa52c. Ends with 0x17440 on the output `out` names (a doubleword at +0 and a word at +8).
#[unsafe(export_name = "rb_fn_11e50")]
#[unsafe(link_section = ".text.fn_11e50")]
#[inline(never)]
pub unsafe extern "C" fn report_node_boards(node: u64, out: u64) -> u64 {
    unsafe {
        let node = node_or_local(node);
        fn_0ac34(1, POOL + 11464, node, node);
        let mut rec = first_board(node << 33);
        while rec != 0 {
            if rd8(rec + 4) & 1 != 0 && rd8(rec + 9) & 4 == 0 {
                match rd8(rec + 5) & 0xF0 {
                    0x10 => fn_0aa4c(rec, out),
                    0x20 | 0x70 | 0x80 => fn_0a8c0(rec, out),
                    0x30 => fn_0a64c(rec, out),
                    0x40 => fn_0a52c(rec, out),
                    _ => {}
                }
            }
            rec = next_board(rec);
        }
        fn_17440(rd64(out), rd32(out + 8) as i32 as i64 as u64)
    }
}

/// 0x1207c: Walks the same board records as 0x11e50 (the local node's for -1) and calls the walker of each one's class with the
/// node, the record and `ctx`: 1 0xbc68, 2, 7 and 8 0xbb60, 3 0xb9e0, 4 0xb8e4.
#[unsafe(export_name = "rb_fn_1207c")]
#[unsafe(link_section = ".text.fn_1207c")]
#[inline(never)]
pub unsafe extern "C" fn walk_node_boards(node: u64, ctx: u64) {
    unsafe {
        let node = node_or_local(node);
        let mut rec = first_board(node << 33);
        while rec != 0 {
            if rd8(rec + 4) & 1 != 0 && rd8(rec + 9) & 4 == 0 {
                match rd8(rec + 5) & 0xF0 {
                    0x10 => fn_0bc68(node, rec, ctx),
                    0x20 | 0x70 | 0x80 => fn_0bb60(node, rec, ctx),
                    0x30 => fn_0b9e0(node, rec, ctx),
                    0x40 => fn_0b8e4(node, rec, ctx),
                    _ => {}
                }
            }
            rec = next_board(rec);
        }
    }
}

/// 0x1d654: Writes the node settings of the board info area (doubleword at +8 of `rec`) into `buf` as `;`-separated name:value
/// text: the hub mode bits, four CPU configuration words (hex), the hub and CPU speeds (decimal) and the three minimum version
/// strings, after `DataValid:Yes;`. 1 when written. 0 with `DataValid:No;` when the area's valid byte (+96) is clear, and 0
/// with a warning naming component `code` when `rec` has no area.
#[unsafe(export_name = "rb_fn_1d654")]
#[unsafe(link_section = ".text.fn_1d654")]
#[inline(never)]
pub unsafe extern "C" fn format_board_info(buf: u64, rec: u64, code: u64) -> u64 {
    unsafe {
        let info = rd64(rec + 8);
        if info == 0 {
            fn_680cc(POOL + 21448, fn_1c924(code));
            return 0;
        }
        if rd8(info + 96) == 0 {
            fn_675c8(buf, POOL + 21496);
            return 0;
        }
        let mut p = buf;
        let hex = POOL - 0x10000 + 1688;
        let dec = POOL + 21624;
        macro_rules! label {
            ($t:expr) => {{
                fn_675c8(p, POOL + $t);
                p += fn_675a0(p);
            }};
        }
        macro_rules! number {
            ($fmt:expr, $off:expr) => {{
                fn_675f4(p, $fmt, rd32(info + $off) as i32 as i64 as u64);
                p += fn_675a0(p);
            }};
        }
        macro_rules! version {
            ($off:expr) => {{
                let n = (rd8(info + $off) & 0x3F) as u64;
                fn_1c840(p, info + $off + 1, n, 1);
                p += n;
            }};
        }
        label!(21512);
        label!(21528);
        number!(hex, 100);
        label!(21544);
        number!(hex, 108);
        label!(21560);
        number!(hex, 116);
        label!(21576);
        number!(hex, 124);
        label!(21592);
        number!(hex, 132);
        label!(21608);
        number!(dec, 140);
        label!(21632);
        number!(dec, 148);
        label!(21648);
        version!(152);
        label!(21664);
        version!(161);
        label!(21680);
        version!(170);
        fn_675c8(p, POOL + 21440);
        1
    }
}

/// 0x44e7c: Returns 0 whatever it is given; the XTHD component builder stores its result at +10 of the record.
#[unsafe(export_name = "rb_fn_44e7c")]
#[unsafe(link_section = ".text.fn_44e7c")]
#[inline(never)]
pub unsafe extern "C" fn xthd_unit_always_zero(_slot: u64, _byte: u64) -> u64 {
    0
}

/// 0x44e84: Returns 0 whatever it is given; the XTHD component builder passes its result to 0x44e7c.
#[unsafe(export_name = "rb_fn_44e84")]
#[unsafe(link_section = ".text.fn_44e84")]
#[inline(never)]
pub unsafe extern "C" fn xthd_slot_always_zero(_node: u64) -> u64 {
    0
}

/// 0x451e4: Stores bits 27:24 of the record's address in the low four bits of the word at +36, leaving the rest.
#[unsafe(export_name = "rb_fn_451e4")]
#[unsafe(link_section = ".text.fn_451e4")]
#[inline(never)]
pub unsafe extern "C" fn store_record_address_nibble(rec: u64) {
    unsafe { wr32(rec + 36, (rd32(rec + 36) & !0xF) | ((rec >> 24) as u32 & 0xF)) }
}

/// 0x54128: Returns 0 whatever it is given; the CPU record builder tests its result.
#[unsafe(export_name = "rb_fn_54128")]
#[unsafe(link_section = ".text.fn_54128")]
#[inline(never)]
pub unsafe extern "C" fn cpu_hook_always_zero(_offset: u64) -> u64 {
    0
}

/// 0x4a4d4: Bit 1 of the word at +284 of the 64-byte entry that bits 2:0 of `index` select, from `base`.
#[unsafe(export_name = "rb_fn_4a4d4")]
#[unsafe(link_section = ".text.fn_4a4d4")]
#[inline(never)]
pub unsafe extern "C" fn entry_flag_bit_1(base: u64, index: u64) -> u64 {
    unsafe {
        // The load in assembler, so its result stays a 64-bit value: Rust's 32-bit result costs a move to widen.
        let word: u64;
        asm!("lw {w}, 284({a})", w = out(reg) word, a = in(reg) base + ((index & 7) << 6), options(readonly, nostack, preserves_flags));
        word & 2
    }
}

/// 0x45440: Stores bits 27:24 of the record's address in the low four bits of the word at +36 and sets bits 19 and 8:4,
/// leaving the rest.
#[unsafe(export_name = "rb_fn_45440")]
#[unsafe(link_section = ".text.fn_45440")]
#[inline(never)]
pub unsafe extern "C" fn set_record_address_nibble_and_flags(rec: u64) {
    unsafe { wr32(rec + 36, (rd32(rec + 36) & !0xF) | ((rec >> 24) as u32 & 0xF) | 0x8_01F0) }
}

/// 0x45208: Copies up to `n` bytes of the string `src` to `dst`, the end mark included; returns `dst`.
#[unsafe(export_name = "rb_fn_45208")]
#[unsafe(link_section = ".text.fn_45208")]
#[inline(never)]
pub unsafe extern "C" fn copy_string_bounded(dst: *mut u8, src: *const u8, n: u64) -> *mut u8 {
    unsafe {
        if n != 0 {
            let mut d = dst;
            let mut s = src;
            let end = src.add(n as usize);
            loop {
                let c = *s;
                *d = c;
                if c == 0 {
                    break;
                }
                // Keeps the loop on the two pointers: the optimiser's offset addressing costs two instructions.
                asm!("/* {0} {1} */", inout(reg) s, inout(reg) d, options(pure, nomem, nostack, preserves_flags));
                s = s.add(1);
                d = d.add(1);
                if s == end {
                    break;
                }
            }
        }
        dst
    }
}

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// Calls the routine whose address the global pointer table holds at `slot`.
macro_rules! gp_call {
    ($slot:expr, ($($t:ty),*) $(-> $r:ty)?, $($a:expr),*) => {{
        let f: unsafe extern "C" fn($($t),*) $(-> $r)? = core::mem::transmute(g!($slot));
        f($($a),*)
    }};
}

unsafe extern "C" {
    fn fn_44e7c(slot: u64, byte: u64) -> u64;
    fn fn_44e84(node: u64) -> u64;
    fn fn_54494(node: u64, parent: u64) -> u64;
    fn fn_54568(node: u64, rec: u64) -> u64;
    fn fn_54a90(node: u64) -> u64;
    fn fn_58a88(rec: u64, ptr: u64, kind: u64) -> u64;
}

/// 0x3915c: Reads a number from the text `src` (at most 15 characters, a leading `<` left out, leading zeros skipped) into
/// `*first` and, from after the first `:`, a second into `*second`; with no `:` the second is the first.
#[unsafe(export_name = "rb_fn_3915c")]
#[unsafe(link_section = ".text.fn_3915c")]
#[inline(never)]
pub unsafe extern "C" fn parse_number_pair(src: u64, first: *mut u8, second: *mut u8) {
    unsafe {
        let mut text = MaybeUninit::<[u8; 16]>::uninit();
        let buf = text.as_mut_ptr() as *mut u8;
        gp_call!(-30904, (*mut u8, u64, u64), buf, src, 16);
        *buf.add(15) = 0;
        let mut p = if *buf == b'<' { buf.add(1) } else { buf };
        while *p == b'0' {
            p = p.add(1);
        }
        *first = gp_call!(-30896, (*const u8, u64) -> u8, p, 0);
        let colon = gp_call!(-30984, (*const u8, u64) -> *const u8, p, 58);
        if colon.is_null() {
            *second = *first;
            return;
        }
        p = colon.add(1) as *mut u8;
        while *p == b'0' {
            p = p.add(1);
        }
        *second = gp_call!(-30896, (*const u8, u64) -> u8, p, 0);
    }
}

/// 0x44d7c: Adds a graphics component (type 10, class 0x50) for the widget at `id` (node in bits 39:33, a byte in bits 31:24)
/// to its node's records; 0 with a warning when a record cannot be taken.
#[unsafe(export_name = "rb_fn_44d7c")]
#[unsafe(link_section = ".text.fn_44d7c")]
#[inline(never)]
pub unsafe extern "C" fn build_graphics_component(id: u64) -> u64 {
    unsafe {
        let node = (id >> 33) & 0x7F;
        let rec = fn_54a90(node);
        if rec == 0 {
            fn_680cc(g!(-29032i32).wrapping_add(30568));
            return 0;
        }
        wr8(rec + 5, 80);
        let r = fn_54494(node, rec);
        if r == 0 {
            fn_680cc(g!(-29032i32).wrapping_add(30624), node);
            return 0;
        }
        wr64(r + 80, 0);
        wr64(r + 72, 0);
        wr32(r + 68, 0);
        wr32(r + 92, 0);
        wr32(r + 56, 0);
        wr32(r + 60, 0);
        wr32(r + 28, (node << 4) as u32);
        wr8(r + 24, 0);
        wr64(r + 16, u64::MAX);
        wr8(r + 2, 21);
        wr8(r, 10);
        wr16(r + 34, node as u16);
        wr32(r + 64, 0x0C0D_E000);
        wr8(r + 32, (id >> 24) as u8);
        fn_54568(node, rec)
    }
}

/// 0x44e8c: Adds an XTHD component (type 31, class 105) for the widget at `id`, as 0x44d7c does for a graphics one; its unit
/// byte at +10 comes from 0x44e7c.
#[unsafe(export_name = "rb_fn_44e8c")]
#[unsafe(link_section = ".text.fn_44e8c")]
#[inline(never)]
pub unsafe extern "C" fn build_xthd_component(id: u64) -> u64 {
    unsafe {
        let node = (id >> 33) & 0x7F;
        let rec = fn_54a90(node);
        if rec == 0 {
            fn_680cc(g!(-29032i32).wrapping_add(30680));
            return 0;
        }
        wr8(rec + 5, 105);
        let byte = (id >> 24) & 0xFF;
        wr8(rec + 10, fn_44e7c(fn_44e84(node), byte) as u8);
        let r = fn_54494(node, rec);
        if r == 0 {
            fn_680cc(g!(-29032i32).wrapping_add(30728), node);
            return 0;
        }
        wr32(r + 28, (node << 4) as u32);
        wr8(r + 24, 0);
        wr64(r + 16, u64::MAX);
        wr8(r + 2, 21);
        wr8(r, 31);
        wr16(r + 34, node as u16);
        wr8(r + 32, byte as u8);
        fn_54568(node, rec)
    }
}

/// 0x450e4: Adds a component of type `kind` (class 0x84, or 0x83 for kind 29) for the record at `from` (node in bits 39:33, a
/// byte in bits 31:24, a nibble from the word at +4) to its node's records; 0 with a warning when a record cannot be taken.
#[unsafe(export_name = "rb_fn_450e4")]
#[unsafe(link_section = ".text.fn_450e4")]
#[inline(never)]
pub unsafe extern "C" fn build_class_8_component(from: u64, kind: u64) -> u64 {
    unsafe {
        let node = (from >> 33) & 0x7F;
        let rec = fn_54a90(node);
        if rec == 0 {
            fn_680cc(g!(-29032i32).wrapping_add(30376));
            return 0;
        }
        wr8(rec + 5, if kind == 29 { 131 } else { 132 });
        let r = fn_54494(node, rec);
        if r == 0 {
            fn_680cc(g!(-29032i32).wrapping_add(30424), node);
            return 0;
        }
        wr8(r + 2, 1);
        wr64(r + 16, u64::MAX);
        wr8(r, kind as u8);
        let byte = (from >> 24) as u8;
        wr8(r + 24, byte);
        let nibble = (rd32(from + 4) as i32 >> 28) as u8 & 0xF;
        wr16(r + 34, node as u16);
        wr8(r + 32, byte);
        wr32(r + 28, u32::MAX);
        wr8(r + 3, nibble);
        fn_54568(node, rec)
    }
}

unsafe extern "C" {
    fn fn_2c7c0(node: u64) -> u64;
    fn fn_2c9a8(node: u64) -> u64;
    fn fn_03a20() -> u64;
    fn fn_3c9ac(ch: u64);
    fn fn_4223c(rec: u64, code: u64, out: u64, a3: u64, flags: u64, a5: u64);
    fn fn_44b34(rec: u64, key: u64) -> u64;
    fn fn_47b04(node: u64, a: u64, b: u64, c: u64, d: u64) -> u64;
    fn fn_64198(dst: u64, n: u64) -> u64;
    fn fn_64be8(dst: u64, src: u64, n: u64);
    fn fn_66810(rec: u64);
    fn fn_668b0(rec: u64);
    fn fn_697bc(flag: u64) -> u64;
}

/// The window address a board slot's key names: the first board record of `node` of kind 0x70 whose flag byte (+9) has bit 4 and
/// that has a slot of kind `slot_kind` with bit 5 of +2, turned into an address from the key 0x47b04 gives; 0 when there is none.
#[inline(always)]
unsafe fn flagged_slot_address(node: u64, slot_kind: u64) -> u64 {
    unsafe {
        // The window and mask constants held once, as SGI's code does, instead of formed again at every use.
        let (window, mask): (u64, u64);
        asm!("daddiu {w}, $zero, -53", "dsll32 {w}, {w}, 25", "daddiu {m}, $zero, -1", "dsrl {m}, {m}, 24",
            w = out(reg) window, m = out(reg) mask, options(pure, nomem, nostack));
        let node_bits = node << 33;
        let table = rd64((window.wrapping_add(node_bits) | 0x2000) + 72);
        let first = rd32((window.wrapping_add(node_bits) | (table & mask)) + 20);
        let mut rec = if first == 0 { 0 } else { window | (first as i32 as i64 as u64).wrapping_add(node_bits) & mask };
        let slot = loop {
            if rec == 0 {
                return 0;
            }
            rec = fn_44b34(rec, 112);
            if rec == 0 {
                return 0;
            }
            if rd8(rec + 9) & 0x10 != 0 {
                let s = fn_58a88(rec, 0, slot_kind);
                if s != 0 && rd8(s + 2) & 0x20 != 0 {
                    break s;
                }
            }
            let next = rd32(rec);
            let home: u64;
            // The node field of the record's address in place, in the three instructions SGI uses (a held mask costs a saved register).
            asm!("dsrl32 {h}, {r}, 1", "andi {h}, {h}, 0x7f", "dsll32 {h}, {h}, 1", h = out(reg) home, r = in(reg) rec, options(pure, nomem, nostack));
            rec = if next == 0 { 0 } else { window | (next as i32 as i64 as u64).wrapping_add(home) & mask };
        };
        let key = fn_47b04(node, rd8(slot + 32) as u64, rd8(slot + 24) as u64, ((rd16(slot + 36) >> 12) & 3) as u64, 0);
        let step = ((key >> 32) & 7) as i64 - ((key >> 37) & 3) as i64;
        let flag = (key >> 35) as u32 & 3 == 0;
        let low = if step < 2 {
            (step << 21) + if flag { 0x20_0000 } else { 0xA0_0000 }
        } else {
            (step << 20) + if flag { 0x40_0000 } else { 0xC0_0000 }
        };
        // The key's top halfword as the node field, and its byte at bit 40 as an offset: three and two instructions where
        // the compiler's masks take more.
        let (top, mid): (u64, u64);
        asm!("dsra32 {t}, {k}, 16", "dsll32 {t}, {t}, 1", "dsrl32 {m}, {k}, 8", "andi {m}, {m}, 0xff", "dsll {m}, {m}, 24",
            t = out(reg) top, m = out(reg) mid, k = in(reg) key, options(pure, nomem, nostack));
        let bit = ((key >> 39) & 1) << 19;
        bit | low as u64 | top.wrapping_add(mid).wrapping_add((-55i64 << 57) as u64)
    }
}

/// 0x2c7c0: `flagged_slot_address` for a slot of kind 41 on `node` (-1 is the local node).
#[unsafe(export_name = "rb_fn_2c7c0")]
#[unsafe(link_section = ".text.fn_2c7c0")]
#[inline(never)]
pub unsafe extern "C" fn flagged_slot_41_address(node: u64) -> u64 {
    unsafe { flagged_slot_address(node_or_local(node), 41) }
}

/// 0x2c9a8: `flagged_slot_address` for a slot of kind 6 on `node` (-1 is the local node).
#[unsafe(export_name = "rb_fn_2c9a8")]
#[unsafe(link_section = ".text.fn_2c9a8")]
#[inline(never)]
pub unsafe extern "C" fn flagged_slot_6_address(node: u64) -> u64 {
    unsafe { flagged_slot_address(node_or_local(node), 6) }
}

/// Reads the console port's 56-byte record at `board` through 0x4223c (request `code`, the flags from two reads of 0x3a20) into
/// `buf`; with it empty prints the text at `fail`, else prints `ok`, copies the record to `dest`, sets it up with `init` and
/// reports with the text at `msg`.
#[inline(always)]
unsafe fn read_port_record(board: u64, code: u64, dest: u64, buf: u64, fail: u64, ok: u64, init: unsafe extern "C" fn(u64), msg: u64) {
    unsafe {
        let first = fn_03a20();
        let second = fn_03a20();
        let flags = (((second >> 48) & 1) << 1) | ((first >> 49) & 1);
        fn_4223c(board, code, buf, 0, flags as u32 as i32 as i64 as u64, 1);
        if rd64(buf) == 0 {
            fn_680cc(g!(-31496i32).wrapping_add(fail));
        } else {
            fn_680cc(g!(-31496i32).wrapping_add(ok));
            fn_64be8(dest, buf, 56);
            init(dest);
            fn_697bc(g!(-31480i32).wrapping_add(msg));
            fn_3c9ac(10);
        }
    }
}

/// 0x2cb90: Sets up the console port record: the destination is the word at +16 of a node's block (found through the tables of
/// four reads of 0x6b5d0) plus an address from the same tables; the record is read from the local node's slot of kind 6
/// (0x2c9a8, request 33, set up with 0x668b0) or else of kind 41 (0x2c7c0, request 119, 0x66810), and copied to the destination.
/// Prints a warning when neither is found.
#[unsafe(export_name = "rb_fn_2cb90")]
#[unsafe(link_section = ".text.fn_2cb90")]
#[inline(never)]
pub unsafe extern "C" fn read_console_port_record() {
    unsafe {
        let mut record = MaybeUninit::<[u64; 7]>::uninit();
        let buf = record.as_mut_ptr() as u64;
        let (a, b, c, d) = (fn_6b5d0(), fn_6b5d0(), fn_6b5d0(), fn_6b5d0());
        let (window, mask): (u64, u64);
        asm!("daddiu {w}, $zero, -53", "dsll32 {w}, {w}, 25", "daddiu {m}, $zero, -1", "dsrl {m}, {m}, 24",
            w = out(reg) window, m = out(reg) mask, options(pure, nomem, nostack));
        let table_a = rd64((window.wrapping_add(a << 33) | 0x2000) + 72);
        let table_c = rd64((window.wrapping_add(c << 33) | 0x2000) + 72);
        let block = (table_a & mask) | window.wrapping_add(b << 33);
        let dest = (rd32(block + 16) as i32 as i64 as u64).wrapping_add((table_c & mask) | window.wrapping_add(d << 33));
        fn_64198(buf, 56);
        let board = fn_2c9a8(fn_6b5d0());
        if board != 0 {
            read_port_record(board, 33, dest, buf, 6352, 6392, fn_668b0, 352);
            return;
        }
        let board = fn_2c7c0(fn_6b5d0());
        if board == 0 {
            fn_680cc(g!(-31496i32).wrapping_add(6480));
            return;
        }
        read_port_record(board, 119, dest, buf, 6416, 6456, fn_66810, 424);
    }
}

/// 0xa28c: Reads the model name of the board a configuration record describes into the buffer `buf`, which it empties
/// first. The record's kind (the high nibble of its byte +5) picks the sub-record to ask 0x5f778 for (kind 0x10 the node
/// board, 0x20, 0x30 and 0x50 others) and the word of it that 0x6dac looks the name up with. A node board's name must be
/// one of six (`IP35`, `IP39`, `IP45`, `IP34`, `IP53`, `IP59`); the others take the text as it is. 0 when found (and for
/// any other kind), 1 when an argument is null, the sub-record is missing or no name is found.
#[unsafe(export_name = "rb_fn_0a28c")]
#[unsafe(link_section = ".text.fn_0a28c")]
#[inline(never)]
pub unsafe extern "C" fn read_board_model_name(rec: u64, buf: u64) -> u64 {
    unsafe {
        if rec == 0 || buf == 0 {
            return 1;
        }
        let empty = NAMES + 28520;
        fn_675c8(buf, empty);
        let (kind, offset) = match rd8(rec + 5) & 0xF0 {
            0x10 => (2, 80),
            0x20 => (5, 136),
            0x30 => (9, 144),
            0x50 => (10, 92),
            _ => {
                fn_675c8(buf, empty);
                return 0;
            }
        };
        let sub = fn_5f778(rec, kind);
        if sub == 0 {
            return 1;
        }
        let field = rd32(sub + offset) as i32 as i64 as u64;
        if kind == 2 {
            if fn_06dac(rec, field, buf, NAMES + 4432) == 0
                || fn_06dac(rec, field, buf, NAMES + 28528) == 0
                || fn_06dac(rec, field, buf, NAMES + 4424) == 0
                || fn_06dac(rec, field, buf, NAMES + 4416) == 0
                || fn_06dac(rec, field, buf, NAMES + 28536) == 0
                || fn_06dac(rec, field, buf, NAMES + 28544) == 0
            {
                return 0;
            }
            return 1;
        }
        (fn_06dac(rec, field, buf, empty) != 0) as u64
    }
}
