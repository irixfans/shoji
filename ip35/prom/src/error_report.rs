//! The error reporting subsystem (see subsystems.tsv): the routines that decode error registers and print what they hold.
//! Scenarios are in tools/promdiff/scenarios_ip35_error_report1.py, scenarios_ip35_error_report_r5.py, scenarios_ip35_error_report_r6.py and
//! scenarios_ip35_error_report_r7.py, scenarios_ip35_error_report_r8.py, scenarios_ip35_error_report_r9.py and
//! scenarios_ip35_error_report_r10.py, scenarios_ip35_error_report_h2.py, scenarios_ip35_error_report_h3.py, scenarios_ip35_error_report_h4.py and scenarios_ip35_error_report_h6.py.

use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr64, wr8, SgiPtr as _, SgiPtrMut as _, SgiPlain as _, SgiPlainMut as _};
use crate::c64;

/// The address of a text in the string pool, as the PROM forms it: the mapped flash window plus a pool offset.
const TEXTS: u64 = 0xC000_0000_1FC7_EFA8;
/// The pool address of the names the board reports start from.
const NAMES: u64 = 0xC000_0000_1FC6_EFA8;
/// The pool address the fixed-text printer starts from.
const FIXED_TEXTS: u64 = 0xC000_0000_1FC7_6FA8;
/// The uncached window of node 0 in the boot PROM's address map; a node's window is this plus the node number at bit 33.
const LOCAL_BASE: u64 = 0x9600_0000_0000_0000;
/// The table of 64-bit pointers to the names of a CRB entry's commands.
const CRB_COMMAND_NAMES: u64 = 0xC000_0000_1FD5_21F0;

/// The hub error status register's 35 bit names, and the two tables of eight names of a spool entry's code.
const HUB_STATUS_NAMES: u64 = 0xC000_0000_1FD5_2AF8;
const SPOOL_CODE_NAMES: u64 = 0xC000_0000_1FD5_29F0;
const SPOOL_ALT_NAMES: u64 = 0xC000_0000_1FD5_2A30;
/// The uncached window of node 0's hub registers.
const HUB_REGS: u64 = 0x9200_0000_0180_0000;
/// The table of 64-bit pointers to the names of the crossbar status register's bits (bits 0 to 5 and 23 to 31 are used).
const STATUS_BIT_NAMES: u64 = 0xC000_0000_1FD5_3268;
/// The table of 29 pointers to the names of the network port error register's bits 24 to 52.
const NI_ERROR_BITS: u64 = 0xC000_0000_1FD5_2CD0;
/// The two tables of eight pointers to the names of a three-bit network port field: the pre-selector and the source.
const NI_SELECTOR_NAMES: u64 = 0xC000_0000_1FD5_2DB8;
const NI_SOURCE_NAMES: u64 = 0xC000_0000_1FD5_2C50;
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

/// Keeps the optimizer from folding a later offset into this address's constant, which costs a register to hold each.
#[inline(always)]
fn keep(x: u64) -> u64 {
    let y: u64;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) x => y, options(pure, nomem, nostack, preserves_flags)) };
    y
}

unsafe extern "C" {
    fn fn_06a04(xbow: u64, cfg: u64);
    fn fn_07474(bits: u64);
    fn fn_06ee0(errs: u64, who: u64, sink: u64, say: u64, flag: u64);
    fn fn_071d8(rec: u64);
    fn fn_07754(w: u64, n: u64);
    fn fn_07968(addr: u64) -> u64;
    fn fn_09ed4(base: u64, cfg: u64, slot: u64);
    fn fn_09f9c(rec: u64, x: u64, cfg: u64);
    fn fn_0a28c(rec: u64, buf: u64) -> u64;
    fn fn_0aeec(node: u64, out: u64, cfg: u64);
    fn fn_0b548(t: u64);
    fn fn_0b700(node: u64, rec: u64, ctx: u64);
    fn fn_0b878(blk: u64);
    fn fn_0ac34(level: u64, fmt: u64, ...);
    fn fn_11e50(node: u64, out: u64);
    fn fn_03a20() -> u64;
    fn fn_05608(level: u64, line: u64, text: u64);
    fn fn_1207c(node: u64, out: u64);
    fn fn_17440(call: u64, mode: u64);
    fn fn_1b9dc(entry: u64) -> u64;
    fn fn_1bad8(w: u64, index: u64, say: Print);
    fn fn_11dc8(heading: u64, trailer: u64);
    fn fn_11e0c();
    fn fn_35240(mode: u64);
    fn fn_353e8(mode: u64);
    fn fn_3d28c(args: u64) -> u64;
    fn fn_43d1c(print: u64);
    fn fn_43d44(node: u64, print: u64);
    fn fn_65204(mode: u64);
    fn fn_18250();
    fn fn_1755c(regs: u64, cfg: u64);
    fn fn_17d1c(node: u64, rec: u64, flags: u64, ctx: u64);
    fn fn_1ba24(out: u64, flags: u64);
    fn fn_27b70(code: i64) -> u64;
    fn fn_2dc98(a: u64, b: u64);
    fn fn_58948(dst: u64, c: u64, n: u64);
    fn fn_6b5d0() -> u64;
    fn fn_675f4(out: u64, fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b934(buf: u64, saved: u64) -> u64;
    fn fn_6b99c(saved: u64);
}

/// The exception catcher's context: 13 register words, the previous catcher and the access in flight.
const CATCH_WORDS: usize = 15;
const CATCH_SAVED: usize = 13;

#[inline(always)]
unsafe fn lw(a: u64) -> u64 {
    unsafe { rd32(a) as i32 as i64 as u64 }
}

/// 0x970c: Reports the error registers at `regs` of node `node` (`which` picks the second set and prints as its number). The
/// 35-bit status at +16 prints with its bit names. Each of the two spool entries (a word at +40 or +48, valid in bit 63, and
/// its detail word at +56 or +64) prints its fields. Then the spool its node registers describe is walked from the start of
/// its aligned region to the write pointer and every entry that is not a quiet one goes to 0x7754. The words at +72 and +80
/// print last.
#[unsafe(export_name = "rb_fn_0970c")]
#[unsafe(link_section = ".text.fn_0970c")]
#[inline(never)]
pub unsafe extern "C" fn report_error_status(regs: u64, node: u64, which: u64) {
    unsafe {
        let status = rd64(regs + 16);
        if status != 0 {
            fn_0ac34(4, text(12016), which, status);
            let name = text(11808);
            for i in 0..35 {
                if status & (1 << i) != 0 {
                    fn_0ac34(5, name, rd64(HUB_STATUS_NAMES + 8 * i));
                }
            }
        }
        let shifted = node << 33;
        let window = LOCAL_BASE.wrapping_add(shifted);
        let hub = HUB_REGS.wrapping_add(shifted);
        let limit = hub + if which == 0 { 0x428 } else { 0x20_0428 };
        for i in 0..2u64 {
            let w = rd64(regs + 40 + 8 * i);
            if (w as i64) >= 0 {
                continue;
            }
            let d = rd64(regs + 56 + 8 * i);
            let letter = if i == 0 { 65 } else { 66 };
            fn_0ac34(4, text(12064), which, letter, w);
            let alt = ((d << 21) as i64) < 0;
            let code = w & 7;
            let size = (w >> 25) & (u64::MAX >> 27);
            let decoded = if alt {
                fn_0ac34(5, text(12120), rd64(SPOOL_ALT_NAMES + 8 * code));
                true
            } else if code != 0 || fn_07968(size << 3) != 0 {
                fn_0ac34(5, text(12152), rd64(SPOOL_CODE_NAMES + 8 * code));
                if (w >> 3) & 7 != 0 {
                    fn_0ac34(5, text(12184), (w >> 3) & 7);
                }
                true
            } else {
                false
            };
            if decoded {
                let f = (w >> 6) & 0x7FF;
                if f != 0 {
                    fn_0ac34(5, text(12224), f);
                }
                let c = w >> 17;
                let cmd = c & 0xFF;
                fn_0ac34(5, text(12264), cmd, text(if c & 0x80 != 0 { 11936 } else { 11944 }), rd64(CRB_COMMAND_NAMES + 8 * cmd));
                fn_0ac34(5, text(12304), size, size << 3);
                fn_0ac34(5, text(if ((w << 1) as i64) >= 0 { 12392 } else { 12352 }));
                fn_0ac34(4, text(12440), which, letter, d);
                let f = d & 0x1F_FFFF;
                if f != 0 {
                    fn_0ac34(5, text(12496), f);
                }
                let f = (d >> 21) & 0xFF;
                if f != 0 {
                    fn_0ac34(5, text(12528), f);
                }
                let f = (d >> 29) & 0x3FF;
                if f != 0 {
                    fn_0ac34(5, text(12568), f);
                }
                if alt {
                    fn_0ac34(5, text(12608));
                } else if (d >> 39) & 7 != 0 {
                    fn_0ac34(5, text(12640), (d >> 39) & 7);
                }
                let f = (d >> 43) & 0x3FF;
                if f != 0 {
                    fn_0ac34(5, text(12672), f);
                }
                if d >> 53 != 0 {
                    fn_0ac34(5, text(12704), d >> 53);
                }
            }
            let off = (if which != 0 { 0x20_0418 } else { 0x418 }) + 8 * i;
            let mut region = 0u64;
            if rd64(limit) != 0 {
                region = ((4096u32 << ((rd64(limit).wrapping_sub(1) as u32) & 31)) as i32 as i64) as u64;
            }
            let write = window | (rd64(hub + off) & (u64::MAX >> 8));
            fn_0ac34(4, text(12736), which, letter, off);
            let mask = u64::MAX >> 8;
            let start = window | (mask & write & !((region as i32).wrapping_sub(1) as i64 as u64));
            let (mut reported, mut skipped, mut quiet) = (0u64, 0u64, 0u64);
            if start < write {
                let mut p = start;
                loop {
                    let e = rd64(p);
                    let report = if ((e << 51) as i64) < 0 {
                        true
                    } else if e & 7 == 0 {
                        if fn_07968(((e >> 31) << 7) as u64) == 0 {
                            skipped += 1;
                            false
                        } else {
                            let e = rd64(p);
                            ((e << 51) as i64) < 0 || e & 7 != 4
                        }
                    } else if e & 7 != 4 {
                        true
                    } else {
                        quiet += 1;
                        false
                    };
                    if report {
                        fn_07754(rd64(p), reported);
                        reported += 1;
                    }
                    p += 8;
                    if p >= write {
                        break;
                    }
                }
                if skipped != 0 {
                    fn_0ac34(5, text(12768), skipped);
                }
                if quiet != 0 {
                    fn_0ac34(5, text(12824), quiet);
                }
            }
        }
        let w = rd64(regs + 72);
        if (w as i64) >= 0 {
            return;
        }
        fn_0ac34(4, text(12864), which, w);
        if w & 1 != 0 {
            fn_0ac34(5, text(12920));
        }
        if ((w << 62) as i64) < 0 {
            fn_0ac34(5, text(12960));
        }
        fn_0ac34(5, text(12224), (w >> 6) & 0x7FF);
        fn_0ac34(5, text(13000), (w >> 17) & 0xFF);
        let f = (w >> 25) & (u64::MAX >> 27);
        fn_0ac34(5, text(12304), f, f << 3);
        fn_0ac34(5, text(13032), (w >> 62) & 1);
        fn_0ac34(5, text(13056));
        let w = rd64(regs + 80);
        fn_0ac34(4, text(13088), which, w);
        fn_0ac34(5, text(12704), w >> 53);
    }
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
        fn_0ac34(5, text(11872), v & 0xFF, a3, name, a5, buf, (w >> 9) & 7, c64!((w >> 6) & 7), c64!((w >> 3) & 7));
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

/// 0xaeec: Reads the crossbar registers of `node` into `out` + 8 (+88 when bit 0 of the word at `cfg`+12 is set), the
/// layout 0x6a04 reports from, under the exception guard; an exception says so and that the state may be incomplete.
#[unsafe(export_name = "rb_fn_0aeec")]
#[unsafe(link_section = ".text.fn_0aeec")]
#[inline(never)]
pub unsafe extern "C" fn save_xbow_registers(node: u64, out: u64, cfg: u64) {
    unsafe {
        let mut c = MaybeUninit::<[u64; CATCH_WORDS]>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let slot = cp.add(14);
        crate::hw::sgi_write(slot, cfg);
        if fn_6b934(cp as u64, cp.add(CATCH_SAVED) as u64) != 0 {
            fn_680cc(text(11352), node);
            fn_680cc(text(11408));
        } else {
            let regs = out + if lw(crate::hw::sgi_read(slot) + 12) & 1 != 0 { 88 } else { 8 };
            fn_58948(regs, 0, 80);
            let x = 0x9200_0000_0000_0000 + (node << 33);
            let w = regs as *mut u32;
            w.sgi_write(rd32(x + 12));
            w.add(1).sgi_write(rd32(x + 20));
            w.add(2).sgi_write(rd32(x + 28));
            w.add(3).sgi_write(rd32(x + 68));
            for k in 0..8 {
                let p = x + 64 * k;
                w.add(4 + k as usize).sgi_write(rd32(p + 276));
                w.add(12 + k as usize).sgi_write(rd32(p + 316));
            }
        }
        fn_6b99c(crate::hw::sgi_read(cp.add(CATCH_SAVED)));
    }
}

/// The name buffer and the line it is formatted into, as the board reports build them: `[serial number NAME]`, or nothing.
#[inline(always)]
unsafe fn board_name(rec: u64, name: u64, line: u64) -> bool {
    unsafe {
        fn_0a28c(rec, name);
        if rd8(name) != 0 {
            fn_675f4(line, text(11496), name);
            true
        } else {
            fn_675f4(line, NAMES + 11232);
            false
        }
    }
}

/// 0xa8c0: Prints the heading of an I/O board record `rec` (its module name text, slot and widget number) and calls
/// 0x1755c with `cfg` on the structure at +48 of each of its entries whose first byte is 5.
#[unsafe(export_name = "rb_fn_0a8c0")]
#[unsafe(link_section = ".text.fn_0a8c0")]
#[inline(never)]
pub unsafe extern "C" fn report_io_board_errors(rec: u64, cfg: u64) {
    unsafe {
        let mut name = MaybeUninit::<[u8; 104]>::uninit();
        let mut line = MaybeUninit::<[u8; 128]>::uninit();
        let (name, line) = (name.as_mut_ptr() as u64, line.as_mut_ptr() as u64);
        board_name(rec, name, line);
        fn_0ac34(2, text(18512), text(18560), rd16(rec + 14) as i16 as i64 as u64, rd8(rec + 10) as u64, line);
        let mut n = rd8(rec + 23) as u64;
        if n == 0 {
            return;
        }
        let node = ((rec >> 33) & 0x7F) << 33;
        let win = |off: u64| 0x9600_0000_0000_0000 | (off.wrapping_add(node) & (u64::MAX >> 8));
        let mut i = 0;
        loop {
            let e = win(lw(rec + 36 + 4 * i));
            if rd8(e) == 5 {
                fn_1755c(win(lw(e + 48)), cfg);
                n = rd8(rec + 23) as u64;
            }
            i += 1;
            if i >= n {
                break;
            }
        }
    }
}

/// 0xa64c: Prints the heading of a router record `rec` (its module name text and slot) and, for each of its entries whose
/// first byte is 9, the error word (+16) of each of the eight port blocks 8 bytes apart at the entry's +48 structure: a
/// positive word is printed and decoded through 0x6ee0, a negative one is a failed read and gets its error text.
#[unsafe(export_name = "rb_fn_0a64c")]
#[unsafe(link_section = ".text.fn_0a64c")]
#[inline(never)]
pub unsafe extern "C" fn report_router_errors(rec: u64) {
    unsafe {
        let mut name = MaybeUninit::<[u8; 104]>::uninit();
        let mut line = MaybeUninit::<[u8; 128]>::uninit();
        let (name, line) = (name.as_mut_ptr() as u64, line.as_mut_ptr() as u64);
        board_name(rec, name, line);
        fn_0ac34(2, text(20648), FIXED_TEXTS + 12416, rd16(rec + 14) as i16 as i64 as u64, line);
        fn_0ac34(3, text(20672));
        let mut n = rd8(rec + 23) as u64;
        if n == 0 {
            return;
        }
        let node = ((rec >> 33) & 0x7F) << 33;
        let win = |off: u64| 0x9600_0000_0000_0000 | (off.wrapping_add(node) & (u64::MAX >> 8));
        let mut i = 0;
        loop {
            let e = win(lw(rec + 36 + 4 * i));
            if rd8(e) == 9 {
                let ports = win(lw(e + 48));
                for k in 0..8 {
                    let w = rd64(ports + 8 * k + 16);
                    if (w as i64) < 0 {
                        let t = fn_27b70(w as u32 as i32 as i64);
                        fn_0ac34(20, text(20712), k + 1, t);
                    } else if w != 0 {
                        fn_0ac34(4, text(20752), k + 1, w);
                        fn_06ee0(w, k + 1, 5, fn_0ac34 as usize as u64, 1);
                    }
                }
                n = rd8(rec + 23) as u64;
            }
            i += 1;
            if i >= n {
                break;
            }
        }
    }
}

/// 0x80b8: Prints the four network port registers of `rec` (+8 error counts and causes, +16 and +24 the two header words,
/// +32 the sideband word), each with its fields when not zero. A sideband send error ends the report.
#[unsafe(export_name = "rb_fn_080b8")]
#[unsafe(link_section = ".text.fn_080b8")]
#[inline(never)]
pub unsafe extern "C" fn report_network_port_registers(rec: u64) {
    unsafe {
        let errs = rd64(rec + 8);
        if errs == 0 {
            return;
        }
        fn_0ac34(4, text(16736), errs);
        for (shift, off) in [(0, 16776), (8, 16816), (16, 16856)] {
            let v = (errs >> shift) & 0xFF;
            if v != 0 {
                fn_0ac34(5, text(off), v);
            }
        }
        for i in 0..29 {
            if (errs >> 24) & (1 << i) != 0 {
                fn_0ac34(5, text(11808), rd64(NI_ERROR_BITS + 8 * i));
            }
        }
        let a = rd64(rec + 16);
        if a != 0 {
            fn_0ac34(4, text(16896), a);
            if a & 1 != 0 {
                fn_0ac34(5, text(16944));
            }
            fn_0ac34(5, text(16960), (a >> 1) & 0xFF);
            fn_0ac34(5, text(16984), (a >> 9) & 0xF);
            fn_0ac34(5, text(17016), (a >> 13) & 0xFF);
            fn_0ac34(5, text(17048), (a >> 24) & 0xFF);
            fn_0ac34(5, text(17072), rd64(NI_SELECTOR_NAMES + 8 * ((a >> 32) & 7)));
            fn_0ac34(5, text(17104), (a >> 35) & 0x7FF_FFFF);
        }
        let b = rd64(rec + 24);
        if b != 0 {
            fn_0ac34(4, text(17136), b);
            fn_0ac34(5, text(17184), (b >> 3) & 0xFF, rd64(NI_SOURCE_NAMES + 8 * (b & 7)));
            fn_0ac34(5, text(17224), (b >> 19) & 0xFF, rd64(NI_SOURCE_NAMES + 8 * ((b >> 16) & 7)));
            let low = (b >> 35) & 7;
            fn_0ac34(5, text(17256), low);
            let high = (b >> 38) & 0xFF;
            fn_0ac34(5, text(17288), high, (low << 3) | (((a >> 35) & 0x7FF_FFFF) << 6) | (high << 33));
        }
        let s = rd64(rec + 32);
        if s == 0 {
            return;
        }
        fn_0ac34(4, text(17336), s);
        if ((s << 48) as i64) < 0 {
            fn_0ac34(5, text(17384));
            return;
        }
        fn_0ac34(5, text(17416), s & 0xFF);
        for (bit, off) in [(8, 17448), (9, 17488), (10, 17520), (11, 17568)] {
            if s & (1 << bit) != 0 {
                fn_0ac34(5, text(off));
            }
        }
        if s & (1 << 12) != 0 {
            fn_0ac34(5, text(17616));
            fn_0ac34(5, text(17640), (s >> 13) & 1);
            fn_0ac34(5, text(17680), (s >> 14) & 1);
        }
        fn_0ac34(5, text(17712), (s >> 16) & 0xF);
    }
}

/// The real-time counter, and how many of its ticks a sample may lag its stamp and still be taken.
const COUNTER: u64 = 0x9200_0000_0103_0100;
const SAMPLE_WINDOW: u64 = 90_000_000;

/// `v` in a register the compiler cannot split or rebuild at each use.
#[inline(always)]
fn held(v: u64) -> u64 {
    let r: u64;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) v => r, options(nomem, nostack, preserves_flags)) };
    r
}

