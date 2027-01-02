//! Cross-endian MIPS transforms: word byte-swap, jump-target redirects, HI16/LO16 address
//! redirects on disposable dictionaries, and adaptive 256-byte page XOR deltas.
use std::collections::HashMap;

pub fn swap32(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let (chunks, rem) = data.as_chunks::<4>();
    for chunk in chunks {
        out.extend_from_slice(&[chunk[3], chunk[2], chunk[1], chunk[0]]);
    }
    out.extend_from_slice(rem);
    out
}

const TARGET_MASK: u32 = 0x0007_ffff;
const JUMP_MATCH_MASK: u32 = 0xfbf8_0000;
const JUMP_MATCH_VAL: u32 = 0x0bf0_0000;

fn jump_anchors(words: &[u32]) -> Vec<(([u32; 4], usize), u32)> {
    let normal: Vec<u32> = words
        .iter()
        .map(|&w| if w & JUMP_MATCH_MASK == JUMP_MATCH_VAL { w & !TARGET_MASK } else { w })
        .collect();
    let mut out = Vec::new();
    if words.len() < 4 {
        return out;
    }
    for (i, &w) in words.iter().enumerate() {
        if w & JUMP_MATCH_MASK == JUMP_MATCH_VAL {
            let lo = i.saturating_sub(5);
            let hi = (i + 3).min(words.len() - 3);
            for j in lo..hi {
                let win = [normal[j], normal[j + 1], normal[j + 2], normal[j + 3]];
                out.push(((win, i - j), w & TARGET_MASK));
            }
        }
    }
    out
}

/// Predict BE->LE `j`/`jal` targets in a disposable dictionary using 4-instruction anchor voting.
/// Returns `(compact_delta_table, predicted_le_words_bytes)`.
pub fn redirects_j_jal(be_code: &[u8], le_code: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut source: Vec<u32> = be_code
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| u32::from_be_bytes(c))
        .collect();
    let linked: Vec<u32> = le_code
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| u32::from_le_bytes(c))
        .collect();

    let mut unique: HashMap<([u32; 4], usize), Option<u32>> = HashMap::new();
    for (key, target) in jump_anchors(&linked) {
        unique
            .entry(key)
            .and_modify(|v| {
                if *v != Some(target) {
                    *v = None;
                }
            })
            .or_insert(Some(target));
    }

    let mut votes: HashMap<u32, HashMap<u32, usize>> = HashMap::new();
    for (key, old) in jump_anchors(&source) {
        if let Some(Some(new)) = unique.get(&key) {
            *votes.entry(old).or_default().entry(*new).or_default() += 1;
        }
    }

    let mut mapped: HashMap<u32, u32> = HashMap::new();
    let src_len = source.len() as u32;
    for w in &mut source {
        let old = *w & TARGET_MASK;
        if *w & JUMP_MATCH_MASK != JUMP_MATCH_VAL || old >= src_len {
            continue;
        }
        let new = *mapped.entry(old).or_insert_with(|| {
            votes
                .get(&old)
                .and_then(|c| c.iter().max_by_key(|&(&t, &n)| (n, std::cmp::Reverse(t))).map(|(&t, _)| t))
                .unwrap_or(old)
        });
        *w = (*w & !TARGET_MASK) | new;
    }

    let mut pairs: Vec<(u32, u32)> = mapped.into_iter().collect();
    pairs.sort_unstable_by_key(|&(old, _)| old);
    let mut table = Vec::new();
    let mut pending: u64 = 0;
    let mut bits: u32 = 0;
    let mut slide: i32 = 0;
    for (old, new) in pairs {
        let (tag, value): (u64, u64) = if new == old {
            (0, 0)
        } else {
            let diff = new as i32 - old as i32;
            let wrapped = (((diff - slide + (1 << 18)) as u32) & TARGET_MASK) as i32 - (1 << 18);
            slide = diff;
            let zz = ((wrapped << 1) ^ (wrapped >> 31)) as u32 as u64;
            let t = if zz < 16 { 1 } else if zz < (1 << 14) { 2 } else { 3 };
            (t, zz)
        };
        let width = [0u32, 4, 14, 19][tag as usize];
        pending |= ((value << 2) | tag) << bits;
        bits += 2 + width;
        while bits >= 8 {
            table.push((pending & 0xff) as u8);
            pending >>= 8;
            bits -= 8;
        }
    }
    if bits > 0 {
        table.push(pending as u8);
    }

    let mut pred = Vec::with_capacity(source.len() * 4);
    for w in source {
        pred.extend_from_slice(&w.to_le_bytes());
    }
    (table, pred)
}

