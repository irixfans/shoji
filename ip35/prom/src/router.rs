//! The router subsystem (see subsystems.tsv): the network vector register accessors, the router port report and the
//! router record walks. Scenarios are in tools/promdiff/scenarios_ip35_router1.py, scenarios_ip35_router_2.py and the later scenarios_ip35_router_*.py files.

use core::arch::asm;
use core::hint::assert_unchecked;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};
use crate::c64;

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

/// A constant built where it is used, so that the compiler does not hold it in a saved register across a loop's calls.
macro_rules! imm {
    ($n:expr) => {{
        let v: u64;
        asm!("li {v}, {n}", v = out(reg) v, n = const $n, options(nomem, nostack, preserves_flags));
        v
    }};
}

/// `imm!` for a constant wider than 32 bits.
macro_rules! imm64 {
    ($n:expr) => {{
        let v: u64;
        asm!("dli {v}, {n}", v = out(reg) v, n = const $n, options(nomem, nostack, preserves_flags));
        v
    }};
}

/// `g!` that the compiler cannot hoist across a call, so a pool address is not kept in a saved register.
macro_rules! gv {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(nostack, preserves_flags));
        v
    }};
}

unsafe extern "C" {
    fn fn_20864(timeout: u64, delay: u64);
    fn fn_20920(v: u64) -> u64;
    fn fn_20950(base: u64, node: i64, target: i64, depth: i32, route: u64, skip: u64) -> i64;
    fn fn_20e6c(w: u64, n: u64, v: u64) -> u64;
    fn fn_20be4(base: u64, node: i64, port: i64, depth: i64, start: u64, table: u64, links: u64) -> i64;
    fn fn_218dc(fmt: u64, node: u64);
    fn fn_21970(base: u64, groups: u64, routes: u64, seed: u64, cursor: u64);
    fn fn_220a8(base: u64, kind: u64, init: u64, hops: u64, next: u64, pick: u64, divisors: u64);
    fn fn_229bc(base: u64, out: u64);
    fn fn_2270c(base: u64, kind: u64, init: u64, hops: u64, groups: u64);
    fn fn_2338c(size: u64, cursor: *mut u64) -> u64;
    fn fn_58948(dst: u64, c: u64, n: u64);
    fn fn_674d8(dst: u64, src: u64) -> u64;
    fn fn_675c8(dst: u64, src: u64) -> u64;
    fn fn_675f4(out: u64, fmt: u64, ...) -> u64;
    fn fn_21934(a: u64, b: u64) -> i64;
    fn fn_236b4(a: u64, b: u64) -> i64;
    fn fn_2366c(base: u64, a: i64, b: i64, port: u64);
    fn fn_24178(base: u64, index: i64, ports: u64, text: u64) -> u64;
    fn fn_23368(fmt: u64);
    fn fn_23470(queue: u64, value: u64);
    fn fn_23550(queue: u64);
    fn fn_27444(w: u64, n: u64) -> u64;
    fn fn_27484(w: u64) -> u64;
    fn fn_27b70(code: i64) -> u64;
    fn fn_3d28c(args: u64) -> u64;
    fn fn_34b50() -> u64;
    fn fn_263fc(table: u64, key: u64) -> i64;
    fn fn_27210(table: u64, key: u64) -> i64;
    fn fn_270b8(rec: u64, flags: u64);
    fn fn_25c90(diag_arg: u64, table: u64, from: u64, port: u64, index: u64, link_arg: u64, route: u64) -> u64;
    fn fn_38ba8(args: u64, mode: u64) -> u64;
    fn fn_587a4(attempts: u64) -> i64;
    fn fn_5d63c(table: u64, from: u64) -> i64;
    fn fn_5d450(table: u64) -> i64;
    fn fn_5cff0() -> i64;
    fn fn_2f744(addr: u64, len: u64) -> u64;
    fn fn_58268(route: u64, port: u64) -> u64;
    fn fn_58714(route: u64, space: u64, reg: u64, value: u64) -> i64;
    fn fn_5875c(route: u64, space: u64, reg: u64, out: u64) -> i64;
    fn fn_163a4(route: u64, node: u64, space: u64, reg: u64, value: u64) -> i64;
    fn fn_52abc(table: u64, rec: u64, want: u64, ports: *mut u64) -> u64;
    fn fn_5c3c4(deadline: u64) -> u64;
    fn fn_67d4c(fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b79c(microseconds: u64);
    fn fn_6b73c() -> u64;
    fn fn_6b5d0() -> u64;
    fn fn_03ad4() -> u64;
    fn fn_68724(node: u64) -> i64;
    fn fn_52800(route: u64, a: u64, b: u64) -> u64;
    fn fn_25018(node: u64, route: u64) -> i64;
    fn fn_24ef0(node: u64, route: u64, out: u64) -> u64;
    fn fn_527dc(route: u64) -> i64;
    fn fn_25784(route: u64, key: u64) -> i64;
    fn fn_25088(a0: u64, base: u64, from: u64, port: u64, index: u64, a5: u64, route: u64) -> u64;
    fn fn_2565c(base: u64, key: u64) -> i64;
    fn fn_2572c(base: u64, key: u64) -> i64;
    fn fn_26dc4(queue: u64, out: u64);
    fn fn_26e04(queue: u64) -> u64;
    fn fn_26f34(base: u64, index: i64, port: u64, entry: u64, queue: u64, arg: u64) -> u64;
    fn fn_26938(base: u64, from: u64, port: u64, link_arg: u64, route: u64, id: u64, diag_arg: u64) -> i64;
    fn fn_264f0(base: u64, from: u64, port: u64, link_arg: u64, route: u64, id: u64, diag_arg: u64) -> i64;
    fn fn_26454(log: u64, entry: u64);
    fn fn_26ca4(base: u64, index: u64, bit: u64, unused: u64, route: u64, out: u64) -> i64;
    fn fn_1663c(route: u64, node: u64, space: u64, reg: u64, out: u64) -> i64;
    fn fn_274b8(route: u64, local: u64, nasid: u64) -> i64;
    fn fn_6b934(buf: u64, saved: u64) -> u64;
    fn fn_6b99c(saved: u64);
    fn fn_27c20(route: u64, id: u64) -> i64;
    fn fn_21368(base: u64, a: i64, b: i64, c: u64, d: u64, next_hop: u64, used_ports: u64, ids: u64) -> u64;
    fn fn_51a98(half: i64, key: u64, first: u64, second: u64) -> u64;
    fn fn_52784(a: u64, b: u64) -> i64;
    fn fn_52b58(table: u64, rec: u64, want: u64) -> u64;
    fn fn_5306c(ctx: u64, a: u64, b: u64, c: u64) -> i64;
    fn fn_20e8c(base: u64, node: u64, target: u64, route: u64, rev_out: u64, end_out: u64, long_form: u64, unused: u64);
    fn fn_508a0(flags: u64, node: u64, kind: u64, route: u64) -> u64;
    fn fn_50d54(half: i64, kind: u64, key: u64) -> u64;
    fn fn_50ec8(table: u64, key: u64, first: u64, second: u64, id: i64, flag: u64) -> u64;
    fn fn_51000(half: i64, key: u64, first: u64, second: u64) -> u64;
    fn fn_51110(table: u64, rec: u64, far: u64, port: u64) -> i64;
    fn fn_515e8(table: u64, rec: u64, far: u64, port: u64) -> i64;
    fn fn_51754(rec: u64, far: u64) -> i64;
    fn fn_51e88(table: u64, half: u64, a: u64, b: u64) -> u64;
    fn fn_52e08(new: u64, head: u64) -> u64;
    fn fn_64198(dst: u64, len: u64);
    fn fn_03a20() -> u64;
    fn fn_528dc(route: u64, bits: u64, op: u64, which: u64, ports: u64) -> i64;
    fn fn_528a0(v: u64) -> u64;
    fn fn_5cf3c(table: u64, index: u64, reg: u64, out: u64) -> i64;
    fn fn_50b14(arg: u64);
}

/// The exception guard's context: 13 register words, the previous guard's $f1 and a word the code under the guard uses.
type Catch = [u64; 15];
const SAVED: usize = 13;
const SCRATCH: usize = 14;
/// The string pool at flash 0x7efa8.
const POOL_HI: u64 = 0xC000_0000_1FC7_EFA8;
/// The string pool at flash 0x6efa8.
const POOL_LOW: u64 = 0xC000_0000_1FC6_EFA8;

/// The value, hidden from the optimizer so that it stays one register the accesses are displacements from.
#[inline(always)]
fn opaque(v: u64) -> u64 {
    let r: u64;
    unsafe { core::arch::asm!("/* {0} */", inlateout(reg) v => r, options(pure, nomem, nostack, preserves_flags)) };
    r
}

/// `opaque` that is not movable: the value is computed here, before the calls that follow, and held in one register.
#[inline(always)]
fn pin(v: u64) -> u64 {
    let r: u64;
    unsafe { core::arch::asm!("/* {0} */", inlateout(reg) v => r, options(nomem, nostack, preserves_flags)) };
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
        let mut head = c64!(0u64);
        let mut r = fn_5875c(route, 0, 0, &mut head as *mut u64 as u64);
        if r >= 0 {
            if (c64!(head) >> 12) & 0xFFFF != 0x3017 {
                fn_680cc(0xC000_0000_1FC8_9330, c64!(head) >> 32);
                return;
            }
            fn_680cc(0xC000_0000_1FC8_9350, (c64!(head) >> 32) & 0xF);
            fn_680cc(0xC000_0000_1FC8_9370);
            let mut port = 2u64;
            while port < 10 {
                let blk = ((port & 1) << 11) | ((port & 0xE) << 15);
                let (mut a, mut b, mut c) = (c64!(0u64), c64!(0u64), c64!(0u64));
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
                    (c64!(head) >> (32 + 2 * port)) & 3,
                    (c64!(a) >> 33) & 1,
                    (c64!(a) >> 32) & 1,
                    (c64!(a) >> 28) & 0xF,
                    (c64!(a) >> 24) & 0xF,
                    (c64!(a) >> 16) & 0xFF,
                    c64!((c64!(a) >> 8) & 0xFF),
                    c64!(c64!(a) & 0xFF),
                    c64!(c64!(c) >> 32),
                    c64!(c64!(c) & 0xFFFF_FFFF),
                    c64!(c64!(b) >> 32),
                    c64!(c64!(b) & 0xFFFF_FFFF));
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
            while i < count && crate::hw::sgi_get(seen.add(i)) as i64 != other {
                i += 1;
            }
            if i == count {
                crate::hw::sgi_put(seen.add(count), other as i32);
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
        opaque(crate::hw::sgi_get(((a + 2)) as *mut i16) as u64) as i64 ^ (crate::hw::sgi_get(((b + 2)) as *mut i16) as i64)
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
            let mut v = c64!(0u64);
            if direct {
                v = c64!(rd64(TABLES + at + 8 * j as u64));
            } else if hub {
                let r = fn_5875c(route, 0, reg + 8 * j as u64, &mut v as *mut u64 as u64);
                if r < 0 {
                    return Err(r);
                }
            } else {
                let mut k = 2u64;
                let mut m = 0;
                while m < 8 {
                    let mut t = c64!(0u64);
                    let blk = ((k & 1) << 11) | ((k & 0xE) << 15) | nibble_reg;
                    let r = fn_5875c(route, 0, 8 * j as u64 + blk, &mut t as *mut u64 as u64);
                    if r < 0 {
                        return Err(r);
                    }
                    v = c64!(fn_20e6c(c64!(v), m, c64!(t) & 0xF));
                    m += 1;
                    k += 1;
                }
            }
            let col = j & 3;
            let prefix = if col == 0 { POOL + 12440 } else { EMPTY };
            let suffix = if col == 3 { NEWLINE } else { POOL + 12444 };
            fn_680cc(POOL + 12424, prefix, j as u64, c64!(v) & 0xFFFF_FFFF, suffix);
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
            route = fn_3d28c(_unused);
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
            let mut head = c64!(0u64);
            let r = fn_5875c(route, 0, 0x60_0000, &mut head as *mut u64 as u64);
            if r < 0 {
                let text = fn_27b70(r);
                fn_680cc(POOL + 12352, text);
                return;
            }
            direct = false;
            hub = (c64!(head) >> 12) & 0xFFFF == 0x3012;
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
                    fn_67d4c(g!(-31560) + 17648, nbi, rd64(nb + 40), id2, t, x, how, inp as i64 as u64, (c64!(step as i64 as u64) as i64));
                }
            } else if cur != step {
                fn_680cc(g!(-31560) + 17712, nbi, rd64(nb + 40), id2, t, x, how, inp as i64 as u64, (c64!(cur as i64 as u64) as i64), (c64!(step as i64 as u64) as i64));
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

/// 0x27444: The 4-bit field `n` of the route word `w`, counting from the low end.
#[unsafe(export_name = "rb_fn_27444")]
#[unsafe(link_section = ".text.fn_27444")]
#[inline(never)]
pub unsafe extern "C" fn route_nibble(w: u64, n: u64) -> u64 {
    // Inline asm: the Rust shift makes the compiler sign-extend the count first, one instruction over SGI's four.
    let r: u64;
    unsafe { asm!("sll {t}, {n}, 2", "dsrlv {r}, {w}, {t}", t = out(reg) _, r = out(reg) r, n = in(reg) n, w = in(reg) w, options(pure, nomem, nostack)) };
    r & 0xF
}

/// 0x23578: Marks every router record in `base` (the word at +8 counts them) as not reached (bits 11:8 of the halfword at
/// +38 set) with the bit 6 flag of each of its eight links clear, marks record `start` as reached with bit 4 set, and
/// restarts `queue` holding that record.
#[unsafe(export_name = "rb_fn_23578")]
#[unsafe(link_section = ".text.fn_23578")]
#[inline(never)]
pub unsafe extern "C" fn start_router_walk(base: u64, queue: u64, start: u64) {
    unsafe {
        let mut i = 0u64;
        while (i as i64) < lw(base + 8) {
            let rec = base + (i << 10);
            if rd8(rec + 32) == 2 {
                wr16(rec + 38, rd16(rec + 38) & 0xF00F | 0xF00);
                let mut k = 1;
                while k <= 8 {
                    let a = rec + 51 + 16 * k;
                    wr8(a, rd8(a) & 0xBF);
                    k += 1;
                }
            }
            i += 1;
        }
        let rec = base + (start << 10);
        wr16(rec + 38, rd16(rec + 38) & 0xF00F | 0x10);
        fn_23550(queue);
        fn_23470(queue, start);
    }
}

/// 0x22a58: Checks the links between the router records of `base` for cycles. For each link of a router record
/// that leads to another router record, `table` (nine bytes per record, the byte for link n at +n) says whether the port
/// carries traffic: when it does not, the router and port are reported; else the cycle check 0x20be4 runs on the link,
/// and a cycle it finds is reported and ends the check with -1. 0 when all links pass.
#[unsafe(export_name = "rb_fn_22a58")]
#[unsafe(link_section = ".text.fn_22a58")]
#[inline(never)]
pub unsafe extern "C" fn check_routes_for_cycles(base: u64, table: u64, links: u64) -> i64 {
    unsafe {
        let mut i = 0i32;
        while i < lw(base + 8) as i32 {
            let rec = base + ((i as u64) << 10);
            if rd8(rec + 32) == 2 {
                let mut n = 1u64;
                while n <= 8 {
                    let link = rec + 48 + 16 * n;
                    let far = rd16(link) as i16 as i64;
                    if far != -1 && rd8(base.wrapping_add((far as u64) << 10) + 32) == 2 {
                        if rd8(table + 9 * i as u64 + n) == 0 {
                            fn_67d4c(g!(-31608) + 22320, i as u64, n);
                        } else {
                            let r = fn_20be4(base, i as i64, n as i64, 1, link, table, links);
                            if r != 0 {
                                fn_67d4c(g!(-31560) + 23720, r as u64);
                                return -1;
                            }
                        }
                    }
                    n += 1;
                }
            }
            i += 1;
        }
        0
    }
}

/// 0x2270c: Fills `hops`, a matrix of 32-bit words with 256 to a row, with the number of links between each pair of the
/// router records of `base` (the word at +8 counts them). With `init` set it first writes 0 on the diagonal and -1
/// elsewhere. It then sets to 1 the entry of each link that joins two records of kind `kind` (kind 1 is a record whose
/// halfword at +38 has bit 0 set while the PROM's flag word is clear, else 0), skipping a link whose byte at +2 is 255:
/// for kind 0 the two must have equal words in `groups`, for kind 1 both bytes at +36 must be clear. Last, it adds
/// the paths through each record in turn, keeping the shortest, so -1 is left only where there is no path.
#[unsafe(export_name = "rb_fn_2270c")]
#[unsafe(link_section = ".text.fn_2270c")]
#[inline(never)]
pub unsafe extern "C" fn compute_router_hop_counts(base: u64, kind: u64, init: u64, hops: u64, groups: u64) {
    unsafe {
        let count = lw(base + 8).max(0) as u64;
        if init != 0 {
            let mut i = 0;
            while i < count {
                let mut j = 0;
                while j < count {
                    wr32(hops + (i << 10) + (j << 2), if i == j { 0 } else { u32::MAX });
                    j += 1;
                }
                i += 1;
            }
        }
        let flag = lw(g!(-31576));
        for i in 0..count {
            let rec = base + (i << 10);
            if rd8(rec + 32) != 2 || kind != router_kind(rec, flag) {
                continue;
            }
            for m in 0..8 {
                let link = rec + 64 + 16 * m;
                let far = rd16(link) as i16 as i64 as u64;
                let frec = base.wrapping_add(far << 10);
                if far == u64::MAX || rd8(link + 2) == 255 || rd8(frec + 32) != 2 || kind != router_kind(frec, flag) {
                    continue;
                }
                if kind == 0 {
                    if rd32(groups + 4 * i) != rd32(groups.wrapping_add(far << 2)) {
                        continue;
                    }
                } else if rd8(rec + 36) != 0 || rd8(frec + 36) != 0 {
                    continue;
                }
                wr32(hops.wrapping_add((far + (i << 8)) << 2), 1);
            }
        }
        let mut k = 0;
        while k < count {
            let mut i = 0;
            while i < count {
                let mut j = 0;
                while j < count {
                    let ik = lw(hops + (i << 10) + (k << 2)) as i32;
                    let kj = lw(hops + (k << 10) + (j << 2)) as i32;
                    if ik > 0 && kj > 0 {
                        let to = hops + (i << 10) + (j << 2);
                        let sum = ik.wrapping_add(kj);
                        let cur = lw(to) as i32;
                        if cur == -1 || sum < cur {
                            wr32(to, sum as u32);
                        }
                    }
                    j += 1;
                }
                i += 1;
            }
            k += 1;
        }
    }
}

/// 0x220a8: Builds the next-hop matrix `next` (256 words to a row) from the link counts `hops` that 0x2270c made, for
/// the records of `base` of kind `kind`. With `init` set it first writes each row's own index on the diagonal and -1
/// elsewhere. Records one link apart get the far record as the hop. For each distance d from 2 up, the hop from i to j
/// at d links is chosen among the neighbours m of i that are d-1 links from j and whose route to j, followed by i to the
/// record before j, is the route already in `next`: those whose 0x21934 comparison with i is greatest, and among equals
/// the one that `pick` divided by the divisor the record's field in bits 14:12 of the halfword at +38 selects in `divisors`
/// (entry 0 while the PROM's flag word is clear) names, modulo their number. With the PROM's debug word set, a choice among
/// two or more is printed.
#[unsafe(export_name = "rb_fn_220a8")]
#[unsafe(link_section = ".text.fn_220a8")]
#[inline(never)]
pub unsafe extern "C" fn compute_router_next_hops(base: u64, kind: u64, init: u64, hops: u64, next: u64, pick: u64, divisors: u64) {
    unsafe {
        let count = lw(base + 8);
        if init != 0 {
            let mut i = 0;
            while i < count {
                let mut j = 0;
                while j < count {
                    wr32(next + ((i as u64) << 10) + ((j as u64) << 2), if i == j { i as u32 } else { u32::MAX });
                    j += 1;
                }
                i += 1;
            }
        }
        let flag = lw(g!(-31576));
        let mut i = 0;
        while i < count {
            let rec_i = base + ((i as u64) << 10);
            let mut j = 0;
            while j < count {
                let rec_j = base + ((j as u64) << 10);
                if rd8(rec_i + 32) == 2 && router_kind(rec_i, flag) == kind && rd8(rec_j + 32) == 2 && router_kind(rec_j, flag) == kind
                    && lw(matrix(hops, i, j)) == 1
                {
                    wr32(matrix(next, i, j), j as u32);
                }
                j += 1;
            }
            i += 1;
        }
        let mut path = MaybeUninit::<[i32; 264]>::uninit();
        let path = path.as_mut_ptr() as *mut i32;
        let mut cands = MaybeUninit::<[i32; 32]>::uninit();
        let cands = cands.as_mut_ptr() as *mut i32;
        let mut d = 2;
        while d < count {
            let mut i = 0;
            while i < count {
                let rec_i = base + ((i as u64) << 10);
                for j in 0..count {
                    let rec_j = base + ((j as u64) << 10);
                    if lw(matrix(hops, i, j)) != d
                        || rd8(rec_i + 32) != 2 || router_kind(rec_i, flag) != kind
                        || rd8(rec_j + 32) != 2 || router_kind(rec_j, flag) != kind
                    {
                        continue;
                    }
                    let mut best = -1i64;
                    let mut n = 0usize;
                    for m in 0..count {
                        if lw(matrix(hops, i, m)) != 1 || lw(matrix(hops, m, j)) != d - 1 {
                            continue;
                        }
                        if m != j {
                            // The route from m to j, which i must follow to the record before j.
                            let mut len = 0usize;
                            let mut at = m;
                            loop {
                                crate::hw::sgi_put(path.add(len), at as i32);
                                at = lw(matrix(next, at, j));
                                len += 1;
                                if at == j {
                                    break;
                                }
                            }
                            let last = crate::hw::sgi_get(path.add(len - 1)) as i64;
                            crate::hw::sgi_put(path.add(len), -100);
                            let mut cur = lw(matrix(next, i, last));
                            if crate::hw::sgi_get(path.add(0)) as i64 != cur {
                                continue;
                            }
                            let mut k = 0usize;
                            loop {
                                let want = crate::hw::sgi_get(path.add(k + 1)) as i64;
                                k += 1;
                                cur = lw(matrix(next, cur, last));
                                if want != cur {
                                    break;
                                }
                            }
                            if k != len {
                                continue;
                            }
                        }
                        let score = fn_21934(rec_i + 32, base + ((m as u64) << 10) + 32);
                        if best < score {
                            best = score;
                            crate::hw::sgi_put(cands, m as i32);
                            n = 1;
                        } else if score == best {
                            crate::hw::sgi_put(cands.add(n), m as i32);
                            n += 1;
                        }
                    }
                    let sel = if flag == 0 { 0 } else { (rd16(rec_i + 38) as u64 >> 12) & 7 };
                    let per = lw(divisors + (sel << 2)) as i32;
                    let quotient: i32;
                    let rem: i32;
                    // A checked Rust division brings in a panic path and its data, which the rebuild has no place for.
                    asm!("div $zero, {a}, {b}", "mflo {q}", a = in(reg) pick as i32, b = in(reg) per, q = out(reg) quotient, options(pure, nomem, nostack));
                    asm!("div $zero, {a}, {b}", "mfhi {r}", a = in(reg) quotient, b = in(reg) n as i32, r = out(reg) rem, options(pure, nomem, nostack));
                    let chosen = crate::hw::sgi_get(cands.offset(rem as isize));
                    wr32(matrix(next, i, j), chosen as u32);
                    if lw(g!(-31536)) != 0 && n >= 2 {
                        fn_67d4c(g!(-31608) + 21768, i as u64, j as u64, chosen as i64);
                        let mut k = 0;
                        while k < n {
                            fn_67d4c(g!(-31560) + 9408, crate::hw::sgi_get(cands.add(k)) as i64);
                            k += 1;
                        }
                        fn_67d4c(g!(-31560) + 1092);
                    }
                }
                i += 1;
            }
            d += 1;
        }
    }
}

/// 1 for a router record of the kind whose halfword at +38 has bit 0 set while the PROM's flag word `flag` is clear, else 0.
#[inline(always)]
unsafe fn router_kind(rec: u64, flag: i64) -> u64 {
    unsafe { (flag == 0 && rd16(rec + 38) & 1 != 0) as u64 }
}

/// The address of word `col` of row `row` in a matrix of 256 words to a row.
#[inline(always)]
fn matrix(base: u64, row: i64, col: i64) -> u64 {
    base.wrapping_add(((row << 8).wrapping_add(col) << 2) as u64)
}

/// 0x27454: The low `n` nibbles of the route word `w` (all of it for 16 or more, the count wrapping modulo 16 in the shift);
/// 0 for `n` of 0.
#[unsafe(export_name = "rb_fn_27454")]
#[unsafe(link_section = ".text.fn_27454")]
#[inline(never)]
pub unsafe extern "C" fn low_nibbles(w: u64, n: u64) -> u64 {
    if n == 0 {
        return 0;
    }
    let shift = 64u32.wrapping_sub((n as u32) << 2);
    w & (u64::MAX >> (shift & 63))
}

/// The constant `k` as a fresh register at each use, so that the compiler does not keep one in a saved register for a loop.
#[inline(always)]
fn fresh(k: u64) -> u64 {
    let r: u64;
    unsafe { asm!("/* {0} */", inlateout(reg) k => r, options(nomem, nostack, preserves_flags)) };
    r
}

/// 0x2366c: Links record `a` to record `b` through the entry `port` of each (16 bytes from +16): the halfword at +0 gets
/// the other record's index, the byte at +2 the port and bit 5 of the byte at +3 is set.
#[unsafe(export_name = "rb_fn_2366c")]
#[unsafe(link_section = ".text.fn_2366c")]
#[inline(never)]
pub unsafe extern "C" fn link_records(base: u64, a: u64, b: u64, port: u64) {
    unsafe {
        let ea = base.wrapping_add(a << 10).wrapping_add(port << 4);
        wr16(ea + 16, b as u16);
        wr8(ea + 18, port as u8);
        wr8(ea + 19, rd8(ea + 19) | 0x20);
        let eb = base.wrapping_add(b << 10).wrapping_add(port << 4);
        wr8(eb + 18, port as u8);
        wr16(eb + 16, a as u16);
        wr8(eb + 19, rd8(eb + 19) | 0x20);
    }
}

/// 0x24178: Prints the configuration error message for the module whose number is the halfword at +194 of record `index`,
/// with `ports` and `text` for the ports and the reason. Returns 0.
#[unsafe(export_name = "rb_fn_24178")]
#[unsafe(link_section = ".text.fn_24178")]
#[inline(never)]
pub unsafe extern "C" fn report_configuration_error(base: u64, index: u64, ports: u64, text: u64) -> u64 {
    unsafe {
        let module = rd16(base.wrapping_add(index << 10) + 194) as i16 as i64 as u64;
        fn_680cc(g!(-31560) + 12736, module, ports, text);
        0
    }
}

/// 0x2572c: The index of the first router record (type byte 2) in `base` (the word at +8 counts them) whose doubleword at +40
/// is `key`, or -1.
#[unsafe(export_name = "rb_fn_2572c")]
#[unsafe(link_section = ".text.fn_2572c")]
#[inline(never)]
pub unsafe extern "C" fn find_router_by_key(base: u64, key: u64) -> i64 {
    unsafe {
        let mut i = 0;
        while i < lw(base + 8) {
            let rec = base + ((i as u64) << 10);
            if rd8(rec + 32) == 2 && rd64(rec + 40) == key {
                return i;
            }
            i += 1;
        }
        -1
    }
}

/// 0x263fc: The index of the first node record (type byte 1) in `base` (the word at +8 counts them) whose doubleword at +64
/// is `key`, or -1.
#[unsafe(export_name = "rb_fn_263fc")]
#[unsafe(link_section = ".text.fn_263fc")]
#[inline(never)]
pub unsafe extern "C" fn find_node_by_key(base: u64, key: u64) -> i64 {
    unsafe {
        let mut i = 0;
        while i < lw(base + 8) {
            let rec = base + ((i as u64) << 10);
            if rd8(rec + 32) == 1 && rd64(rec + 64) == key {
                return i;
            }
            i += 1;
        }
        -1
    }
}

/// 0x2565c: Appends a router record to `base` when there is room (the word at +4 is the room, the word at +8 the count):
/// the 760 bytes from +32 are cleared, the type byte is 2, the doubleword at +40 is `key`, the eight links are unused
/// (halfword at +64 of -1, byte at +66 of 255) and the table words from +196 to +768 are -1. Counts it in the words
/// at +8 and +20 and returns its index, or returns -1 when full.
#[unsafe(export_name = "rb_fn_2565c")]
#[unsafe(link_section = ".text.fn_2565c")]
#[inline(never)]
pub unsafe extern "C" fn append_router_record(base: u64, key: u64) -> i64 {
    unsafe {
        let count = lw(base + 8);
        if lw(base + 4) == count {
            return -1;
        }
        let rec = base.wrapping_add((count as u64) << 10) + 32;
        fn_58948(rec, 0, 760);
        wr16(rec + 2, 0xFFFF);
        wr8(rec, 2);
        wr64(rec + 8, key);
        let mut k = 0;
        while k < 8 {
            wr8(rec + 34 + 16 * k, 255);
            wr16(rec + 32 + 16 * k, 0xFFFF);
            k += 1;
        }
        let mut k = 0;
        while k < 144 {
            wr32(rec + 164 + 4 * k, 0xFFFF_FFFF);
            k += 1;
        }
        let n = lw(base + 8);
        wr32(base + 8, (n + 1) as u32);
        wr32(base + 20, (lw(base + 20) + 1) as u32);
        n
    }
}

/// 0x24034: Writes the text for a port code into `buf`. Bits 7:6 give the first word (1 "unset", 2 "unused", else the
/// number in bits 15:8 and nothing more). Otherwise bits 5:4 add a word (1 to 3) and bits 3:0 end it (1 and 2 name a
/// kind, any other value a star).
#[unsafe(export_name = "rb_fn_24034")]
#[unsafe(link_section = ".text.fn_24034")]
#[inline(never)]
pub unsafe extern "C" fn decode_port_code(code: u64, buf: u64) {
    unsafe {
        let code = code as u32;
        match code & 0xC0 {
            0x40 => {
                fn_675c8(buf, g!(-31560) + 12800);
            }
            0x80 => {
                fn_675c8(buf, g!(-31560) + 12808);
            }
            _ => {
                fn_675f4(buf, g!(-31560) + 12816, ((code >> 8) & 0xFF) as u64);
                return;
            }
        }
        match (code >> 4) & 3 {
            1 => {
                fn_674d8(buf, g!(-31560) + 12832);
            }
            2 => {
                fn_674d8(buf, g!(-31560) + 12848);
            }
            3 => {
                fn_674d8(buf, g!(-31560) + 12856);
            }
            _ => {}
        }
        let text = match code & 0xF {
            1 => 12864,
            2 => 12868,
            _ => 12872,
        };
        fn_674d8(buf, g!(-31560) + text);
    }
}

/// 0x236b4: How the ids (halfword at +2) of router records `a` and `b` differ. A record has a flag in bit 0 of the halfword
/// at +6. With a flag on either, the low `shift` bits (a word of the PROM's data) must agree, else -1; when only `a` is
/// flagged the result is the difference of the ids shifted down, and when only `b` is flagged it is `shift` (printed first
/// while a debug word is set). With both flagged or neither, the result is the position of the one bit in which the 16-bit
/// ids differ, or -1 when it is not exactly one.
#[unsafe(export_name = "rb_fn_236b4")]
#[unsafe(link_section = ".text.fn_236b4")]
#[inline(never)]
pub unsafe extern "C" fn router_id_difference(a: u64, b: u64) -> i64 {
    unsafe {
        let flag_a = rd16(a + 6) & 1 != 0;
        let id_a = rd16(a + 2) as i16 as i32;
        let id_b = rd16(b + 2) as i16 as i32;
        let flag_b = rd16(b + 6) & 1 != 0;
        let data = g!(-31528);
        let mut single = !flag_a && !flag_b;
        if !single {
            let shift = lw(data + 7244) as u32;
            let mask = 1i32.wrapping_shl(shift).wrapping_sub(1);
            if id_a & mask != id_b & mask {
                return -1;
            }
            if !flag_b {
                return id_b.wrapping_shr(shift).wrapping_sub(id_a.wrapping_shr(shift)) as i64;
            }
            if flag_a {
                single = true;
            } else {
                if lw(data + 7240) != 0 {
                    fn_67d4c(g!(-31560) + 12696, shift as i32 as i64 as u64);
                }
                return lw(data + 7244);
            }
        }
        if single {
            let mut diff = (id_a ^ id_b) as u16;
            let mut bits = 0;
            let mut at = 0;
            let mut found = -1;
            while diff != 0 {
                if diff & 1 != 0 {
                    bits += 1;
                    found = at;
                }
                diff >>= 1;
                at += 1;
            }
            if bits == 1 {
                return found;
            }
        }
        -1
    }
}

/// 0x23220: For each router record of `base` (type byte 2), looks at each link to another router record (halfword at +64 not
/// -1, byte at +66 not 255; with the PROM's flag word clear the other record must also have bit 0 of the halfword at +38
/// clear): when the two records' ids (halfword at +34) differ above bit 6, the byte at +36 of the first is set to 1 (after a
/// message, while the debug word is set) and its other links are skipped. Returns 0.
#[unsafe(export_name = "rb_fn_23220")]
#[unsafe(link_section = ".text.fn_23220")]
#[inline(never)]
pub unsafe extern "C" fn flag_routers_with_foreign_neighbors(base: u64) -> u64 {
    unsafe {
        if lw(base + 8) <= 0 {
            return 0;
        }
        let mut i = 0;
        let mut rec = base;
        loop {
            let flag = lw(g!(-31576));
            if rd8(rec + 32) as u64 == fresh(2) {
                let mut link = rec;
                loop {
                    let far = rd16(link + 64) as i16;
                    if far as i64 as u64 != fresh(u64::MAX) && rd8(link + 66) as u64 != fresh(255) {
                        let other = base.wrapping_add((far as i64 as u64) << 10);
                        if rd8(other + 32) as u64 == fresh(2) {
                            let counts = (flag != 0) | (rd16(other + 38) & 1 == 0);
                            let differs = (rd16(other + 34) as i16 >> 7) != (rd16(rec + 34) as i16 >> 7);
                            if counts & differs {
                                if lw(g!(-31536)) != 0 {
                                    fn_67d4c(g!(-31608) + 22256, i as u64);
                                }
                                wr8(rec + 36, 1);
                                break;
                            }
                        }
                    }
                    link += 16;
                    if link == rec + 128 {
                        break;
                    }
                }
            }
            i += 1;
            rec += 1024;
            if i >= lw(base + 8) {
                return 0;
            }
        }
    }
}

/// Prints the next-hop matrix `next` (a row of 256 words per record): a blank line, `title`, one line of the entries for
/// the router records of each router record, and a blank line.
#[inline(always)]
unsafe fn print_next_hops(base: u64, next: u64, title: u64) {
    unsafe {
        fn_67d4c(g!(-31560) + 1092);
        fn_67d4c(title);
        let count = lw(base + 8);
        let mut i = 0;
        while i < count {
            if rd8(base + ((i as u64) << 10) + 32) == 2 {
                let mut j = 0;
                while j < count {
                    if rd8(base + ((j as u64) << 10) + 32) == 2 {
                        fn_67d4c(g!(-31608) + 21872, lw(next + ((i as u64) << 10) + 4 * j as u64) as u64);
                    }
                    j += 1;
                }
                fn_67d4c(g!(-31560) + 1092);
            }
            i += 1;
        }
        fn_67d4c(g!(-31560) + 1092);
    }
}

/// 0x22e70: Assigns each router's local routing table. Takes two arrays from the bump allocator at `cursor` (the link count
/// matrix and the id table), has the next-hop matrix `next` built for each kind of router record (0 then 1), prints it
/// before and after 0x21970 spreads the routes by group while the debug word is set, and returns 0.
#[unsafe(export_name = "rb_fn_22e70")]
#[unsafe(link_section = ".text.fn_22e70")]
#[inline(never)]
pub unsafe extern "C" fn assign_routes(base: u64, next: u64, pick: u64, divisors: u64, cursor: u64) -> u64 {
    unsafe {
        let mut cursor = c64!(cursor);
        let hops = fn_2338c(0x40000, &mut cursor);
        let ids = fn_2338c(0x400, &mut cursor);
        fn_229bc(base, ids);
        fn_2270c(base, 0, 1, hops, ids);
        fn_220a8(base, 0, 1, hops, next, pick, divisors);
        fn_2270c(base, 1, 0, hops, ids);
        fn_220a8(base, 1, 0, hops, next, pick, divisors);
        if lw(g!(-31536)) != 0 {
            print_next_hops(base, next, g!(-31608) + 21800);
        }
        fn_21970(base, ids, next, pick, c64!(cursor));
        if lw(g!(-31536)) != 0 {
            print_next_hops(base, next, g!(-31608) + 21880);
        }
        0
    }
}

/// The record `index` of the table at `base` (1024 bytes each).
#[inline(always)]
fn record(base: u64, index: i64) -> u64 {
    base.wrapping_add((index as u64) << 10)
}

/// 0x241ac: Checks the links of router record `index` (skipped when bit 1 of its flags halfword at +38 is set) to routers of the
/// same bit-0 kind. For each link the far router's links of the other ports and the near neighbours' are counted good or marked
/// (bit 4 of the flag byte at +3); a link that comes back to the wrong record reports a configuration error for the far router
/// and gives -1, a missing back link between two neighbours is made with 0x2366c, and a far router with marked links but no good
/// one is reported for this record (mask 0xe1, -1). Returns 0.
#[unsafe(export_name = "rb_fn_241ac")]
#[unsafe(link_section = ".text.fn_241ac")]
#[inline(never)]
pub unsafe extern "C" fn check_port_connections(base: u64, index: i64) -> i64 {
    unsafe {
        if lw(g!(-31528) + 7240) != 0 {
            fn_67d4c(g!(-31560) + 13200);
        }
        let pool = g!(-31560);
        let rec = record(base, index);
        if rd16(rec + 38) & 2 != 0 {
            return 0;
        }
        for i in 0..8u64 {
            let near = rec + 176 - 16 * i;
            let far = rd16(near) as i16 as i64;
            if far == -1 {
                continue;
            }
            let f = record(base, far);
            if rd8(f + 32) != 2 || rd8(near + 3) & 0x10 != 0 {
                continue;
            }
            if (rd16(rec + 38) ^ rd16(f + 38)) & 1 != 0 || rd16(f + 38) & 2 != 0 {
                continue;
            }
            let (mut good, mut marked) = (0u32, 0u32);
            for j in 0..8u64 {
                if j == i {
                    continue;
                }
                let xs = rec + 176 - 16 * j;
                let fs = f + 176 - 16 * j;
                let x = rd16(xs) as i16 as i64;
                let xr = record(base, x);
                let x_ok = x != far && x != -1 && rd8(xr + 32) == 2 && (rd16(rec + 38) ^ rd16(xr + 38)) & 1 == 0;
                let x_marked = x_ok && rd8(xs + 3) & 0x10 != 0;
                if x_ok {
                    if x_marked {
                        marked += 1;
                    } else {
                        good += 1;
                    }
                }
                let y = rd16(fs) as i16 as i64;
                if y != index && y != -1 {
                    let yr = record(base, y);
                    if rd8(yr + 32) == 2 && (rd16(f + 38) ^ rd16(yr + 38)) & 1 == 0 {
                        if rd8(fs + 3) & 0x10 != 0 {
                            marked += 1;
                        } else {
                            good += 1;
                        }
                    }
                }
                if !x_ok || x_marked {
                    continue;
                }
                let z = rd16(xr + 176 - 16 * i) as i16 as i64;
                let zr = record(base, z);
                if z == index || z == -1 || rd8(zr + 32) != 2 || (rd16(f + 38) ^ rd16(zr + 38)) & 1 != 0 {
                    continue;
                }
                if rd8(fs + 3) & 0x10 != 0 {
                    marked += 1;
                    continue;
                }
                good += 1;
                if y == z {
                    continue;
                }
                if y == -1 && rd16(zr + 176 - 16 * j) as i16 == -1 {
                    fn_680cc(pool + 13224, rd16(f + 194) as i16 as i64 as u64, 8 - j);
                    fn_2366c(base + 32, far, z, 8 - j);
                    continue;
                }
                fn_24178(base, far, (1 << (7 - j)) & 0xff, pool + 13304);
                return -1;
            }
            if marked != 0 && good == 0 {
                fn_24178(base, index, 0xe1, pool + 13360);
                return -1;
            }
        }
        0
    }
}

/// 0x26454: Appends the 24 bytes at `entry` (a word, then two doublewords) to the log at `log`: byte 0 is the next slot (entries are
/// 24 bytes from +8) and byte 1 the oldest. The slot number wraps at 128 and a message is printed when it meets the oldest.
#[unsafe(export_name = "rb_fn_26454")]
#[unsafe(link_section = ".text.fn_26454")]
#[inline(never)]
pub unsafe extern "C" fn store_log_entry(log: u64, entry: u64) {
    unsafe {
        let at = log + rd8(log) as u64 * 24;
        wr32(at + 8, rd32(entry));
        wr64(at + 16, rd64(entry + 8));
        wr8(log, rd8(log).wrapping_add(1));
        wr64(at + 24, rd64(entry + 16));
        let next = rd8(log) & 0x7f;
        let oldest = rd8(log + 1);
        wr8(log, next);
        if oldest == next {
            fn_680cc(g!(-31560) + 14680, 128);
        }
    }
}

/// 0x245b8: Fills the word of `dims` for each port 1 to 8 of router record `index` from the record at the far end of its link (type
/// byte with bit 6 set; bits 5:4 are the dimension: 1 a link marked here, 2 one to a router of the same bit 0), reporting a port
/// whose word disagrees (-1) and following chains of routers with bit 1 set to the first without it, whose id difference goes
/// in bits 15:8. A router with bit 1 set needs the same far port on opposite links (1). Sets `seen` when a router with bit 0
/// has two links to routers without it, halves `weight` for each settled port, and reports links to nodes from a router with
/// bit 0 and marked links when the word at +20 is 9 or more (1). Returns 0.
#[unsafe(export_name = "rb_fn_245b8")]
#[unsafe(link_section = ".text.fn_245b8")]
#[inline(never)]
pub unsafe extern "C" fn assign_port_dimensions(base: u64, index: i64, dims: u64, seen: u64, weight: u64) -> i64 {
    unsafe {
        let limit = lw(base + 20);
        if lw(g!(-31528) + 7240) != 0 {
            fn_67d4c(g!(-31560) + 13392);
        }
        let pool = g!(-31560);
        let rec = record(base, index);
        let mut text = MaybeUninit::<[u8; 80]>::uninit();
        let buf = text.as_mut_ptr() as u64;
        let (mut unsettled, mut routers, mut nodes, mut marked, mut node_ports) = (0u64, 0i64, 0u64, 0u64, 0u64);
        for i in 0..8u64 {
            let port = i + 1;
            let ent = rec + 16 * i;
            let far = rd16(ent + 64) as i16 as i64;
            if far == -1 {
                continue;
            }
            let fr = record(base, far);
            let mut kind = rd8(fr + 32) as i64 | 0x40;
            let ports = (1u64 << i) & 0xff;
            let word = dims + 4 * port;
            if kind & 0xf == 1 {
                nodes += 1;
                node_ports = (node_ports | 1 << i) & 0xff;
            }
            if kind & 0xf == 2 {
                if rd16(rec + 38) & 2 != 0 {
                    if rd8(ent + 66) != rd8(rec + (((i + 4) & 7) << 4) + 66) {
                        fn_675f4(buf, pool + 13416);
                        fn_24178(base, index, ports, buf);
                        return 1;
                    }
                    continue;
                }
                let (mut end, mut er) = (far, fr);
                let mut exit_port = rd8(ent + 66) as u64;
                while rd16(er + 38) & 2 != 0 {
                    let k = (exit_port + 3) & 7;
                    end = rd16(er + 16 * k + 64) as i16 as i64;
                    exit_port = rd8(er + 16 * k + 66) as u64;
                    er = record(base, end);
                }
                'settled: {
                    if rd16(rec + 34) as i16 == -1 || rd16(er + 34) as i16 == -1 {
                        break 'settled;
                    }
                    if rd16(rec + 38) & 1 != 0 && rd16(er + 38) & 1 == 0 {
                        break 'settled;
                    }
                    let v = fn_236b4(rec + 32, er + 32);
                    if v < 0 {
                        break 'settled;
                    }
                    let mut w = lw(word);
                    let got;
                    if w & 0xc0 != 0 {
                        if lw(g!(-31528) + 7240) != 0 {
                            fn_67d4c(pool + if rd16(rec + 38) & 1 != 0 { 13464 } else { 13496 }, v as u64, port);
                            w = lw(word);
                        }
                        let new = (((w as u64 & !0xff00 | (v as u64) << 8) & !0xf | 2) & !0xc0) as u32;
                        wr32(weight, (lw(weight) >> 1) as u32);
                        wr32(word, new);
                        got = (new >> 8 & 0xff) as i64;
                    } else {
                        got = (w as u32 >> 8 & 0xff) as i64;
                    }
                    if v != got {
                        fn_675f4(buf, pool + 13528, got as u64, v as u64);
                        fn_24178(base, index, ports, buf);
                    }
                }
                if i != 0 {
                    let (mut t, mut n) = (rec, 0u64);
                    loop {
                        let mut v = rd16(t + 64) as i16 as i64;
                        let mut pb = rd8(t + 66) as u64;
                        let mut a = record(base, v);
                        if v != -1 && rd8(a + 32) == 2 {
                            while rd16(a + 38) & 2 != 0 {
                                let k = (pb + 3) & 7;
                                v = rd16(a + 16 * k + 64) as i16 as i64;
                                pb = rd8(a + 16 * k + 66) as u64;
                                a = record(base, v);
                            }
                        }
                        if v == end {
                            break;
                        }
                        t += 16;
                        n += 1;
                        if t == ent {
                            break;
                        }
                    }
                    if n != i {
                        continue;
                    }
                }
                if rd16(er + 38) & 1 != 0 {
                    kind = kind & !0x30 | 0x20;
                } else {
                    routers += 1;
                    if rd16(rec + 38) & 1 == 0 && (port != exit_port || (lw(word) & 0x80 != 0 && lw(weight) == 0)) {
                        unsettled += 1;
                        wr8(ent + 67, rd8(ent + 67) | 0x10);
                        marked = (marked | 1 << i) & 0xff;
                        let back = er + (exit_port << 4);
                        wr8(back + 51, rd8(back + 51) | 0x10);
                        kind = kind & !0x30 | 0x10;
                    }
                }
            }
            let w = lw(word);
            if w & 0x40 != 0 && w != kind && (kind >> 4) & 3 != 1 {
                if lw(g!(-31528) + 7240) != 0 {
                    fn_67d4c(pool + 13592, kind as u64);
                }
                fn_675f4(buf, pool + 13632);
                fn_24178(base, index, ports, buf);
                return -1;
            }
            if w & 0x80 != 0 && w & 0xf == 0 && (kind >> 4) & 3 != 1 {
                if lw(g!(-31528) + 7240) != 0 {
                    fn_67d4c(pool + if rd16(rec + 38) & 1 != 0 { 13664 } else { 13688 }, port, kind as u64);
                }
                if kind & 0xf == 2 {
                    wr32(weight, (lw(weight) >> 1) as u32);
                }
                wr32(word, kind as u32);
            }
        }
        let linked = rd16(rec + 38) & 1 != 0;
        if routers >= 2 && linked {
            wr32(seen, 1);
        }
        if nodes != 0 && linked {
            fn_675f4(buf, pool + 13712);
            fn_24178(base, index, node_ports, buf);
            return 1;
        }
        if unsettled != 0 && limit >= 9 {
            fn_675f4(buf, pool + 13744);
            fn_24178(base, index, marked, buf);
            return 1;
        }
        0
    }
}

/// 0x25784: Waits up to ten seconds for vector register 0x100 of the router `route` leads to to hold a key in its low
/// 48 bits (read into `*key_reg`; 0x52800 can end the wait early, 10 ms apart otherwise). A router that still has none then gets one:
/// the low 16 bits of register 0x108 become the id 0x25018 makes (or one from a PROM data word when it fails), bits 11:8
/// of register 0x28 are set to 7 and register 0x100 is written with what 0x24ef0 gives and the top 16 bits it had. Register
/// 0x118 is cleared after a wait that ended. 0, or -1 after printing the failure.
#[unsafe(export_name = "rb_fn_25784")]
#[unsafe(link_section = ".text.fn_25784")]
#[inline(never)]
pub unsafe extern "C" fn read_or_assign_router_key(route: u64, key_reg: u64) -> i64 {
    unsafe {
        const KEY: u64 = 0xFFFF_FFFF_FFFF;
        // The message to print (0 for none) with the code it shows, and whether register 0x118 is cleared after it.
        let (fmt, code, cleanup) = 'done: {
            let deadline = fn_6b73c() + 10_000_000;
            loop {
                let r = fn_5875c(route, 0, 0x100, key_reg);
                if r < 0 {
                    break 'done (15272, r, false);
                }
                if rd64(key_reg) & KEY != 0 {
                    return 0;
                }
                if fn_6b73c() >= deadline {
                    fn_680cc(g!(-31560) + 15336, route, fn_68724(fn_03ad4()) as u64);
                    return -1;
                }
                if fn_52800(route, 0, 0) == 0 {
                    break;
                }
                fn_6b79c(10_000);
            }
            let r = fn_5875c(route, 0, 0x100, key_reg);
            if r < 0 {
                break 'done (15272, r, true);
            }
            if rd64(key_reg) & KEY != 0 {
                break 'done (0, 0, true);
            }
            let mut word = MaybeUninit::<u64>::uninit();
            let r = fn_5875c(route, 0, 0x108, word.as_mut_ptr() as u64);
            if r < 0 {
                break 'done (15456, r, true);
            }
            let mut id = fn_25018(fn_6b5d0(), route);
            if id < 0 {
                fn_680cc(g!(-31560) + 15520, route, fn_68724(fn_03ad4()) as u64, id as u64);
                id = ((rd64(g!(-32488)) >> 43) & 0xFFFF) as i64;
            }
            let r = fn_58714(route, 0, 0x108, (crate::hw::sgi_get(word.as_ptr()) & 0xFFFF_FFFF_FFFF_0000) | id as u64);
            if r < 0 {
                break 'done (15616, r, true);
            }
            let mut cfg = MaybeUninit::<u64>::uninit();
            let r = fn_5875c(route, 0, 0x28, cfg.as_mut_ptr() as u64);
            if r < 0 {
                break 'done (15680, r, true);
            }
            let r = fn_58714(route, 0, 0x28, (crate::hw::sgi_get(cfg.as_ptr()) & !0xF00) | 0x700);
            if r < 0 {
                break 'done (15760, r, true);
            }
            let mut assigned = MaybeUninit::<u64>::uninit();
            if fn_24ef0(fn_6b5d0(), route, assigned.as_mut_ptr() as u64) != 0 {
                fn_680cc(g!(-31560) + 15840, route, fn_68724(fn_03ad4()) as u64);
            }
            let key = crate::hw::sgi_get(assigned.as_ptr()) | (rd64(key_reg) & 0xFFFF_0000_0000_0000);
            wr64(key_reg, key);
            let r = fn_58714(route, 0, 0x100, key);
            if r < 0 {
                break 'done (15928, r, true);
            }
            (0, 0, true)
        };
        if fmt != 0 {
            let rev = fn_68724(fn_03ad4()) as u64;
            fn_680cc(gv!(-31560) + fmt, route, rev, fn_27b70(code));
        }
        if cleanup {
            let r = fn_527dc(route);
            if r < 0 {
                let rev = fn_68724(fn_03ad4()) as u64;
                fn_680cc(gv!(-31560) + 15392, route, rev, fn_27b70(r));
                return -1;
            }
        }
        if fmt == 0 { 0 } else { -1 }
    }
}

/// 0x527dc: Writes 0 to vector register 0x118 of the chip `route` leads to.
#[unsafe(export_name = "rb_fn_527dc")]
#[unsafe(link_section = ".text.fn_527dc")]
#[inline(never)]
pub unsafe extern "C" fn clear_router_register_118(route: u64) -> i64 {
    unsafe { fn_58714(route, 0, 0x118, 0) }
}

/// 0x26ca4: Reads vector register 0x600000 of the chip `route` leads to into `*out`, printing the word with a debug word
/// set and the status text of a failure. After a second failure the router record `index` of `base` is marked: bit `bit` of
/// its byte at +0xc0, or for a record whose type byte is 1 bit 25 of its word at +0x24. The fourth argument is not used.
#[unsafe(export_name = "rb_fn_26ca4")]
#[unsafe(link_section = ".text.fn_26ca4")]
#[inline(never)]
pub unsafe extern "C" fn read_chip_id(base: u64, index: u64, bit: u64, _unused: u64, route: u64, out: u64) -> i64 {
    unsafe {
        let rec = pin(base + (index << 10));
        let mut fmt = 14776;
        let mut r;
        loop {
            r = fn_5875c(route, 0, 0x60_0000, out);
            if fmt == pin(14776) && lw(g!(-31520)) != 0 {
                fn_67d4c(g!(-31512) + 14736, route, rd64(out), r as u64);
            }
            if r >= 0 {
                return r;
            }
            let text = fn_27b70(r);
            fn_680cc(gv!(-31512) + fmt, route, text);
            if fmt != pin(14776) {
                break;
            }
            fmt = 14832;
        }
        if rd8(rec + 0x20) != 1 {
            wr8(rec + 0xC0, rd8(rec + 0xC0) | (1u32 << (bit & 31)) as u8);
        } else {
            wr32(rec + 0x24, rd32(rec + 0x24) | 0x200_0000);
        }
        r
    }
}

/// 0x26e18: Takes entries off the ring `queue` until it is empty, unless it is at the start. For each the router record
/// the entry names is searched through each port whose flag bit 0 is set (0x26f34, with `arg`), then marked as done
/// (bits 7:4 of its halfword at +38 become 2); a record that is not new gets its doubleword at +40 and the entry's printed. 0.
#[unsafe(export_name = "rb_fn_26e18")]
#[unsafe(link_section = ".text.fn_26e18")]
#[inline(never)]
pub unsafe extern "C" fn discover_queued_routers(base: u64, queue: u64, arg: u64) -> u64 {
    unsafe {
        if fn_26e04(queue) != 0 {
            return 0;
        }
        let mut entry = MaybeUninit::<[u64; 3]>::uninit();
        let at = entry.as_mut_ptr() as u64;
        loop {
            fn_26dc4(queue, at);
            let rec = pin(base + ((crate::hw::sgi_get(at as *mut i32) as u64) << 10));
            if rd16(rec + 38) as u64 & 0xF0 == pin(0x10) {
                let mut port = 1;
                let mut link = rec;
                loop {
                    if rd8(link + 0x43) & 1 != 0 {
                        fn_26f34(base, crate::hw::sgi_get(at as *mut i32) as i64, port, crate::hw::sgi_get(((at + 8)) as *mut u64), queue, arg);
                    }
                    port += 1;
                    link += 16;
                    if port == pin(9) {
                        break;
                    }
                }
                // `link` has stepped over all eight links of the record.
                wr16(link - 90, (rd16(link - 90) & 0xFF0F) | 0x20);
            } else {
                fn_680cc(gv!(-31512) + 17232, rd64(rec + 40), crate::hw::sgi_get(((at + 8)) as *mut u64));
            }
            if fn_26e04(queue) != 0 {
                return 0;
            }
        }
    }
}

/// 0x264f0: Makes the router `route` leads to known to the record table `base`, as seen through port `port` of record `from`
/// (`id` is the chip id word 0x26ca4 read, `link_arg` and `diag_arg` go to the link diagnostic 0x25088). The key it waits for
/// (0x25784) finds or appends the router's record, which takes its nibbles from the id and registers 0x50, 0x108, 0x10 and
/// register 8 of each port; the two records are linked and the diagnostic run; each port flag byte is then set from the id's
/// per-port bits and register 0x10. Returns the record's index, or -1 after a message.
#[unsafe(export_name = "rb_fn_264f0")]
#[unsafe(link_section = ".text.fn_264f0")]
#[inline(never)]
pub unsafe extern "C" fn add_discovered_router(base: u64, from: u64, port: u64, link_arg: u64, route: u64, id: u64, diag_arg: u64) -> i64 {
    unsafe {
        let debug = g!(-31536);
        if lw(debug) != 0 {
            fn_67d4c(g!(-31560) + 15992, route, id);
        }
        if (fn_27484(route) as i64) >= 15 {
            fn_680cc(g!(-31560) + 16032, route);
            return -1;
        }
        let mut word = MaybeUninit::<u64>::uninit();
        if fn_25784(route, word.as_mut_ptr() as u64) < 0 {
            return -1;
        }
        let word = crate::hw::sgi_get(word.as_ptr());
        let key = word & 0xFFFF_FFFF_FFFF;
        let mut index = fn_2572c(base, key);
        if index < 0 {
            index = fn_2565c(base, key);
            if index < 0 {
                return -1;
            }
        }
        let rec = base + ((index as u64) << 10);
        wr8(rec + 0x21, ((id >> 28) & 0xF) as u8);
        // The registers read next share one failure message.
        let mut v = MaybeUninit::<u64>::uninit();
        let mut r = fn_5875c(route, 0, 0x50, v.as_mut_ptr() as u64);
        'fail: {
            if r < 0 {
                break 'fail;
            }
            wr16(rec + 38, rd16(rec + 38) | (!(crate::hw::sgi_get(v.as_ptr()) >> 20) & 3) as u16);
            r = fn_5875c(route, 0, 0x108, v.as_mut_ptr() as u64);
            if r < 0 {
                break 'fail;
            }
            wr16(rec + 0xC2, crate::hw::sgi_get(v.as_ptr()) as u16);
            let near = base + (from << 10);
            let kind = rd8(near + 0x20);
            let link = if kind == 1 {
                near + 48
            } else if kind == 2 {
                near + 48 + (port << 4)
            } else {
                return -1;
            };
            let nibble = (id >> 52) & 0xF;
            wr16(link, index as u16);
            wr8(link + 2, nibble as u8);
            wr8(rec + (nibble << 4) + 50, port as u8);
            wr16(rec + (nibble << 4) + 48, from as u16);
            if lw(debug) != 0 {
                fn_67d4c(g!(-31560) + 16144);
            }
            let mut at = rec + 72;
            let mut p = 2u64;
            while p < 10 {
                r = fn_5875c(route, 0, ((p & 1) << 11) | ((p & 0xE) << 15) | 8, at);
                if r < 0 {
                    break 'fail;
                }
                p += 1;
                at += 16;
            }
            if lw(debug) != 0 {
                fn_67d4c(g!(-31560) + 16184);
            }
            if fn_25088(diag_arg, base, from, port, index as u64, link_arg, route) != 0 {
                fn_680cc(g!(-31560) + 16216);
                if rd8(near + 0x20) == 1 {
                    fn_680cc(g!(-31560) + 16264, rd16(near + 46) as i16 as u64);
                } else {
                    fn_680cc(g!(-31560) + 16288, port, rd16(near + 0xC2) as i16 as u64);
                }
                fn_680cc(g!(-31560) + 16336, nibble, rd16(rec + 0xC2) as i16 as u64);
            }
            let mut ports = MaybeUninit::<u64>::uninit();
            let mut seen = 0;
            if fn_5875c(route, 0, 0x10, ports.as_mut_ptr() as u64) < 0 {
                fn_680cc(g!(-31560) + 16376, route);
            } else {
                seen = crate::hw::sgi_get(ports.as_ptr());
            }
            if word & (1 << 63) != 0 {
                wr16(rec + 38, rd16(rec + 38) | 4);
                wr16(rec + 34, (((word >> 56) & 0x7F) | (((seen >> 8) & 0xF) << 7)) as u16);
            }
            let mut link = rec;
            let mut j = 0;
            while j < 8 {
                let flags = rd8(link + 0x43);
                if (id >> (37 + 2 * j)) & 1 != 0 {
                    wr8(link + 0x43, flags | 1);
                    wr8(link + 0x43, if (1u64 << j) & !seen != 0 { flags | 3 } else { (flags | 1) & !2 });
                } else {
                    wr8(link + 0x43, (flags & !1) | 2);
                }
                link += 16;
                j += 1;
            }
            return index;
        }
        let text = fn_27b70(r);
        fn_680cc(g!(-31560) + 16088, route, text);
        -1
    }
}