/// Copies the value at `t`+`value` into the slot at `t`+`slot` when the slot is empty, the value is not zero and the
/// counter `now` is within `window` ticks of its stamp at `t`+`stamp`. True when it copied.
#[inline(always)]
unsafe fn take_recent(t: u64, slot: u64, value: u64, stamp: u64, now: u64, window: u64) -> bool {
    unsafe {
        if rd64(t + slot) != 0 {
            return false;
        }
        let v = rd64(t + value);
        if v == 0 {
            return false;
        }
        let s = rd64(t + stamp);
        if rd64(now).wrapping_sub(s) >= window {
            return false;
        }
        wr64(t + slot, v);
        true
    }
}

/// 0xb548: Takes the recent samples of the table `t` into their empty slots. Four single slots (+0x3b0, +0x3a0, +0x3c0 and
/// +0x3d0) take the values at +0x138, +0x128, +0x148 and +0x158, each with its stamp in the word before; the last also
/// copies +0x160 to +0x3d8 whenever its value is set. Then two slots at +0x2a8 and two at +0x308 (8 bytes apart) take the
/// values at +0x30 and +0x90 (stamps +0x20 and +0x80) and the word 16 bytes after each, from +0x40 and +0xa0.
#[unsafe(export_name = "rb_fn_0b548")]
#[unsafe(link_section = ".text.fn_0b548")]
#[inline(never)]
pub unsafe extern "C" fn refresh_samples(t: u64) {
    unsafe {
        let (now, window) = (held(COUNTER), held(SAMPLE_WINDOW));
        take_recent(t, 0x3b0, 0x138, 0x130, now, window);
        take_recent(t, 0x3a0, 0x128, 0x120, now, window);
        take_recent(t, 0x3c0, 0x148, 0x140, now, window);
        if rd64(t + 0x3d0) == 0 {
            let v = rd64(t + 0x158);
            if v != 0 {
                let stamp = rd64(t + 0x150);
                if rd64(now).wrapping_sub(stamp) < window {
                    wr64(t + 0x3d0, v);
                }
                wr64(t + 0x3d8, rd64(t + 0x160));
            }
        }
        // The slots at +0x308 are those at +0x2a8 with every field 0x60 on, so one loop walks both pairs in SGI's order.
        let mut p = t;
        loop {
            if take_recent(p, 0x2a8, 0x30, 0x20, now, window) {
                wr64(p + 0x2b8, rd64(p + 0x40));
            }
            p += 8;
            if p == t + 0x70 {
                break;
            }
            if p == t + 16 {
                p = t + 0x60;
            }
        }
    }
}

/// A signed 32-bit load: one `lw`, which already extends the word to 64 bits.
#[inline(always)]
unsafe fn word(a: u64) -> u64 {
    unsafe { crate::hw::sgi_read(a as *const i32) as i64 as u64 }
}

/// An offset a board record lists, as an address in the uncached window of the record's own node.
#[inline(always)]
fn entry_window(rec: u64, off: u64) -> u64 {
    let node = ((rec >> 33) & 0x7F) << 33;
    0x9600_0000_0000_0000 | (off.wrapping_add(node) & (u64::MAX >> 8))
}

/// Calls `f` on each entry of the board record `rec` (the offsets at +36, the count at +23); the count is read again after
/// each call that `f` reports having made.
#[inline(always)]
unsafe fn for_each_entry(rec: u64, mut f: impl FnMut(u64) -> bool) {
    unsafe {
        let mut n = rd8(rec + 23) as u64;
        if n == 0 {
            return;
        }
        let mut i = 0;
        loop {
            if f(held(entry_window(rec, word(rec + 36 + 4 * i)))) {
                n = rd8(rec + 23) as u64;
            }
            i += 1;
            if i >= n {
                break;
            }
        }
    }
}

