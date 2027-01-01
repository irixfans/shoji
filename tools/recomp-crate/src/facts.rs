//! What chips records about the stock image (`<image>.prom.json`, `.code.json`, `.pointers.json`), and the unpacked
//! segment it describes. Only its data regions are read; its code never reaches ours.

use crate::images::{Image, Layout};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::ops::Range;
use std::path::Path;

/// The end of the megabyte the PROM describes to loaded programs as FirmwarePermanent.
pub const PERMANENT_END: u64 = 0x8110_0000;
/// Where what a little-endian O2 image cannot fit below goes: the reversing accessors make it bigger.
pub const LE_HIGH: Range<u64> = 0x8130_0000..0x8138_0000;
/// O2 RAM that SGI's PROM, sash or IRIX writes, watched on QEMU (docs/notebooks/recomp-o2.md), and where the ARC
/// layer is linked (devarc/link-o2prom.ld).
pub const O2_WRITTEN: [(Range<u64>, &str); 6] = [
    (0x8000_0000..0x80d5_0000, "free memory, which programs load into"),
    (0x80d5_0000..0x8100_0000, "the frame buffer and its tile list"),
    (0x8110_0000..0x8125_0000, "the DMA tile pool"),
    (0x813f_0000..0x8140_0000, "the PROM's stack"),
    (0x8140_0000..0x8170_0000, "the chime's buffers and the NT ARC layer"),
    (0x8170_0000..0x9000_0000, "free memory, which programs load into"),
];

/// Indy RAM, by physical address, around what SGI's PROM leaves alone from its memory clear until it loads a program,
/// watched on iris (docs/notebooks/recomp-indy.md).
pub const IP24_WRITTEN: [(Range<u64>, &str); 3] = [
    (0..0x0868_0000, "free memory, which programs load into"),
    (0x0874_0000..0x0880_0000, "SGI's PROM's data and stack"),
    (0x0880_0000..0x2000_0000, "free memory, which programs load into"),
];

