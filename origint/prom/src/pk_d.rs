//! Work package d: see README.md for its flash range.
//!
//! The node flash access layer and the PROM's environment log in flash sectors 14 and 15 ("promlog"),
//! the widget ID probe, the console UART output and the byte helpers they use. Each function keeps
//! SGI's request order and widths. Calls into functions outside the rebuilt set go through the
//! `fn_<offset>` symbols, so they run SGI's bytes.

use core::mem::MaybeUninit;

use crate::hw::{rd8, rd16, rd32, rd64, wr8, wr16, wr32, wr64};

unsafe extern "C" {
    fn fn_0a5fc(ctx: u64);
    fn fn_0ab68(ctx: u64, a1: u64) -> i64;
    fn fn_157d4(a0: u64);
    fn fn_16194(ctx: u64, a1: u64, a2: u64) -> i64;
    fn fn_16320(ctx: u64, a1: u64, a2: u64) -> i64;
    fn fn_164c4(a0: u64) -> u64;
    fn fn_18eb4(a0: u64, a1: u64);
    fn fn_1c09c(a0: u64) -> u64;
    fn fn_2ad8c(a0: u64, a1: u64, a2: u64) -> i64;
    fn fn_03f98() -> u64;
    fn fn_03fec() -> u64;
    fn fn_549dc(dst: u64, src: u64, len: u64) -> u64;
    fn fn_57844(fmt: u64, a1: u64, a2: u64);
    fn fn_5aa80() -> u64;
    fn fn_5ac1c() -> u64;
    fn fn_5ad4c() -> u64;
    fn fn_5aee4(buf: u64, prev: u64) -> u64;
    fn fn_5af4c(prev: u64);
}

// Offsets in the flash context, SGI's own layout (the first 104 bytes are copied whole). The two
// banks are the log's two sectors: entries start 0x100 into each, and `CTX_POS` is the read cursor.
pub(crate) const CTX_BASE: u64 = 0;
pub(crate) const CTX_WIDTH: u64 = 8;
pub(crate) const CTX_SCRAMBLED: u64 = 88;
pub(crate) const CTX_SECTOR: u64 = 104;
pub(crate) const CTX_STAMP: u64 = 108;
pub(crate) const CTX_FLAG: u64 = 112;
pub(crate) const CTX_BANK0_LO: u64 = 116;
pub(crate) const CTX_BANK0_HI: u64 = 120;
pub(crate) const CTX_BANK1_LO: u64 = 124;
pub(crate) const CTX_BANK1_HI: u64 = 128;
pub(crate) const CTX_POS: u64 = 132;
pub(crate) const CTX_HEADER: u64 = 136;
pub(crate) const CTX_SIZE: u64 = 104;

/// "PLOG", the magic word at +16 of each sector header; the sequence number is at +24.
const PLOG_MAGIC: u32 = 0x504c_4f47;
/// Flash command byte that returns the chip to read mode.
const FLASH_RESET: u64 = 0xf0;
/// Entry kind that matches any entry. Kinds 0 to 3 are the entry types: variable, list, log, end.
const KIND_ANY: u64 = 98;
/// Uncached window onto a node's I/O space, and the widget ID register's offset in a widget.
const IO_UNCACHED: u64 = 0x9200_0000_0000_0000;
const WIDGET_ID_REG: u64 = 4;
/// Transmit-holding-empty bit of the UART line status at +5, and the wait for it (counter units).
const UART_LSR: u64 = 5;
const UART_THRE: u8 = 0x20;
const UART_WAIT: u64 = 10_000;

const FMT_ERROR_READING_HEADER: u64 = 0xc000_0000_1fc6_fbc8;
const FMT_ERROR_READING_ENTRY: u64 = 0xc000_0000_1fc6_fb98;
const FMT_READING_LINK_FAILED: u64 = 0xc000_0000_1fc6_fed8;

/// Keeps the compiler from merging the tests on either side of it into one branch.
macro_rules! keep_branch {
    () => {
        core::arch::asm!("", options(nomem, nostack, preserves_flags))
    };
}

