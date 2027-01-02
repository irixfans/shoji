//! Optimal SHJP v1 / LZMA1 parser with suffix-tree matching, beam search, backward
//! probability gradients, MIPS word-context clustering, far-delta slots, and bit attribution.
use super::word_model;
use prom_unpack::{
    ALIGN, DecodeArgs, FLAG_FAR_DELTA, FLAG_FAST_RATE, FLAG_PREV_OP, IS_REP, IS_REP_G0, IS_REP_G1,
    IS_REP_G2, IS_REP0_LONG, LEN_CODER, LITERAL, MODE_LZMA1, MODE_SHJP1, PLAIN_PROBS, POS_SLOT,
    RC_OK, REP_LEN, SHJP_PROBS_21, SHJP_PROBS_28, SPEC_POS, word_class,
};

pub const MAX_MATCH: usize = 273;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    pub mode: usize,
    pub recent: [u32; 4],
}

pub const START: State = State { mode: 0, recent: [1; 4] };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub len: usize,
    pub dist: u32,
}

pub const BYTE: Token = Token { len: 1, dist: 0 };

impl State {
    pub fn next(mut self, t: Token) -> Self {
        let s = self.mode;
        self.mode = if t.dist == 0 {
            if s < 4 { 0 } else if s < 10 { s - 3 } else { s - 6 }
        } else if t.len == 1 {
            if s < 7 { 9 } else { 11 }
        } else {
            let i = self.recent.iter().position(|&d| d == t.dist);
            self.recent[..=i.unwrap_or(3)].rotate_right(1);
            self.recent[0] = t.dist;
            if s >= 7 { 11 - i.is_none() as usize } else { 7 + i.is_some() as usize }
        };
        self
    }
}

/// Exact KKP-style per-byte bit attribution in 1/256-bit fixed-point units.
#[derive(Clone, Debug, Default)]
pub struct Attribution {
    /// Fixed-point bits (units of 1/256 bit) attributed to each payload byte `pos - prefix`.
    pub byte_cost_fp: Vec<u32>,
    pub literal_bits_fp: u64,
    pub match_bits_fp: u64,
    pub rep_bits_fp: u64,
    pub short_rep_bits_fp: u64,
    pub lane_bits_fp: [u64; 4],
    pub literal_count: usize,
    pub match_count: usize,
    pub rep_count: usize,
    pub short_rep_count: usize,
}

impl Attribution {
    pub fn total_bits(&self) -> f64 {
        (self.literal_bits_fp + self.match_bits_fp + self.rep_bits_fp + self.short_rep_bits_fp) as f64
            / 256.0
    }
}

/// Codec configuration for one SHJP v1 or plain LZMA1 encode.
#[derive(Clone, Debug)]
pub struct EncodeConfig {
    pub window: usize,
    pub passes: usize,
    pub beam_width: usize,
    pub lookahead: usize,
    pub feedback_weights: Vec<i32>,
    pub try_plain: bool,
    pub try_prev_op: bool,
    pub try_rates: Vec<u32>,
    pub try_far_delta: bool,
    pub end_marker: bool,
}

impl Default for EncodeConfig {
    fn default() -> Self {
        Self {
            window: 2 << 20,
            passes: 6,
            beam_width: 8,
            lookahead: 0,
            feedback_weights: vec![0, 6],
            try_plain: true,
            try_prev_op: true,
            try_rates: vec![4, 5],
            try_far_delta: true,
            end_marker: false,
        }
    }
}

impl EncodeConfig {
    pub fn fast() -> Self {
        Self {
            passes: 3,
            beam_width: 4,
            feedback_weights: vec![0],
            try_rates: vec![4],
            ..Self::default()
        }
    }

    pub fn elite() -> Self {
        Self {
            passes: 8,
            beam_width: 16,
            feedback_weights: vec![0, 6],
            try_plain: true,
            try_prev_op: true,
            try_rates: vec![4, 5],
            try_far_delta: true,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug)]
pub struct EncodedStream {
    pub bytes: Vec<u8>,
    pub mode: u8,
    pub flags: u8,
    pub far_thresh_8k: u8,
    pub tokens: usize,
    pub attribution: Attribution,
}

#[derive(Default)]
struct Feedback {
    events: Vec<(u16, i16)>,
    cursor: usize,
    strength: i32,
    record: bool,
}

impl Feedback {
    fn reverse(&mut self, models: usize, rate: u32) -> Vec<i32> {
        let scale = 1 << rate;
        let mut slopes = vec![0; models];
        for (index, slope) in self.events.iter_mut().rev() {
            let g = &mut slopes[*index as usize];
            let next = i32::from(*slope) + (*g * (scale - 1)) / scale;
            *slope = (*g).clamp(-32767, 32767) as i16;
            *g = next;
        }
        slopes
    }
}

pub fn literal_bits(data: &[u8], pos: usize, state: State) -> impl Iterator<Item = (usize, usize)> {
    let byte = data[pos];
    let mut matched = state.mode >= 7;
    let behind = if matched { data[pos - state.recent[0] as usize] } else { 0 };
    let mut node = 1;
    (0..8).rev().map(move |j| {
        let bit = (byte >> j & 1) as usize;
        let other = (behind >> j & 1) as usize;
        let context = if matched { (other + 1) * 256 + node } else { node };
        matched &= bit == other;
        node = node * 2 + bit;
        (context, bit)
    })
}

#[derive(Clone)]
struct ModelSpec {
    trained: bool,
    operands: [u8; 256],
    prev_op: Option<[u8; 64]>,
    rate: u32,
    threshold: usize,
}

impl ModelSpec {
    fn plain() -> Self {
        Self { trained: false, operands: [0; 256], prev_op: None, rate: 5, threshold: usize::MAX }
    }

