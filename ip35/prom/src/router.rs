//! The router subsystem (see subsystems.tsv): the network vector register accessors, the router port report and the
//! router record walks. Scenarios are in tools/ip27prom-diff/scenarios_ip35_router1.py and scenarios_ip35_router_2.py.

use core::arch::asm;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// A word of the PROM's data: how many times a vector write polls for each wait.
const WRITE_POLLS: u64 = 0xC000_0000_1FD5_1F14;
/// The same for a vector read.
const READ_POLLS: u64 = 0xC000_0000_1FD5_1F10;
/// The vector registers of node 0 at the start of their window; a node's are `node << 33` further on.
const VECTOR: u64 = 0x9200_0000_01E0_C000;
const BUSY: u64 = 1 << 63;
const FAILED: u64 = 1 << 62;
const REG_MASK: u64 = 0xFF_FFF8;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

unsafe extern "C" {
    fn fn_20864(timeout: u64, delay: u64);
    fn fn_20920(v: u64) -> u64;
    fn fn_20950(base: u64, node: i64, target: i64, depth: i32, route: u64, skip: u64) -> i64;
    fn fn_20e6c(w: u64, n: u64, v: u64) -> u64;
    fn fn_218dc(fmt: u64, node: u64);
    fn fn_23368(fmt: u64);
    fn fn_27444(w: u64, n: u64) -> u64;
    fn fn_27484(w: u64) -> u64;
    fn fn_27b70(code: i64) -> u64;
    fn fn_3d28c() -> u64;
    fn fn_2f744(addr: u64, len: u64) -> u64;
    fn fn_58268(port: u64, route: u64) -> u64;
    fn fn_58714(route: u64, a1: u64, reg: u64, value: u64) -> i64;
    fn fn_5875c(route: u64, a1: u64, reg: u64, out: u64) -> i64;
    fn fn_5c3c4(deadline: u64) -> u64;
    fn fn_67d4c(fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b79c(microseconds: u64);
}

/// The value, hidden from the optimizer so that it stays one register the accesses are displacements from.
#[inline(always)]
fn opaque(v: u64) -> u64 {
    let r: u64;
    unsafe { core::arch::asm!("/* {0} */", inlateout(reg) v => r, options(pure, nomem, nostack, preserves_flags)) };
    r
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

/// 0x163a4: Writes `value` to register `reg` of the chip `route` leads to through the vector registers of node `node`,
/// waiting for an idle command word and for the reply, up to eight tries. 0, -1 (status bit 63 set), -3 (not this write's
/// reply), -4 to -6 (reply codes) or -7 (timed out); -2 stays the result of a later good try once a reply had bit 62 set.
#[unsafe(export_name = "rb_fn_163a4")]
#[unsafe(link_section = ".text.fn_163a4")]
#[inline(never)]
pub unsafe extern "C" fn vector_write_register(route: u64, node: u64, space: u64, reg: u64, value: u64) -> i64 {
    unsafe {
        let ni = opaque(VECTOR.wrapping_add(node << 33));
        let reg = reg & REG_MASK;
        let cmd = reg | (space << 32) | (123 << 40) | 1;
        let mut result = 0;
        let mut tries = 0;
        loop {
            rd64(ni + 0x38);
            if (rd64(ni + 0x20) as i64) < 0 {
                return -1;
            }
            let polls = rd32(WRITE_POLLS) as i32;
            'retry: {
                let mut reply = 0;
                if polls > 0 {
                    let mut i = 0;
                    while (rd64(ni) as i64) < 0 {
                        i += 1;
                        if i == polls {
                            fn_6b79c(100);
                            break 'retry;
                        }
                    }
                } else if polls == 0 {
                    fn_6b79c(100);
                    break 'retry;
                }
                wr64(ni + 0x10, value);
                wr64(ni + 8, route);
                wr64(ni, cmd);
                if polls > 0 {
                    let mut i = 0;
                    loop {
                        fn_6b79c(100);
                        reply = rd64(ni + 0x20);
                        if (reply as i64) < 0 {
                            break;
                        }
                        i += 1;
                        if i >= rd32(WRITE_POLLS) as i32 {
                            break;
                        }
                    }
                    if i == rd32(WRITE_POLLS) as i32 {
                        break 'retry;
                    }
                }
                if reply & FAILED != 0 {
                    result = -2;
                    break 'retry;
                }
                let code = reply & 7;
                if code.wrapping_sub(4) < 3 {
                    return -(code as i64);
                }
                if code == 1 && (reply >> 40) & 0x7FF == 123 && (reply >> 32) & 0xFF == space && reply & REG_MASK == reg {
                    return result;
                }
                return -3;
            }
            tries += 1;
            if tries == 8 {
                return -7;
            }
        }
    }
}

/// 0x1663c: Reads register `reg` of the chip `route` leads to into `*out` as 0x163a4 writes one, with the data coming
/// back at +0x30 (poisoned first). The results are the same, but bit 62 in the reply is -2 at once.
#[unsafe(export_name = "rb_fn_1663c")]
#[unsafe(link_section = ".text.fn_1663c")]
#[inline(never)]
pub unsafe extern "C" fn vector_read_register(route: u64, node: u64, space: u64, reg: u64, out: *mut u64) -> i64 {
    unsafe {
        let ni = opaque(VECTOR.wrapping_add(node << 33));
        let reg = reg & REG_MASK;
        let cmd = reg | (space << 32) | (456 << 40);
        let mut tries = 0;
        loop {
            rd64(ni + 0x38);
            if (rd64(ni + 0x20) as i64) < 0 {
                return -1;
            }
            let polls = rd32(READ_POLLS) as i32;
            'retry: {
                let mut reply = 0;
                if polls > 0 {
                    let mut i = 0;
                    while (rd64(ni) as i64) < 0 {
                        i += 1;
                        if i == polls {
                            fn_6b79c(100);
                            break 'retry;
                        }
                    }
                } else if polls == 0 {
                    fn_6b79c(100);
                    break 'retry;
                }
                wr64(ni + 0x30, 0xDEAD_BEEF_DEAD_BEEF);
                wr64(ni + 8, route);
                wr64(ni, cmd);
                if polls > 0 {
                    let mut i = 0;
                    loop {
                        fn_6b79c(100);
                        reply = rd64(ni + 0x20);
                        if (reply as i64) < 0 {
                            break;
                        }
                        i += 1;
                        if i >= rd32(READ_POLLS) as i32 {
                            break;
                        }
                    }
                    if i == rd32(READ_POLLS) as i32 {
                        break 'retry;
                    }
                }
                if reply & FAILED != 0 {
                    return -2;
                }
                let code = reply & 7;
                if code.wrapping_sub(4) < 3 {
                    return -(code as i64);
                }
                if code == 0 && (reply >> 40) & 0x7FF == 456 && (reply >> 32) & 0xFF == space && reply & REG_MASK == reg {
                    wr64(out as u64, rd64(ni + 0x30));
                    return 0;
                }
                return -3;
            }
            tries += 1;
            if tries == 8 {
                return -7;
            }
        }
    }
}

