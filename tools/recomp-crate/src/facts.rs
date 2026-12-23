//! What chips records about the stock image (`<image>.prom.json`, `.code.json`, `.pointers.json`), and the unpacked
//! segment it describes. Only its data regions are read; its code never reaches ours.

use crate::images::{Image, Layout};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::error::Error;
use std::fs;
use std::ops::Range;
use std::path::Path;

/// The end of the megabyte the PROM describes to loaded programs as FirmwarePermanent.
pub const PERMANENT_END: u64 = 0x8110_0000;
/// Past what an Origin PROM's variables reach above its load address.
const ORIGIN_SPAN: u64 = 0x100_0000;

/// A word of SGI's data that holds the address of one of its routines.
pub struct Pointer {
    pub at: u64,
    pub target: u64,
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
}

pub struct Facts {
    /// SGI's read-only and initialised data: address and bytes.
    pub data: Vec<(u64, Vec<u8>)>,
    /// Where SGI's zero-initialised data ends: the last variable a fact names.
    pub bss_end: u64,
    /// Bytes of `data` that a data row names; the rest of the regions is copied too.
    pub named: usize,
    /// SGI's routines: start and name.
    pub routines: Vec<(u64, String)>,
    pub pointers: Vec<Pointer>,
    /// The data rows of the data regions.
    pub rows: Vec<Row>,
    /// Every pointer stored in them, to routines or to data: (address, sure).
    pub words: Vec<(u64, bool)>,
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
        let mut routines = Vec::new();
        let mut ends = Vec::new();
        for r in segment_rows(&code["functions"], name)? {
            let (start, size) = (hex(&r["address"]["address"])?, hex(&r["size"])?);
            routines.push((start, r["name"].as_str().unwrap_or_default().to_string()));
            ends.push(start + size);
        }
        let address = |key: &str| row[key].as_str().map(|_| hex(&row[key])).transpose();
        let (load, entry) = (address("load")?, address("entry")?);
        let mut data = Vec::new();
        for r in list(&row["regions"])? {
            if matches!(r["kind"].as_str(), Some("readonly" | "data")) {
                let (at, len, offset) = (hex(&r["address"])?, hex(&r["length"])? as usize, hex(&r["offset"])? as usize);
                data.push((at, bytes.get(offset..offset + len).ok_or("facts: a region outside the segment")?.to_vec()));
            }
        }
        // the Origin PROMs' facts give no regions: what follows the last routine is taken for data
        if data.is_empty() && image.layout == Layout::Origin {
            let load = load.ok_or("facts: no load address")?;
            let end = ends.iter().copied().max().ok_or("facts: no routine")?;
            data.push((end, bytes.get((end - load) as usize..).ok_or("facts: a routine past the segment")?.to_vec()));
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
            Layout::Origin => load.ok_or("facts: no load address")? + ORIGIN_SPAN,
        };
        let mut covered = std::collections::BTreeSet::new();
        let mut bss_end = data_end;
        for r in segment_rows(&code["data"], name)?.chain(segment_rows(&code["objects"], name)?) {
            let start = hex(&r["address"]["address"])?;
            let end = start + r["size"].as_str().map_or(Ok(1), |_| hex(&r["size"]))?;
            covered.extend((start..end).filter(|a| in_data(*a)));
            if start < limit {
                bss_end = bss_end.max(end);
            }
        }

        let mut rows = Vec::new();
        for r in segment_rows(&code["data"], name)? {
            let at = hex(&r["address"]["address"])?;
            // an untyped row says nothing about byte order
            if let Some(ty) = r["type"].as_str().filter(|_| in_data(at)) {
                rows.push(Row { at, size: hex(&r["size"])?, ty: ty.to_string() });
            }
        }

        let width = match image.layout {
            Layout::O2 => 4,
            Layout::Origin => 8,
        };
        let (mut pointers, mut words) = (Vec::new(), Vec::new());
        for p in list(&json(prefix, "pointers")?)? {
            if p["segment"] != name {
                continue;
            }
            let (at, target) = (hex(&p["address"])?, hex(&p["target"])?);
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
            if !routine {
                continue;
            }
            pointers.push(Pointer {
                at,
                target,
                at_start: hex(&p["target_row"])? == target,
                sure,
                why: p["why"].as_str().unwrap_or_default().to_string(),
            });
        }
        Ok(Facts { data, bss_end, named: covered.len(), routines, pointers, rows, words, width, load, entry })
    }
}
