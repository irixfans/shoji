//! `gzip -6`'s deflate data and trailer, byte for byte, as a machine that takes its input as the LZMA decoder makes it: the PROM
//! inflates SGI's monitor from its RAM copy, so the copy must hold exactly the stream gzip makes. Every choice here (lazy matching,
//! chains of 128, block cuts, tree tie-breaks, the shortest block form) is part of that stream. Reads are the sizes `gzip FILE` makes.

const WSIZE: usize = 0x8000;
const WMASK: usize = WSIZE - 1;
const WINDOW: usize = 2 * WSIZE;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const MIN_LOOKAHEAD: usize = MAX_MATCH + MIN_MATCH + 1;
const MAX_DIST: usize = WSIZE - MIN_LOOKAHEAD;
const HASH_SIZE: usize = 1 << 15;
const H_SHIFT: u32 = 5;
const TOO_FAR: usize = 4096;
const GOOD_MATCH: usize = 8;
const MAX_LAZY: usize = 16;
const NICE_MATCH: usize = 128;
const MAX_CHAIN: usize = 128;

const LIT_BUFSIZE: usize = 0x8000;
const DIST_BUFSIZE: usize = 0x8000;
const LENGTH_CODES: usize = 29;
const LITERALS: usize = 256;
const END_BLOCK: usize = 256;
const L_CODES: usize = LITERALS + 1 + LENGTH_CODES;
const D_CODES: usize = 30;
const BL_CODES: usize = 19;
const HEAP_SIZE: usize = 2 * L_CODES + 1;
const MAX_BITS: usize = 15;
const MAX_BL_BITS: usize = 7;
const REP_3_6: usize = 16;
const REPZ_3_10: usize = 17;
const REPZ_11_138: usize = 18;

/// The order the bit-length codes' lengths are sent in, five bits each.
const BL_ORDER: u128 = pack_order([16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15]);

const fn pack_order(o: [u8; 19]) -> u128 {
    let mut v = 0u128;
    let mut i = 0;
    while i < 19 {
        v |= (o[i] as u128) << (5 * i);
        i += 1;
    }
    v
}

fn extra_lbits(i: usize) -> usize {
    if i < 8 || i == 28 { 0 } else { (i - 4) >> 2 }
}

fn extra_dbits(i: usize) -> usize {
    if i < 4 { 0 } else { (i - 2) >> 1 }
}

fn extra_blbits(i: usize) -> usize {
    if i < 16 { 0 } else if i == 16 { 2 } else if i == 17 { 3 } else { 7 }
}

/// A tree node. `fc` is the frequency, then the code; `dl` the parent, then the length (the same sharing as gzip's, which the
/// bit-length pass relies on: a node's parent is read before the node's length overwrites it).
#[derive(Clone, Copy)]
#[repr(C)]
struct Ct {
    fc: u16,
    dl: u16,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    First,
    FirstFill,
    Top,
    Fill,
    Last,
    Done,
}

#[repr(C)]
pub struct Z {
    window: [u8; WINDOW + 8],
    prev: [u16; WSIZE],
    head: [u16; HASH_SIZE],
    l_buf: [u8; LIT_BUFSIZE],
    d_buf: [u16; DIST_BUFSIZE],
    flag_buf: [u8; LIT_BUFSIZE / 8],
    dyn_ltree: [Ct; HEAP_SIZE],
    dyn_dtree: [Ct; 2 * D_CODES + 1],
    static_ltree: [Ct; L_CODES + 2],
    static_dtree: [Ct; D_CODES],
    bl_tree: [Ct; 2 * BL_CODES + 1],
    bl_count: [u16; MAX_BITS + 1],
    heap: [u16; HEAP_SIZE],
    depth: [u8; HEAP_SIZE],
    length_code: [u8; 256],
    dist_code: [u8; 512],
    base_length: [u16; LENGTH_CODES],
    base_dist: [u16; D_CODES],
    crc_table: [u32; 256],
    // the input: `total` bytes, of which `bytes_in` have been taken from the ring
    ring: *const u8,
    ring_mask: usize,
    total: usize,
    bytes_in: usize,
    crc: u32,
    // the output
    out: *mut u8,
    out_len: usize,
    out_cap: usize,
    bi_buf: u64,
    bi_valid: u32,
    // deflate
    state: State,
    ins_h: usize,
    strstart: usize,
    lookahead: usize,
    block_start: isize,
    match_start: usize,
    prev_length: usize,
    match_length: usize,
    match_available: bool,
    nice_match: usize,
    eofile: bool,
    // trees
    heap_len: usize,
    heap_max: usize,
    l_max: usize,
    d_max: usize,
    bl_max: usize,
    opt_len: u64,
    static_len: u64,
    last_lit: usize,
    last_dist: usize,
    last_flags: usize,
    flags: u8,
    flag_bit: u8,
}

