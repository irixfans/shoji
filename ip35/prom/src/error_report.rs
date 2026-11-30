//! The error reporting subsystem (see subsystems.tsv): the routines that decode error registers and print what they hold.
//! Scenarios are in tools/ip27prom-diff/scenarios_ip35_error_report1.py and scenarios_ip35_error_report_r5.py.

use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr64, wr8};

/// The address of a text in the string pool, as the PROM forms it: the mapped flash window plus a pool offset.
const TEXTS: u64 = 0xC000_0000_1FC7_EFA8;
/// The pool address the fixed-text printer starts from.
const FIXED_TEXTS: u64 = 0xC000_0000_1FC7_6FA8;
/// The table of 64-bit pointers to the names of a CRB entry's commands.
const CRB_COMMAND_NAMES: u64 = 0xC000_0000_1FD5_21F0;

/// The table of 64-bit pointers to the names of the crossbar status register's bits (bits 0 to 5 and 23 to 31 are used).
const STATUS_BIT_NAMES: u64 = 0xC000_0000_1FD5_3268;
/// The table of pointers to the names of a crossbar port error register's bits (bits 0 to 18).
const PORT_ERROR_BIT_NAMES: u64 = 0xC000_0000_1FD5_3368;

/// A text of the pool. The base goes through an empty assembly block so the compiler keeps it in one register and adds the
/// offsets, as one `daddiu` each, instead of building a 64-bit constant for every text.
#[inline(always)]
fn text(off: u64) -> u64 {
    let base: u64;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) TEXTS => base, options(pure, nomem, nostack, preserves_flags)) };
    base + off
}

