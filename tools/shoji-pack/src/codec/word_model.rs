//! Learn MIPS operand context tables (256-byte lane 1..3) and previous-opcode byte-0 tables (64-byte lane 0).
use super::reparse::{BYTE, START, Token, literal_bits};

type Counts = [u32; 2];

fn classes<const N: usize>(counts: &[[Counts; 768]], bits: usize, log: &[i64]) -> [u8; N] {
    let entropy = |[a, b]: Counts| log[(a + b) as usize] - log[a as usize] - log[b as usize];
    let sparse: Vec<Vec<_>> = counts
        .iter()
        .map(|row| row.iter().copied().enumerate().filter(|(_, pair)| *pair != [0, 0]).collect())
        .collect();
    let max_shift = if N >= 256 { 8 - bits } else { 6 - bits };
    let mut best = (i64::MAX, [0u8; N]);
    for shift in (0..=max_shift).rev() {
        let mut labels = std::array::from_fn(|i| ((i >> shift) & ((1 << bits) - 1)) as u8);
        let mut groups = vec![[[0u32; 2]; 768]; 1 << bits];
        for (&key, row) in labels.iter().zip(&sparse) {
            for &(i, [a, b]) in row {
                groups[key as usize][i][0] += a;
                groups[key as usize][i][1] += b;
            }
        }
        for _ in 0..10 {
            let mut changed = false;
            for (key, row) in labels.iter_mut().zip(&sparse) {
                if row.is_empty() {
                    continue;
                }
                let old = *key as usize;
                for &(i, [a, b]) in row {
                    groups[old][i][0] -= a;
                    groups[old][i][1] -= b;
                }
                let cost = |k: usize| {
                    row.iter()
                        .map(|&(i, [a, b])| {
                            let [x, y] = groups[k][i];
                            entropy([x + a, y + b]) - entropy([x, y])
                        })
                        .sum::<i64>()
                };
                let new = (0..groups.len()).min_by_key(|&k| (cost(k), k != old)).unwrap();
                *key = new as u8;
                changed |= new != old;
                for &(i, [a, b]) in row {
                    groups[new][i][0] += a;
                    groups[new][i][1] += b;
                }
            }
            if !changed {
                break;
            }
        }
        let price = groups.iter().flatten().copied().map(entropy).sum();
        if price < best.0 {
            best = (price, labels);
        }
    }
    best.1
}

fn observations(
    data: &[u8],
    tokens: &[Token],
    prefix: usize,
    lane: usize,
    mut emit: impl FnMut(usize, usize, usize),
) {
    let (mut state, mut pos) = (START, prefix);
    for &t in tokens {
        if t == BYTE && pos % 4 == lane {
            let key = if lane == 0 {
                if pos >= 4 { (data[pos - 4] >> 2) as usize } else { 0 }
            } else {
                data[pos - lane] as usize
            };
            for (context, bit) in literal_bits(data, pos, state) {
                emit(key, context, bit);
            }
        }
        state = state.next(t);
        pos += t.len;
    }
}

const LANES: [(usize, u8, u8); 3] = [(1, 3, 0), (2, 2, 3), (3, 3, 5)];

pub fn train_operands(data: &[u8], tokens: &[Token], prefix: usize) -> [u8; 256] {
    let log: Vec<_> = (0..=data.len())
        .map(|n| (1024.0 * n as f64 * (n.max(1) as f64).log2()).round() as i64)
        .collect();
    let mut table = [0u8; 256];
    for (lane, bits, shift) in LANES {
        let mut counts = vec![[[0u32; 2]; 768]; 256];
        observations(data, tokens, prefix, lane, |op, c, bit| counts[op][c][bit] += 1);
        for (entry, group) in table.iter_mut().zip(classes::<256>(&counts, bits as usize, &log)) {
            *entry |= group << shift;
        }
    }
    table
}

pub fn train_prev_op_bits(data: &[u8], tokens: &[Token], prefix: usize, bits: usize) -> [u8; 64] {
    let log: Vec<_> = (0..=data.len())
        .map(|n| (1024.0 * n as f64 * (n.max(1) as f64).log2()).round() as i64)
        .collect();
    let mut counts = vec![[[0u32; 2]; 768]; 64];
    observations(data, tokens, prefix, 0, |prev_op, c, bit| counts[prev_op][c][bit] += 1);
    classes::<64>(&counts, bits, &log)
}