/// 0x168d4: Prints the local status of the router `route` leads to (register 0 bits 27:12 must be 0x3017) and a row for
/// each of its eight ports (registers 0x20, 0x28 and 0x88 of the port's block), clearing the first two after each row.
/// A failed vector access prints its error text and ends the report.
#[unsafe(export_name = "rb_fn_168d4")]
#[unsafe(link_section = ".text.fn_168d4")]
#[inline(never)]
pub unsafe extern "C" fn report_router_port_counters(route: u64) {
    unsafe {
        let mut head = 0u64;
        let mut r = fn_5875c(route, 0, 0, &mut head as *mut u64 as u64);
        if r >= 0 {
            if (head >> 12) & 0xFFFF != 0x3017 {
                fn_680cc(0xC000_0000_1FC8_9330, head >> 32);
                return;
            }
            fn_680cc(0xC000_0000_1FC8_9350, (head >> 32) & 0xF);
            fn_680cc(0xC000_0000_1FC8_9370);
            let mut port = 2u64;
            while port < 10 {
                let blk = ((port & 1) << 11) | ((port & 0xE) << 15);
                let (mut a, mut b, mut c) = (0u64, 0u64, 0u64);
                r = fn_5875c(route, 0, blk | 0x88, &mut a as *mut u64 as u64);
                if r < 0 {
                    break;
                }
                r = fn_5875c(route, 0, blk | 0x20, &mut b as *mut u64 as u64);
                if r < 0 {
                    break;
                }
                r = fn_5875c(route, 0, blk | 0x28, &mut c as *mut u64 as u64);
                if r < 0 {
                    break;
                }
                fn_680cc(
                    0xC000_0000_1FC8_93C0u64,
                    port - 1,
                    (head >> (32 + 2 * port)) & 3,
                    (a >> 33) & 1,
                    (a >> 32) & 1,
                    (a >> 28) & 0xF,
                    (a >> 24) & 0xF,
                    (a >> 16) & 0xFF,
                    (a >> 8) & 0xFF,
                    a & 0xFF,
                    c >> 32,
                    c & 0xFFFF_FFFF,
                    b >> 32,
                    b & 0xFFFF_FFFF,
                );
                r = fn_58714(route, 0, blk | 0x20, 0);
                if r < 0 {
                    break;
                }
                r = fn_58714(route, 0, blk | 0x28, 0);
                if r < 0 {
                    break;
                }
                port += 1;
            }
            if port == 10 {
                return;
            }
        }
        let text = fn_27b70(r);
        fn_680cc(0xC000_0000_1FC8_9310, text);
    }
}

