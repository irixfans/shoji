//! Work package v: the board record list, the memory ranges' set-up and the promlog's variable wrappers.
//! Spec: docs/research/specs/spec-ip27prom-u.md.

#![allow(dead_code)]

use core::arch::asm;

use crate::hw::{rd32, rd64, wr32};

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

const NODE_RAM: u64 = 0x9600_0000_0000_0000;
const MASK40: u64 = u64::MAX >> 24;

unsafe extern "C" {
    fn fn_5ac1c() -> u64;
    fn fn_47668(name: u64, base: u64, size: u64, flag: u64, a4: u64) -> i64;
    fn fn_569cc(fmt: u64, ...) -> u64;
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_4791c(a: u64, b: u64) -> i64;
    fn fn_13010(ctx: u64) -> i64;
    fn fn_132e8(ctx: u64, name: u64, value: u64) -> i64;
    fn fn_13434(ctx: u64, name: u64, value: u64) -> i64;
    fn fn_164c4(code: u64) -> u64;
    fn fn_546b0(a: u64, b: u64);
    fn fn_1642c(ctx: u64, a1: u64) -> i64;
    fn fn_16320(ctx: u64, name: u64, kind: u64) -> i64;
    fn fn_556d8(a: u64);
}

/// The entry of a board record list whose byte 5 is `kind`: the first node of the list is `head` (0: none); the next
/// node's offset is the word at +0 of each, taken in the window of the node the current one is in.
#[inline(never)]
#[unsafe(export_name = "rb_fn_45884")]
#[unsafe(link_section = ".text.ovf.fn_45884")]
pub unsafe extern "C" fn find_in_list(head: u64, kind: u64) -> u64 {
    unsafe {
        if head == 0 {
            return 0;
        }
        let mut cur = head;
        loop {
            if core::ptr::read_volatile((cur + 5) as *const u8) as u64 == kind {
                return cur;
            }
            let next = rd32(cur) as i32 as i64 as u64;
            if next == 0 {
                return 0;
            }
            cur = NODE_RAM | (next.wrapping_add(((cur >> 32) & 0xff) << 32) & MASK40);
            if cur == 0 {
                return 0;
            }
        }
    }
}

/// 0x458ec: appends the record `rec` (its low 32 bits) to the list in the node's table (the word at +20 of the node's
/// root, a chain of words at +0), in the node's window; a record of kind 2 names its own node at +150. Gives `rec`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_458ec")]
#[unsafe(link_section = ".text.ovf.fn_458ec")]
pub unsafe extern "C" fn append_to_list(nasid: u64, rec: u64) -> u64 {
    unsafe {
        let nasid = if core::ptr::read_volatile((rec + 4) as *const u8) == 2 {
            core::ptr::read_volatile((rec + 150) as *const i16) as i64 as u64
        } else {
            nasid
        };
        let node = nasid << 32;
        let window = NODE_RAM.wrapping_add(node);
        let root = window | (rd64(window | 0x2000 | 72) & MASK40);
        let low = rec as u32;
        let head = rd32(root + 20);
        if head == 0 {
            wr32(root + 20, low);
            return rec;
        }
        let mut cur = NODE_RAM | ((head as i32 as i64 as u64).wrapping_add(node) & MASK40);
        loop {
            let next = rd32(cur);
            if next == 0 {
                break;
            }
            let q = NODE_RAM | ((next as i32 as i64 as u64).wrapping_add(((cur >> 32) & 0xff) << 32) & MASK40);
            if q == 0 {
                break;
            }
            cur = q;
        }
        wr32(cur, low);
        rec
    }
}

const SLOT_HUB_TABLE: i32 = -30808;
const SLOT_POOL: i32 = -31104;
const SLOT_TEXT_START: i32 = -31064;
const SLOT_TEXT_BASE: i32 = -31056;
const SLOT_TEXT_END: i32 = -31032;
const SLOT_LOAD_BASE: i32 = -29984;
const SLOT_DATA_START: i32 = -29792;
const SLOT_DATA_END: i32 = -30048;
const SLOT_LOG_POOL: i32 = -31080;
const NODE_IO_FLAG: u64 = 0x1000_0000;