pub fn train_prev_op(data: &[u8], tokens: &[Token], prefix: usize) -> [u8; 64] {
    train_prev_op_bits(data, tokens, prefix, 3)
}

// Reprice the actual adaptive literal histories at the decoder's shift rate.
fn refine<const N: usize>(rows: &[Vec<(u8, u8)>], groups: usize, rate: u32, label: &mut [u8; N]) {
    let prices: [i64; 2049] =
        std::array::from_fn(|n| (65536.0 * (2048.0 / n.max(1) as f64).log2()).round() as i64);
    let cost = |prob: &mut usize, bit: u8| {
        let p = if bit == 0 { *prob } else { 2048 - *prob };
        if bit == 0 {
            *prob += (2048 - *prob) >> rate;
        } else {
            *prob -= *prob >> rate;
        }
        prices[p]
    };
    let mut active = vec![Vec::new(); N];
    for row in rows {
        let mut seen = [false; N];
        for &(key, _) in row {
            if !std::mem::replace(&mut seen[key as usize], true) {
                active[key as usize].push(row);
            }
        }
    }
    for _ in 0..3 {
        let mut changed = false;
        for (key, affected) in active.iter().enumerate() {
            if affected.is_empty() {
                continue;
            }
            let mut price = [0i64; 8];
            for &row in affected {
                let (mut with, mut without) = ([1024usize; 8], [1024usize; 8]);
                for &(op, bit) in row {
                    if op as usize == key {
                        for k in 0..groups {
                            price[k] += cost(&mut with[k], bit);
                        }
                    } else {
                        let k = label[op as usize] as usize;
                        price[k] += cost(&mut with[k], bit) - cost(&mut without[k], bit);
                    }
                }
            }
            let old = label[key] as usize;
            let new = (0..groups).min_by_key(|&k| (price[k], k != old)).unwrap();
            changed |= old != new;
            label[key] = new as u8;
        }
        if !changed {
            break;
        }
    }
}

pub fn tune_operands(
    data: &[u8],
    tokens: &[Token],
    prefix: usize,
    rate: u32,
    mut table: [u8; 256],
) -> [u8; 256] {
    for (lane, bits, shift) in LANES {
        let mut rows = vec![Vec::new(); 768];
        observations(data, tokens, prefix, lane, |op, c, bit| rows[c].push((op as u8, bit as u8)));
        let mask = (1 << bits) - 1;
        let mut labels = table.map(|v| (v >> shift) & mask);
        refine::<256>(&rows, 1 << bits, rate, &mut labels);
        for (v, group) in table.iter_mut().zip(labels) {
            *v = (*v & !(mask << shift)) | (group << shift);
        }
    }
    table
}

pub fn tune_prev_op(
    data: &[u8],
    tokens: &[Token],
    prefix: usize,
    rate: u32,
    mut table: [u8; 64],
) -> [u8; 64] {
    let groups = (table.iter().copied().max().unwrap_or(0) as usize + 1).clamp(2, 8);
    let mut rows = vec![Vec::new(); 768];
    observations(data, tokens, prefix, 0, |op, c, bit| rows[c].push((op as u8, bit as u8)));
    refine::<64>(&rows, groups, rate, &mut table);
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_opcodes_and_prev_op_by_predicted_bytes() {
        let data: Vec<u8> = (0..=255u8).flat_map(|i| [i, i % 7, i % 4, i % 5]).collect();
        let tokens = vec![BYTE; data.len()];
        let map = train_operands(&data, &tokens, 0);
        for lane in 1..=3 {
            let mut value = [None; 32];
            for word in data.as_chunks::<4>().0 {
                let index = prom_unpack::word_class(lane, map[word[0] as usize], false, 0);
                assert_eq!(*value[index].get_or_insert(word[lane]), word[lane]);
            }
        }
        let prev_map = train_prev_op(&data, &tokens, 0);
        assert!(prev_map.iter().all(|&c| c < 8));
    }
}
