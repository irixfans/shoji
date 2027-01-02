//! Shared no_std SHJP v1 / LZMA1, JBIG, and ADPCM chime decoder for all SGI MIPS families.
//! Host builds expose bit-exact reference decoders; MIPS builds link the assembly core.
#![no_std]
#![cfg_attr(any(target_arch = "mips", target_arch = "mips64"), feature(asm_experimental_arch))]

#[cfg(any(target_arch = "mips", target_arch = "mips64"))]
pub mod mips_asm;

pub const MODE_LZMA1: u8 = 0x00;
pub const MODE_SHJP1: u8 = 0x01;

pub const FLAG_FAST_RATE: u8 = 1 << 0;
pub const FLAG_FAR_DELTA: u8 = 1 << 1;
pub const FLAG_PREV_OP: u8 = 1 << 2;
pub const FLAGS_KNOWN: u8 = FLAG_FAST_RATE | FLAG_FAR_DELTA | FLAG_PREV_OP;

pub const IS_MATCH: usize = 0;
pub const IS_REP: usize = IS_MATCH + 192;
pub const IS_REP_G0: usize = IS_REP + 12;
pub const IS_REP_G1: usize = IS_REP_G0 + 12;
pub const IS_REP_G2: usize = IS_REP_G1 + 12;
pub const IS_REP0_LONG: usize = IS_REP_G2 + 12;
pub const POS_SLOT: usize = IS_REP0_LONG + 192;
pub const SPEC_POS: usize = POS_SLOT + 256;
pub const ALIGN: usize = SPEC_POS + 128;
pub const LEN_CODER: usize = ALIGN + 16;
pub const REP_LEN: usize = LEN_CODER + 514;
pub const LITERAL: usize = REP_LEN + 514;

pub const PLAIN_PROBS: usize = LITERAL + 0x300 * 8;
pub const SHJP_PROBS_21: usize = LITERAL + 0x300 * 21;
pub const SHJP_PROBS_28: usize = LITERAL + 0x300 * 28;
pub const HEADER_TABLES_BYTES: usize = 256 + 64;
/// Total scratch bytes needed at `probs`: 28 literal trees + 320-byte header table copy.
pub const MAX_SCRATCH_BYTES: usize = SHJP_PROBS_28 * 2 + HEADER_TABLES_BYTES;

pub const RC_OK: i32 = 0;
pub const RC_ERR: i32 = -1;

/// ABI shared between Rust callers, host reference decoder, and hand-written MIPS assembly.
/// With `lane_xor != 0`, `in_ptr` and the input backing buffer must be `(lane_xor + 1)`-byte aligned and padded.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DecodeArgs {
    pub in_ptr: usize,
    pub in_end: usize,
    pub out_ptr: usize,
    pub limit: usize,
    pub probs: usize,
    pub preset: usize,
    pub ring_mask: usize,
    pub lane_xor: usize,
    pub tables_buf: usize,
    pub tick_fn: usize,
    pub tick_ctx: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct JbigArgs {
    pub in_ptr: usize,
    pub in_end: usize,
    pub lane_xor: usize,
    pub out_ptr: usize,
    pub width: usize,
    pub height: usize,
    pub row_bytes: usize,
    pub rate: usize,
    pub probs: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ChimeArgs {
    pub in_ptr: usize,
    pub in_end: usize,
    pub lane_xor: usize,
    pub out_ptr: usize,
    pub len: usize,
    pub probs: usize,
}

/// Literal tree index for lane 1..3 from the 256-byte operand table, shifted past lane-0 trees.
#[inline(always)]
pub fn word_class(lane: usize, labels: u8, prev_op: bool, prev_class: u8) -> usize {
    let base = if prev_op { 8 } else { 1 };
    match lane {
        0 => if prev_op { (prev_class & 7) as usize } else { 0 },
        1 => base + (labels as usize & 7),
        2 => base + 8 + ((labels as usize >> 3) & 3),
        _ => base + 12 + (labels as usize >> 5),
    }
}

/// Adler-32 checksum over `data`.
pub fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a += byte as u32;
        if a >= 65521 { a -= 65521; }
        b += a;
        if b >= 65521 { b -= 65521; }
    }
    (b << 16) | a
}

/// Byte-swap 32-bit words in place (`words` elements starting at `ptr`).
///
/// # Safety
/// `ptr` must be 4-byte aligned and valid for reads and writes of `words` elements.
pub unsafe fn swap32_in_place(ptr: *mut u32, words: usize) {
    for i in 0..words {
        unsafe {
            let p = ptr.add(i);
            p.write_volatile(p.read_volatile().swap_bytes());
        }
    }
}

