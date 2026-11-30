//! The decompressor subsystem (see subsystems.tsv): the block decoders of the gzip stream the PROM inflates (the base I/O PROM).
//! The block loop (0x2f648) and the output flush (0x2f420) stay SGI's bytes: the Rust the compiler writes is 8 and 28 bytes longer than SGI's.
//! Scenarios are in tools/ip27prom-diff/scenarios_ip35_decompress_1.py.

use core::arch::asm;

use crate::hw::{rd8, rd16, rd32, rd64, wr8, wr32, wr64};

/// The decompressor's state block, as the PROM forms the address: the mapped flash window plus the end of the payload.
const G: u64 = 0xC000_0000_1FD6_86A8;
const WINDOW: u64 = 23344;
const HELD: u64 = 23352;
const HEAP_TOP: u64 = 23360;
const GET_BYTE: u64 = 23376;
const BIT_BUF: u64 = 23396;
const BIT_COUNT: u64 = 23400;

/// Tables in the string pool: length bases and extra bits, distance bases and extra bits, and the low-bits masks.
const LEN_BASE: u64 = 0xC000_0000_1FD3_A1B8;
const LEN_EXTRA: u64 = 0xC000_0000_1FD3_A1F8;
const DIST_BASE: u64 = 0xC000_0000_1FD3_A238;
const DIST_EXTRA: u64 = 0xC000_0000_1FD3_A278;
const MASKS: u64 = 0xC000_0000_1FD3_A2B8;

const WINDOW_SIZE: u32 = 0x8000;

unsafe extern "C" {
    fn fn_2e3b4(lengths: u64, n: u64, simple: u64, base: u64, extra: u64, table: u64, bits: u64) -> i64;
    fn fn_2ea18() -> i64;
    fn fn_2eb64() -> i64;
    fn fn_2ed64() -> i64;
    fn fn_2f420();
}

/// The state block's address in a register the compiler cannot see through, so each field is one displacement off it
/// (as in SGI's code) rather than a constant formed again for every access.
#[inline(always)]
unsafe fn base() -> u64 {
    let mut g = G;
    unsafe { asm!("/* {0} */", inout(reg) g, options(pure, nomem, nostack, preserves_flags)) };
    g
}

/// The next input byte, from the callback the PROM keeps in its state block.
#[inline(always)]
unsafe fn next_byte(g: u64) -> u32 {
    unsafe {
        let f: unsafe extern "C" fn() -> u64 = core::mem::transmute(rd64(g + GET_BYTE));
        f() as u32
    }
}

/// Reads input bytes into the bit buffer until it holds `n` bits.
#[inline(always)]
unsafe fn need(g: u64, b: &mut u32, k: &mut u32, n: u32) {
    unsafe {
        while *k < n {
            *b |= next_byte(g).wrapping_shl(*k);
            *k += 8;
        }
    }
}

#[inline(always)]
unsafe fn mask(n: u32) -> u32 {
    unsafe { rd16(MASKS + 2 * n as u64) as u32 }
}

/// Follows the table entries from `t` until one is a code (its first byte is at most 16), taking each level's bits
/// from the buffer, and returns that entry. `None` for the invalid-code marker 99.
#[inline(always)]
unsafe fn walk(g: u64, mut t: u64, b: &mut u32, k: &mut u32) -> Option<u64> {
    unsafe {
        let mut e = rd8(t) as u32;
        while e > 16 {
            if e == 99 {
                return None;
            }
            let used = rd8(t + 1) as u32;
            *k -= used;
            *b = b.wrapping_shr(used);
            e -= 16;
            need(g, b, k, e);
            t = rd64(t + 8) + (((*b & mask(e)) as u64) << 4);
            e = rd8(t) as u32;
        }
        Some(t)
    }
}

/// Stores `v` in entries `from` to `to` of `l`; volatile so the compiler does not turn the loop into a call to `memset`.
#[inline(always)]
unsafe fn fill(l: *mut u32, from: usize, to: usize, v: u32) {
    for i in from..to {
        unsafe { core::ptr::write_volatile(l.add(i), v) };
    }
}

/// 0x2de40: inflate: the literal/length and distance decoding loop of a block, using the PROM's input routine and the window flush 0x2f420.
#[unsafe(export_name = "rb_fn_2de40")]
#[unsafe(link_section = ".text.fn_2de40")]
#[inline(never)]
pub unsafe extern "C" fn decode_codes(tl: u64, td: u64, bl: u32, bd: u32) -> i64 {
    unsafe {
        let g = base();
        let ml = mask(bl);
        let md = mask(bd);
        let mut w = rd32(g + HELD);
        let mut k = rd32(g + BIT_COUNT);
        let mut b = rd32(g + BIT_BUF);
        loop {
            need(g, &mut b, &mut k, bl);
            let Some(t) = walk(g, tl + (((b & ml) as u64) << 4), &mut b, &mut k) else { return -2 };
            let used = rd8(t + 1) as u32;
            k -= used;
            b = b.wrapping_shr(used);
            let e = rd8(t) as u32;
            if e == 16 {
                wr8(rd64(g + WINDOW) + w as u64, rd16(t + 8) as u8);
                w += 1;
                if w == WINDOW_SIZE {
                    wr32(g + HELD, w);
                    fn_2f420();
                    w = 0;
                }
                continue;
            }
            if e == 15 {
                break;
            }
            need(g, &mut b, &mut k, e);
            let mut n = rd16(t + 8) as u32 + (b & mask(e));
            b = b.wrapping_shr(e);
            k -= e;
            need(g, &mut b, &mut k, bd);
            let Some(t) = walk(g, td + (((b & md) as u64) << 4), &mut b, &mut k) else { return -2 };
            let used = rd8(t + 1) as u32;
            k -= used;
            b = b.wrapping_shr(used);
            let e = rd8(t) as u32;
            need(g, &mut b, &mut k, e);
            let mut d = w.wrapping_sub(rd16(t + 8) as u32).wrapping_sub(b & mask(e));
            b = b.wrapping_shr(e);
            k -= e;
            loop {
                d &= WINDOW_SIZE - 1;
                let mut run = WINDOW_SIZE - if w < d { d } else { w };
                if n < run {
                    run = n;
                }
                n -= run;
                let slide = rd64(g + WINDOW);
                while run != 0 {
                    wr8(slide + w as u64, rd8(slide + d as u64));
                    w += 1;
                    d += 1;
                    run -= 1;
                }
                if w == WINDOW_SIZE {
                    wr32(g + HELD, w);
                    fn_2f420();
                    w = 0;
                }
                if n == 0 {
                    break;
                }
            }
        }
        wr32(g + BIT_COUNT, k);
        wr32(g + BIT_BUF, b);
        wr32(g + HELD, w);
        0
    }
}

