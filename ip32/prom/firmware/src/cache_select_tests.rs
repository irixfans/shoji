//! The cache initialisers against SGI's, recorded under Unicorn (tests/record/cpu_families_stock.py): for each
//! CPU family and several Config values, the PRId and Config reads, the stores to the cache variables and
//! the table slots, in order. The requests inside the assembly helpers (the tag clears, the secondary-cache
//! size probe) are checked by tests/record/cpu_families_asm.py against the built image.

use super::*;
use std::collections::HashMap;

const FIXTURE: &str = include_str!("../tests/cpu_families_stock.txt");

fn word_name(w: Word) -> &'static str {
    use Word::*;
    match w {
        ISize => "ISize", DSize => "DSize", SSize => "SSize", SSizeCopy => "SSizeCopy", TSize => "TSize",
        ILine => "ILine", DLine => "DLine", SLine => "SLine", TLine => "TLine", IMask => "IMask", DMask => "DMask",
        SMask => "SMask", DHalf => "DHalf", IHalf => "IHalf", SHalf => "SHalf", WayStride => "WayStride",
        Kind => "Kind", DmaMask => "DmaMask", Ready => "Ready",
    }
}

fn routine_name(r: Routine) -> &'static str {
    use Routine::*;
    match r {
        Nop => "cache_op_nop", IndexInvalidateI => "cache_op_index_invalidate_i",
        IndexLoadTagI => "cache_op_index_load_tag_i", IndexStoreTagI => "cache_op_index_store_tag_i",
        HitInvalidateI => "cache_op_hit_invalidate_i", FillI => "cache_op_fill_i",
        FillISecond => "cache_op_fill_i_second", IndexWbInvalD => "cache_op_index_wb_inval_d",
        IndexLoadTagD => "cache_op_index_load_tag_d", IndexStoreTagD => "cache_op_index_store_tag_d",
        CreateDirtyExclusiveD => "cache_op_create_dirty_exclusive_d", HitInvalidateD => "cache_op_hit_invalidate_d",
        HitWbInvalD => "cache_op_hit_wb_inval_d", HitWbInvalDSecond => "cache_op_hit_wb_inval_d_second",
        IndexWbInvalS => "cache_op_index_wb_inval_s", IndexLoadTagS => "cache_op_index_load_tag_s",
        IndexStoreTagS => "cache_op_index_store_tag_s", CreateDirtyExclusiveS => "cache_op_create_dirty_exclusive_s",
        HitInvalidateS => "cache_op_hit_invalidate_s", HitWbInvalS => "cache_op_hit_wb_inval_s",
        HitWbInvalSSecond => "cache_op_hit_wb_inval_s_second", HitSetVirtualSd => "cache_op_hit_set_virtual_sd",
        R10kFlushAll => "cache_flush_all", R10kIcacheIndexInv => "icache_index_inv",
        R10kIcacheFillTags => "icache_fill_tags", R10kIcacheFill => "icache_fill",
        R10kIcacheHitInv18 => "icache_hit_inv_18", R10kIcacheHitInv1c => "icache_hit_inv_1c",
        R10kNothing => "cache_nothing", R10kDcacheIndexInv => "dcache_index_inv",
        R10kDcacheSetTags => "dcache_set_tags", R10kDcacheProbe => "dcache_probe", R10kDcacheOp19 => "dcache_op_19",
        R10kDcacheOp1d => "dcache_op_1d", R10kScacheIndexInv => "scache_index_inv",
        R10kScacheSetTags => "scache_set_tags", R10kDcacheOp17 => "dcache_op_17", R10kDcacheOp1b => "dcache_op_1b",
        R10kDcacheOp1f => "dcache_op_1f", R10kScacheProbe => "scache_probe", R5000FlushAll => "r5000_flush_all",
        R5000Probe => "r5000_probe", R4x00FlushAll => "r4x00_flush_all", R4x00Probe => "r4x00_probe",
        Rm7000FlushAll => "rm7000_flush_all", Rm7000Probe => "rm7000_probe",
        Rm7000IcacheIndexInv => "rm7000_icache_index_inv", Rm7000DcacheIndexInv => "rm7000_dcache_index_inv",
    }
}

