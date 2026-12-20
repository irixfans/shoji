//! The partition subsystem (see subsystems.tsv): the per-node scan of the configuration table that reports disabled
//! memory. Scenarios are in tools/promdiff/scenarios_ip35_miscb_r10.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr64};

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// The uncached window of a node's memory (bits 63:56 of its address), and the low 40 bits that address within it.
const WINDOW: u64 = 0x9600_0000_0000_0000;
const LOW40: u64 = 0xFF_FFFF_FFFF;

unsafe extern "C" {
    fn fn_44ca8(rec: u64) -> u64;
    fn fn_528dc(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> i64;
    fn fn_5306c(table: u64, a1: u64, index: i32, a3: u64) -> i64;
    fn fn_53220(node: u64, a1: u64, fmt: u64, value: u64) -> u64;
    fn fn_5442c(head: u64, kind: u64) -> u64;
    fn fn_57264(s: u64, c: u64) -> u64;
    fn fn_58a88(rec: u64, prev: u64, kind: u64) -> u64;
    fn fn_697ec(node: u64, name: u64, dst: u64, dflt: u64, opts: u64) -> i64;
    fn fn_6b5d0() -> u64;
    fn fn_67d4c(fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
}

/// 0x59338: Over the hub entries of table `tbl` that are neither disabled nor in a partition of their own (bits 28 and
/// 31 of the word at +36), walks each node's list of component records of kind 17 and totals two things: the banks whose
/// flag bit 0 is clear, and the memory the node's variables disable (the 0x2 record's size when it is in use, plus 32
/// shifted by each digit of the size variable whose digit in the mask variable's text is set). Reports each non-zero total
/// through 0x53220 for the local node.
#[unsafe(export_name = "rb_fn_59338")]
#[unsafe(link_section = ".text.fn_59338")]
#[inline(never)]
pub unsafe extern "C" fn report_disabled_memory(tbl: u64) {
    unsafe {
        let mut banks = 0i32;
        let mut size = 0i32;
        let mut mask_buf = MaybeUninit::<[u8; 16]>::uninit();
        let mut size_buf = MaybeUninit::<[u8; 16]>::uninit();
        let mask_text = mask_buf.as_mut_ptr() as u64;
        let size_text = size_buf.as_mut_ptr() as u64;
        let mut i = 0i64;
        let mut e = tbl;
        while i < crate::hw::sgi_get(((tbl + 8)) as *mut i32) as i64 {
            let flags = rd32(e + 36) as i32;
            if rd8(e + 32) == 1 && flags & 0x1000_0000 == 0 && flags >= 0 {
                let node = (rd16(e + 34) as i16 as i64 as u64) << 33;
                let base = WINDOW.wrapping_add(node);
                let heap = base | (rd64((base | 0x2000) + 0x48) & LOW40);
                let w = rd32(heap + 20) as i32 as i64 as u64;
                let head = if w == 0 { 0 } else { WINDOW | (LOW40 & w.wrapping_add(node)) };
                let mut rec = fn_5442c(head, 17);
                while rec != 0 {
                    let unit = fn_44ca8(rec);
                    let mut c = fn_58a88(rec, 0, 1);
                    while c != 0 {
                        if rd8(c + 2) & 1 == 0 {
                            banks += 1;
                        }
                        c = fn_58a88(rec, c, 1);
                    }
                    let c = fn_58a88(rec, 0, 3);
                    if c != 0 {
                        let f = rd8(c + 2);
                        if f & 1 == 0 || f & 2 != 0 {
                            size = size.wrapping_add(rd16(c + 56) as i16 as i32);
                        }
                    }
                    let id = unit as i16 as i64 as u64;
                    let names = g!(-28864i32);
                    if fn_697ec(id, names.wrapping_add(24520), mask_text, 0, 0) >= 0 {
                        fn_697ec(id, g!(-28872i32).wrapping_add(11384), size_text, 0, 0);
                        let mut p = size_text;
                        let mut ch = b'0' as u64;
                        loop {
                            let hit = fn_57264(mask_text, ch);
                            ch += 1;
                            if hit != 0 {
                                let d = rd8(p) as i32;
                                if d != 48 {
                                    size = size.wrapping_add(32i32.wrapping_shl((d - 48) as u32));
                                }
                            }
                            p += 1;
                            if ch == 56 {
                                break;
                            }
                        }
                    }
                    let next = rd32(rec) as i32 as i64 as u64;
                    if next == 0 {
                        break;
                    }
                    let at = ((rec >> 33) & 0x7F) << 33;
                    rec = fn_5442c(WINDOW | (LOW40 & next.wrapping_add(at)), 17);
                }
            }
            i += 1;
            e += 1024;
        }
        if banks != 0 {
            fn_53220(fn_6b5d0(), 0, g!(-28864i32).wrapping_add(24696), banks as i64 as u64);
        }
        if size != 0 {
            fn_53220(fn_6b5d0(), 0, g!(-28864i32).wrapping_add(24728), size as i64 as u64);
        }
    }
}

/// 0x5ab38: Erects the partition fences of the table `tbl` (entry count at +8, 1,024-byte entries). Prints a banner, then for each
/// entry of the table: a hub entry (kind byte 1 at +32) that is not disabled (bit 28 of +36) and belongs to the master's partition
/// (byte +40) gets its fence register (+16 of the node's block at slot -31992) set to 1, or 0 when bit 1 of the byte at +51 is set;
/// any other entry of that partition has the router ports it uses (bit 1 of the byte at +67 of each of its eight 16-byte port
/// records) looked up through 0x5306c, reports a route it cannot find, and otherwise checks (0x528dc) the fence on the ports
/// it uses and on the ones it does not, reporting each that fails.
/// Overflow code: 4 bytes over SGI's, which compares the partition byte signed and unsigned out of one register.
#[unsafe(export_name = "rb_fn_5ab38")]
#[unsafe(link_section = ".text.ovf.fn_5ab38")]
#[inline(never)]
pub unsafe extern "C" fn erect_fences(tbl: u64) {
    unsafe {
        let b = |a: u64| *(a as *const i8);
        let part = b(tbl + crate::hw::sgi_get(((tbl + 28)) as *mut i32) as i64 as u64 * 0x400 + 0x28) as i64;
        fn_67d4c(g!(-28888) + 23784);
        let mut i = 0i32;
        let mut e = tbl;
        while i < crate::hw::sgi_get(((tbl + 8)) as *mut i32) {
            if b(e + 32) == 1 {
                if crate::hw::sgi_get(((e + 36)) as *mut i32) & 0x1000_0000 == 0 && b(e + 40) as u8 as i64 == part {
                    let reg = g!(-31992).wrapping_add((crate::hw::sgi_get(((e + 34)) as *mut i16) as i64 as u64) << 33);
                    wr64(reg + 16, (((b(e + 51) & 2) ^ 2) >> 1) as u64);
                }
            } else if b(e + 193) as i64 == part {
                let mut ports = 0i32;
                let mut p = e + 67 + 7 * 16;
                loop {
                    ports = ports << 1 | (b(p) >> 1 & 1) as i32;
                    p -= 16;
                    if p == e + 67 - 16 {
                        break;
                    }
                }
                let r = fn_5306c(tbl, 0, i, 0);
                if r == -1 {
                    fn_680cc(g!(-28888) + 23856, crate::hw::sgi_get(((e + 40)) as *mut u64));
                } else {
                    fn_67d4c(g!(-28888) + 23936, crate::hw::sgi_get(((e + 40)) as *mut u64), r as u64, ports as u64);
                    if fn_528dc(r as u64, ports as u64, 1, 3, 255) != 0 {
                        fn_680cc(g!(-28888) + 24000, ports as u64, r as u64);
                    }
                    if fn_528dc(r as u64, !(ports as u64), 2, 3, 255) != 0 {
                        fn_680cc(g!(-28888) + 24072, !(ports as u64), r as u64);
                    }
                }
            }
            i += 1;
            e += 0x400;
        }
        fn_67d4c(g!(-28872) + 2064);
    }
}