/// SGI's global pointer, which holds the base of the data the functions below read.
#[inline(always)]
fn gp() -> u64 {
    let v: u64;
    unsafe { core::arch::asm!("move {}, $gp", out(reg) v, options(nomem, nostack, pure)) };
    v
}

/// Sign-extend the low 32 bits, as MIPS 64-bit word operations do.
#[inline(always)]
fn sext32(x: u64) -> u64 {
    x as u32 as i32 as i64 as u64
}

/// A word of the context, sign-extended the way `lw` leaves it.
#[inline(always)]
unsafe fn word(ctx: u64, off: u64) -> u64 {
    sext32(unsafe { rd32(ctx + off) } as u64)
}

/// Checks that `a1` lands inside the window at the offset held in the word at 104 of `a0`.
/// Returns 0 when the window check passes and -1 after the error message.
#[unsafe(export_name = "fn_0a630")]
#[unsafe(link_section = ".text.fn_0a630")]
#[inline(never)]
pub unsafe extern "C" fn check_window_offset(a0: u64, a1: u64, a2: u64) -> i64 {
    let t0 = sext32(unsafe { rd32(a0 + 104) } as u64);
    let shifted = sext32(sext32(t0.wrapping_add(a1)) << 16);
    let v0 = unsafe { read_bytes(a0, shifted, a2, 28) };
    if v0 >= 0 {
        return 0;
    }
    let msg = unsafe { fn_1c09c(v0 as u64) };
    unsafe { fn_57844(FMT_ERROR_READING_HEADER, a1, msg) };
    -1
}

/// Stores four window bases in the structure at `a0`, derived from the word at 104. Returns the
/// value left in v0, the base at 120.
#[unsafe(export_name = "fn_0a6a4")]
#[unsafe(link_section = ".text.fn_0a6a4")]
#[inline(never)]
pub unsafe extern "C" fn set_window_bases(a0: u64) -> u64 {
    let at = unsafe { rd32(a0 + 104) } << 16;
    unsafe {
        wr32(a0 + 128, at.wrapping_add(0x2_0000));
        wr32(a0 + 124, at.wrapping_add(0x1_0100));
        wr32(a0 + 120, at.wrapping_add(0x1_0000));
        wr32(a0 + 116, at.wrapping_add(0x100));
    }
    at.wrapping_add(0x1_0000) as i32 as i64 as u64
}

/// One flash write at `index` of the context's chip, in the context's access width. A scrambled
/// context has the data lines reversed and address bits 4 to 15 mirrored, eight bytes per slot.
#[unsafe(export_name = "fn_0a6dc")]
#[unsafe(link_section = ".text.fn_0a6dc")]
#[inline(never)]
pub unsafe extern "C" fn flash_write(ctx: u64, index: u64, value: u64) {
    unsafe {
        let base = rd64(ctx + CTX_BASE);
        match rd32(ctx + CTX_WIDTH) {
            0 => {
                if rd32(ctx + CTX_SCRAMBLED) == 0 {
                    wr64(base.wrapping_add(index << 3), value);
                } else {
                    let a = index as u32;
                    let mirrored = ((a >> 4) as u16 & 0xfff).reverse_bits() >> 4;
                    let slot = (a & 0xffff_000f) | ((mirrored as u32) << 4);
                    let byte = (value as u8).reverse_bits();
                    wr64(base.wrapping_add((slot as u64) << 3), byte as u64);
                }
            }
            3 => wr64(base.wrapping_add(index << 3), value as i16 as i64 as u64),
            1 | 2 => wr16(base.wrapping_add(index.wrapping_add(index)), value as u16),
            _ => {}
        }
    }
}