/// A CPU with the recorded case's PRId and Config; the assembly helpers answer as the recording shows.
struct Rec {
    prid: u32,
    config: u32,
    scache_size: u32,
    reset_config: u32,
    words: HashMap<&'static str, u32>,
    log: Vec<String>,
}

impl Hw for Rec {
    fn read_prid(&mut self) -> u32 {
        for _ in 0..2 {
            self.log.push(format!("R 15 {:#x}", self.prid));
        }
        normalise_prid(self.prid, self.prid)
    }

    fn read_config(&mut self) -> u32 {
        self.log.push(format!("R 16 {:#x}", self.config));
        self.config
    }

    fn get(&self, w: Word) -> u32 {
        self.words.get(word_name(w)).copied().unwrap_or(0)
    }

    fn set(&mut self, w: Word, v: u32) {
        self.words.insert(word_name(w), v);
        self.log.push(format!("W {} {:#x}", word_name(w), v));
    }

    fn slot(&mut self, i: usize, r: Routine) {
        self.log.push(format!("W T{} {}", i, routine_name(r)));
    }

    fn unsupported_cpu(&mut self, family: u32) {
        self.log.push(format!("CALL printf 0x81049b30 {:#x}", family));
        self.log.push("CALL assert 0x81049b5c 0x81049b68 0xe9".into());
    }

    fn r4x00_scache_size(&mut self) -> u32 {
        self.scache_size
    }

    fn rm7000_reset_tags(&mut self) -> u32 {
        self.reset_config
    }
}

fn number(text: &str) -> u32 {
    u32::from_str_radix(text.trim_start_matches("0x"), 16).unwrap()
}

/// `key=value` in a case header.
fn field(header: &str, key: &str) -> Option<u32> {
    header.split_whitespace().find_map(|f| f.strip_prefix(key)?.strip_prefix('=')).map(number)
}

/// Each recorded case: its name, the Rec set up for it and the recorded requests outside the helpers.
fn cases() -> Vec<(String, Rec, Vec<String>)> {
    let mut out = Vec::new();
    let mut lines = FIXTURE.lines();
    while let Some(header) = lines.next() {
        let name = header.split_whitespace().nth(1).unwrap().to_string();
        let mut rec = Rec {
            prid: field(header, "prid").unwrap(),
            config: field(header, "config").unwrap(),
            scache_size: field(header, "sc_size").unwrap_or(0),
            reset_config: 0,
            words: HashMap::new(),
            log: Vec::new(),
        };
        let mut expect = Vec::new();
        for l in lines.by_ref().take_while(|l| *l != "end") {
            if let Some(summary) = l.strip_prefix("~ ") {
                let last = summary.split_whitespace().find_map(|f| f.strip_prefix("last_read=")).unwrap();
                if last != "-" {
                    rec.reset_config = number(last);
                }
            } else if !l.starts_with('~') {
                expect.push(l.to_string());
            }
        }
        out.push((name, rec, expect));
    }
    out
}

#[test]
fn every_family_matches_the_recording() {
    let all = cases();
    assert!(all.len() >= 30);
    for (name, mut rec, expect) in all {
        init(&mut rec);
        assert_eq!(rec.log, expect, "case {name}");
    }
}

#[test]
fn the_recording_covers_each_dispatch_arm() {
    let names: Vec<String> = cases().into_iter().map(|c| c.0).collect();
    for prefix in ["r10000", "r12000", "r5000", "rm5200", "rm5271", "r4600", "r4700", "r46xx", "r4400", "rm7000", "unsupported"] {
        assert!(names.iter().any(|n| n.starts_with(prefix)), "{prefix}");
    }
}

#[test]
fn rm5200_is_read_as_the_r5000() {
    assert_eq!(normalise_prid(0x2830, 0x2830), 0x2330);
    assert_eq!(normalise_prid(0x2310, 0x2310), 0x2310);
    assert_eq!(normalise_prid(0x2720, 0x2720), 0x2720);
}