/// 0xb8e4: Reads the crossbar registers of `node` (through 0xaeec, into `ctx`) for each entry of the board record `rec`
/// whose first byte is 4, from the structure at its +48.
#[unsafe(export_name = "rb_fn_0b8e4")]
#[unsafe(link_section = ".text.fn_0b8e4")]
#[inline(never)]
pub unsafe extern "C" fn save_xbow_entries(node: u64, rec: u64, ctx: u64) {
    unsafe {
        for_each_entry(rec, |e| {
            if rd8(e) != 4 {
                return false;
            }
            fn_0aeec(node, entry_window(rec, word(e + 48)), ctx);
            true
        });
    }
}

/// 0xbb60: Calls 0x17d1c with `node`, the structure at +48 and the flags byte at +24 without bit 4, and `ctx`, for each
/// entry of the board record `rec` whose first byte is 5.
#[unsafe(export_name = "rb_fn_0bb60")]
#[unsafe(link_section = ".text.fn_0bb60")]
#[inline(never)]
pub unsafe extern "C" fn visit_type5_entries(node: u64, rec: u64, ctx: u64) {
    unsafe {
        for_each_entry(rec, |e| {
            if rd8(e) != 5 {
                return false;
            }
            fn_17d1c(node, entry_window(rec, word(e + 48)), rd8(e + 24) as u64 & !0x10, ctx);
            true
        });
    }
}

/// 0xbc68: For each entry of the board record `rec` whose first byte is 1, refreshes the sample block at its +48 (0xb878) when
/// bit 2 of the word at +12 of `ctx` is set; for each of kind 2, reads the hub blocks of `node` into it (0xb700) and, when that
/// bit is set, refreshes its samples (0xb548).
#[unsafe(export_name = "rb_fn_0bc68")]
#[unsafe(link_section = ".text.fn_0bc68")]
#[inline(never)]
pub unsafe extern "C" fn refresh_hub_entries(node: u64, rec: u64, ctx: u64) {
    unsafe {
        for_each_entry(rec, |e| match rd8(e) {
            1 => {
                if rd32(ctx + 12) & 4 == 0 {
                    return false;
                }
                fn_0b878(entry_window(rec, word(e + 48)));
                true
            }
            2 => {
                fn_0b700(node, entry_window(rec, word(e + 48)), ctx);
                if rd32(ctx + 12) & 4 != 0 {
                    fn_0b548(entry_window(rec, word(e + 48)));
                }
                true
            }
            _ => false,
        });
    }
}

/// 0x119cc: Prints `heading` at level 16, then reports each node the local node's table lists (through 0x11e50 with `out`):
/// the halfwords at +128 of the table the pointer at +0x20d0 names, up to the first -1, when it holds the tag XFER and a
/// second entry; else the local node, then each in-use entry (a 1 at +32 of a 1 KiB record of the configuration block, bit
/// 31 of +36 clear, a node at +34 other than the local one, its byte at +8 equal to the byte at +40 of the local block).
/// Ends with `trailer` at level 16 and the drain of `out` (0x17440).
#[unsafe(export_name = "rb_fn_119cc")]
#[unsafe(link_section = ".text.fn_119cc")]
#[inline(never)]
pub unsafe extern "C" fn walk_error_nodes(heading: u64, trailer: u64, out: u64) {
    unsafe {
        let table = rd64(((fn_6b5d0() << 33).wrapping_add(LOCAL_BASE) | 0x2000) + 0xD0);
        let config = || (fn_6b5d0() << 33) | LOCAL_BASE | 0x200_0000;
        let want = rd8(config() + 40) as i8 as i64 as u64;
        fn_18250();
        fn_0ac34(16, heading);
        if table != 0 && word(table) == 0x5846_4552 && half(table + 130) != u64::MAX {
            for i in 0..128 {
                let n = half(table + 128 + 2 * i);
                if n == u64::MAX {
                    break;
                }
                fn_11e50(n, out);
            }
        } else {
            fn_11e50(fn_6b5d0(), out);
            if word(config()) == 0x5043_4647 {
                let mut i = 0u64;
                while (i as i64) < word(config() + 8) as i64 {
                    let e = config() + (i << 10) + 32;
                    i += 1;
                    if rd8(e) != 1 || word(e + 4) & 0x8000_0000 != 0 || half(e + 2) == u64::MAX {
                        continue;
                    }
                    let local = fn_6b5d0();
                    let node = half(e + 2);
                    if local == node || want != rd8(e + 8) as u64 {
                        continue;
                    }
                    fn_11e50(node, out);
                }
            }
        }
        fn_0ac34(16, trailer);
        fn_17440(rd64(out), word(out + 8));
    }
}

/// A signed 16-bit load, extended to 64 bits.
#[inline(always)]
unsafe fn half(a: u64) -> u64 {
    unsafe { rd16(a) as i16 as i64 as u64 }
}

/// 0xaa4c: Prints the heading of a node board record `rec` (its name line, module name text and slot), then for each entry
/// whose first byte is 1 and whose structure at +48 has a word at +32, the dump from 0x9f9c, and for each entry whose
/// first byte is 2 the hub error blocks from 0x9ed4 with the halfword at `rec`+32.
#[unsafe(export_name = "rb_fn_0aa4c")]
#[unsafe(link_section = ".text.fn_0aa4c")]
#[inline(never)]
pub unsafe extern "C" fn report_node_board_errors(rec: u64, cfg: u64) {
    unsafe {
        let mut name = MaybeUninit::<[u8; 104]>::uninit();
        let mut line = MaybeUninit::<[u8; 128]>::uninit();
        let (name, line) = (name.as_mut_ptr() as u64, line.as_mut_ptr() as u64);
        board_name(rec, name, line);
        fn_0ac34(2, text(11520), FIXED_TEXTS + 4432, rd16(rec + 14) as i16 as i64 as u64, line);
        for_each_entry(rec, |e| match rd8(e) {
            1 => {
                let p = entry_window(rec, word(e + 48));
                if word(p + 32) == 0 {
                    return false;
                }
                fn_09f9c(p, rd8(e + 24) as u64, cfg);
                true
            }
            2 => {
                fn_09ed4(entry_window(rec, word(e + 48)), cfg, rd16(rec + 32) as i16 as i64 as u64);
                true
            }
            _ => false,
        });
    }
}

/// 0x8720: Reports the hub I/O error registers at `base` (+632 when bit 0 of `flags` is set). Each of the 15 words at +0x188
/// with bit 55 set prints its fields and bit names, and, when the pointer at `base`+1268 is set, the word of the same index in
/// the block it names. Then the words at +0x200 and +0x208 (when bit 16 is set) print with the words after them, the nine words
/// of the pointed block from +120 print with their bit names, and 0x71d8 decodes the registers at +376.
#[unsafe(export_name = "rb_fn_08720")]
#[unsafe(link_section = ".text.fn_08720")]
#[inline(never)]
pub unsafe extern "C" fn report_io_error_bits(base: u64, flags: u64, _level: u64) {
    unsafe {
        let regs = base + if flags & 1 != 0 { 632 } else { 0 };
        if rd64(regs + 0x180) & (1 << 32) != 0 {
            fn_0ac34(4, text(15632));
            fn_0ac34(5, text(15680));
        }
        let block = || {
            let a = word(base + 1268);
            if a == u64::MAX { None } else { Some(entry_window(base, a)) }
        };
        for i in 0..15 {
            let w = rd64(regs + 0x188 + 8 * i);
            if (w << 8) as i64 >= 0 {
                continue;
            }
            fn_0ac34(4, text(15712), i, w);
            if w & 1 != 0 {
                fn_0ac34(5, text(15744));
            }
            if w & 2 != 0 {
                fn_0ac34(5, text(15776));
            }
            fn_0ac34(5, text(15800), (w >> 2) & (u64::MAX >> 26));
            fn_0ac34(5, text(15832), (w >> 40) & 0x1F);
            fn_0ac34(5, text(15872), (w >> 45) & 0xF);
            for (bit, off) in [(49, 15912), (50, 15960), (51, 16000)] {
                if w & (1 << bit) != 0 {
                    fn_0ac34(5, text(off));
                }
            }
            fn_0ac34(5, text(16056), (w >> 52) & 7);
            fn_0ac34(5, text(16088));
            if let Some(b) = block() {
                fn_0ac34(20, text(16120), i, rd64(b + 8 * i));
            }
        }
        let s = rd64(regs + 0x200);
        if s & 0x10000 != 0 {
            fn_0ac34(4, text(16152), s);
            fn_0ac34(5, text(16200), s & 0xFFFF);
            fn_0ac34(5, text(16248));
            fn_0ac34(20, text(16272), rd64(regs + 0x210));
            fn_0ac34(20, text(16328), rd64(regs + 0x220));
        }
        let s = rd64(regs + 0x208);
        if s & 0x10000 != 0 {
            fn_0ac34(4, text(16384), s);
            fn_0ac34(5, text(16200), s & 0xFFFF);
            fn_0ac34(5, text(16248));
            fn_0ac34(20, text(16432), rd64(regs + 0x218));
            fn_0ac34(20, text(16488), rd64(regs + 0x228));
        }
        if let Some(b) = block() {
            for i in 0..9 {
                let w = rd64(b + 8 * i + 120);
                fn_0ac34(4, text(16544), i, w);
                for (bit, off) in [(48, 16560), (49, 16592), (50, 16624), (51, 16664), (63, 16704)] {
                    if w & (1 << bit) != 0 {
                        fn_0ac34(5, text(off));
                    }
                }
            }
        }
        fn_071d8(regs + 376);
    }
}

/// 0x2dddc: Prints the exception registers saved in `ctx` (through 0x2dc98, on the words at +0 and +8), then the word at
/// +24 of the structure `ctx`+8 points to, as the address the debug monitor was called from, and marks that structure by
/// setting its word at +8.
#[unsafe(export_name = "rb_fn_2dddc")]
#[unsafe(link_section = ".text.fn_2dddc")]
#[inline(never)]
pub unsafe extern "C" fn report_pod_caller(ctx: u64) {
    unsafe {
        fn_2dc98(rd64(ctx), rd64(ctx + 8));
        fn_680cc(FIXED_TEXTS + 6136, rd64(rd64(ctx + 8) + 24));
        wr32(rd64(ctx + 8) + 8, 1);
    }
}

/// The print routine's address, as the walkers take it in their output records.
fn print_routine() -> u64 {
    fn_680cc as usize as u64
}
/// The two tables of eight CRB flag letters, and the word that makes the spool report skip entries that are not access errors.
const CRB_LETTERS: u64 = 0xC000_0000_1FD5_3828;
const CRB_LETTERS_ALT: u64 = 0xC000_0000_1FD5_3838;
const SKIP_ACCESS_ERRORS: u64 = 0xC000_0000_1FD5_3848;

/// A printing callback taking a text and the values it names.
type Print = unsafe extern "C" fn(u64, ...);

/// 0x1ba24: Writes the CRB flag field `flags` at `out` as ten characters: two (blanks when bit 9 is set, else `E` and the
/// digit of bits 0 and 1), then for bits 9 down to 2 the letter of the table for that bit, or `-`, and a terminating zero.
#[unsafe(export_name = "rb_fn_1ba24")]
#[unsafe(link_section = ".text.fn_1ba24")]
#[inline(never)]
pub unsafe extern "C" fn format_crb_flags(out: u64, flags: u64) {
    unsafe {
        let letters = if flags & 0x200 != 0 {
            wr8(out + 8, b' ');
            wr8(out + 9, b' ');
            CRB_LETTERS_ALT
        } else {
            wr8(out + 8, b'E');
            wr8(out + 9, (flags & 3) as u8 + b'0');
            CRB_LETTERS
        };
        let bits = (flags as i32) >> 2;
        for i in 0..8 {
            wr8(out + i, if bits & (0x80 >> i) != 0 { rd8(letters + i) } else { b'-' });
        }
        wr8(out + 10, 0);
    }
}