/// 0x1f32c: Stores at `b + 52` how far the low byte of the byte sum (0x2f744) of 80 bytes at `a` is above that of `b`,
/// wrapping, and returns it (256 when equal). The store is made twice, whole and then as a byte, as SGI's code does.
#[unsafe(export_name = "rb_fn_1f32c")]
#[unsafe(link_section = ".text.fn_1f32c")]
#[inline(never)]
pub unsafe extern "C" fn record_checksum_delta(a: u64, b: u64) -> u64 {
    unsafe {
        let sum_a = fn_2f744(a, 80) & 0xFF;
        let sum_b = fn_2f744(b, 80) & 0xFF;
        let delta = if sum_b < sum_a { sum_a - sum_b } else { sum_a + 256 - sum_b };
        wr32(b + 52, delta as u32);
        wr32(b + 52, delta as u32 & 0xFF);
        delta
    }
}

/// 0x208e8: Starts the timeout the record's word at +24 holds, if any (0x20864, no delay), then returns the interrupt
/// key check (0x5c3c4) on the deadline at +32.
#[unsafe(export_name = "rb_fn_208e8")]
#[unsafe(link_section = ".text.fn_208e8")]
#[inline(never)]
pub unsafe extern "C" fn poll_record_timeout(rec: u64) -> u64 {
    unsafe {
        let kept = rec;
        let timeout = rd64(rec + 24);
        if timeout != 0 {
            fn_20864(timeout, 0);
        }
        fn_5c3c4(core::ptr::read_volatile(&kept) + 32)
    }
}

/// 0x20920: Reverses the order of the hexadecimal digits of `v`: the lowest becomes the highest of the result.
#[unsafe(export_name = "rb_fn_20920")]
#[unsafe(link_section = ".text.fn_20920")]
#[inline(never)]
pub unsafe extern "C" fn reverse_hex_digits(v: u64) -> u64 {
    let mut v = v;
    let mut out = 0;
    while v != 0 {
        out = (out << 4) | (v & 0xF);
        v >>= 4;
    }
    out
}

/// 0x20950: Searches the 1,024-byte router records at `base` (a neighbour halfword per port at +64 to +176) from `node`
/// for `target` through records whose byte at +32 is 2, `depth` deep at most; 0x58268 adds each step to `route` and `*skip`
/// counts down the routes to pass first. Returns the route or -1.
#[unsafe(export_name = "rb_fn_20950")]
#[unsafe(link_section = ".text.fn_20950")]
#[inline(never)]
pub unsafe extern "C" fn find_router_route(base: u64, node: i64, target: i64, depth: i32, route: u64, skip: u64) -> i64 {
    unsafe {
        let next = depth.wrapping_sub(1);
        let mut seen = core::mem::MaybeUninit::<[i32; 8]>::uninit();
        let seen = seen.as_mut_ptr() as *mut i32;
        let mut count = 0;
        let mut port = 8;
        let mut at = base.wrapping_add((node as u64) << 10).wrapping_add(176);
        let stop = at.wrapping_sub(128);
        while at != stop {
            let other = rd16(at) as i16 as i64;
            if other == target {
                let left = (lw(skip) as i32).wrapping_sub(1);
                wr32(skip, left as u32);
                if left == -1 {
                    return fn_58268(port, route) as i64;
                }
            }
            let mut i = 0;
            while i < count && *seen.add(i) as i64 != other {
                i += 1;
            }
            if i == count {
                *seen.add(count) = other as i32;
                count += 1;
                if depth > 1 && rd8(base.wrapping_add((other as u64) << 10) + 32) == 2 {
                    let there = fn_58268(port, route);
                    let found = fn_20950(base, other, target, next, there, skip);
                    if found != -1 {
                        return found;
                    }
                }
            }
            at = at.wrapping_sub(16);
            port -= 1;
        }
        -1
    }
}

/// 0x2353c: 1 when the halfwords at +0 and +2 of `rec` are equal, else 0.
#[unsafe(export_name = "rb_fn_2353c")]
#[unsafe(link_section = ".text.fn_2353c")]
#[inline(never)]
pub unsafe extern "C" fn first_halfwords_equal(rec: u64) -> bool {
    unsafe { rd16(rec) == rd16(rec + 2) }
}