/// 0x26f34: Finds what answers at the end of `entry` extended by `port`, from record `index` of `base`: reads its chip id
/// (0x26ca4) and hands a hub (id field 0x3012) to 0x26938 and a router (0x3017) to 0x264f0, with `arg` for the link check.
/// A router that is new (bits 7:4 of its halfword at +38 clear) is also logged in `log` with its route and id and marked
/// as queued (bits 7:4 become 1). Anything else is reported and ignored (0); a failed id read gives its error.
#[unsafe(export_name = "rb_fn_26f34")]
#[unsafe(link_section = ".text.fn_26f34")]
#[inline(never)]
pub unsafe extern "C" fn identify_neighbour(base: u64, index: u64, port: u64, entry: u64, log: u64, arg: u64) -> i64 {
    unsafe {
        // The arguments wait in memory: the calls that follow want them in argument registers again.
        let mut kept = [c64!(base), c64!(index), c64!(port), c64!(entry), c64!(log), c64!(arg)];
        let kp = kept.as_mut_ptr() as u64;
        let route = fn_58268(entry, port);
        // The id lands where the log entry (a word, then the route and the id) wants it.
        let mut e = MaybeUninit::<[u64; 3]>::uninit();
        let at = e.as_mut_ptr() as *mut u64;
        let ip = core::ptr::addr_of_mut!((*e.as_mut_ptr())[2]) as u64;
        let r = fn_26ca4(rd64(kp), rd64(kp + 8), rd64(kp + 16), rd64(kp + 24), route, ip);
        if r < 0 {
            fn_680cc(g!(-31512) + 17120);
            return r;
        }
        let kind = (rd64(ip) >> 12) & 0xFFFF;
        if kind == 0x3012 {
            return fn_26938(rd64(kp), rd64(kp + 8), rd64(kp + 16), rd64(kp + 24), route, rd64(ip), rd64(kp + 40));
        }
        if kind != 0x3017 {
            fn_680cc(g!(-31512) + 17168, route, rd64(ip));
            return 0;
        }
        let r = fn_264f0(rd64(kp), rd64(kp + 8), rd64(kp + 16), rd64(kp + 24), route, rd64(ip), rd64(kp + 40));
        if r >= 0 {
            let rec = rd64(kp) + ((r as u64) << 10);
            if rd16(rec + 38) & 0xF0 == 0 {
                // Only the index's low word is written; the entry's other word is whatever the stack held.
                crate::hw::sgi_put(at as *mut i32, r as i32);
                crate::hw::sgi_put(at.add(1), route);
                fn_26454(rd64(kp + 32), at as u64);
                wr16(rec + 38, (rd16(rec + 38) & 0xFF0F) | 0x10);
            }
        }
        r
    }
}

