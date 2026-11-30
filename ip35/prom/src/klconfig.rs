//! The configuration record subsystem (see subsystems.tsv): record lookups and the router path search over them.
//! Scenarios are in tools/ip27prom-diff/scenarios_ip35_klconfig1.py and scenarios_ip35_klconfig_2.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr8};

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
    // Two instructions each for the window and the mask, where the compiler's constants take three.
    let (window, mask): (u64, u64);
    unsafe {
        asm!("daddiu {w}, $zero, -53", "dsll32 {w}, {w}, 25", "daddiu {m}, $zero, -1", "dsrl {m}, {m}, 24",
            w = out(reg) window, m = out(reg) mask, options(pure, nomem, nostack));
    }
    window | ((offset as i32 as i64 as u64).wrapping_add(node_bits) & mask)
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