    fn nprobs(&self) -> usize {
        if !self.trained {
            PLAIN_PROBS
        } else if self.prev_op.is_some() {
            SHJP_PROBS_28
        } else {
            SHJP_PROBS_21
        }
    }

    fn flags(&self) -> u8 {
        let mut f = 0u8;
        if self.rate == 4 {
            f |= FLAG_FAST_RATE;
        }
        if self.threshold != usize::MAX {
            f |= FLAG_FAR_DELTA;
        }
        if self.prev_op.is_some() {
            f |= FLAG_PREV_OP;
        }
        f
    }

    fn thresh_8k(&self) -> u8 {
        if self.threshold == usize::MAX { 0 } else { (self.threshold >> 13) as u8 }
    }

    fn header_bytes(&self) -> Vec<u8> {
        if !self.trained {
            return Vec::new();
        }
        let mut h = Vec::with_capacity(if self.prev_op.is_some() { 323 } else { 259 });
        h.push(MODE_SHJP1);
        h.push(self.flags());
        h.push(self.thresh_8k());
        h.extend_from_slice(&self.operands);
        if let Some(prev) = &self.prev_op {
            h.extend_from_slice(prev);
        }
        h
    }
}

struct Coder {
    spec: ModelSpec,
    p: Vec<u16>,
    anchor: usize,
    prices: [u32; 2049],
    costs: Vec<[u16; 2]>,
    feedback: Feedback,
    low: u64,
    range: u32,
    carry: u8,
    pending: usize,
    encoded: Vec<u8>,
}

impl Coder {
    fn new(spec: ModelSpec) -> Self {
        let prices =
            std::array::from_fn(|i| (256.0 * (2048.0 / i.max(1) as f64).log2()).round() as u32);
        let nprobs = spec.nprobs();
        Self {
            spec,
            p: vec![1024; nprobs],
            anchor: 0,
            prices,
            costs: vec![[256; 2]; nprobs],
            feedback: Feedback::default(),
            low: 0,
            range: u32::MAX,
            carry: 0,
            pending: 1,
            encoded: Vec::new(),
        }
    }

    fn update(&mut self, index: usize, slope: i32) {
        let p = self.p[index] as usize;
        let weight = self.feedback.strength * slope;
        let zero = self.prices[p] as i32 + ((2048 - p) as i32 >> self.spec.rate) * weight / 2048;
        let one = self.prices[2048 - p] as i32 - (p as i32 >> self.spec.rate) * weight / 2048;
        self.costs[index] = [zero.max(1) as u16, one.max(1) as u16];
    }

    fn shift(&mut self) {
        let lo = self.low as u32;
        let high = (self.low >> 32) as u8;
        if lo < 0xff00_0000 || high != 0 {
            self.encoded.push(self.carry.wrapping_add(high));
            self.encoded.resize(self.encoded.len() + self.pending - 1, 255u8.wrapping_add(high));
            self.carry = (lo >> 24) as u8;
            self.pending = 0;
        }
        self.pending += 1;
        self.low = (lo << 8) as u64;
    }

    #[inline(always)]
    fn bit<const WRITE: bool>(&mut self, index: usize, bit: usize) -> u32 {
        if !WRITE {
            return u32::from(self.costs[index][bit]);
        }
        let prob = self.p[index] as u32;
        let exact_fp = self.prices[if bit == 0 { prob as usize } else { 2048 - prob as usize }];
        if self.feedback.record && self.feedback.strength != 0 {
            const SCALE: i32 = 94_548;
            let slope = if bit == 0 { -SCALE / prob as i32 } else { SCALE / (2048 - prob as i32) };
            self.feedback.events.push((index as u16, slope as i16));
        }
        let bound = (self.range >> 11) * prob;
        let rate = self.spec.rate;
        if bit == 0 {
            self.range = bound;
            self.p[index] += (2048 - prob as u16) >> rate;
        } else {
            self.range -= bound;
            self.low += bound as u64;
            self.p[index] -= prob as u16 >> rate;
        }
        let slope = if self.feedback.events.is_empty() || self.feedback.record {
            0
        } else {
            let (model, value) = self.feedback.events[self.feedback.cursor];
            assert_eq!(model as usize, index);
            self.feedback.cursor += 1;
            i32::from(value)
        };
        if !self.feedback.record {
            self.update(index, slope);
        }
        if self.range < 1 << 24 {
            self.range <<= 8;
            self.shift();
        }
        exact_fp
    }

    #[inline]
    fn tree<const WRITE: bool>(&mut self, root: usize, n: usize, value: usize, reverse: bool) -> u32 {
        let (mut node, mut cost) = (1, 0);
        for i in 0..n {
            let bit = (value >> if reverse { i } else { n - 1 - i }) & 1;
            cost += self.bit::<WRITE>(root + node, bit);
            node = node * 2 + bit;
        }
        cost
    }

    fn length<const WRITE: bool>(&mut self, base: usize, ps: usize, n: usize) -> u32 {
        let mut cost = self.bit::<WRITE>(base, (n >= 10) as usize);
        if n < 10 {
            return cost + self.tree::<WRITE>(base + 2 + ps * 8, 3, n - 2, false);
        }
        cost += self.bit::<WRITE>(base + 1, (n >= 18) as usize);
        if n < 18 {
            cost + self.tree::<WRITE>(base + 130 + ps * 8, 3, n - 10, false)
        } else {
            cost + self.tree::<WRITE>(base + 258, 8, n - 18, false)
        }
    }

