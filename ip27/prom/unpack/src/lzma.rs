//! The LZMA1 decoder shared by `ip27/prom/unpack`, `ip22/prom/unpack`, `ip32/prom/firmware`'s `arcfw` loader, and `tools/pack/elite/decode`.
//! `LC`, `LP` and `PB` are the stream's literal context, literal position and position bits; the input is any `Input`.
//! No allocation, no stack beyond a few words: the model (`nprobs::<LC, LP>()` halfwords) is the caller's.

/// A string of stream bytes. `byte` is called once per byte the range decoder consumes.
pub trait Input {
    unsafe fn byte(&mut self) -> u32;
    /// Called before each symbol with the output position, for a caller that shows progress.
    #[inline(always)]
    unsafe fn tick(&mut self, _pos: usize) {}
}

const IS_MATCH: usize = 0;
const IS_REP: usize = IS_MATCH + 192;
const IS_REP_G0: usize = IS_REP + 12;
const IS_REP_G1: usize = IS_REP_G0 + 12;
const IS_REP_G2: usize = IS_REP_G1 + 12;
const IS_REP0_LONG: usize = IS_REP_G2 + 12;
const POS_SLOT: usize = IS_REP0_LONG + 192;
const SPEC_POS: usize = POS_SLOT + 256;
const ALIGN: usize = SPEC_POS + 128;
const LEN_CODER: usize = ALIGN + 16;
const REP_LEN: usize = LEN_CODER + 514;
const LITERAL: usize = REP_LEN + 514;

/// The model's size in halfwords.
pub const fn nprobs<const LC: u32, const LP: u32>() -> usize {
    LITERAL + (0x300 << (LC + LP))
}

struct Rc<I: Input> {
    range: u32,
    code: u32,
    inp: I,
}

impl<I: Input> Rc<I> {
    #[inline(always)]
    unsafe fn norm(&mut self) {
        unsafe {
            if self.range < 1 << 24 {
                self.range <<= 8;
                self.code = (self.code << 8) | self.inp.byte();
            }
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
                *p = (pv + ((2048 - pv) >> 5)) as u16;
                0
            } else {
                self.range -= bound;
                self.code -= bound;
                *p = (pv - (pv >> 5)) as u16;
                1
            }
        }
    }

    #[inline(always)]
    unsafe fn direct(&mut self, n: u32) -> u32 {
        unsafe {
            let mut v = 0u32;
            let mut i = 0;
            while i < n {
                self.norm();
                self.range >>= 1;
                self.code = self.code.wrapping_sub(self.range);
                let t = 0u32.wrapping_sub(self.code >> 31);
                self.code = self.code.wrapping_add(self.range & t);
                v = (v << 1).wrapping_add(t).wrapping_add(1);
                i += 1;
            }
            v
        }
    }

    #[inline(always)]
    unsafe fn tree(&mut self, p: *mut u16, n: u32) -> usize {
        unsafe {
            let mut m = 1usize;
            let mut i = 0;
            while i < n {
                m = (m << 1) + self.bit(p.add(m));
                i += 1;
            }
            m - (1 << n)
        }
    }

    #[inline(always)]
    unsafe fn tree_rev(&mut self, p: *mut u16, n: u32) -> usize {
        unsafe {
            let mut m = 1usize;
            let mut sym = 0usize;
            let mut i = 0;
            while i < n {
                let b = self.bit(p.add(m));
                m = (m << 1) + b;
                sym |= b << i;
                i += 1;
            }
            sym
        }
    }

    /// A match length less 2: choice bits pick the low (3 bits), middle (3 bits) or high (8 bits) tree.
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

/// Decodes `limit` bytes of the stream at `input` to `out`, whose earlier bytes are the dictionary; `probs` is the model.
/// Returns false on a distance that reaches before the start or an end marker short of `limit`.
#[inline(always)]
#[allow(dead_code)] // the IP27 unpacker calls `decode_ring` only
pub unsafe fn decode<I: Input, const LC: u32, const LP: u32, const PB: u32>(input: I, out: *mut u8, limit: usize, probs: *mut u16) -> bool {
    unsafe { decode_ring::<I, LC, LP, PB>(input, out, limit, probs, usize::MAX) }
}