/// 0xb1ec: Saves what the router `route` leads to says about its ports into the 88 bytes at `buf`: register 0 first, then
/// register 8 of each of the eight port blocks into `buf + 16 + 8 * port`, skipping a port whose bit `36 + 2 * port` of register 0
/// is set. A failed read leaves its error code in the port's word. An exception reports the node and that the state may be incomplete.
#[unsafe(export_name = "rb_fn_0b1ec")]
#[unsafe(link_section = ".text.fn_0b1ec")]
#[inline(never)]
pub unsafe extern "C" fn save_router_port_status(node: u64, route: u64, buf: u64) {
    unsafe {
        let mut c = MaybeUninit::<Catch>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        if fn_6b934(cp as u64, cp.add(SAVED) as u64) != 0 {
            fn_680cc(POOL_HI + 10368, node);
            fn_680cc(POOL_HI + 10424);
        } else {
            fn_58948(buf, 0, 88);
            let chip = cp.add(SCRATCH);
            let first = fn_1663c(route, node, 0, 0, chip as u64);
            for port in 0..8u32 {
                let slot = buf + 16 + 8 * port as u64;
                if first < 0 {
                    wr64(slot, first as u64);
                } else if rd64(chip as u64) & (1 << (36 + 2 * port)) == 0 {
                    let n = port + 2;
                    let reg = ((n & 1) << 11) | ((n & 0xE) << 15) | 8;
                    let r = fn_1663c(route, node, 0, reg as u64, slot);
                    if r < 0 {
                        wr64(slot, r as u64);
                    }
                }
            }
        }
        fn_6b99c(crate::hw::sgi_read(cp.add(SAVED)));
    }
}