    fn distance<const WRITE: bool>(&mut self, n: usize, mut offset: usize) -> u32 {
        let mut extra = 0;
        if self.spec.threshold != usize::MAX && offset >= self.spec.threshold && offset < (4 << 20) {
            let delta = offset as i32 - self.anchor as i32;
            if WRITE {
                self.anchor = offset;
            }
            if delta & 3 == 0 && (-1536..1536).contains(&delta) {
                offset = ((delta >> 1) ^ (delta >> 31)) as usize;
                extra = 44;
            }
        }
        let slot = if offset < 4 {
            offset
        } else {
            let msb = offset.ilog2() as usize;
            2 * msb + ((offset >> (msb - 1)) & 1)
        };
        let cost = self.tree::<WRITE>(POS_SLOT + (n - 2).min(3) * 64, 6, slot + extra, false);
        if slot < 4 {
            return cost;
        }
        let bits = (slot >> 1) - 1;
        if slot < 14 {
            let start = (2 | (slot & 1)) << bits;
            return cost + self.tree::<WRITE>(SPEC_POS + start - slot - 1, bits, offset, true);
        }
        if WRITE {
            for i in (4..bits).rev() {
                self.range >>= 1;
                if (offset >> i) & 1 != 0 {
                    self.low += self.range as u64;
                }
                if self.range < 1 << 24 {
                    self.range <<= 8;
                    self.shift();
                }
            }
        }
        cost + (bits - 4) as u32 * 256 + self.tree::<WRITE>(ALIGN, 4, offset, true)
    }

    fn literal<const WRITE: bool>(&mut self, data: &[u8], pos: usize, state: State) -> u32 {
        let key = if self.spec.trained {
            let lane = pos & 3;
            let prev_class = if lane == 0 {
                if let Some(prev_tbl) = &self.spec.prev_op {
                    let prev_b0 = if pos >= 4 { data[pos - 4] } else { 0 };
                    prev_tbl[(prev_b0 >> 2) as usize]
                } else {
                    0
                }
            } else {
                0
            };
            let labels = if lane == 0 { 0 } else { self.spec.operands[data[pos & !3] as usize] };
            word_class(lane, labels, self.spec.prev_op.is_some(), prev_class)
        } else {
            let prev = if pos == 0 { 0 } else { data[pos - 1] as usize };
            ((pos & 3) << 1) | (prev >> 7)
        };
        let base = LITERAL + 768 * key;
        let mut cost = self.bit::<WRITE>(state.mode * 16 + (pos & 3), 0);
        for (context, bit) in literal_bits(data, pos, state) {
            cost += self.bit::<WRITE>(base + context, bit);
        }
        cost
    }

    fn prefix<const WRITE: bool>(
        &mut self,
        s: usize,
        ps: usize,
        rep: Option<usize>,
        short: bool,
    ) -> u32 {
        let mut cost = self.bit::<WRITE>(s * 16 + ps, 1);
        cost += self.bit::<WRITE>(IS_REP + s, rep.is_some() as usize);
        if let Some(r) = rep {
            cost += self.bit::<WRITE>(IS_REP_G0 + s, (r != 0) as usize);
            if r == 0 {
                cost += self.bit::<WRITE>(IS_REP0_LONG + s * 16 + ps, !short as usize);
            } else {
                cost += self.bit::<WRITE>(IS_REP_G1 + s, (r != 1) as usize);
                if r > 1 {
                    cost += self.bit::<WRITE>(IS_REP_G2 + s, r - 2);
                }
            }
        }
        cost
    }

    fn emit(&mut self, data: &[u8], pos: usize, state: State, t: Token) -> u32 {
        if t.dist == 0 {
            return self.literal::<true>(data, pos, state);
        }
        let rep = state.recent.iter().position(|&d| d == t.dist);
        let mut cost = self.prefix::<true>(state.mode, pos & 3, rep, t.len == 1);
        if t.len > 1 {
            cost += self.length::<true>(if rep.is_some() { REP_LEN } else { LEN_CODER }, pos & 3, t.len);
            if rep.is_none() {
                cost += self.distance::<true>(t.len, (t.dist - 1) as usize);
            }
        }
        cost
    }

    fn finish(mut self, n: usize, state: State, end_marker: bool) -> Vec<u8> {
        if end_marker {
            self.prefix::<true>(state.mode, n & 3, None, false);
            self.length::<true>(LEN_CODER, n & 3, 2);
            self.distance::<true>(2, u32::MAX as usize);
        }
        for _ in 0..5 {
            self.shift();
        }
        let mut out = self.spec.header_bytes();
        out.extend_from_slice(&self.encoded);
        out
    }
}

fn match_len(data: &[u8], pos: usize, dist: u32) -> usize {
    let d = dist as usize;
    if d > pos {
        return 0;
    }
    let end = (data.len() - pos).min(MAX_MATCH);
    let mut n = 0;
    while n + 8 <= end && data[pos + n..pos + n + 8] == data[pos + n - d..pos + n - d + 8] {
        n += 8;
    }
    while n < end && data[pos + n] == data[pos + n - d] {
        n += 1;
    }
    n
}

#[derive(Clone, Copy)]
struct Group {
    parent: u32,
    len: u16,
    last: u32,
}

struct Prefixes {
    leaf: Vec<u32>,
    nodes: Vec<Group>,
}

impl Prefixes {
    fn new(data: &[u8]) -> Self {
        let suffix = |i: u32| &data[i as usize..(i as usize + MAX_MATCH).min(data.len())];
        let mut order: Vec<u32> = (0..data.len() as u32).collect();
        order.sort_unstable_by(|&a, &b| suffix(a).cmp(suffix(b)));
        let mut leaf = vec![0; data.len()];
        let mut nodes = vec![Group { parent: 0, len: 1, last: u32::MAX }];
        let mut top = 0;
        for pair in order.windows(2) {
            let (a, b) = (pair[0] as usize, pair[1] as usize);
            let n = match_len(data, a.max(b), a.abs_diff(b) as u32) as u16;
            let mut child = 0;
            while top != 0 && nodes[top].len > n {
                child = top;
                top = nodes[top].parent as usize;
            }
            if n > nodes[top].len {
                let key = nodes.len() as u32;
                nodes.push(Group { parent: top as u32, len: n, last: u32::MAX });
                if child == 0 {
                    leaf[a] = key;
                } else {
                    nodes[child].parent = key;
                }
                top = key as usize;
            }
            leaf[b] = top as u32;
        }
        Self { leaf, nodes }
    }