/// `decode` into a ring of `mask + 1` bytes at `out` (a power of two), for a stream whose dictionary is no larger: the
/// output is read from the ring as it is made (`Input::tick` sees how far), and `limit` may be far beyond its size.
#[inline(always)]
pub unsafe fn decode_ring<I: Input, const LC: u32, const LP: u32, const PB: u32>(input: I, out: *mut u8, limit: usize, probs: *mut u16, mask: usize) -> bool {
    unsafe {
        let mut i = 0;
        while i < nprobs::<LC, LP>() {
            *probs.add(i) = 1024;
            i += 1;
        }
        let mut rc = Rc { range: 0xffff_ffff, code: 0, inp: input };
        i = 0;
        while i < 5 {
            rc.code = (rc.code << 8) | rc.inp.byte();
            i += 1;
        }
        let (mut state, mut rep0, mut rep1, mut rep2, mut rep3) = (0usize, 0usize, 0usize, 0usize, 0usize);
        let mut pos = 0usize;
        while pos < limit {
            rc.inp.tick(pos);
            let pos_state = pos & ((1 << PB) - 1);
            if rc.bit(probs.add(IS_MATCH + (state << 4) + pos_state)) == 0 {
                let prev = if pos > 0 { *out.add((pos - 1) & mask) as usize } else { 0 };
                let lit = probs.add(LITERAL + 0x300 * (((pos & ((1 << LP) - 1)) << LC) + (prev >> (8 - LC))));
                let mut sym = 1usize;
                if state >= 7 {
                    let mut mb = *out.add((pos - rep0 - 1) & mask) as usize;
                    let mut offs = 0x100usize;
                    while sym < 0x100 {
                        mb <<= 1;
                        let mbit = mb & offs;
                        let b = rc.bit(lit.add(offs + mbit + sym));
                        sym = (sym << 1) | b;
                        offs &= if b == 0 { !mbit } else { mbit };
                    }
                } else {
                    while sym < 0x100 {
                        sym = (sym << 1) | rc.bit(lit.add(sym));
                    }
                }
                *out.add(pos & mask) = sym as u8;
                pos += 1;
                state = if state < 4 {
                    0
                } else if state < 10 {
                    state - 3
                } else {
                    state - 6
                };
                continue;
            }
            let len;
            if rc.bit(probs.add(IS_REP + state)) == 0 {
                rep3 = rep2;
                rep2 = rep1;
                rep1 = rep0;
                len = rc.len(probs.add(LEN_CODER), pos_state);
                state = if state < 7 { 7 } else { 10 };
                let slot = rc.tree(probs.add(POS_SLOT + (if len < 3 { len } else { 3 }) * 64), 6);
                if slot < 4 {
                    rep0 = slot;
                } else {
                    let nd = (slot >> 1) as u32 - 1;
                    rep0 = (2 | (slot & 1)) << nd;
                    if slot < 14 {
                        rep0 += rc.tree_rev(probs.add(SPEC_POS + rep0 - slot - 1), nd);
                    } else {
                        rep0 += (rc.direct(nd - 4) as usize) << 4;
                        rep0 += rc.tree_rev(probs.add(ALIGN), 4);
                        if rep0 == 0xffff_ffff {
                            return pos == limit;
                        }
                    }
                }
            } else {
                if rc.bit(probs.add(IS_REP_G0 + state)) == 0 {
                    if rc.bit(probs.add(IS_REP0_LONG + (state << 4) + pos_state)) == 0 {
                        state = if state < 7 { 9 } else { 11 };
                        if rep0 >= pos || rep0 > mask {
                            return false;
                        }
                        *out.add(pos & mask) = *out.add((pos - rep0 - 1) & mask);
                        pos += 1;
                        continue;
                    }
                } else {
                    let d;
                    if rc.bit(probs.add(IS_REP_G1 + state)) == 0 {
                        d = rep1;
                    } else {
                        if rc.bit(probs.add(IS_REP_G2 + state)) == 0 {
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
                len = rc.len(probs.add(REP_LEN), pos_state);
                state = if state < 7 { 8 } else { 11 };
            }
            if rep0 >= pos || rep0 > mask {
                return false;
            }
            let mut n = len + 2;
            if n > limit - pos {
                n = limit - pos;
            }
            while n > 0 {
                *out.add(pos & mask) = *out.add((pos - rep0 - 1) & mask);
                pos += 1;
                n -= 1;
            }
        }
        true
    }
}