#[inline]
fn is_lo16_user(op: u32) -> bool {
    // addiu(9), ori(13), lb(32), lh(33), lw(35), lbu(36), lhu(37), lwu(39), sb(40), sh(41), sw(43), ld(55), sd(63)
    matches!(op, 9 | 13 | 32 | 33 | 35 | 36 | 37 | 39 | 40 | 41 | 43 | 55 | 63)
}

/// Extract `(lui_idx, lo_idx, reg, addr, is_ori)` pairs for MIPS HI16/LO16 address formation.
fn hi_lo_pairs(words: &[u32]) -> Vec<(usize, usize, u32, u32, bool)> {
    let mut out = Vec::new();
    for i in 0..words.len() {
        let w = words[i];
        if (w >> 26) != 15 || ((w >> 21) & 31) != 0 {
            continue; // not `lui rt, imm`
        }
        let reg = (w >> 16) & 31;
        if reg == 0 {
            continue;
        }
        let hi = (w & 0xffff) << 16;
        let end = (i + 9).min(words.len());
        for (j, &u) in words.iter().enumerate().take(end).skip(i + 1) {
            let op = u >> 26;
            let rs = (u >> 21) & 31;
            let rt = (u >> 16) & 31;
            if is_lo16_user(op) && rs == reg {
                let lo = u & 0xffff;
                let is_ori = op == 13;
                let addr = if is_ori {
                    hi | lo
                } else {
                    hi.wrapping_add((lo as i16 as i32) as u32)
                };
                out.push((i, j, reg, addr, is_ori));
                if rt == reg && matches!(op, 9 | 13 | 32 | 33 | 35 | 36 | 37 | 39 | 55) {
                    break;
                }
            } else if (op == 15 && rt == reg) || matches!(op, 2 | 3) || (op == 0 && (u & 0x3f) == 8) {
                break;
            }
        }
    }
    out
}

/// Predict BE->LE `lui`+`lo16` constant/address targets onto a disposable LE-word dictionary.
/// Returns `(rewritten_pairs_count, predicted_le_words_bytes)` for offline benchmarking & dictionary seeding.
pub fn redirects_hi_lo(pred_le_bytes: &[u8], target_le_bytes: &[u8]) -> (usize, Vec<u8>) {
    let mut src: Vec<u32> = pred_le_bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| u32::from_le_bytes(c))
        .collect();
    let dst: Vec<u32> = target_le_bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| u32::from_le_bytes(c))
        .collect();

    let norm = |words: &[u32]| -> Vec<u32> {
        words
            .iter()
            .map(|&w| {
                let op = w >> 26;
                if op == 15 || is_lo16_user(op) { w & 0xffff_0000 } else { w }
            })
            .collect()
    };
    let dst_norm = norm(&dst);
    let src_norm = norm(&src);

    let mut unique: HashMap<([u32; 4], usize), Option<u32>> = HashMap::new();
    for (li, _lo, _r, addr, _ori) in hi_lo_pairs(&dst) {
        if li + 4 > dst_norm.len() {
            continue;
        }
        let key = ([dst_norm[li], dst_norm[li + 1], dst_norm[li + 2], dst_norm[li + 3]], 0);
        unique
            .entry(key)
            .and_modify(|v| {
                if *v != Some(addr) {
                    *v = None;
                }
            })
            .or_insert(Some(addr));
    }

    let mut votes: HashMap<u32, HashMap<u32, usize>> = HashMap::new();
    let src_pairs = hi_lo_pairs(&src);
    for &(li, _lo, _r, old_addr, _ori) in &src_pairs {
        if li + 4 > src_norm.len() {
            continue;
        }
        let key = ([src_norm[li], src_norm[li + 1], src_norm[li + 2], src_norm[li + 3]], 0);
        if let Some(Some(new_addr)) = unique.get(&key)
            && *new_addr != old_addr
        {
            *votes.entry(old_addr).or_default().entry(*new_addr).or_default() += 1;
        }
    }

    let mut rewritten = 0usize;
    for &(li, lo, _r, old_addr, is_ori) in &src_pairs {
        let Some(best_new) = votes
            .get(&old_addr)
            .and_then(|c| c.iter().max_by_key(|&(&a, &n)| (n, std::cmp::Reverse(a))).map(|(&a, _)| a))
        else {
            continue;
        };
        let (new_hi, new_lo) = if is_ori {
            ((best_new >> 16) & 0xffff, best_new & 0xffff)
        } else {
            let lo_s = (best_new & 0xffff) as i16 as i32;
            let hi_adj = ((best_new as i32).wrapping_sub(lo_s) >> 16) as u32 & 0xffff;
            (hi_adj, best_new & 0xffff)
        };
        src[li] = (src[li] & 0xffff_0000) | new_hi;
        src[lo] = (src[lo] & 0xffff_0000) | new_lo;
        rewritten += 1;
    }

    let mut out = Vec::with_capacity(src.len() * 4);
    for w in src {
        out.extend_from_slice(&w.to_le_bytes());
    }
    (rewritten, out)
}