    fn matches(&mut self, pos: usize, window: usize, out: &mut Vec<Token>) {
        let mut id = self.leaf[pos];
        let mut nearest = u32::MAX;
        out.clear();
        while id != 0 {
            let node = &mut self.nodes[id as usize];
            let prev = std::mem::replace(&mut node.last, pos as u32) as usize;
            if prev < pos {
                let dist = (pos - prev) as u32;
                if dist < nearest && dist as usize <= window {
                    out.push(Token { len: node.len as usize, dist });
                    nearest = dist;
                }
            }
            id = node.parent;
        }
        out.reverse();
    }
}

enum Matches {
    Chain { two: Vec<u32>, prev: Vec<u32> },
    Tree(Prefixes),
    Saved { offsets: Vec<u32>, pairs: Vec<u32> },
}

impl Matches {
    fn save(mut self, data: &[u8], window: usize, start: usize) -> Self {
        let mut offsets = vec![0; data.len() + 1];
        let (mut hits, mut pairs) = (Vec::new(), Vec::new());
        for pos in 0..data.len() {
            if pos < start && matches!(self, Self::Chain { .. }) {
                continue;
            }
            self.matches(data, pos, window, &mut hits);
            if pos < start {
                continue;
            }
            if pairs.len() + hits.len() > data.len() * 6 {
                return self;
            }
            pairs.extend(hits.iter().map(|t| (t.dist << 9) | t.len as u32));
            offsets[pos + 1] = pairs.len() as u32;
        }
        Self::Saved { offsets, pairs }
    }

    fn chain(data: &[u8]) -> Self {
        let mut short = vec![u32::MAX; 65536];
        let mut heads = vec![u32::MAX; 1 << 20];
        let mut two = vec![u32::MAX; data.len()];
        let mut prev = two.clone();
        for (i, pair) in data.windows(2).enumerate() {
            let k = pair[0] as usize * 256 + pair[1] as usize;
            two[i] = std::mem::replace(&mut short[k], i as u32);
            if let Some(&v) = data.get(i + 2) {
                let hash = ((k as u32 * 256 + v as u32).wrapping_mul(0x9e37_79b9) >> 12) as usize;
                prev[i] = std::mem::replace(&mut heads[hash], i as u32);
            }
        }
        Self::Chain { two, prev }
    }