/// The bytes a `Z` takes.
pub const Z_BYTES: usize = core::mem::size_of::<Z>();

#[inline(always)]
fn d_code(z: &Z, dist: usize) -> usize {
    if dist < 256 { z.dist_code[dist] as usize } else { z.dist_code[256 + (dist >> 7)] as usize }
}

fn bi_reverse(mut code: u32, mut len: usize) -> u16 {
    let mut res = 0u32;
    while len > 0 {
        res = (res << 1) | (code & 1);
        code >>= 1;
        len -= 1;
    }
    res as u16
}

impl Z {
    /// Starts a stream of `total` bytes that the decoder puts in `ring` (`ring_mask` + 1 bytes, wrapping), deflating to
    /// `out` for at most `out_cap` bytes. `this` is `Z_BYTES` of memory; nothing in it is read before it is written.
    #[inline(never)]
    #[unsafe(link_section = ".deflate")]
    pub unsafe fn start<'a>(this: *mut Z, ring: *const u8, ring_mask: usize, total: usize, out: *mut u8, out_cap: usize) -> &'a mut Z {
        unsafe {
            let z = &mut *this;
            let mut i = 0;
            while i < HASH_SIZE {
                z.head[i] = 0;
                i += 1;
            }
            i = 0;
            while i < 256 {
                let mut c = i as u32;
                let mut k = 0;
                while k < 8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                    k += 1;
                }
                z.crc_table[i] = c;
                i += 1;
            }
            z.ring = ring;
            z.ring_mask = ring_mask;
            z.total = total;
            z.bytes_in = 0;
            z.crc = 0xFFFF_FFFF;
            z.out = out;
            z.out_len = 0;
            z.out_cap = out_cap;
            z.bi_buf = 0;
            z.bi_valid = 0;
            z.state = State::First;
            z.strstart = 0;
            z.lookahead = 0;
            z.block_start = 0;
            z.match_start = 0;
            z.match_length = MIN_MATCH - 1;
            z.prev_length = MIN_MATCH - 1;
            z.match_available = false;
            z.nice_match = NICE_MATCH;
            z.eofile = false;
            z.ins_h = 0;
            z.opt_len = 0;
            z.static_len = 0;
            z.tree_init();
            z
        }
    }

    #[unsafe(link_section = ".deflate")]
    pub fn done(&self) -> bool {
        self.state == State::Done
    }

    /// Bytes written so far, past `out_cap` counted too: more than the capacity means the output did not fit.
    #[unsafe(link_section = ".deflate")]
    pub fn out_len(&self) -> usize {
        self.out_len
    }

    // ---- input and output ----

    /// Takes `n` bytes from the ring into the window at `at`.
    #[unsafe(link_section = ".deflate")]
    fn take(&mut self, at: usize, n: usize) {
        let mut i = 0;
        let mut c = self.crc;
        while i < n {
            let b = unsafe { *self.ring.add((self.bytes_in + i) & self.ring_mask) };
            self.window[at + i] = b;
            c = self.crc_table[((c as u8) ^ b) as usize] ^ (c >> 8);
            i += 1;
        }
        self.crc = c;
        self.bytes_in += n;
    }

    /// One pass of gzip's window refill: slides the window when it is nearly full, then reads what fits. `Err(n)` is the number
    /// of input bytes that must have been decoded before the read can go ahead (nothing was changed).
    #[unsafe(link_section = ".deflate")]
    fn fill_pass(&mut self, avail: usize) -> Result<(), usize> {
        let slide = self.strstart >= WSIZE + MAX_DIST;
        let mut more = WINDOW - self.lookahead - self.strstart;
        if slide {
            more += WSIZE;
        }
        let want = if more < self.total - self.bytes_in { more } else { self.total - self.bytes_in };
        if avail < self.bytes_in + want {
            return Err(self.bytes_in + want);
        }
        if slide {
            let mut i = 0;
            while i < WSIZE {
                self.window[i] = self.window[WSIZE + i];
                i += 1;
            }
            self.match_start = self.match_start.wrapping_sub(WSIZE);
            self.strstart -= WSIZE;
            self.block_start -= WSIZE as isize;
            i = 0;
            while i < HASH_SIZE {
                let m = self.head[i] as usize;
                self.head[i] = if m >= WSIZE { (m - WSIZE) as u16 } else { 0 };
                i += 1;
            }
            i = 0;
            while i < WSIZE {
                let m = self.prev[i] as usize;
                self.prev[i] = if m >= WSIZE { (m - WSIZE) as u16 } else { 0 };
                i += 1;
            }
        }
        if want == 0 {
            self.eofile = true;
            // the hash of the last strings reads two bytes past the input: zeros, as gzip leaves them, not what a slide left
            let at = self.strstart + self.lookahead;
            self.window[at] = 0;
            self.window[at + 1] = 0;
        } else {
            self.take(self.strstart + self.lookahead, want);
            self.lookahead += want;
        }
        Ok(())
    }

    #[unsafe(link_section = ".deflate")]
    fn put(&mut self, b: u8) {
        if self.out_len < self.out_cap {
            unsafe { *self.out.add(self.out_len) = b };
        }
        self.out_len += 1;
    }

    #[unsafe(link_section = ".deflate")]
    fn send_bits(&mut self, value: u32, n: u32) {
        self.bi_buf |= (value as u64) << self.bi_valid;
        self.bi_valid += n;
        while self.bi_valid >= 8 {
            self.put(self.bi_buf as u8);
            self.bi_buf >>= 8;
            self.bi_valid -= 8;
        }
    }

    #[unsafe(link_section = ".deflate")]
    fn windup(&mut self) {
        if self.bi_valid > 0 {
            self.put(self.bi_buf as u8);
        }
        self.bi_buf = 0;
        self.bi_valid = 0;
    }

    // ---- the machine ----

    /// Runs as far as the first `avail` bytes of input allow. Returns how many bytes must have arrived before it can go
    /// further (`usize::MAX` once the stream is complete). `avail` only ever grows.
    #[inline(never)]
    #[unsafe(link_section = ".deflate")]
    pub fn run(&mut self, avail: usize) -> usize {
        loop {
            match self.state {
                State::First => {
                    let want = if WINDOW < self.total { WINDOW } else { self.total };
                    if avail < want {
                        return want;
                    }
                    if want == 0 {
                        self.eofile = true;
                        self.state = State::Top;
                        continue;
                    }
                    self.take(0, want);
                    self.lookahead = want;
                    self.state = State::FirstFill;
                }
                State::FirstFill => {
                    if self.lookahead < MIN_LOOKAHEAD && !self.eofile {
                        if let Err(n) = self.fill_pass(avail) {
                            return n;
                        }
                        continue;
                    }
                    self.ins_h = 0;
                    let mut j = 0;
                    while j < MIN_MATCH - 1 {
                        self.ins_h = ((self.ins_h << H_SHIFT) ^ self.window[j] as usize) & (HASH_SIZE - 1);
                        j += 1;
                    }
                    self.state = State::Top;
                }
                State::Top => {
                    if self.lookahead == 0 {
                        self.state = State::Last;
                    } else {
                        self.step();
                        self.state = State::Fill;
                    }
                }
                State::Fill => {
                    if self.lookahead < MIN_LOOKAHEAD && !self.eofile {
                        if let Err(n) = self.fill_pass(avail) {
                            return n;
                        }
                        continue;
                    }
                    self.state = State::Top;
                }
                State::Last => {
                    if self.match_available {
                        let c = self.window[self.strstart - 1] as usize;
                        self.tally(0, c);
                    }
                    self.flush_block(true);
                    let (crc, n) = (!self.crc, self.bytes_in as u32);
                    let mut i = 0;
                    while i < 4 {
                        self.put((crc >> (8 * i)) as u8);
                        i += 1;
                    }
                    i = 0;
                    while i < 4 {
                        self.put((n >> (8 * i)) as u8);
                        i += 1;
                    }
                    self.state = State::Done;
                }
                State::Done => return usize::MAX,
            }
        }
    }

    /// Inserts the string at `s` into the hash chains and gives the head of its chain.
    #[unsafe(link_section = ".deflate")]
    fn insert(&mut self, s: usize) -> usize {
        self.ins_h = ((self.ins_h << H_SHIFT) ^ self.window[s + MIN_MATCH - 1] as usize) & (HASH_SIZE - 1);
        let h = self.head[self.ins_h] as usize;
        self.prev[s & WMASK] = h as u16;
        self.head[self.ins_h] = s as u16;
        h
    }

    /// The body of the lazy matcher's loop for the string at `strstart`.
    #[unsafe(link_section = ".deflate")]
    fn step(&mut self) {
        let hash_head = self.insert(self.strstart);
        self.prev_length = self.match_length;
        let prev_match = self.match_start;
        self.match_length = MIN_MATCH - 1;
        // gzip searches no further once the string is past the window's last MIN_LOOKAHEAD bytes, which only an input that ends there reaches
        if hash_head != 0 && self.prev_length < MAX_LAZY && self.strstart - hash_head <= MAX_DIST && self.strstart <= WINDOW - MIN_LOOKAHEAD {
            self.match_length = self.longest_match(hash_head);
            if self.match_length > self.lookahead {
                self.match_length = self.lookahead;
            }
            if self.match_length == MIN_MATCH && self.strstart - self.match_start > TOO_FAR {
                self.match_length -= 1;
            }
        }
        if self.prev_length >= MIN_MATCH && self.match_length <= self.prev_length {
            let flush = self.tally(self.strstart - 1 - prev_match, self.prev_length - MIN_MATCH);
            self.lookahead -= self.prev_length - 1;
            let mut k = self.prev_length - 2;
            while k != 0 {
                self.strstart += 1;
                self.insert(self.strstart);
                k -= 1;
            }
            self.match_available = false;
            self.match_length = MIN_MATCH - 1;
            self.strstart += 1;
            if flush {
                self.flush_block(false);
                self.block_start = self.strstart as isize;
            }
        } else if self.match_available {
            let c = self.window[self.strstart - 1] as usize;
            if self.tally(0, c) {
                self.flush_block(false);
                self.block_start = self.strstart as isize;
            }
            self.strstart += 1;
            self.lookahead -= 1;
        } else {
            self.match_available = true;
            self.strstart += 1;
            self.lookahead -= 1;
        }
    }

    /// The longest match for the string at `strstart` among the chain from `cur`, longer than `prev_length`; sets `match_start`.
    #[unsafe(link_section = ".deflate")]
    fn longest_match(&mut self, mut cur: usize) -> usize {
        let mut chain = MAX_CHAIN;
        let scan = self.strstart;
        let mut best = self.prev_length;
        let limit = if self.strstart > MAX_DIST { self.strstart - MAX_DIST } else { 0 };
        if self.prev_length >= GOOD_MATCH {
            chain >>= 2;
        }
        if self.nice_match > self.lookahead {
            self.nice_match = self.lookahead;
        }
        let w = &self.window;
        let mut end1 = w[scan + best - 1];
        let mut end = w[scan + best];
        loop {
            let m = cur;
            // the third byte is equal whenever the hash keys are and the other two are
            if w[m + best] == end && w[m + best - 1] == end1 && w[m] == w[scan] && w[m + 1] == w[scan + 1] {
                let mut len = 3;
                while len < MAX_MATCH && w[scan + len] == w[m + len] {
                    len += 1;
                }
                if len > best {
                    self.match_start = cur;
                    best = len;
                    if len >= self.nice_match {
                        break;
                    }
                    end1 = w[scan + best - 1];
                    end = w[scan + best];
                }
            }
            cur = self.prev[cur & WMASK] as usize;
            if cur <= limit {
                break;
            }
            chain -= 1;
            if chain == 0 {
                break;
            }
        }
        best
    }

    // ---- the block coder ----

    #[unsafe(link_section = ".deflate")]
    fn tree_init(&mut self) {
        let mut length = 0usize;
        let mut code = 0usize;
        while code < LENGTH_CODES - 1 {
            self.base_length[code] = length as u16;
            let mut n = 0;
            while n < 1 << extra_lbits(code) {
                self.length_code[length] = code as u8;
                length += 1;
                n += 1;
            }
            code += 1;
        }
        // length 258 has two codes (284 and 5 bits, or 285); the shorter one is used
        self.length_code[length - 1] = code as u8;
        let mut dist = 0usize;
        code = 0;
        while code < 16 {
            self.base_dist[code] = dist as u16;
            let mut n = 0;
            while n < 1 << extra_dbits(code) {
                self.dist_code[dist] = code as u8;
                dist += 1;
                n += 1;
            }
            code += 1;
        }
        dist >>= 7;
        while code < D_CODES {
            self.base_dist[code] = (dist << 7) as u16;
            let mut n = 0;
            while n < 1 << (extra_dbits(code) - 7) {
                self.dist_code[256 + dist] = code as u8;
                dist += 1;
                n += 1;
            }
            code += 1;
        }
        let mut bits = 0;
        while bits <= MAX_BITS {
            self.bl_count[bits] = 0;
            bits += 1;
        }
        let mut n = 0;
        while n < L_CODES + 2 {
            let len = if n <= 143 { 8 } else if n <= 255 { 9 } else if n <= 279 { 7 } else { 8 };
            self.static_ltree[n] = Ct { fc: 0, dl: len };
            self.bl_count[len as usize] += 1;
            n += 1;
        }
        let t = self.static_ltree.as_mut_ptr();
        unsafe { self.gen_codes(t, L_CODES + 1) };
        n = 0;
        while n < D_CODES {
            self.static_dtree[n] = Ct { fc: bi_reverse(n as u32, 5), dl: 5 };
            n += 1;
        }
        self.init_block();
    }

    #[unsafe(link_section = ".deflate")]
    fn init_block(&mut self) {
        let mut n = 0;
        while n < L_CODES {
            self.dyn_ltree[n].fc = 0;
            n += 1;
        }
        n = 0;
        while n < D_CODES {
            self.dyn_dtree[n].fc = 0;
            n += 1;
        }
        n = 0;
        while n < BL_CODES {
            self.bl_tree[n].fc = 0;
            n += 1;
        }
        self.dyn_ltree[END_BLOCK].fc = 1;
        self.opt_len = 0;
        self.static_len = 0;
        self.last_lit = 0;
        self.last_dist = 0;
        self.last_flags = 0;
        self.flags = 0;
        self.flag_bit = 1;
    }

    /// Records a literal (`dist` 0, `lc` the byte) or a match (`dist` its distance, `lc` its length less 3); true when the
    /// block should end now.
    #[unsafe(link_section = ".deflate")]
    fn tally(&mut self, dist: usize, lc: usize) -> bool {
        self.l_buf[self.last_lit] = lc as u8;
        self.last_lit += 1;
        if dist == 0 {
            self.dyn_ltree[lc].fc = self.dyn_ltree[lc].fc.wrapping_add(1);
        } else {
            let d = dist - 1;
            let lcode = self.length_code[lc] as usize + LITERALS + 1;
            self.dyn_ltree[lcode].fc = self.dyn_ltree[lcode].fc.wrapping_add(1);
            let dc = d_code(self, d);
            self.dyn_dtree[dc].fc = self.dyn_dtree[dc].fc.wrapping_add(1);
            self.d_buf[self.last_dist] = d as u16;
            self.last_dist += 1;
            self.flags |= self.flag_bit;
        }
        self.flag_bit <<= 1;
        if self.last_lit & 7 == 0 {
            self.flag_buf[self.last_flags] = self.flags;
            self.last_flags += 1;
            self.flags = 0;
            self.flag_bit = 1;
        }
        if self.last_lit & 0xfff == 0 {
            let mut out_length = self.last_lit as u64 * 8;
            let in_length = (self.strstart as isize - self.block_start) as u64;
            let mut dcode = 0;
            while dcode < D_CODES {
                out_length += self.dyn_dtree[dcode].fc as u64 * (5 + extra_dbits(dcode) as u64);
                dcode += 1;
            }
            out_length >>= 3;
            if self.last_dist < self.last_lit / 2 && out_length < in_length / 2 {
                return true;
            }
        }
        self.last_lit == LIT_BUFSIZE - 1 || self.last_dist == DIST_BUFSIZE
    }

    #[unsafe(link_section = ".deflate")]
    fn smaller(tree: *const Ct, depth: &[u8; HEAP_SIZE], n: usize, m: usize) -> bool {
        unsafe {
            let (fn_, fm) = ((*tree.add(n)).fc, (*tree.add(m)).fc);
            fn_ < fm || (fn_ == fm && depth[n] <= depth[m])
        }
    }

    #[unsafe(link_section = ".deflate")]
    unsafe fn pqdownheap(&mut self, tree: *const Ct, mut k: usize) {
        let v = self.heap[k] as usize;
        let mut j = k << 1;
        while j <= self.heap_len {
            if j < self.heap_len && Self::smaller(tree, &self.depth, self.heap[j + 1] as usize, self.heap[j] as usize) {
                j += 1;
            }
            if Self::smaller(tree, &self.depth, v, self.heap[j] as usize) {
                break;
            }
            self.heap[k] = self.heap[j];
            k = j;
            j <<= 1;
        }
        self.heap[k] = v as u16;
    }

    /// Builds the Huffman tree of one of the three codes (0 literal and length, 1 distance, 2 bit length) from its frequencies.
    #[unsafe(link_section = ".deflate")]
    unsafe fn build_tree(&mut self, which: usize) {
        unsafe {
            let (tree, stree, elems) = match which {
                0 => (self.dyn_ltree.as_mut_ptr(), self.static_ltree.as_ptr(), L_CODES),
                1 => (self.dyn_dtree.as_mut_ptr(), self.static_dtree.as_ptr(), D_CODES),
                _ => (self.bl_tree.as_mut_ptr(), core::ptr::null(), BL_CODES),
            };
            let mut max_code: isize = -1;
            let mut node = elems;
            self.heap_len = 0;
            self.heap_max = HEAP_SIZE;
            let mut n = 0;
            while n < elems {
                if (*tree.add(n)).fc != 0 {
                    self.heap_len += 1;
                    self.heap[self.heap_len] = n as u16;
                    max_code = n as isize;
                    self.depth[n] = 0;
                } else {
                    (*tree.add(n)).dl = 0;
                }
                n += 1;
            }
            // at least two codes, so that one bit is always sent
            while self.heap_len < 2 {
                let new = if max_code < 2 {
                    max_code += 1;
                    max_code as usize
                } else {
                    0
                };
                self.heap_len += 1;
                self.heap[self.heap_len] = new as u16;
                (*tree.add(new)).fc = 1;
                self.depth[new] = 0;
                self.opt_len = self.opt_len.wrapping_sub(1);
                if !stree.is_null() {
                    self.static_len = self.static_len.wrapping_sub((*stree.add(new)).dl as u64);
                }
            }
            match which {
                0 => self.l_max = max_code as usize,
                1 => self.d_max = max_code as usize,
                _ => self.bl_max = max_code as usize,
            }
            n = self.heap_len / 2;
            while n >= 1 {
                self.pqdownheap(tree, n);
                n -= 1;
            }
            loop {
                let n = self.heap[1] as usize;
                self.heap[1] = self.heap[self.heap_len];
                self.heap_len -= 1;
                self.pqdownheap(tree, 1);
                let m = self.heap[1] as usize;
                self.heap_max -= 1;
                self.heap[self.heap_max] = n as u16;
                self.heap_max -= 1;
                self.heap[self.heap_max] = m as u16;
                (*tree.add(node)).fc = (*tree.add(n)).fc.wrapping_add((*tree.add(m)).fc);
                let (dn, dm) = (self.depth[n], self.depth[m]);
                self.depth[node] = (if dn > dm { dn } else { dm }) + 1;
                (*tree.add(n)).dl = node as u16;
                (*tree.add(m)).dl = node as u16;
                self.heap[1] = node as u16;
                node += 1;
                self.pqdownheap(tree, 1);
                if self.heap_len < 2 {
                    break;
                }
            }
            self.heap_max -= 1;
            self.heap[self.heap_max] = self.heap[1];
            self.gen_bitlen(tree, stree, which, max_code as usize);
            self.gen_codes(tree, max_code as usize);
        }
    }

    #[unsafe(link_section = ".deflate")]
    unsafe fn gen_bitlen(&mut self, tree: *mut Ct, stree: *const Ct, which: usize, max_code: usize) {
        unsafe {
            let (base, max_length) = match which {
                0 => (LITERALS + 1, MAX_BITS),
                1 => (0, MAX_BITS),
                _ => (0, MAX_BL_BITS),
            };
            let mut overflow = 0i32;
            let mut bits = 0;
            while bits <= MAX_BITS {
                self.bl_count[bits] = 0;
                bits += 1;
            }
            (*tree.add(self.heap[self.heap_max] as usize)).dl = 0;
            let mut h = self.heap_max + 1;
            while h < HEAP_SIZE {
                let n = self.heap[h] as usize;
                let mut bits = (*tree.add((*tree.add(n)).dl as usize)).dl as usize + 1;
                if bits > max_length {
                    bits = max_length;
                    overflow += 1;
                }
                (*tree.add(n)).dl = bits as u16;
                h += 1;
                if n > max_code {
                    continue;
                }
                self.bl_count[bits] += 1;
                let mut xbits = 0;
                if n >= base {
                    xbits = match which {
                        0 => extra_lbits(n - base),
                        1 => extra_dbits(n - base),
                        _ => extra_blbits(n - base),
                    };
                }
                let f = (*tree.add(n)).fc as u64;
                self.opt_len = self.opt_len.wrapping_add(f * (bits + xbits) as u64);
                if !stree.is_null() {
                    self.static_len = self.static_len.wrapping_add(f * ((*stree.add(n)).dl as usize + xbits) as u64);
                }
            }
            if overflow == 0 {
                return;
            }
            loop {
                let mut bits = max_length - 1;
                while self.bl_count[bits] == 0 {
                    bits -= 1;
                }
                self.bl_count[bits] -= 1;
                self.bl_count[bits + 1] += 2;
                self.bl_count[max_length] -= 1;
                overflow -= 2;
                if overflow <= 0 {
                    break;
                }
            }
            let mut h = HEAP_SIZE;
            let mut bits = max_length;
            while bits != 0 {
                let mut n = self.bl_count[bits];
                while n != 0 {
                    h -= 1;
                    let m = self.heap[h] as usize;
                    if m > max_code {
                        continue;
                    }
                    if (*tree.add(m)).dl as usize != bits {
                        let old = (*tree.add(m)).dl as i64;
                        self.opt_len = self.opt_len.wrapping_add(((bits as i64 - old) * (*tree.add(m)).fc as i64) as u64);
                        (*tree.add(m)).dl = bits as u16;
                    }
                    n -= 1;
                }
                bits -= 1;
            }
        }
    }

    #[unsafe(link_section = ".deflate")]
    unsafe fn gen_codes(&mut self, tree: *mut Ct, max_code: usize) {
        unsafe {
            let mut next_code = [0u16; MAX_BITS + 1];
            let mut code = 0u16;
            let mut bits = 1;
            while bits <= MAX_BITS {
                code = (code.wrapping_add(self.bl_count[bits - 1])) << 1;
                next_code[bits] = code;
                bits += 1;
            }
            let mut n = 0;
            while n <= max_code {
                let len = (*tree.add(n)).dl as usize;
                if len != 0 {
                    (*tree.add(n)).fc = bi_reverse(next_code[len] as u32, len);
                    next_code[len] = next_code[len].wrapping_add(1);
                }
                n += 1;
            }
        }
    }

    /// Counts the run-length symbols of a tree's lengths into the bit-length tree's frequencies (`send == false`) or sends them.
    #[unsafe(link_section = ".deflate")]
    unsafe fn run_lengths(&mut self, tree: *mut Ct, max_code: usize, send: bool) {
        unsafe {
            let mut prevlen: i32 = -1;
            let mut nextlen = (*tree).dl as i32;
            let mut count = 0;
            let (mut max_count, mut min_count) = (7, 4);
            if nextlen == 0 {
                max_count = 138;
                min_count = 3;
            }
            if !send {
                (*tree.add(max_code + 1)).dl = 0xffff;
            }
            let mut n = 0;
            while n <= max_code {
                let curlen = nextlen;
                nextlen = (*tree.add(n + 1)).dl as i32;
                n += 1;
                count += 1;
                if count < max_count && curlen == nextlen {
                    continue;
                } else if count < min_count {
                    if send {
                        while count != 0 {
                            self.send_code(curlen as usize, 2);
                            count -= 1;
                        }
                    } else {
                        self.bl_tree[curlen as usize].fc += count as u16;
                    }
                } else if curlen != 0 {
                    if curlen != prevlen {
                        if send {
                            self.send_code(curlen as usize, 2);
                            count -= 1;
                        } else {
                            self.bl_tree[curlen as usize].fc += 1;
                        }
                    }
                    if send {
                        self.send_code(REP_3_6, 2);
                        self.send_bits(count as u32 - 3, 2);
                    } else {
                        self.bl_tree[REP_3_6].fc += 1;
                    }
                } else if count <= 10 {
                    if send {
                        self.send_code(REPZ_3_10, 2);
                        self.send_bits(count as u32 - 3, 3);
                    } else {
                        self.bl_tree[REPZ_3_10].fc += 1;
                    }
                } else if send {
                    self.send_code(REPZ_11_138, 2);
                    self.send_bits(count as u32 - 11, 7);
                } else {
                    self.bl_tree[REPZ_11_138].fc += 1;
                }
                count = 0;
                prevlen = curlen;
                if nextlen == 0 {
                    max_count = 138;
                    min_count = 3;
                } else if curlen == nextlen {
                    max_count = 6;
                    min_count = 3;
                } else {
                    max_count = 7;
                    min_count = 4;
                }
            }
        }
    }

    /// Sends the code of symbol `c` from the literal (0), distance (1) or bit-length (2) tree, or the static literal (3) or
    /// static distance (4) tree.
    #[unsafe(link_section = ".deflate")]
    fn send_code(&mut self, c: usize, which: usize) {
        let t = match which {
            0 => self.dyn_ltree[c],
            1 => self.dyn_dtree[c],
            2 => self.bl_tree[c],
            3 => self.static_ltree[c],
            _ => self.static_dtree[c],
        };
        self.send_bits(t.fc as u32, t.dl as u32);
    }

    #[unsafe(link_section = ".deflate")]
    fn compress_block(&mut self, st: bool) {
        let (lt, dt) = if st { (3, 4) } else { (0, 1) };
        let (mut lx, mut dx, mut fx) = (0usize, 0usize, 0usize);
        let mut flag = 0u8;
        if self.last_lit != 0 {
            loop {
                if lx & 7 == 0 {
                    flag = self.flag_buf[fx];
                    fx += 1;
                }
                let mut lc = self.l_buf[lx] as usize;
                lx += 1;
                if flag & 1 == 0 {
                    self.send_code(lc, lt);
                } else {
                    let code = self.length_code[lc] as usize;
                    self.send_code(code + LITERALS + 1, lt);
                    let extra = extra_lbits(code);
                    if extra != 0 {
                        lc -= self.base_length[code] as usize;
                        self.send_bits(lc as u32, extra as u32);
                    }
                    let mut dist = self.d_buf[dx] as usize;
                    dx += 1;
                    let code = d_code(self, dist);
                    self.send_code(code, dt);
                    let extra = extra_dbits(code);
                    if extra != 0 {
                        dist -= self.base_dist[code] as usize;
                        self.send_bits(dist as u32, extra as u32);
                    }
                }
                flag >>= 1;
                if lx >= self.last_lit {
                    break;
                }
            }
        }
        self.send_code(END_BLOCK, lt);
    }

    /// Closes the block of the input from `block_start` to `strstart`, in the shortest of the three forms.
    #[unsafe(link_section = ".deflate")]
    fn flush_block(&mut self, eof: bool) {
        let stored_len = (self.strstart as isize - self.block_start) as usize;
        let have_input = self.block_start >= 0;
        self.flag_buf[self.last_flags] = self.flags;
        unsafe {
            self.build_tree(0);
            self.build_tree(1);
            let lt = self.dyn_ltree.as_mut_ptr();
            let dt = self.dyn_dtree.as_mut_ptr();
            self.run_lengths(lt, self.l_max, false);
            self.run_lengths(dt, self.d_max, false);
            self.build_tree(2);
            let mut max_blindex = BL_CODES - 1;
            while max_blindex >= 3 {
                let o = ((BL_ORDER >> (5 * max_blindex)) & 31) as usize;
                if self.bl_tree[o].dl != 0 {
                    break;
                }
                max_blindex -= 1;
            }
            self.opt_len = self.opt_len.wrapping_add(3 * (max_blindex as u64 + 1) + 5 + 5 + 4);
            let mut opt_lenb = (self.opt_len + 3 + 7) >> 3;
            let static_lenb = (self.static_len + 3 + 7) >> 3;
            if static_lenb <= opt_lenb {
                opt_lenb = static_lenb;
            }
            let e = eof as u32;
            if stored_len as u64 + 4 <= opt_lenb && have_input {
                self.send_bits(e, 3);
                self.windup();
                let len = stored_len as u16;
                self.put(len as u8);
                self.put((len >> 8) as u8);
                self.put(!len as u8);
                self.put((!len >> 8) as u8);
                let mut i = 0;
                while i < stored_len {
                    let b = self.window[self.block_start as usize + i];
                    self.put(b);
                    i += 1;
                }
            } else if static_lenb == opt_lenb {
                self.send_bits(2 + e, 3);
                self.compress_block(true);
            } else {
                self.send_bits(4 + e, 3);
                self.send_bits((self.l_max + 1 - 257) as u32, 5);
                self.send_bits((self.d_max + 1 - 1) as u32, 5);
                self.send_bits((max_blindex + 1 - 4) as u32, 4);
                let mut rank = 0;
                while rank <= max_blindex {
                    let o = ((BL_ORDER >> (5 * rank)) & 31) as usize;
                    self.send_bits(self.bl_tree[o].dl as u32, 3);
                    rank += 1;
                }
                self.run_lengths(lt, self.l_max, true);
                self.run_lengths(dt, self.d_max, true);
                self.compress_block(false);
            }
        }
        self.init_block();
        if eof {
            self.windup();
        }
    }
}