struct RefRc {
    range: u32,
    code: u32,
    in_ptr: usize,
    in_end: usize,
    lane_xor: usize,
    rate: u32,
    short: bool,
}

impl RefRc {
    #[inline(always)]
    unsafe fn read_byte(&mut self) -> u32 {
        if self.in_ptr >= self.in_end {
            self.short = true;
            return 0;
        }
        let b = unsafe { *((self.in_ptr ^ self.lane_xor) as *const u8) };
        self.in_ptr += 1;
        b as u32
    }

    #[inline(always)]
    unsafe fn norm(&mut self) {
        if self.range < (1 << 24) {
            self.range <<= 8;
            self.code = (self.code << 8) | unsafe { self.read_byte() };
        }
    }

    #[inline(always)]
    unsafe fn bit(&mut self, p: *mut u16) -> usize {
        unsafe {
            self.norm();
            let pv = *p as u32;
            let bound = (self.range >> 11) * pv;
            if self.code < bound {
                self.range = bound;
                *p = (pv + ((2048 - pv) >> self.rate)) as u16;
                0
            } else {
                self.range -= bound;
                self.code -= bound;
                *p = (pv - (pv >> self.rate)) as u16;
                1
            }
        }
    }

    #[inline(always)]
    unsafe fn direct(&mut self, n: u32) -> u32 {
        let mut v = 0u32;
        for _ in 0..n {
            unsafe { self.norm() };
            self.range >>= 1;
            self.code = self.code.wrapping_sub(self.range);
            let t = 0u32.wrapping_sub(self.code >> 31);
            self.code = self.code.wrapping_add(self.range & t);
            v = (v << 1).wrapping_add(t).wrapping_add(1);
        }
        v
    }

    #[inline(always)]
    unsafe fn tree(&mut self, p: *mut u16, n: u32) -> usize {
        let mut m = 1usize;
        for _ in 0..n {
            m = (m << 1) + unsafe { self.bit(p.add(m)) };
        }
        m - (1 << n)
    }

    #[inline(always)]
    unsafe fn tree_rev(&mut self, p: *mut u16, n: u32) -> usize {
        let mut m = 1usize;
        let mut sym = 0usize;
        for i in 0..n {
            let b = unsafe { self.bit(p.add(m)) };
            m = (m << 1) + b;
            sym |= b << i;
        }
        sym
    }

    #[inline(always)]
    unsafe fn len(&mut self, p: *mut u16, pos_state: usize) -> usize {
        unsafe {
            if self.bit(p) == 0 {
                return self.tree(p.add(2 + pos_state * 8), 3);
            }
            if self.bit(p.add(1)) == 0 {
                return 8 + self.tree(p.add(2 + 128 + pos_state * 8), 3);
            }
            16 + self.tree(p.add(2 + 256), 8)
        }
    }
}