/// 0x1bad8: Prints the CRB entry word `w` through `say`: a line with `index`, the flag letters (0x1ba24 on bits 13 to 22), the
/// request or reply text, the command's name and the WRB or RRB text, the three fields at bits 9, 6 and 3, and a line with
/// the one from 0x1b9dc, the two-bit field text and the remaining bits.
#[unsafe(export_name = "rb_fn_1bad8")]
#[unsafe(link_section = ".text.fn_1bad8")]
#[inline(never)]
pub unsafe extern "C" fn report_crb_summary(w: u64, index: u64, say: Print) {
    unsafe {
        let mut flags = MaybeUninit::<[u8; 16]>::uninit();
        let buf = flags.as_mut_ptr() as u64;
        say(text(27104), index);
        let mid = (w >> 13) & 0x3FF;
        fn_1ba24(buf, mid);
        let v = w >> 23;
        let direction = text(if v & 0x80 != 0 { 11936 } else { 11944 });
        let kind = text(if (w << 51) as i64 >= 0 { 11956 } else { 11952 });
        let name = rd64(CRB_COMMAND_NAMES + (v & 0xFF) * 8);
        say(text(27120), v & 0xFF, direction, name, kind, buf);
        say(text(27160), (w >> 9) & 7, (w >> 6) & 7, (w >> 3) & 7);
        let extra = mid & 0x200 != 0;
        if extra {
            fn_675f4(buf, text(11960), mid & 3);
        } else {
            *(buf as *mut u8) = 0;
        }
        let r = fn_1b9dc(w);
        let low = if extra { (mid & 0x18) | ((w >> 14) & 0x60) } else { 0 };
        say(text(27192), r, low | ((w >> 31) << 7), buf);
    }
}

/// 0x1bd00: Prints the error spool of processor `cpu` (bit 1 picks the second pair, bit 0 the register in the pair) of `node`
/// through `say`: a heading, then each 8-byte entry from the start of the spool's aligned region, 4096 bytes shifted by the
/// size register less one, to the write pointer, through 0x1bad8 with its index. While the skip word is set an entry whose
/// bit 12 and low three bits are clear is counted, not printed. Ends with the skipped count, when not zero, and a closing line.
#[unsafe(export_name = "rb_fn_1bd00")]
#[unsafe(link_section = ".text.fn_1bd00")]
#[inline(never)]
pub unsafe extern "C" fn report_error_spool(node: i64, cpu: u64, say: Print) {
    unsafe {
        let shifted = (node as u64) << 33;
        let upper = cpu & 2 != 0;
        let size_reg = HUB_REGS + shifted.wrapping_add(if upper { 0x20_0428 } else { 0x428 });
        let region: i32 = if rd64(size_reg) != 0 { 4096i32 << (rd64(size_reg).wrapping_sub(1) & 31) } else { 0 };
        let skipping = rd32(SKIP_ACCESS_ERRORS) != 0;
        let pointer = rd64(HUB_REGS + (shifted + 0x418 + ((cpu & 1) << 3) + if upper { 0x20_0000 } else { 0 }));
        let window = LOCAL_BASE.wrapping_add(shifted);
        let end = window | (pointer & (u64::MAX >> 24));
        let line = if skipping { text(27272) } else { NAMES + 11232 };
        say(text(27232), node as u64, (cpu as i32).wrapping_add(65) as i64 as u64, line);
        let mask = !(region.wrapping_sub(1)) as i64 as u64;
        let mut at = window | ((end & mask) & (u64::MAX >> 24));
        let (mut shown, mut skipped) = (0u64, 0u64);
        if at < end {
            loop {
                let mut print = true;
                if rd32(SKIP_ACCESS_ERRORS) != 0 {
                    let e = rd64(at);
                    print = ((e << 51) as i64) < 0 || e & 7 != 0;
                }
                if print {
                    fn_1bad8(rd64(at), shown, say);
                    shown += 1;
                } else {
                    skipped += 1;
                }
                at += 8;
                if at >= end {
                    break;
                }
            }
            if skipped != 0 {
                say(text(27304), skipped);
            }
        }
        say(text(27336));
    }
}

/// 0x17440: Hands each line of the node's message buffer (a length word at +0 of the node's block at +0x20d0000, the text from +4)
/// to `call`, as `call(ctx, line)` or, when `ctx` is zero, `call(line)`, cutting the text after each line's newline while it
/// runs. Then clears the length word and returns the local node's number.
#[unsafe(export_name = "rb_fn_17440")]
#[unsafe(link_section = ".text.fn_17440")]
#[inline(never)]
pub unsafe extern "C" fn drain_log(call: Print, ctx: u64) -> u64 {
    unsafe {
        let block = |node: u64| (LOCAL_BASE | 0x20D_0000) | (node << 33);
        let mut at = block(fn_6b5d0()) + 4;
        let mut ch = rd8(at) as u64;
        loop {
            if ch == 0 {
                break;
            }
            let line = at;
            let first = fn_6b5d0();
            let second = fn_6b5d0();
            // A plain load: a volatile one adds a sign-extension that no longer fits SGI's size.
            let end = (crate::hw::sgi_get(block(first) as *mut i32) as i64 as u64).wrapping_add(block(second)).wrapping_add(4);
            if line >= end {
                break;
            }
            loop {
                ch = rd8(at) as u64;
                if ch == 0 {
                    break;
                }
                at += 1;
                if ch == 10 {
                    ch = rd8(at) as u64;
                    break;
                }
            }
            wr8(at, 0);
            call(if ctx != 0 { ctx } else { line }, line);
            wr8(at, ch as u8);
        }
        let node = fn_6b5d0();
        wr32(block(node), 0);
        node
    }
}

/// 0x11c08: Reports each node of the local node's transfer table (the halfwords at +128 of the table the pointer at +0x20d0
/// names, up to the first -1, when it holds the tag XFER and a second entry) through 0x1207c with `out`; else the local node and
/// each configuration record of kind 1 with a node at +34 other than the local one and its byte at +8 equal to the byte at +40
/// of the block. 0x119cc's walk without the announcement, the tail and the record flag test.
#[unsafe(export_name = "rb_fn_11c08")]
#[unsafe(link_section = ".text.fn_11c08")]
#[inline(never)]
pub unsafe extern "C" fn walk_error_nodes_quiet(out: u64) {
    unsafe {
        let table = rd64(((fn_6b5d0() << 33).wrapping_add(LOCAL_BASE) | 0x2000) + 0xD0);
        let base = keep(LOCAL_BASE | 0x200_0000);
        let config = || (fn_6b5d0() << 33) | base;
        if table != 0 && word(table) == 0x5846_4552 && half(table + 130) != u64::MAX {
            let end = table + 256;
            let mut p = table;
            loop {
                let n = half(p + 128);
                if n == u64::MAX {
                    break;
                }
                fn_1207c(n, out);
                p += 2;
                if p == end {
                    break;
                }
            }
        } else {
            fn_1207c(fn_6b5d0(), out);
            if word(config()) == 0x5043_4647 {
                let want = rd8(config() + 40) as i8 as i64 as u64;
                let mut off = 0u64;
                while (off as i64) < (word(config() + 8) as i64) << 10 {
                    let e = config() + off + 32;
                    off += 1024;
                    if rd8(e) != 1 || half(e + 2) == u64::MAX {
                        continue;
                    }
                    let local = fn_6b5d0();
                    let node = half(e + 2);
                    if local == node || want != rd8(e + 8) as u64 {
                        continue;
                    }
                    fn_1207c(node, out);
                }
            }
        }
    }
}

/// 0x12284: The forced error dump command, on the one word 0x3d28c pops: 2 dumps every node (0x11e0c, 0x11dc8), 1 the
/// local node after checking its configuration block's tag, else says the option is invalid. Then, when the word the
/// command's flag pointer at +8 names is zero, tests, zeroes and initializes the PROM's memory in cache mode (0x353e8, 0x65204,
/// 0x35240) and reports the change. Ends with the FRU analysis (0x43d1c, or 0x43d44 for one node).
#[unsafe(export_name = "rb_fn_12284")]
#[unsafe(link_section = ".text.fn_12284")]
#[inline(never)]
pub unsafe extern "C" fn force_error_dump(cmd: u64) {
    unsafe {
        let mode = fn_3d28c(cmd);
        if mode == 2 {
            fn_11e0c();
            fn_11dc8(FIXED_TEXTS + 11888, FIXED_TEXTS + 11936);
            if rd32(rd64(cmd + 8)) == 0 {
                reset_memory_cache_mode(210);
            }
            fn_43d1c(print_routine());
        } else if mode == 1 {
            let node = fn_6b5d0() as i16 as i64 as u64;
            let window = (node << 33).wrapping_add(LOCAL_BASE);
            let config = window | (rd64((window | 0x2000) + 72) & (u64::MAX >> 24));
            if rd64(config) != 0xBEED_BABE {
                fn_680cc(FIXED_TEXTS + 13232);
                return;
            }
            let mut rec = MaybeUninit::<[u64; 2]>::uninit();
            let r = rec.as_mut_ptr() as *mut u64;
            r.sgi_wr(print_routine());
            (r.add(1) as *mut u32).sgi_wr(0);
            (r.add(1) as *mut u32).add(1).sgi_wr(5);
            fn_18250();
            fn_680cc(FIXED_TEXTS + 11888);
            fn_1207c(node, r as u64);
            fn_11e50(node, r as u64);
            fn_680cc(FIXED_TEXTS + 11936);
            if rd32(rd64(cmd + 8)) == 0 {
                reset_memory_cache_mode(209);
            }
            fn_43d44(node, print_routine());
        } else {
            fn_680cc(FIXED_TEXTS + 13296);
        }
    }
}

/// The memory test, zero and initialize of the `cac` mode, then the report that the mode changed; `line` is the report's
/// source line number.
#[inline(always)]
unsafe fn reset_memory_cache_mode(line: u64) {
    unsafe {
        let mode = || {
            let first = fn_03a20();
            let second = fn_03a20();
            ((first >> 49) & 1) | (((second >> 48) & 1) << 1)
        };
        fn_353e8(mode());
        fn_65204(mode());
        fn_35240(mode());
        fn_05608(2, line, FIXED_TEXTS + 13272);
    }
}

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        core::arch::asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// The table of pointers to the names of the PCI-X error register's bits (bits 8 to 44 are used).
const PCIX_BIT_NAMES: u64 = 0xC000_0000_1FD5_30F8;
/// The table of 32 pointers to the names of the exception codes.
const EXCEPTION_NAMES: u64 = 0xC000_0000_1FD2_C090;

/// A text of the name pool, formed as `text` forms one of the other pool's.
#[inline(always)]
fn name_text(off: u64) -> u64 {
    let base: u64;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) NAMES => base, options(pure, nomem, nostack, preserves_flags)) };
    base + off
}

unsafe extern "C" {
    fn fn_2dbb8(out: u64, byte: u64);
    fn fn_2dbec(ctx: u64) -> u64;
    fn fn_31264(cause: u64, out: u64);
    fn fn_675a0(s: u64) -> u64;
    fn fn_675c8(dst: u64, src: u64) -> u64;
}

