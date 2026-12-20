//! The decompressor subsystem (see subsystems.tsv): the block decoders of the gzip stream the PROM inflates (the base I/O PROM).
//! Scenarios are in tools/promdiff/scenarios_ip35_decompress_1.py, _r8.py and scenarios_ip35_diag_h5.py (the dynamic block).

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd8, rd16, rd32, rd64, wr8, wr32, wr64, SgiPtr as _, SgiPtrMut as _};

/// The decompressor's state block, as the PROM forms the address: the mapped flash window plus the end of the payload.
const G: u64 = 0xC000_0000_1FD6_86A8;
const WINDOW: u64 = 23344;
const HELD: u64 = 23352;
const HEAP_TOP: u64 = 23360;
const HEAP_END: u64 = 23368;
const GET_BYTE: u64 = 23376;
const SINK: u64 = 23384;
const OUT_LEN: u64 = 23392;
const BIT_BUF: u64 = 23396;
const BIT_COUNT: u64 = 23400;

/// Tables in the string pool: length bases and extra bits, distance bases and extra bits, and the low-bits masks.
const LEN_BASE: u64 = 0xC000_0000_1FD3_A1B8;
const LEN_EXTRA: u64 = 0xC000_0000_1FD3_A1F8;
const DIST_BASE: u64 = 0xC000_0000_1FD3_A238;
const DIST_EXTRA: u64 = 0xC000_0000_1FD3_A278;
const MASKS: u64 = 0xC000_0000_1FD3_A2B8;

/// The running CRC-32 word and the 256-entry table it indexes, which lies before the masks.
const CRC_STATE: u64 = 0xC000_0000_1FD3_A2E0;
const CRC_TABLE: u64 = 0xC000_0000_1FD3_9D68;

/// The string pool: the two gzip magic bytes, then the error texts.
const POOL: u64 = 0xC000_0000_1FC6_EFA8;
const MAGIC: u64 = POOL + 24536;

/// The mapped flash window; an offset into the PROM payload added to it is the address the PROM uses.
const FLASH: u64 = 0xC000_0000_1FC0_0000;

const WINDOW_SIZE: u32 = 0x8000;

unsafe extern "C" {
    fn fn_2f974(get_byte: u64, sink: u64, window: u64, size: u64) -> u64;
    fn fn_3c954() -> u64;
    fn fn_3c93c(byte: u64);
    fn fn_2f864(code: u64) -> u64;
    fn fn_2f744(buf: u64, len: u64) -> u64;
    fn fn_64be8(dst: u64, src: u64, len: u64);
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_2e3b4(lengths: u64, n: u64, simple: u64, base: u64, extra: u64, table: u64, bits: u64) -> i64;
    fn fn_2ea18() -> i64;
    fn fn_2eb64() -> i64;
    fn fn_2ed64() -> i64;
    fn fn_2f420();
    fn fn_2f648() -> i64;
    fn fn_2f4b0(last: *mut u32) -> i64;
    fn fn_2f6ac(buf: u64, len: u64) -> i64;
}

/// An address in a register the compiler cannot see through, so each field is one displacement off it
/// (as in SGI's code) rather than a constant formed again for every access.
#[inline(always)]
unsafe fn anchor(addr: u64) -> u64 {
    let mut a = addr;
    unsafe { asm!("/* {0} */", inout(reg) a, options(pure, nomem, nostack, preserves_flags)) };
    a
}