/// Builds a log context at `ctx` from the template at `src`, for the sector pair starting at flash
/// sector `sector`, and starts at the sector whose header is current (magic present, larger
/// sequence number). Returns 0, a read error, or -2 when neither sector has a header.
#[unsafe(export_name = "fn_0acdc")]
#[unsafe(link_section = ".text.fn_0acdc")]
#[inline(never)]
pub unsafe extern "C" fn open_log(ctx: u64, src: u64, sector: u64, stamp: u64) -> i64 {
    unsafe {
        let mut hdr = MaybeUninit::<[u32; 16]>::uninit();
        let h = hdr.as_mut_ptr() as u64;
        fn_549dc(ctx, src, CTX_SIZE);
        wr32(ctx + CTX_FLAG, 0);
        wr32(ctx + CTX_SECTOR, sector as u32);
        wr32(ctx + CTX_STAMP, stamp as u32);
        set_window_bases(ctx);
        let r = check_window_offset(ctx, 0, h);
        if r < 0 {
            return r;
        }
        let r = check_window_offset(ctx, 1, h + 32);
        if r < 0 {
            return r;
        }
        let magic = PLOG_MAGIC as u64;
        let first = word(h, 16) == magic;
        let second = word(h, 48) == magic;
        let switch = if first {
            second && word(h, 24) < word(h, 56)
        } else if second {
            true
        } else {
            return -2;
        };
        if switch {
            fn_0a5fc(ctx);
        }
        wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
        0
    }
}

/// Puts the chip behind `ctx` back in read mode.
#[unsafe(export_name = "fn_0adac")]
#[unsafe(link_section = ".text.fn_0adac")]
#[inline(never)]
pub unsafe extern "C" fn flash_reset(ctx: u64) {
    unsafe { flash_write(ctx, 0, FLASH_RESET) };
}

/// Walks the log from the cursor to the next live entry of type `kind` (any for `KIND_ANY`),
/// wrapping once from the second sector to the first. Returns 0, a read error, or -5 at the end
/// marker with nothing to wrap to.
#[unsafe(export_name = "fn_12820")]
#[unsafe(link_section = ".text.fn_12820")]
#[inline(never)]
pub unsafe extern "C" fn find_record(ctx: u64, kind: u64) -> i64 {
    unsafe {
        let pos = word(ctx, CTX_POS);
        let any = kind == KIND_ANY;
        let mut can_wrap = pos >= word(ctx, CTX_BANK1_LO) && pos < word(ctx, CTX_BANK1_HI);
        let mut fresh = true;
        if can_wrap && kind != 2 && !any {
            wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
            can_wrap = false;
        }
        loop {
            let r = fetch_header(ctx);
            if r < 0 {
                return r;
            }
            let h = rd32(ctx + CTX_HEADER);
            let ty = ((h >> 29) & 3) as u64;
            if (!h >> 29) & 3 == 0 {
                if fresh && !can_wrap {
                    return -5;
                }
                keep_branch!();
                if any || kind == ty {
                    return 0;
                }
                keep_branch!();
                if !can_wrap {
                    return -5;
                }
                wr32(ctx + CTX_POS, rd32(ctx + CTX_BANK0_LO));
                can_wrap = false;
            } else {
                if !fresh {
                    keep_branch!();
                    if (h as i32) < 0 {
                        keep_branch!();
                        if any || kind == ty {
                            return 0;
                        }
                    }
                }
                let next = rd32(ctx + CTX_POS)
                    .wrapping_add((h >> 24) & 0xf)
                    .wrapping_add((h >> 16) & 0x7f)
                    .wrapping_add(5);
                wr32(ctx + CTX_POS, next & !3);
            }
            fresh = false;
        }
    }
}