/// 0x27b70: The text for the result `code` of a vector register access: -10 to 0 (as 32 bits) is the code's entry in the
/// table of routines the global pointer table holds, which returns the text in place of this routine; any other code gets the undefined-code text.
#[unsafe(export_name = "rb_fn_27b70")]
#[unsafe(link_section = ".text.fn_27b70")]
#[inline(never)]
#[allow(named_asm_labels)]
pub unsafe extern "C" fn vector_status_text(code: i64) -> u64 {
    unsafe {
        // 64-bit add: the same for the sign-extended 32-bit codes callers pass.
        let i = (code.wrapping_add(10)) as u64;
        if i < 11 {
            // A jump, not a call: the entry answers to our caller. The entry for -4 is the return below.
            asm!(".set push", ".set noreorder", "jr {t}", "daddiu $2, $2, 27944", ".set pop",
                 t = in(reg) crate::hw::rd64_in(g!(-31504) + (i << 3)), inout("$2") g!(-31496) => _);
        }
        let text = opaque(g!(-31496) + 28120);
        // The table entry for -4 points at the return, 0x30 into SGI's routine; a free link finds it by this label.
        asm!(".global rb_fn_27b70_at_30", "rb_fn_27b70_at_30:", options(nomem, nostack, preserves_flags));
        text
    }
}

/// 0x27c20: Sets the node id of the chip `route` leads to: replaces bits 39:32 of vector register 0x600000 with `id`.
/// Returns 0, or the first failing access's error code.
#[unsafe(export_name = "rb_fn_27c20")]
#[unsafe(link_section = ".text.fn_27c20")]
#[inline(never)]
pub unsafe extern "C" fn set_remote_node_id(route: u64, id: u64) -> i64 {
    unsafe {
        let mut word = MaybeUninit::<u64>::uninit();
        let r = fn_5875c(route, 0, 0x60_0000, word.as_mut_ptr() as u64);
        if r < 0 {
            return r;
        }
        let word = (crate::hw::sgi_get(word.as_ptr()) & g!(-32448)) | (id << 32);
        let r = fn_58714(route, 0, 0x60_0000, word);
        if r < 0 {
            return r;
        }
        0
    }
}

/// 0x27c90: Gives the chip `route` leads to the node number `nasid` (a number above 127 draws a warning but goes on): writes its
/// port offsets (0x274b8), sets its node id (0x27c20) and marks the local node's two register pairs for `nasid`. A failure of either
/// step prints its status text; the first ends the routine, the second goes on to the marks.
#[unsafe(export_name = "rb_fn_27c90")]
#[unsafe(link_section = ".text.fn_27c90")]
#[inline(never)]
pub unsafe extern "C" fn program_remote_node(nasid: i64, route: u64) -> u64 {
    unsafe {
        if nasid >= 128 {
            fn_680cc(gv!(-31496) + 7264, 127);
        }
        fn_680cc(gv!(-31496) + 7320, nasid as u64, route);
        let r = fn_274b8(route, fn_6b5d0(), nasid as u64);
        if r < 0 {
            return fn_680cc(gv!(-31496) + 7360, fn_27b70(r));
        }
        fn_680cc(gv!(-31496) + 7392, nasid as u64);
        let r = fn_27c20(route, nasid as u64);
        if r < 0 {
            fn_680cc(gv!(-31496) + 7424, fn_27b70(r));
        }
        let a = g!(-32680) + ((nasid as u64) << 33);
        let b = g!(-32536) + ((nasid as u64) << 33);
        wr64(a + 0x70, 1);
        wr64(a + 0x78, 1);
        wr64(b + 0x70, 1);
        wr64(b + 0x78, 1);
        fn_680cc(gv!(-31496) + 7440)
    }
}

/// 0x22bdc: For each node record of `base` (type byte 1, 1,024 bytes each, the count at +8) whose id halfword at +34 has
/// remainder `residue` modulo `modulus`, traces the route (0x21368) from it to every node record and sets the route in each
/// router it passes (0x20e8c); for a node with another id, also fills in the nibble of `table` (64 bytes a node, one nibble a
/// destination) that gives the hop count to it plus one. Returns 0, or -1 after a message when a node does not hang on a router
/// or a route cannot be traced; `next_hop`, `used_ports` and `ids` are passed on to the tracer.
#[unsafe(export_name = "rb_fn_22bdc")]
#[unsafe(link_section = ".text.fn_22bdc")]
#[inline(never)]
pub unsafe extern "C" fn distribute_route_info(
    base: u64, next_hop: u64, table: u64, used_ports: u64, ids: u64, residue: i64, modulus: i32,
) -> i64 {
    unsafe {
        let pool = g!(-31608);
        let mut count = lw(base + 8);
        let mut i = 0;
        let mut src = base;
        let base = opaque(base);
        while i < count {
            if rd8(src + 32) == 1 {
                let src_id = rd16(src + 34) as i16 as i32;
                core::hint::assert_unchecked(modulus != 0);
                if (src_id % modulus) as i64 == residue {
                    let src_hub = rd16(src + 48) as i16 as i64;
                    if src_hub == -1 || rd8(opaque(base + ((src_hub as u64) << 10)) + 32) != 2 {
                        fn_218dc(pool + 22112, i as u64);
                        return -1;
                    }
                    let mut j = 0;
                    let mut dst = base;
                    while j < count {
                        if rd8(dst + 32) == 1 {
                            let dst_hub = rd16(dst + 48) as i16 as i64;
                            let dst_id = rd16(dst + 34) as i16 as i32;
                            if dst_hub == -1 || rd8(opaque(base + ((dst_hub as u64) << 10)) + 32) != 2 {
                                fn_218dc(pool + 22112, j as u64);
                                return -1;
                            }
                            let route = fn_21368(base, src_hub, dst_hub, i as u64, j as u64, next_hop, used_ports, ids);
                            if lw(g!(-31536)) != 0 {
                                fn_67d4c(pool + 22176, i, src_hub, j, dst_hub, route);
                            }
                            if route == 0xF0 {
                                return -1;
                            }
                            fn_20e8c(base, i as u64, dst_id as i64 as u64, route, 0, 0, 1, 0);
                            if src_id != dst_id {
                                let slot = table + ((src_id as i64 as u64) << 6) + (dst_id / 2) as i64 as u64;
                                let nibble = ((dst_id % 2) ^ 1) as i64 as u64;
                                wr8(slot, fn_20e6c(rd8(slot) as u64, nibble, fn_27484(route) + 1) as u8);
                            }
                            count = lw(base + 8);
                        }
                        j += 1;
                        dst += 1024;
                    }
                }
            }
            i += 1;
            src += 1024;
        }
        0
    }
}

/// 0x52188: `links` is a router record's address + 32. 1 when every hub behind one of its eight links (halfwords 16 bytes
/// apart from `links + 32`; -1 is unused) has bits 31 and 16 of its flag word at +36 set, or when `skip` is not 0; else 0.
#[unsafe(export_name = "rb_fn_52188")]
#[unsafe(link_section = ".text.fn_52188")]
#[inline(never)]
pub unsafe extern "C" fn hubs_behind_links_ready(table: u64, links: u64, skip: u64) -> u64 {
    unsafe {
        let mut at = links;
        let end = links + 128;
        loop {
            let far = rd16(at + 32) as i16 as i64;
            at += 16;
            let other = table.wrapping_add((far as u64) << 10);
            if far != -1 && rd8(other + 32) == 1 && skip == 0 {
                let flags = lw(other + 36) as u64;
                if flags & 0x8000_0000 == 0 || flags & 0x1_0000 == 0 {
                    return 0;
                }
            }
            if at == end {
                return 1;
            }
        }
    }
}

/// 0x52784: Orders two records by the signed byte at +10, then by the unsigned doubleword at +0: -1, 0 or 1.
#[unsafe(export_name = "rb_fn_52784")]
#[unsafe(link_section = ".text.fn_52784")]
#[inline(never)]
pub unsafe extern "C" fn compare_record_order(a: u64, b: u64) -> i64 {
    unsafe {
        let (x, y) = (rd8(a + 10) as i8, rd8(b + 10) as i8);
        if x < y {
            return -1;
        }
        if y < x {
            return 1;
        }
        let (x, y) = (rd64(a), rd64(b));
        if x < y {
            return -1;
        }
        (y < x) as i64
    }
}

/// 0x528a0: 1 when exactly one bit of `v` is set, else 0.
#[unsafe(export_name = "rb_fn_528a0")]
#[unsafe(link_section = ".text.fn_528a0")]
#[inline(never)]
pub unsafe extern "C" fn has_single_bit(v: u64) -> u64 {
    if v == 0 {
        return 0;
    }
    let mut v = v;
    let mut seen = opaque(0);
    loop {
        if v & 1 != 0 {
            if seen != 0 {
                return 0;
            }
            seen = opaque(1);
        }
        v >>= 1;
        if v == 0 {
            return seen;
        }
    }
}

/// 0x52b58: For a record whose byte at +161 is -1, asks 0x52abc which of its eight links match `want` and returns 1 when
/// those links do not all lead to the same record, else 0. Rust is 28 bytes over SGI's span, so it runs from a hole.
#[unsafe(export_name = "rb_fn_52b58")]
#[unsafe(link_section = ".text.ovf.fn_52b58")]
#[inline(never)]
pub unsafe extern "C" fn links_reach_different_records(table: u64, rec: u64, want: u64) -> u64 {
    unsafe {
        let mut kept = 0;
        core::ptr::write_volatile(&mut kept, rec);
        if *((rec + 161) as *const i8) != -1 {
            return 0;
        }
        let mut mask = MaybeUninit::<u64>::uninit();
        if fn_52abc(table, rec, want, mask.as_mut_ptr()) == 0 {
            return 0;
        }
        let mask = crate::hw::sgi_get(mask.as_ptr());
        let mut at = core::ptr::read_volatile(&kept);
        let mut first: i64 = -1;
        let mut j = 0u32;
        loop {
            let far = crate::hw::sgi_get(((at + 32)) as *mut i16) as i64;
            if mask & 1u32.unchecked_shl(j) as i32 as i64 as u64 != 0 {
                if first == -1 {
                    first = far;
                } else if far != first {
                    return 1;
                }
            }
            j += 1;
            if j == 8 {
                return 0;
            }
            at += 16;
        }
    }
}

/// 0x52d80: Prints the notice for the first node record of `table` (count at +8, 1,024 bytes each) whose byte at +32 is 1,
/// bit 28 of its word at +36 is set and byte at +40 is `want`, naming the halfword at +34, and returns 1; else 0.
#[unsafe(export_name = "rb_fn_52d80")]
#[unsafe(link_section = ".text.fn_52d80")]
#[inline(never)]
pub unsafe extern "C" fn report_hub_with_partition(table: u64, want: u64) -> u64 {
    unsafe {
        let count = crate::hw::sgi_get(((table + 8)) as *mut i32) as i64;
        if count <= 0 {
            return 0;
        }
        let end = table + ((count as u64) << 10);
        let mut rec = table;
        let mut found = 0;
        loop {
            if rd8(rec + 32) == 1 && rd32(rec + 36) & 0x1000_0000 != 0 && want == rd8(rec + 40) as u64 {
                fn_680cc(gv!(-28944) + 23632, rd16(rec + 34) as i16 as u64);
                found = 1;
                break;
            }
            rec += 1024;
            if rec >= end {
                break;
            }
        }
        found
    }
}

/// 0x58268: Adds `port` to the hop string `route` as the nibble after its last: one more hop.
#[unsafe(export_name = "rb_fn_58268")]
#[unsafe(link_section = ".text.fn_58268")]
#[inline(never)]
pub unsafe extern "C" fn add_route_hop(route: u64, port: u64) -> u64 {
    unsafe {
        // The count is a word here: the shift amount then comes straight from `sll`.
        #[allow(clashing_extern_declarations)]
        unsafe extern "C" {
            #[link_name = "fn_27484"]
            fn first_zero_nibble(w: u64) -> i32;
        }
        let kept = port;
        let at = first_zero_nibble(route);
        route | (core::ptr::read_volatile(&kept) << (at << 2) as i64)
    }
}

/// 0x58714: `vector_write_register` through the local node: 0x163a4 with the node from 0x6b5d0.
#[unsafe(export_name = "rb_fn_58714")]
#[unsafe(link_section = ".text.fn_58714")]
#[inline(never)]
pub unsafe extern "C" fn write_local_router_register(route: u64, space: u64, reg: u64, value: u64) -> i64 {
    unsafe {
        let args = [space, reg, value];
        let node = fn_6b5d0();
        let a = core::ptr::read_volatile(&args);
        fn_163a4(route, node, a[0], a[1], a[2])
    }
}

/// 0x5875c: `vector_read_register` through the local node: 0x1663c with the node from 0x6b5d0.
#[unsafe(export_name = "rb_fn_5875c")]
#[unsafe(link_section = ".text.fn_5875c")]
#[inline(never)]
pub unsafe extern "C" fn read_local_router_register(route: u64, space: u64, reg: u64, out: u64) -> i64 {
    unsafe {
        let args = [space, reg, out];
        let node = fn_6b5d0();
        let a = core::ptr::read_volatile(&args);
        fn_1663c(route, node, a[0], a[1], a[2])
    }
}

/// 0x50ec8: Walks the 1,024-byte node entries of `table` (count at +8) for one of type 1 whose byte at +40 is `id` (or any when
/// `id` is -1) and whose word at +36 has bit 31 clear. 0x51a98 is asked about it with the halfword at +34 and `first` receives a
/// record; the walk ends with 0 at the first entry where a record came back and bit 2 of its byte at +9 is clear (with `flag`
/// nonzero: set), else -1.
#[unsafe(export_name = "rb_fn_50ec8")]
#[unsafe(link_section = ".text.fn_50ec8")]
#[inline(never)]
pub unsafe extern "C" fn find_node_by_record_flag(table: u64, key: u64, first: *mut u64, second: u64, id: u64, flag: u64) -> u64 {
    unsafe {
        let mut count = lw(table + 8) as i32;
        let mut i = 0i32;
        let mut e = table;
        while i < count {
            if rd8(e + 32) == 1 && (id == rd8(e + 40) as u64 || id == u64::MAX) && rd32(e + 36) & 0x8000_0000 == 0 {
                if fn_51a98(rd16(e + 34) as i16 as i64, key, first as u64, second) == 0 {
                    let rec = crate::hw::sgi_get(first);
                    if rec != 0 && ((rd8(rec + 9) & 4 != 0) == (flag != 0)) {
                        return 0;
                    }
                }
                count = lw(table + 8) as i32;
            }
            i += 1;
            e += 1024;
        }
        u64::MAX
    }
}

/// 0x52800: Polls bit 0 of register 0x518 of the router `route` leads to, `delay` microseconds apart, for up to `timeout`
/// microseconds. 0 when it clears, a failed read's code, or -9 when the time is up.
/// Rust is 8 bytes over SGI's span, so it runs from a hole.
#[unsafe(export_name = "rb_fn_52800")]
#[unsafe(link_section = ".text.ovf.fn_52800")]
#[inline(never)]
pub unsafe extern "C" fn wait_router_register_clear(route: u64, delay: u64, timeout: u64) -> i64 {
    unsafe {
        let mut cell = MaybeUninit::<u64>::uninit();
        let deadline = timeout.wrapping_add(fn_6b73c());
        loop {
            let r = fn_5875c(route, 0, 0x518, cell.as_mut_ptr() as u64);
            if r < 0 {
                return r;
            }
            let bit = crate::hw::sgi_read(cell.as_ptr()) & 1;
            crate::hw::sgi_write(cell.as_mut_ptr(), bit);
            if bit == 0 {
                return 0;
            }
            if fn_6b73c() >= deadline {
                return -9;
            }
            fn_6b79c(delay);
        }
    }
}

/// 0x52abc: For each of the eight links of the record at `rec + 32` (16 bytes apart, the far record's index in the halfword,
/// -1 for none) whose far record in `table` is a type 2 with byte 193 equal to `want` or a type 1 with byte 40 equal to it, sets
/// that link's bit in `*ports` (cleared first). 1 when any matched, else 0.
#[unsafe(export_name = "rb_fn_52abc")]
#[unsafe(link_section = ".text.fn_52abc")]
#[inline(never)]
pub unsafe extern "C" fn match_links_to_id(table: u64, rec: u64, want: u64, ports: *mut u64) -> u64 {
    unsafe {
        let mut found = 0;
        let mut mask = 0u64;
        crate::hw::sgi_put(ports, 0);
        let mut at = rec;
        let mut j = 0u32;
        loop {
            let idx = rd16(at + 32) as i16 as i64;
            at += 16;
            if idx != -1 {
                let far = table.wrapping_add((idx << 10) as u64);
                let kind = rd8(far + 32);
                if (kind == 2 && want == rd8(far + 193) as u64) || (kind == 1 && want == rd8(far + 40) as u64) {
                    found = 1;
                    mask |= 1u32.unchecked_shl(j) as i32 as i64 as u64;
                    crate::hw::sgi_put(ports, mask);
                }
            }
            j += 1;
            if j == 8 {
                return found;
            }
        }
    }
}

/// 0x52c74: For the node record `index` of `table`, with its wanted id the signed byte at +193 (-1: nothing to do), goes
/// over its eight links (16 bytes apart from +64, far index in the halfword, flags in the byte at +67) and sets bit 1 of a
/// link's flags when it leads nowhere, to a type 1 record whose byte at +40 is not the id, or to a type 2 record whose byte at
/// +193 is not the id and from which 0x52b58 finds no links reaching different records; otherwise clears it. Returns 0.
#[unsafe(export_name = "rb_fn_52c74")]
#[unsafe(link_section = ".text.fn_52c74")]
#[inline(never)]
pub unsafe extern "C" fn mark_links_off_the_path(table: u64, index: u64) -> u64 {
    unsafe {
        let rec = table.wrapping_add(index << 10);
        let want = rd8(rec + 193) as i8 as i64 as u64;
        if want == u64::MAX {
            return 0;
        }
        let mut flag = rec + 67;
        let end = rec + 195;
        loop {
            let idx = rd16(flag - 3) as i16 as i64;
            let far = table.wrapping_add((idx << 10) as u64);
            let off = if idx == -1 {
                true
            } else {
                let kind = rd8(far + 32);
                if kind == 1 && want != rd8(far + 40) as u64 {
                    true
                } else if kind == 2 && want != rd8(far + 193) as u64 {
                    fn_52b58(table, far + 32, want) == 0
                } else {
                    false
                }
            };
            let flags = rd8(flag);
            wr8(flag, if off { flags | 2 } else { flags & !2 });
            flag += 16;
            if flag == end {
                return 0;
            }
        }
    }
}

/// 0x52e08: Puts `new` into the singly linked list whose head pointer is at `*head` (links at +16), ordered by 0x52784. When a
/// record that compares equal is already there it returns it and changes nothing, else 0.
/// Rust is 20 bytes over SGI's span, so it runs from a hole.
#[unsafe(export_name = "rb_fn_52e08")]
#[unsafe(link_section = ".text.ovf.fn_52e08")]
#[inline(never)]
pub unsafe extern "C" fn insert_record_in_order(new: u64, head: *mut u64) -> u64 {
    unsafe {
        let mut link = head as u64;
        loop {
            let cur = rd64(link);
            if cur != 0 {
                let c = fn_52784(new, cur);
                if c == 0 {
                    return cur;
                }
                if c > 0 {
                    link = cur + 16;
                    continue;
                }
            }
            wr64(link, new);
            wr64(new + 16, cur);
            return 0;
        }
    }
}

/// 0x582a0: For each node index in the halfword list `list` (count in its first halfword), when the record's doubleword at
/// +784 in `table` is nonzero writes it to register `0x8000 | n << 3` of the router at +776 (0x58714). 0, or -1 when a write fails.
#[unsafe(export_name = "rb_fn_582a0")]
#[unsafe(link_section = ".text.fn_582a0")]
#[inline(never)]
pub unsafe extern "C" fn write_listed_router_registers(table: u64, list: u64, n: u64) -> i64 {
    unsafe {
        let reg = (n << 3) | 0x8000;
        let mut k = 0u64;
        while (k as i64) < rd16(list) as i16 as i64 {
            let rec = table.wrapping_add(((rd16(list + 2 + 2 * k) as i16 as i64) << 10) as u64);
            let value = rd64(rec + 784);
            if value != 0 {
                if fn_58714(rd64(rec + 776), 0, reg, value) < 0 {
                    return -1;
                }
            }
            k += 1;
        }
        0
    }
}