#[inline(always)]
unsafe fn base() -> u64 {
    unsafe { anchor(G) }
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
        unsafe { crate::hw::sgi_write(l.add(i), v) };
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
        let mut bl: u32 = crate::c32!(7);
        let mut bd: u32 = crate::c32!(5);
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
        decode_codes(tl.as_ptr().sgi_read(), td.as_ptr().sgi_read(), crate::hw::sgi_read(&bl), crate::hw::sgi_read(&bd))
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

/// The order the code-length code lengths arrive in.
const BORDER: u64 = 0xC000_0000_1FD3_A168;

/// 0x2ed64: inflate: a dynamic-Huffman block: reads the three counts, the code-length code lengths and the run-length coded literal/length
/// and distance lengths, builds the three tables with 0x2e3b4 (a failure is returned, or -2 when it is not negative) and decodes with 0x2de40.
#[unsafe(export_name = "rb_fn_2ed64")]
#[unsafe(link_section = ".text.fn_2ed64")]
#[inline(never)]
pub unsafe extern "C" fn inflate_dynamic_block() -> i64 {
    unsafe {
        let g = base();
        let mut lens = MaybeUninit::<[u32; 316]>::uninit();
        let l = lens.as_mut_ptr() as *mut u32;
        let mut bl: u32 = crate::c32!(7);
        let mut bd: u32 = crate::c32!(6);
        let mut tl = MaybeUninit::<u64>::uninit();
        let mut td = MaybeUninit::<u64>::uninit();
        let mut k = rd32(g + BIT_COUNT);
        let mut b = rd32(g + BIT_BUF);
        need(g, &mut b, &mut k, 5);
        let nl = (b & 0x1F) + 257;
        b >>= 5;
        k -= 5;
        need(g, &mut b, &mut k, 5);
        let nd = (b & 0x1F) + 1;
        b >>= 5;
        k -= 5;
        need(g, &mut b, &mut k, 4);
        let nb = (b & 0xF) + 4;
        b >>= 4;
        k -= 4;
        if nl > 286 || nd > 30 {
            return -2;
        }
        let mut j = 0;
        while j < nb {
            need(g, &mut b, &mut k, 3);
            wr32(l as u64 + 4 * rd32(BORDER + 4 * j as u64) as u64, b & 7);
            b >>= 3;
            k -= 3;
            j += 1;
        }
        while j < 19 {
            wr32(l as u64 + 4 * rd32(BORDER + 4 * j as u64) as u64, 0);
            j += 1;
        }
        let r = fn_2e3b4(l as u64, 19, 19, 0, 0, tl.as_mut_ptr() as u64, &mut bl as *mut u32 as u64);
        if r != 0 {
            return if r < 0 { r } else { -2 };
        }
        let n = nl + nd;
        let m = mask(crate::hw::sgi_read(&bl));
        let mut i = 0u32;
        let mut prev = 0u32;
        while i < n {
            need(g, &mut b, &mut k, crate::hw::sgi_read(&bl));
            let t = tl.as_ptr().sgi_read() + (((b & m) as u64) << 4);
            td.as_mut_ptr().sgi_write(t);
            let used = rd8(t + 1) as u32;
            b = b.wrapping_shr(used);
            k -= used;
            let code = rd16(t + 8) as u32;
            if code < 16 {
                prev = code;
                wr32(l as u64 + 4 * i as u64, code);
                i += 1;
                continue;
            }
            let (bits, add, val) = if code == 16 {
                (2, 3, prev)
            } else if code == 17 {
                (3, 3, 0)
            } else {
                (7, 11, 0)
            };
            need(g, &mut b, &mut k, bits);
            let run = (b & mask(bits)) + add;
            b >>= bits;
            k -= bits;
            if i + run > n {
                return -2;
            }
            fill(l, i as usize, (i + run) as usize, val);
            i += run;
            if code != 16 {
                prev = 0;
            }
        }
        wr32(g + BIT_COUNT, k);
        wr32(g + BIT_BUF, b);
        crate::hw::sgi_write(&mut bl, 9);
        let r = fn_2e3b4(l as u64, nl as u64, 257, LEN_BASE, LEN_EXTRA, tl.as_mut_ptr() as u64, &mut bl as *mut u32 as u64);
        if r != 0 {
            return if r < 0 { r } else { -2 };
        }
        let r = fn_2e3b4(l as u64 + 4 * nl as u64, nd as u64, 0, DIST_BASE, DIST_EXTRA, td.as_mut_ptr() as u64, &mut bd as *mut u32 as u64);
        if r != 0 {
            return if r < 0 { r } else { -2 };
        }
        decode_codes(tl.as_ptr().sgi_read(), td.as_ptr().sgi_read(), crate::hw::sgi_read(&bl), crate::hw::sgi_read(&bd))
    }
}

/// 0x2f648: inflate: the block loop: clears the bit buffer, bit count and held bytes, reads blocks (0x2f4b0) until one fails (that result
/// is returned) or the last one is read, then flushes the window (0x2f420).
/// Overflow code: 4 bytes over SGI's, because the compiler keeps the address of `last` in a saved register.
#[unsafe(export_name = "rb_fn_2f648")]
#[unsafe(link_section = ".text.ovf.fn_2f648")]
#[inline(never)]
pub unsafe extern "C" fn inflate_blocks() -> i64 {
    unsafe {
        let g = base();
        wr32(g + BIT_BUF, 0);
        wr32(g + BIT_COUNT, 0);
        wr32(g + HELD, 0);
        let mut last = MaybeUninit::<u32>::uninit();
        loop {
            let r = fn_2f4b0(last.as_mut_ptr());
            if r != 0 {
                return r;
            }
            if crate::hw::sgi_read(last.as_ptr()) != 0 {
                break;
            }
        }
        fn_2f420();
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

/// 0x2f6ac: folds `len` bytes at `buf` into the running CRC-32 word (no buffer restarts it); returns the complemented CRC, sign-extended
/// from 32 bits.
#[unsafe(export_name = "rb_fn_2f6ac")]
#[unsafe(link_section = ".text.fn_2f6ac")]
#[inline(never)]
pub unsafe extern "C" fn crc_update(buf: u64, mut len: u64) -> i64 {
    unsafe {
        let s = anchor(CRC_STATE);
        let mut crc: u32 = !0;
        if buf != 0 {
            crc = rd32(s);
            let mut p = buf;
            while len != 0 {
                crc = rd32(s - (CRC_STATE - CRC_TABLE) + 4 * ((rd8(p) as u32 ^ crc) & 0xFF) as u64) ^ (crc >> 8);
                p += 1;
                len -= 1;
            }
        }
        wr32(s, crc);
        !crc as i32 as i64
    }
}

/// 0x2f864: the text of an inflate result: 0 none, -1 bad magic, -2 bad data, -3 out of memory, -4 CRC, -5 length mismatch, else unknown.
#[unsafe(export_name = "rb_fn_2f864")]
#[unsafe(link_section = ".text.fn_2f864")]
#[inline(never)]
pub unsafe extern "C" fn decompress_error_text(code: i64) -> u64 {
    // The seven texts sit at these offsets from the first, in 8-byte units, one nibble each (a table in `.rodata` has no place in the PROM).
    const UNITS: u64 = 0xFC97520;
    let slot = if (-5..=0).contains(&code) { code.wrapping_neg() as u32 } else { 6 };
    POOL + 24544 + (((UNITS >> (4 * slot)) & 15) << 3)
}

/// The next input byte as the callback returns it, all 64 bits.
#[inline(always)]
unsafe fn next_input(g: u64) -> u64 {
    unsafe {
        let f: unsafe extern "C" fn() -> u64 = core::mem::transmute(rd64(g + GET_BYTE));
        f()
    }
}

/// 0x2f974: inflates a gzip stream: header (-1 bad magic, -2 method not 8 with a flag set), the blocks (0x2f648, its failure returned),
/// then the trailer's CRC (-4) and length (-5); -3 for a window under 64 KiB, else the length. `window` also holds the table memory.
#[unsafe(export_name = "rb_fn_2f974")]
#[unsafe(link_section = ".text.fn_2f974")]
#[inline(never)]
pub unsafe extern "C" fn inflate_stream(get_byte: u64, sink: u64, window: u64, size: i64) -> i64 {
    unsafe {
        let g = base();
        wr64(g + HEAP_TOP, window + 0x10000);
        wr64(g + WINDOW, window);
        wr64(g + HEAP_END, window + size as u64);
        if size < 0x10000 {
            return -3;
        }
        wr32(g + HELD, 0);
        wr32(g + OUT_LEN, 0);
        wr64(g + SINK, sink);
        wr64(g + GET_BYTE, get_byte);
        let m0 = next_input(g) as u8;
        let m1 = next_input(g) as u8;
        if rd8(MAGIC) != m0 || rd8(MAGIC + 1) != m1 {
            return -1;
        }
        let method = next_input(g);
        let flags = next_input(g) as u8;
        if method != 8 && flags != 0 {
            return -2;
        }
        for _ in 0..6 {
            next_input(g);
        }
        if flags & 2 != 0 {
            next_input(g);
            next_input(g);
        }
        if flags & 4 != 0 {
            let lo = next_input(g);
            let hi = next_input(g);
            for _ in 0..lo | (hi << 8) {
                next_input(g);
            }
        }
        if flags & 8 != 0 {
            while next_input(g) != 0 {}
        }
        if flags & 16 != 0 {
            while next_input(g) != 0 {}
        }
        fn_2f6ac(0, 0);
        let r = fn_2f648();
        if r != 0 {
            return r;
        }
        let mut k = rd32(g + BIT_COUNT);
        let mut b = rd32(g + BIT_BUF);
        b = b.wrapping_shr(k & 7);
        k -= k & 7;
        let mut tail = [0u8; 8];
        for byte in tail.iter_mut() {
            if k >= 8 {
                *byte = b as u8;
                b >>= 8;
                k -= 8;
            } else {
                *byte = next_input(g) as u8;
            }
        }
        let crc = i32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]);
        let len = u32::from_le_bytes([tail[4], tail[5], tail[6], tail[7]]);
        if fn_2f6ac(tail.as_ptr() as u64, 0) != crc as i64 {
            return -4;
        }
        if rd32(g + OUT_LEN) != len {
            return -5;
        }
        len as i32 as i64
    }
}

/// Writes a 16-byte table entry (kind and bit count, then a value or subtable pointer), the second doubleword first as SGI's copy does.
#[inline(always)]
unsafe fn put_entry(at: u64, e: u32, b: u32, v: u64) {
    unsafe {
        wr64(at + 8, v);
        wr64(at, (e as u64) << 56 | (b as u64) << 48);
    }
}

/// 0x2e3b4: inflate: builds a decoding table from `n` code lengths (0 to 16) at `lens`; values from `s` up take `base` and `extra`, the
/// rest are literals. `*bits` is clamped to the lengths present. Returns 1 if incomplete, -2 if over-subscribed, -3 when the heap is out.
#[unsafe(export_name = "rb_fn_2e3b4")]
#[unsafe(link_section = ".text.fn_2e3b4")]
#[inline(never)]
pub unsafe extern "C" fn build_table(lens: *const i32, n: i32, s: u32, base: *const u16, extra: *const u16, table: u64, bits: u64) -> i64 {
    unsafe {
        let g = anchor(G);
        let mut c = core::mem::MaybeUninit::<[i32; 17]>::uninit();
        let c = c.as_mut_ptr() as *mut i32;
        let mut x = core::mem::MaybeUninit::<[i32; 17]>::uninit();
        let x = x.as_mut_ptr() as *mut i32;
        let mut v = core::mem::MaybeUninit::<[i32; 288]>::uninit();
        let v = v.as_mut_ptr() as *mut i32;
        let mut u = core::mem::MaybeUninit::<[u64; 16]>::uninit();
        let u = u.as_mut_ptr() as *mut u64;
        fill(c as *mut u32, 0, 17, 0);
        let end_lens = lens.offset(n as isize);
        let mut lp = lens;
        while lp != end_lens {
            let ci = c.offset(crate::hw::sgi_get(lp) as isize);
            crate::hw::sgi_put(ci, crate::hw::sgi_get(ci) + 1);
            lp = lp.add(1);
        }
        if crate::hw::sgi_get(c) == n {
            wr32(bits, 0);
            wr64(table, 0);
            return 0;
        }
        let mut l = rd32(bits) as i32;
        let mut kmin: i32 = 1;
        while kmin < 17 && crate::hw::sgi_get(c.offset(kmin as isize)) == 0 {
            kmin += 1;
        }
        let mut kmax: i32 = 16;
        while kmax != 0 && crate::hw::sgi_get(c.offset(kmax as isize)) == 0 {
            kmax -= 1;
        }
        if (l as u32) < kmin as u32 {
            l = kmin;
        }
        if l as u32 > kmax as u32 {
            l = kmax;
        }
        wr32(bits, l as u32);
        let mut y = 1i32.wrapping_shl(kmin as u32);
        let mut j = kmin;
        while j < kmax {
            y -= crate::hw::sgi_get(c.offset(j as isize));
            if y < 0 {
                return -2;
            }
            j += 1;
            y <<= 1;
        }
        y -= crate::hw::sgi_get(c.offset(kmax as isize));
        if y < 0 {
            return -2;
        }
        crate::hw::sgi_put(c.offset(kmax as isize), crate::hw::sgi_get(c.offset(kmax as isize)) + y);
        crate::hw::sgi_put(x, 0);
        crate::hw::sgi_put(x.add(1), 0);
        let mut acc = 0;
        let mut k = 1;
        while k < kmax {
            acc += crate::hw::sgi_get(c.offset(k as isize));
            k += 1;
            crate::hw::sgi_put(x.offset(k as isize), acc);
        }
        let mut i = 0;
        lp = lens;
        while lp != end_lens {
            let len = crate::hw::sgi_get(lp) as isize;
            if len != 0 {
                let xl = crate::hw::sgi_get(x.offset(len));
                crate::hw::sgi_put(v.offset(xl as isize), i);
                crate::hw::sgi_put(x.offset(len), xl + 1);
            }
            lp = lp.add(1);
            i += 1;
        }
        let (mut i, mut h, mut w) = (0u32, -1i32, -l);
        let mut p = v;
        let (mut heap, end) = (rd64(g + HEAP_TOP), rd64(g + HEAP_END));
        let (mut q, mut z) = (0u64, 0u32);
        let mut t = table;
        let mut rv = 0u64;
        k = kmin;
        while k <= kmax {
            let mut a = crate::hw::sgi_get(c.offset(k as isize));
            while a != 0 {
                a -= 1;
                let mut grew = false;
                while k > w + l {
                    h += 1;
                    w += l;
                    z = (kmax - w) as u32;
                    if z > l as u32 {
                        z = l as u32;
                    }
                    let mut j = k - w;
                    let mut f = 1i32.wrapping_shl(j as u32);
                    if f > a + 1 {
                        f -= a + 1;
                        let mut xp = k as isize;
                        loop {
                            j += 1;
                            if j as u32 >= z {
                                break;
                            }
                            f <<= 1;
                            xp += 1;
                            if f <= crate::hw::sgi_get(c.offset(xp)) {
                                break;
                            }
                            f -= crate::hw::sgi_get(c.offset(xp));
                        }
                    }
                    z = 1u32.wrapping_shl(j as u32);
                    let top = heap + ((z + 1) << 4) as u64;
                    if end < top {
                        wr64(g + HEAP_TOP, top);
                        return -3;
                    }
                    let hdr = heap;
                    heap = top;
                    grew = true;
                    q = hdr + 16;
                    wr64(t, q);
                    crate::hw::sgi_put(u.offset(h as isize), q);
                    wr64(hdr + 8, 0);
                    t = hdr + 8;
                    if h != 0 {
                        crate::hw::sgi_put(x.offset(h as isize), i as i32);
                        rv = q;
                        let at = crate::hw::sgi_get(u.offset(h as isize - 1)) + (i.wrapping_shr((w - l) as u32) as u64) * 16;
                        put_entry(at, 16 + j as u32, l as u32, rv);
                    }
                }
                if grew {
                    wr64(g + HEAP_TOP, heap);
                }
                let e;
                if p >= v.offset(n as isize) {
                    e = 99;
                } else if (crate::hw::sgi_get(p) as u32) < s {
                    // A 16-bit value keeps the low 48 bits of the last pointer written, as SGI's entry copy does.
                    e = if crate::hw::sgi_get(p) < 256 { 16 } else { 15 };
                    rv = rv & 0xFFFF_FFFF_FFFF | (crate::hw::sgi_get(p) as u16 as u64) << 48;
                    p = p.add(1);
                } else {
                    let idx = (crate::hw::sgi_get(p) as u32 - s) as i32 as isize;
                    e = crate::hw::sgi_get(extra.offset(idx)) as u32 & 0xFF;
                    rv = rv & 0xFFFF_FFFF_FFFF | (crate::hw::sgi_get(base.offset(idx)) as u64) << 48;
                    p = p.add(1);
                }
                let bw = (k - w) as u32;
                let f = 1u32.wrapping_shl(bw);
                let mut j = i.wrapping_shr(w as u32);
                while j < z {
                    put_entry(q + (j as u64) * 16, e, bw, rv);
                    j += f;
                }
                let mut bit = 1u32.wrapping_shl((k - 1) as u32);
                while i & bit != 0 {
                    i ^= bit;
                    bit >>= 1;
                }
                i ^= bit;
                while i & 1u32.wrapping_shl(w as u32).wrapping_sub(1) != crate::hw::sgi_get(x.offset(h as isize)) as u32 {
                    h -= 1;
                    w -= l;
                }
            }
            k += 1;
        }
        if y == 0 || kmax == 1 {
            return 0;
        }
        1
    }
}

/// 0x2fd9c: Copies a stored section into place and checks it. `ent` is the 128-byte entry `idx` of a table at `base`: its
/// source (the offset at +0x98 from `base`, unless `src` is given), destination (+0xa8, unless `dst` is given), method (+0x90, low
/// three bits: 0 stored, 3 deflate) and sizes and checksum (+0xb0, +0xc0). Stored is copied in whole doublewords (0x64be8);
/// deflate is inflated (0x2f974) with `a5`, `a6` handed on. Prints and gives -1 for another method, a failed inflate (with
/// its error text, 0x2f864) or a byte sum (0x2f744) other than the expected (both values shown); else 0.
#[unsafe(export_name = "rb_fn_2fd9c")]
#[unsafe(link_section = ".text.fn_2fd9c")]
#[inline(never)]
pub unsafe extern "C" fn copy_in_and_verify(base: u64, idx: u64, src: u64, dst: u64, a5: u64, a6: u64) -> u64 {
    unsafe {
        let ent = base + (idx << 7);
        let src = if src == 0 { rd64(ent + 0x98) + base } else { src };
        let dst = if dst == 0 { rd64(ent + 0xa8) } else { dst };
        match rd64(ent + 0x90) & 7 {
            0 => fn_64be8(dst, src, (rd64(ent + 0xb0) + 7) & !7),
            3 => {
                wr64(G + 23336, dst);
                wr32(G + 23328, 0);
                wr64(G + 23312, src);
                let got = fn_2f974(fn_3c954 as usize as u64, fn_3c93c as usize as u64, a5, a6 as i32 as i64 as u64);
                if (got as i64) < 0 {
                    fn_680cc(POOL + 24320, fn_2f864(got));
                    return u64::MAX;
                }
            }
            _ => {
                fn_680cc(POOL + 24344);
                return u64::MAX;
            }
        }
        let sum = fn_2f744(dst, rd64(ent + 0xb0));
        let want = rd64(ent + 0xc0);
        if want != sum {
            fn_680cc(POOL + 24384);
            fn_680cc(POOL + 24432, want, sum);
            return u64::MAX;
        }
        0
    }
}

/// 0x2f420: the decompressor's output flush: runs the checksum (0x2f6ac) over the bytes held in the window, hands each to the sink
/// callback, adds the count to the running output length and empties the window. Does nothing when no byte is held.
/// Overflow code: 20 bytes over SGI's, whose compiler fills the call's delay slot with a prologue store and keeps the window length in a register.
#[unsafe(export_name = "rb_fn_2f420")]
#[unsafe(link_section = ".text.ovf.fn_2f420")]
#[inline(never)]
pub unsafe extern "C" fn flush_output() {
    unsafe {
        let g = base();
        let held = (g + HELD) as *const i32;
        let out_len = (g + OUT_LEN) as *const i32;
        let window = (g + WINDOW) as *const u64;
        if crate::hw::sgi_get(held) == 0 {
            return;
        }
        fn_2f6ac(crate::hw::sgi_get(window), crate::hw::sgi_get(held) as u64);
        let mut i = 0i64;
        while (i as u64) < crate::hw::sgi_get(held) as u64 {
            let sink: unsafe extern "C" fn(u64) = core::mem::transmute(rd64(g + SINK));
            sink(*((crate::hw::sgi_get(window)).wrapping_add(i as u64) as *const u8) as u64);
            i += 1;
        }
        let n = crate::hw::sgi_get(held);
        let total = (crate::hw::sgi_get(out_len)).wrapping_add(n);
        wr32(g + HELD, 0);
        wr32(g + OUT_LEN, total as u32);
    }
}
