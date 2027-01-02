//! KKP-style per-byte bit attribution profiler for PROM binaries and ELFs.
use crate::codec::reparse::{Attribution, EncodedStream};
use crate::elf::ElfInfo;
use prom_unpack::{FLAG_FAR_DELTA, FLAG_FAST_RATE, FLAG_PREV_OP, MODE_SHJP1};
use std::collections::BTreeMap;

pub struct ProfileReport {
    pub raw_bytes: usize,
    pub compressed_bytes: usize,
    pub header_bytes: usize,
    pub mode_summary: String,
    pub literal_bytes: f64,
    pub match_bytes: f64,
    pub rep_bytes: f64,
    pub short_rep_bytes: f64,
    pub lane_bpb: [f64; 4],
    pub sections: Vec<(String, usize, f64)>,
    pub top_symbols: Vec<(String, usize, f64)>,
}

fn describe_mode(enc: &EncodedStream) -> (usize, String) {
    if enc.mode != MODE_SHJP1 {
        return (0, "LZMA1 (lc=1, lp=2, pb=2, rate=1/32)".into());
    }
    let fast = enc.flags & FLAG_FAST_RATE != 0;
    let far = enc.flags & FLAG_FAR_DELTA != 0;
    let prev = enc.flags & FLAG_PREV_OP != 0;
    let header = if prev { 323 } else { 259 };
    let rate = if fast { "1/16" } else { "1/32" };
    let desc = format!(
        "SHJP v1 (rate={rate}, prev_op={prev}, far_delta={}{})",
        far,
        if far { format!("@{}K", enc.far_thresh_8k as usize * 8) } else { String::new() }
    );
    (header, desc)
}

pub fn build_report(
    enc: &EncodedStream,
    raw_len: usize,
    elf: Option<(&ElfInfo, u64)>,
    top_n: usize,
) -> ProfileReport {
    let attr: &Attribution = &enc.attribution;
    let (header_bytes, mode_summary) = describe_mode(enc);
    let mut lane_bpb = [0.0f64; 4];
    for lane in 0..4 {
        let count = (raw_len + 3 - lane) / 4;
        if count > 0 {
            lane_bpb[lane] = (attr.lane_bits_fp[lane] as f64 / 256.0) / count as f64;
        }
    }

    let mut sections = Vec::new();
    let mut top_symbols = Vec::new();
    if let Some((info, base_addr)) = elf {
        let mut sec_totals: BTreeMap<String, (usize, u64)> = BTreeMap::new();
        for s in &info.sections {
            if s.size == 0 || s.addr < base_addr {
                continue;
            }
            let lo = (s.addr - base_addr) as usize;
            let hi = (lo + s.size as usize).min(attr.byte_cost_fp.len());
            if lo >= hi {
                continue;
            }
            let sum: u64 = attr.byte_cost_fp[lo..hi].iter().map(|&v| u64::from(v)).sum();
            let entry = sec_totals.entry(s.name.clone()).or_default();
            entry.0 += hi - lo;
            entry.1 += sum;
        }
        sections = sec_totals
            .into_iter()
            .map(|(n, (raw, fp))| (n, raw, fp as f64 / 2048.0))
            .collect();
        sections.sort_by(|a, b| b.2.total_cmp(&a.2));

        for sym in &info.symbols {
            if sym.addr < base_addr {
                continue;
            }
            let lo = (sym.addr - base_addr) as usize;
            let hi = (lo + sym.size as usize).min(attr.byte_cost_fp.len());
            if lo >= hi {
                continue;
            }
            let sum: u64 = attr.byte_cost_fp[lo..hi].iter().map(|&v| u64::from(v)).sum();
            top_symbols.push((sym.name.clone(), hi - lo, sum as f64 / 2048.0));
        }
        top_symbols.sort_by(|a, b| b.2.total_cmp(&a.2));
        top_symbols.truncate(top_n);
    }

    ProfileReport {
        raw_bytes: raw_len,
        compressed_bytes: enc.bytes.len(),
        header_bytes,
        mode_summary,
        literal_bytes: attr.literal_bits_fp as f64 / 2048.0,
        match_bytes: attr.match_bits_fp as f64 / 2048.0,
        rep_bytes: attr.rep_bits_fp as f64 / 2048.0,
        short_rep_bytes: attr.short_rep_bits_fp as f64 / 2048.0,
        lane_bpb,
        sections,
        top_symbols,
    }
}

pub fn format_report(r: &ProfileReport) -> String {
    let ratio = if r.raw_bytes > 0 { 100.0 * r.compressed_bytes as f64 / r.raw_bytes as f64 } else { 0.0 };
    let bpb = if r.raw_bytes > 0 { 8.0 * r.compressed_bytes as f64 / r.raw_bytes as f64 } else { 0.0 };
    let mut s = String::new();
    s.push_str(&format!(
        "stream: {} -> {} bytes ({ratio:.2}%, {bpb:.3} bits/byte), header {} B, {}\n",
        r.raw_bytes, r.compressed_bytes, r.header_bytes, r.mode_summary
    ));
    s.push_str(&format!(
        "tokens: literals {:.1} B, matches {:.1} B, reps {:.1} B, short-reps {:.1} B\n",
        r.literal_bytes, r.match_bytes, r.rep_bytes, r.short_rep_bytes
    ));
    s.push_str(&format!(
        "word lanes (bits/byte): lane0={:.3}  lane1={:.3}  lane2={:.3}  lane3={:.3}\n",
        r.lane_bpb[0], r.lane_bpb[1], r.lane_bpb[2], r.lane_bpb[3]
    ));
    if !r.sections.is_empty() {
        s.push_str("\nsections (by compressed bytes):\n");
        for (name, raw, comp) in &r.sections {
            let sbpb = 8.0 * comp / (*raw).max(1) as f64;
            s.push_str(&format!("  {name:<24} raw={raw:>8} B  comp={comp:>8.1} B  ({sbpb:.3} bpb)\n"));
        }
    }
    if !r.top_symbols.is_empty() {
        s.push_str("\ntop symbols (by compressed bytes):\n");
        for (name, raw, comp) in &r.top_symbols {
            let sbpb = 8.0 * comp / (*raw).max(1) as f64;
            s.push_str(&format!("  {name:<44} raw={raw:>7} B  comp={comp:>7.1} B  ({sbpb:.3} bpb)\n"));
        }
    }
    s
}