unsafe extern "C" {
    fn fn_06a04(xbow: u64, cfg: u64);
    fn fn_0ac34(level: u64, fmt: u64, ...);
    fn fn_1b9dc(entry: u64) -> u64;
    fn fn_1ba24(out: u64, flags: u64);
    fn fn_675f4(out: u64, fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
}

#[inline(always)]
unsafe fn lw(a: u64) -> u64 {
    unsafe { rd32(a) as i32 as i64 as u64 }
}

/// 0x6a04: Reports the crossbar register block of `xbow` (+88 when bit 0 of the word at `cfg`+12 is set, else +8): the
/// status word and its set bits' names, then each of the eight ports whose status (+48) has bit 5, with its error word
/// (+16) and bit names. Three summary lines follow when bit 9 of +12 is set or a status bit or error bit 17 was seen.
#[unsafe(export_name = "rb_fn_06a04")]
#[unsafe(link_section = ".text.fn_06a04")]
#[inline(never)]
pub unsafe extern "C" fn report_xbow_registers(xbow: u64, cfg: u64) {
    unsafe {
        let regs = xbow + if lw(cfg + 12) & 1 != 0 { 88 } else { 8 };
        let bit_name = text(11808);
        let mut count = 0u64;
        if lw(regs) & !0x7F_FFC0 != 0 {
            fn_0ac34(3, text(19640));
            let w = lw(regs);
            fn_0ac34(4, text(19680), w);
            for i in 0..6 {
                if w & (1 << i) != 0 {
                    fn_0ac34(5, bit_name, rd64(STATUS_BIT_NAMES + 8 * i));
                }
            }
            fn_0ac34(5, text(19720), (w & 0x3C0 != 0) as u64);
            for i in 23..32 {
                if w & (1 << i) != 0 {
                    fn_0ac34(5, bit_name, rd64(STATUS_BIT_NAMES + 8 * i));
                }
            }
            count = (w & 0x3F != 0) as u64;
        }
        let line = text(19744);
        for i in 0..8 {
            let p = regs + 4 * i;
            if lw(p + 48) & 0x20 == 0 {
                continue;
            }
            let e = lw(p + 16);
            if e == 0 {
                continue;
            }
            if e & 0x20000 != 0 {
                count += 1;
            }
            if e & !0xF8 != 0 {
                fn_0ac34(4, line, 8 + i, e);
                for b in 0..19 {
                    if e & (1 << b) != 0 {
                        fn_0ac34(5, bit_name, rd64(PORT_ERROR_BIT_NAMES + 8 * b));
                    }
                }
            } else {
                fn_0ac34(20, line, 8 + i, e);
            }
        }
        if lw(regs + 12) & 0x200 != 0 || count != 0 {
            fn_0ac34(20, text(19784));
            fn_0ac34(20, text(19824), lw(regs + 4));
            fn_0ac34(20, text(19872), lw(regs + 8));
        }
    }
}

/// 0x7754: Prints the CRB entry word `w` at level 5: flag letters, command name (table by bits 23 to 30), the fields at
/// bits 9, 6 and 3, a two-bit field text when bit 22 is set, then the line from 0x1b9dc and the remaining bits.
#[unsafe(export_name = "rb_fn_07754")]
#[unsafe(link_section = ".text.fn_07754")]
#[inline(never)]
pub unsafe extern "C" fn report_crb_entry(w: u64, _unused: u64) {
    unsafe {
        let mut flags = MaybeUninit::<[u8; 16]>::uninit();
        let buf = flags.as_mut_ptr() as u64;
        fn_0ac34(5, text(11856));
        let mid = (w >> 13) & 0x3FF;
        fn_1ba24(buf, mid);
        let v = w >> 23;
        let a3 = text(if v & 0x80 != 0 { 11936 } else { 11944 });
        let a5 = text(if (w << 51) as i64 >= 0 { 11956 } else { 11952 });
        let name = rd64(CRB_COMMAND_NAMES + (v & 0xFF) * 8);
        fn_0ac34(5, text(11872), v & 0xFF, a3, name, a5, buf, (w >> 9) & 7, (w >> 6) & 7, (w >> 3) & 7);
        let extra = mid & 0x200 != 0;
        if extra {
            fn_675f4(buf, text(11960), mid & 3);
        } else {
            *(buf as *mut u8) = 0;
        }
        let r = fn_1b9dc(w);
        let low = if extra { (mid & 0x18) | ((w >> 14) & 0x60) } else { 0 };
        fn_0ac34(5, text(11976), r, low | ((w >> 31) << 7), buf);
    }
}

/// 0x71d8: Decodes the hub II error registers at `rec`+184 and +192 when bit 44 of the first is set: its fields, the name
/// of its type (bits 32 to 35) and a text for bit 40 of each.
#[unsafe(export_name = "rb_fn_071d8")]
#[unsafe(link_section = ".text.fn_071d8")]
#[inline(never)]
pub unsafe extern "C" fn report_hub_ii_error(rec: u64) {
    unsafe {
        let s0 = rd64(rec + 184);
        if (s0 << 19) as i64 >= 0 {
            return;
        }
        fn_0ac34(4, text(15256), s0);
        let kind = (s0 >> 32) & 0xF;
        let name = match kind {
            2 => 15296,
            3 => 15320,
            4 => 15344,
            5 => 15368,
            _ => 15392,
        };
        fn_0ac34(5, text(15416), s0 & 0x7F);
        fn_0ac34(5, text(15440), (s0 >> 8) & 0x7FF);
        fn_0ac34(5, text(15464), (s0 >> 20) & 0x7FF);
        fn_0ac34(5, text(15488), kind, text(name));
        if ((s0 << 23) as i64) < 0 {
            fn_0ac34(5, text(15520));
        }
        let s1 = rd64(rec + 192);
        fn_0ac34(4, text(15544), s1);
        fn_0ac34(5, text(15584), s1 & (u64::MAX >> 26));
        if ((s1 << 23) as i64) < 0 {
            fn_0ac34(5, text(15616));
        }
    }
}

/// The callback the port error report prints through: the sink, the text, then the values it names.
type Say = unsafe extern "C" fn(u64, u64, ...);

/// 0x6ee0: Prints each cause in the crossbar port error word `errs` through `say(sink, text, who, ...)`: a text for each
/// of bits 38 to 32, then the fields at 28, 24, 16 and 8 and the low byte, each when not zero.
#[unsafe(export_name = "rb_fn_06ee0")]
#[unsafe(link_section = ".text.fn_06ee0")]
#[inline(never)]
pub unsafe extern "C" fn report_xbow_port_errors(errs: u64, who: u64, sink: u64, say: Say) {
    unsafe {
        if errs == 0 {
            return;
        }
        for (bit, off) in [(38, 19920), (37, 19968), (36, 20008), (35, 20048), (34, 20088), (33, 20152), (32, 20192)] {
            if errs & (1 << bit) != 0 {
                say(sink, text(off), who);
            }
        }
        for (mask, shift, off) in [(0xF000_0000u64, 28, 20240), (0x0F00_0000, 24, 20288), (0xFF_0000, 16, 20336), (0xFF00, 8, 20368)] {
            if errs & mask != 0 {
                say(sink, text(off), who, (errs >> shift) & (mask >> shift));
            }
        }
        if errs & 0xFF != 0 {
            say(sink, text(20408), who, errs & 0xFF);
        }
    }
}

/// 0x10268: Prints one fixed text of the pool.
#[unsafe(export_name = "rb_fn_10268")]
#[unsafe(link_section = ".text.fn_10268")]
#[inline(never)]
pub unsafe extern "C" fn print_fixed_text() {
    unsafe {
        fn_680cc(FIXED_TEXTS + 20248);
    }
}

/// Pointer tables of name texts, as the PROM forms the addresses.
const NAMES_4: u64 = 0xC000_0000_1FD5_2E38;
const NAMES_11: u64 = 0xC000_0000_1FD5_2E58;
const NAMES_8: u64 = 0xC000_0000_1FD5_2C50;
const NAMES_10: u64 = 0xC000_0000_1FD5_2A70;
const NAMES_7: u64 = 0xC000_0000_1FD5_2AC0;
const TYPE_NAMES: u64 = 0xC000_0000_1FD5_2ED8;
const SOURCE_NAMES: u64 = 0xC000_0000_1FD5_2F58;
const NAMES_14: u64 = 0xC000_0000_1FD5_2FD8;
const NAMES_6: u64 = 0xC000_0000_1FD5_3048;
const NAMES_16: u64 = 0xC000_0000_1FD5_3078;

/// Prints the name of each of the low `n` bits of `bits` that is set, from the table `names`, at level 5.
#[inline(always)]
unsafe fn bit_names(bits: u64, names: u64, n: u64) {
    unsafe {
        let line = text(11808);
        for i in 0..n {
            if bits & (1 << i) != 0 {
                fn_0ac34(5, line, rd64(names + 8 * i));
            }
        }
    }
}

/// 0x79dc: Decodes the error register at `rec`+8 when its bit 12 is set: the type (bits 0 to 3), a field at 4, the source
/// (bits 8 to 11, which also picks how many names of the cause bits in `rec`+16 follow: none for 0 and 1, 16 for 7, 6 for
/// the even sources and 14 for the rest).
#[unsafe(export_name = "rb_fn_079dc")]
#[unsafe(link_section = ".text.fn_079dc")]
#[inline(never)]
pub unsafe extern "C" fn report_xbow_error_register(rec: u64) {
    unsafe {
        let w = rd64(rec + 8);
        if (w << 51) as i64 >= 0 {
            return;
        }
        fn_0ac34(4, text(18208), w);
        fn_0ac34(5, text(18248), rd64(TYPE_NAMES + 8 * (w & 0xF)));
        fn_0ac34(5, text(18280), (w >> 4) & 0xF);
        let src = (w >> 8) & 0xF;
        let name = rd64(SOURCE_NAMES + 8 * src);
        fn_0ac34(5, text(18312), src, name);
        fn_0ac34(5, text(18344));
        let causes = rd64(rec + 16);
        fn_0ac34(4, text(18376), name, causes);
        match src {
            0 | 1 => {
                fn_680cc(text(18416), src);
                fn_680cc(text(18456));
            }
            7 => bit_names(causes, NAMES_16, 16),
            2 | 4 | 6 | 8 | 12 | 14 => bit_names(causes, NAMES_6, 6),
            _ => bit_names(causes, NAMES_14, 14),
        }
    }
}

/// 0x7d14: Decodes the words at `rec`+8 to +40: a status word (names of its low 11 bits), then, when bit 44 of the word at
/// +16 is set, its fields and the words at +24 and +32, then a two-bit field name when bit 63 and bit 2 of +40 are set.
#[unsafe(export_name = "rb_fn_07d14")]
#[unsafe(link_section = ".text.fn_07d14")]
#[inline(never)]
pub unsafe extern "C" fn report_error_supplemental(rec: u64) {
    unsafe {
        let w = rd64(rec + 8);
        if w != 0 {
            fn_0ac34(4, text(17744), w);
            bit_names(w, NAMES_11, 11);
        }
        let w = rd64(rec + 16);
        if ((w << 19) as i64) < 0 {
            fn_0ac34(4, text(17784), w);
            fn_0ac34(5, text(17832), w & 0x7F);
            fn_0ac34(5, text(17864), (w >> 11) & 0xFF, rd64(NAMES_8 + 8 * ((w >> 8) & 7)));
            fn_0ac34(5, text(17904), (w >> 23) & 0xFF, rd64(NAMES_8 + 8 * ((w >> 20) & 7)));
            fn_0ac34(5, text(17936), rd64(NAMES_11 + 8 * ((w >> 32) & 0xF)));
            if ((w << 23) as i64) < 0 {
                fn_0ac34(5, text(17960));
            }
            fn_0ac34(5, text(17976));
            let w = rd64(rec + 24);
            fn_0ac34(4, text(18000), w);
            let a = w & (u64::MAX >> 26);
            fn_0ac34(5, text(18048), a, a << 3);
            fn_0ac34(20, text(18096), rd64(rec + 32));
        }
        let w = rd64(rec + 40);
        if (w as i64) < 0 && w & 4 != 0 {
            fn_0ac34(4, text(18136), w);
            fn_0ac34(5, text(18184), rd64(NAMES_4 + 8 * (w & 3)));
        }
    }
}

/// 0x9f9c: The word is at `rec`+32 when bit 0 of the word at `cfg`+12 is set, else at `rec`+8. Prints a heading with `x`,
/// the word, then by its top two bits a field and the names of the bits of another field: ten names for 00, 01 and 10,
/// seven for 11.
#[unsafe(export_name = "rb_fn_09f9c")]
#[unsafe(link_section = ".text.fn_09f9c")]
#[inline(never)]
pub unsafe extern "C" fn dump_word(rec: u64, x: u64, cfg: u64) {
    unsafe {
        let p = rec + if lw(cfg + 12) & 1 != 0 { 32 } else { 8 };
        if p == 0 {
            return;
        }
        let w = lw(p);
        fn_0ac34(3, text(11552), x);
        fn_0ac34(4, text(11576), w);
        let lo = w as u32;
        let (bits, names, n) = match w & 0xFFFF_FFFF_C000_0000 {
            0 => {
                fn_0ac34(5, text(11608), w & 0x3FF8);
                (((lo >> 20) & 0xFFC) as u64, NAMES_10, 10)
            }
            0x4000_0000 => {
                fn_0ac34(5, text(11648), w & 0x3FF8);
                ((lo >> 20) as u64, NAMES_10, 10)
            }
            0xFFFF_FFFF_8000_0000 => {
                fn_0ac34(5, text(11688), w & 0x7F_FFC0);
                (((lo >> 20) & 0xFF0) as u64, NAMES_10, 10)
            }
            _ => {
                fn_0ac34(5, text(11728), w & 0x7F_FFC0);
                ((lo >> 23) as u64, NAMES_7, 7)
            }
        };
        bit_names(bits, names, n);
    }
}

/// 0xa52c: Prints the record's id; each of the `rec`+23 count words at +36 is an offset (plus the record's node bits) to an
/// entry in the uncached window, and the entries whose first byte is 4 get 0x6a04 on the structure at their +48 (the
/// count is read again after each).
#[unsafe(export_name = "rb_fn_0a52c")]
#[unsafe(link_section = ".text.fn_0a52c")]
#[inline(never)]
pub unsafe extern "C" fn dump_entries(rec: u64, cfg: u64) {
    unsafe {
        fn_0ac34(2, text(19608), text(19632), rd16(rec + 14) as i16 as i64 as u64);
        let mut n = rd8(rec + 23) as u64;
        if n == 0 {
            return;
        }
        let node = ((rec >> 33) & 0x7F) << 33;
        let win = |off: u64| 0x9600_0000_0000_0000 | (off.wrapping_add(node) & (u64::MAX >> 8));
        let mut i = 0;
        loop {
            let e = win(lw(rec + 36 + 4 * i));
            if rd8(e) == 4 {
                fn_06a04(win(lw(e + 48)), cfg);
                n = rd8(rec + 23) as u64;
            }
            i += 1;
            if i >= n {
                break;
            }
        }
    }
}

/// 0xb878: When byte +57 of `blk` is set: copies the three words at +8 to +24 over +32 to +48 when the counter is within
/// 90,000,000 ticks of the stamp at +0, else clears the byte.
#[unsafe(export_name = "rb_fn_0b878")]
#[unsafe(link_section = ".text.fn_0b878")]
#[inline(never)]
pub unsafe extern "C" fn refresh_sample(blk: u64) {
    unsafe {
        if rd8(blk + 57) == 0 {
            return;
        }
        let now = rd64(0x9200_0000_0103_0100);
        let fresh = now.wrapping_sub(rd64(blk)) < 90_000_000;
        wr8(blk + 57, fresh as u8);
        if fresh {
            wr64(blk + 48, rd64(blk + 24));
            wr64(blk + 40, rd64(blk + 16));
            wr64(blk + 32, rd64(blk + 8));
        }
    }
}