/// Reads the four-byte entry header at the cursor into the context, after checking the cursor is
/// inside one of the two sectors' entry areas. Returns 0, -3 outside both, or -1 on a read error.
#[unsafe(export_name = "fn_12b14")]
#[unsafe(link_section = ".text.fn_12b14")]
#[inline(never)]
pub unsafe extern "C" fn fetch_header(ctx: u64) -> i64 {
    unsafe {
        let pos = word(ctx, CTX_POS);
        let in_bank1 = pos >= word(ctx, CTX_BANK1_LO) && pos < word(ctx, CTX_BANK1_HI);
        if !in_bank1 && !(pos >= word(ctx, CTX_BANK0_LO) && pos < word(ctx, CTX_BANK0_HI)) {
            return -3;
        }
        let r = read_bytes(ctx, pos, ctx + CTX_HEADER, 4);
        if r >= 0 {
            return 0;
        }
        let msg = fn_1c09c(r as u64);
        fn_57844(FMT_ERROR_READING_ENTRY, word(ctx, CTX_POS), msg);
        -1
    }
}

/// Reads the 32-bit word at +4 of widget `widget` on node `nasid` (the widget ID register) with a
/// bus-error guard. On a bus error: optionally prints, runs two clean-up calls and returns -1.
#[unsafe(export_name = "fn_157fc")]
#[unsafe(link_section = ".text.fn_157fc")]
#[inline(never)]
pub unsafe extern "C" fn read_widget_id(nasid: u64, widget: u64, flags: u64) -> u64 {
    unsafe {
        let mut jmp = MaybeUninit::<[u64; 13]>::uninit();
        let mut prev = MaybeUninit::<u64>::uninit();
        let mut result: u64 = 0;
        let node = nasid << 32;
        if fn_5aee4(jmp.as_mut_ptr() as u64, prev.as_mut_ptr() as u64) == 0 {
            let id = sext32(rd32(IO_UNCACHED + node + (widget << 24) + WIDGET_ID_REG) as u64);
            core::ptr::write_volatile(&mut result, id);
            fn_5af4c(core::ptr::read_volatile(prev.as_ptr()));
            core::ptr::read_volatile(&result)
        } else {
            if flags & 1 != 0 {
                let addr = node.wrapping_add(widget << 24).wrapping_add(IO_UNCACHED | WIDGET_ID_REG);
                fn_57844(FMT_READING_LINK_FAILED, widget, addr);
            }
            fn_18eb4(nasid, widget);
            fn_157d4(nasid);
            fn_5af4c(core::ptr::read_volatile(prev.as_ptr()));
            u64::MAX
        }
    }
}

/// Puts the cursor at the start of the second sector for kind 2 and the first otherwise, and
/// finds the first live entry of `kind` from there (the one at the start when it matches).
#[unsafe(export_name = "fn_1642c")]
#[unsafe(link_section = ".text.fn_1642c")]
#[inline(never)]
pub unsafe extern "C" fn locate_record(ctx: u64, kind: u64) -> i64 {
    unsafe {
        let start = if kind == 2 { rd32(ctx + CTX_BANK1_LO) } else { rd32(ctx + CTX_BANK0_LO) };
        wr32(ctx + CTX_POS, start);
        let r = fetch_header(ctx);
        if r < 0 {
            return r;
        }
        let h = rd32(ctx + CTX_HEADER);
        let ty = ((h >> 29) & 3) as u64;
        if (h >> 31) != 0 && (kind == KIND_ANY || kind == ty) {
            return 0;
        }
        find_record(ctx, kind)
    }
}

/// Looks up entry `a1` of the log and reads its value into `out`. When that fails and `out` is
/// set, leaves the string at `fallback` there, or an empty one.
#[unsafe(export_name = "fn_16680")]
#[unsafe(link_section = ".text.ovf.fn_16680")]
#[inline(never)]
pub unsafe extern "C" fn read_entry(ctx: u64, a1: u64, out: u64, fallback: u64) -> i64 {
    unsafe {
        // SGI keeps these two in stack slots across the calls.
        let mut keep = [fallback, a1];
        core::ptr::write_volatile(&mut keep[0], fallback);
        core::ptr::write_volatile(&mut keep[1], a1);
        let r = 'read: {
            let r = locate_record(ctx, 0);
            let a1v = core::ptr::read_volatile(&keep[1]);
            if r < 0 {
                break 'read r;
            }
            let r = fn_16320(ctx, a1v, 0);
            if r < 0 {
                break 'read r;
            }
            fn_16194(ctx, 0, out)
        };
        keep_branch!();
        let fb = core::ptr::read_volatile(&keep[0]);
        if r < 0 && out != 0 {
            if fb != 0 {
                copy_cstr(out, fb);
            } else {
                wr8(out, 0);
            }
        }
        r
    }
}