    fn matches(&mut self, data: &[u8], pos: usize, window: usize, out: &mut Vec<Token>) {
        let (two, prev) = match self {
            Self::Chain { two, prev } => (two, prev),
            Self::Tree(tree) => return tree.matches(pos, window, out),
            Self::Saved { offsets, pairs } => {
                out.clear();
                let hits = &pairs[offsets[pos] as usize..offsets[pos + 1] as usize];
                out.extend(hits.iter().map(|v| Token { dist: v >> 9, len: (v & 511) as usize }));
                return;
            }
        };
        out.clear();
        let first = pos.saturating_sub(window);
        let near = two[pos] as usize;
        let mut best = 2;
        if near < pos && near >= first {
            let dist = (pos - near) as u32;
            best = match_len(data, pos, dist);
            out.push(Token { len: best, dist });
        }
        let mut j = prev[pos] as usize;
        for _ in 0..192 {
            if j >= pos || j < first || best >= MAX_MATCH || pos + best >= data.len() {
                break;
            }
            if data[j + best] == data[pos + best] {
                let dist = (pos - j) as u32;
                let n = match_len(data, pos, dist);
                if n > best {
                    best = n;
                    out.push(Token { len: n, dist });
                }
            }
            j = prev[j] as usize;
        }
    }
}

#[derive(Clone, Copy)]
struct Path {
    state: State,
    price: u64,
    parent: usize,
    token: Token,
}

const EMPTY: Path = Path { state: START, price: u64::MAX, parent: 0, token: BYTE };

#[derive(Clone, Copy)]
struct Beam<const W: usize> {
    paths: [Path; W],
    ceiling: u64,
}

#[inline(always)]
fn add<const W: usize>(beam: &mut Beam<W>, before: Path, parent: usize, cost: u32, token: Token) {
    let price = before.price + cost as u64;
    if price >= beam.ceiling {
        return;
    }
    let paths = &mut beam.paths;
    let mut slot = 0;
    let state = before.state.next(token);
    for (i, path) in paths.iter().enumerate() {
        if path.price == u64::MAX || path.state == state {
            slot = i;
            break;
        }
        if path.price > paths[slot].price {
            slot = i;
        }
    }
    if price < paths[slot].price {
        if paths[slot].state != state && paths[slot].price != u64::MAX {
            beam.ceiling = paths[slot].price;
        }
        paths[slot] = Path { state, price, parent, token };
    }
}

fn lengths(lo: usize, hi: usize) -> impl Iterator<Item = usize> {
    let cap = hi.min(20);
    let extra_start = ((cap + 4) & !3).max(lo);
    let step4 = (extra_start..hi).step_by(4).take(4);
    (lo..=cap).chain(step4).chain((hi >= lo && hi > cap).then_some(hi))
}

fn parse<const W: usize>(
    data: &[u8],
    index: &mut Matches,
    prior: &[Token],
    mut coder: Coder,
    look: usize,
    start: usize,
    window: usize,
) -> Vec<Token> {
    let empty = Beam { paths: [EMPTY; W], ceiling: u64::MAX };
    let mut paths = [empty; MAX_MATCH + 1];
    let mut back = Vec::with_capacity(data.len() - start + 1);
    paths[start % (MAX_MATCH + 1)].paths[0].price = 0;
    let (mut trained, mut state, mut count) = (start, START, 0);
    let mut matches = Vec::new();
    let mut priced = Vec::new();
    if let Matches::Tree(prefixes) = index {
        for p in &mut prefixes.nodes {
            p.last = u32::MAX;
        }
        for pos in 0..start {
            prefixes.matches(pos, window, &mut matches);
        }
    }
    for pos in start..data.len() {
        index.matches(data, pos, window, &mut matches);
        while !prior.is_empty() && trained < (pos + look).min(data.len()) {
            let t = prior[count];
            coder.emit(data, trained, state, t);
            trained += t.len;
            state = state.next(t);
            count += 1;
        }
        let ps = pos & 3;
        priced.clear();
        let mut from = 2;
        for &Token { len: n, dist } in &matches {
            let off = (dist - 1) as usize;
            let long = coder.distance::<false>(5, off);
            for len in lengths(from, n) {
                let extra = if len < 5 { coder.distance::<false>(len, off) } else { long };
                priced.push((Token { len, dist }, coder.length::<false>(LEN_CODER, ps, len) + extra));
            }
            from = n + 1;
        }
        let mut repeated = [0; MAX_MATCH + 1];
        let mut recent = [(0, 0); 16];
        let mut literals = [0; 10];
        for j in 0..W {
            let path = paths[pos % (MAX_MATCH + 1)].paths[j];
            if path.price == u64::MAX {
                break;
            }
            let st = path.state;
            let k = if st.mode < 7 {
                9
            } else {
                (data[pos] ^ data[pos - st.recent[0] as usize]).leading_zeros() as usize
            };
            let flag = coder.bit::<false>(st.mode * 16 + ps, 0);
            if literals[k] == 0 {
                literals[k] = coder.literal::<false>(data, pos, st) - flag;
            }
            let lit = literals[k] + flag;
            add(&mut paths[(pos + 1) % (MAX_MATCH + 1)], path, j, lit, BYTE);
            for (r, &dist) in st.recent.iter().enumerate() {
                if st.recent[..r].contains(&dist) {
                    continue;
                }
                let cell = &mut recent[(dist.wrapping_mul(0x9e37_79b9) >> 28) as usize];
                if cell.0 != dist {
                    *cell = (dist, match_len(data, pos, dist));
                }
                let n = cell.1;
                if n == 0 {
                    continue;
                }
                if r == 0 {
                    let cost = coder.prefix::<false>(st.mode, ps, Some(0), true);
                    add(&mut paths[(pos + 1) % (MAX_MATCH + 1)], path, j, cost, Token { len: 1, dist });
                }
                let base = coder.prefix::<false>(st.mode, ps, Some(r), false);
                for len in lengths(2, n) {
                    if repeated[len] == 0 {
                        repeated[len] = coder.length::<false>(REP_LEN, ps, len);
                    }
                    let cost = base + repeated[len];
                    add(&mut paths[(pos + len) % (MAX_MATCH + 1)], path, j, cost, Token { len, dist });
                }
            }
            let base = coder.prefix::<false>(st.mode, ps, None, false);
            for &(token, cost) in &priced {
                let beam = &mut paths[(pos + token.len) % (MAX_MATCH + 1)];
                if path.price + u64::from(base + cost) < beam.ceiling && !st.recent.contains(&token.dist) {
                    add(beam, path, j, base + cost, token);
                }
            }
        }
        back.push(paths[pos % (MAX_MATCH + 1)].paths.map(|p| (p.token.dist, p.token.len as u16, p.parent as u8)));
        paths[pos % (MAX_MATCH + 1)] = empty;
        if trained == pos {
            let t = if prior.is_empty() {
                matches.last().copied().filter(|m| m.len >= 3).unwrap_or(BYTE)
            } else {
                prior[count]
            };
            coder.emit(data, pos, state, t);
            trained += t.len;
            state = state.next(t);
            count += 1;
        }
    }
    let mut tokens = Vec::new();
    let mut pos = data.len();
    let last = &paths[pos % (MAX_MATCH + 1)].paths;
    back.push(last.map(|p| (p.token.dist, p.token.len as u16, p.parent as u8)));
    let mut j = (0..W).min_by_key(|&i| last[i].price).unwrap();
    while pos > start {
        let (dist, n, i) = back[pos - start][j];
        tokens.push(Token { len: n as usize, dist });
        j = i as usize;
        pos -= n as usize;
    }
    tokens.reverse();
    tokens
}

fn encode_tokens(
    data: &[u8],
    tokens: &[Token],
    spec: ModelSpec,
    prefix: usize,
    strength: i32,
    end_marker: bool,
    record_attribution: bool,
) -> (Vec<u8>, Feedback, Attribution) {
    let mut coder = Coder::new(spec);
    coder.feedback.record = strength != 0;
    coder.feedback.strength = strength;
    let mut attr = Attribution::default();
    if record_attribution {
        attr.byte_cost_fp.resize(data.len() - prefix, 0);
    }
    let mut state = START;
    let mut pos = prefix;
    for &t in tokens {
        let cost = coder.emit(data, pos, state, t);
        if record_attribution {
            if t.dist == 0 {
                attr.literal_bits_fp += u64::from(cost);
                attr.literal_count += 1;
                attr.lane_bits_fp[pos & 3] += u64::from(cost);
                attr.byte_cost_fp[pos - prefix] = cost;
            } else {
                let is_rep = state.recent.contains(&t.dist);
                if t.len == 1 {
                    attr.short_rep_bits_fp += u64::from(cost);
                    attr.short_rep_count += 1;
                } else if is_rep {
                    attr.rep_bits_fp += u64::from(cost);
                    attr.rep_count += 1;
                } else {
                    attr.match_bits_fp += u64::from(cost);
                    attr.match_count += 1;
                }
                let base = cost / t.len as u32;
                let rem = cost % t.len as u32;
                for k in 0..t.len {
                    let c = base + u32::from((k as u32) < rem);
                    attr.byte_cost_fp[pos - prefix + k] = c;
                    attr.lane_bits_fp[(pos + k) & 3] += u64::from(c);
                }
            }
        }
        state = state.next(t);
        pos += t.len;
    }
    assert_eq!(pos, data.len());
    let mut trace = std::mem::take(&mut coder.feedback);
    trace.record = false;
    (coder.finish(pos, state, end_marker), trace, attr)
}

/// Verify a stream via `prom_unpack::decode_ref` and return consumed byte count.
pub fn verify_and_trim(data: &[u8], prefix: usize, stream: &[u8]) -> usize {
    let mut out = vec![0u8; data.len()];
    out[..prefix].copy_from_slice(&data[..prefix]);
    let mut probs = vec![0u16; SHJP_PROBS_28 + 160];
    let mut consumed = 0usize;
    let args = DecodeArgs {
        in_ptr: stream.as_ptr() as usize,
        in_end: stream.as_ptr() as usize + stream.len(),
        out_ptr: out.as_mut_ptr() as usize,
        limit: out.len(),
        probs: probs.as_mut_ptr() as usize,
        preset: prefix,
        ring_mask: usize::MAX,
        lane_xor: 0,
        tables_buf: 0,
        tick_fn: 0,
        tick_ctx: 0,
    };
    let rc = unsafe { prom_unpack::decode_ref(&args, Some(&mut consumed)) };
    assert_eq!(rc, RC_OK, "prom-unpack decode_ref rejected encoded stream");
    assert_eq!(out, data, "prom-unpack decoded output mismatch");
    consumed
}

#[allow(clippy::too_many_arguments)]
fn run_parse(
    data: &[u8],
    index: &mut Matches,
    prior: &[Token],
    spec: ModelSpec,
    mut trace: Feedback,
    width: usize,
    look: usize,
    start: usize,
    window: usize,
) -> Vec<Token> {
    let mut coder = Coder::new(spec);
    if !trace.events.is_empty() {
        let slopes = trace.reverse(coder.p.len(), coder.spec.rate);
        coder.feedback = trace;
        for (i, g) in slopes.into_iter().enumerate() {
            coder.update(i, g);
        }
    }
    match width {
        1 => parse::<1>(data, index, prior, coder, look, start, window),
        4 => parse::<4>(data, index, prior, coder, look, start, window),
        8 => parse::<8>(data, index, prior, coder, look, start, window),
        16 => parse::<16>(data, index, prior, coder, look, start, window),
        _ => parse::<8>(data, index, prior, coder, look, start, window),
    }
}

/// Encode `data[prefix..]` (with optional preset dictionary `data[..prefix]`) using the smallest
/// verified SHJP v1 / LZMA1 stream found across models, rates, prev-op clustering, and far-delta.
pub fn encode_best(data: &[u8], prefix: usize, cfg: &EncodeConfig) -> EncodedStream {
    assert!(prefix <= data.len() && data.len() <= (4 << 20));
    let mut tree_index = Matches::Tree(Prefixes::new(data)).save(data, cfg.window, prefix);
    let mut chain_index = Matches::chain(data).save(data, cfg.window, prefix);

    // Bootstrap tokens under plain LZMA1 to train MIPS word/prev-opcode models.
    let mut seed_tokens = Vec::new();
    for _ in 0..3 {
        seed_tokens = run_parse(
            data,
            &mut tree_index,
            &seed_tokens,
            ModelSpec::plain(),
            Feedback::default(),
            4,
            0,
            prefix,
            cfg.window,
        );
    }

    let operands = word_model::train_operands(data, &seed_tokens, prefix);
    let prev_op_2 = word_model::train_prev_op_bits(data, &seed_tokens, prefix, 1);
    let prev_op_4 = word_model::train_prev_op_bits(data, &seed_tokens, prefix, 2);
    let prev_op_8 = word_model::train_prev_op_bits(data, &seed_tokens, prefix, 3);

    let mut candidates: Vec<ModelSpec> = Vec::new();
    if cfg.try_plain {
        candidates.push(ModelSpec::plain());
    }
    for &rate in &cfg.try_rates {
        candidates.push(ModelSpec {
            trained: true,
            operands,
            prev_op: None,
            rate,
            threshold: usize::MAX,
        });
        if cfg.try_prev_op {
            for tbl in [prev_op_2, prev_op_4, prev_op_8] {
                candidates.push(ModelSpec {
                    trained: true,
                    operands,
                    prev_op: Some(tbl),
                    rate,
                    threshold: usize::MAX,
                });
            }
        }
    }

    let mut best_spec = ModelSpec::plain();
    let mut best_tokens: Vec<Token> = Vec::new();
    let mut best_bytes: Vec<u8> = Vec::new();

    // Score each candidate model on the exact suffix-tree parse first, then run full multi-pass
    // gradient refinement on the top model(s).
    let mut ranked: Vec<(usize, ModelSpec, Vec<Token>)> = Vec::new();
    for spec in candidates {
        let mut prior = seed_tokens.clone();
        let mut trace = Feedback::default();
        let mut local_best = (usize::MAX, Vec::new());
        for _ in 0..2 {
            prior = run_parse(
                data,
                &mut tree_index,
                &prior,
                spec.clone(),
                trace,
                cfg.beam_width.min(8),
                cfg.lookahead,
                prefix,
                cfg.window,
            );
            let (mut buf, recorded, _) =
                encode_tokens(data, &prior, spec.clone(), prefix, 0, cfg.end_marker, false);
            if !cfg.end_marker {
                let consumed = verify_and_trim(data, prefix, &buf);
                buf.truncate(consumed);
            }
            trace = recorded;
            if buf.len() < local_best.0 {
                local_best = (buf.len(), prior.clone());
            }
        }
        ranked.push((local_best.0, spec, local_best.1));
    }
    ranked.sort_by_key(|r| r.0);

    // Run full multi-pass + gradient feedback + chain/tree competition on the top 2 models.
    for (_, base_spec, _) in ranked.into_iter().take(2) {
        for use_tree in [true, false] {
            let index = if use_tree { &mut tree_index } else { &mut chain_index };
            let mut first: Option<Vec<Token>> = None;
            for &strength in &cfg.feedback_weights {
                let mut prior = Vec::new();
                let mut trace = Feedback::default();
                for pass in 0..cfg.passes {
                    let next = match (pass, &first) {
                        (0, Some(saved)) => saved.clone(),
                        _ => run_parse(
                            data,
                            index,
                            &prior,
                            base_spec.clone(),
                            trace,
                            cfg.beam_width,
                            cfg.lookahead,
                            prefix,
                            cfg.window,
                        ),
                    };
                    if pass == 0 && first.is_none() && cfg.feedback_weights.len() > 1 {
                        first = Some(next.clone());
                    }
                    if next == prior && pass > 0 {
                        break;
                    }
                    prior = next;
                    let (mut buf, recorded, _) = encode_tokens(
                        data,
                        &prior,
                        base_spec.clone(),
                        prefix,
                        strength,
                        cfg.end_marker,
                        false,
                    );
                    if !cfg.end_marker {
                        let consumed = verify_and_trim(data, prefix, &buf);
                        buf.truncate(consumed);
                    }
                    trace = recorded;
                    if best_bytes.is_empty() || buf.len() < best_bytes.len() {
                        best_bytes = buf;
                        best_spec = base_spec.clone();
                        best_tokens = prior.clone();
                    }
                }
            }
        }
    }

    // Adaptive history refinement on the winning SHJP model tables.
    if best_spec.trained {
        let mut tuned = best_spec.clone();
        tuned.operands =
            word_model::tune_operands(data, &best_tokens, prefix, tuned.rate, tuned.operands);
        if let Some(prev) = tuned.prev_op {
            tuned.prev_op = Some(word_model::tune_prev_op(data, &best_tokens, prefix, tuned.rate, prev));
        }
        let (mut buf, _, _) =
            encode_tokens(data, &best_tokens, tuned.clone(), prefix, 0, cfg.end_marker, false);
        if !cfg.end_marker {
            let consumed = verify_and_trim(data, prefix, &buf);
            buf.truncate(consumed);
        }
        if buf.len() < best_bytes.len() {
            best_bytes = buf;
            best_spec = tuned;
        }
    }

    // Far-delta threshold sweep + repricing on SHJP streams.
    if best_spec.trained && cfg.try_far_delta && data.len() > (8 << 13) {
        let mut improved_far = false;
        for unit in [8u8, 16, 24, 32, 40, 44, 48, 64, 80, 96, 112, 128, 160] {
            let threshold = (unit as usize) << 13;
            if threshold >= data.len() {
                break;
            }
            let mut trial = best_spec.clone();
            trial.threshold = threshold;
            let (mut buf, _, _) =
                encode_tokens(data, &best_tokens, trial.clone(), prefix, 0, cfg.end_marker, false);
            if !cfg.end_marker {
                let consumed = verify_and_trim(data, prefix, &buf);
                buf.truncate(consumed);
            }
            if buf.len() < best_bytes.len() {
                best_bytes = buf;
                best_spec = trial;
                improved_far = true;
            }
        }
        if improved_far {
            let strength = cfg.feedback_weights.last().copied().unwrap_or(0);
            let mut prior = best_tokens.clone();
            let (_, mut trace, _) =
                encode_tokens(data, &prior, best_spec.clone(), prefix, strength, cfg.end_marker, false);
            for _ in 0..cfg.passes.min(4) {
                let next = run_parse(
                    data,
                    &mut tree_index,
                    &prior,
                    best_spec.clone(),
                    trace,
                    cfg.beam_width,
                    cfg.lookahead,
                    prefix,
                    cfg.window,
                );
                if next == prior {
                    break;
                }
                prior = next;
                let (mut buf, recorded, _) =
                    encode_tokens(data, &prior, best_spec.clone(), prefix, strength, cfg.end_marker, false);
                if !cfg.end_marker {
                    let consumed = verify_and_trim(data, prefix, &buf);
                    buf.truncate(consumed);
                }
                trace = recorded;
                if buf.len() < best_bytes.len() {
                    best_bytes = buf;
                    best_tokens = prior.clone();
                }
            }
        }
    }

    // Final attributed encode & strict round-trip verification.
    let (mut final_bytes, _, attribution) =
        encode_tokens(data, &best_tokens, best_spec.clone(), prefix, 0, cfg.end_marker, true);
    let consumed = verify_and_trim(data, prefix, &final_bytes);
    if !cfg.end_marker {
        final_bytes.truncate(consumed);
    }

    EncodedStream {
        bytes: final_bytes,
        mode: if best_spec.trained { MODE_SHJP1 } else { MODE_LZMA1 },
        flags: if best_spec.trained { best_spec.flags() } else { 0 },
        far_thresh_8k: if best_spec.trained { best_spec.thresh_8k() } else { 0 },
        tokens: best_tokens.len(),
        attribution,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shjp_encodes_and_round_trips_synthetic_mips_code_with_attribution() {
        // Synthetic MIPS-like instruction patterns (lui/addiu/lw/sw/jal/nop)
        let mut data = Vec::with_capacity(4096);
        for i in 0..1024u32 {
            let word: u32 = match i % 6 {
                0 => 0x3c04_bfc0 | ((i / 6) & 3),
                1 => 0x2484_0000 | ((i * 4) & 0xfff),
                2 => 0x8c82_0000 | ((i * 8) & 0xfff),
                3 => 0x0c00_1000 | ((i * 3) & 0x3ff),
                4 => 0x0000_0000,
                _ => 0xac82_0000 | ((i * 8) & 0xfff),
            };
            data.extend_from_slice(&word.to_be_bytes());
        }
        let cfg = EncodeConfig::fast();
        let enc = encode_best(&data, 0, &cfg);
        assert!(enc.bytes.len() < data.len() / 2, "got {} of {}", enc.bytes.len(), data.len());
        assert_eq!(enc.attribution.byte_cost_fp.len(), data.len());
        let attr_bytes = enc.attribution.total_bits() / 8.0;
        let header = if enc.mode == MODE_SHJP1 {
            if enc.flags & FLAG_PREV_OP != 0 { 323.0 } else { 259.0 }
        } else {
            0.0
        };
        let payload = enc.bytes.len() as f64 - header;
        assert!((attr_bytes - payload).abs() < 16.0, "attr {attr_bytes:.1} vs payload {payload:.1}");
    }

    #[test]
    fn preset_dictionary_and_far_delta_round_trip() {
        let prefix = 0x22000;
        let mut data: Vec<u8> = (0..prefix).map(|i| ((i * 11 + i / 13) % 251) as u8).collect();
        let mut dist = 0x18000usize;
        for delta in [0isize, -12, -1536, 1532, 80, -4] {
            dist = (dist as isize + delta) as usize;
            let at = data.len() - dist;
            data.extend_from_within(at..at + 64);
        }
        let cfg = EncodeConfig { passes: 2, beam_width: 4, feedback_weights: vec![0], ..EncodeConfig::fast() };
        let enc = encode_best(&data, prefix, &cfg);
        assert_eq!(verify_and_trim(&data, prefix, &enc.bytes), enc.bytes.len());
    }

    #[test]
    fn far_delta_refinement_with_feedback_does_not_panic() {
        // Build MIPS-like prefix + target with shifted far matches so SHJP v1 activates
        // far-delta refinement under non-zero gradient feedback across multiple passes.
        let mut data = Vec::with_capacity(0x30000);
        let ops = [0x3c04_0000u32, 0x2484_0000, 0x8c82_0000, 0xac82_0000, 0x0c00_0000, 0x27bd_ffe0];
        let mut x = 0x1234_5678u32;
        for i in 0..(0x24000 / 4) {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            let w = ops[i % ops.len()] | ((x >> 16) & 0x03ff_ffff) & 0x03ff_fffc;
            data.extend_from_slice(&w.to_be_bytes());
        }
        let prefix = data.len();
        // Mix literals (so SHJP v1 wins over plain LZMA1) with 4-byte-aligned far matches.
        let mut dist = 0x20000usize;
        for step in 0..80usize {
            let delta: isize = match step % 5 {
                0 => 4,
                1 => -8,
                2 => 16,
                3 => -12,
                _ => 24,
            };
            dist = (dist as isize + delta) as usize;
            let at = data.len() - dist;
            data.extend_from_within(at..at + 16);
            for k in 0..4usize {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let w = ops[(step + k) % ops.len()] | ((x >> 18) & 0x3ffc);
                data.extend_from_slice(&w.to_be_bytes());
            }
        }
        let cfg = EncodeConfig {
            passes: 4,
            beam_width: 4,
            feedback_weights: vec![4],
            try_plain: false,
            try_prev_op: false,
            try_far_delta: true,
            ..EncodeConfig::fast()
        };
        let enc = encode_best(&data, prefix, &cfg);
        assert_eq!(enc.mode, MODE_SHJP1);
        assert_ne!(enc.flags & FLAG_FAR_DELTA, 0, "expected far-delta refinement to activate");
        assert_eq!(verify_and_trim(&data, prefix, &enc.bytes), enc.bytes.len());
    }
}
