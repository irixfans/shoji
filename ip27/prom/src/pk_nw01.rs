//! Work package nw01: the node record dump and its helpers, flash 0x065dc-0x0845c, all Rust. Spec: docs/research/specs/spec-ip27prom-nw01.md.

#![allow(dead_code, unused_unsafe)]

use core::mem::MaybeUninit;

use crate::hw::{rd8, rd16, rd32, rd64};

/// The level-and-format printer 0x8c5c and the callees these routines reach.
unsafe extern "C" {
    fn fn_08c5c(level: u64, fmt: u64, ...) -> u64;
    fn fn_07d6c(a0: u64);
    fn fn_075d0(a0: u64);
    fn fn_070a4(a0: u64, a1: u64, a2: u64);
    fn fn_06e3c(a0: u64);
    fn fn_06aa0(a0: u64, a1: u64);
    fn fn_04010() -> u64;
    fn fn_06598(a0: u64) -> u64;
    fn fn_169d4(a0: u64, out: u64) -> u64;
    fn fn_581b4(level: u64, fmt: u64, ...) -> u64;
}

/// PROM text and tables are read through the mapped window at 0xc000_0000_1fc0_0000 + flash offset.
const TEXT: u64 = 0xc000_0000_1fc6_dfe8;
const TEXT_B: u64 = 0xc000_0000_1fc5_dfe8;
const TABLE: u64 = 0xc000_0000_1fcd_4cc8;

#[inline(always)]
unsafe fn lw(a: u64) -> u64 {
    unsafe { rd32(a) as i32 as i64 as u64 }
}

/// 0x65dc: `()`: 0x6598 of what 0x4010 gives.
#[inline(never)]
#[unsafe(export_name = "rb_fn_065dc")]
#[unsafe(link_section = ".text.fn_065dc")]
pub unsafe extern "C" fn call_6598_of_4010() -> u64 {
    unsafe { fn_06598(fn_04010()) }
}

/// 0x80e4: `(rec, cfg, x)`: prints the heading, then dumps the record's four parts; with bit 0 of the config word at +12 set, parts live at `rec`+392 on.
#[inline(never)]
#[unsafe(export_name = "rb_fn_080e4")]
#[unsafe(link_section = ".text.fn_080e4")]
pub unsafe extern "C" fn dump_record(rec: u64, cfg: u64, x: u64) {
    unsafe {
        let c = lw(cfg + 12);
        let base = if c & 1 != 0 { rec + 392 } else { rec };
        fn_08c5c(3, TEXT + 2472);
        fn_07d6c(base + 8);
        fn_075d0(base + 88);
        fn_070a4(rec, c, x);
        fn_06e3c(base + 360);
    }
}