/// Opens the log for `node` (negative or the local node: the local flash), filling the context at
/// `ctx`. `flags`: 8 starts from a copy of `ctx` instead of a blank context for the node; 0x13
/// probes the flash chip first; 1 accepts a log with no header and 0x11 runs the sector header
/// writer (fn_0ab68, with bit 0 passed on); 4 prints errors. Returns 0 or the first error.
#[unsafe(export_name = "fn_1bc5c")]
#[unsafe(link_section = ".text.ovf.fn_1bc5c")]
#[inline(never)]
pub unsafe extern "C" fn open_promlog(ctx: u64, node: u64, flags: u64) -> i64 {
    unsafe {
        let mut tmpl = MaybeUninit::<[u64; 14]>::uninit();
        let t = tmpl.as_mut_ptr() as u64;
        if flags & 8 == 0 {
            // SGI leaves the rest of this blank context as stack garbage, which is zero on its
            // stack; the flash writes below read the scrambled-lines word at +88.
            for i in 0..14 {
                wr64(t + i * 8, 0);
            }
            let base = if (node as i64) < 0 || node == fn_5ac1c() {
                rd64(gp().wrapping_sub(30832))
            } else {
                (node << 32).wrapping_add(rd64(gp().wrapping_sub(30824)))
            };
            wr64(t + 24, 0);
            wr64(t + 16, 0);
            wr32(t + 8, 0);
            wr64(t, base);
        } else {
            for i in 0..13 {
                wr64(t + i * 8, rd64(ctx + i * 8));
            }
        }
        flash_reset(t);
        // The failing step's result, the offset of its message format and how to describe it.
        let (r, fmt, how) = 'steps: {
            if flags & 0x13 != 0 {
                let r = fn_2ad8c(t, t + 104, t + 108);
                keep_branch!();
                if r < 0 {
                    break 'steps (r, 16472, 0);
                }
            }
            let stamp = fn_5aa80();
            let r = open_log(ctx, t, 14, stamp);
            keep_branch!();
            if r < 0 {
                if r != -2 {
                    break 'steps (r, 16504, 1);
                }
                if flags & 1 == 0 {
                    break 'steps (r, 16536, 2);
                }
            }
            if flags & 0x11 == 0 {
                return 0;
            }
            let r = fn_0ab68(ctx, flags & 1);
            keep_branch!();
            if r >= 0 {
                return 0;
            }
            (r, 16592, 1)
        };
        if flags & 4 != 0 {
            let arg = match how {
                0 => fn_1c09c(r as u64),
                1 => fn_164c4(r as u64),
                _ => 4,
            };
            fn_57844(rd64(gp().wrapping_sub(32688)).wrapping_add(fmt), arg, arg);
        }
        r
    }
}