/// 0x1755c: Reports the PCI-X error words of `regs` (the set at +144 when bit 0 of the word at +12 of `cfg` is set, else +8):
/// the status at +40 (silent unless a bit in 8 to 30 or 32 to 63 is set), then each set bit from 8 to 31, or 44 when the word
/// at +48 is set, with its name and the words it owns.
#[unsafe(export_name = "rb_fn_1755c")]
#[unsafe(link_section = ".text.fn_1755c")]
#[inline(never)]
pub unsafe extern "C" fn report_pcix_errors(regs: u64, cfg: u64) {
    unsafe {
        let b = if rd32(cfg + 12) & 1 != 0 { regs + 144 } else { regs + 8 };
        if rd64(b + 40) & 0xFFFF_FFFF_7FFF_FF00 == 0 {
            return;
        }
        let limit = if rd32(b + 48) == 0 { 32 } else { 45 };
        fn_0ac34(3, text(18576));
        let status = rd64(b + 40);
        if status == 0 {
            return;
        }
        fn_0ac34(4, text(18600), status);
        fn_0ac34(5, text(18640), status & 0xFF);
        let word = |off: u64| lw(b + off);
        let dword = |off: u64| rd64(b + off);
        let line = |t: u64, v: u64| fn_0ac34(20, text(t), v);
        let wide = || {
            line(18912, dword(112));
            line(18952, dword(120));
            line(18992, dword(128));
        };
        for i in 8..limit {
            if status & (1 << i) == 0 {
                continue;
            }
            fn_0ac34(5, text(11808), rd64(PCIX_BIT_NAMES + 8 * i));
            let tail = || {
                line(19064, word(8));
                line(19336, word(0));
                line(19384, word(4));
            };
            let flagged = word(48) != 0;
            match i {
                8 | 10..=15 => {
                    line(19528, word(28));
                    line(19568, word(32));
                }
                9 => {
                    line(19240, word(16));
                    line(19288, word(20));
                }
                16 => {
                    if !flagged {
                        line(19480, word(24));
                    }
                }
                22 => {
                    if flagged {
                        line(19432, dword(64));
                    }
                }
                23 => {
                    if !flagged {
                        tail();
                    } else {
                        line(19192, word(12));
                        line(19432, dword(64));
                    }
                }
                24 | 25 | 27 => tail(),
                26 | 28 => {
                    if flagged {
                        line(19192, word(12));
                    }
                    if flagged && word(52) != 0 {
                        line(19112, dword(80));
                        line(18776, dword(88));
                    } else {
                        line(19240, word(16));
                        line(19288, word(20));
                    }
                }
                29 => {
                    line(19064, word(8));
                    if flagged && word(52) != 0 {
                        line(19112, dword(80));
                        line(19152, dword(88));
                    }
                }
                30 => line(19024, word(24)),
                32..=38 | 42 => wide(),
                39 => {
                    line(18728, dword(80));
                    line(18776, dword(88));
                }
                40 => line(18704, word(56)),
                41 => line(18664, dword(72)),
                43 | 44 => {
                    line(18824, dword(96));
                    line(18864, dword(104));
                    wide();
                }
                _ => {}
            }
        }
    }
}

/// 0x2dc98: Prints the exception registers of the context `ctx`, the Cause with its text from 0x31264, for a Cause code of 4,
/// 5 or 7 the address 0x2dbec finds, if any, and the text 0x2dbb8 makes of the word at +4 of `who`.
#[unsafe(export_name = "rb_fn_2dc98")]
#[unsafe(link_section = ".text.fn_2dc98")]
#[inline(never)]
pub unsafe extern "C" fn print_exception_registers(ctx: u64, who: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 80]>::uninit();
        let out = buf.as_mut_ptr() as u64;
        fn_680cc(name_text(10800), rd64(ctx + 272));
        fn_680cc(name_text(10824), rd64(ctx + 288));
        fn_680cc(name_text(10848), rd64(ctx + 296));
        fn_680cc(name_text(10864), rd64(ctx + 256));
        fn_680cc(name_text(10880), rd64(ctx + 280));
        fn_680cc(name_text(10904), rd64(ctx + 248));
        fn_680cc(name_text(10928), rd64(ctx + 232));
        fn_680cc(name_text(10944), rd64(ctx + 32));
        fn_31264(rd64(ctx + 264), out);
        fn_680cc(name_text(10960), rd64(ctx + 264), out);
        let code = (rd64(ctx + 264) >> 2) & 0x1F;
        if code == 4 || code == 5 || code == 7 {
            let addr = fn_2dbec(ctx);
            if addr != 0 {
                fn_680cc(name_text(10984), addr);
            }
        }
        fn_2dbb8(out, lw(who + 4));
        fn_680cc(name_text(11000), lw(who + 4), out);
    }
}

/// 0x31264: Writes the Cause register `cause` as text at `out`: a text for bit 31, one with bits 29 and 28 when either is set,
/// a fixed text, bits 15 down to 8 as `8` to `1` or `-`, and the name of a non-zero exception code (bits 2 to 6).
#[unsafe(export_name = "rb_fn_31264")]
#[unsafe(link_section = ".text.fn_31264")]
#[inline(never)]
pub unsafe extern "C" fn format_cause_bits(cause: u64, out: u64) {
    unsafe {
        let mut p = out;
        if cause & 0x8000_0000 != 0 {
            fn_675f4(p, name_text(10768));
            p += fn_675a0(p);
        }
        if cause & 0x3000_0000 != 0 {
            fn_675f4(p, name_text(10776), (cause >> 28) & 3);
            p += fn_675a0(p);
        }
        fn_675c8(p, name_text(10784));
        let end = p + fn_675a0(p);
        let pending = cause >> 8;
        for k in 0..8u64 {
            wr8(end + k, if pending & (0x80 >> k) != 0 { b'8' - k as u8 } else { b'-' });
        }
        wr8(end + 8, 0);
        let code = (cause >> 2) & 0x1F;
        if code != 0 {
            fn_675f4(end + 8, name_text(10792), rd64(EXCEPTION_NAMES + code * 8));
            fn_675a0(end + 8);
        }
    }
}

/// The divide instruction on the low words of `a` and `b`: the compiler would use a multiply and sign-extend the operand.
#[inline(always)]
fn quotient(a: u64, b: u64) -> i32 {
    let q: i32;
    unsafe { core::arch::asm!("div $zero, {a}, {b}", "mflo {q}", a = in(reg) a, b = in(reg) b, q = out(reg) q, options(pure, nomem, nostack)) };
    q
}

#[inline(always)]
fn remainder(a: u64, b: u64) -> i32 {
    let r: i32;
    unsafe { core::arch::asm!("div $zero, {a}, {b}", "mfhi {r}", a = in(reg) a, b = in(reg) b, r = out(reg) r, options(pure, nomem, nostack)) };
    r
}

#[inline(always)]
fn quotient_remainder(a: u64, b: u64) -> (i32, i32) {
    let (q, r): (i32, i32);
    unsafe {
        core::arch::asm!("div $zero, {a}, {b}", "mflo {q}", "mfhi {r}", a = in(reg) a, b = in(reg) b, q = out(reg) q, r = out(reg) r,
            options(pure, nomem, nostack));
    }
    (q, r)
}

/// 0x41b7c: Writes at `out` the text a global table pointer gives, then `code` as three decimal digits (the hundreds digit is
/// not reduced) and a zero; for the codes 0xfd and 0xf1 only the zero.
#[unsafe(export_name = "rb_fn_41b7c")]
#[unsafe(link_section = ".text.fn_41b7c")]
#[inline(never)]
pub unsafe extern "C" fn format_diagnostic_code(code: u64, out: u64) {
    unsafe {
        if code == 0xFD || code == 0xF1 {
            wr8(out, 0);
            return;
        }
        let mut src = g!(-29056) + 12672;
        let mut p = out;
        loop {
            let c = rd8(src);
            if c == 0 {
                break;
            }
            wr8(p, c);
            src += 1;
            p += 1;
        }
        let (tens, ones) = quotient_remainder(code, 10);
        wr8(p + 3, 0);
        wr8(p, (quotient(code, 100) + 48) as u8);
        wr8(p + 2, (ones + 48) as u8);
        wr8(p + 1, (remainder(tens as u64, 10) + 48) as u8);
    }
}

unsafe extern "C" {
    fn fn_313dc(node: u64, out: u64);
    fn fn_439b8(node: u64, out: u64) -> u64;
    fn fn_55180(node: u64, bank_x2: u64, dimm: u64, data_diff: u64, ecc_diff: u64, check_diff: u64);
    fn fn_55940(out: u64, fmt: u64, ...) -> i64;
    fn fn_55b34(node: u64, out: u64);
}

/// `word` for a record in ordinary memory: read without `volatile`, the compiler folds the sign extension into the load.
#[inline(always)]
unsafe fn record_word(a: u64) -> u64 {
    unsafe { crate::hw::sgi_get(a as *mut i32) as i64 as u64 }
}

/// 0x30df8: Reports the errors of the node whose address is `addr` (bits 33 to 39): when the node has any error flag set it
/// prints the address, then the memory ECC report and the gathered node words, and returns -1; else returns 0.
#[unsafe(export_name = "rb_fn_30df8")]
#[unsafe(link_section = ".text.fn_30df8")]
#[inline(never)]
pub unsafe extern "C" fn report_errors(addr: u64) -> i64 {
    unsafe {
        let node = ((addr >> 33) & 0x7F) as i16 as i64 as u64;
        if fn_439b8(node, 0) == 0 {
            return 0;
        }
        fn_680cc(FIXED_TEXTS + 19400, addr);
        fn_313dc(node, 0);
        fn_55b34(node, 0);
        -1
    }
}

/// 0x5539c: Prints the main memory error record `rec` through the paged printer `printer`: its fields, and the xor of its
/// two sets of words as hex text with the zeros shown as dots. Unless the printer fails it then prints the DIMM location.
/// Returns the printer's result.
#[unsafe(export_name = "rb_fn_5539c")]
#[unsafe(link_section = ".text.fn_5539c")]
#[inline(never)]
pub unsafe extern "C" fn report_main_memory_error(printer: u64, rec: u64) -> i64 {
    unsafe {
        let mut f = MaybeUninit::<Frame>::uninit();
        let f = f.as_mut_ptr();
        let b = (*f).buf.as_mut_ptr();
        let keep = (*f).keep.as_mut_ptr();
        let diff_a = rd64(rec + 40) ^ rd64(rec + 64);
        let diff_b = rd64(rec + 48) ^ rd64(rec + 72);
        let diff_c = (rd16(rec + 56) ^ rd16(rec + 80)) as u64 & 0xFFFF;
        keep.sgi_write(diff_a);
        keep.add(1).sgi_write(diff_c);
        keep.add(3).sgi_write(diff_b);
        fn_675f4(b as u64, g!(-28944i32) + 20576, diff_a, diff_b, diff_c);
        let mut p = frame_buf(b);
        let mut c = *p;
        while c != 0 {
            if c == b'0' {
                *p = b'.';
            }
            p = p.add(1);
            c = *p;
        }
        let node = rd16(rec) as i16 as i64 as u64;
        let bank = (record_word(rec + 4) as u32).wrapping_mul(2) as i32 as i64 as u64;
        keep.add(2).sgi_write(bank);
        let at = rd64(g!(-32016i32).wrapping_add(node << 33).wrapping_sub(0x7ff8)) >> 43;
        let r = fn_55940(
            printer, g!(-28944i32) + 20600, rd64(rec + 32), at as i16 as i64 as u64, bank, bank.wrapping_add(1) as i32 as i64 as u64,
            record_word(rec + 8), rd64(rec + 24), c64!(rd64(rec + 16)), c64!(rd64(rec + 40)), c64!(rd64(rec + 48)), c64!(rd16(rec + 56) as u64), c64!(rd64(rec + 64)),
            c64!(rd64(rec + 72)), c64!(rd16(rec + 80) as u64), c64!(frame_buf(b) as u64));
        if r >= 0 {
            fn_55180(rd16(rec) as i16 as i64 as u64, keep.add(2).sgi_read(), record_word(rec + 8), keep.sgi_read(), keep.add(3).sgi_read(), keep.add(1).sgi_read());
        }
        r
    }
}

/// The address of the report's string buffer after its first use, formed from `sp` so it does not take a saved register. The
/// offset is `Frame::buf`'s above the outgoing arguments, which the disassembly checks.
#[inline(always)]
fn frame_buf(_buf: *mut u8) -> *mut u8 {
    // The little-endian build's frame need not put the buffer at `$sp + 64`.
    #[cfg(target_endian = "little")]
    return _buf;
    #[cfg(target_endian = "big")]
    {
        let p: *mut u8;
        unsafe { core::arch::asm!("daddiu {0}, $sp, 64", out(reg) p, options(nomem, nostack, preserves_flags)) };
        p
    }
}

/// The report's string buffer and the four words it keeps across its calls, in SGI's stack order.
#[repr(C)]
struct Frame {
    buf: [u8; 48],
    keep: [u64; 4],
    pad: u64,
}

/// The tables of pointers to the names of a memory error source code and of a directory state.
const MEM_ERROR_NAMES: u64 = 0xC000_0000_1FD5_2CB0;
const DIR_STATE_NAMES: u64 = 0xC000_0000_1FD5_2C10;