/// 0x20ad0: Finds the shortest route from `node` to `target` over the router records at `base`, trying depths 1 to 14
/// with 0x20950 and `skip` routes passed, and returns it with its hexadecimal digits reversed (0x20920). -1 when the
/// nodes are the same or no route is found, 0 when `skip` is 0 and `node`'s link leads to `target`. The skip count is
/// taken as 32 bits; SGI's code compares the whole register in one test, which only differs for a count past 32 bits.
#[unsafe(export_name = "rb_fn_20ad0")]
#[unsafe(link_section = ".text.fn_20ad0")]
#[inline(never)]
pub unsafe extern "C" fn find_shortest_route(base: u64, node: i64, target: i64, skip: i32) -> i64 {
    unsafe {
        if node == target {
            return -1;
        }
        let mut node = node;
        let rec = base.wrapping_add((node as u64) << 10);
        if rd8(rec + 32) == 1 {
            node = rd16(rec + 48) as i16 as i64;
            if node < 0 {
                return -1;
            }
        }
        if target == node && skip == 0 {
            return 0;
        }
        if rd8(base.wrapping_add((node as u64) << 10) + 32) == 1 {
            return -1;
        }
        let mut left = core::mem::MaybeUninit::<u64>::uninit();
        let left = left.as_mut_ptr() as *mut i32;
        let mut depth = 1;
        loop {
            wr32(left as u64, skip as u32);
            let found = fn_20950(base, node, target, depth, 0, left as u64);
            depth += 1;
            if found != -1 {
                return fn_20920(found as u64) as i64;
            }
            if (lw(left as u64) as i32) < skip || depth == 15 {
                return -1;
            }
        }
    }
}

/// 0x20be4: Checks the channel dependency graph of the routers for a cycle. `table` holds a byte of channel bits for
/// each of nine ports of each node and `links` a halfword for each channel; from port `port` of `node` it follows each
/// set channel to the neighbour's port and returns -1 (after a message) on reaching the entry `start` again, else 0
/// with the entry as it was. A trace is printed at each step when the PROM's debug word is set.
#[unsafe(export_name = "rb_fn_20be4")]
#[unsafe(link_section = ".text.fn_20be4")]
#[inline(never)]
pub unsafe extern "C" fn check_route_deadlock(base: u64, node: i64, port: i64, depth: i64, start: u64, table: u64, links: u64) -> i64 {
    unsafe {
        let debug = g!(-31536);
        let rec = base.wrapping_add((node as u64) << 10);
        let indent = (depth as i32).wrapping_mul(3) as i64;
        if lw(debug) != 0 {
            let pool = g!(-31560);
            fn_67d4c(pool + 23536, indent, pool + 11232, node, rd16(rec + 34) as i16 as i64, port, depth);
        }
        let index = (node as u64).wrapping_mul(9).wrapping_add(port as u64);
        let entry = table.wrapping_add(index);
        let channels = rd8(entry);
        if lw(debug) != 0 {
            fn_67d4c(g!(-31560) + 23624, channels as u64);
        }
        let mut bits = (channels as u32 & !1u32.unchecked_shl((port as u32).wrapping_sub(1))) as u8;
        wr8(entry, bits);
        if bits == 0 {
            wr8(entry, channels);
            return 0;
        }
        let mut at = rec + 16;
        let mut link = links.wrapping_add(index.wrapping_mul(9).wrapping_add(1) << 1);
        let mut i = 0u32;
        while bits != 0 {
            let bit = 1u32.unchecked_shl(i);
            if bit & bits as u32 != 0 {
                wr8(entry, (bits as u32 & !bit) as u8);
                if lw(debug) != 0 {
                    let pool = g!(-31560);
                    fn_67d4c(pool + 23648, indent, pool + 11232, rd16(link) as i16 as i64);
                    fn_67d4c(g!(-31560) + 23688, (i + 1) as u64, rd8(entry) as u64);
                }
                let next = rd16(at + 48) as i16 as i64;
                let next_rec = base.wrapping_add((next as u64) << 10);
                let next_port = rd8(at + 50) as u64;
                if rd8(next_rec + 32) == 2 {
                    if start == next_rec.wrapping_add(next_port << 4).wrapping_add(48) {
                        fn_680cc(g!(-31560) + 23592);
                        return -1;
                    }
                    let next_entry = table.wrapping_add((next as u64).wrapping_mul(9)).wrapping_add(next_port);
                    if rd8(next_entry) != 0 && check_route_deadlock(base, next, next_port as i64, (depth as i32).wrapping_add(1) as i64, start, table, links) != 0 {
                        return -1;
                    }
                }
            }
            bits = rd8(entry);
            i += 1;
            at += 16;
            link += 2;
        }
        wr8(entry, channels);
        0
    }
}

/// 0x21934: Compares two records: when bit 0 of the halfwords at +6 differs, the mask of the bit whose number the PROM
/// keeps in a word of its data; else the halfwords at +2 exclusive-ored.
#[unsafe(export_name = "rb_fn_21934")]
#[unsafe(link_section = ".text.fn_21934")]
#[inline(never)]
pub unsafe extern "C" fn compare_router_records(a: u64, b: u64) -> i64 {
    unsafe {
        if (rd16(a + 6) ^ rd16(b + 6)) & 1 != 0 {
            // The word is a bit number under 32; the unchecked shift is one `sllv`, where a masked one adds an `andi`.
            return 1u32.unchecked_shl(lw(g!(-31528) + 7244) as u32) as i32 as i64;
        }
        opaque(*((a + 2) as *const i16) as u64) as i64 ^ (*((b + 2) as *const i16) as i64)
    }
}