/// Reference `no_std` decoder matching `mips_asm::shjp_decode_mips` bit-for-bit.
/// Returns `RC_OK` (0) on exact decode or `RC_ERR` (-1) on invalid/truncated input.
///
/// # Safety
/// Every pointer in `args` must cover its declared input, output, probability, and table span.
pub unsafe fn decode_ref(args: &DecodeArgs, consumed: Option<&mut usize>) -> i32 {
    if args.in_ptr >= args.in_end || args.preset > args.limit || args.probs & 1 != 0 {
        return RC_ERR;
    }
    let start_in = args.in_ptr;
    let mut rc = RefRc {
        range: 0xffff_ffff,
        code: 0,
        in_ptr: args.in_ptr,
        in_end: args.in_end,
        lane_xor: args.lane_xor,
        rate: 5,
        short: false,
    };

    let mode = unsafe { *((args.in_ptr ^ args.lane_xor) as *const u8) };
    let (trained, prev_op, far_delta, threshold, nprobs);
    let tables_ptr = if args.tables_buf != 0 {
        args.tables_buf as *mut u8
    } else {
        (args.probs + SHJP_PROBS_28 * 2) as *mut u8
    };

    if mode == MODE_LZMA1 {
        trained = false;
        prev_op = false;
        far_delta = false;
        threshold = usize::MAX;
        nprobs = PLAIN_PROBS;
    } else if mode == MODE_SHJP1 {
        trained = true;
        unsafe { rc.read_byte() };
        let flags = unsafe { rc.read_byte() } as u8;
        let thresh_8k = unsafe { rc.read_byte() } as usize;
        if rc.short || (flags & !FLAGS_KNOWN) != 0 {
            return RC_ERR;
        }
        rc.rate = if flags & FLAG_FAST_RATE != 0 { 4 } else { 5 };
        far_delta = flags & FLAG_FAR_DELTA != 0;
        prev_op = flags & FLAG_PREV_OP != 0;
        threshold = if far_delta { thresh_8k << 13 } else { usize::MAX };
        nprobs = if prev_op { SHJP_PROBS_28 } else { SHJP_PROBS_21 };
        let table_bytes = if prev_op { 320 } else { 256 };
        for i in 0..table_bytes {
            let b = unsafe { rc.read_byte() } as u8;
            unsafe { *tables_ptr.add(i) = b };
        }
        if rc.short {
            return RC_ERR;
        }
    } else {
        return RC_ERR;
    }

    let probs = args.probs as *mut u16;
    for i in 0..nprobs {
        unsafe { *probs.add(i) = 1024 };
    }
    for _ in 0..5 {
        rc.code = (rc.code << 8) | unsafe { rc.read_byte() };
    }
    if rc.short {
        return RC_ERR;
    }

    let out = args.out_ptr as *mut u8;
    let mask = args.ring_mask;
    let mut pos = args.preset;
    let mut last_tick_page = usize::MAX;
    let (mut state, mut rep0, mut rep1, mut rep2, mut rep3) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut anchor = 0usize;

    while pos < args.limit {
        if args.tick_fn != 0 {
            let page = pos >> 12;
            if page != last_tick_page {
                last_tick_page = page;
                let f: unsafe extern "C" fn(usize, usize) = unsafe { core::mem::transmute(args.tick_fn) };
                unsafe { f(args.tick_ctx, pos) };
            }
        }
        let pos_state = pos & 3;
        if unsafe { rc.bit(probs.add(IS_MATCH + (state << 4) + pos_state)) } == 0 {
            let tree_idx = if trained {
                let lane = pos & 3;
                if lane == 0 {
                    if prev_op {
                        let prev_b0 = if pos >= 4 {
                            unsafe { *out.add((pos - 4) & mask) }
                        } else {
                            0
                        };
                        let cls = unsafe { *tables_ptr.add(256 + (prev_b0 >> 2) as usize) };
                        (cls & 7) as usize
                    } else {
                        0
                    }
                } else {
                    let first = unsafe { *out.add((pos & !3) & mask) };
                    let labels = unsafe { *tables_ptr.add(first as usize) };
                    word_class(lane, labels, prev_op, 0)
                }
            } else {
                let prev = if pos > 0 { unsafe { *out.add((pos - 1) & mask) as usize } } else { 0 };
                ((pos & 3) << 1) | (prev >> 7)
            };
            let lit = unsafe { probs.add(LITERAL + 0x300 * tree_idx) };
            let mut sym = 1usize;
            if state >= 7 {
                let mut mb = unsafe { *out.add(pos.wrapping_sub(rep0 + 1) & mask) } as usize;
                let mut offs = 0x100usize;
                while sym < 0x100 {
                    mb <<= 1;
                    let mbit = mb & offs;
                    let b = unsafe { rc.bit(lit.add(offs + mbit + sym)) };
                    sym = (sym << 1) | b;
                    offs &= if b == 0 { !mbit } else { mbit };
                }
            } else {
                while sym < 0x100 {
                    sym = (sym << 1) | unsafe { rc.bit(lit.add(sym)) };
                }
            }
            if rc.short {
                return RC_ERR;
            }
            unsafe { *out.add(pos & mask) = sym as u8 };
            pos += 1;
            state = if state < 4 { 0 } else if state < 10 { state - 3 } else { state - 6 };
            continue;
        }

        let len;
        if unsafe { rc.bit(probs.add(IS_REP + state)) } == 0 {
            rep3 = rep2;
            rep2 = rep1;
            rep1 = rep0;
            len = unsafe { rc.len(probs.add(LEN_CODER), pos_state) };
            state = if state < 7 { 7 } else { 10 };
            let slot_raw = unsafe { rc.tree(probs.add(POS_SLOT + len.min(3) * 64), 6) };
            let (slot, relative) = if far_delta && (44..63).contains(&slot_raw) {
                (slot_raw - 44, true)
            } else {
                (slot_raw, false)
            };
            if slot < 4 {
                rep0 = slot;
            } else {
                let nd = (slot >> 1) as u32 - 1;
                rep0 = (2 | (slot & 1)) << nd;
                if slot < 14 {
                    rep0 += unsafe { rc.tree_rev(probs.add(SPEC_POS + rep0 - slot - 1), nd) };
                } else {
                    rep0 += (unsafe { rc.direct(nd - 4) } as usize) << 4;
                    rep0 += unsafe { rc.tree_rev(probs.add(ALIGN), 4) };
                    if rep0 as u32 == 0xffff_ffff {
                        if rc.short {
                            return RC_ERR;
                        }
                        if let Some(c) = consumed {
                            *c = rc.in_ptr - start_in;
                        }
                        return if pos == args.limit { RC_OK } else { RC_ERR };
                    }
                }
            }
            if far_delta {
                if relative {
                    let words = (rep0 >> 1) ^ (rep0 & 1).wrapping_neg();
                    rep0 = (anchor as u32).wrapping_add((words as u32) << 2) as usize;
                }
                if rep0 >= threshold {
                    anchor = rep0;
                }
            }
        } else {
            if unsafe { rc.bit(probs.add(IS_REP_G0 + state)) } == 0 {
                if unsafe { rc.bit(probs.add(IS_REP0_LONG + (state << 4) + pos_state)) } == 0 {
                    state = if state < 7 { 9 } else { 11 };
                    if rc.short || rep0 >= pos || rep0 > mask {
                        return RC_ERR;
                    }
                    unsafe { *out.add(pos & mask) = *out.add((pos - rep0 - 1) & mask) };
                    pos += 1;
                    continue;
                }
            } else {
                let d;
                if unsafe { rc.bit(probs.add(IS_REP_G1 + state)) } == 0 {
                    d = rep1;
                } else {
                    if unsafe { rc.bit(probs.add(IS_REP_G2 + state)) } == 0 {
                        d = rep2;
                    } else {
                        d = rep3;
                        rep3 = rep2;
                    }
                    rep2 = rep1;
                }
                rep1 = rep0;
                rep0 = d;
            }
            len = unsafe { rc.len(probs.add(REP_LEN), pos_state) };
            state = if state < 7 { 8 } else { 11 };
        }
        if rc.short || rep0 >= pos || rep0 > mask {
            return RC_ERR;
        }
        let n = (len + 2).min(args.limit - pos);
        for _ in 0..n {
            unsafe { *out.add(pos & mask) = *out.add((pos - rep0 - 1) & mask) };
            pos += 1;
        }
    }
    if rc.short {
        return RC_ERR;
    }
    if let Some(c) = consumed {
        *c = rc.in_ptr - start_in;
    }
    RC_OK
}