/// 0x5ce88: Writes `value` to register `reg` of the router the lookup 0x5306c gives for `name` through the local node (0x58714).
/// 0, or -1 after printing why it failed.
/// Rust is 4 bytes over SGI's span, so it runs from a hole.
#[unsafe(export_name = "rb_fn_5ce88")]
#[unsafe(link_section = ".text.ovf.fn_5ce88")]
#[inline(never)]
pub unsafe extern "C" fn write_named_router_register(ctx: u64, name: u64, reg: u64, value: u64) -> i64 {
    unsafe {
        let args = [name, value];
        let route = fn_5306c(ctx, 0, name, 0);
        if route == -1 {
            fn_680cc(gv!(-28872) + 488, core::ptr::read_volatile(&args[0]));
            return -1;
        }
        let r = fn_58714(route as u64, 0, reg as i32 as i64 as u64, core::ptr::read_volatile(&args[1]));
        if r < 0 {
            let text = fn_27b70(r);
            fn_680cc(gv!(-28872) + 544, text, core::ptr::read_volatile(&args[0]), route, reg);
            return -1;
        }
        0
    }
}

/// 0x5cf3c: `write_named_router_register`'s twin for a read: the value goes to `*out` (0x5875c).
/// Rust is 4 bytes over SGI's span, so it runs from a hole.
#[unsafe(export_name = "rb_fn_5cf3c")]
#[unsafe(link_section = ".text.ovf.fn_5cf3c")]
#[inline(never)]
pub unsafe extern "C" fn read_named_router_register(ctx: u64, name: u64, reg: u64, out: u64) -> i64 {
    unsafe {
        let args = [name, out];
        let route = fn_5306c(ctx, 0, name, 0);
        if route == -1 {
            fn_680cc(gv!(-28872) + 488, core::ptr::read_volatile(&args[0]));
            return -1;
        }
        let r = fn_5875c(route as u64, 0, reg as i32 as i64 as u64, core::ptr::read_volatile(&args[1]));
        if r < 0 {
            let text = fn_27b70(r);
            fn_680cc(gv!(-28872) + 600, text, core::ptr::read_volatile(&args[0]), route, reg);
            return -1;
        }
        0
    }
}

/// 0x509b8: Looks up the router `name` leads to from the local node, waits for it to be idle and reads its board
/// information into `out` (0x508a0, 512-byte kind), then clears register 0x118. 0, or -1 after printing why not.
#[unsafe(export_name = "rb_fn_509b8")]
#[unsafe(link_section = ".text.fn_509b8")]
#[inline(never)]
pub unsafe extern "C" fn read_router_board_info(name: u64, out: u64) -> i64 {
    unsafe {
        let kept = out;
        let route = fn_5306c(fn_6b5d0() << 33 | 0xA800_0000_0200_0000, 0, name, 0);
        if route == -1 {
            fn_680cc(POOL_LOW + 3168);
            return -1;
        }
        if (fn_52800(route as u64, 10000, 3_000_000) as i64) < 0 {
            fn_680cc(POOL_LOW + 3216, route);
            return -1;
        }
        let got = fn_508a0(core::ptr::read_volatile(&kept), fn_6b5d0(), 0x200, route as u64);
        if fn_527dc(route as u64) < 0 {
            fn_680cc(POOL_LOW + 3272, route);
            return -1;
        }
        if got == 0 {
            return 0;
        }
        fn_680cc(POOL_LOW + 3336, route);
        -1
    }
}

/// 0x515e8: For each used link of the router entry `rec` (flags bit 1 clear) that leads to a type 1 node entry of `table` whose
/// bit 31 is clear, looks that node's record up (0x51a98) and, unless the node entry is already known (0x50ec8), writes the
/// router's half and the board slot's word into the record's port `port` (halfword at +72, word at +76 of its eight bytes
/// per port). 0, or -1 after printing why not.
/// Rust is 12 bytes over SGI's span, so it runs from a hole.
#[unsafe(export_name = "rb_fn_515e8")]
#[unsafe(link_section = ".text.ovf.fn_515e8")]
#[inline(never)]
pub unsafe extern "C" fn connect_router_port_to_hub(table: u64, rec: u64, entry: u64, port: u64) -> i64 {
    unsafe {
        let mut slot = c64!(0u64);
        let mut first = MaybeUninit::<u64>::uninit();
        let mut second = MaybeUninit::<u64>::uninit();
        if fn_51000(rd16(entry + 2) as i16 as i64, rd64(entry + 32), &mut slot as *mut u64 as u64, 0) != 0 {
            fn_680cc(gv!(-28944) + 31536, rd16(entry + 2) as i16 as u64);
            return -1;
        }
        let mut link = rec;
        let end = rec + 128;
        while link != end {
            let idx = rd16(link + 32) as i16 as i64;
            if idx != -1 && rd8(link + 35) & 2 == 0 {
                let node = table.wrapping_add((idx << 10) as u64);
                if rd8(node + 32) == 1 && rd32(node + 36) & 0x8000_0000 == 0 {
                    let a = first.as_mut_ptr() as u64;
                    let b = second.as_mut_ptr() as u64;
                    let found = fn_51a98(rd16(node + 34) as i16 as i64, rd64(rec + 8), a, b);
                    if found != 0 && fn_50ec8(table, rd64(rec + 8), a, b, rd8(rec + 161) as i8 as i64, 0) != 0 {
                        fn_680cc(gv!(-28944) + 31712, rd16(node + 34) as i16 as u64);
                        return -1;
                    }
                    let at = crate::hw::sgi_get(second.as_ptr()) + (port << 3);
                    wr32(at + 76, c64!(slot) as u32);
                    wr16(at + 72, rd16(entry + 2));
                }
            }
            link += 16;
        }
        0
    }
}

/// 0x51754: Connects the node entry `entry` to its board slot (0x51000) for the far entry `far`. A type 2 far entry is a
/// router: the local node's record for it (0x51a98, then 0x50ec8 for a duplicate) is the link; a type 1 far entry (bit 31
/// clear) is the record 0x50d54 finds in its node. The slot gets the record's halfword at +32 and word, and bit 0 of
/// its byte at +62 when bit 1 of the entry's byte at +19 is set. 0, or -1 after printing why not.
#[unsafe(export_name = "rb_fn_51754")]
#[unsafe(link_section = ".text.fn_51754")]
#[inline(never)]
pub unsafe extern "C" fn connect_hub_port(entry: u64, far: u64) -> i64 {
    unsafe {
        let mut found = c64!(0u64);
        let mut first = MaybeUninit::<u64>::uninit();
        let mut second = MaybeUninit::<u64>::uninit();
        if fn_51000(rd16(entry + 2) as i16 as i64, rd64(entry + 32), first.as_mut_ptr() as u64, second.as_mut_ptr() as u64) != 0 {
            fn_680cc(gv!(-28944) + 31536, rd16(entry + 2) as i16 as u64);
            return -1;
        }
        let kind = rd8(far);
        if kind == 2 {
            if fn_51a98(rd16(entry + 2) as i16 as i64, rd64(far + 8), &mut found as *mut u64 as u64, 0) != 0 {
                let local = fn_6b5d0() << 33 | gv!(-32440);
                let at = &mut found as *mut u64 as u64;
                if fn_50ec8(local, rd64(far + 8), at, 0, rd8(far + 161) as i8 as i64, 0) != 0 {
                    fn_680cc(gv!(-28944) + 31592, rd16(entry + 2) as i16 as u64, rd16(entry + 16) as i16 as u64);
                    return -1;
                }
            }
        } else if kind == 1 {
            if rd32(far + 4) & 0x8000_0000 != 0 {
                return 0;
            }
            found = c64!(fn_50d54(rd16(far + 2) as i16 as i64, 17, rd64(far + 32)));
        } else {
            found = c64!(0);
        }
        if c64!(found) == 0 {
            fn_680cc(gv!(-28944) + 31656, rd16(entry + 2) as i16 as u64, rd16(entry + 16) as i16 as u64);
            return -1;
        }
        let second = crate::hw::sgi_get(second.as_ptr());
        wr16(second + 60, rd16(c64!(found) + 32));
        wr32(second + 64, c64!(found) as u32);
        if rd8(entry + 19) & 2 != 0 {
            wr8(second + 62, rd8(second + 62) | 1);
        }
        0
    }
}

/// 0x518c8: Over the node entries of `table` (count at +8, 1,024 bytes apart, entries at +32): a type 1 entry with byte 40
/// `id`, bit 31 clear and a used link halfword at +48 (flags bit 1 clear) is connected (0x51754) to that link's entry; a type
/// 2 entry with byte 193 `id` has each used link connected by what is on the far side (type 1: 0x515e8 unless bit 31 is set;
/// type 2: 0x51110; else a message). The count is read again after each connection. Returns 0.
#[unsafe(export_name = "rb_fn_518c8")]
#[unsafe(link_section = ".text.fn_518c8")]
#[inline(never)]
pub unsafe extern "C" fn walk_links(table: u64, id: u64) -> i64 {
    unsafe {
        let mut count = lw(table + 8);
        let mut i = 0i64;
        let mut e = table;
        if count > 0 {
            loop {
                let kind = rd8(e + 32);
                if kind == 1 {
                    let idx = rd16(e + 48) as i16 as i64;
                    if id == rd8(e + 40) as u64 && rd32(e + 36) & 0x8000_0000 == 0 && idx != -1 && rd8(e + 51) & 2 == 0 {
                        fn_51754(e + 32, table.wrapping_add((idx << 10) as u64) + 32);
                        count = lw(table + 8);
                    }
                } else if kind == 2 && id == rd8(e + 193) as u64 {
                    let mut link = e;
                    let mut port = 1u64;
                    loop {
                        let idx = rd16(link + 64) as i16 as i64;
                        if idx != -1 && rd8(link + 67) & 2 == 0 {
                            let far = table.wrapping_add((idx << 10) as u64);
                            let far_kind = rd8(far + 32);
                            if far_kind == 1 {
                                if rd32(far + 36) & 0x8000_0000 == 0 {
                                    fn_515e8(table, e + 32, far + 32, port);
                                }
                            } else if far_kind == 2 {
                                fn_51110(table, e + 32, far + 32, port);
                            } else {
                                fn_680cc(gv!(-28944) + 31488);
                            }
                        }
                        port += 1;
                        link += 16;
                        if link == e + 128 {
                            break;
                        }
                    }
                    count = lw(table + 8);
                }
                i += 1;
                e += 1024;
                if i >= count {
                    break;
                }
            }
        }
        0
    }
}

/// 0x5260c: Makes a board for `first` (0x51e88) and notes it in the 128-bit set at +26,504 of the PROM's node table (cleared
/// first); then for each type 1 entry of `table` with byte 40 `id` whose halfword at +34 is not in the set makes its board
/// too and adds it. The first failing result, else 0.
/// Rust is 12 bytes over SGI's span, so it runs from a hole.
#[unsafe(export_name = "rb_fn_5260c")]
#[unsafe(link_section = ".text.ovf.fn_5260c")]
#[inline(never)]
pub unsafe extern "C" fn make_boards_for_node_id(table: u64, first: u64, a: u64, b: u64, id: u64) -> u64 {
    unsafe {
        let result = fn_51e88(table, first, a, b);
        if result != 0 {
            return result;
        }
        let set = || g!(-28936) + 26504;
        fn_64198(set(), 24);
        let mut h = first;
        let mut i = 0i64;
        let mut e = table;
        loop {
            if (h as i64) < 128 {
                let w = set() + ((h >> 6) << 3);
                wr64(w, rd64(w) | 1u64 << (63 - (h & 63)));
            }
            let count = lw(table + 8);
            loop {
                if i >= count {
                    return 0;
                }
                let cur = e;
                i += 1;
                e += 1024;
                if rd8(cur + 32) == 1 && id == rd8(cur + 40) as u64 {
                    h = rd16(cur + 34) as i16 as i64 as u64;
                    if (h >> 6).wrapping_add(1) >= 4 || rd64(set() + ((h >> 6) << 3)) & (1u64 << (63 - (h & 63))) == 0 {
                        let r = fn_51e88(table, h, a, b);
                        if r != 0 {
                            return r;
                        }
                        break;
                    }
                }
            }
        }
    }
}

/// 0x528dc: Waits for the router `route` to be idle (0x52800), then sets (`op` not 1) or clears (`op` 1) the bits of `bits`
/// (a byte) in register 0x10 when `which` has bit 0, and, when it has bit 1, in the register of each port whose bit is set in
/// `ports` (register `(p & 1) << 11 | (p & 14) << 15 | 0x18` for p from 2). Register 0x118 is cleared at the end. The last
/// register result, or -1 when that clear fails; the wait's result when it fails.
#[unsafe(export_name = "rb_fn_528dc")]
#[unsafe(link_section = ".text.fn_528dc")]
#[inline(never)]
pub unsafe extern "C" fn change_router_mask_bits(route: u64, bits: u64, op: u64, which: u64, ports: u64) -> i64 {
    unsafe {
        let mut value = MaybeUninit::<u64>::uninit();
        let mut r = fn_52800(route, 10000, 3_000_000) as i64;
        if r < 0 {
            fn_680cc(gv!(-28952) + 23248, route);
            return r;
        }
        let at = value.as_mut_ptr() as u64;
        let byte = bits & 0xFF;
        'work: {
            if which & 1 != 0 {
                r = fn_5875c(route, 0, 0x10, at);
                if r < 0 {
                    break 'work;
                }
                let v = crate::hw::sgi_get(value.as_ptr());
                crate::hw::sgi_put(value.as_mut_ptr(), if op == 1 { v & !byte } else { byte | v });
                r = fn_58714(route, 0, 0x10, crate::hw::sgi_get(value.as_ptr()));
                if r < 0 {
                    break 'work;
                }
            }
            if which & 2 != 0 {
                let mut j = 0u32;
                loop {
                    if ports & (1u64 << j) != 0 {
                        let p = opaque(j as u64 + 2) as u32;
                        let reg = ((p & 1) << 11 | (p & 14) << 15 | 0x18) as u64;
                        r = fn_5875c(route, 0, reg, at);
                        if r < 0 {
                            break 'work;
                        }
                        let v = crate::hw::sgi_get(value.as_ptr());
                        crate::hw::sgi_put(value.as_mut_ptr(), if opaque(op) == 1 { !byte & v } else { byte | v });
                        r = fn_58714(route, 0, reg, crate::hw::sgi_get(value.as_ptr()));
                        if r < 0 {
                            break 'work;
                        }
                    }
                    j += 1;
                    if j == 8 {
                        break;
                    }
                }
            }
        }
        if fn_527dc(route) < 0 {
            fn_680cc(gv!(-28952) + 23304, route);
            return -1;
        }
        r
    }
}

/// 0x58400: For router record `index` of `table`, whose parent port is bits 17:14 of its doubleword at +784 and whose route is
/// at +776, looks at its eight links: a type 2 neighbour (not the first record) with bits 17:14 of its +784 clear is claimed
/// (the link's far port into those bits, the route extended by this link's port 0x58268, its index appended to the halfword
/// list `list`); one that is the first, or already claimed, and whose port is this record's parent port is remembered. A type 1
/// neighbour whose bits 28 and 16 of the word at +36 are clear is counted. The low six bits of +784 become the count when
/// anything was claimed or counted, and the remembered neighbour's port set at +784 gets this port's bit.
#[unsafe(export_name = "rb_fn_58400")]
#[unsafe(link_section = ".text.fn_58400")]
#[inline(never)]
pub unsafe extern "C" fn claim_router_neighbours(table: u64, index: u64, list: *mut i16) {
    unsafe {
        let rec = table.wrapping_add(index << 10);
        let parent = (rd64(rec + 784) >> 14) & 0xF;
        let route = rd64(rec + 776);
        let mut claimed = false;
        let mut hubs = 0u64;
        let mut parent_link = 0u64;
        let mut parent_port = 0u64;
        let mut j = 1u64;
        while j != 9 {
            let at = rec + (j << 4);
            let idx = rd16(at + 48) as i16 as i64;
            let far = table.wrapping_add((idx << 10) as u64);
            let port = rd8(at + 50) as u64;
            let kind = rd8(far + 32);
            if kind == 2 {
                if idx == 1 || rd64(far + 784) & 0x3C000 != 0 {
                    if parent == j {
                        parent_link = far + 776;
                        parent_port = port;
                    }
                } else {
                    claimed = true;
                    wr64(far + 784, rd64(far + 784) & 0xFFFF_FFFF_FFFC_3FFF | port << 14);
                    wr64(far + 776, fn_58268(route, j));
                    let n = crate::hw::sgi_get(list);
                    crate::hw::sgi_put(list, n + 1);
                    crate::hw::sgi_put(list.add(n as usize + 1), idx as i16);
                }
            } else if kind == 1 && rd32(far + 36) & 0x1000_0000 == 0 && rd32(far + 36) & 0x1_0000 == 0 {
                hubs += 1;
            }
            j += 1;
        }
        if claimed || hubs != 0 {
            wr64(rec + 784, hubs | rd64(rec + 784) & !0x3F);
            if parent_link != 0 {
                let w = rd64(parent_link + 8);
                let bit = (1u32.wrapping_shl(parent_port as u32 - 1) as i32 as i64 as u64) | (w >> 6) & 0xFF;
                wr64(parent_link + 8, w & 0xFFFF_FFFF_FFFF_C03F | bit << 6);
            }
        }
    }
}

/// 0x29054: Sends one vector request (register `reg` of the chip `route` leads to, `write` the command code: 0 reads, 1 writes
/// `*buf`) through the local vector registers and polls the status for its valid bit up to 10,000 times, printing every fault
/// flag the answer shows. Gives 0 when clean, else -1 (a down local link or a timeout included). A code other than 1 stores the read-data
/// register at `buf`; a non-zero code writes `*buf` first.
#[unsafe(export_name = "rb_fn_29054")]
#[unsafe(link_section = ".text.fn_29054")]
#[inline(never)]
pub unsafe extern "C" fn poll_vector_status(route: u64, reg: u64, write: u64, buf: u64) -> i64 {
    unsafe {
        if fn_34b50() == 0 {
            fn_680cc(gv!(-31496) + 6616);
            return -1;
        }
        let clear = g!(-32400);
        rd64(g!(-32416));
        wr64(g!(-32408), route);
        wr64(g!(-32392), clear);
        wr64(g!(-32384), clear);
        let data = if write != 0 { rd64(buf) } else { clear };
        let masked = reg & 0xFF_FFF8;
        wr64(g!(-32376), data);
        wr64(g!(-32368), masked | write | (0x123 << 40));
        let mut polls = 0u64;
        let status = loop {
            let s = rd64(g!(-32360));
            if s >> 63 != 0 {
                break s;
            }
            polls += 1;
            if polls == 10000 {
                fn_680cc(gv!(-31496) + 6648, 10000u64);
                if write != 1 {
                    wr64(buf, rd64(g!(-32384)));
                }
                return -1;
            }
        };
        let f = gv!(-31496);
        fn_680cc(f + 6696);
        fn_680cc(f + 6704);
        let mut bad = false;
        if status >> 62 & 1 != 0 {
            fn_680cc(f + 6712);
            bad = true;
        }
        match status & 7 {
            4 => {
                fn_680cc(f + 6728);
                bad = true;
            }
            5 => {
                fn_680cc(f + 6744);
                bad = true;
            }
            6 => {
                fn_680cc(f + 6760);
                bad = true;
            }
            _ => {}
        }
        if status >> 40 & 0x7FF != 0x123 {
            fn_680cc(f + 6776);
            bad = true;
        }
        if status >> 32 & 0xFF != 0 {
            fn_680cc(f + 6800, status >> 32 & 0xFF);
            bad = true;
        }
        if masked != status & 0xFF_FFF8 {
            fn_680cc(f + 6824);
            bad = true;
        }
        if bad {
            fn_680cc(f + 6848, status >> 51 & 0x7FF);
        }
        fn_680cc(f + 6864, polls);
        if bad {
            fn_680cc(f + 6880, rd64(g!(-32392)));
            fn_680cc(f + 6912, rd64(g!(-32384)));
        }
        if write != 1 {
            wr64(buf, rd64(g!(-32384)));
        }
        if bad { -1 } else { 0 }
    }
}

/// 0x27da0: The network setup command, `(args, argc)`. Refused with a message naming the platform when the platform register's
/// type field is 4; a down local link is reported. With a count it pops a node number and a route and gives the node to
/// `program_remote_node`. Without, it runs the discovery (0x587a4, mode 2), numbers the nodes, lists the NASIDs, calculates
/// and distributes the routes and sets each remote node's id; a failed id set prints its status text and ends the command.
#[unsafe(export_name = "rb_fn_27da0")]
#[unsafe(link_section = ".text.fn_27da0")]
#[inline(never)]
pub unsafe extern "C" fn configure_network_command(args: u64, argc: u64) {
    unsafe {
        let mut popped = [0u64; 2];
        if argc != 0 {
            popped[0] = fn_3d28c(args) & 0xFFFF;
            popped[1] = fn_3d28c(args);
        }
        let id = g!(-32624);
        // The register is read three times, as SGI's code does.
        if rd64(id) & 0xF000 == 0x4000 {
            let name = if rd64(id) & 0xF000 == 0x4000 {
                POOL + 4416
            } else if rd64(id) & 0xF000 == 0x8000 {
                POOL + 4424
            } else {
                POOL + 4432
            };
            fn_680cc(POOL + 4384, name);
            return;
        }
        if fn_34b50() == 0 {
            fn_680cc(gv!(-31496) + 6616);
            return;
        }
        if argc != 0 {
            program_remote_node(popped[0] as i16 as i64, popped[1]);
            return;
        }
        if fn_38ba8(args, 0) != 0 {
            return;
        }
        let local = fn_6b5d0();
        if fn_587a4(2) < 0 {
            return;
        }
        let table = (local << 33) | g!(-32440);
        if fn_5d63c(table, 0) < 0 {
            return;
        }
        fn_680cc(gv!(-31496) + 7464);
        let mut i = 1i64;
        while i < lw(table + 8) {
            let rec = table + ((i as u64) << 10);
            if rd8(rec + 32) == 1 {
                fn_680cc(gv!(-31496) + 7480, rd16(rec + 34) as i16 as u64);
            }
            i += 1;
        }
        fn_680cc(gv!(-31496) + 7488);
        if fn_5d450(table) < 0 || fn_5cff0() < 0 {
            return;
        }
        fn_67d4c(g!(-31512) + 816);
        let mut i = 1i64;
        while i < lw(table + 8) {
            let rec = table + ((i as u64) << 10);
            if rd8(rec + 32) == 1 {
                let route = fn_5306c(table, 0, i as u64, 0);
                let r = fn_27c20(route as u64, rd16(rec + 34) as i16 as u64);
                if r < 0 {
                    fn_680cc(gv!(-31496) + 7520, fn_27b70(r));
                    return;
                }
            }
            i += 1;
        }
        fn_680cc(gv!(-31496) + 7560);
    }
}