/// 0x229bc: Fills a word of `out` for each of the records at `base` (the word at +8 counts them): -1 unless the byte at
/// +32 is 2 (and, with the PROM's flag word clear, bit 0 of the halfword at +38 is clear), else the halfword at +34 shifted
/// right by 7, or by the amount a word of the PROM's data holds when the flag word is clear.
#[unsafe(export_name = "rb_fn_229bc")]
#[unsafe(link_section = ".text.fn_229bc")]
#[inline(never)]
pub unsafe extern "C" fn fill_router_id_table(base: u64, out: u64) {
    unsafe {
        if lw(base + 8) <= 0 {
            return;
        }
        let flag = lw(g!(-31576));
        let shift = lw(g!(-31528) + 7244) as u32;
        let mut rec = base;
        let mut out = out;
        let mut i = 0;
        loop {
            let mut value = -1;
            if rd8(rec + 32) == 2 && (flag != 0 || rd16(rec + 38) & 1 == 0) {
                let id = rd16(rec + 34) as i16 as i32;
                value = if flag != 0 { id >> 7 } else { id >> (shift & 31) };
            }
            wr32(out, value as u32);
            i += 1;
            if i >= lw(base + 8) {
                return;
            }
            rec += 1024;
            out += 4;
        }
    }
}

/// The string pool as the PROM forms its address, and an empty string and a newline from the pool before it.
const POOL: u64 = 0xC000_0000_1FC7_6FA8;
const EMPTY: u64 = 0xC000_0000_1FC7_1B88;
const NEWLINE: u64 = 0xC000_0000_1FC6_F3EC;
/// Node 0's window of the tables, read directly on the PROM's own hub; they lie 0x1000 and 0x2000 on.
const TABLES: u64 = 0x9200_0000_0168_0000;

/// One table of `count` values for 0x16c4c, four to a line: each is read directly at `at` + 8 for each, or through
/// 0x5875c at `reg` + 8 for each on a hub, or on a router built from one nibble of each of eight port registers.
#[inline(always)]
unsafe fn print_table(route: u64, direct: bool, hub: bool, at: u64, reg: u64, nibble_reg: u64, count: u32) -> Result<(), i64> {
    unsafe {
        let mut j = 0u32;
        while j < count {
            let mut v = 0u64;
            if direct {
                v = rd64(TABLES + at + 8 * j as u64);
            } else if hub {
                let r = fn_5875c(route, 0, reg + 8 * j as u64, &mut v as *mut u64 as u64);
                if r < 0 {
                    return Err(r);
                }
            } else {
                let mut k = 2u64;
                let mut m = 0;
                while m < 8 {
                    let mut t = 0u64;
                    let blk = ((k & 1) << 11) | ((k & 0xE) << 15) | nibble_reg;
                    let r = fn_5875c(route, 0, 8 * j as u64 + blk, &mut t as *mut u64 as u64);
                    if r < 0 {
                        return Err(r);
                    }
                    v = fn_20e6c(v, m, t & 0xF);
                    m += 1;
                    k += 1;
                }
            }
            let col = j & 3;
            let prefix = if col == 0 { POOL + 12440 } else { EMPTY };
            let suffix = if col == 3 { NEWLINE } else { POOL + 12444 };
            fn_680cc(POOL + 12424, prefix, j as u64, v & 0xFFFF_FFFF, suffix);
            j += 1;
        }
        Ok(())
    }
}