/// 0x8ca0: Decodes the memory error registers of the block `rec`: the directory error word at +8, the memory error word at
/// +24, the protocol error word at +40 (valid in bit 63) and the two miscellaneous words at +56 and +64, which are
/// reported when any of their top 16 bits is set. Each prints a heading with its raw value, then one line per field.
#[unsafe(export_name = "rb_fn_08ca0")]
#[unsafe(link_section = ".text.fn_08ca0")]
#[inline(never)]
pub unsafe extern "C" fn report_memory_error_register(rec: u64) {
    unsafe {
        let d = rd64(rec + 8);
        // The error kind is the highest of bits 63, 62, 61 and 60 that is set.
        let kind = if (d as i64) < 0 {
            4
        } else if ((d << 1) as i64) < 0 {
            3
        } else if ((d << 2) as i64) < 0 {
            2
        } else if ((d << 3) as i64) < 0 {
            1
        } else {
            0
        };
        if kind != 0 {
            fn_0ac34(4, text(13472), d);
            let index = (d >> 3) & 0x3FFF_FFFF;
            fn_0ac34(5, text(13512), index, index << 3);
            if kind == 4 || kind == 2 {
                fn_0ac34(5, text(13576), (d >> 40) & 0x7F);
            }
            if kind == 3 || kind == 1 {
                fn_0ac34(5, text(13616), (d >> 48) & 0xF);
                fn_0ac34(5, text(13656), (d >> 52) & 7);
            }
            for (bit, off) in [(60, 13696), (61, 13744), (62, 13784), (63, 13832)] {
                if d & (1 << bit) != 0 && d & (1 << (bit - 4)) != 0 {
                    fn_0ac34(5, text(off));
                }
            }
            for (bit, off) in [(60, 13872), (61, 13912), (62, 13944), (63, 13992)] {
                if d & (1 << bit) != 0 {
                    fn_0ac34(5, text(off));
                }
            }
        }
        let m = rd64(rec + 24);
        let read_unc = (m >> 60) & 3;
        let write_unc = (m >> 56) & 3;
        let read_corr = (m >> 52) & 3;
        if read_unc != 0 || write_unc != 0 || read_corr != 0 {
            fn_0ac34(4, text(14032), m);
            let index = (m >> 3) & 0x3FFF_FFFF;
            fn_0ac34(5, text(14072), index, index << 3);
            fn_0ac34(5, text(14120), (m >> 40) & 0xFF);
            if read_corr != 0 {
                fn_0ac34(5, text(14160), rd64(MEM_ERROR_NAMES + 8 * read_corr));
            }
            if write_unc != 0 {
                fn_0ac34(5, text(14208), rd64(MEM_ERROR_NAMES + 8 * write_unc));
            }
            if read_unc != 0 {
                fn_0ac34(5, text(14256), rd64(MEM_ERROR_NAMES + 8 * read_unc));
            }
            if (m as i64) < 0 {
                fn_0ac34(5, text(14304));
            }
        }
        let p = rd64(rec + 40);
        if (p as i64) < 0 {
            fn_0ac34(4, text(14360), p);
            if p & 1 != 0 {
                fn_0ac34(5, text(14408));
            }
            fn_0ac34(5, text(if p & 2 != 0 { 14448 } else { 14488 }));
            let index = (p >> 3) & 0x3FFF_FFFF;
            fn_0ac34(5, text(14528), index, index << 3);
            fn_0ac34(5, text(14576), (p >> 34) & 7);
            let format = (p >> 37) & 3;
            fn_0ac34(5, text(14632), format);
            let state = (p >> 39) & 7;
            let name = if format == 1 { state } else if format == 0 { 1 } else { 2 };
            fn_0ac34(5, text(14664), state, rd64(DIR_STATE_NAMES + 8 * name));
            if p & (1 << 42) != 0 {
                fn_0ac34(5, text(14704), (p >> 42) & 1);
            }
            fn_0ac34(5, text(14736), (p >> 43) & 1);
            fn_0ac34(5, text(14776), (p >> 44) & 0xFF);
            fn_0ac34(5, text(14808), (p >> 55) & 0xFF, rd64(NI_SOURCE_NAMES + 8 * ((p >> 52) & 7)));
            fn_0ac34(5, text(14856));
        }
        let a = rd64(rec + 56);
        if a >> 48 != 0 {
            fn_0ac34(4, text(14888), a);
            fn_0ac34(5, text(14928), a & 0x7F);
            fn_0ac34(5, text(14976), (a >> 11) & 0xFF, rd64(NI_SOURCE_NAMES + 8 * ((a >> 8) & 7)));
            fn_0ac34(5, text(15024), (a >> 20) & 0x7FF);
            fn_0ac34(5, text(15072), (a >> 32) & 3);
            fn_0ac34(5, text(15120), (a >> 36) & 1);
            fn_07474(a);
        }
        let b = rd64(rec + 64);
        if b >> 48 != 0 {
            fn_0ac34(4, text(15152), b);
            let address = (b >> 3) & (u64::MAX >> 26);
            fn_0ac34(5, text(15192), address, address << 3);
            fn_07474(b);
        }
    }
}

/// 0x28050: Prints the CRB table of `node` through `say`: a heading and seven title lines, then four lines for each of the 15
/// entries at +0x400 of the node's hub registers. Four short names taken from an entry's second word (its request kind, a name
/// that kind selects, a code and a part), copied or formatted into one buffer, are printed with its fields.
#[unsafe(export_name = "rb_fn_28050")]
#[unsafe(link_section = ".text.fn_28050")]
#[inline(never)]
pub unsafe extern "C" fn dump_crb_table(node: u64, say: Print) {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let sources = [text(27360), text(27364), text(27368), FIXED_TEXTS + 17040];
        say(text(27376), node);
        for off in [27392, 27528, 27664, 27800, 27936, 28072, 28208] {
            say(text(off));
        }
        let regs = (node << 33).wrapping_add(g!(-32432i32));
        for i in 0..15u64 {
            let e = regs + 32 * i;
            let (w0, w1, w2, w3) = (rd64(e + 0x400), rd64(e + 0x408), rd64(e + 0x410), rd64(e + 0x418));
            let v = w1 >> 33;
            let low = v & 0xFF;
            // A name written to `dst`: the text at `off`, or when `off` is zero the value formatted with `fmt`.
            let put = |dst: u64, off: u64, fmt: u64, a: u64, b2: u64, c: u64| {
                if off != 0 {
                    fn_675c8(dst, text(off));
                } else {
                    fn_675f4(dst, text(fmt), a, b2, c);
                }
            };
            let kind = (w1 >> 41) & 3;
            let kind_name = if kind == 0 {
                28344
            } else if kind == 1 {
                28432
            } else if kind == 2 {
                28496
            } else {
                28520
            };
            put(b, kind_name, 0, 0, 0, 0);
            let name = if kind == 0 {
                match v & 0xAF {
                    0 => 28352,
                    2 => 28368,
                    6 => 28384,
                    8 => 28392,
                    32 => 28360,
                    34 => 28376,
                    128 => 28400,
                    130 => 28408,
                    _ => 0,
                }
            } else if kind == 1 {
                // A single bit up to 64 names itself: the text after the first is 8 bytes on per bit.
                if low != 0 && low & (low - 1) == 0 && low <= 64 {
                    let bit = u64::from(low & 0xAA != 0) + 2 * u64::from(low & 0xCC != 0) + 4 * u64::from(low & 0xF0 != 0);
                    28440 + 8 * bit
                } else {
                    0
                }
            } else if kind == 3 {
                if low == 0 {
                    28524
                } else if low & (low - 1) == 0 && low <= 8 {
                    28528 + 8 * (u64::from(low & 0xA != 0) + 2 * u64::from(low & 0xC != 0))
                } else {
                    0
                }
            } else {
                0
            };
            if kind == 2 {
                let direction = text(if v & 0x80 != 0 { 11936 } else { 11944 });
                fn_675f4(b + 8, text(28504), low, direction, rd64(CRB_COMMAND_NAMES + 8 * low));
            } else {
                put(b + 8, name, 28416, low, 0, 0);
            }
            let code = (w1 >> 25) & 0x1F;
            let code_name = if code < 2 {
                28560 + 8 * code
            } else if (3..=10).contains(&code) {
                28552 + 8 * code
            } else {
                0
            };
            put(b + 16, code_name, 28640, code, 0, 0);
            let part = (w1 >> 30) & 7;
            let part_name = if part < 4 {
                28648 + 8 * part
            } else if part == 5 {
                28680
            } else {
                0
            };
            put(b + 22, part_name, 28688, part, 0, 0);
            say(
                text(28696), i, (w0 >> 57) & 1, (w0 >> 56) & 1, (w0 >> 55) & 1, (w0 >> 52) & 7, (w0 >> 51) & 1, (w0 >> 50) & 1,
                c64!((w0 >> 49) & 1), c64!((w0 >> 45) & 0xF), c64!((w0 >> 40) & 0x1F), c64!(((w0 >> 2) & (u64::MAX >> 26)) << 3), c64!((w0 >> 1) & 1), c64!(w0 & 1));
            say(
                text(28752), (w1 >> 58) & 1, (w1 >> 57) & 1, sources[((w1 >> 55) & 3) as usize], (w1 >> 44) & 0x7FF, (w1 >> 43) & 1,
                b, b + 8, c64!(b + 22), c64!(b + 16));
            say(text(28784), (w1 >> 7) & 0x7FF, (w1 >> 6) & 1, (w1 >> 5) & 1, (w1 >> 4) & 1, (w1 >> 3) & 1, (w1 >> 2) & 1, (w1 >> 1) & 1, c64!(w1 & 1));
            say(
                text(28816), (w2 >> 53) & 0xF, (w2 >> 49) & 0xF, (w2 >> 48) & 1, (w2 >> 14) & (u64::MAX >> 30), (w2 >> 3) & 0x7FF,
                (w2 >> 2) & 1, (w2 >> 1) & 1, c64!(w2 & 1), c64!((w3 >> 24) & 1), c64!((w3 >> 25) & 1), c64!((w3 >> 8) & 0x7FFF), c64!(w3 & 0xFF));
        }
    }
}

/// A text of the fixed-text pool, formed as `text` forms one of the other pool's.
#[inline(always)]
fn fixed_text(off: u64) -> u64 {
    let base: u64;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) FIXED_TEXTS => base, options(pure, nomem, nostack, preserves_flags)) };
    base + off
}

/// The pair of pointers to the words a flagged error prints after its title (the first when the bit is clear).
const ECC_WORDS: u64 = 0xC000_0000_1FD4_0508;
/// The hub register that says whether the running node's memory is the paired kind.
const MEMORY_MODE: u64 = 0x9200_0000_017C_0000;

unsafe extern "C" {
    fn fn_0fe70(out: u64, kind: u64, code: u64) -> u64;
    fn fn_1013c(out: u64, addr: u64);
    fn fn_101b0(out: u64, addr: u64, flags: u64);
    fn fn_3ab28(out: u64, addr: u64, n: u64);
}