/// 0x26938: Identifies the hub `route` leads to, seen through port `port` of record `from` of the table `base`. It reads the
/// hub's id register 0x608000 until it is not all ones (a try every 100 ms, up to 120 s, or until the interrupt key is pressed;
/// the id is then 0), finds the record with the id's low 48 bits or appends one, and sets the record's type, hub byte and port
/// and links it into `from`. Register 0x680010 bit 0 clear sets bit 1 of the flag byte at +51; the link check 0x25c90 runs, the
/// port flags (0x608008) are decoded, and bit 28 of the word at +36 takes `id` bits 39:32 into +34. Returns the record's index,
/// or -1 after a message when a register read fails or no record can be made.
#[unsafe(export_name = "rb_fn_26938")]
#[unsafe(link_section = ".text.fn_26938")]
#[inline(never)]
pub unsafe extern "C" fn discover_hub(base: u64, from: u64, port: u64, link_arg: u64, route: u64, id: u64, diag_arg: u64) -> i64 {
    unsafe {
        let pool = g!(-31512);
        let debug = g!(-31520);
        // Kept in memory, not in saved registers, across the wait loop's calls.
        let mut kept = [c64!(link_arg), c64!(diag_arg), c64!(from)];
        let kp = kept.as_mut_ptr() as u64;
        let mut key = c64!(0u64);
        let mut ident = MaybeUninit::<u64>::uninit();
        let mut flags = MaybeUninit::<u64>::uninit();
        let (ip, fp) = (ident.as_mut_ptr() as u64, flags.as_mut_ptr() as u64);
        if lw(debug) != 0 {
            fn_67d4c(pool + 14888, route, id, from, port);
        }
        let deadline = fn_6b73c() + 120_000_000;
        let low = loop {
            let r = fn_5875c(route, 0, imm!(0x60_8000), ip);
            if r < 0 {
                fn_680cc(pool + 14936, route, fn_27b70(r));
                return -1;
            }
            // Built inside the loop, as are the two `imm!` constants: held across its calls they cost saved registers.
            let ones = pin(u64::MAX);
            if rd64(ip) != ones {
                break rd64(ip) & (ones >> 16);
            }
            if deadline < fn_6b73c() || fn_5c3c4(&mut key as *mut u64 as u64) != 0 {
                wr64(ip, 0);
                wr64(fp, 0);
                break 0;
            }
            fn_6b79c(imm!(100_000));
        };
        if lw(debug) != 0 {
            fn_67d4c(pool + 14984, low);
        }
        if rd64(ip) != 0 {
            let r = fn_5875c(route, 0, 0x60_8008, fp);
            if r < 0 {
                fn_680cc(pool + 15016, route, fn_27b70(r));
                return -1;
            }
        }
        if lw(debug) != 0 {
            fn_67d4c(pool + 15064, rd64(ip), rd64(fp));
        }
        let mut index = if low == 0 { -1 } else { fn_263fc(base, low) };
        if index < 0 {
            index = fn_27210(base, low);
            if index < 0 {
                return -1;
            }
        }
        let rec = base + ((index as u64) << 10);
        wr8(rec + 0x21, ((id >> 28) & 0xF) as u8);
        wr8(rec + 0x28, (rd64(ip) >> 48) as u8);
        let near = base + (rd64(kp + 16) << 10);
        let kind = rd8(near + 0x20);
        if kind == 1 {
            wr8(near + 0x32, 0xFF);
            wr16(near + 0x30, index as u16);
        } else if kind == 2 {
            let link = near + (port << 4);
            wr8(link + 0x32, 0xFF);
            wr16(link + 0x30, index as u16);
        }
        wr8(rec + 0x32, port as u8);
        wr16(rec + 0x30, rd64(kp + 16) as u16);
        let mut up = MaybeUninit::<u64>::uninit();
        let up_p = up.as_mut_ptr() as u64;
        if fn_5875c(route, 0, 0x68_0010, up_p) < 0 {
            fn_680cc(pool + 15096, route);
            wr64(up_p, 0);
        }
        let debug_now = lw(debug);
        // `pin` keeps the compare a single set-on-less-than; otherwise it becomes a longer xor sequence.
        wr8(rec + 0x33, (rd8(rec + 0x33) & 0xFD) | (((pin(rd64(up_p) & 1) == 0) as u8) << 1));
        if debug_now != 0 {
            fn_67d4c(pool + 15144);
        }
        let diag = fn_25c90(rd64(kp + 8), base, rd64(kp + 16), port, index as u64, rd64(kp), route);
        fn_270b8(rec + 0x20, rd64(fp));
        if lw(rec + 0x24) & 0x1000_0000 != 0 {
            wr16(rec + 0x22, ((id >> 32) & 0xFF) as u16);
        }
        if diag != 0 {
            fn_680cc(pool + 15176, rd16(rec + 0x2E) as i16 as u64);
        }
        if lw(debug) != 0 {
            fn_67d4c(pool + 15224, rd64(fp), lw(rec + 0x24) as u64, rd8(rec + 0x29) as u64);
        }
        index
    }
}

unsafe extern "C" {
    fn fn_52188(table: u64, links: u64, skip: u64) -> u64;
    fn fn_52208(table: u64, index: u64, id: u64) -> u64;
    fn fn_5236c(table: u64, index: u64, id: u64) -> u64;
    fn fn_525b4(table: u64, index: u64, id: u64) -> u64;
    fn fn_5260c(table: u64, first: u64, links: u64, kind: u64, id: u64) -> u64;
    fn fn_5f778(rec: u64, kind: u64) -> u64;
}

/// 0x52e98: For node record `index` of `table`, lists in order (0x52e08, on nodes in its frame) one entry for each of its
/// eight links (16 bytes apart from +64, far index in the halfword, -1 unused): the id (byte +193) and key (+40) of the far
/// record when this record's flags at +38 and the far one's say to (or the PROM's flag word is set and the far level, bits
/// 14:12, is below this one's), else the id (+40) and key (+64) of a far type 1 record. Returns the id two adjacent list
/// entries share; when two pairs share different ids, -1 if bit 0 of this record's flags is set, else the first pair's id;
/// with no pair, the first entry's id; 0 for an empty list.
/// Rust is 4 bytes over SGI's span, so it runs from a hole.
#[unsafe(export_name = "rb_fn_52e98")]
#[unsafe(link_section = ".text.ovf.fn_52e98")]
#[inline(never)]
pub unsafe extern "C" fn pick_common_link_id(table: u64, index: u64) -> i64 {
    unsafe {
        let rec = table.wrapping_add(index << 10);
        let mut level = pin(0);
        if lw(g!(-28928)) != 0 {
            level = (rd16(rec + 38) as u64 >> 12) & 7;
        }
        let mut nodes = MaybeUninit::<[[u64; 3]; 8]>::uninit();
        let mut node = nodes.as_mut_ptr() as u64;
        let mut head = c64!(0u64);
        let hp = &mut head as *mut u64 as u64;
        let mut link = rec;
        let end = pin(rec + 128);
        loop {
            let idx = rd16(link + 64) as i16 as i64;
            link += 16;
            if idx != imm!(-1i64) as i64 {
                let far = table.wrapping_add((idx << 10) as u64);
                let mine = rd16(rec + 38);
                let theirs = pin(rd16(far + 38) as u64);
                let router = (level != 0 && ((theirs >> 12) & 7) < level)
                    || (mine & 1 != 0 && (mine & 2 != 0 || theirs & 1 == 0));
                if router {
                    wr8(node + 10, rd8(far + 193));
                    wr64(node, rd64(far + 40));
                    asm!("/* router */");
                    fn_52e08(node, opaque(hp));
                    node += 24;
                } else if rd8(far + 32) as u64 == imm!(1) {
                    wr8(node + 10, rd8(far + 40));
                    wr64(node, rd64(far + 64));
                    asm!("/* hub */");
                    fn_52e08(node, opaque(hp));
                    node += 24;
                }
            }
            if link == end {
                break;
            }
        }
        let first = rd64(hp);
        if first == 0 {
            return 0;
        }
        let mut found = -1i64;
        let mut prev = first;
        let mut cur = rd64(first + 16);
        while cur != 0 {
            let id = pin(crate::hw::sgi_read((cur + 10) as *const i8) as i64 as u64) as i64;
            if crate::hw::sgi_read((prev + 10) as *const i8) as i64 == id {
                if found == -1 {
                    found = id;
                } else if id != found {
                    let low = rd16(rec + 38) as i64 & 1;
                    return if low != 0 { -1 } else { found };
                }
            }
            prev = cur;
            cur = rd64(cur + 16);
        }
        if found == -1 {
            found = crate::hw::sgi_read((first + 10) as *const i8) as i64;
        }
        found
    }
}

/// 0x5a204: For each entry of `table` (count at +8, 1,024 bytes each) whose id is `id`: a hub entry (kind 1, bit 31 of the
/// word at +36 clear) whose link at +48 leads to a router with that id gets boards from 0x5260c, the first marked with the
/// router's byte; a router entry (kind 2) gets a fat-tree router board (0x525b4) when the PROM's flag word is set and its
/// level bits at +38 are, a repeater board (0x5236c) when bit 1 of +38 is set, a meta router board (0x52208) when bit 0 is,
/// else, when the hubs behind its links are ready (0x52188), boards of the local node (0x5260c) with bit 6 set in the
/// first one's kind 9 slot. Each step prints which it takes. 0, or -1 after a message when 0x5260c makes nothing.
#[unsafe(export_name = "rb_fn_5a204")]
#[unsafe(link_section = ".text.fn_5a204")]
#[inline(never)]
pub unsafe extern "C" fn make_boards_for_each_entry(table: u64, id: u64) -> i64 {
    unsafe {
        let mut count = lw(table + 8);
        let mut flag_word;
        let mut i = 0i64;
        let mut rec = table;
        if count <= 0 {
            return 0;
        }
        loop {
            let kind = rd8(rec + 32);
            if kind == 1 && id == rd8(rec + 40) as u64 {
                let far_i = rd16(rec + 48) as i16 as i64;
                if rd32(rec + 36) & 0x8000_0000 == 0 && far_i != -1 {
                    let far = table.wrapping_add((far_i << 10) as u64);
                    if rd8(far + 32) == 2 && id == rd8(far + 193) as u64 {
                        let half = rd16(rec + 34) as i16 as u64;
                        let r = fn_5260c(table, half, far + 32, 0x31, rd8(far + 193) as i8 as i64 as u64);
                        if r == 0 {
                            fn_680cc(g!(-28888) + 31760, half);
                            return -1;
                        }
                        wr8(r + 16, rd8(far + 193));
                        count = lw(table + 8);
                    }
                }
            } else if kind == 2 && {
                let mine = rd8(rec + 193) as u64;
                // SGI's code reads the flag word in the branch's delay slot, wanted or not.
                flag_word = lw(g!(-28880));
                id == mine
            } {
                let flags = rd16(rec + 38);
                let pool = g!(-28888);
                if flag_word != 0 && (flags as i16 >> 12) & 7 != 0 {
                    fn_67d4c(pool + 31800, rd64(rec + 40));
                    fn_525b4(table, i as u64, id);
                } else if flags & 2 != 0 {
                    fn_67d4c(pool + 31832, rd64(rec + 40));
                    fn_5236c(table, i as u64, id);
                } else if flags & 1 != 0 {
                    fn_67d4c(pool + 31872, rd64(rec + 40));
                    fn_52208(table, i as u64, id);
                } else if fn_52188(table, rec + 32, 0) != 0 {
                    fn_67d4c(pool + 31904, rd64(rec + 40));
                    let r = fn_5260c(table, fn_6b5d0(), rec + 32, 0x31, id);
                    if r == 0 {
                        fn_67d4c(pool + 31936, rd64(rec + 40), fn_6b5d0());
                    } else {
                        wr8(r + 16, rd8(rec + 193));
                        let slot = fn_5f778(r, 9);
                        wr8(slot + 2, rd8(slot + 2) | 0x40);
                    }
                }
                count = lw(table + 8);
            }
            i += 1;
            rec += 1024;
            if i >= count {
                return 0;
            }
        }
    }
}

unsafe extern "C" {
    fn fn_44b34(rec: u64, key: u64) -> u64;
    fn fn_44ba4(unit: u64, out: u64) -> i64;
    fn fn_51ba8(rec: u64) -> u64;
    fn fn_51bfc(rec: u64, units: u64) -> u64;
    fn fn_518c8(table: u64, node: u64) -> u64;
    fn fn_65670(code: u64) -> u64;
    fn fn_68ad8(unit: u64, text: u64) -> u64;
    fn fn_68d20(unit: u64, code: u64) -> u64;
}

/// Bits 39:0 of a node's block address, the part a stored offset or a table pointer contributes.
const OFFSET_MASK: u64 = 0xFF_FFFF_FFFF;
/// The window the nodes' configuration blocks are read through, node 0's.
const WINDOW: u64 = 0x9600_0000_0000_0000;

/// The record a 32-bit offset (sign-extended) names inside the node `node_bits` (number shifted left 33), 0 for no offset.
#[inline(always)]
fn chain_at(off: i64, node_bits: u64) -> u64 {
    if off == 0 { 0 } else { WINDOW | (off as u64).wrapping_add(node_bits) & OFFSET_MASK }
}

/// The header of the configuration block of `node_bits` (a node number shifted left 33) and the offset of its first record.
#[inline(always)]
unsafe fn chain_head(node_bits: u64) -> (u64, i64) {
    unsafe {
        let blk = WINDOW.wrapping_add(node_bits);
        let hdr = blk | (rd64((blk | 0x2000) + 72) & OFFSET_MASK);
        (hdr, lw(hdr + 20))
    }
}

/// 0x58eac: Counts the hub records of the table for node `table[+40]` (not flagged at bit 28, its region word not 0xc000, block header
/// magic right) whose configuration chain holds a record with a slot of kind 0x2f, stopping at the first; a block with a wrong
/// magic is reported. The controller id (0x44ba4, a read failure is printed and ends the call) picks flags from 0x37, 0x38, 0x39
/// and 0x51, and with the count, the region word and the router count at +20 they decide whether the routers are wanted. Prints
/// the count and the decision and, when wanted, a line for each later record of the node, with controller names for id 0x39.
#[unsafe(export_name = "rb_fn_58eac")]
#[unsafe(link_section = ".text.fn_58eac")]
#[inline(never)]
pub unsafe extern "C" fn check_router_config(table: u64) {
    unsafe {
        let node = rd8(table + 0x28) as i8 as i64 as u64;
        let mut chip = MaybeUninit::<u32>::uninit();
        let cp = chip.as_mut_ptr() as u64;
        let status = fn_44ba4(fn_6b5d0(), cp);
        if status < 0 {
            fn_680cc(gv!(-28888) + 24264, fn_6b5d0(), status as u64);
            return;
        }
        let code = rd32(cp);
        let (is37, is38, is39, is51) = (code == 0x37, code == 0x38, code == 0x39, code == 0x51);
        let mut found = 0u32;
        if lw(table + 8) > 0 {
            let mut idx = 0i64;
            let mut rec = table;
            loop {
                'skip: {
                    if rd8(rec + 32) != 1 || rd32(rec + 36) & 0x1000_0000 != 0 {
                        break 'skip;
                    }
                    let hub = rd16(rec + 34) as i16 as i64;
                    let bits = (hub as u64) << 33;
                    if rd64(g!(-32648) + bits) & 0xF000 == 0xC000 || node != rd8(rec + 40) as u64 || rd32(rec + 36) & 0x8000_0000 != 0 || hub == -1 {
                        break 'skip;
                    }
                    let (hdr, first) = chain_head(bits);
                    if rd64(hdr) != g!(-32024) {
                        fn_680cc(gv!(-28888) + 24328);
                        break 'skip;
                    }
                    let mut cur = fn_44b34(chain_at(first, bits), 0x70);
                    while cur != 0 {
                        if fn_5f778(cur, 0x2F) != 0 {
                            found += 1;
                            break;
                        }
                        cur = fn_44b34(chain_at(lw(cur), ((cur >> 33) & 0x7F) << 33), 0x70);
                    }
                }
                rec += 1024;
                idx += 1;
                if found != 0 || idx >= lw(table + 8) {
                    break;
                }
            }
        }
        let listed = rd64(g!(-32624)) & 0xF000 == 0x8000 || is37 || is38;
        let count = lw(table + 20);
        let wanted = if found != 0 { listed && count >= 5 } else if listed { count >= 2 || (is51 && count > 0) } else { is51 && count > 0 };
        fn_67d4c(gv!(-28888) + 24392, fn_6b5d0(), found as u64, wanted as u64);
        if wanted && lw(table + 8) >= 2 {
            let mut i = 1i64;
            let mut rec = table + 1024;
            let mut n = lw(table + 8);
            while i < n {
                if rd8(rec + 32) == 1 && rd32(rec + 36) & 0x1000_0000 == 0 && node == rd8(rec + 40) as u64 {
                    fn_680cc(gv!(-28888) + 24456);
                    if is39 {
                        fn_68d20(fn_03ad4(), 0x102);
                        fn_68ad8(fn_03ad4(), gv!(-28888) + 24488);
                    }
                    fn_65670(0xB2);
                    n = lw(table + 8);
                }
                i += 1;
                rec += 1024;
            }
        }
    }
}

/// 0x59f20: For the node `node`: gives each hub record's configuration chain entries of kind 0x11 their units (0x51bfc), last
/// module (0x51ba8) and the record's node byte; for each router record of the node whose hubs are not all ready (0x52188) it walks
/// the eight link slots and sets bit 2 of byte +9 of the record 0x51a98 finds for every usable hub after the first. Then runs
/// the link walk 0x518c8. Returns 0.
#[unsafe(export_name = "rb_fn_59f20")]
#[unsafe(link_section = ".text.fn_59f20")]
#[inline(never)]
pub unsafe extern "C" fn link_pass(table: u64, node: u64) -> u64 {
    unsafe {
        let mut idx = 0i64;
        let mut rec = table;
        while idx < lw(table + 8) {
            let kind = rd8(rec + 32);
            if kind == 1 {
                if node == rd8(rec + 40) as u64 && rd32(rec + 36) & 0x8000_0000 == 0 {
                    let bits = ((rd16(rec + 34) as i16 as i64) as u64) << 33;
                    let (_, first) = chain_head(bits);
                    let mut cur = chain_at(first, bits);
                    while cur != 0 {
                        if rd8(cur + 5) == 0x11 {
                            fn_51bfc(cur, rd64(rec + 64));
                            fn_51ba8(cur);
                            wr8(cur + 16, rd8(rec + 40));
                        }
                        cur = chain_at(lw(cur), ((cur >> 33) & 0x7F) << 33);
                    }
                }
            } else if kind == 2 && rd16(rec + 38) & 1 == 0 && fn_52188(table, rec + 32, 0) == 0 && node == rd8(rec + 0xC1) as u64 {
                let mut usable = 0;
                let mut link = rec;
                while link != rec + 128 {
                    let far = rd16(link + 64) as i16 as i64;
                    link += 16;
                    let other = table.wrapping_add((far as u64) << 10);
                    if far != -1 && rd8(other + 32) == 1 && rd32(other + 36) & 0x8000_0000 == 0 && rd8(other + 40) as u64 == node {
                        if usable != 0 {
                            let mut slot = MaybeUninit::<u64>::uninit();
                            let sp = slot.as_mut_ptr() as u64;
                            if fn_51a98(rd16(other + 34) as i16 as i64, rd64(rec + 40), sp, 0) == 0 {
                                let found = rd64(sp);
                                wr8(found + 9, rd8(found + 9) | 4);
                            }
                        }
                        usable += 1;
                    }
                }
            }
            idx += 1;
            rec += 1024;
        }
        fn_518c8(table, node);
        0
    }
}

unsafe extern "C" {
    fn fn_3c7a4(args: u64, buf: u64);
    fn fn_642b8();
    fn fn_667f0(a: u64, b: u64) -> i64;
    fn fn_67dc8(buf: u64, n: u64, timeout: u64, default: u64) -> u64;
    fn fn_27454(w: u64, n: u64) -> u64;
}