/// 0x16c4c: Prints the routing tables of the hub the PROM runs on (`vector` zero: the registers read directly) or of the
/// chip the route 0x3d28c returns leads to, as 128 and then 1 or 16 values, four to a line. A chip that does not
/// answer as a hub is a router, whose second table reads eight nibbles at a time. The first argument is not used.
#[unsafe(export_name = "rb_fn_16c4c")]
#[unsafe(link_section = ".text.fn_16c4c")]
#[inline(never)]
pub unsafe extern "C" fn print_route_tables(_unused: u64, vector: u64) {
    unsafe {
        let mut route = 0;
        let mut direct = true;
        let mut hub = true;
        if vector != 0 {
            route = fn_3d28c();
            const ID: u64 = 0x9000_0000_1400_0000;
            // The PROM reads this register three times, as SGI's code does.
            if rd64(ID) & 0xF000 == 0x4000 {
                let name = if rd64(ID) & 0xF000 == 0x4000 {
                    POOL + 4416
                } else if rd64(ID) & 0xF000 == 0x8000 {
                    POOL + 4424
                } else {
                    POOL + 4432
                };
                fn_680cc(POOL + 4384, name);
                return;
            }
            let mut head = 0u64;
            let r = fn_5875c(route, 0, 0x60_0000, &mut head as *mut u64 as u64);
            if r < 0 {
                let text = fn_27b70(r);
                fn_680cc(POOL + 12352, text);
                return;
            }
            direct = false;
            hub = (head >> 12) & 0xFFFF == 0x3012;
        }
        let name = if hub { POOL + 12408 } else { POOL + 12416 };
        fn_680cc(POOL + 12384, name);
        let mut r = print_table(route, direct, hub, 0x1000, 0x68_1000, 0x200, 128);
        if r.is_ok() {
            fn_680cc(POOL + 12448, name);
            let count = if direct || hub { 1 } else { 16 };
            r = print_table(route, direct, hub, 0x2000, 0x68_2000, 0x100, count);
            if r.is_ok() {
                if count & 3 != 0 {
                    fn_680cc(NEWLINE);
                }
                return;
            }
        }
        let text = fn_27b70(r.unwrap_err());
        fn_680cc(POOL + 12352, text);
    }
}

/// 0x26e04: 1 when the bytes at +0 and +1 of `p` are equal, else 0.
#[unsafe(export_name = "rb_fn_26e04")]
#[unsafe(link_section = ".text.fn_26e04")]
#[inline(never)]
pub unsafe extern "C" fn first_bytes_equal(p: u64) -> bool {
    unsafe { rd8(p) == rd8(p + 1) }
}

/// 0x270ac: Clears the bytes at +0 and +1 of `p`.
#[unsafe(export_name = "rb_fn_270ac")]
#[unsafe(link_section = ".text.fn_270ac")]
#[inline(never)]
pub unsafe extern "C" fn clear_first_two_bytes(p: u64) {
    unsafe {
        wr8(p, 0);
        wr8(p + 1, 0);
    }
}

/// 0x23184: Fills `out` with running products: `out[0]` is 1, `out[i + 1]` is `out[i]` times the number of the eight words
/// of 36-byte record `i` whose bits 5:4 are 2, for the PROM's count word less one records.
#[unsafe(export_name = "rb_fn_23184")]
#[unsafe(link_section = ".text.fn_23184")]
#[inline(never)]
pub unsafe extern "C" fn compute_strides(out: u64) {
    unsafe {
        let n = lw(g!(-31576)) as i32;
        wr32(out, 1);
        if n < 2 {
            return;
        }
        let mut rec = g!(-31536);
        let mut prod = 1i32;
        let mut i = 1;
        while i < n {
            let mut count = 0i32;
            let mut w = rec + 12;
            while w != rec + 44 {
                if (rd32(w) >> 4) & 3 == 2 {
                    count += 1;
                }
                w += 4;
            }
            prod = prod.wrapping_mul(count);
            wr32(out + 4 * i as u64, prod as u32);
            rec += 36;
            i += 1;
        }
    }
}

/// 0x233cc: Bit mask of the links of router record `index` that lead to a type-2 record with another doubleword at +8,
/// the same nibble in bits 11:8 of the halfword at +6 and the entry's flag bit 4 clear.
#[unsafe(export_name = "rb_fn_233cc")]
#[unsafe(link_section = ".text.fn_233cc")]
#[inline(never)]
pub unsafe extern "C" fn link_mask(base: u64, index: i64) -> u64 {
    unsafe {
        let rec = base.wrapping_add((index as u64) << 10);
        let mut mask = 0u64;
        let mut bit = 7u32;
        let mut e = rec;
        while e != rec - 128 {
            let n = rd16(e + 144) as i16 as i64;
            if n != -1 {
                let other = base.wrapping_add((n as u64) << 10);
                if rd8(other) == 2
                    && rd64(other + 8) != rd64(rec + 8)
                    && rd8(e + 147) & 0x10 == 0
                    && (rd16(rec + 6) >> 8) & 0xF == (rd16(other + 6) >> 8) & 0xF
                {
                    mask = (mask | 1 << bit) & 0xFF;
                }
            }
            e -= 16;
            bit = bit.wrapping_sub(1);
        }
        mask
    }
}