/// 0x313dc: Prints the directory and memory ECC errors the hub of node `node` holds, or those of the record `rec` (the words
/// at +8, +24, +40, +56 and +64) when it is not 0: one block of lines per error in the directory word, the memory word, the
/// protocol word and the message words. Returns how many blocks it printed.
#[unsafe(export_name = "rb_fn_313dc")]
#[unsafe(link_section = ".text.fn_313dc")]
#[inline(never)]
pub unsafe extern "C" fn report_memory_ecc_errors(node: u64, rec: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 4]>::uninit();
        let buf = buf.as_mut_ptr() as u64;
        let paired = rd64(MEMORY_MODE) & 1 != 0;
        let window = 0x9200_0000_0000_0000u64.wrapping_add(node << 33);
        let word = |hub: u64, at: u64| if rec == 0 { rd64(window + hub) } else { rd64(rec + at) };
        let mut count = 0;

        let dir = word(0x1FC_0010, 8);
        if dir >> 60 != 0 {
            let addr = ((dir >> 3) & 0x3FFF_FFFF) << 3;
            let protection_only = dir >> 62 == 1;
            let (title, bit) = if dir >> 63 != 0 {
                (14424, 59)
            } else if protection_only {
                (14544, 58)
            } else if (dir >> 61) & 1 != 0 {
                (14632, 57)
            } else {
                (14672, 56)
            };
            fn_680cc(fixed_text(title), rd64(ECC_WORDS + 8 * ((dir >> bit) & 1)));
            fn_680cc(fixed_text(14464), addr);
            if protection_only {
                fn_680cc(fixed_text(14600), (dir >> 48) & 0xF);
            } else {
                let syndrome = fn_0fe70(buf, if paired { 2 } else { 1 }, (dir >> 40) & 0x7F);
                fn_680cc(fixed_text(14496), buf);
                if paired {
                    fn_101b0(buf, (addr & 0x3FFF_FFF0) << 3, syndrome);
                } else {
                    fn_1013c(buf, (addr & 0x3FFF_FFF0) << 3);
                }
                fn_680cc(fixed_text(14520), buf);
            }
            count = 1;
        }

        let mem = word(0x1FE_0010, 24);
        if (mem >> 60) & 3 != 0 || (mem >> 56) & 3 != 0 || (mem >> 52) & 3 != 0 {
            let (title, bit) = if (mem >> 60) & 3 != 0 {
                (14728, 61)
            } else if (mem >> 56) & 3 != 0 {
                (14800, 57)
            } else {
                (14840, 53)
            };
            fn_680cc(fixed_text(title), rd64(ECC_WORDS + 8 * ((mem >> bit) & 1)));
            let addr = ((mem >> 3) & 0x3FFF_FFFF) << 3;
            fn_680cc(fixed_text(14768), addr);
            let syndrome = fn_0fe70(buf, 0, (mem >> 40) & 0xFF);
            fn_680cc(fixed_text(14496), buf);
            fn_3ab28(buf, addr, syndrome);
            fn_680cc(fixed_text(14520), buf);
            count += 1;
        }

        let proto = word(0x1FC_0020, 40);
        if proto >> 63 != 0 {
            fn_680cc(fixed_text(14880), rd64(ECC_WORDS + 8 * (proto & 1)));
            fn_680cc(fixed_text(14912), proto);
            fn_680cc(fixed_text(14952), (proto >> 52) & 0x7FF);
            fn_680cc(fixed_text(14992), (proto >> 44) & 0xFF);
            fn_680cc(fixed_text(15032), (proto >> 43) & 1);
            fn_680cc(fixed_text(15072), (proto >> 42) & 1);
            fn_680cc(fixed_text(15112), (proto >> 39) & 7);
            fn_680cc(fixed_text(15152), (proto >> 37) & 3);
            fn_680cc(fixed_text(15192), (proto >> 34) & 7);
            fn_680cc(fixed_text(15232), ((proto >> 3) & 0x3FFF_FFFF) << 3);
            fn_680cc(fixed_text(15272), (proto >> 1) & 1);
            count += 1;
        }

        let misc0 = word(0x1F8_0040, 56);
        let misc1 = word(0x1F8_0048, 64);
        let mut seen = misc0 >> 62 != 0;
        if seen {
            fn_680cc(fixed_text(15312), rd64(ECC_WORDS + 8 * (misc0 >> 63)));
            count += 1;
        }
        let kinds: [(u64, u32); 5] = [(15376, 60), (15432, 58), (15472, 56), (15512, 54), (15576, 52)];
        for (title, lo) in kinds {
            if (misc0 >> lo) & 3 != 0 {
                fn_680cc(fixed_text(title), rd64(ECC_WORDS + 8 * ((misc0 >> (lo + 1)) & 1)));
                count += 1;
                seen = true;
            }
        }
        if (misc0 >> 48) & 0xF != 0 {
            fn_680cc(fixed_text(15640));
            count += 1;
            seen = true;
        }
        if seen {
            fn_680cc(fixed_text(15696), misc0);
            fn_680cc(fixed_text(15736), (misc0 >> 36) & 1);
            fn_680cc(fixed_text(15776), (misc0 >> 32) & 3);
            fn_680cc(fixed_text(15816), (misc0 >> 20) & 0x7FF);
            fn_680cc(fixed_text(15856), (misc0 >> 8) & 0x7FF);
            fn_680cc(fixed_text(15896), misc0 & 0x7F);
            fn_680cc(fixed_text(15936), misc1);
            fn_680cc(fixed_text(15976), ((misc1 >> 3) & 0x3F_FFFF_FFFF) << 3);
        }
        count
    }
}

unsafe extern "C" {
    fn fn_18c8c(addr: u64, buf: u64, omit_zero: u64) -> u64;
    fn fn_6b8c0(buf: u64) -> u64;
    fn fn_18c84(addr: u64) -> u64;
    fn fn_18b90(value: u64, group: u64, count: u64, list: u64) -> u64;
    fn fn_18b58(index: u64) -> u64;
    fn fn_18b20(index: u64) -> u64;
    fn fn_18c28(word: u64);
    fn fn_3d2d4(ch: u64);
    fn fn_18d5c(addr: u64, regs: u64, quiet: u64) -> u64;
}

/// The mnemonic tables of the disassembler: 64-bit pointers to texts, by opcode, SPECIAL function, REGIMM rt, COP1 function,
/// branch condition, COP0 function (two tables), COP1X function, COP1 format and cache selector.
const OP_NAMES: u64 = 0xC000_0000_1FD3_8A98;
const SPECIAL_NAMES: u64 = 0xC000_0000_1FD3_8C98;
const REGIMM_NAMES: u64 = 0xC000_0000_1FD3_8E98;
const COP1_NAMES: u64 = 0xC000_0000_1FD3_8F98;
const BRANCH_NAMES: u64 = 0xC000_0000_1FD3_9198;
const COP0_NAMES: u64 = 0xC000_0000_1FD3_9298;
const COP0_TLB_NAMES: u64 = 0xC000_0000_1FD3_9498;
const COP1X_NAMES: u64 = 0xC000_0000_1FD3_9798;
const FORMAT_NAMES: u64 = 0xC000_0000_1FD3_9998;
const CACHE_NAMES: u64 = 0xC000_0000_1FD3_9D18;

/// A text of the pool by its flash address; the base goes through an empty asm block so each text costs one `daddiu`.
#[inline(always)]
fn pool(addr: u64) -> u64 {
    let base: u64;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) 0xC000_0000_1FC6_EFA8u64 => base, options(pure, nomem, nostack, preserves_flags)) };
    base + (addr - 0x1FC6_EFA8)
}