/// 0x2ea18: inflate: a fixed-Huffman block: builds the literal/length table (288 lengths, 8 bits up to 143, 9 to 255, 7 to 279, 8 after)
/// and the 30-code distance table (5 bits each) with 0x2e3b4, then decodes with 0x2de40.
#[unsafe(export_name = "rb_fn_2ea18")]
#[unsafe(link_section = ".text.fn_2ea18")]
#[inline(never)]
pub unsafe extern "C" fn inflate_fixed_block() -> i64 {
    unsafe {
        let mut lens = core::mem::MaybeUninit::<[u32; 288]>::uninit();
        let l = lens.as_mut_ptr() as *mut u32;
        let mut bl: u32 = 7;
        let mut bd: u32 = 5;
        let mut tl = core::mem::MaybeUninit::<u64>::uninit();
        let mut td = core::mem::MaybeUninit::<u64>::uninit();
        fill(l, 0, 144, 8);
        fill(l, 144, 256, 9);
        fill(l, 256, 280, 7);
        fill(l, 280, 288, 8);
        let r = fn_2e3b4(l as u64, 288, 257, LEN_BASE, LEN_EXTRA, tl.as_mut_ptr() as u64, &mut bl as *mut u32 as u64);
        if r != 0 {
            return if r < 0 { r } else { -2 };
        }
        fill(l, 0, 30, 5);
        let r = fn_2e3b4(l as u64, 30, 0, DIST_BASE, DIST_EXTRA, td.as_mut_ptr() as u64, &mut bd as *mut u32 as u64);
        if r < 0 {
            return r;
        }
        decode_codes(tl.as_ptr().read_volatile(), td.as_ptr().read_volatile(), core::ptr::read_volatile(&bl), core::ptr::read_volatile(&bd))
    }
}

/// 0x2eb64: inflate: a stored block: drops the bits up to the next byte boundary, reads the 16-bit length and its complement (-2 when they
/// disagree) and copies that many input bytes to the window, flushing it (0x2f420) each time it fills.
#[unsafe(export_name = "rb_fn_2eb64")]
#[unsafe(link_section = ".text.fn_2eb64")]
#[inline(never)]
pub unsafe extern "C" fn inflate_stored_block() -> i64 {
    unsafe {
        let g = base();
        let mut k = rd32(g + BIT_COUNT);
        let mut w = rd32(g + HELD);
        let skip = k & 7;
        let mut b = rd32(g + BIT_BUF).wrapping_shr(skip);
        k -= skip;
        need(g, &mut b, &mut k, 16);
        let n = b & 0xFFFF;
        b >>= 16;
        k -= 16;
        need(g, &mut b, &mut k, 16);
        if n != !b & 0xFFFF {
            return -2;
        }
        b >>= 16;
        k -= 16;
        for _ in 0..n {
            need(g, &mut b, &mut k, 8);
            wr8(rd64(g + WINDOW) + w as u64, b as u8);
            w += 1;
            if w == WINDOW_SIZE {
                wr32(g + HELD, w);
                fn_2f420();
                w = 0;
            }
            b >>= 8;
            k -= 8;
        }
        wr32(g + BIT_COUNT, k);
        wr32(g + BIT_BUF, b);
        wr32(g + HELD, w);
        0
    }
}

/// 0x2f4b0: inflate: reads a block's last-block bit (stored at `last`) and two type bits and runs a stored (0x2eb64), fixed (0x2ea18) or
/// dynamic (0x2ed64) block, then gives back the table memory the block took (the word at +23360). -2 for the unused type 3.
#[unsafe(export_name = "rb_fn_2f4b0")]
#[unsafe(link_section = ".text.fn_2f4b0")]
#[inline(never)]
pub unsafe extern "C" fn read_block(last: *mut u32) -> i64 {
    unsafe {
        let g = base();
        let mut k = rd32(g + BIT_COUNT);
        let mut b = rd32(g + BIT_BUF);
        need(g, &mut b, &mut k, 1);
        wr32(last as u64, b & 1);
        b >>= 1;
        k -= 1;
        need(g, &mut b, &mut k, 2);
        let kind = b & 3;
        b >>= 2;
        wr32(g + BIT_BUF, b);
        let heap = rd64(g + HEAP_TOP);
        k -= 2;
        wr32(g + BIT_COUNT, k);
        let r = if kind == 2 {
            fn_2ed64()
        } else if kind == 0 {
            fn_2eb64()
        } else if kind == 1 {
            fn_2ea18()
        } else {
            -2
        };
        wr64(g + HEAP_TOP, heap);
        r
    }
}