/// 0x54f1c: clears the PROM's text and data ranges in the node's RAM with 0x47668 (page-aligned), then prints; -1 when one fails.
/// The node's I/O flag (bit 28 of +24 of its table) and `flag` are the routine's last arguments.
#[inline(never)]
#[unsafe(export_name = "rb_fn_54f1c")]
#[unsafe(link_section = ".text.ovf.fn_54f1c")]
pub unsafe extern "C" fn clear_prom_ranges(flag: u64) -> i64 {
    unsafe {
        let node = (((fn_5ac1c() << 48) as i64) >> 48 << 32) as u64;
        let io = (rd64(node.wrapping_add(got!(-30808)) + 24) & NODE_IO_FLAG != 0) as u64;
        let pool = got!(-31104);
        let base = got!(-31056);
        let load = got!(-29984);
        let start = NODE_RAM | (load.wrapping_add(got!(-31064).wrapping_sub(base)) & MASK40);
        let end = NODE_RAM | (load.wrapping_add(got!(-31032).wrapping_sub(base)) & MASK40);
        let lo = node | (start.wrapping_add(4095) & !4095);
        let hi = node | (end.wrapping_add(4095) & !4095);
        if fn_47668(pool + 22264, hi, lo.wrapping_sub(hi), io, flag) < 0 {
            return -1;
        }
        let d_lo = node | got!(-30048);
        let d_hi = node | got!(-29792);
        if fn_47668(pool + 22280, d_lo, d_hi.wrapping_sub(d_lo), io, flag) < 0 {
            return -1;
        }
        fn_569cc(pool + 22256);
        0
    }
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
        let mut err = fn_1642c(ctx, 0);
        if err >= 0 {
            err = fn_16320(ctx, name, 0);
            if err >= 0 {
                let r = fn_13010(ctx);
                if r >= 0 {
                    return 0;
                }
                if flags & 4 != 0 {
                    let msg = fn_164c4(r as u64);
                    fn_57844(got!(-31080) + 16768, name, msg);
                }
                return r;
            }
        }
        if flags & 4 != 0 {
            fn_57844(got!(-31080) + 16720, name);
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
        fn_546b0(12, 2_000_000);
        let mut r = open_log_at(ctx, nasid, flags | 2);
        if r >= 0 {
            let pool = got!(-31080);
            let special = fn_4791c(name, pool + 16624) == 0 || fn_4791c(name, pool + 16632) == 0 || fn_4791c(name, pool + 16640) == 0;
            r = if special { fn_13434(ctx, name, value) } else { fn_132e8(ctx, name, value) };
            if r < 0 {
                if flags & 4 != 0 {
                    let msg = fn_164c4(r as u64);
                    fn_57844(got!(-31080) + 16648, name, value, msg);
                }
            } else {
                r = 0;
            }
        }
        fn_556d8(12);
        r
    }
}

/// `fn_1bc5c`, called at SGI's address (the rebuilt body sits in the flash tail behind a jump there).
#[inline(always)]
unsafe fn open_log_at(ctx: u64, nasid: u64, flags: u64) -> i64 {
    unsafe {
        let mut f: usize = 0xc000_0000_1fc1_bc5c;
        asm!("/* {0} */", inout(reg) f, options(pure, nomem, nostack));
        core::mem::transmute::<usize, unsafe extern "C" fn(u64, u64, u64) -> i64>(f)(ctx, nasid, flags)
    }
}

unsafe extern "C" {
    fn fn_475d0(nasid: u64, size: u64, shift: u64);
}