/// 0x18d5c: `(addr, regs, quiet)`: prints the MIPS instruction at `addr`: symbol or address, the word unless `quiet`, mnemonic
/// and operands (`regs` adds the registers' values), then a jump or branch's delay slot by calling itself. Returns 4, or 8 with
/// the delay slot; a faulting read prints "inaccessible" and returns 4.
#[unsafe(export_name = "rb_fn_18d5c")]
#[unsafe(link_section = ".text.fn_18d5c")]
#[inline(never)]
pub unsafe extern "C" fn disassemble_instruction(addr: u64, regs: u64, quiet: u64) -> u64 {
    unsafe {
        let mut count = MaybeUninit::<u32>::uninit();
        let mut names = MaybeUninit::<[u64; 3]>::uninit();
        let mut sym_buf = MaybeUninit::<[u64; 10]>::uninit();
        let mut saved = MaybeUninit::<[u64; 13]>::uninit();
        count.as_mut_ptr().sgi_write(0);
        let (count, names, sym_buf) = (count.as_mut_ptr() as u64, names.as_mut_ptr() as u64, sym_buf.as_mut_ptr() as u64);
        let flag = (regs != 0) as u64;

        let sym = fn_18c8c(addr, sym_buf, 0);
        if sym == 0 {
            fn_680cc(pool(0x1FC7_4528), addr);
        } else {
            fn_680cc(pool(0x1FC7_4518), sym, addr);
        }
        if fn_6b8c0(saved.as_mut_ptr() as u64) != 0 {
            fn_680cc(pool(0x1FC7_4530));
            return 4;
        }
        let w = fn_18c84(addr);
        let ins = w as u32 as u64;
        if quiet == 0 {
            fn_18c28(w);
            fn_3d2d4(9);
        }
        let op = ins >> 26;
        let rs = (ins >> 21) & 0x1F;
        let rt = (ins >> 16) & 0x1F;
        let rd = (ins >> 11) & 0x1F;
        let sa = (ins >> 6) & 0x1F;
        let f = ins & 0x3F;
        let simm = ins as i16 as i64 as u64;
        let uimm = ins & 0xFFFF;
        let opname = rd64(OP_NAMES + 8 * op);
        macro_rules! reg {
            ($n:expr) => {
                fn_18b90($n, flag, count, names)
            };
        }
        // (delay slot follows, branch target follows)
        let (delay, target) = match op {
            0 => {
                if w == 0 {
                    fn_680cc(pool(0x1FC7_4540));
                    (false, false)
                } else if (f == 0x21 || f == 0x2D || f == 0x25) && rt == 0 && (f != 0x21 || rd != 0 || rs != 0) {
                    let a = reg!(rd);
                    let b = reg!(rs);
                    fn_680cc(pool(0x1FC7_4550), a, b);
                    (false, false)
                } else if f == 0x21 && rt == 0 {
                    fn_680cc(pool(0x1FC7_4548));
                    (false, false)
                } else if f == 0 && rd == 0 && rs == 0 && sa == 1 {
                    fn_680cc(pool(0x1FC7_4560));
                    (false, false)
                } else {
                    fn_680cc(rd64(SPECIAL_NAMES + 8 * f));
                    match f {
                        0 | 2 | 3 => {
                            let a = reg!(rd);
                            let b = reg!(rt);
                            fn_680cc(pool(0x1FC7_4578), a, b, sa);
                            (false, false)
                        }
                        1 => {
                            let a = reg!(rd);
                            let b = reg!(rs);
                            let c = if ins & 0x1_0000 != 0 { 0x74 } else { 0x66 };
                            fn_680cc(pool(0x1FC7_4598), c, a, b, (ins >> 18) & 7);
                            (false, false)
                        }
                        4 | 6 | 7 | 0x14 | 0x16 | 0x17 => {
                            let a = reg!(rd);
                            let b = reg!(rt);
                            let c = reg!(rs);
                            fn_680cc(pool(0x1FC7_4588), a, b, c);
                            (false, false)
                        }
                        8 => {
                            let a = reg!(rs);
                            fn_680cc(pool(0x1FC7_45B0), a);
                            (true, false)
                        }
                        9 => {
                            let a = reg!(rd);
                            let b = reg!(rs);
                            fn_680cc(pool(0x1FC7_45B8), a, b);
                            (true, false)
                        }
                        0xA | 0xB => {
                            let a = reg!(rd);
                            let b = reg!(rs);
                            let c = reg!(rt);
                            fn_680cc(pool(0x1FC7_4588), a, b, c);
                            (false, false)
                        }
                        0xC | 0xF => (false, false),
                        0xD => {
                            let t = if sa + rd * 32 != 0 { pool(0x1FC7_45C8) } else { pool(0x1FC7_45C0) };
                            fn_680cc(t, rt + rs * 32, sa + rd * 32);
                            (false, false)
                        }
                        0x10 | 0x12 => {
                            let a = reg!(rd);
                            fn_680cc(pool(0x1FC7_45B0), a);
                            (false, false)
                        }
                        0x11 | 0x13 => {
                            let a = reg!(rs);
                            fn_680cc(pool(0x1FC7_45B0), a);
                            (false, false)
                        }
                        0x18..=0x1F | 0x30..=0x34 | 0x36 => {
                            let a = reg!(rs);
                            let b = reg!(rt);
                            fn_680cc(pool(0x1FC7_45B8), a, b);
                            (false, false)
                        }
                        0x38 | 0x3A | 0x3B | 0x3C | 0x3E | 0x3F => {
                            let a = reg!(rd);
                            let b = reg!(rt);
                            fn_680cc(pool(0x1FC7_4568), a, b, sa + rs * 32);
                            (false, false)
                        }
                        _ => {
                            let a = reg!(rd);
                            let b = reg!(rs);
                            let c = reg!(rt);
                            fn_680cc(pool(0x1FC7_4588), a, b, c);
                            (false, false)
                        }
                    }
                }
            }
            1 => {
                let a = reg!(rs);
                if matches!(rt, 8..=12 | 14) {
                    fn_680cc(pool(0x1FC7_45D8), rd64(REGIMM_NAMES + 8 * rt), a, simm);
                    (false, false)
                } else {
                    fn_680cc(pool(0x1FC7_45E8), rd64(REGIMM_NAMES + 8 * rt), a);
                    (true, true)
                }
            }
            2 | 3 => {
                fn_680cc(pool(0x1FC7_4608), opname);
                let t = (((ins & 0x03FF_FFFF) << 2) as u32 as i32 as i64 as u64).wrapping_add((addr + 1) & 0xFFFF_FFFF_F000_0000);
                let s = fn_18c8c(t, sym_buf, 1);
                if s == 0 {
                    fn_680cc(pool(0x1FC7_4610), t);
                } else {
                    fn_680cc(pool(0x1FC7_3550), s);
                }
                (true, false)
            }
            4 | 5 | 0x14 | 0x15 => {
                if op == 4 && rs == 0 && rt == 0 {
                    fn_680cc(pool(0x1FC7_45F0));
                } else {
                    let a = reg!(rs);
                    let b = reg!(rt);
                    fn_680cc(pool(0x1FC7_45F8), opname, a, b);
                }
                (true, true)
            }
            6 | 7 | 0x16 | 0x17 => {
                let a = reg!(rs);
                fn_680cc(pool(0x1FC7_45E8), opname, a);
                (true, true)
            }
            8 | 9 if rs == 0 => {
                let a = reg!(rt);
                fn_680cc(pool(0x1FC7_46F8), a, simm);
                (false, false)
            }
            8 | 9 | 0xA | 0xB | 0x18 | 0x19 | 0x1C..=0x1F | 0x3B => {
                let a = reg!(rt);
                let b = reg!(rs);
                fn_680cc(pool(0x1FC7_4708), opname, a, b, simm);
                (false, false)
            }
            0xC | 0xD | 0xE if op == 0xC || rs != 0 => {
                let a = reg!(rt);
                let b = reg!(rs);
                fn_680cc(pool(0x1FC7_4708), opname, a, b, uimm);
                (false, false)
            }
            0xD | 0xE => {
                let a = reg!(rt);
                fn_680cc(pool(0x1FC7_46F8), a, uimm);
                (false, false)
            }
            0xF => {
                let a = reg!(rt);
                if rs == 0 {
                    fn_680cc(pool(0x1FC7_45D8), opname, a, uimm);
                } else {
                    let b = reg!(rs);
                    fn_680cc(pool(0x1FC7_4708), opname, a, b, uimm);
                }
                (false, false)
            }
            0x10 => {
                let mut r = (false, false);
                match rs {
                    0 | 1 => {
                        if rs == 1 {
                            fn_680cc(pool(0x1FC7_4362));
                        }
                        let a = reg!(rt);
                        let b = fn_18b20(rd);
                        fn_680cc(pool(0x1FC7_4730), a, b);
                    }
                    2 => {
                        let a = reg!(rt);
                        fn_680cc(pool(0x1FC7_4740), a, rd);
                    }
                    4 | 5 => {
                        if rs == 5 {
                            fn_680cc(pool(0x1FC7_4362));
                        }
                        let a = reg!(rt);
                        let b = fn_18b20(rd);
                        fn_680cc(pool(0x1FC7_4720), a, b);
                    }
                    6 => {
                        let a = reg!(rt);
                        fn_680cc(pool(0x1FC7_4750), a, rd);
                    }
                    8 => {
                        fn_680cc(pool(0x1FC7_4718), rd64(BRANCH_NAMES + 8 * rt));
                        r = (true, true);
                    }
                    0x10 => {
                        fn_680cc(pool(0x1FC7_4760), rd64(COP0_NAMES + 8 * f));
                    }
                    0x18 => {
                        fn_680cc(pool(0x1FC7_4760), rd64(COP0_TLB_NAMES + 8 * f));
                    }
                    _ => {
                        fn_680cc(pool(0x1FC7_4768), rs);
                    }
                }
                r
            }
            0x11 => {
                let mut r = (false, false);
                match rs {
                    0 | 1 => {
                        if rs == 1 {
                            fn_680cc(pool(0x1FC7_4362));
                        }
                        let a = reg!(rt);
                        let b = fn_18b58(rd);
                        fn_680cc(pool(0x1FC7_47A0), a, b);
                    }
                    2 => {
                        let a = reg!(rt);
                        fn_680cc(pool(0x1FC7_47B0), a, rd);
                    }
                    4 | 5 => {
                        if rs == 5 {
                            fn_680cc(pool(0x1FC7_4362));
                        }
                        let a = reg!(rt);
                        let b = fn_18b58(rd);
                        fn_680cc(pool(0x1FC7_4790), a, b);
                    }
                    6 => {
                        let a = reg!(rt);
                        fn_680cc(pool(0x1FC7_47C0), a, rd);
                    }
                    8 => {
                        if (ins >> 18) & 7 == 0 {
                            fn_680cc(pool(0x1FC7_4788), rd64(BRANCH_NAMES + 8 * rt));
                        } else {
                            fn_680cc(pool(0x1FC7_4778), rd64(BRANCH_NAMES + 8 * (rt & 3)), (ins >> 18) & 7);
                        }
                        r = (true, true);
                    }
                    0x10..=0x15 => {
                        if f == 0x11 {
                            let c = if ins & 0x1_0000 != 0 { 0x74 } else { 0x66 };
                            fn_680cc(pool(0x1FC7_47D0), rd64(COP1_NAMES + 8 * f), c, rd64(FORMAT_NAMES + 8 * (rs - 0x10)));
                        } else {
                            fn_680cc(pool(0x1FC7_47E0), rd64(COP1_NAMES + 8 * f), rd64(FORMAT_NAMES + 8 * (rs - 0x10)));
                        }
                        match f {
                            4..=7 | 0xC..=0xF | 0x15 | 0x16 | 0x20..=0x22 | 0x24 | 0x25 => {
                                let a = fn_18b58(sa);
                                let b = fn_18b58(rd);
                                fn_680cc(pool(0x1FC7_47E8), a, b);
                            }
                            0x11 => {
                                let a = fn_18b58(sa);
                                let b = fn_18b58(rd);
                                fn_680cc(pool(0x1FC7_4800), a, b, (ins >> 18) & 7);
                            }
                            0x12 | 0x13 => {
                                let a = fn_18b58(sa);
                                let b = fn_18b58(rd);
                                let c = reg!(rt);
                                fn_680cc(pool(0x1FC7_4810), a, b, c);
                            }
                            0x30..=0x3F => {
                                let cc = (ins >> 8) & 7;
                                let a = fn_18b58(rd);
                                let b = fn_18b58(rt);
                                if cc == 0 {
                                    fn_680cc(pool(0x1FC7_47E8), a, b);
                                } else {
                                    fn_680cc(pool(0x1FC7_47F0), cc, a, b);
                                }
                            }
                            _ => {
                                let a = fn_18b58(sa);
                                let b = fn_18b58(rd);
                                let c = fn_18b58(rt);
                                fn_680cc(pool(0x1FC7_4810), a, b, c);
                            }
                        }
                    }
                    _ => {}
                }
                r
            }
            0x12 => {
                let cop = op - 0x10;
                let mut r = (false, false);
                match rs {
                    0 | 1 => {
                        if rs == 1 {
                            fn_680cc(pool(0x1FC7_4362));
                        }
                        let a = reg!(rt);
                        fn_680cc(pool(0x1FC7_4878), cop, a, rd);
                    }
                    2 => {
                        let a = reg!(rt);
                        fn_680cc(pool(0x1FC7_4890), cop, a, rd);
                    }
                    4 | 5 => {
                        if rs == 5 {
                            fn_680cc(pool(0x1FC7_4362));
                        }
                        let a = reg!(rt);
                        fn_680cc(pool(0x1FC7_4860), cop, a, rd);
                    }
                    6 => {
                        let a = reg!(rt);
                        fn_680cc(pool(0x1FC7_48A8), cop, a, rd);
                    }
                    8 => {
                        fn_680cc(pool(0x1FC7_4850), cop, rd64(BRANCH_NAMES + 8 * rt));
                        r = (true, true);
                    }
                    _ => {
                        fn_680cc(pool(0x1FC7_48C0), cop, rs, f);
                    }
                }
                r
            }
            0x13 => {
                fn_680cc(pool(0x1FC7_4608), rd64(COP1X_NAMES + 8 * f));
                if f <= 0x3A {
                    match f {
                        0 | 1 => {
                            let a = fn_18b58(sa);
                            let b = reg!(rt);
                            let c = reg!(rs);
                            fn_680cc(pool(0x1FC7_4820), a, b, c);
                        }
                        8 | 9 => {
                            let a = fn_18b58(rd);
                            let b = reg!(rt);
                            let c = reg!(rs);
                            fn_680cc(pool(0x1FC7_4820), a, b, c);
                        }
                        0xF => {
                            let a = reg!(rt);
                            let b = reg!(rs);
                            fn_680cc(pool(0x1FC7_4830), rd, a, b);
                        }
                        0x20..=0x22 | 0x28..=0x2A | 0x30..=0x32 | 0x38..=0x3A => {
                            let a = fn_18b58(sa);
                            let b = fn_18b58(rs);
                            let c = fn_18b58(rd);
                            let d = fn_18b58(rt);
                            fn_680cc(pool(0x1FC7_4840), a, b, c, d);
                        }
                        _ => {}
                    }
                }
                (false, false)
            }
            0x2F => {
                let mut which = rt & 3;
                let name: u64 = match (ins >> 18) & 7 {
                    0 if which == 0 || which == 2 => pool(0x1FC7_4630),
                    0 => pool(0x1FC7_4648),
                    1 => pool(0x1FC7_4668),
                    2 => pool(0x1FC7_4678),
                    4 => pool(0x1FC7_4688),
                    5 if which == 0 => {
                        which = 2;
                        pool(0x1FC7_4698)
                    }
                    5 => pool(0x1FC7_46A0),
                    6 => pool(0x1FC7_46C0),
                    7 => pool(0x1FC7_46D0),
                    // Selector 3 names nothing: SGI's code prints a stack word it never wrote.
                    _ => crate::hw::sgi_read(MaybeUninit::<u64>::uninit().as_ptr()),
                };
                fn_680cc(pool(0x1FC7_46E8), opname, name, rd64(CACHE_NAMES + 8 * which));
                memory_operand(rs, uimm, flag, count, names)
            }
            0x31 | 0x35 | 0x39 | 0x3D => {
                let a = fn_18b58(rt);
                fn_680cc(pool(0x1FC7_45E8), opname, a);
                memory_operand(rs, uimm, flag, count, names)
            }
            0x32 | 0x36 | 0x3A | 0x3E => {
                fn_680cc(pool(0x1FC7_4618), opname, rt);
                memory_operand(rs, uimm, flag, count, names)
            }
            0x33 => {
                fn_680cc(pool(0x1FC7_4628), opname, rt);
                memory_operand(rs, uimm, flag, count, names)
            }
            _ => {
                let a = reg!(rt);
                fn_680cc(pool(0x1FC7_45E8), opname, a);
                memory_operand(rs, uimm, flag, count, names)
            }
        };
        if target {
            let t = addr.wrapping_add(simm << 2).wrapping_add(4);
            if fn_18c8c(t, sym_buf, 1) != 0 {
                fn_680cc(pool(0x1FC7_4610), t);
            }
        }
        fn_3d2d4(10);
        if delay {
            fn_18d5c(addr + 4, flag, quiet);
            return 8;
        }
        4
    }
}

/// The `offset(base)` tail the loads, stores and cache operations share.
#[inline(always)]
unsafe fn memory_operand(rs: u64, offset: u64, flag: u64, count: u64, names: u64) -> (bool, bool) {
    unsafe {
        let a = fn_18b90(rs, flag, count, names);
        fn_680cc(pool(0x1FC7_48D8), offset, a);
    }
    (false, false)
}