/// Shared binary range-coded 2D-context 1-bit bitmap decoder (10-pixel causal JBIG template).
/// `probs` needs 1024 `u16` entries (2 KiB).
///
/// # Safety
/// Every pointer in `args` must cover its input, output (`height * row_bytes`), and 2 KiB `probs` span.
pub unsafe fn jbig_decode_ref(args: &JbigArgs) -> i32 {
    if args.width == 0
        || args.height == 0
        || args.row_bytes * 8 < args.width
        || args.in_ptr + 5 > args.in_end
        || args.probs & 1 != 0
    {
        return RC_ERR;
    }
    let probs = args.probs as *mut u16;
    let out = args.out_ptr as *mut u8;
    for i in 0..1024 {
        unsafe { *probs.add(i) = 1024 };
    }
    let mut rc = RefRc {
        range: 0xffff_ffff,
        code: 0,
        in_ptr: args.in_ptr,
        in_end: args.in_end,
        lane_xor: args.lane_xor,
        rate: args.rate as u32,
        short: false,
    };
    for _ in 0..5 {
        rc.code = (rc.code << 8) | unsafe { rc.read_byte() };
    }
    let px = |y: isize, x: isize| -> usize {
        if y < 0 || x < 0 || x >= args.width as isize {
            return 0;
        }
        let b = unsafe { *out.add(y as usize * args.row_bytes + (x as usize >> 3)) };
        ((b >> (7 - (x as usize & 7))) & 1) as usize
    };
    for y in 0..args.height {
        for b in 0..args.row_bytes {
            unsafe { *out.add(y * args.row_bytes + b) = 0 };
        }
        for x in 0..args.width {
            let yi = y as isize;
            let xi = x as isize;
            let ctx = (px(yi - 2, xi - 1) << 9)
                | (px(yi - 2, xi) << 8)
                | (px(yi - 2, xi + 1) << 7)
                | (px(yi - 1, xi - 2) << 6)
                | (px(yi - 1, xi - 1) << 5)
                | (px(yi - 1, xi) << 4)
                | (px(yi - 1, xi + 1) << 3)
                | (px(yi - 1, xi + 2) << 2)
                | (px(yi, xi - 2) << 1)
                | px(yi, xi - 1);
            let bit = unsafe { rc.bit(probs.add(ctx)) };
            if rc.short {
                return RC_ERR;
            }
            if bit != 0 {
                unsafe { *out.add(y * args.row_bytes + (x >> 3)) |= 1 << (7 - (x & 7)) };
            }
        }
    }
    RC_OK
}

