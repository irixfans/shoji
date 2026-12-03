//! The configuration record subsystem (see subsystems.tsv): record lookups and the router path search over them.
//! Scenarios are in tools/promdiff/scenarios_ip35_klconfig1.py, scenarios_ip35_klconfig_2.py, scenarios_ip35_klconfig_r5.py, scenarios_ip35_klconfig_r6.py, scenarios_ip35_klconfig_r7.py, scenarios_ip35_klconfig_r8.py, scenarios_ip35_klconfig_r9.py, scenarios_ip35_klconfig_h1.py, scenarios_ip35_klconfig_h5.py, scenarios_ip35_l1_h2.py, scenarios_ip35_l1_h3.py and scenarios_ip35_l1_h4.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8, SgiPtr as _, SgiPtrMut as _, SgiPlain as _, SgiPlainMut as _};
use crate::{c32, c64};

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
    fn fn_0970c(p: u64, node: u64, which: u64);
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
            if (0..n).any(|k| crate::hw::sgi_get(seen.add(k)) == key) {
                continue;
            }
            crate::hw::sgi_put(seen.add(n), key);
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
            if (crate::hw::sgi_get(left.as_ptr()) as i32 as i64) < hops as i64 || depth == 15 {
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
pub(crate) unsafe fn node_or_local(node: u64) -> u64 {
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
        #[cfg(target_endian = "big")]
        asm!("lw {w}, 284({a})", w = out(reg) word, a = in(reg) base + ((index & 7) << 6), options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            word = crate::hw::lw_at((base + ((index & 7) << 6)).wrapping_add(284));
        }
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
/// that has a slot of kind `slot_kind` with the bits of `need` set in +2 (SGI's callers want bit 5, 0x20), turned into an address
/// from the key 0x47b04 gives; 0 when there is none.
#[inline(always)]
pub(crate) unsafe fn flagged_slot_address(node: u64, slot_kind: u64, need: u8) -> u64 {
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
                if s != 0 && rd8(s + 2) & need == need {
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
    unsafe { flagged_slot_address(node_or_local(node), 41, 0x20) }
}

/// 0x2c9a8: `flagged_slot_address` for a slot of kind 6 on `node` (-1 is the local node).
#[unsafe(export_name = "rb_fn_2c9a8")]
#[unsafe(link_section = ".text.fn_2c9a8")]
#[inline(never)]
pub unsafe extern "C" fn flagged_slot_6_address(node: u64) -> u64 {
    unsafe { flagged_slot_address(node_or_local(node), 6, 0x20) }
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

/// `v` as the compiler cannot see through it, so a constant used at two widths stays one register and a value narrowed for a
/// byte store is stored from the register it is in.
#[inline(always)]
fn opaque(v: u64) -> u64 {
    let mut v = v;
    unsafe { asm!("# {0}", inout(reg) v, options(pure, nomem, nostack)) };
    v
}

/// 0x4f4c4: Stores `value` as the halfword at +(-8 + 8 * `index`) of `base`.
#[unsafe(export_name = "rb_fn_4f4c4")]
#[unsafe(link_section = ".text.fn_4f4c4")]
#[inline(never)]
pub unsafe extern "C" fn store_halfword_at_index(base: u64, index: u64, value: u64) {
    unsafe { wr16(base + (index << 3) - 8, value as u16) }
}

/// 0x5325c: The text for a component's presence state: 2 is "Present & Enabled", 1 "Present & Disabled", anything else "Absent".
#[unsafe(export_name = "rb_fn_5325c")]
#[unsafe(link_section = ".text.fn_5325c")]
#[inline(never)]
pub unsafe extern "C" fn presence_text(state: u64) -> u64 {
    unsafe {
        let pool = g!(-28952i32);
        if state == 2 {
            pool.wrapping_add(12104)
        } else if state == 1 {
            pool.wrapping_add(12128)
        } else {
            pool.wrapping_add(12152)
        }
    }
}

/// The board record `kind` for the node in bits 39:33 of `id`, taken and added as the other board builders do; 0 with the
/// warning `warn` when none can be taken.
#[inline(always)]
unsafe fn add_board_record(id: u64, kind: u64, warn: u64) -> u64 {
    unsafe {
        let node = (id >> 33) & 0x7F;
        let rec = fn_54a90(node);
        if rec == 0 {
            fn_680cc(NAMES + warn);
            return 0;
        }
        wr8(rec + 5, kind as u8);
        fn_54568(node, rec)
    }
}

/// 0x49344: Adds the board record of class 35 for the widget at `id` (node in bits 39:33); 0 with a warning when
/// a record cannot be taken.
#[unsafe(export_name = "rb_fn_49344")]
#[unsafe(link_section = ".text.fn_49344")]
#[inline(never)]
pub unsafe extern "C" fn build_board_class_35(id: u64) -> u64 {
    unsafe { add_board_record(id, 35, 30936) }
}

/// 0x493b8: As 0x49344, for class 34.
#[unsafe(export_name = "rb_fn_493b8")]
#[unsafe(link_section = ".text.fn_493b8")]
#[inline(never)]
pub unsafe extern "C" fn build_board_class_34(id: u64) -> u64 {
    unsafe { add_board_record(id, 34, 30224) }
}

/// 0x4942c: As 0x49344, for class 33.
#[unsafe(export_name = "rb_fn_4942c")]
#[unsafe(link_section = ".text.fn_4942c")]
#[inline(never)]
pub unsafe extern "C" fn build_board_class_33(id: u64) -> u64 {
    unsafe { add_board_record(id, 33, 29208) }
}

/// 0x491ac: Adds a board record of class `kind` for the widget at `id`, on the node in bits 39:33 of `id` or, when the byte at +4
/// of `src` is 2, the node whose number is the halfword at +150 of `src`; the record takes the byte at +4 and the halfword at +150 of `src`.
#[unsafe(export_name = "rb_fn_491ac")]
#[unsafe(link_section = ".text.fn_491ac")]
#[inline(never)]
pub unsafe extern "C" fn build_board_record(id: u64, kind: u64, src: u64) -> u64 {
    unsafe {
        let node = if rd8(src + 4) == 2 { rd16(src + 150) as i16 as i64 as u64 } else { (id >> 33) & 0x7F };
        let rec = fn_54a90(node);
        if rec == 0 {
            fn_680cc(NAMES + 30776);
            return 0;
        }
        wr8(rec + 5, kind as u8);
        wr8(rec + 4, rd8(src + 4));
        wr16(rec + 150, rd16(src + 150));
        fn_54568((id >> 33) & 0x7F, rec)
    }
}

/// 0x45358: Adds a component of type 28 (class 130) for the record at `from` (node in bits 39:33, a byte in bits 31:24, a nibble
/// from the word at +4) to its node's records; 0 with a warning when a record cannot be taken.
#[unsafe(export_name = "rb_fn_45358")]
#[unsafe(link_section = ".text.fn_45358")]
#[inline(never)]
pub unsafe extern "C" fn build_class_130_component(from: u64) -> u64 {
    unsafe {
        let node = (from >> 33) & 0x7F;
        let rec = fn_54a90(node);
        if rec == 0 {
            fn_680cc(g!(-29032i32).wrapping_add(30280));
            return 0;
        }
        wr8(rec + 5, 130);
        let r = fn_54494(node, rec);
        if r == 0 {
            fn_680cc(g!(-29032i32).wrapping_add(30328), node);
            return 0;
        }
        wr8(r + 2, 1);
        wr64(r + 16, u64::MAX);
        wr8(r, 28);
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

/// 0x46af4: Adds an IOC4 component (type 41, with a second entry of type 42 at +72) for the widget at `id` under the record `src`,
/// which it marks (bit 4 of the byte at +9); `n` is the IOC4's number, whose word at +0x20008 of the block 4096 * `n` on from `id`
/// goes to the byte at +3. 0 with a warning when no record can be taken.
#[unsafe(export_name = "rb_fn_46af4")]
#[unsafe(link_section = ".text.fn_46af4")]
#[inline(never)]
pub unsafe extern "C" fn build_ioc4_component(id: u64, src: u64, n: u64) -> u64 {
    unsafe {
        // SGI keeps the arguments and the node on the stack across the call; volatile slots do too and save registers.
        let mut keep = MaybeUninit::<[u64; 4]>::uninit();
        let k = keep.as_mut_ptr() as *mut u64;
        k.sgi_write(id);
        k.add(1).sgi_write(src);
        k.add(2).sgi_write(n);
        let node = rd16(src + 32) as i16 as i64 as u64;
        k.add(3).sgi_write(node);
        let r = fn_54494(node, src);
        // Read before the test so the load fills the branch's delay slot.
        let src = k.add(1).sgi_read();
        if r == 0 {
            fn_680cc(g!(-29032i32).wrapping_add(29624), k.add(3).sgi_read());
            // Hidden, the zero is not returned as the record register, which would be kept in a saved register across the call.
            return opaque(0);
        }
        wr8(src + 9, rd8(src + 9) | 0x10);
        let n = k.add(2).sgi_read();
        let id = k.sgi_read();
        // The shift in assembler, as SGI's one instruction: Rust's 32-bit shift first narrows `n`.
        let shifted: u64;
        asm!("sll {o}, {i}, 12", o = out(reg) shifted, i = in(reg) n, options(pure, nomem, nostack));
        let word = rd32(id + shifted + 0x20008);
        let ones = opaque(u64::MAX);
        wr64(r + 16, ones);
        wr8(r + 2, 17);
        wr8(r, 41);
        wr8(r + 24, n as u8);
        wr8(r + 3, word as u8);
        let half = rd16(src + 32);
        wr16(r + 76, 0);
        wr32(r + 100, ones as u32);
        wr8(r + 96, 0);
        wr64(r + 88, ones);
        wr8(r + 74, 17);
        let top = opaque(id >> 24);
        wr8(r + 32, top as u8);
        wr16(r + 34, half);
        wr8(r + 72, 42);
        wr8(r + 75, 255);
        wr8(r + 104, top as u8);
        wr16(r + 106, half);
        r
    }
}

/// 0x46324: Adds a VGA graphics component (type 47, class 53) for the widget at `id` under the record `src`, with the bytes
/// `a2` (at +24) and `a3` (at +84), `id` at +64 and `src` at +72; its address word at +96 is built from the key 0x47b04 gives.
/// 0 with a warning when no record can be taken.
#[unsafe(export_name = "rb_fn_46324")]
#[unsafe(link_section = ".text.fn_46324")]
#[inline(never)]
pub unsafe extern "C" fn build_vga_component(id: u64, src: u64, a2: u64, a3: u64) -> u64 {
    unsafe {
        // SGI keeps the arguments on the stack across the calls; volatile slots do too and save registers.
        let mut keep = MaybeUninit::<[u64; 4]>::uninit();
        let k = keep.as_mut_ptr() as *mut u64;
        k.sgi_write(id);
        k.add(1).sgi_write(src);
        k.add(2).sgi_write(a2);
        k.add(3).sgi_write(a3);
        let node = rd16(src + 32) as i16 as i64 as u64;
        let r = fn_54494(node, src);
        if r == 0 {
            fn_680cc(g!(-29032i32).wrapping_add(29824), node);
            return opaque(0);
        }
        wr32(r + 28, u32::MAX);
        wr16(r + 34, node as u16);
        wr8(r, 47);
        wr8(r + 2, 53);
        let (src, a2, id, a3) = (k.add(1).sgi_read(), k.add(2).sgi_read(), k.sgi_read(), k.add(3).sgi_read());
        wr8(r + 84, a3 as u8);
        wr8(r + 24, a2 as u8);
        wr64(r + 72, src);
        wr64(r + 64, id);
        wr8(r + 32, (id >> 24) as u8);
        let key = fn_47b04((id >> 33) & 0x7F, (id >> 24) & 0xFF, a2, (id >> 23) & 1, a3);
        let bit = ((key >> 39) & 1) << 8;
        let unit = ((key >> 32) & 7) << 12;
        let base = if (key >> 35) & 3 == 0 { 0x2_0000 } else { 0x82_0000 };
        let (top, mid): (u64, u64);
        asm!("dsra32 {t}, {k}, 16", "dsll32 {t}, {t}, 1", "dsrl32 {m}, {k}, 8", "andi {m}, {m}, 0xff", "dsll {m}, {m}, 24",
            t = out(reg) top, m = out(reg) mid, k = in(reg) key, options(pure, nomem, nostack));
        wr64(r + 56, 0);
        wr16(r + 140, 0);
        wr16(r + 138, 0);
        wr16(r + 136, 0);
        wr64(r + 120, 0);
        wr64(r + 104, 0);
        wr8(r + 87, 0);
        wr64(r + 96, (unit + base + bit) | top.wrapping_add(mid).wrapping_add((-55i64 << 57) as u64));
        r
    }
}

/// The address `off` bytes above the stack pointer, formed fresh at each use. Valid for a frame the compiler puts at the stack
/// pointer: check the listing.
macro_rules! sp_at {
    ($frame:expr, $off:expr) => {{
        #[cfg(target_endian = "big")]
        {
            let v: u64;
            asm!("daddiu {v}, $sp, {o}", v = out(reg) v, o = const $off, options(nomem, nostack));
            v
        }
        // The little-endian build's frame need not sit at the stack pointer.
        #[cfg(target_endian = "little")]
        {
            ($frame as u64) + $off
        }
    }};
}

/// The string pool 0x10000 on from `NAMES`, where the text of the NIC and lock messages sits.
const NAMES2: u64 = 0xC000_0000_1FC8_6FA8;

unsafe extern "C" {
    fn fn_44e8c(id: u64) -> u64;
    fn fn_45208(dst: u64, src: u64, n: u64) -> u64;
    fn fn_45238(text: u64, key: u64, out: u64) -> u64;
    fn fn_45358(from: u64) -> u64;
    fn fn_45440(rec: u64);
    fn fn_49b84(rec: u64, name: u64) -> u64;
    fn fn_4ab14(id: u64, part: u64) -> u64;
    fn fn_50934(node: u64, size: u64) -> u64;
    fn fn_683b8(text: u64, end: u64, base: u64) -> u64;
}

/// Stores at +24 of the component the number in the "Laser" item of the NIC text at `nic`, using `out` as room for the item.
#[inline(always)]
unsafe fn take_nic_items(comp: u64, nic: u64, out: u64) {
    unsafe {
        fn_45238(nic, NAMES2 + 4896, out);
        wr64(comp + 24, fn_683b8(out, 0, 16));
    }
}

/// 0x4a324: Adds a TPU component for the widget at `id`: the class 130 component of 0x45358 with the widget's NIC text (read by
/// 0x49b84 from +92), whose "Laser" item is stored at +24 of the component and "Name" item at +153, and the text itself copied to
/// the node's heap and recorded at +56 of the component's record of kind 28. Returns the component, 0 when it cannot be added.
#[unsafe(export_name = "rb_fn_4a324")]
#[unsafe(link_section = ".text.fn_4a324")]
#[inline(never)]
pub unsafe extern "C" fn build_tpu_component(id: u64, flags: u64) -> u64 {
    unsafe {
        fn_45440(id);
        let comp = fn_45358(id);
        if comp == 0 {
            return 0;
        }
        let mut buf = MaybeUninit::<[u8; 1088]>::uninit();
        let nic = buf.as_mut_ptr() as u64;
        wr8(nic, 0);
        let status = fn_49b84(id + 92, nic);
        if status != 1 {
            fn_680cc(NAMES2 + 5224, status, status, nic);
        }
        if rd8(nic) == 0 {
            return comp;
        }
        if flags & 1 != 0 {
            fn_680cc(NAMES2 + 5272, (id >> 24) & 0xFF, nic);
        }
        take_nic_items(comp, nic, nic + 1024);
        fn_45238(nic, NAMES2 + 5216, nic + 1056);
        fn_45208(comp + 153, nic + 1056, 31);
        let sub = fn_58a88(comp, 0, 28);
        if sub == 0 {
            return comp;
        }
        let node = rd16(comp + 32) as i16 as i64 as u64;
        let heap = fn_50934(node, fn_675a0(nic) as i32 as i64 as u64);
        wr32(sub + 56, heap as u32);
        if heap == 0 {
            return comp;
        }
        fn_45208(at_node64(heap, node << 33), nic, 1024);
        comp
    }
}

/// 0x4adf4: Adds the component for the graphics widget at `id`: sets the low bits of the word at +36 (bits 27:24 of `id` in
/// bits 3:0, 0x3000), then by the widget's subsystem (bits 2:0 of the word at +100) takes 0x4ab14 (0) or adds an XTHD component
/// (1) with the NIC text 0x49b84 reads from +152, as 0x4a324 does for a TPU; any other subsystem prints a note and gives 0.
#[unsafe(export_name = "rb_fn_4adf4")]
#[unsafe(link_section = ".text.fn_4adf4")]
#[inline(never)]
pub unsafe extern "C" fn build_gfx_widget_component(id: u64, part: u64) -> u64 {
    unsafe {
        wr32(id + 36, (rd32(id + 36) & 0xFFFF_0FF0) | ((id >> 24) as u32 & 0xF) | 0x3000);
        match rd32(id + 100) & 7 {
            0 => return fn_4ab14(id, part),
            1 => {}
            _ => {
                fn_680cc(NAMES2 + 5168);
                return 0;
            }
        }
        let mut buf = MaybeUninit::<[u8; 1056]>::uninit();
        let nic = buf.as_mut_ptr() as u64;
        wr8(nic, 0);
        fn_49b84(id + 152, nic);
        let comp = fn_44e8c(id);
        if comp == 0 {
            return 0;
        }
        if rd8(nic) != 0 {
            take_nic_items(comp, nic, nic + 1024);
            fn_45238(nic, NAMES2 + 5216, nic + 1024);
            fn_45208(comp + 153, nic + 1024, 31);
            wr8(comp + 5, 105);
        }
        let sub = fn_58a88(comp, 0, 31);
        if sub == 0 {
            return comp;
        }
        let node = rd16(comp + 32) as i16 as i64 as u64;
        let heap = fn_50934(node, fn_675a0(nic) as i32 as i64 as u64);
        wr32(sub + 56, heap as u32);
        if heap == 0 {
            return comp;
        }
        fn_675c8(at_node64(heap, node << 33), nic);
        comp
    }
}

unsafe extern "C" {
    fn fn_040e0(microseconds: u64);
    fn fn_44f8c(ctx: u64, comp: u64, kind: u64, flags: u64);
    fn fn_450e4(id: u64, kind: u64) -> u64;
    fn fn_451e4(rec: u64);
}

/// 0x44f8c: Reads the NIC text of the board at `id` + 88 (0x49b84; any status but 1 is reported), and when it is not empty (and
/// `flags` has bit 0, says so) stores its "Laser" number at +24 of the component `comp`, its "Name" item at +153 and a copy of the
/// text on the node's heap, recorded at +56 of the component's record of kind `kind`.
#[unsafe(export_name = "rb_fn_44f8c")]
#[unsafe(link_section = ".text.fn_44f8c")]
#[inline(never)]
pub unsafe extern "C" fn read_gsn_nic(id: u64, comp: u64, kind: u64, flags: u64) {
    unsafe {
        // One frame holds the text, the two items and the slots SGI keeps its arguments and the record in across calls.
        let mut frame = MaybeUninit::<[u64; 144]>::uninit();
        let f = frame.as_mut_ptr() as *mut u64;
        f.add(136).sgi_write(id);
        f.add(137).sgi_write(kind);
        f.add(138).sgi_write(flags);
        (f as *mut u8).sgi_write(0);
        let status = fn_49b84(f.add(136).sgi_read() + 88, f as u64);
        let say = f.add(138).sgi_read() & 1;
        if status != 1 {
            fn_680cc(g!(-29016i32) + 5488, status, status, sp_at!(f, 0));
            return;
        }
        if (f as *mut u8).sgi_read() == 0 {
            return;
        }
        if say != 0 {
            fn_680cc(g!(-29016i32) + 5544, (f.add(136).sgi_read() >> 24) & 0xFF, sp_at!(f, 0));
        }
        fn_45238(sp_at!(f, 0), g!(-29016i32) + 4896, sp_at!(f, 1024));
        wr64(comp + 24, fn_683b8(sp_at!(f, 1024), 0, 16));
        fn_45238(sp_at!(f, 0), g!(-29016i32) + 5216, sp_at!(f, 1056));
        fn_45208(comp + 153, sp_at!(f, 1056), 31);
        let sub = fn_58a88(comp, 0, f.add(137).sgi_read() & 0xFF);
        f.add(139).sgi_write(sub);
        if sub == 0 {
            return;
        }
        let len = fn_675a0(f as u64) as i32 as i64 as u64;
        let heap = fn_50934(rd16s(comp + 32), len);
        wr32(f.add(139).sgi_read() + 56, heap as u32);
        if heap == 0 {
            return;
        }
        fn_45208(at_node64(heap, rd16s(comp + 32) << 33), sp_at!(f, 0), 1024);
    }
}

/// 0x4a068: Adds the GSN component for `id` (0x450e4; kind 29 for part 0xc104, else 30) and has 0x44f8c read its NIC while it
/// holds the lock the card's two boards share: this side raises its flag (+2592 for part 0xc104, else +2600 of `id`), writes
/// its side number (1 or 0) to the turn word (+2608) and waits up to 100 seconds for the other flag to drop or the turn to
/// change, printing a countdown when `flags` has bit 0. Returns the component, 0 when it cannot be added.
#[unsafe(export_name = "rb_fn_4a068")]
#[unsafe(link_section = ".text.fn_4a068")]
#[inline(never)]
pub unsafe extern "C" fn build_gsn_component(id: u64, part: u64, flags: u64) -> u64 {
    unsafe {
        fn_451e4(id);
        let kind = if part == 0xC104 { 29 } else { 30 };
        let comp = fn_450e4(id, kind);
        if comp == 0 {
            return comp;
        }
        let (mine, other, turn) = if part == 0xC104 { (id + 2592, id + 2600, id + 2608) } else { (id + 2600, id + 2592, id + 2608) };
        let gave = (part == 0xC104) as u32;
        wr32(mine, 1);
        wr32(turn, gave);
        fn_040e0(100_000);
        let mut left = 99i64;
        let mut i = 0;
        while i < 100 {
            if rd32(other) == 0 || (rd32(turn) != 0) != (gave != 0) {
                break;
            }
            fn_040e0(1_000_000);
            if flags & 1 != 0 {
                fn_680cc(POOL + 38064, left);
            }
            i += 1;
            left -= 1;
        }
        left = 99 - i;
        if left > 0 {
            if flags & 1 != 0 {
                fn_680cc(NAMES2 + if part == 0xC104 { 5328 } else { 5432 });
            }
            fn_44f8c(id, comp, kind, flags);
        } else {
            fn_680cc(NAMES2 + 5384);
        }
        wr32(mine, 0);
        comp
    }
}

unsafe extern "C" {
    fn fn_41fb8(a: u64, b: u64, n: u64) -> u64;
    fn fn_44d68(rec: u64);
    fn fn_49c90(src: u64, dst: u64);
    fn fn_49e48(addr: u64, parent: u64, slot: u64, kind: u64, with_class: u64) -> u64;
    fn fn_546c8(node: u64, rec: u64);
    fn fn_54898(node: u64, rec: u64);
    fn fn_62f48(hay: u64, needle: u64) -> u64;
    fn fn_67518(s: u64) -> u64;
    fn fn_697ec(node: u64, name: u64, dst: u64, dflt: u64, opts: u64) -> u64;
}

/// The pool 0x10000 below `POOL`: the environment variable names.
const LOW_POOL: u64 = 0xC000_0000_1FC6_EFA8;

/// 0x5f778: The first slot of `rec` whose byte at +0 is `kind` (0x58a88 from slot 0).
#[unsafe(export_name = "rb_fn_5f778")]
#[unsafe(link_section = ".text.fn_5f778")]
#[inline(never)]
pub unsafe extern "C" fn first_slot_by_kind(rec: u64, kind: u64) -> u64 {
    unsafe { fn_58a88(rec, 0, kind) }
}

/// 0x50cec: Follows the chain from `rec` and returns the first record whose doubleword at +24 is `key`, else 0. A record's
/// word at +0 is the next one's offset within the node whose number is bits 39:33 of the record's address; 0 ends the chain.
#[unsafe(export_name = "rb_fn_50cec")]
#[unsafe(link_section = ".text.fn_50cec")]
#[inline(never)]
pub unsafe extern "C" fn find_chained_record_by_key(rec: u64, key: u64) -> u64 {
    unsafe {
        let mut r = rec;
        while r != 0 {
            if rd64(r + 24) == key {
                return r;
            }
            let next = rd32(r);
            if next == 0 {
                break;
            }
            r = at_node(next, ((r >> 33) & 0x7F) << 33);
        }
        0
    }
}

/// 0x4f068: Adds the IP35 board record (class 17) of `node`: bits 31:28 of the hub word at +0x600000 of `id` at +7, the module
/// number (variable `LastModule`) at +14, the name text at +153, then the hub and memory bank records. 0 with a warning when no
/// record can be taken.
#[unsafe(export_name = "rb_fn_4f068")]
#[unsafe(link_section = ".text.fn_4f068")]
#[inline(never)]
pub unsafe extern "C" fn build_ip35_board_record(id: u64, _unused: u64, node: u64) -> u64 {
    unsafe {
        let rec = fn_54a90(node);
        if rec == 0 {
            fn_680cc(NAMES + 28584);
            return 0;
        }
        wr8(rec + 5, 17);
        fn_44d68(rec);
        let mut buf = MaybeUninit::<[u8; 8]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        wr8(rec + 7, ((rd64(id + 0x60_0000) >> 28) & 0xF) as u8);
        fn_697ec((id >> 33) & 0x7F, LOW_POOL + 1936, b, LOW_POOL + 3488, 0);
        wr16(rec + 14, fn_67518(b) as u16);
        fn_54898(id, rec);
        fn_546c8(id, rec);
        fn_58a88(rec, 0, 2);
        fn_675c8(rec + 153, NAMES + 28632);
        fn_54568(node, rec)
    }
}

/// 0x4a758: Adds the midplane board record (class 65) for the node of `id`, with a type 26 child, from the text block of `widget`'s
/// type 2 slot: up to ten bytes of the serial item go through 0x49c90 into the child and the laser number to +24 of the record.
/// 0 with a warning when no record can be taken.
#[unsafe(export_name = "rb_fn_4a758")]
#[unsafe(link_section = ".text.fn_4a758")]
#[inline(never)]
pub unsafe extern "C" fn build_midplane_component(id: u64, widget: u64) -> u64 {
    unsafe {
        let node = (id >> 33) & 0x7F;
        let rec = fn_54a90(node);
        if rec == 0 {
            fn_680cc(NAMES + 30072);
            return 0;
        }
        wr8(rec + 5, 65);
        let comp = fn_49e48(id, rec, 0, 26, 0);
        wr8(comp + 2, 0);
        wr8(rec + 23, rd8(rec + 23).wrapping_sub(1));
        let sub = fn_58a88(widget, 0, 2);
        if sub != 0 {
            let offset = rd32(sub + 80);
            if offset != 0 {
                let block = at_node(offset, (rd16(widget + 32) as i16 as i64 as u64) << 33);
                let found = fn_62f48(block, NAMES + 30120);
                if found != 0 {
                    let serial = fn_62f48(found, NAMES + 30136);
                    let mut buf = MaybeUninit::<[u8; 10]>::uninit();
                    let b = buf.as_mut_ptr() as *mut u8;
                    let mut n = 0;
                    while n < 10 {
                        let c = rd8(serial + 7 + n);
                        if c == b';' {
                            break;
                        }
                        b.add(n as usize).sgi_wr(c);
                        n += 1;
                    }
                    if n < 10 {
                        b.add(n as usize).sgi_wr(0);
                    }
                    fn_49c90(b as u64, comp + 56);
                    if serial != 0 {
                        let mpln = fn_62f48(serial, NAMES + 30144);
                        if mpln != 0 {
                            let laser = fn_62f48(mpln, NAMES + 30152);
                            if laser != 0 {
                                wr64(rec + 24, fn_683b8(laser + 6, 0, 16));
                            }
                        }
                    }
                }
            }
        }
        fn_54568(node, rec)
    }
}

/// 0x494a0: The board kind of a board text: each `Part` item's value is compared, nine bytes, with the 44 prefixes of the pool in
/// order and the first match sets the kind (the last item wins) or, for the twelfth, bit 7 of the byte at `flags`; an unmatched item
/// warns when no kind is set yet and sets 112. With `out` the `Name` item is copied to it. An empty text is kind 33.
#[unsafe(export_name = "rb_fn_494a0")]
#[unsafe(link_section = ".text.fn_494a0")]
#[inline(never)]
pub unsafe extern "C" fn identify_board_by_part_number(text: u64, flags: u64, out: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 96]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        if out != 0 {
            fn_675c8(b, POOL + 29096);
            fn_45238(text, b, b + 32);
            fn_675c8(out, b + 32);
        }
        if text == 0 || rd8(text) == 0 {
            return 33;
        }
        fn_675c8(b, POOL + 29104);
        let mut kind = 0;
        let mut rest = text;
        loop {
            wr8(b + 64, 0);
            rest = fn_45238(rest, b, b + 64);
            let mut k = 0;
            while k < 44 && fn_41fb8(b + 64, POOL + 29112 + 16 * k, 9) != 0 {
                k += 1;
            }
            if k == 11 {
                wr8(flags, rd8(flags) | 0x80);
            } else if k < 44 {
                // An empty asm in the arms stops LLVM turning the chain into .rodata tables the rebuild has no place for.
                kind = if k < 2 { 38 } else if k < 7 { if k < 4 { 33 } else { 34 } } else if k < 11 { [35, 41, 38, 42][k as usize - 7] } else if k < 18 { 33 }
                    else if k == 18 || k == 21 { 39 } else if k == 19 { asm!(""); 133 } else if k == 20 { asm!(""); 134 } else if k < 25 { 129 } else if k == 25 { 135 }
                    else if k == 26 { asm!(""); 114 } else if k == 27 { asm!(""); 113 } else if k == 28 { 117 } else if k < 32 { 118 } else if k < 43 { 113 } else { 115 };
            } else if kind == 0 {
                fn_680cc(POOL + 29816, b + 64);
                kind = 112;
            }
            if rest == 0 {
                return kind;
            }
        }
    }
}

/// The text pool 0x10000 above `NAMES`: graphics board names and the unknown-board warning.
const BOARD_NAMES: u64 = 0xC000_0000_1FC8_6FA8;

unsafe extern "C" {
    fn fn_44d7c(id: u64) -> u64;
    fn fn_4f068(id: u64, unused: u64, node: u64) -> u64;
    fn fn_4fbf0(rec: u64, value: u64);
    fn fn_50cec(rec: u64, key: u64) -> u64;
    fn fn_51f44(base: u64, index: u64, entry: u64, arg: u64, flag: *mut u32, seen: *mut u16) -> u64;
    fn fn_53fb0(node: u64, pool: u64, size: u64) -> u64;
    fn fn_57620(node: u64) -> u64;
    fn fn_58218(node: u64);
    fn fn_6017c(rec: u64, flags: u64);
    fn fn_62fe8(buf: u64, node: u64, len: u64, flags: u64) -> u64;
    fn fn_66b08(node: u64, a: u64, b: u64);
    fn fn_68ba0(node: u64) -> u64;
    fn fn_67868(node: u64);
    fn fn_671ec(hub: u64) -> u64;
}

/// 0x4ab14: Adds the board record of the graphics widget at `id` with part code `part`: sets the word at +36 as 0x4adf4 does, picks
/// the board kind (81, 83, 84, else 80 with a warning) and name from the code, reads the identity text (0x62fe8, or 0x49b84) and
/// keeps it in the type 10 slot's heap room. Code 0xc102 gives 0 unless the subsystem (bits 2:0 of the word at +100) is 0.
#[unsafe(export_name = "rb_fn_4ab14")]
#[unsafe(link_section = ".text.fn_4ab14")]
#[inline(never)]
pub unsafe extern "C" fn build_graphics_board(id: u64, part: u64) -> u64 {
    unsafe {
        wr32(id + 36, (rd32(id + 36) & 0xFFFF_0FF0) | ((id >> 24) as u32 & 0xF) | 0x3000);
        wr32(id + 36, rd32(id + 36) & 0x1_FFFF);
        wr32(id + 36, rd32(id + 36) | 0x0400_0000);
        let (kind, name, widget) = match part {
            0xC102 => {
                if rd32(id + 100) & 7 != 0 {
                    return 0;
                }
                (81, 5072, id + 152)
            }
            0xC003 => (83, 5080, id + 0x11098),
            0xC013 => (84, 5088, id + 0x10D8),
            _ => (80, 5096, 0),
        };
        let mut buf = MaybeUninit::<[u8; 1056]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        wr8(b, 0);
        if widget != 0 {
            let node = (id >> 33) & 0x7F;
            if rd64(0x9000_0000_1400_0000) & 0xF000 == 0x4000 || fn_68ba0(node) != 0 {
                fn_62fe8(b, node, 2048, 0);
            } else {
                fn_49b84(widget, b);
            }
        }
        let rec = fn_44d7c(id);
        if rec == 0 {
            return 0;
        }
        fn_675c8(rec + 153, BOARD_NAMES + name);
        wr8(rec + 5, kind);
        let slot = fn_58a88(rec, 0, 10);
        if slot != 0 {
            let room = fn_50934(rd16(rec + 32) as i16 as i64 as u64, fn_675a0(b) as i32 as i64 as u64);
            wr32(slot + 92, room as u32);
            if room != 0 {
                fn_675c8(at_node64(room, (rd16(rec + 32) as i16 as i64 as u64) << 33), b);
            }
        }
        if kind == 80 {
            fn_680cc(BOARD_NAMES + 5112, part, rd16(rec + 14) as i16 as i64 as u64, rd8(rec + 10) as u64);
        }
        rec
    }
}

/// 0x4f1a0: Adds the expansion brick at `node` (four at most) to the brick table with its host node, builds its board record,
/// and when the hub answers discovers its I/O and adds a child record (type 38) with a heap room; warns on each failure.
#[unsafe(export_name = "rb_fn_4f1a0")]
#[unsafe(link_section = ".text.fn_4f1a0")]
#[inline(never)]
pub unsafe extern "C" fn add_expansion_brick(node: u64) {
    unsafe {
        let pool = g!(-28944i32).wrapping_sub(0x8000);
        let count_at = g!(-28960i32) + 5412;
        let bricks = g!(-28928i32);
        fn_58218(node);
        let count = rd32(count_at) as i32 as i64;
        if count >= 4 {
            fn_680cc(pool + 8984);
            fn_680cc(pool + 9008, node);
            return;
        }
        let host = rd16(bricks + 574 + (count << 3) as u64) as i16 as i64 as u64;
        if host == !0 {
            fn_680cc(pool + 9040, node);
            return;
        }
        let hub = (node << 33).wrapping_add(0x9200_0000_0180_0000);
        let rec = fn_4f068(hub, 0, host);
        wr8(rec + 4, 2);
        fn_4fbf0(rec, node);
        wr16(rec + 150, host as u16);
        wr16(rec + 14, fn_57620(node) as u16);
        let module = fn_57620(node);
        fn_680cc(pool + 9080, rd16(rec + 150) as i16 as i64 as u64, node, module);
        let n = rd32(count_at) as i32 as i64;
        wr32(count_at, (n + 1) as u32);
        wr16(bricks + 572 + (n << 3) as u64, node as u16);
        wr32(bricks + 568 + (n << 3) as u64, 1);
        fn_67868(node);
        if fn_671ec(hub) == 0 {
            return;
        }
        fn_66b08(node, 0, 1);
        fn_6017c(rec, 0);
        let child = fn_54494(host, rec);
        if child == 0 {
            fn_680cc(pool + 9120, host);
            return;
        }
        wr8(child, 38);
        let room = fn_53fb0(host, 2, 32);
        wr32(child + 48, room as u32);
        if room as i32 == -1 {
            fn_680cc(pool + 9168, host);
        }
        wr16(child + 58, node as u16);
        wr16(child + 56, host as u16);
    }
}

/// The link word of the node `a`'s block at +0x2048 gives the base of a node's record directory; the word at +20 of the directory
/// of node `b` is the offset of its first record, or 0.
#[inline(always)]
unsafe fn directory_link(a: u64, b: u64) -> u32 {
    unsafe {
        let hub = KSEG.wrapping_add(a << 33);
        rd32((KSEG.wrapping_add(b << 33) | (rd64((hub | 0x2000) + 72) & OFFSET_MASK)) + 20)
    }
}

/// 0x51000: Finds a record of `node` (by `key` as 0x50d54 does, else the first of type 17) and its type 2 slot: 0 and the record
/// and slot stored through `rec_out` and `slot_out` (either may be 0) when both exist, else -1.
#[unsafe(export_name = "rb_fn_51000")]
#[unsafe(link_section = ".text.fn_51000")]
#[inline(never)]
pub unsafe extern "C" fn find_board_slot(node: u64, key: u64, rec_out: u64, slot_out: u64) -> u64 {
    unsafe {
        let link = directory_link(node, node);
        let head = if link == 0 { 0 } else { at_node(link, node << 33) };
        let rec = if key == !0 { fn_5442c(head, 17) } else { fn_50cec(head, key) };
        if rec == 0 {
            return !0;
        }
        let slot = fn_58a88(rec, 0, 2);
        if slot == 0 {
            return !0;
        }
        if rec_out != 0 {
            wr64(rec_out, rec);
        }
        if slot_out != 0 {
            wr64(slot_out, slot);
        }
        0
    }
}

/// 0x51bfc: Stores `v` at +24 of `rec` and at +16 of each of its components (a count at +23, 32-bit offsets from +36, within
/// the node of `rec`) whose type byte is 2.
#[unsafe(export_name = "rb_fn_51bfc")]
#[unsafe(link_section = ".text.fn_51bfc")]
#[inline(never)]
pub unsafe extern "C" fn set_units(rec: u64, v: u64) {
    unsafe {
        let mut n = rd8(rec + 23);
        wr64(rec + 24, v);
        let node_bits = ((rec >> 33) & 0x7F) << 33;
        let mut i = 0;
        while i < n {
            let comp = at_node(rd32(rec + 36 + 4 * i as u64), node_bits);
            if rd8(comp) == 2 {
                wr64(comp + 16, v);
                n = rd8(rec + 23);
            }
            i += 1;
        }
    }
}

/// 0x525b4: Adds the fat-tree router board for entry `index` of the 1024-byte entries at `base` through 0x51f44 (with `arg`, and
/// a zero count and room for 128 halfwords of routers met); warns with the doubleword at +40 of the entry when it cannot.
#[unsafe(export_name = "rb_fn_525b4")]
#[unsafe(link_section = ".text.fn_525b4")]
#[inline(never)]
pub unsafe extern "C" fn add_fat_tree_router_for_entry(base: u64, index: u64, arg: u64) {
    unsafe {
        let mut flag = c32!(0u32);
        let mut text = MaybeUninit::<[u16; 128]>::uninit();
        let entry = base + (index << 10);
        if fn_51f44(base, index, entry + 32, arg, &mut flag, text.as_mut_ptr() as *mut u16) == 0 {
            fn_680cc(g!(-28944i32).wrapping_add(31448), rd64(entry + 40));
        }
    }
}

/// 0x54130: The halfword of the first of the eight 4-byte entries of the table at +0xd6b70 of the pointer in `gp-0x7100` whose
/// byte at +0 is `code`; 32 when none is.
#[unsafe(export_name = "rb_fn_54130")]
#[unsafe(link_section = ".text.fn_54130")]
#[inline(never)]
pub unsafe extern "C" fn lookup_board_code(code: u64) -> u64 {
    unsafe {
        let mut p = g!(-28928i32).wrapping_add(0xD6B70);
        let end = p + 32;
        while p != end {
            if rd8(p) as u64 == code {
                return rd16(p + 2) as u64;
            }
            p += 4;
        }
        32
    }
}

unsafe extern "C" {
    fn fn_039f8() -> u64;
    fn fn_4f1a0(node: u64);
    fn fn_51db4(base: u64, index: u64, port: u64, state: *mut i32) -> u64;
    fn fn_51e88(base: u64, id: u64, entry: u64, code: u64) -> u64;
    fn fn_56e2c(node: u64, out: *mut u8) -> u64;
    fn fn_5fc7c(node: u64, cpu: u64) -> u64;
    fn fn_5fddc(node: u64, half: u64) -> u64;
    fn fn_54170(cpu: u64, board: u64, index: u64, flag: u64) -> u64;
    fn fn_51c74(entry: u64, rec: u64, a: u64, b: u64);
    fn fn_67d4c(fmt: u64, ...);
}

/// A halfword read as a signed number.
#[inline(always)]
unsafe fn rd16s(addr: u64) -> u64 {
    unsafe { rd16(addr) as i16 as i64 as u64 }
}

/// 0x51c74: Adds a router component for the board record `rec` of port entry `entry`: a child record (0x54494, linked into `rec`) of type 9 with the entry's
/// word at +8, `byte` at +24, `word` at +28 and its halfword at +6 at +56, all eight ports at +80 on unconnected, and an 88-byte block
/// (pool 2 of the node, 0x53fb0) at +48 that takes eight doublewords of the entry, every 16 bytes from +40. A message when either allocation fails.
#[unsafe(export_name = "rb_fn_51c74")]
#[unsafe(link_section = ".text.fn_51c74")]
#[inline(never)]
pub unsafe extern "C" fn build_router_component(entry: u64, rec: u64, word: u64, byte: u64) {
    unsafe {
        // `rec`, `word` and `byte` wait in stack slots across the calls, as in SGI's; registers would cost saves and restores.
        let mut keep = MaybeUninit::<[u64; 3]>::uninit();
        let k = keep.as_mut_ptr() as *mut u64;
        k.sgi_write(rec);
        k.add(1).sgi_write(word);
        k.add(2).sgi_write(byte);
        let node = rd16s(rec + 32);
        let c = fn_54494(node, rec);
        if c == 0 {
            fn_680cc(g!(-28944i32).wrapping_add(29424), node);
            return;
        }
        wr8(c + 2, 1);
        wr8(c + 1, 2);
        wr8(c, 9);
        wr8(c + 24, k.add(2).sgi_read() as u8);
        wr32(c + 28, k.add(1).sgi_read() as u32);
        wr64(c + 16, rd64(entry + 8));
        // -1 in a register kept across the call: the port marks and the allocation failure test both use it.
        let m1: i32;
        asm!("daddiu {m}, $zero, -1", m = out(reg) m1, options(pure, nomem, nostack));
        wr32(c + 56, rd16(entry + 6) as u32);
        let mut p = c;
        loop {
            p += 8;
            wr16(p + 72, m1 as u16);
            if p == c + 64 {
                break;
            }
        }
        wr32(c + 144, 0);
        let off = fn_53fb0(node, 2, 88) as i32;
        wr32(c + 48, off as u32);
        if off == m1 {
            fn_680cc(g!(-28944i32).wrapping_add(29480), node);
            return;
        }
        let mut dst = at_node64(off as i64 as u64, ((k.sgi_read() >> 33) & 0x7F) << 33);
        let mut src = entry;
        loop {
            src += 16;
            dst += 8;
            wr64(dst + 8, rd64(src + 24));
            if src == entry + 128 {
                break;
            }
        }
    }
}

/// 0x51f44: An entry with ports (bits 14:12 of the halfword at +6 of `rec`) walks the routers beside it that have fewer, each noted once in
/// `seen` (count in `count`), and returns the first board found. One without makes (0x51e88) a board of the first type 1 neighbour
/// of `kind` with bit 31 of +36 clear, or warns. 0 when none.
#[unsafe(export_name = "rb_fn_51f44")]
#[unsafe(link_section = ".text.fn_51f44")]
#[inline(never)]
pub unsafe extern "C" fn add_fat_tree_router_board(base: u64, index: u64, rec: u64, kind: u64, count: *mut u32, seen: *mut u16) -> u64 {
    unsafe {
        let ports = (rd16(rec + 6) >> 12) & 7;
        let mut port = rec;
        if ports != 0 {
            while port != rec + 128 {
                let n = rd16s(port + 32);
                if n != !0 && rd8(base + (n << 10) + 32) == 2 && rd8(port + 35) & 2 == 0 {
                    let known = rd32(count as u64) as i32;
                    if known >= 0 && !(0..known as usize).any(|i| rd16(seen as u64 + 2 * i as u64) == n as u16) {
                        let near = base + (n << 10);
                        wr16(seen as u64 + 2 * known as u64, n as u16);
                        wr32(count as u64, known as u32 + 1);
                        if (rd16(near + 38) >> 12) & 7 < ports {
                            let found = fn_51f44(base, index, near + 32, kind, count, seen);
                            if found != 0 {
                                return found;
                            }
                        }
                    }
                }
                port += 16;
            }
            return 0;
        }
        let from = base + (index << 10) + 32;
        let warning = g!(-28944i32).wrapping_add(31400);
        while port != rec + 128 {
            let n = rd16s(port + 32);
            if n != !0 {
                let near = base + (n << 10);
                if rd8(near + 32) == 1 && rd8(near + 40) as u64 == kind && rd32(near + 36) & 0x8000_0000 == 0 {
                    let r = fn_51e88(base, rd16s(near + 34), from, 51);
                    if r != 0 {
                        wr8(r + 16, kind as u8);
                        return r;
                    }
                    fn_67d4c(warning, rd16s(near + 34));
                }
            }
            port += 16;
        }
        0
    }
}

/// 0x52208: For each used port of entry `index` and each record 0x51db4 finds for it of `kind` with bit 31 of +36 clear, makes a router
/// board (0x51e88; a failure warns). Marks all but the first with bit 2 of +9 and returns the first, or 0.
#[unsafe(export_name = "rb_fn_52208")]
#[unsafe(link_section = ".text.fn_52208")]
#[inline(never)]
pub unsafe extern "C" fn add_meta_router_board(base: u64, index: u64, kind: u64) -> u64 {
    unsafe {
        let mut first = 0u64;
        let warning = g!(-28944i32).wrapping_add(31296);
        let entry = base + (index << 10);
        let mut port = 1u64;
        let mut at = entry;
        while at != entry + 128 {
            if rd16s(at + 64) != !0 {
                let mut cursor = (c32!(-1i32 as u32) as i32);
                loop {
                    let v = fn_51db4(base, index, port, &mut cursor);
                    if v == !0 {
                        break;
                    }
                    let near = base + (v << 10);
                    if rd8(near + 40) as u64 == kind && rd32(near + 36) & 0x8000_0000 == 0 {
                        let r = fn_51e88(base, rd16s(near + 34), entry + 32, 51);
                        if r == 0 {
                            fn_680cc(warning, rd16s(near + 34));
                        } else {
                            wr8(r + 16, kind as u8);
                            if first != 0 {
                                wr8(r + 9, rd8(r + 9) | 4);
                            } else {
                                first = r;
                            }
                        }
                    }
                }
            }
            at += 16;
            port += 1;
        }
        first
    }
}

/// 0x5236c: For each router beside entry `index` with a free link, once, searches its used ports through 0x51db4 for records of `kind`
/// with bit 31 of +36 clear and makes boards of them (code 52; a failure warns). Marks all but the first with bit 2 of +9; returns the first, or 0.
#[unsafe(export_name = "rb_fn_5236c")]
#[unsafe(link_section = ".text.fn_5236c")]
#[inline(never)]
pub unsafe extern "C" fn add_repeater_router_board(base: u64, index: u64, kind: u64) -> u64 {
    unsafe {
        let mut first = 0u64;
        let mut met = MaybeUninit::<[u32; 8]>::uninit();
        let met = met.as_mut_ptr() as *mut u32;
        let mut count = 0usize;
        let warning = g!(-28944i32).wrapping_add(31344);
        let entry = base + (index << 10);
        let mut at = entry;
        while at != entry + 128 {
            let n = rd16s(at + 64);
            if n != !0 && rd8(base + (n << 10) + 32) == 2 && rd8(at + 67) & 2 == 0 && !(0..count).any(|i| crate::hw::sgi_get(met.add(i)) == n as u32) {
                crate::hw::sgi_put(met.add(count), n as u32);
                count += 1;
                let router = base + (n << 10);
                let mut inner = router;
                let mut port = 1u64;
                while inner != router + 128 {
                    if rd16s(inner + 64) != !0 {
                        let mut cursor = (c32!(-1i32 as u32) as i32);
                        loop {
                            let v = fn_51db4(base, n, port, &mut cursor);
                            if v == !0 {
                                break;
                            }
                            let near = base + (v << 10);
                            if rd8(near + 40) as u64 == kind && rd32(near + 36) & 0x8000_0000 == 0 {
                                let r = fn_51e88(base, rd16s(near + 34), entry + 32, 52);
                                if r == 0 {
                                    fn_680cc(warning, rd16s(near + 34));
                                } else {
                                    wr8(r + 16, kind as u8);
                                    if first != 0 {
                                        wr8(r + 9, rd8(r + 9) | 4);
                                    } else {
                                        first = r;
                                    }
                                }
                            }
                        }
                    }
                    inner += 16;
                    port += 1;
                }
            }
            at += 16;
        }
        first
    }
}

/// 0x53e34: Fills in the clock and bus record `rec` from node `node`'s registers: the clock in MHz (+60), a bit set by a count (+62), the
/// PRId (+56), a word of bus fields (+58, bit 15 clear where SGI leaves stack leftovers) and (+64) half the clock when the PRId says 0x0f and
/// bit 0 of the fields is set with 1 to 4 in bits 5:3, else twice the clock over one more than those bits. Sets the byte at +1 to 2.
#[unsafe(export_name = "rb_fn_53e34")]
#[unsafe(link_section = ".text.fn_53e34")]
#[inline(never)]
pub unsafe extern "C" fn read_clock_record(node: u64, rec: u64) {
    unsafe {
        let window = g!(-32720i32).wrapping_add(node << 33);
        let clock = rd64(window + 112) / 1_000_000;
        let reg = rd32(window + 100);
        wr16(rec + 62, 1u32.wrapping_shl(((reg >> 16) & 7).wrapping_sub(1)) as u16);
        wr16(rec + 60, clock as u16);
        let prid = fn_039f8();
        let ports = (reg >> 19) & 7;
        let fields = ((reg >> 22) & 1) << 14 | ((reg >> 9) & 0xF) << 10 | ((reg >> 14) & 1) << 9 | ports << 5 | ((reg >> 25) & 0xF) << 1 | (reg >> 23) & 1;
        wr16(rec + 56, prid as u16);
        wr16(rec + 58, fields as u16);
        let mhz = rd16(rec + 60) as u32;
        if (prid >> 8) & 0xFF == 15 && fields & 1 != 0 && ports > 0 && ports < 5 {
            wr16(rec + 64, (mhz >> 1) as u16);
        } else {
            wr16(rec + 64, (mhz * 2 / (ports + 1)) as u16);
        }
        wr8(rec + 1, 2);
    }
}

/// 0x57864: Stores the node's start-up values in four register blocks the global pointer table names, after a read of one that nothing uses.
#[unsafe(export_name = "rb_fn_57864")]
#[unsafe(link_section = ".text.fn_57864")]
#[inline(never)]
pub unsafe extern "C" fn init_node_registers(node: u64) {
    unsafe {
        let n = node << 33;
        let a = g!(-31992i32).wrapping_add(n);
        let z = g!(-32016i32).wrapping_add(n);
        let b = g!(-32528i32).wrapping_add(n);
        // Hides the constant so the compiler derives 0xffffffff from the all-ones value, as SGI's does.
        let mut ones = !0u64;
        asm!("/* {0} */", inout(reg) ones, options(nomem, nostack, pure));
        wr64(a + 16, 1);
        wr64(a + 24, 0);
        wr64(g!(-31976i32).wrapping_add(n), g!(-31984i32));
        wr64(a + 32, 358);
        wr64(z.wrapping_sub(16376), 0);
        wr64(z.wrapping_sub(16368), 0);
        wr64(z.wrapping_sub(16352), 0);
        wr64(z.wrapping_sub(16344), 0);
        wr64(z.wrapping_sub(16336), 0);
        wr64(b + 16400, ones);
        wr64(a + 48, 0xFFFF_FFFF_A3FF_1990);
        wr64(a + 56, 0xC800);
        wr64(a + 256, 0);
        rd64(a + 288);
        wr64(a + 280, 0);
        wr64(b + 16456, ones >> 32);
    }
}

/// 0x59650: For each type 1 entry of the 1024-byte entries from `base` (count at +8) of `kind` with bit 31 of +36 set, adds an expansion
/// brick (0x4f1a0) when bit 16 is set, else the IP35 board record (0x4f068, type byte 2) of its node, set to that node (0x4fbf0).
#[unsafe(export_name = "rb_fn_59650")]
#[unsafe(link_section = ".text.fn_59650")]
#[inline(never)]
pub unsafe extern "C" fn add_flagged_node_boards(base: u64, kind: u64) {
    unsafe {
        let mut i = 0i64;
        while i < rd32(base + 8) as i32 as i64 {
            let e = base + ((i as u64) << 10);
            if rd8(e + 32) == 1 && rd8(e + 40) as u64 == kind && rd32(e + 36) & 0x8000_0000 != 0 {
                let id = rd16s(e + 34);
                if rd32(e + 36) & 0x1_0000 != 0 {
                    fn_4f1a0(id);
                } else {
                    let rec = fn_4f068(g!(-32680i32).wrapping_add(id << 33), 0, rd16s(base + 34));
                    wr8(rec + 4, 2);
                    fn_4fbf0(rec, id);
                }
            }
            i += 1;
        }
    }
}

/// 0x5a49c: For each type 1 entry of the 1024-byte entries from `base` (count at +8) with bit 28 of +36 clear, unpacks its node's lanes
/// (0x56e2c) and, when the first four are zero, sets bit 31 of +36.
#[unsafe(export_name = "rb_fn_5a49c")]
#[unsafe(link_section = ".text.fn_5a49c")]
#[inline(never)]
pub unsafe extern "C" fn mark_entries_without_lanes(base: u64) {
    unsafe {
        let mut i = 0i64;
        while i < rd32(base + 8) as i32 as i64 {
            let e = base + ((i as u64) << 10);
            if rd8(e + 32) == 1 && rd32(e + 36) & 0x1000_0000 == 0 {
                let mut lanes = MaybeUninit::<u64>::uninit();
                let p = lanes.as_mut_ptr();
                fn_56e2c(rd16s(e + 34), p as *mut u8);
                if crate::hw::sgi_get(p as *mut u32) == 0 {
                    wr32(e + 36, rd32(e + 36) | 0x8000_0000);
                }
            }
            i += 1;
        }
    }
}

/// 0x5bda4: Clears the node's two table doublewords for CPU pair `half` (0 or 1), sets the pair up (0x5fddc), then has 0x5fc7c update each of
/// its two CPUs whose processor register (+0x40, +0x48 of the window, 0x200000 on for pair 1) is not zero. Returns 0.
#[unsafe(export_name = "rb_fn_5bda4")]
#[unsafe(link_section = ".text.fn_5bda4")]
#[inline(never)]
pub unsafe extern "C" fn refresh_cpu_pair(node: u64, half: u64) -> u64 {
    unsafe {
        let n = node << 33;
        let table = if half == 0 { g!(-31896i32) } else { g!(-31904i32) };
        wr64(table.wrapping_add(n), 0);
        wr64(table.wrapping_add(n) + 8, 0);
        fn_5fddc(node, half);
        let window = g!(-32680i32).wrapping_add(n);
        let (lo, hi) = if half != 0 { (0x20_0040, 0x20_0048) } else { (0x40, 0x48) };
        let cpu = ((half as u32) << 1) as i32 as i64 as u64;
        if rd64(window + lo) != 0 {
            fn_5fc7c(node, cpu);
        }
        if rd64(window + hi) != 0 {
            fn_5fc7c(node, (cpu as u32).wrapping_add(1) as i32 as i64 as u64);
        }
        0
    }
}

/// 0x600d0: Sets the halfword at +4 of the type 2 slot of the node's first type 17 record to 155 when bits 13:12 of the doubleword at +296 of its
/// window are 0 or 1, else to 0.
#[unsafe(export_name = "rb_fn_600d0")]
#[unsafe(link_section = ".text.fn_600d0")]
#[inline(never)]
pub unsafe extern "C" fn set_slot_halfword(node: u64) {
    unsafe {
        let n = node << 33;
        let mode = (rd64(g!(-32432i32).wrapping_add(n) + 296) >> 12) & 3;
        // The window and mask in two instructions each, where the compiler's constants take three.
        let (window, mask): (u64, u64);
        asm!("daddiu {w}, $zero, -53", "dsll32 {w}, {w}, 25", "daddiu {m}, $zero, -1", "dsrl {m}, {m}, 24",
            w = out(reg) window, m = out(reg) mask, options(pure, nomem, nostack));
        let hub = window.wrapping_add(n);
        let link = rd32((hub | (rd64((hub | 0x2000) + 72) & mask)) + 20) as i32 as i64 as u64;
        let head = if link == 0 { 0 } else { window | (link.wrapping_add(n) & mask) };
        let slot = fn_5f778(fn_5442c(head, 17), 2);
        wr16(slot + 4, if mode <= 1 { 155 } else { 0 });
    }
}

/// 0x60510: Clears entry `index` of the table of the node `node`: the entry sits `index` strides (the doubleword at +0xa8 of the
/// node's window at +0x2000) past the table's start (+0x88), and gets the tag word the pointer table holds (slot -31720), a zero,
/// all ones and a zero in its first four doublewords.
#[unsafe(export_name = "rb_fn_60510")]
#[unsafe(link_section = ".text.fn_60510")]
#[inline(never)]
pub unsafe extern "C" fn init_table_entry(node: u64, index: u64) {
    unsafe {
        let base = (node << 33).wrapping_add(KSEG);
        // Two-instruction constants and one `ori`, as SGI's, where the compiler folds the window and mask into longer forms.
        let (table, ones, mask): (u64, u64, u64);
        asm!("ori {t}, {b}, 0x2000", "daddiu {o}, $zero, -1", "dsrl {m}, {o}, 24",
            t = out(reg) table, o = out(reg) ones, m = out(reg) mask, b = in(reg) base, options(pure, nomem, nostack));
        let stride = rd64(table + 0xa8);
        let entry = base | (rd64(table + 0x88).wrapping_add(index.wrapping_mul(stride)) & mask);
        let tag: u64;
        asm!("ld {v}, -31720($gp)", v = out(reg) tag, options(readonly, nostack, preserves_flags));
        wr64(entry + 32, 0);
        wr64(entry + 24, ones);
        wr64(entry + 16, 0);
        wr64(entry, tag);
    }
}

unsafe extern "C" {
    #[link_name = "fn_53208"]
    fn node_nibble(node: u64) -> i32;
}

/// A 32-bit load that keeps its sign-extended 64-bit result: Rust's own costs a move to widen.
#[inline(always)]
unsafe fn rd32s(addr: u64) -> u64 {
    unsafe {
        let v: u64;
        #[cfg(target_endian = "big")]
        asm!("lw {v}, 0({a})", v = out(reg) v, a = in(reg) addr, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            v = crate::hw::lw_at(addr);
        }
        v
    }
}

/// 0x4a4ec: Loads the word at +300 of the 64-byte entry that bits 2:0 of `index` select, from `base`, into `$at`, in the
/// return's delay slot; it returns nothing. Assembly: Rust cannot name `$at` or place the load there.
#[unsafe(export_name = "rb_fn_4a4ec")]
#[unsafe(link_section = ".text.fn_4a4ec")]
#[unsafe(naked)]
pub unsafe extern "C" fn entry_word_at_300(_base: u64, _index: u64) {
    core::arch::naked_asm!(
        ".set noreorder",
        ".set noat",
        "andi $1, $5, 7",
        "sll $1, $1, 6",
        "daddu $1, $4, $1",
        "jr $ra",
        "lw $1, 300($1)",
    )
}

/// 0x4f4f0: Sets the eight 8-byte entries of the crossbar pair table `table`: a halfword at +56 (`id` for the entry the node's
/// nibble names, `value` for the rest) and, for the rest, the byte at +58 and word at +60 copied from the source table `src`.
#[unsafe(export_name = "rb_fn_4f4f0")]
#[unsafe(link_section = ".text.fn_4f4f0")]
#[inline(never)]
pub unsafe extern "C" fn copy_port_entries(table: u64, id: u64, src: u64, value: u64) {
    unsafe {
        let special = table.wrapping_add(((node_nibble(id) - 8) as i64 as u64) << 3);
        let end = table + 64;
        let mut p = table;
        let mut q = src;
        loop {
            // Hides the two pointers' steps from the loop rewriter, which would index both from a count.
            p = opaque(p);
            q = opaque(q);
            if p == special {
                wr16(p + 56, id as u16);
            } else {
                wr16(p + 56, value as u16);
                wr8(p + 58, rd8(q + 58));
                wr32(p + 60, rd32(q + 60));
            }
            p += 8;
            q += 8;
            if p == end {
                break;
            }
        }
    }
}

/// The window and mask of node addresses, two instructions each where the compiler's constants take three.
#[inline(always)]
fn window_mask() -> (u64, u64) {
    let (window, mask): (u64, u64);
    unsafe {
        asm!("daddiu {w}, $zero, -53", "dsll32 {w}, {w}, 25", "daddiu {m}, $zero, -1", "dsrl {m}, {m}, 24",
            w = out(reg) window, m = out(reg) mask, options(pure, nomem, nostack));
    }
    (window, mask)
}

/// The offset of the first record in the directory of node `b`, as the table that node `a`'s block points to gives it: the word
/// at +20 (sign-extended) of the directory.
#[inline(always)]
unsafe fn directory_first(window: u64, mask: u64, a: u64, b: u64) -> u64 {
    unsafe {
        let table = rd64(((window + (a << 33)) | 0x2000) + 72);
        rd32s(((window + (b << 33)) | (table & mask)) + 20)
    }
}

/// 0x50d54: The record of type `kind` in the chain of `node`'s directory (the local node's when `node` is -1), or 0: with `key`
/// -1 the first of that type (0x5442c), else the one 0x50cec finds for `key`, when its byte at +5 is `kind`.
#[unsafe(export_name = "rb_fn_50d54")]
#[unsafe(link_section = ".text.fn_50d54")]
#[inline(never)]
pub unsafe extern "C" fn find_record_in_node(node: u64, kind: u64, key: u64) -> u64 {
    unsafe {
        let (window, mask) = window_mask();
        let head = if node == u64::MAX {
            let (a, b) = (fn_6b5d0(), fn_6b5d0());
            if directory_first(window, mask, a, b) == 0 {
                0
            } else {
                let (a, b, c) = (fn_6b5d0(), fn_6b5d0(), fn_6b5d0());
                window | (directory_first(window, mask, a, b).wrapping_add(c << 33) & mask)
            }
        } else {
            let link = directory_first(window, mask, node, node);
            if link == 0 { 0 } else { window | (link.wrapping_add(node << 33) & mask) }
        };
        if key == u64::MAX {
            fn_5442c(head, kind)
        } else {
            let rec = fn_50cec(head, key);
            if rec == 0 || rd8(rec + 5) as u64 != kind { 0 } else { rec }
        }
    }
}

/// The log area every node keeps from `0x20d0000` of its window: the word at +0 counts the bytes of the collected text from +4,
/// 256-byte lines for each depth start at +0x4004 and the formatted message at +0x4604.
const LOG_AREA: u64 = 0x9600_0000_020D_0000;

unsafe extern "C" {
    fn fn_3368c(buf: u64, fmt: u64, args: u64) -> u64;
}

/// 0x0ac34: Formats the message `fmt` with up to six further arguments into the local node's log area, then copies it onto the
/// line of the depth `level` (bit 4 of `level` is dropped; level 5 or bit 4 asks for the echo) after a `+` and two spaces per level,
/// cut to the line's room. With the echo, it appends each line from 0 to `level` to the collected text in the area, within 0x3fff
/// bytes, and clears the lines it takes.
#[unsafe(export_name = "rb_fn_0ac34")]
#[unsafe(link_section = ".text.fn_0ac34")]
#[inline(never)]
pub unsafe extern "C" fn log_message(level: u64, fmt: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64) {
    unsafe {
        // The area's address stays in one register across the calls, as SGI's does, instead of being rebuilt at each use.
        let la = opaque(LOG_AREA);
        let area = |node: u64| la | (node << 33);
        let args = [a2, a3, a4, a5, a6, a7];
        fn_3368c(area(fn_6b5d0()) + 0x4604, fmt, args.as_ptr() as u64);
        let flag = level & 0x10;
        let level = if flag != 0 { level & !0x10 } else { level };
        let echo = opaque(if level == 5 { 1 } else { flag });
        let line = area(fn_6b5d0()) + (level << 8);
        let mut at = line + 0x4004;
        if level != 0 {
            wr8(at, b'+');
            let pad = (level as i32).wrapping_mul(2) as i64;
            let mut done = 0;
            if pad > 0 {
                let mut p = at;
                loop {
                    p += 1;
                    wr8(p, b' ');
                    if p == at + pad as u64 {
                        break;
                    }
                }
                done = pad as u64;
            }
            at = at + done + 1;
        }
        let mut len = fn_675a0(area(fn_6b5d0()) + 0x4604) as i32;
        let line_end = area(fn_6b5d0()) + (level << 8);
        if (len as i64 + at.wrapping_sub(line_end) as i64) >= 0x4104 {
            len = opaque((area(fn_6b5d0()) + (level << 8)).wrapping_sub(at).wrapping_add(0x4103)) as i32;
        }
        fn_45208(at, area(fn_6b5d0()) + 0x4604, len as i64 as u64);
        wr8(at + len as i64 as u64, 0);
        if echo != 0 && (level as i64) >= 0 {
            let limit = ((level as i32).wrapping_add(1) as i64 as u64) << 8;
            let mut off = 0u64;
            loop {
                let src_line = off + area(fn_6b5d0());
                let src = src_line + 0x4004;
                let mut n = fn_675a0(src) as i32;
                if n != 0 {
                    if rd32(area(fn_6b5d0())) as i32 + n >= 0x4000 {
                        n = 0x3fff - rd32(area(fn_6b5d0())) as i32;
                    }
                    let (pos, base) = (fn_6b5d0(), fn_6b5d0());
                    fn_64be8(rd32s(area(pos)) + area(base) + 4, src, n as i64 as u64);
                    let word = area(fn_6b5d0());
                    wr32(word, (rd32(word) as i32 + n) as u32);
                    let (pos, base) = (fn_6b5d0(), fn_6b5d0());
                    wr8(rd32s(area(pos)) + area(base) + 4, 0);
                    wr8(src_line + 0x4004, 0);
                }
                off = opaque(off + 256);
                if off == limit {
                    break;
                }
            }
        }
    }
}

/// 0x44ca8: The unit of a board record: -1 for a null record or when 0x5f778 finds no component of kind 2 in it; else the halfword at
/// +32 of the record when bit 0 of the byte at +2 of the component is set, the byte at +24 of the component when not.
#[unsafe(export_name = "rb_fn_44ca8")]
#[unsafe(link_section = ".text.fn_44ca8")]
#[inline(never)]
pub unsafe extern "C" fn board_unit(rec: u64) -> i64 {
    unsafe {
        // `rec` waits in a stack slot across the call, as SGI's does in a saved register that holds the result as well.
        let mut keep = MaybeUninit::<u64>::uninit();
        keep.as_mut_ptr().sgi_write(rec);
        if rec != 0 {
            let c = fn_5f778(rec, 2);
            if c != 0 {
                return if rd8(c + 2) & 1 != 0 { rd16(keep.as_ptr().sgi_read() + 32) as i16 as i64 } else { rd8(c + 24) as i64 };
            }
        }
        -1
    }
}

/// 0x51db4: The next node (type 1) behind port `port` of entry `index`, directly or through the router at that port, as an entry
/// number; -1 when there is none. `*state` is the position of the last answer: -1 to start, a port of the router after that,
/// -2 once the direct node has been given. A router with bit 0 of its halfword at +38 set gives none.
#[unsafe(export_name = "rb_fn_51db4")]
#[unsafe(link_section = ".text.fn_51db4")]
#[inline(never)]
pub unsafe extern "C" fn next_node_behind_port(base: u64, index: u64, port: u64, state: *mut i32) -> u64 {
    unsafe {
        let v = rd16s(base + (index << 10) + (port << 4) + 48);
        if v == !0 {
            return !0;
        }
        let near = base + (v << 10);
        if rd8(near + 32) == 1 {
            if rd32(state as u64) as i32 == -2 {
                return !0;
            }
            crate::hw::sgi_put(state, -2);
            return v;
        }
        if rd16(near + 38) & 1 != 0 {
            return !0;
        }
        let st = rd32(state as u64) as i32;
        let mut k = 1i32;
        if st != -1 {
            if st >= 8 {
                return !0;
            }
            k = st + 1;
        }
        let mut at = near + ((k as i64 as u64) << 4);
        let end = near + 144;
        loop {
            // Stepped as SGI's walk is: the compiler would turn it into a count and a second pointer.
            asm!("/* {a} */", a = inout(reg) at, options(nomem, nostack, preserves_flags));
            let n = rd16s(at + 48);
            at += 16;
            if n != !0 && rd8(base + (n << 10) + 32) == 1 {
                crate::hw::sgi_put(state, k);
                return n;
            }
            if at == end {
                return !0;
            }
            k += 1;
        }
    }
}

/// 0x51e88: Makes a board record (0x54a90) for the entry `id`, of type `code`, from the entry at `entry` (its doubleword at +8, its
/// byte at +161 unless bit 0 of its halfword at +6 is set, and its halfword at +162), refines it with 0x51c74 for any code but 50
/// and adds it to the node's records (0x54568). 0 with a message when no record can be taken.
#[unsafe(export_name = "rb_fn_51e88")]
#[unsafe(link_section = ".text.fn_51e88")]
#[inline(never)]
pub unsafe extern "C" fn make_router_board(_base: u64, id: u64, entry: u64, code: u64) -> u64 {
    unsafe {
        // `id` waits in a stack slot across the calls, as in SGI's; a register costs a save and restore.
        let mut keep = MaybeUninit::<u64>::uninit();
        keep.as_mut_ptr().sgi_write(id);
        let rec = fn_54a90(id);
        if rec == 0 {
            fn_67d4c(g!(-28944i32).wrapping_add(29264));
            return 0;
        }
        wr8(rec + 5, code as u8);
        wr64(rec + 24, rd64(entry + 8));
        if rd16(entry + 6) & 1 == 0 {
            wr8(rec + 16, rd8(entry + 161));
        }
        wr16(rec + 14, rd16(entry + 162));
        if code != 50 {
            fn_51c74(entry, rec, 0, 0);
        }
        fn_54568(keep.as_ptr().sgi_read(), rec)
    }
}

/// 0x5fddc: Makes the board records of the two processors of side `half` of the IP35 board of `node` (-1 is the local node): finds the
/// board record (kind 17), then a processor record (0x54170) for each of the two whose register word is not zero. -1 with a message
/// when there is no board record, else 0.
#[unsafe(export_name = "rb_fn_5fddc")]
#[unsafe(link_section = ".text.fn_5fddc")]
#[inline(never)]
pub unsafe extern "C" fn build_board_cpu_records(node: u64, half: u64) -> i64 {
    unsafe {
        let node = node_or_local(node);
        let n = node << 33;
        // The window and mask are made once and shared by both address forms, as SGI's does.
        let (window, mask): (u64, u64);
        asm!("daddiu {w}, $zero, -53", "dsll32 {w}, {w}, 25", "daddiu {m}, $zero, -1", "dsrl {m}, {m}, 24",
            w = out(reg) window, m = out(reg) mask, options(pure, nomem, nostack));
        let blk = window.wrapping_add(n);
        let reg = rd64((blk | 0x2000) + 72) & mask;
        // `lw` in assembly: the sign extension is already in the load, and the compiler adds an instruction for it.
        let w: u64;
        #[cfg(target_endian = "big")]
        asm!("lw {w}, 20({p})", w = out(reg) w, p = in(reg) blk | reg, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            w = crate::hw::lw_at((blk | reg).wrapping_add(20));
        }
        let head = if w == 0 { 0 } else { window | (w.wrapping_add(n) & mask) };
        let board = fn_5442c(head, 17);
        let base = g!(-32680i32);
        if board == 0 {
            fn_680cc(g!(-28888i32).wrapping_add(32184), node);
            return -1;
        }
        let cpu = n.wrapping_add(if half == 0 { 0 } else { 0x20_0000 }).wrapping_add(base);
        let side: u64;
        asm!("sll {s}, {h}, 1", s = lateout(reg) side, h = in(reg) half, options(pure, nomem, nostack));
        if rd64(cpu + 64) != 0 {
            fn_54170(cpu, board, side, 0);
        }
        if rd64(cpu + 72) != 0 {
            fn_54170(cpu, board, side | 1, 0);
        }
        let zero: i64;
        asm!("move {z}, $zero", z = out(reg) zero, options(nomem, nostack, preserves_flags));
        zero
    }
}

unsafe extern "C" {
    fn fn_6b934(buf: u64, saved: u64) -> u64;
    fn fn_6b99c(saved: u64);
    fn fn_69728(byte: u64) -> u64;
    fn fn_64300(node: u64, name: u64, value: u64, scratch: u64, a4: u64, flag: u64) -> u64;
    fn fn_5b8c0(node: u64, mode: u64) -> u64;
}

/// The frame of `disable_cpus_after_exception`: the catch buffer with its saved word, then the format text and spilled slots.
#[repr(C)]
struct DisableFrame {
    catch: [u64; 13],
    saved: u64,
    text: [u8; 64],
    slots: [u64; 8],
}

/// 0x59764: For each of the `tbl[2]` node entries (1,024 bytes apiece) that is live (byte 0x20 is 1), has `kind` in byte 0x28
/// and bit 30 of word 0x24, finds the node's board record (kind 17) and clears bit 0 of each of its CPU slots (kind 1), whose
/// half-word 4 becomes 0x21. A board or slot with bit 0 clear or bit 1 set leaves the entry alone. Otherwise it reports that the
/// node's CPUs took an exception, zeroes two doublewords in each of two per-node tables, sets the four variables DisableA to
/// DisableD (0x64300) and walks the node's list. Returns 0, or -1 after one line when the catch point is reached.
#[unsafe(export_name = "rb_fn_59764")]
#[unsafe(link_section = ".text.fn_59764")]
#[inline(never)]
pub unsafe extern "C" fn disable_cpus_after_exception(tbl: u64, kind: u64) -> i64 {
    unsafe {
        let mut f = MaybeUninit::<DisableFrame>::uninit();
        let fp = f.as_mut_ptr();
        let catch = core::ptr::addr_of_mut!((*fp).catch) as u64;
        let saved = core::ptr::addr_of_mut!((*fp).saved);
        let text = core::ptr::addr_of_mut!((*fp).text) as u64;
        let slots = core::ptr::addr_of_mut!((*fp).slots) as *mut u64;
        if fn_6b934(catch, saved as u64) != 0 {
            fn_680cc(g!(-28888i32).wrapping_add(32000));
            fn_6b99c(saved.sgi_read());
            return -1;
        }
        let mut i = 0i32;
        let mut ent = tbl;
        if rd32(tbl + 8) as i32 > 0 {
            slots.add(7).sgi_write(kind);
            let names = g!(-28872i32);
            slots.add(4).sgi_write(names.wrapping_add(1784));
            slots.add(3).sgi_write(names.wrapping_add(1768));
            slots.add(2).sgi_write(names.wrapping_add(1752));
            slots.add(1).sgi_write(names.wrapping_add(1736));
            let msgs = g!(-28888i32);
            slots.sgi_write(msgs.wrapping_add(32168));
            slots.add(5).sgi_write(msgs.wrapping_add(32112));
            slots.add(6).sgi_write(msgs.wrapping_add(32056));
            loop {
                if rd8(ent + 0x20) == 1 && slots.add(7).sgi_read() == rd8(ent + 0x28) as u64 && rd32(ent + 0x24) & 0x4000_0000 != 0 {
                    let n = ((rd16(ent + 0x22) as i16 as i64) << 33) as u64;
                    let (window, mask): (u64, u64);
                    asm!("daddiu {w}, $zero, -53", "dsll32 {w}, {w}, 25", "daddiu {m}, $zero, -1", "dsrl {m}, {m}, 24",
                        w = out(reg) window, m = out(reg) mask, options(pure, nomem, nostack));
                    let blk = window.wrapping_add(n);
                    let reg = rd64((blk | 0x2000) + 72) & mask;
                    let w = rd32((blk | reg) + 20) as i32 as i64 as u64;
                    let head = if w == 0 { 0 } else { window | (w.wrapping_add(n) & mask) };
                    let board = fn_5442c(head, 17);
                    if board != 0 {
                        let flags = rd8(board + 9);
                        let mut skip = flags & 1 == 0 || flags & 2 != 0;
                        let mut s = fn_5f778(board, 1);
                        while s != 0 {
                            let b = rd8(s + 2);
                            if b & 1 == 0 || b & 2 != 0 {
                                skip = true;
                            } else {
                                wr8(s + 2, b & 0xFE);
                            }
                            wr16(s + 4, 0x21);
                            s = fn_58a88(board, s, 1);
                        }
                        if !skip {
                            fn_680cc(slots.add(6).sgi_read(), rd16(ent + 0x2e) as i16 as i64 as u64);
                            fn_680cc(slots.add(5).sgi_read());
                            let t1 = g!(-32680i32);
                            let nn = |e: u64| ((rd16(e + 0x22) as i16 as i64) << 33) as u64;
                            wr64(t1.wrapping_add(nn(ent)) + 0x50, 0);
                            wr64(t1.wrapping_add(nn(ent)) + 0x58, 0);
                            let t2 = g!(-32536i32);
                            wr64(t2.wrapping_add(nn(ent)) + 0x50, 0);
                            wr64(t2.wrapping_add(nn(ent)) + 0x58, 0);
                            let v = rd64(t1.wrapping_add(nn(ent)) + 0x108) & 0xFF;
                            let row = fn_69728(0x21);
                            fn_675f4(text, slots.sgi_read(), 0x21u64, v, row);
                            for k in 1..5 {
                                fn_64300(rd16(ent + 0x22) as i16 as i64 as u64, slots.add(k).sgi_read(), text, text, 0, 0);
                            }
                            fn_5b8c0(rd16(ent + 0x22) as i16 as i64 as u64, 1);
                        }
                    }
                }
                i += 1;
                if i >= rd32(tbl + 8) as i32 {
                    break;
                }
                ent += 0x400;
            }
        }
        fn_6b99c(saved.sgi_read());
        0
    }
}

unsafe extern "C" {
    fn fn_3d814(name: *const u8) -> u64;
}

/// The reader's place in the text: the cursor, the start of the token last read and one pushed-back character.
#[repr(C)]
pub struct TokenText {
    cursor: *const u8,
    _pad: u64,
    start: *const u8,
    /// 0: none; -1: the text is used up; else the character the next read starts with.
    pushback: i32,
    too_long: u8,
}

/// What `register_number` gives for a name that is no register.
const NO_REGISTER: u64 = u64::MAX;

/// The register a name of at most three characters stands for in the monitor's expressions, or `NO_REGISTER`.
#[inline(always)]
fn register_number(b: &[u8; 32]) -> u64 {
    let (b0, c1, c2, c3) = (b[0], b[1], b[2], b[3]);
    let d = (c1 as u64).wrapping_sub(48);
    if c2 == 0 {
        let v = match (b0 as u32) << 8 | c1 as u32 {
            0x4154 | 0x6174 => 1,
            0x6670 | 0x7338 => 30,
            0x6770 => 28,
            0x6a70 => 25,
            0x7063 => 32,
            0x7261 => 31,
            0x7370 => 29,
            _ => NO_REGISTER,
        };
        if v != NO_REGISTER {
            return v;
        }
        let (max, base) = match b0 {
            b'a' => (7, 4),
            b'k' => (1, 26),
            b'r' => (9, 0),
            b's' => (7, 16),
            b't' => (3, 12),
            b'v' => (1, 2),
            _ => return NO_REGISTER,
        };
        if d <= max {
            return d + base;
        }
        if b0 == b't' && d.wrapping_sub(8) < 2 {
            return d + 16;
        }
    } else if c3 == 0 {
        let e = (c2 as u64).wrapping_sub(48);
        if b0 == b't' && c1 == b'a' && e < 4 {
            return e + 8;
        }
        if b0 == b'r' && d < 10 && e < 10 && d * 10 + e < 32 {
            return d * 10 + e;
        }
    }
    NO_REGISTER
}

/// 0x3ded4: Reads the next token of a monitor expression into `out` and returns its kind: 412-422 two-character operators, 423-437
/// the letter (or "pi") before a colon, 438 the end of the text, 439 a bad token, 440 a number or single-quoted constant, 441 double-quoted
/// text or an unknown name, 442 a register (number, then its name at +8); a known symbol's value is its own kind, as is any other character.
#[unsafe(export_name = "rb_fn_3ded4")]
#[unsafe(link_section = ".text.fn_3ded4")]
#[inline(never)]
pub unsafe extern "C" fn read_expression_token(out: *mut u64, text: *mut TokenText) -> u64 {
    unsafe {
        let mut p = crate::hw::sgi_get(core::ptr::addr_of!((*text).cursor) as *const u64) as *const u8;
        let held = crate::hw::sgi_get(core::ptr::addr_of!((*text).pushback));
        let kind = 'done: {
            if held < 0 {
                crate::hw::sgi_put(out, 0);
                break 'done 0;
            }
            let mut c = held as i64 as u64;
            if held == 0 {
                c = crate::hw::sgi_get(p) as u64;
                if c != 0 {
                    p = p.add(1);
                }
            } else {
                crate::hw::sgi_put(core::ptr::addr_of_mut!((*text).pushback), 0);
            }
            if c == 32 || c == 9 || c == 10 {
                loop {
                    let d = crate::hw::sgi_get(p);
                    c = 0;
                    if d == 0 {
                        break;
                    }
                    p = p.add(1);
                    if d != 32 && d != 9 && d != 10 {
                        c = d as u64;
                        break;
                    }
                }
            }
            if c == 0 || c == 35 {
                crate::hw::sgi_put(out, 438);
                crate::hw::sgi_put(core::ptr::addr_of_mut!((*text).pushback), -1);
                break 'done 438;
            }
            crate::hw::sgi_put(core::ptr::addr_of_mut!((*text).start) as *mut u64, p.sub(1) as u64);
            let mut buf = MaybeUninit::<[u8; 32]>::uninit();
            let buf = buf.as_mut_ptr() as *mut u8;
            if c == 34 || c == 39 {
                let mut len = 0usize;
                loop {
                    let ch = crate::hw::sgi_get(p);
                    if ch == 0 {
                        break;
                    }
                    p = p.add(1);
                    if ch as u64 == c {
                        break;
                    }
                    let mut v = ch;
                    if ch == b'\\' {
                        v = 0;
                        if crate::hw::sgi_get(p) != 0 {
                            v = crate::hw::sgi_get(p);
                            p = p.add(1);
                        }
                        v = match v {
                            b'b' => 8,
                            b't' => 9,
                            b'n' => 10,
                            b'f' => 12,
                            b'r' => 13,
                            b'0'..=b'7' => {
                                let mut n = v - b'0';
                                for _ in 0..2 {
                                    let d = crate::hw::sgi_get(p);
                                    if d == 0 {
                                        break;
                                    }
                                    p = p.add(1);
                                    if !(b'0'..=b'7').contains(&d) {
                                        p = p.sub(1);
                                        break;
                                    }
                                    n = n.wrapping_mul(8).wrapping_add(d - b'0');
                                }
                                n
                            }
                            _ => v,
                        };
                    }
                    *buf.add(len) = v;
                    len += 1;
                    if len == 32 {
                        crate::hw::sgi_put(out, 439);
                        break 'done 439;
                    }
                }
                if c == 39 {
                    if len > 8 {
                        crate::hw::sgi_put(out, 439);
                        break 'done 439;
                    }
                    let mut v = 0u64;
                    for i in 0..len {
                        v = v << 8 | *buf.add(i) as u64;
                    }
                    crate::hw::sgi_put(out, v);
                    break 'done 440;
                }
                *buf.add(len) = 0;
                fn_675c8(out as u64, buf as u64);
                break 'done 441;
            }
            let next = crate::hw::sgi_get(p);
            if next != 0 {
                p = p.add(1);
            }
            let op = match (c, next) {
                (60, 60) => 414,
                (60, 61) => 420,
                (62, 62) => 415,
                (62, 61) => 421,
                (61, 61) => 418,
                (33, 61) => 419,
                (43, 43) => 416,
                (45, 45) => 417,
                (38, 38) => 413,
                (124, 124) => 412,
                (36, 102) => 422,
                _ => 0,
            };
            if op != 0 {
                crate::hw::sgi_put(out, op);
                break 'done op;
            }
            let word = |c: u64| c == 95 || (c | 32).wrapping_sub(97) < 26 || c.wrapping_sub(48) < 10;
            if !word(c) {
                crate::hw::sgi_put(out, c);
                crate::hw::sgi_put(core::ptr::addr_of_mut!((*text).pushback), next as i32);
                break 'done c;
            }
            *buf = c as u8;
            let mut len = 1usize;
            let mut ch = next as u64;
            while word(ch) {
                *buf.add(len) = ch as u8;
                len += 1;
                ch = crate::hw::sgi_get(p) as u64;
                if ch != 0 {
                    p = p.add(1);
                }
                if len == 32 {
                    crate::hw::sgi_put(out, 439);
                    wr32(core::ptr::addr_of_mut!((*text).pushback) as u64, -1i32 as u32);
                    wr8(core::ptr::addr_of_mut!((*text).too_long) as u64, 1);
                    break 'done 439;
                }
            }
            *buf.add(len) = 0;
            let b = &*(buf as *const [u8; 32]);
            if ch == 58 && len <= 2 {
                let k = if len == 2 {
                    if b[0] == b'p' && b[1] == b'i' { 437 } else { 439 }
                } else {
                    match b[0] {
                        b'E' => 436,
                        b'H' => 434,
                        b'L' => 433,
                        b'P' => 435,
                        b'b' => 432,
                        b'c' => 427,
                        b'h' => 423,
                        b'i' => 424,
                        b'm' => 425,
                        b'n' => 430,
                        b'p' => 428,
                        b's' => 429,
                        b'u' => 426,
                        b'w' => 431,
                        _ => 439,
                    }
                };
                crate::hw::sgi_put(out, k);
                break 'done k;
            }
            crate::hw::sgi_put(core::ptr::addr_of_mut!((*text).pushback), ch as i32);
            if b[0].wrapping_sub(b'0') < 10 {
                let mut end = c64!(0u64);
                let mut v = fn_683b8(buf as u64, &mut end as *mut u64 as u64, 0);
                let mut e = c64!(end) as *const u8;
                let shift = match *e {
                    b'G' | b'g' => 30,
                    b'M' | b'm' => 20,
                    b'K' | b'k' => 10,
                    _ => 0,
                };
                if shift != 0 {
                    v <<= shift;
                    e = e.add(1);
                }
                if *e == 0 {
                    crate::hw::sgi_put(out, v);
                    break 'done 440;
                }
                crate::hw::sgi_put(out, 439);
                break 'done 439;
            }
            let n = register_number(b);
            if n != NO_REGISTER {
                crate::hw::sgi_put(out, n);
                fn_675c8(out as u64 + 8, buf as u64);
                break 'done 442;
            }
            fn_45208(out as u64, buf as u64, 31);
            let v = fn_3d814(buf);
            if v == 0 {
                break 'done 441;
            }
            crate::hw::sgi_put(out, v);
            v
        };
        crate::hw::sgi_put(core::ptr::addr_of_mut!((*text).cursor) as *mut u64, p as u64);
        kind
    }
}