/// Adaptive 256-byte page XOR delta: page `i` stores `1` in the leading flag array when at least
/// `threshold_pct` percent of 32-bit words share at least two identical bytes with `base`.
pub fn page_delta(base: &[u8], target: &[u8], threshold_pct: usize) -> Vec<u8> {
    let pages = target.len().div_ceil(256);
    let mut flags = vec![0u8; pages];
    let mut body = Vec::with_capacity(target.len());
    for (p, flag) in flags.iter_mut().enumerate().take(pages) {
        let lo = p * 256;
        let hi = (lo + 256).min(target.len());
        let t = &target[lo..hi];
        let b = if lo < base.len() { &base[lo..hi.min(base.len())] } else { &[] };
        let use_xor = if b.len() == t.len() && threshold_pct > 0 {
            let mut same = 0usize;
            for (&x, &y) in t.iter().zip(b) {
                if x == y {
                    same += 1;
                }
            }
            same * 100 >= t.len() * threshold_pct
        } else {
            false
        };
        if use_xor {
            *flag = 1;
            body.extend(t.iter().zip(b).map(|(&x, &y)| x ^ y));
        } else {
            body.extend_from_slice(t);
        }
    }
    let mut out = flags;
    out.extend_from_slice(&body);
    out
}

pub fn page_rebuild(base: &[u8], delta: &[u8], target_len: usize) -> Vec<u8> {
    let pages = target_len.div_ceil(256);
    let flags = &delta[..pages];
    let body = &delta[pages..pages + target_len];
    let mut out = Vec::with_capacity(target_len);
    for (p, &flag) in flags.iter().enumerate() {
        let lo = p * 256;
        let hi = (lo + 256).min(target_len);
        if flag != 0 {
            out.extend(body[lo..hi].iter().zip(&base[lo..hi]).map(|(&x, &y)| x ^ y));
        } else {
            out.extend_from_slice(&body[lo..hi]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_delta_round_trips() {
        let base: Vec<u8> = (0..1024).map(|i| (i & 0xff) as u8).collect();
        let mut target = base.clone();
        for b in &mut target[256..512] {
            *b ^= 0x55;
        }
        let d = page_delta(&base, &target, 50);
        assert_eq!(page_rebuild(&base, &d, target.len()), target);
    }

    #[test]
    fn redirects_predict_shifted_jumps_and_hi_lo() {
        // 8-word function with a jal and lui+addiu pair, shifted by +4 words in LE.
        let be_words: [u32; 8] = [
            0x27bd_ffe0,
            0xafbf_001c,
            0x3c04_bfc0, // lui $a0, 0xbfc0
            0x2484_1000, // addiu $a0, $a0, 0x1000
            0x0ff0_0002, // jal 0x...0008
            0x0000_0000,
            0x8fbf_001c,
            0x03e0_0008,
        ];
        let le_words: [u32; 8] = [
            0x27bd_ffe0,
            0xafbf_001c,
            0x3c04_bfc0,
            0x2484_1080, // moved data address +0x80
            0x0ff0_0006, // moved jump target +4
            0x0000_0000,
            0x8fbf_001c,
            0x03e0_0008,
        ];
        let be: Vec<u8> = be_words.iter().flat_map(|w| w.to_be_bytes()).collect();
        let le: Vec<u8> = le_words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let (_tbl, pred1) = redirects_j_jal(&be, &le);
        let p1_4 = u32::from_le_bytes(pred1[16..20].try_into().unwrap());
        assert_eq!(p1_4, 0x0ff0_0006);
        let (n, pred2) = redirects_hi_lo(&pred1, &le);
        assert_eq!(n, 1);
        assert_eq!(pred2, le);
    }
}