/// 0x38c10: The monitor reset command. With an argument (`argc` not 0) it must be the word `all`, the mode check (0x38ba8) must
/// allow it and a `y` or `Y` must answer the prompt (10 seconds); then the network is discovered (0x587a4) and, for every record of the
/// local node's table, a hub gets 1 in its register 0x680010 and a router gets 0xff ORed into register 0x10 and written to the
/// eight port registers from 0x18 up. Prints that the system is resetting and resets this node (0x642b8).
#[unsafe(export_name = "rb_fn_38c10")]
#[unsafe(link_section = ".text.fn_38c10")]
#[inline(never)]
pub unsafe extern "C" fn reset_system_command(args: u64, argc: u64) {
    unsafe {
        if argc != 0 {
            let mut word = MaybeUninit::<[u8; 32]>::uninit();
            let buf = word.as_mut_ptr() as u64;
            fn_3c7a4(args, buf);
            if fn_667f0(buf, gv!(-31400) + 4072) != 0 {
                fn_680cc(gv!(-31400) + 4080);
                return;
            }
            if fn_38ba8(args, 0) != 0 {
                return;
            }
            fn_680cc(gv!(-31400) + 4104);
            if fn_67dc8(buf, 32, 10_000_000, gv!(-31376) + 11536) == 0 || (rd8(buf) != b'y' && rd8(buf) != b'Y') {
                fn_680cc(gv!(-31400) + 4152);
                return;
            }
            if fn_587a4(2) < 0 {
                return;
            }
            // The table, index, route and port counter live in stack slots, as in SGI's code, so the frame and the loop match.
            let mut table = (fn_6b5d0() << 33) | gv!(-32440);
            let (mut idx, mut route, mut port, mut seen) = (0i64, 0u64, 0i64, 0u64);
            core::ptr::write_volatile(&mut table, table);
            core::ptr::write_volatile(&mut idx, 0);
            let mut rec = table;
            if lw(table + 8) > 0 {
                loop {
                    let t = core::ptr::read_volatile(&table);
                    core::ptr::write_volatile(&mut route, fn_5306c(t, 0, core::ptr::read_volatile(&idx) as u64, 0) as u64);
                    let mut kind = rd8(rec + 32) as u64;
                    if kind == fresh(1) {
                        fn_58714(core::ptr::read_volatile(&route), 0, fresh(0x68_0010), fresh(1));
                        kind = rd8(rec + 32) as u64;
                    }
                    if kind == fresh(2) {
                        fn_5875c(core::ptr::read_volatile(&route), 0, 0x10, &mut seen as *mut u64 as u64);
                        fn_58714(core::ptr::read_volatile(&route), 0, 0x10, crate::hw::sgi_read(&seen) | 0xFF);
                        core::ptr::write_volatile(&mut port, fresh(2) as i64);
                        loop {
                            let p = core::ptr::read_volatile(&port);
                            fn_58714(core::ptr::read_volatile(&route), 0, ((p & 1) << 11 | (p & 0xE) << 15 | 0x18) as u64, 0xFF);
                            let np = core::ptr::read_volatile(&port) + 1;
                            core::ptr::write_volatile(&mut port, np);
                            if np == fresh(10) as i64 {
                                break;
                            }
                        }
                    }
                    let ni = core::ptr::read_volatile(&idx) + 1;
                    core::ptr::write_volatile(&mut idx, ni);
                    rec += 1024;
                    if ni >= crate::hw::sgi_read((core::ptr::read_volatile(&table) + 8) as *const i32) as i64 {
                        break;
                    }
                }
            }
        }
        fn_680cc(gv!(-31400) + 4168);
        fn_642b8();
    }
}

/// The distance, modulo 8, from port `n` up to hop `i` of `route`; the hop is read again after the compare, as SGI's code does.
#[inline(always)]
unsafe fn gap_from(route: u64, i: i64, n: u64) -> u64 {
    unsafe {
        let i = i as u64;
        if fn_27444(route, i) < n { fn_27444(route, i).wrapping_sub(n).wrapping_add(8) } else { fn_27444(route, i).wrapping_sub(n) }
    }
}

/// The distance, modulo 8, from hop `j` of `back` up to hop `i` of `fwd`, each hop read again after the compare.
#[inline(always)]
unsafe fn gap_between(fwd: u64, i: i64, back: u64, j: i64) -> u64 {
    unsafe {
        let (i, j) = (i as u64, j as u64);
        if fn_27444(fwd, i) < fn_27444(back, j) {
            fn_27444(fwd, i).wrapping_sub(fn_27444(back, j)).wrapping_add(8)
        } else {
            fn_27444(fwd, i).wrapping_sub(fn_27444(back, j))
        }
    }
}

/// The port field of a router's register 0x200 + 8 * slot: the next hop's port, from the two reads SGI's code makes of it.
#[inline(always)]
unsafe fn port_field(w: u64, i: i64) -> u64 {
    unsafe {
        let a = fn_27444(w, i as u64);
        let b = fn_27444(w, i as u64);
        ((a + 1) & 0xE) << 15 | ((b + 1) & 1) << 11 | 0x200
    }
}

/// 0x274b8: Writes the port offsets a packet needs along `route` (the hop ports, a nibble each from the low end). Each of the
/// `n` routers it passes must answer register 0 with a router's id (0x3017) and have the bit for its hop port set, else -8;
/// the port number it reports and the hop ports give the difference modulo 8 that goes into the previous router's register
/// at `0x200 + 8 * router_slot` plus the port fields (the first hop's goes to the PROM table at +0x1000 of the entry for
/// `router_slot` instead), then the hub's register `0x681000 + 8 * hub_slot`, then the same back along the route with the
/// hub's slot. Prints each step. 0 when the route is empty, else the last write's status or the first failure's (its text is
/// printed).
#[unsafe(export_name = "rb_fn_274b8")]
#[unsafe(link_section = ".text.fn_274b8")]
#[inline(never)]
pub unsafe extern "C" fn write_route_port_offsets(route: u64, hub_slot: u64, router_slot: u64) -> i64 {
    unsafe {
        let n = fn_27484(route) as i32;
        if n == 0 {
            fn_67d4c(gv!(-31512) + 22848);
            return 0;
        }
        let mut hops = 0u64;
        let router8 = (router_slot as i32).wrapping_mul(8) as i64;
        let hub8 = (hub_slot as i32).wrapping_mul(8) as i64;
        let entry = g!(-32456).wrapping_add(router8 as u64);
        let r = 'work: {
            let mut i = 0i32;
            if n > 0 {
                loop {
                    let at = i as i64;
                    fn_67d4c(gv!(-31512) + 22896, fn_27454(route, at as u64));
                    let mut head = c64!(0u64);
                    let r = fn_5875c(fn_27454(route, at as u64), 0, 0, &mut head as *mut u64 as u64);
                    if r < 0 {
                        break 'work r;
                    }
                    if (c64!(head) >> 12) & 0xFFFF != 0x3017 {
                        fn_680cc(gv!(-31512) + 22936, fn_27454(route, at as u64));
                        break 'work -8;
                    }
                    if c64!(head) & 1u64.wrapping_shl((fn_27444(route, at as u64) * 2 + 35) as u32) == 0 {
                        fn_680cc(gv!(-31512) + 22968, fn_27454(route, at as u64), fn_27444(route, at as u64));
                        break 'work -8;
                    }
                    let arrive = (c64!(head) >> 52) & 0xF;
                    fn_67d4c(gv!(-31512) + 23008, fn_27454(route, at as u64), arrive);
                    hops = fn_58268(arrive, hops);
                    if i == 0 {
                        fn_67d4c(gv!(-31512) + 23048, router_slot, gap_from(route, at, arrive));
                        wr64(entry + 0x1000, gap_from(route, at, arrive));
                    } else {
                        let prev = (i - 1) as i64;
                        let (low, port) = (fn_27454(route, prev as u64), fn_27444(route, prev as u64));
                        fn_67d4c(gv!(-31512) + 23088, low, router_slot, port, gap_from(route, at, arrive));
                        let gap = gap_from(route, at, arrive);
                        let reg = (router8 as u64).wrapping_add(port_field(hops, 1));
                        let r = fn_58714(fn_27454(route, prev as u64), 0, reg as i32 as i64 as u64, gap);
                        if r < 0 {
                            break 'work r;
                        }
                    }
                    i += 1;
                    if i == n {
                        break;
                    }
                }
            }
            fn_67d4c(gv!(-31512) + 23152, hops);
            let last = (n - 1) as i64;
            fn_67d4c(gv!(-31512) + 23176, hub_slot, gap_between(hops, 0, route, last));
            let gap = gap_between(hops, 0, route, last);
            let r = fn_58714(route, 0, (hub8 as i32).wrapping_add(0x68_1000) as i64 as u64, gap);
            if r < 0 || n < 2 {
                break 'work r;
            }
            let (mut j, mut k, mut back, mut at) = (0i32, 1i32, n - 2, n - 1);
            loop {
                let low = fn_27454(route, at as i64 as u64);
                let hj = fn_27444(hops, j as i64 as u64);
                let fwd = gap_between(hops, k as i64, route, back as i64);
                fn_67d4c(gv!(-31512) + 23088, low, hub_slot, hj, fwd);
                let gap = gap_between(hops, k as i64, route, back as i64);
                let reg = (hub8 as u64).wrapping_add(port_field(route, at as i64));
                let r = fn_58714(fn_27454(route, at as i64 as u64), 0, reg as i32 as i64 as u64, gap);
                if r < 0 {
                    break 'work r;
                }
                j += 1;
                at -= 1;
                back -= 1;
                if j == n - 1 {
                    break 'work r;
                }
                k += 1;
            }
        };
        if r < 0 {
            fn_680cc(gv!(-31512) + 23224, fn_27b70(r));
        }
        r
    }
}

/// Offsets of the fat-tree route messages in the string pool the global pointer table holds.
const FAT_TRACE: u64 = 13800;
const FAT_CHAIN_ERR: u64 = 13832;
const FAT_CONFLICT: u64 = 13960;
const FAT_NO_DEPTH: u64 = 13920;
const FAT_ENTRY: u64 = 14016;
const FAT_LEFT: u64 = 14048;
const FAT_DONE: u64 = 14088;

/// 0x5c438: Gives each router record of `base` a depth (7 = not reached yet, from bit 0 of its halfword at +38) and each of
/// the eight link slots of a depth a route type in a nine-word row of the PROM's table (0x80 free, 0x40 set with the kind of the
/// record behind the link, bits 5:4 the class), following links through routers with bit 1 set; 0 when two links of a slot
/// disagree or a depth is impossible. Returns the depths used when the numbering fits the router count at +16, else 0.
#[unsafe(export_name = "rb_fn_5c438")]
#[unsafe(link_section = ".text.fn_5c438")]
#[inline(never)]
pub unsafe extern "C" fn calculate_fat_tree_routes(base: u64) -> u64 {
    unsafe {
        let mut i = 0i32;
        while i < lw(base + 8) as i32 {
            let r = base + ((i as u64) << 10);
            if rd8(r + 32) == 2 {
                let h = rd16(r + 38);
                wr16(r + 38, h & 0x8FFF | if h & 1 != 0 { 0x7000 } else { 0 });
            }
            i += 1;
        }
        let mut left = (lw(base + 20) as i32) << 3;
        if left <= 0 {
            return 0;
        }
        let mut level = 0i32;
        let mut acc = 0i32;
        let mut row = 0u64;
        while level < 7 && left > 0 {
            let next = ((level + 1) as u64) << 12;
            let mut placed = 0i32;
            let mut seq = -1i32;
            let mut j = 0i32;
            while j != 8 {
                let e = gv!(-28856) + ((j as u64 + row) << 2) + 12;
                wr32(e, 0x80);
                let mut r = 0i32;
                while r < lw(base + 8) as i32 {
                    let rec = base + ((r as u64) << 10);
                    r += 1;
                    if rd8(rec + 32) != 2 || (rd16(rec + 38) >> 12) & 7 != level as u16 {
                        continue;
                    }
                    left -= 1;
                    let slot = rec + ((j as u64) << 4);
                    let far = rd16(slot + 64) as i16 as i64;
                    if rd16(rec + 38) & 2 != 0 || far == -1 {
                        continue;
                    }
                    let mut nidx = far;
                    let mut nrec = base.wrapping_add((far as u64) << 10);
                    let kind = rd8(nrec + 32);
                    let mut val = kind as i64 | 0x40;
                    if kind == 2 {
                        let mut pb = rd8(slot + 66) as i32;
                        let mut h = rd16(nrec + 38);
                        while h & 2 != 0 {
                            let v = ((pb + 3) % 8) as u64;
                            let hop = nrec + (v << 4);
                            if (h >> 12) & 7 == 7 {
                                wr16(nrec + 38, next as u16 | rd16(nrec + 38) & 0x8FFF);
                                if rd32(gv!(-28848) + 0x1C48) != 0 {
                                    fn_67d4c(gv!(-28872) + FAT_TRACE, nidx, (level + 1) as u64);
                                }
                            }
                            let far2 = rd16(hop + 64) as i16 as i64;
                            let n2 = base.wrapping_add((far2 as u64) << 10);
                            if far2 == -1 || rd8(n2 + 32) != 2 {
                                fn_67d4c(gv!(-28872) + FAT_CHAIN_ERR, nidx, pb as u64, v + 1);
                                return 0;
                            }
                            pb = rd8(hop + 66) as i32;
                            nidx = far2;
                            nrec = n2;
                            h = rd16(n2 + 38);
                        }
                        let nd = ((h >> 12) & 7) as i32;
                        let mut k = 0i32;
                        let mut found = false;
                        while k != j {
                            let s = rec + (((k % 8) as u64) << 4);
                            let mut f3 = rd16(s + 64) as i16 as i64;
                            let mut p3 = rd8(s + 66) as i32;
                            let mut t = base.wrapping_add((f3 as u64) << 10);
                            if f3 != -1 && rd8(t + 32) == 2 {
                                while rd16(t + 38) & 2 != 0 {
                                    let v = ((p3 + 3) % 8) as u64;
                                    f3 = rd16(t + (v << 4) + 64) as i16 as i64;
                                    p3 = rd8(t + (v << 4) + 66) as i32;
                                    t = base.wrapping_add((f3 as u64) << 10);
                                }
                            }
                            if f3 == nidx {
                                found = true;
                                break;
                            }
                            k += 1;
                        }
                        if found {
                            val = 0x52 | (((k % 8) as i64 + 1) << 8);
                        } else if nd == 7 {
                            wr16(nrec + 38, next as u16 | rd16(nrec + 38) & 0x8FFF);
                            if rd32(gv!(-28848) + 0x1C48) != 0 {
                                fn_67d4c(gv!(-28872) + FAT_TRACE, nidx, (level + 1) as u64);
                            }
                            val = 0x62;
                        } else if nd == level + 1 {
                            val = 0x62;
                        } else if nd == level {
                            val = 0x72;
                        } else if nd != level - 1 {
                            if rd32(gv!(-28848) + 0x1C48) != 0 {
                                fn_67d4c(gv!(-28872) + FAT_NO_DEPTH, (r - 1) as u64, j as u64 + 1, nd as u64, level as u64);
                            }
                            return 0;
                        } else {
                            val = 0x42;
                        }
                    }
                    let cur = lw(e);
                    if cur & 0x40 != 0 && cur != val {
                        if rd32(gv!(-28848) + 0x1C48) != 0 {
                            fn_67d4c(gv!(-28872) + FAT_CONFLICT, (r - 1) as u64, j as u64 + 1, val as u64);
                        }
                        return 0;
                    }
                    if cur == 0x80 {
                        wr32(e, val as u32);
                    }
                }
                let cur = lw(e);
                if cur & 0x40 != 0 && (cur >> 4) & 3 == 0 {
                    placed += 1;
                    seq += 1;
                    wr32(e, ((cur as u32 & 0xFFFF_00FF) | (((seq << (acc & 31)) as u32) << 8)) & !0x40);
                }
                j += 1;
            }
            let mut n = placed - 1;
            let mut bits = 0i32;
            while n > 0 {
                n >>= 1;
                bits += 1;
            }
            acc += bits;
            let mut run = acc - 1;
            let mut m = 0u64;
            while m < 8 {
                let ea = gv!(-28856) + level as u64 * 36 + 12 + 4 * m;
                m += 1;
                let mut w = lw(ea);
                if w & 0x80 != 0 {
                    continue;
                }
                if w & 0x40 != 0 {
                    let class = (w as u32 >> 4) & 3;
                    if class == 1 {
                        let v = lw(gv!(-28856) + (((w as u32 >> 8) & 0xFF) as u64 + row) * 4 + 8);
                        if (v as u32 >> 4) & 3 != 2 {
                            wr32(ea, v as u32);
                            w = v;
                        }
                    } else if class == 3 {
                        acc += 1;
                        run += 1;
                        w = ((w & !0xFF00 | (run as i64) << 8) as u32 & !0x40) as i32 as i64;
                        wr32(ea, w as u32);
                    }
                }
                if rd32(gv!(-28848) + 0x1C48) != 0 {
                    fn_67d4c(gv!(-28872) + FAT_ENTRY, level as u64, m, w as u64);
                }
            }
            row += 9;
            if level == 0 {
                acc = 0;
            }
            level += 1;
        }
        if acc == 0 {
            return 0;
        }
        if left > 0 {
            fn_680cc(gv!(-28872) + FAT_LEFT, 7);
            return 0;
        }
        let mut x = lw(base + 16) as i32 - 1;
        let mut k = 0i32;
        while x > 0 {
            x >>= 1;
            k += 1;
        }
        if acc - k < -3 {
            return 0;
        }
        wr32(gv!(-28848) + 0x1C4C, (k - acc) as u32);
        fn_67d4c(gv!(-28872) + FAT_DONE, (k - acc) as u64);
        level as u64
    }
}

/// Writes `hub`'s record into port `port` of `slot`; bit 0 of byte +74 marks a link whose flags have bit 1 set.
#[inline(always)]
unsafe fn note_far_hub(slot: u64, rec: u64, port: u64, hub: u64) {
    unsafe {
        let at = slot + (port << 3);
        wr32(at + 76, hub as u32);
        wr16(at + 72, rd16(hub + 32));
        if rd8(rec + (port << 4) + 19) & 2 != 0 {
            wr8(at + 74, rd8(at + 74) | 1);
        }
    }
}

/// 0x51110: For the link `port` of router entry `rec` to router entry `far`, writes the board record of a hub on the far
/// side into port `port` of each hub's slot on the near side (the slot 0x50ec8 finds when none was counted). 0, or -1.
#[unsafe(export_name = "rb_fn_51110")]
#[unsafe(link_section = ".text.fn_51110")]
#[inline(never)]
pub unsafe extern "C" fn connect_router_port_to_router(table: u64, rec: u64, far: u64, port: u64) -> i64 {
    unsafe {
        let mut hub = c64!(0u64);
        let mut found = 1u64;
        let hub_p = &mut hub as *mut u64 as u64;
        let key = rd64(far + 8);
        let mut l = far;
        'far: {
            loop {
                'skip: {
                    let idx = rd16(l + 32) as i16 as i64;
                    if idx == -1 || rd8(l + 35) & 2 != 0 {
                        break 'skip;
                    }
                    let n = table.wrapping_add((idx << 10) as u64);
                    let kind = rd8(n + 32);
                    if kind == 1 {
                        if rd32(n + 36) & 0x8000_0000 != 0 {
                            break 'skip;
                        }
                        found = fn_51a98(rd16(n + 34) as i16 as i64, key, hub_p, 0);
                    }
                    if rd16(far + 6) & 1 != 0 && kind == 2 {
                        let mut k = n;
                        loop {
                            let h = rd16(k + 64) as i16 as i64;
                            if h != -1 {
                                let m = table.wrapping_add((h << 10) as u64);
                                if rd8(m + 32) == 1 && rd32(m + 36) & 0x8000_0000 == 0 {
                                    found = fn_51a98(rd16(m + 34) as i16 as i64, key, hub_p, 0);
                                    if found == 0 {
                                        break 'far;
                                    }
                                }
                            }
                            k = opaque(k + 16);
                            if k == n + 128 {
                                break;
                            }
                        }
                    }
                    if found == 0 {
                        break 'far;
                    }
                }
                l = opaque(l + 16);
                if l == far + 128 {
                    break;
                }
            }
            if fn_50ec8(table, key, hub_p, 0, rd8(far + 161) as i8 as i64, 0) != 0 {
                return -1;
            }
        }
        let mut count = 0i32;
        let mut failed = false;
        let mut first = c64!(0u64);
        let mut slot = c64!(0u64);
        let first_p = &mut first as *mut u64 as u64;
        let slot_p = &mut slot as *mut u64 as u64;
        let key = rd64(rec + 8);
        let id = rd8(rec + 161) as i8 as i64;
        let mut l = rec;
        let mut off = 0u64;
        loop {
            'skip: {
                let idx = rd16(l + 32) as i16 as i64;
                if idx == -1 {
                    break 'skip;
                }
                let n = table.wrapping_add((idx << 10) as u64);
                if rd8(l + 35) & 2 == 0 {
                    if rd8(n + 32) == 1 {
                        if rd32(n + 36) & 0x8000_0000 != 0 {
                            break 'skip;
                        }
                        count += 1;
                        if fn_51a98(rd16(n + 34) as i16 as i64, key, first_p, slot_p) == 0 {
                            note_far_hub(c64!(slot), rec, port, c64!(hub));
                        } else {
                            failed = true;
                        }
                    }
                    if rd16(rec + 6) & 1 != 0 && rd8(n + 32) == 2 {
                        let mut k = n;
                        loop {
                            let h = rd16(k + 64) as i16 as i64;
                            if h != -1 {
                                let m = table.wrapping_add((h << 10) as u64);
                                if rd8(m + 32) == 1 && rd32(m + 36) & 0x8000_0000 == 0 {
                                    count += 1;
                                    if fn_51a98(rd16(m + 34) as i16 as i64, key, first_p, slot_p) == 0 {
                                        note_far_hub(c64!(slot), rec, port, c64!(hub));
                                    }
                                }
                            }
                            k = opaque(k + 16);
                            if k == n + 128 {
                                break;
                            }
                        }
                    }
                } else if rd16(n + 38) & 1 != 0 {
                    let mut a = c64!(0u64);
                    let mut b = c64!(0u64);
                    let mut c = c64!(0u64);
                    let (a_p, b_p, c_p) = (&mut a as *mut u64 as u64, &mut b as *mut u64 as u64, &mut c as *mut u64 as u64);
                    if fn_50ec8(table, key, b_p, a_p, id, 0) == 0 && c64!(b) != 0 {
                        fn_50ec8(table, rd64(n + 40), c_p, 0, id, 0);
                        if c64!(c) != 0 && c64!(a) != 0 {
                            wr32(c64!(a) + off + 84, c64!(c) as u32);
                            wr16(c64!(a) + off + 80, rd16(c64!(c) + 32));
                            if fn_50ec8(table, key, b_p, a_p, id, 1) == 0 && c64!(b) != 0 && c64!(a) != 0 {
                                wr32(c64!(a) + off + 84, c64!(c) as u32);
                                wr16(c64!(a) + off + 80, rd16(c64!(c) + 32));
                            }
                        }
                    }
                }
            }
            l = opaque(l + 16);
            off += 8;
            if l == rec + 128 {
                break;
            }
        }
        if count == 0 || failed {
            if fn_50ec8(table, key, first_p, slot_p, id, 0) != 0 {
                return -1;
            }
            note_far_hub(c64!(slot), rec, port, c64!(hub));
        }
        0
    }
}