/// 0x20e8c: Walks the hop string `route` from router record `node`, setting in each router passed the table entry that
/// leads to `target` (a word at +72 or +584 in the first, packed nibbles at +196 or +708 beyond) and reporting one that
/// differs. Stores the route back through `rev_out` and the last record's id through `end_out`, each when not null.
#[unsafe(export_name = "rb_fn_20e8c")]
#[unsafe(link_section = ".text.fn_20e8c")]
#[inline(never)]
pub unsafe extern "C" fn set_route_entries(
    base: u64, node: u64, target: u64, route: u64, rev_out: u64, end_out: u64, long_form: u64, _unused: u64,
) {
    unsafe {
        let len = fn_27484(route);
        let rec = base.wrapping_add(node << 10);
        if len == 0 {
            if rev_out != 0 {
                wr64(rev_out, 0);
            }
            if end_out != 0 {
                wr32(end_out, rd16(rec + 48) as i16 as i32 as u32);
            }
            return;
        }
        let port0 = rd8(rec + 50) as u64;
        let mut nbi = rd16(rec + 48) as i16 as i64 as u64;
        let id = rd16(rec + 34) as i16 as i64 as u64;
        let n0 = fn_27444(route, 0);
        let want = (n0.wrapping_sub(port0) as i64 + if n0 < port0 { 8 } else { 0 }) as i32;
        let meta = (target as i32 >> 7) as i64 as u64;
        let (entry, text, idx);
        if meta as i32 == (id as i32 >> 7) {
            idx = target & 0x7F;
            text = g!(-31560) + 17456;
            entry = rec + 72 + 4 * idx;
        } else {
            idx = meta;
            text = g!(-31560) + 17464;
            entry = rec + 584 + 4 * (meta as u32 as u64);
        }
        let cur = lw(entry) as i32;
        if cur == 15 {
            wr32(entry, want as u32);
            if lw(g!(-31536)) != 0 {
                fn_67d4c(g!(-31560) + 17472, node, rd64(rec + 64), id, text, idx, want as i64);
            }
        } else if cur != want {
            fn_680cc(g!(-31560) + 17528, node, rd64(rec + 64), id, text, idx);
        }
        let mut nb = base.wrapping_add(nbi << 10);
        let mut at = if rd8(nb + 32) != 1 { nb + 48 + (fn_27444(route, 0) << 4) } else { nb + 48 };
        let how = g!(-31560) + if long_form == 0 { 17624 } else { 17632 };
        let mut back = port0;
        let mut i = 0;
        while i + 1 < len {
            let far = rd8(at + 2) as u64;
            back = fn_58268(far, back);
            let v = fn_27444(route, i + 1);
            let step = (v.wrapping_sub(far) as i64 + if v < far { 8 } else { 0 }) as i32;
            let inp = if long_form == 0 { fn_27444(route, i) } else { fn_27444(back, 1) } as i32;
            let id2 = rd16(nb + 34) as i16 as i64 as u64;
            let (e, t, x);
            if meta as i32 != (id2 as i32 >> 7) && rd8(nb + 36) == 0 {
                e = nb + 708 + 4 * (meta as u32 as u64);
                t = g!(-31560) + 17464;
                x = meta;
            } else {
                e = nb + 196 + 4 * (target & 0x7F);
                t = g!(-31560) + 17456;
                x = target & 0x7F;
            }
            let slot = (inp - 1) as i64 as u64;
            let cur = fn_27444(rd32(e) as u64, slot) as i32;
            if cur == 15 {
                let packed = fn_20e6c(rd32(e) as u64, slot, step as i64 as u64);
                wr32(e, packed as u32);
                if lw(g!(-31536)) != 0 {
                    fn_67d4c(g!(-31560) + 17648, nbi, rd64(nb + 40), id2, t, x, how, inp as i64 as u64, step as i64);
                }
            } else if cur != step {
                fn_680cc(g!(-31560) + 17712, nbi, rd64(nb + 40), id2, t, x, how, inp as i64 as u64, cur as i64, step as i64);
            }
            nbi = rd16(at) as i16 as i64 as u64;
            nb = base.wrapping_add(nbi << 10);
            at = if rd8(nb + 32) != 1 { nb + 48 + (fn_27444(route, i + 1) << 4) } else { nb + 48 };
            i += 1;
        }
        if end_out != 0 {
            wr32(end_out, rd16(at) as i16 as i32 as u32);
        }
        if rev_out != 0 {
            wr64(rev_out, back);
        }
    }
}