/// What of `ranges` the span touches.
pub fn written(ranges: &[(Range<u64>, &'static str)], span: &Range<u64>) -> Option<&'static str> {
    ranges.iter().find(|(r, _)| span.start < r.end && r.start < span.end).map(|(_, what)| *what)
}
/// Past what an Origin PROM's variables reach above its load address.
const ORIGIN_SPAN: u64 = 0x100_0000;

/// A word of SGI's data that holds the address of one of its routines.
pub struct Pointer {
    pub at: u64,
    /// The routine's address, whichever window the word names it through.
    pub target: u64,
    /// What the word adds to `target`: non-zero when it names it through the image's alias.
    pub window: u64,
    /// False when the target is inside a routine, which no translated routine can stand for.
    pub at_start: bool,
    pub sure: bool,
    pub why: String,
}

/// A data row of the code map: a variable and its C type.
pub struct Row {
    pub at: u64,
    pub size: u64,
    pub ty: String,
    /// SGI's code reads it at the width of its type.
    pub accessed: bool,
}

pub struct Facts {
    /// Where SGI's code and vector slots are.
    pub code: Vec<Range<u64>>,
    /// Exception-vector slots and where each goes.
    pub vectors: Vec<(u64, u64)>,
    /// The slots whose instruction links (`jal`); an Origin image keeps the choice.
    pub links: BTreeSet<u64>,
    /// SGI's read-only and initialised data: address and bytes.
    pub data: Vec<(u64, Vec<u8>)>,
    /// Where SGI's zero-initialised data ends: the last variable a fact names.
    pub bss_end: u64,
    /// Where an Origin PROM's recorded use of its mapped RAM ends, sure or not.
    pub ram_end: u64,
    /// The segment's length and byte sum: an Origin PROM sums its image.
    pub length: usize,
    pub sum: u8,
    /// Bytes of `data` that a data row names; the rest of the regions is copied too.
    pub named: usize,
    /// SGI's routines: start and name.
    pub routines: Vec<(u64, String)>,
    /// Names, of any segment's routines, that the facts hold only as working labels: not ours to use.
    pub labels: BTreeSet<String>,
    pub pointers: Vec<Pointer>,
    /// The data rows of the data regions.
    pub rows: Vec<Row>,
    /// Every pointer stored in them, to routines or to data: (address, sure).
    pub words: Vec<(u64, bool)>,
    /// Sure pointers into a routine's middle, where our code has no address for them: they stay SGI's.
    pub into_routines: usize,
    /// The bytes of one pointer.
    pub width: u64,
    /// The segment's load and entry addresses, where the facts give them.
    pub load: Option<u64>,
    pub entry: Option<u64>,
}

fn hex(v: &Value) -> Result<u64, Box<dyn Error>> {
    let s = v.as_str().ok_or("facts: not a hex string")?;
    Ok(u64::from_str_radix(s.trim_start_matches("0x"), 16)?)
}

fn json(prefix: &Path, kind: &str) -> Result<Value, Box<dyn Error>> {
    let mut path = prefix.as_os_str().to_owned();
    path.push(format!(".{kind}.json"));
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.to_string_lossy()))?;
    Ok(serde_json::from_str(&text)?)
}

fn list(v: &Value) -> Result<&Vec<Value>, Box<dyn Error>> {
    Ok(v.as_array().ok_or("facts: not a list")?)
}

fn segment_rows<'a>(rows: &'a Value, name: &'a str) -> Result<impl Iterator<Item = &'a Value>, Box<dyn Error>> {
    Ok(list(rows)?.iter().filter(move |r| r["address"]["segment"] == name))
}

impl Facts {
    /// Whether the facts split `segment` into code, data and zeroes, so that it can be linked.
    pub fn splits(prefix: &Path, segment: &str) -> Result<bool, Box<dyn Error>> {
        let prom = json(prefix, "prom")?;
        let row = list(&prom["segments"])?.iter().find(|s| s["name"] == segment);
        let regions = row.and_then(|r| r["regions"].as_array());
        Ok(regions.is_some_and(|r| r.iter().any(|r| r["kind"] == "zero")))
    }

    pub fn read(prefix: &Path, segment: &Path, image: &Image) -> Result<Facts, Box<dyn Error>> {
        let name = image.segment;
        let bytes = fs::read(segment).map_err(|e| format!("{}: {e}", segment.display()))?;
        let prom = json(prefix, "prom")?;
        let row = list(&prom["segments"])?.iter().find(|s| s["name"] == name).ok_or_else(|| format!("facts: no {name} segment"))?;
        let sha: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if row["sha256"].as_str() != Some(&sha) {
            return Err(format!("{}: not the segment the facts describe (sha256 {sha})", segment.display()).into());
        }
        let code = json(prefix, "code")?;
        let labels = list(&code["functions"])?.iter().filter(|r| r["name_kind"] == "working-label");
        let labels = labels.filter_map(|r| r["name"].as_str().map(String::from)).collect();
        let addr = |v: &Value| hex(v).map(|a| image.extended(a));
        let mut routines = Vec::new();
        let mut ends = Vec::new();
        for r in segment_rows(&code["functions"], name)? {
            let (start, size) = (addr(&r["address"]["address"])?, hex(&r["size"])?);
            // some rows carry no name, and an empty one is no symbol
            routines.push((start, r["name"].as_str().map_or_else(|| format!("fn_{start:08x}"), String::from)));
            ends.push(start + size);
        }
        let address = |key: &str| row[key].as_str().map(|_| addr(&row[key])).transpose();
        let (load, entry) = (address("load")?.or(image.load), address("entry")?);
        // a routine pointer may name the image through its other window
        let unaliased = |a: u64| match (image.alias, load) {
            (Some(alias), Some(load)) if (alias..alias + bytes.len() as u64).contains(&a) => a - alias + load,
            _ => a,
        };
        let entry = entry.map(unaliased);
        let (mut data, mut code_regions, mut zero_end) = (Vec::new(), Vec::new(), 0);
        for r in list(&row["regions"])? {
            let (at, len) = (addr(&r["address"])?, hex(&r["length"])?);
            match r["kind"].as_str() {
                Some("readonly" | "data") => {
                    let offset = hex(&r["offset"])? as usize;
                    let region = bytes.get(offset..offset + len as usize).ok_or("facts: a region outside the segment")?;
                    data.push((at, region.to_vec()));
                }
                Some("code" | "vectors") => code_regions.push(at..at + len),
                // an ELF's .bss, which the file does not hold
                Some("zero") => zero_end = zero_end.max(at + len),
                kind => return Err(format!("facts: a region of kind {kind:?}").into()),
            }
        }
        let (mut vectors, mut links) = (Vec::new(), BTreeSet::new());
        for v in code["vectors"].as_array().into_iter().flatten().filter(|v| v["address"]["segment"] == name) {
            let at = addr(&v["address"]["address"])?;
            vectors.push((at, addr(&v["target"])?));
            if load.and_then(|l| bytes.get(at.wrapping_sub(l) as usize)).is_some_and(|b| b >> 2 == 3) {
                links.insert(at);
            }
        }
        let span = load.map(|l| l..l + ORIGIN_SPAN);
        let mut ram_end = 0;
        for m in code["memory"].as_array().into_iter().flatten().filter(|m| m["segment"] == name) {
            let high = addr(&m["high"])?;
            if span.as_ref().is_some_and(|s| s.contains(&high)) {
                ram_end = ram_end.max(high);
            }
        }
        data.sort_by_key(|(at, _)| *at);
        let spans: Vec<Range<u64>> = data.iter().map(|(at, b)| *at..*at + b.len() as u64).collect();
        let in_data = |a: u64| spans.iter().any(|s| s.contains(&a));
        let data_end = spans.last().ok_or("facts: no data region")?.end;
        for (&(start, _), &end) in routines.iter().zip(&ends) {
            if spans.iter().any(|s| start < s.end && end > s.start) {
                return Err(format!("facts: routine {start:#010x} lies in a data region").into());
            }
        }
        let limit = match image.layout {
            Layout::O2 => PERMANENT_END,
            Layout::Flat => load.ok_or("facts: no load address")? + ORIGIN_SPAN,
        };
        let mut covered = BTreeSet::new();
        let mut bss_end = data_end.max(zero_end);
        for r in segment_rows(&code["data"], name)?.chain(segment_rows(&code["objects"], name)?) {
            let start = addr(&r["address"]["address"])?;
            let end = start + r["size"].as_str().map_or(Ok(1), |_| hex(&r["size"]))?;
            covered.extend((start..end).filter(|a| in_data(*a)));
            if start < limit {
                bss_end = bss_end.max(end);
            }
        }

        let mut rows = Vec::new();
        for r in segment_rows(&code["data"], name)? {
            let at = addr(&r["address"]["address"])?;
            // an untyped row says nothing about byte order
            if let Some(ty) = r["type"].as_str().filter(|_| in_data(at)) {
                rows.push(Row { at, size: hex(&r["size"])?, ty: ty.to_string(), accessed: r["accessed"] == true });
            }
        }

        let width = image.pointer;
        let (mut pointers, mut words, mut into_routines) = (Vec::new(), Vec::new(), 0);
        for p in list(&json(prefix, "pointers")?)? {
            if p["segment"] != name {
                continue;
            }
            let (at, target) = (addr(&p["address"])?, addr(&p["target"])?);
            let routine = p["target_kind"] == "routine";
            if p["width"] != width || !in_data(at) || !in_data(at + width - 1) {
                // a routine pointer must be rewritten, so one outside the data is an error
                if routine {
                    return Err(format!("facts: the pointer at {at:#010x} is not a pointer-sized word of SGI's data").into());
                }
                continue;
            }
            let sure = p["sure"].as_bool().ok_or("facts: a pointer without sure")?;
            words.push((at, sure));
            into_routines += usize::from(sure && p["target_kind"] == "label");
            if !routine {
                continue;
            }
            let start = unaliased(target);
            pointers.push(Pointer {
                at,
                target: start,
                window: target.wrapping_sub(start),
                at_start: addr(&p["target_row"])? == start,
                sure,
                why: p["why"].as_str().unwrap_or_default().to_string(),
            });
        }
        let sum = bytes.iter().fold(0u8, |s, b| s.wrapping_add(*b));
        Ok(Facts { code: code_regions, vectors, links, ram_end, length: bytes.len(), sum, data, bss_end, named: covered.len(), routines, labels, pointers, rows, words, into_routines, width, load, entry })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_over_ram_that_is_written_is_named() {
        // the little-endian layout that overwrote itself
        assert_eq!(written(&O2_WRITTEN, &(0x810f_4000..0x8111_3000)), Some("the DMA tile pool"));
        assert_eq!(written(&O2_WRITTEN, &(0x810f_4000..PERMANENT_END)), None);
        assert_eq!(written(&O2_WRITTEN, &LE_HIGH), None);
        // the Indy's unpacked code and `.bss`, and a `.bss` grown into SGI's data
        assert_eq!(written(&IP24_WRITTEN, &(0x0868_0000..0x0873_e000)), None);
        assert_eq!(written(&IP24_WRITTEN, &(0x0872_0000..0x0874_1000)), Some("SGI's PROM's data and stack"));
    }

    // chips gives the Octane's addresses in 32 bits; its n64 units and their names are sign-extended
    #[test]
    fn an_n64_image_with_32_bit_facts_is_read_sign_extended() {
        let d = std::env::temp_dir().join(format!("recomp-ip30-facts-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let mut bytes = vec![0x08, 0, 0, 0];
        bytes.resize(0x20, 0);
        bytes[0x18..0x1c].copy_from_slice(&0x9fc0_0008u32.to_be_bytes());
        fs::write(d.join("s"), &bytes).unwrap();
        let sha: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        let prom = format!(
            r#"{{"segments":[{{"name":"image","sha256":"{sha}","load":"0x9fc00000","entry":"0xbfc00000","regions":[
            {{"kind":"vectors","address":"0x9fc00000","length":"0x8","offset":"0x0"}},
            {{"kind":"data","address":"0x9fc00018","length":"0x8","offset":"0x18"}}]}}]}}"#
        );
        fs::write(d.join("i.prom.json"), prom).unwrap();
        let code = r#"{"functions":[{"address":{"segment":"image","address":"0x9fc00008"},"size":"0x8","name":"f"}],
            "data":[],"objects":[],"vectors":[{"address":{"segment":"image","address":"0x9fc00000"},"target":"0x9fc00008"}]}"#;
        fs::write(d.join("i.code.json"), code).unwrap();
        let pointers = r#"[{"segment":"image","address":"0x9fc00018","target":"0x9fc00008","target_row":"0x9fc00008",
            "target_kind":"routine","width":4,"sure":true}]"#;
        fs::write(d.join("i.pointers.json"), pointers).unwrap();
        let facts = Facts::read(&d.join("i"), &d.join("s"), &crate::images::IP30).unwrap();
        fs::remove_dir_all(&d).unwrap();
        assert_eq!((facts.load, facts.entry), (Some(0xffff_ffff_9fc0_0000), Some(0xffff_ffff_9fc0_0000)));
        assert_eq!(facts.routines[0].0, 0xffff_ffff_9fc0_0008);
        assert_eq!(facts.vectors, [(0xffff_ffff_9fc0_0000, 0xffff_ffff_9fc0_0008)]);
        assert_eq!((facts.pointers[0].target, facts.pointers[0].window, facts.width), (0xffff_ffff_9fc0_0008, 0, 4));
    }
}