/// 0x51244: files the node's memory size and shift (0x475d0) in three PROM globals, the first two under their enable words;
/// the second gets the size plus 4 KB shifted left by the shift less one.
#[inline(never)]
#[unsafe(export_name = "rb_fn_51244")]
#[unsafe(link_section = ".text.ovf.fn_51244")]
pub unsafe extern "C" fn file_memory_shape(nasid: u64) {
    unsafe {
        let mut shape = core::mem::MaybeUninit::<[u32; 2]>::uninit();
        let p = shape.as_mut_ptr() as *mut u32;
        fn_475d0(nasid, p as u64, p.add(1) as u64);
        let size = core::ptr::read_volatile(p);
        let shift = core::ptr::read_volatile(p.add(1));
        let flag_a = got!(-30032);
        let out_a = got!(-30024);
        let flag_b = got!(-30016);
        let out_b = got!(-30008);
        let out_c = got!(-30000);
        if rd64(flag_a) != 0 {
            crate::hw::wr64(out_a, size as u64);
        }
        let step = if shift != 0 { 4096u32 << (shift.wrapping_sub(1) & 31) } else { 0 };
        if rd64(flag_b) != 0 {
            crate::hw::wr64(out_b, step.wrapping_add(size) as u64);
        }
        crate::hw::wr64(out_c, shift as u64);
    }
}

/// 0x512d8: fills the node's page registers (+0x2000) with the memory layout the PROM sets up, in SGI's store order; the global
/// at slot -29992 goes in six of them.
#[inline(never)]
#[unsafe(export_name = "rb_fn_512d8")]
#[unsafe(link_section = ".text.ovf.fn_512d8")]
pub unsafe extern "C" fn fill_page_registers(nasid: u64) {
    unsafe {
        use crate::hw::wr64;
        let page = (nasid << 32).wrapping_add(NODE_RAM) | 0x2000;
        let g = got!(-29992);
        wr64(page + 296, 0);
        wr64(page + 288, 1);
        wr64(page + 280, !0);
        wr64(page + 264, 0x1_9000);
        wr64(page + 256, g);
        wr64(page + 360, 28672);
        wr64(page + 352, 2);
        wr64(page + 344, 0xe000);
        wr64(page + 328, 0x2_5000);
        wr64(page + 320, g);
        wr64(page + 424, 0);
        wr64(page + 416, 1);
        wr64(page + 408, 16384);
        wr64(page + 392, 0x1_2000);
        wr64(page + 384, g);
        wr64(page + 104, 0);
        wr64(page + 96, 1);
        wr64(page + 88, 0xc000);
        wr64(page + 72, 16384);
        wr64(page + 64, g);
        wr64(page + 168, 64);
        wr64(page + 160, 2);
        wr64(page + 152, 64);
        wr64(page + 136, 12288);
        wr64(page + 128, g);
        wr64(page + 40, 512);
        wr64(page + 32, 2);
        wr64(page + 24, 1024);
        wr64(page + 8, 9216);
        wr64(page, g);
    }
}

/// 0x513b0: clears three of the PROM's ranges in the node's RAM with 0x47668 (uncached load area, text end, a global pair);
/// -1 when one fails. Arguments as 0x54f1c.
#[inline(never)]
#[unsafe(export_name = "rb_fn_513b0")]
#[unsafe(link_section = ".text.ovf.fn_513b0")]
pub unsafe extern "C" fn clear_load_ranges(flag: u64) -> i64 {
    unsafe {
        let node = (((fn_5ac1c() << 48) as i64) >> 48 << 32) as u64;
        let io = (rd64(node.wrapping_add(got!(-30808)) + 24) & NODE_IO_FLAG != 0) as u64;
        let pool = got!(-31104);
        let a1 = node | 0xa800_0000_0000_0000;
        let a2 = (node | got!(-29984)).wrapping_sub(a1);
        if fn_47668(pool + 22304, a1, a2, io, flag) < 0 {
            return -1;
        }
        let text = got!(-31064).wrapping_sub(got!(-31056)).wrapping_add(got!(-29976)) & !4095;
        let b1 = node | text;
        let b2 = (node | got!(-29968)).wrapping_sub(b1);
        if fn_47668(pool + 22328, b1, b2, io, flag) < 0 {
            return -1;
        }
        let c1 = node | got!(-29960);
        let c2 = (node | got!(-29952)).wrapping_sub(c1);
        if fn_47668(pool + 22360, c1, c2, io, flag) < 0 {
            return -1;
        }
        0
    }
}