unsafe extern "C" {
    fn fn_23578(base: u64, queue: u64, start: u64);
    fn fn_2353c(queue: u64) -> u64;
    fn fn_234fc(queue: u64) -> i64;
    fn fn_233cc(base: u64, index: i64) -> u64;
    fn fn_234ac(n: i64, map: u64) -> u64;
}

/// 0x237d0: Gives every router reachable from the router hub record `index` hangs off a 16-bit id, walking breadth first with
/// the routers whose flag bit 0 is set queued apart. A neighbour (past any pass-through routers, which copy the id of the one
/// before) gets its id from the current router's by flipping a bit or adding a step, taken from bits 15:8 of a word of
/// `steps_a` or `steps_b` or, with the DisableExpress word set, of the table by dimension; each hub on a router gets its id
/// plus a step. 0 when the walk ends, -1 for a bad record, an id used twice or links that disagree (reported by 0x24178).
#[unsafe(export_name = "rb_fn_237d0")]
#[unsafe(link_section = ".text.fn_237d0")]
#[inline(never)]
pub unsafe extern "C" fn assign_router_ids(base: u64, index: u64, steps_a: u64, steps_b: u64) -> i64 {
    unsafe {
        let flag = g!(-31576);
        let mut qa = MaybeUninit::<[u64; 33]>::uninit();
        let mut qb = MaybeUninit::<[u64; 33]>::uninit();
        let qa = qa.as_mut_ptr() as u64;
        let qb = qb.as_mut_ptr() as u64;
        let mut seen = MaybeUninit::<[u64; 8]>::uninit();
        let seen_p = seen.as_mut_ptr() as u64;
        for i in 0..8 {
            wr64(seen_p + 8 * i, 0);
        }
        let mut start = rd16(base.wrapping_add(index << 10) + 48) as i16 as i64;
        let rec0 = base.wrapping_add((start as u64) << 10);
        if rd16(rec0 + 34) as i16 == -1 {
            let mut at = rec0;
            if rd32(flag) == 0 {
                let mut l = rec0;
                while l != rec0 + 128 {
                    let n = rd16(l + 64) as i16 as i64;
                    if n != -1 {
                        let far = base.wrapping_add((n as u64) << 10);
                        if rd8(far + 32) == 2 && rd16(far + 38) & 1 != 0 {
                            start = n;
                            at = far;
                            break;
                        }
                    }
                    l += 16;
                }
            } else {
                let want = (rd32(flag) as i32).wrapping_sub(1) as u32;
                let mut i = 0i64;
                while i < lw(base + 8) {
                    let r = base.wrapping_add((i as u64) << 10);
                    if rd8(r + 32) == 2 && want == (rd16(r + 38) as u32 >> 12) & 7 {
                        start = i;
                        at = r;
                        break;
                    }
                    i += 1;
                }
            }
            wr16(at + 34, 0);
        }
        fn_23578(base, qa, start as u64);
        fn_23550(qb);
        let dbg = g!(-31528);
        loop {
            if fn_2353c(qa) != 0 && fn_2353c(qb) != 0 {
                return 0;
            }
            let cur = if fn_2353c(qa) != 0 { fn_234fc(qb) } else { fn_234fc(qa) };
            let rec = base.wrapping_add((cur as u64) << 10);
            let fl = rd16(rec + 38);
            if rd8(rec + 32) != 2 || rd16(rec + 34) as i16 == -1 || (fl >> 4) & 0xF != 1 {
                fn_680cc(g!(-31560) + 12880, cur as u64);
                return -1;
            }
            if lw(dbg + 7240) != 0 {
                fn_67d4c(g!(-31560) + if fl & 1 == 0 { 12976 } else { 12920 }, cur as u64);
            }
            if rd16(rec + 38) & 1 == 0 {
                let id = rd16(rec + 34) as i16 as i64;
                if fn_234ac(id, seen_p) == 0 {
                    fn_680cc(g!(-31560) + 13024);
                    return -1;
                }
                let w = seen_p.wrapping_add(((id as u64) >> 6) << 3);
                wr64(w, rd64(w) | 1u64.wrapping_shl(id as u32));
            }
            let dim = (((rd16(rec + 38) as u32 >> 8) & 0xF) + 1) << 8;
            let mut ca = steps_a;
            let mut cb = steps_b;
            let mut link = rec;
            let mut n = 1u32;
            let mut k = 4i32;
            loop {
                let far_i = rd16(link + 64) as i16 as i64;
                let mut port = rd8(link + 66) as u32;
                let mut far = base.wrapping_add((far_i as u64) << 10);
                let mut far_i2 = far_i;
                if far_i != -1 && rd8(far + 32) == 2 && rd8(link + 67) & 0x10 == 0 {
                    if lw(dbg + 7240) != 0 {
                        fn_67d4c(g!(-31560) + 13088, n as u64);
                    }
                    let mut ff = rd16(far + 38);
                    while ff & 2 != 0 {
                        let p = (port + 3) & 7;
                        wr16(far + 34, rd16(rec + 34));
                        let l2 = far + 16 * p as u64;
                        far_i2 = rd16(l2 + 64) as i16 as i64;
                        port = rd8(l2 + 66) as u32;
                        far = base.wrapping_add((far_i2 as u64) << 10);
                        ff = rd16(far + 38);
                    }
                    let state = (ff >> 4) & 0xF;
                    if state == 2 || fn_236b4(rec + 32, far + 32) >= 0 {
                        if lw(dbg + 7240) != 0 {
                            fn_67d4c(g!(-31560) + 13136, rd16(far + 34) as i16 as i64 as u64);
                        }
                    } else {
                        let cf = rd16(rec + 38);
                        let cid = rd16(rec + 34);
                        let dc = ((cf >> 12) & 7) as u64;
                        let df = ((ff >> 12) & 7) as u64;
                        let sh = lw(dbg + 7244) as u32;
                        let nid: u16;
                        if cf & 1 == 0 {
                            if ff & 1 == 0 {
                                nid = (cid as u32 ^ 1u32.wrapping_shl(rd32(ca + 4) >> 8)) as u16;
                            } else {
                                let mut q = rd8(link + 66) as u64;
                                if cid & 4 != 0 {
                                    q = (((rd8(link + 66) as u32 + 3) & 7) + 1) as u64;
                                }
                                let w = if rd32(flag) == 0 {
                                    rd32(steps_b + q * 4)
                                } else {
                                    rd32(g!(-31536) + (q + df * 9) * 4 + 8)
                                };
                                nid = cid.wrapping_sub((((w >> 8) & 0xFF) << (sh & 31)) as u16);
                            }
                        } else if rd32(flag) == 0 {
                            let mut w = rd32(cb + 4) >> 8;
                            if ff & 1 == 0 {
                                if cid & 4 != 0 {
                                    w = rd32(steps_b + ((k as u32 & 7) as u64) * 4 + 4) >> 8;
                                }
                                nid = cid.wrapping_add((((w & 0xFF) << (sh & 31))) as u16);
                            } else {
                                nid = (cid as u32 ^ 1u32.wrapping_shl(w)) as u16;
                            }
                        } else {
                            let mut q = rd8(link + 66) as u64;
                            let mut m = n as u64;
                            if cid & 4 != 0 {
                                q = (((rd8(link + 66) as u32 + 3) & 7) + 1) as u64;
                                m = ((k as u32 & 7) + 1) as u64;
                            }
                            let tab = g!(-31536);
                            let w = (rd32(tab + (m + dc * 9) * 4 + 8) >> 8) & 0xFF;
                            if df == dc {
                                nid = (cid as u32 ^ 1u32.wrapping_shl(w.wrapping_add(sh))) as u16;
                            } else {
                                let s = if dc < df {
                                    ((rd32(tab + (q + df * 9) * 4 + 8) >> 8) & 0xFF).wrapping_neg() << (sh & 31)
                                } else {
                                    w << (sh & 31)
                                };
                                nid = cid.wrapping_add(s as u16);
                            }
                        }
                        wr16(far + 34, nid);
                        if lw(dbg + 7240) != 0 {
                            fn_67d4c(g!(-31560) + 13112, nid as i16 as i64 as u64);
                        }
                    }
                    if state == 0 {
                        let nf = (dim as u64 | ((rd16(far + 38) as u64 & 0xFF0F) | 0x10) & 0xF0FF) as u16;
                        wr16(far + 38, nf);
                        fn_23470(if nf & 1 == 0 { qa } else { qb }, far_i2 as u64);
                    }
                }
                ca += 4;
                cb += 4;
                k += 1;
                n += 1;
                if link + 16 == rec + 128 {
                    break;
                }
                link += 16;
            }
            if lw(flag) == 0 {
                let m = fn_233cc(base + 32, cur) as u8;
                if m != 0 {
                    fn_24178(base, cur, m as u64, g!(-31560) + 13168);
                    return -1;
                }
            }
            let f2 = rd16(rec + 38);
            wr16(rec + 38, f2 & 0xFF0F | 0x20);
            if f2 & 1 == 0 {
                let mut c = steps_a;
                let mut l = rec;
                while l != rec + 128 {
                    let far_i = rd16(l + 64) as i16 as i64;
                    let far = base.wrapping_add((far_i as u64) << 10);
                    if far_i != -1 && rd8(far + 32) == 1 {
                        wr16(far + 34, rd16(rec + 34).wrapping_add(((rd32(c + 4) >> 8) & 0xFF) as u16));
                    }
                    c += 4;
                    l += 16;
                }
            }
        }
    }
}

/// 0x44758: Waits until the port of table entry `index` shows the state `want_up` asks for (status bit 13 set for up), reading the
/// status register (0x608008) through `table` and ending early when the interrupt key is pressed. A set bit 40 (unless
/// bit 56 of `$f0`) or bit 35 flags the entry, or fails for the local one. Reports a link whose id is not `id`, the first ten
/// times. 0, or -1 when the read or the local entry fails.
#[unsafe(export_name = "rb_fn_44758")]
#[unsafe(link_section = ".text.fn_44758")]
#[inline(never)]
pub unsafe extern "C" fn wait_for_link_state(table: u64, index: u64, want_up: u64, id: i64) -> i64 {
    unsafe {
        // The key flag, status, two texts and the poll count are stack slots, as in SGI's code.
        let mut key = c64!(0u64);
        let mut status = MaybeUninit::<u64>::uninit();
        let mut count = 0u64;
        let text = gv!(-29056);
        let entry = table + (index << 10);
        let local = lw(table + 24) as u64 == index;
        let who = if local { text + 992 } else { text + 1000 };
        let dir = if want_up == 0 { text + 1016 } else { text + 1008 };
        fn_67d4c(text + 936, who, dir, index, rd64(entry + 64), rd16(entry + 34) as i16 as i64);
        let mut first_text = text + 1024;
        let mut later_text = text + 1088;
        core::ptr::write_volatile(&mut count, 0);
        let mut first = 1u64;
        let failed = loop {
            if fn_5cf3c(table, index, imm!(0x60_8008), status.as_mut_ptr() as u64) < 0 {
                break true;
            }
            fn_50b14(0);
            let up = crate::hw::sgi_read(status.as_ptr()) & 0x2000 != 0;
            if (if up { want_up != 0 } else { want_up == 0 }) || fn_5c3c4(&mut key as *mut u64 as u64) != 0 {
                break false;
            }
            fn_50b14(0);
            let s = crate::hw::sgi_read(status.as_ptr());
            let flag = if s & imm64!(0x100_0000_0000i64) != 0 && (pin(fn_03a20() << 7) as i64) >= 0 {
                0x4001_0000
            } else if s & imm64!(0x8_0000_0000i64) != 0 {
                0x1_0000
            } else {
                0
            };
            if flag != 0 {
                if lw(table + 24) as u64 == index {
                    break true;
                }
                wr32(entry + 36, rd32(entry + 36) | flag);
                break false;
            }
            let r: u64;
            asm!("addiu {t}, {a}, 1", "div $zero, {t}, {b}", "mfhi {r}", a = in(reg) core::ptr::read_volatile(&count), t = out(reg) _, b = in(reg) imm!(100), r = out(reg) r, options(nomem, nostack));
            core::ptr::write_volatile(&mut count, r);
            if r == 0 {
                if first != 0 {
                    fn_680cc(core::ptr::read_volatile(&first_text), rd64(entry + 64), rd16(entry + 46) as i16 as i64);
                    first = 0;
                } else {
                    fn_680cc(core::ptr::read_volatile(&later_text));
                }
            }
            fn_6b79c(imm!(100_000));
            fn_50b14(0);
        };
        if failed {
            fn_680cc(text + 1216, id, rd16(entry + 34) as i16 as i64);
            return -1;
        }
        if first == 0 {
            fn_680cc(text + 1092);
        }
        let s = crate::hw::sgi_read(status.as_ptr());
        if id > 0 && id as u64 != (s >> 19) & 0xFFFF {
            let shown = gv!(-29048) + 5408;
            if lw(shown) < 10 {
                fn_680cc(text + 1096, id, rd64(entry + 64) & 0xFFFF_FFFF_FFFF);
                let n = lw(shown) + 1;
                wr32(shown, n as u32);
                if n == 10 {
                    fn_680cc(text + 1168);
                }
            }
        }
        0
    }
}

/// 0x5a588: Gives id `id` to the routers beside it. A router entry of `table` (count at +8, 1,024 bytes each) that already has the id
/// is flagged (bit 3 of its halfword at +38). For a router with no id (byte at +193 is 255) whose links reach records with the id
/// (0x52abc), it clears and sets the router's mask bits so that only those links count (0x528dc, a failure printed) and flags each
/// link's byte at +67 by the mask; with several such links it queues the router for the id. It then lists the neighbours of its
/// links in order (0x52e08), a hub by its key at +64 and a router by its key at +40, giving up on this router when a hub's
/// register 0x604200 or a router's register 0x20 shows the link is not usable. Each pair of listed neighbours with the same byte
/// goes into a list in the context (128 records at most, else a message), whose records are flagged the same way once
/// it is thinned out; last, the queued routers get the id. 0.
#[unsafe(export_name = "rb_fn_5a588")]
#[unsafe(link_section = ".text.fn_5a588")]
#[inline(never)]
pub unsafe extern "C" fn propagate_router_id(table: u64, id: u64) -> u64 {
    unsafe {
        let ctx = gv!(-28856);
        let head_var = ctx + 0x6770;
        wr64(head_var, 0);
        let mut queued = MaybeUninit::<[i32; 128]>::uninit();
        let queued = queued.as_mut_ptr() as *mut i32;
        let mut n_queued = 0usize;
        let mut ports = MaybeUninit::<u64>::uninit();
        let mut list = MaybeUninit::<u64>::uninit();
        let mut value = MaybeUninit::<u64>::uninit();
        let mut near = MaybeUninit::<[[u64; 3]; 8]>::uninit();
        let mut used = 0u64;
        let mut i = 0u64;
        while (i as i64) < crate::hw::sgi_read((table + 8) as *const i32) as i64 {
            let rec = table + (i << 10);
            'rec: {
                if rd8(rec + 32) as u64 != imm!(2) {
                    break 'rec;
                }
                let have = rd8(rec + 193) as u64;
                if have == id {
                    wr16(rec + 38, rd16(rec + 38) | 8);
                    break 'rec;
                }
                if have != imm!(0xFF) {
                    break 'rec;
                }
                if fn_52abc(table, rec + 32, id, ports.as_mut_ptr()) != 0 {
                    let route = fn_5306c(table, 0, i, 0) as u64;
                    let text = gv!(-28888);
                    if fn_528dc(route, 0xFF, 1, 1, 0xFF) != 0 {
                        fn_680cc(text + 24144, rd64(rec + 40));
                    }
                    let mask = if fn_528a0(crate::hw::sgi_get(ports.as_ptr())) == 0 {
                        crate::hw::sgi_put(queued.add(n_queued), i as i32);
                        n_queued += 1;
                        !crate::hw::sgi_get(ports.as_ptr())
                    } else {
                        0xFF
                    };
                    if fn_528dc(route, mask, 1, 2, crate::hw::sgi_get(ports.as_ptr())) != 0 {
                        fn_680cc(text + 24144, rd64(rec + 40));
                    }
                    if fn_528dc(route, !mask, 2, 2, crate::hw::sgi_get(ports.as_ptr())) != 0 {
                        fn_680cc(text + 24144, rd64(rec + 40));
                    }
                    let mut j = 0u32;
                    while j < 8 {
                        let flags = rd8(rec + 67 + 16 * j as u64);
                        wr8(rec + 67 + 16 * j as u64, if !mask & 1u32.unchecked_shl(j) as u64 == 0 { flags | 2 } else { flags & !2 });
                        j += 1;
                    }
                }
                crate::hw::sgi_put(list.as_mut_ptr(), 0);
                let mut cursor = 0usize;
                let mut j = 0u64;
                while j < 8 {
                    let far_i = rd16(rec + 64 + 16 * j) as i16 as i64;
                    j += 1;
                    if far_i == -1 {
                        continue;
                    }
                    let far = table.wrapping_add((far_i << 10) as u64);
                    let slot = (near.as_mut_ptr() as *mut [u64; 3]).add(cursor) as u64;
                    if rd8(far + 32) == 1 {
                        if rd32(far + 36) & 0x1000_0000 == 0 {
                            wr8(slot + 10, rd8(far + 40));
                            wr64(slot, rd64(far + 64));
                            fn_52e08(slot, list.as_mut_ptr() as u64);
                            cursor += 1;
                        } else {
                            fn_5875c(fn_5306c(table, 0, far_i as u64, 0) as u64, 0, imm!(0x60_4200), value.as_mut_ptr() as u64);
                            if crate::hw::sgi_get(value.as_ptr()) & 0x1_0000_0000 == 0 {
                                break 'rec;
                            }
                        }
                    } else if rd16(far + 38) & 4 == 0 {
                        wr8(slot + 10, rd8(far + 193));
                        wr64(slot, rd64(far + 40));
                        fn_52e08(slot, list.as_mut_ptr() as u64);
                        cursor += 1;
                    } else {
                        fn_5875c(fn_5306c(table, 0, far_i as u64, 0) as u64, 0, 0x20, value.as_mut_ptr() as u64);
                        if rd8(rec + 64 + 16 * (j - 1) + 2) as i32 - 1 == (crate::hw::sgi_get(value.as_ptr()) >> 1 & 0xF) as i32 {
                            break 'rec;
                        }
                    }
                }
                let head = crate::hw::sgi_get(list.as_ptr());
                if head == 0 {
                    break 'rec;
                }
                let mut prev = head;
                let mut at = rd64(head + 16);
                while at != 0 {
                    if rd8(prev + 10) == rd8(at + 10) {
                        if used >= 128 {
                            fn_680cc(gv!(-28888) + 24224);
                            break 'rec;
                        }
                        let new = ctx + 0x5B70 + used * 24;
                        wr16(new + 8, i as u16);
                        wr8(new + 10, rd8(at + 10));
                        wr64(new, rd64(rec + 40));
                        fn_52e08(new, head_var);
                        used += 1;
                    }
                    prev = at;
                    at = rd64(at + 16);
                }
            }
            i += 1;
        }
        let mut cur = rd64(head_var);
        while cur != 0 {
            let mut next = rd64(cur + 16);
            while next != 0 && rd8(next + 10) == rd8(cur + 10) {
                next = rd64(next + 16);
            }
            wr64(cur + 16, next);
            let mut prev = cur;
            let mut at = next;
            while at != 0 {
                if rd64(at) == rd64(cur) {
                    wr64(prev + 16, rd64(at + 16));
                } else {
                    prev = at;
                }
                at = rd64(at + 16);
            }
            if rd8(cur + 10) as i8 as i64 as u64 == id {
                let e = table.wrapping_add(((rd16(cur + 8) as i16 as i64) << 10) as u64);
                wr16(e + 38, rd16(e + 38) | 8);
            }
            cur = rd64(cur + 16);
        }
        let mut k = 0;
        while k < n_queued {
            wr8(table + ((crate::hw::sgi_get(queued.add(k)) as i64 as u64) << 10) + 193, id as u8);
            k += 1;
        }
        0
    }
}