/// Shared binary range-coded sign-reflected 4-bit ADPCM chime decoder.
/// `probs` needs 4096 `u16` entries (8 KiB). XORs decoded bytes into `out[0..len]`.
///
/// # Safety
/// Every pointer in `args` must cover its input, `len`-byte output, and 8 KiB `probs` span.
pub unsafe fn chime_decode_ref(args: &ChimeArgs) -> i32 {
    if args.in_ptr + 5 > args.in_end || args.probs & 1 != 0 {
        return RC_ERR;
    }
    let probs = args.probs as *mut u16;
    let out = args.out_ptr as *mut u8;
    for i in 0..4096 {
        unsafe { *probs.add(i) = 1024 };
    }
    let mut rc = RefRc {
        range: 0xffff_ffff,
        code: 0,
        in_ptr: args.in_ptr,
        in_end: args.in_end,
        lane_xor: args.lane_xor,
        rate: 5,
        short: false,
    };
    for _ in 0..5 {
        rc.code = (rc.code << 8) | unsafe { rc.read_byte() };
    }
    let mut history = 0usize;
    for dst in 0..args.len {
        for _ in 0..2 {
            // Rising and falling ADPCM waveforms share probabilities via sign reflection.
            let flip = history & 8;
            let h = if flip != 0 { history ^ 0x8888 } else { history };
            let recent = (h & 7) | ((h >> 1) & 120);
            let signs = 128 | (h & 7) | ((h >> 3) & 24) | ((h >> 6) & 32) | ((h >> 9) & 64);
            let mut node = 1usize;
            while node < 16 {
                let pa = unsafe { probs.add(recent * 16 + node) };
                let pb = unsafe { probs.add(signs * 16 + node) };
                unsafe { rc.norm() };
                let pv = (unsafe { *pa as u32 } + unsafe { *pb as u32 }) >> 1;
                let bound = (rc.range >> 11) * pv;
                let bit = if rc.code < bound {
                    rc.range = bound;
                    0usize
                } else {
                    rc.range -= bound;
                    rc.code -= bound;
                    1usize
                };
                for p in [pa, pb] {
                    let v = unsafe { *p as u32 };
                    unsafe {
                        *p = if bit == 0 {
                            (v + ((2048 - v) >> 5)) as u16
                        } else {
                            (v - (v >> 5)) as u16
                        };
                    }
                }
                node = (node << 1) | bit;
            }
            if rc.short {
                return RC_ERR;
            }
            history = ((history << 4) | ((node & 15) ^ flip)) & 0xffff;
        }
        unsafe { *out.add(dst) ^= history as u8 };
    }
    RC_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_class_layouts_stay_within_table_bounds() {
        for prev_op in [false, true] {
            let max = if prev_op { 28 } else { 21 };
            for labels in 0..=255u8 {
                for prev in 0..8u8 {
                    for lane in 0..4 {
                        assert!(word_class(lane, labels, prev_op, prev) < max);
                    }
                }
            }
        }
    }

    #[test]
    fn adler32_matches_known_vectors() {
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn invalid_mode_and_short_streams_fail_closed() {
        let mut probs = [0u16; SHJP_PROBS_28 + 160];
        let mut out = [0u8; 64];
        let bad = [0x02u8, 0, 0, 0, 0, 0];
        let args = DecodeArgs {
            in_ptr: bad.as_ptr() as usize,
            in_end: bad.as_ptr() as usize + bad.len(),
            out_ptr: out.as_mut_ptr() as usize,
            limit: out.len(),
            probs: probs.as_mut_ptr() as usize,
            preset: 0,
            ring_mask: usize::MAX,
            lane_xor: 0,
            tables_buf: 0,
            tick_fn: 0,
            tick_ctx: 0,
        };
        assert_eq!(unsafe { decode_ref(&args, None) }, RC_ERR);
        let short = [0x00u8, 0, 0];
        let args_short = DecodeArgs { in_ptr: short.as_ptr() as usize, in_end: short.as_ptr() as usize + short.len(), ..args };
        assert_eq!(unsafe { decode_ref(&args_short, None) }, RC_ERR);
    }
}