/// 0x21368: Traces the ports of a route from record `a` to `b` through the next-hop table, marking each port used and
/// storing `d`'s id, then adds the link of `b` that leads to `d`. Returns the ports packed one nibble each (first hop
/// low), or 240 after a message. One board arrangement gets a fixed route.
#[unsafe(export_name = "rb_fn_21368")]
#[unsafe(link_section = ".text.fn_21368")]
#[inline(never)]
pub unsafe extern "C" fn trace_route_ports(
    base: u64, a: i64, b: i64, c: u64, d: u64, next_hop: u64, used_ports: u64, ids: u64,
) -> u64 {
    unsafe {
        let rec_a = base.wrapping_add((a as u64) << 10);
        let rec_b = base.wrapping_add((b as u64) << 10);
        let rec_c = base.wrapping_add(c << 10);
        let rec_d = base.wrapping_add(d << 10);
        let mut port_in = rd8(rec_c + 50) as u64;
        let id_a = rd16(rec_a + 34) as i16 as i32;
        let id_b = rd16(rec_b + 34) as i16 as i32;
        let shift = if lw(g!(-31576)) == 0 { lw(g!(-31528) + 7244) as u32 } else { 7 };
        let same_group = id_a.wrapping_shr(shift) == id_b.wrapping_shr(shift);
        let kind_a = rd8(rec_a + 193);
        let same_kind = kind_a == rd8(rec_b + 193);
        if lw(g!(-31536)) != 0 {
            fn_67d4c(g!(-31608) + 21920);
        }
        let mut route = 0u64;
        let mut cur = a;
        if a != b {
            loop {
                if lw(g!(-31536)) != 0 {
                    fn_67d4c(g!(-31560) + 9408, cur as u64);
                }
                if cur == -1 {
                    fn_23368(g!(-31608) + 21952);
                    return 240;
                }
                let rec = base.wrapping_add((cur as u64) << 10);
                let ty = rd8(rec + 32);
                let barred = ty == 2 && lw(g!(-31576)) == 0 && rd16(rec + 38) & 1 != 0;
                if same_group && barred {
                    fn_218dc(g!(-31608) + 22016, cur as u64);
                    return 240;
                }
                if same_kind && !barred && kind_a != rd8(rec + 193) {
                    fn_218dc(g!(-31608) + 22056, cur as u64);
                    return 240;
                }
                let next = lw(next_hop.wrapping_add(((b as u64).wrapping_add((cur as u64) << 8)) << 2));
                let last = route & 0xF;
                route <<= 4;
                let mut lower = 0i64;
                let mut links = 0i64;
                let mut port = 9u64;
                let mut p = 8u64;
                while p >= 1 {
                    let e = rec + 48 + 16 * p;
                    let n = rd16(e) as i16 as i64;
                    if n == next {
                        if rd16(rec + 38) & 2 != 0 && rd8(e + 2) as u64 == last {
                            port = p;
                            break;
                        }
                        links += 1;
                    } else if n != -1 && p < port_in {
                        lower += 1;
                    }
                    p -= 1;
                }
                if port == 9 {
                    let want = if lw(g!(-31576)) == 0 { rd16(rec_d + 34) as i16 as i32 } else { lower as i32 };
                    let pick: i32;
                    // A checked Rust remainder brings in a panic path and its data, which the rebuild has no place for.
                    asm!("div $zero, {a}, {b}", "mfhi {r}", a = in(reg) want, b = in(reg) links as i32, r = out(reg) pick, options(pure, nomem, nostack));
                    let mut seen = 0;
                    let mut p = 1u64;
                    while p <= 8 {
                        if rd16(rec + 48 + 16 * p) as i16 as i64 == next {
                            if seen == pick {
                                port = p;
                                break;
                            }
                            seen += 1;
                        }
                        p += 1;
                    }
                }
                route |= port;
                let used = used_ports.wrapping_add(port_in).wrapping_add((cur as u64) * 9);
                wr8(used, rd8(used) | (1u32 << (port - 1)) as u8);
                let slot = ids.wrapping_add(2 * (port + 9 * port_in + 81 * cur as u64));
                port_in = rd8(rec + 16 * port + 50) as u64;
                wr16(slot, rd16(rec_d + 34));
                cur = next;
                if cur == b {
                    break;
                }
            }
        }
        if lw(g!(-31536)) != 0 {
            fn_67d4c(g!(-31560) + 1092, base);
        }
        if lw(base + 20) == 1 && c != d && rd8(rec_a + 178) == 1 && rd8(rec_a + 146) == 7 {
            if rd8(rec_a + 114) == 5 {
                let t = rd8(rec_d + 50);
                if t == 3 {
                    route = opaque(373);
                }
                if t == 2 {
                    route = opaque(1128);
                }
            } else {
                let t = rd8(rec_c + 50);
                if t == 2 || t == 3 {
                    route = opaque(23);
                } else if t == 4 || t == 5 {
                    route = opaque(104);
                }
            }
        }
        let mut port = 9u64;
        let mut p = 1u64;
        while p <= 8 {
            if rd16(rec_b + 48 + 16 * p) as i16 as i64 == d as i64 {
                port = p;
                break;
            }
            p += 1;
        }
        let used = used_ports.wrapping_add(port_in).wrapping_add((cur as u64) * 9);
        wr8(used, rd8(used) | (1u32 << (port - 1)) as u8);
        wr16(ids.wrapping_add(2 * (port + 9 * port_in + 81 * cur as u64)), rd16(rec_d + 34));
        route = (route << 4) | port;
        let mut out = 0u64;
        while route != 0 {
            out = (out << 4) | (route & 0xF);
            route >>= 4;
        }
        out
    }
}