/// Copies `len` bytes from offset `off` of the chip behind `ctx` to `dst`, one byte per access
/// as the context's width says: kinds 0 and 3 read aligned doublewords, 1 halfwords, 2 bytes.
#[unsafe(export_name = "fn_2ac3c")]
#[unsafe(link_section = ".text.fn_2ac3c")]
#[inline(never)]
pub unsafe extern "C" fn read_bytes(ctx: u64, off: u64, dst: u64, len: u64) -> i64 {
    unsafe {
        if len == 0 {
            return 0;
        }
        let mut dst = dst;
        let width = rd32(ctx + CTX_WIDTH);
        // Plain tests, not a `match`: the compiler would emit a jump table, which needs flash data.
        if width == 0 || width == 3 {
            let p = rd64(ctx + CTX_BASE).wrapping_add(off);
            let mut at = p & !7;
            let mut idx = p & 7;
            let mut left = len as i64;
            let mut dw = rd64(at) << (idx << 3);
            loop {
                while idx < 8 && left > 0 {
                    wr8(dst, (dw >> 56) as u8);
                    dst += 1;
                    dw <<= 8;
                    idx += 1;
                    left -= 1;
                }
                if left <= 0 {
                    return 0;
                }
                at += 8;
                idx = 0;
                dw = rd64(at);
            }
        }
        keep_branch!();
        if width == 1 {
            let end = sext32(off.wrapping_add(len));
            if (off as i64) >= end as i64 {
                return 0;
            }
            let stop = end.wrapping_add(end);
            let mut v = off.wrapping_add(off);
            loop {
                let b = rd16(rd64(ctx + CTX_BASE).wrapping_add(v));
                v = v.wrapping_add(2);
                wr8(dst, b as u8);
                dst += 1;
                if v == stop {
                    return 0;
                }
            }
        }
        keep_branch!();
        if width == 2 {
            let end = sext32(off.wrapping_add(len));
            if (off as i64) >= end as i64 {
                return 0;
            }
            let mut a = off;
            loop {
                let b = rd8(rd64(ctx + CTX_BASE).wrapping_add(a));
                a = sext32(a.wrapping_add(1));
                wr8(dst, b);
                dst += 1;
                if a == end {
                    return 0;
                }
            }
        }
        0
    }
}

/// Stores `byte` through the cursor pointer at `cursor` and advances it: the string writer's
/// output callback.
#[unsafe(export_name = "fn_32728")]
#[unsafe(link_section = ".text.fn_32728")]
#[inline(never)]
pub unsafe extern "C" fn put_byte(byte: u64, cursor: u64) -> u64 {
    unsafe {
        let at = rd64(cursor);
        wr64(cursor, at.wrapping_add(1));
        wr8(at, byte as u8);
    }
    0
}

/// Calls the character output entry (offset 32) of the console descriptor the FP register file
/// holds, with the caller's argument.
#[unsafe(export_name = "fn_32740")]
#[unsafe(link_section = ".text.fn_32740")]
#[inline(never)]
pub unsafe extern "C" fn console_write(a0: u64) -> u64 {
    unsafe {
        let ops = fn_03f98();
        let entry: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(rd64(ops + 32));
        entry(a0)
    }
}

/// Sends one character to the console UART, waiting up to 10000 counter units for the transmit
/// register. A newline is sent as CR LF; values from 256 up are sent as the value less 256 with no
/// translation. Returns 0, or -1 on a timeout.
#[unsafe(export_name = "fn_327f8")]
#[unsafe(link_section = ".text.fn_327f8")]
#[inline(never)]
pub unsafe extern "C" fn uart_putc(c: u64) -> i64 {
    unsafe {
        let mut ch = c;
        if (c as i64) < 256 {
            if c == 10 && uart_putc(13) < 0 {
                return -1;
            }
        } else {
            ch = c.wrapping_sub(256);
        }
        let uart = fn_03fec();
        let deadline = fn_5ad4c().wrapping_add(UART_WAIT);
        while rd8(uart + UART_LSR) & UART_THRE == 0 {
            if deadline < fn_5ad4c() {
                return -1;
            }
        }
        wr8(uart, ch as u8);
        0
    }
}

/// Copies the C string at `src` to `dst`, one aligned word load per byte, terminator included.
/// Returns `dst`.
#[unsafe(export_name = "fn_4cf50")]
#[unsafe(link_section = ".text.fn_4cf50")]
#[inline(never)]
pub unsafe extern "C" fn copy_cstr(dst: u64, src: u64) -> u64 {
    unsafe {
        let (mut d, mut s) = (dst, src);
        loop {
            let w = rd32(s & !3);
            let b = ((w << ((s & 3) << 3)) >> 24) as u8;
            s += 1;
            wr8(d, b);
            d += 1;
            if b == 0 {
                return dst;
            }
        }
    }
}