/// 0x6124: `(addr, level)`: folds an address in the boot PROM's window (0xbfc00000-0xbfcfffff, sign-extended) to the mapped alias, asks 0x169d4 about it
/// and prints one of three texts through 0x581b4 by whether it gave 0 and whether its out word is 0; gives what 0x581b4 gives.
#[inline(never)]
#[unsafe(export_name = "rb_fn_06124")]
#[unsafe(link_section = ".text.fn_06124")]
pub unsafe extern "C" fn report_address(addr: u64, level: u64) -> u64 {
    unsafe {
        let mut a = addr;
        if (0xffff_ffff_bfc0_0000..0xffff_ffff_bfd0_0000).contains(&addr) {
            a = (addr & 0x1fff_ffff) | 0xc000_0000_0000_0000;
        }
        let mut out = MaybeUninit::<u64>::uninit();
        let v = fn_169d4(a, out.as_mut_ptr() as u64);
        let w = core::ptr::read_volatile(out.as_ptr());
        if v == 0 {
            fn_581b4(level, TEXT_B + 13072, a, w)
        } else if w == 0 {
            fn_581b4(level, TEXT_B + 13064, v, w)
        } else {
            fn_581b4(level, TEXT_B + 13048, v, w)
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
        fn_08c5c(2, TEXT + 6040, TEXT + 6064, rd16(rec + 14) as i16 as i64 as u64);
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
                fn_06aa0(win(lw(e + 48)), cfg);
                n = rd8(rec + 23) as u64;
            }
            i += 1;
            if i >= n {
                break;
            }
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
            fn_08c5c(4, TEXT + 5288, flags);
            for i in 0..4 {
                if flags & (1 << i) != 0 {
                    fn_08c5c(5, TEXT + 2464, rd64(TABLE + 10304 + 8 * i));
                }
            }
        }
        let w = rd64(rec + 16);
        if w == 0 {
            return;
        }
        let quiet = w & (0x3eff << 24) == 0;
        fn_08c5c(if quiet { 36 } else { 4 }, TEXT + 5328, w);
        if w & 0xff != 0 {
            fn_08c5c(37, TEXT + 5368, w & 0xff);
        }
        if (w >> 8) & 0xff != 0 {
            fn_08c5c(37, TEXT + 5408, (w >> 8) & 0xff);
        }
        if (w >> 16) & 0xff != 0 {
            fn_08c5c(37, TEXT + 5448, (w >> 16) & 0xff);
        }
        let level = if quiet { 37 } else { 5 };
        let names = w >> 24;
        for i in 0..14 {
            if names & (1 << i) != 0 {
                fn_08c5c(level, TEXT + 2464, rd64(TABLE + 10336 + 8 * i));
            }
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
        fn_08c5c(3, TEXT + 6072);
        let w = lw(p);
        if w != 0 {
            fn_08c5c(4, TEXT + 6112, w);
            for i in 0..32 {
                if (w >> i) & 1 != 0 {
                    fn_08c5c(5, names, rd64(TABLE + 10640 + 8 * i));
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
                        fn_08c5c(4, TEXT + 6152, idx, f);
                        for i in 0..19 {
                            if (f >> i) & 1 != 0 {
                                fn_08c5c(5, names, rd64(TABLE + 10896 + 8 * i));
                            }
                        }
                    } else {
                        fn_08c5c(52, TEXT + 6152, idx, f);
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
            fn_08c5c(20, TEXT + 6192, c);
            fn_08c5c(20, TEXT + 6232, lw(p + 4));
            fn_08c5c(20, TEXT + 6280, lw(p + 8));
        }
    }
}

/// 0x817c's name loop: prints the table entry (at `TABLE` + `off`) of each of the low `n` bits of `bits`.
#[inline(always)]
unsafe fn bit_names(bits: u64, off: u64, n: u64) {
    unsafe {
        for i in 0..n {
            if bits & (1 << i) != 0 {
                fn_08c5c(5, TEXT + 2464, rd64(TABLE + off + 8 * i));
            }
        }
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
        fn_08c5c(3, TEXT + 2208, x);
        let w = lw(p);
        fn_08c5c(4, TEXT + 2232, w);
        let top = w & 0xffff_ffff_c000_0000;
        let lo = w as u32;
        match top {
            0 => {
                fn_08c5c(5, TEXT + 2264, w & 0x3ff8);
                bit_names(((lo >> 20) & 0xffc) as u64, 9728, 10);
            }
            0x4000_0000 => {
                fn_08c5c(5, TEXT + 2304, w & 0x3ff8);
                bit_names((lo >> 20) as u64, 9728, 10);
            }
            0xffff_ffff_8000_0000 => {
                fn_08c5c(5, TEXT + 2344, w & 0x7f_ffc0);
                bit_names(((lo >> 20) & 0xff0) as u64, 9728, 10);
            }
            0xffff_ffff_c000_0000 => {
                fn_08c5c(5, TEXT + 2384, w & 0x7f_ffc0);
                bit_names((lo >> 23) as u64, 9808, 7);
            }
            _ => {
                let f: unsafe extern "C" fn(u64, u64) = core::mem::transmute(rd64(cfg));
                f(TEXT + 2424, top);
            }
        }
    }
}
