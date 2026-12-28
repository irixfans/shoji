//! Synthetic PROM facts and an unpacked firmware segment, at 4.18's addresses.

use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::path::Path;

pub const RODATA: u32 = 0x8104_8e70;
pub const DATA: u32 = 0x8105_4100;
pub const DATA_END: u32 = 0x8105_ffe0;
/// Fills the text region, which stands for SGI's code and may not reach an image.
pub const SGI_CODE: u8 = 0xee;

#[derive(Default)]
pub struct Facts {
    /// Words of SGI's data: (address, value), big-endian in the segment.
    pub words: Vec<(u32, u32)>,
    /// (address, target, sure)
    pub pointers: Vec<(u32, u32, bool)>,
    /// SGI's routines: (address, name)
    pub functions: Vec<(u32, &'static str)>,
    /// Routines whose name the facts mark as a working label: (address, name)
    pub labels: Vec<(u32, &'static str)>,
    /// Typed data rows: (address, size, type)
    pub rows: Vec<(u32, u32, &'static str)>,
    /// Addresses of rows the facts mark as read at their type's width.
    pub accessed: Vec<u32>,
    /// Pointers to data: (address, target, sure)
    pub data_pointers: Vec<(u32, u32, bool)>,
}

fn file_offset(addr: u32) -> usize {
    (addr - 0x8100_0000 + 8 * u32::from(addr >= RODATA) + 8 * u32::from(addr >= DATA)) as usize
}

impl Facts {
    /// Writes the files under `d`; returns `recomp-link`'s options for them.
    pub fn write(&self, d: &Path) -> Vec<OsString> {
        let mut seg = vec![0u8; 0x5fffc];
        seg[..file_offset(RODATA) - 8].fill(SGI_CODE);
        for (at, value) in &self.words {
            seg[file_offset(*at)..][..4].copy_from_slice(&value.to_be_bytes());
        }
        fs::write(d.join("sgi.bin"), &seg).unwrap();
        let sha: String = Sha256::digest(&seg).iter().map(|b| format!("{b:02x}")).collect();
        let region = |kind: &str, at: u32, len: u32, offset: u32| {
            format!(r#"{{"kind": "{kind}", "address": "{at:#x}", "length": "{len:#x}", "offset": "{offset:#x}"}}"#)
        };
        let regions = [
            region("code", 0x8100_0000, RODATA - 0x8100_0000, 0),
            region("readonly", RODATA, DATA - RODATA, file_offset(RODATA) as u32),
            region("data", DATA, DATA_END - DATA, file_offset(DATA) as u32),
        ];
        let prom = format!(r#"{{"segments": [{{"name": "firmware", "sha256": "{sha}", "regions": [{}]}}]}}"#, regions.join(","));
        fs::write(d.join("facts.prom.json"), prom).unwrap();
        let at = |a: u32| format!(r#""address": {{"segment": "firmware", "address": "{a:#x}"}}"#);
        let own = self.functions.iter().map(|f| (f, "own"));
        let functions: Vec<String> = own
            .chain(self.labels.iter().map(|f| (f, "working-label")))
            .map(|((a, n), kind)| format!(r#"{{{}, "name": "{n}", "name_kind": "{kind}", "size": "0x40"}}"#, at(*a)))
            .collect();
        // the last variable of SGI's zero-initialised data
        let mut rows = vec![format!(r#"{{{}, "size": "0x4"}}"#, at(0x810f_3160))];
        rows.extend(self.rows.iter().map(|(a, n, t)| {
            let accessed = self.accessed.contains(a);
            format!(r#"{{{}, "size": "{n:#x}", "type": "{t}", "accessed": {accessed}}}"#, at(*a))
        }));
        let code = format!(r#"{{"data": [{}], "objects": [], "functions": [{}]}}"#, rows.join(","), functions.join(","));
        fs::write(d.join("facts.code.json"), code).unwrap();
        let pointer = |kind: &str, (a, t, sure): &(u32, u32, bool)| {
            format!(
                r#"{{"segment": "firmware", "address": "{a:#x}", "width": 4, "target": "{t:#x}", "target_kind": "{kind}", "target_row": "{t:#x}", "sure": {sure}, "why": "test"}}"#
            )
        };
        let routine = self.pointers.iter().map(|p| pointer("routine", p));
        let pointers: Vec<String> = routine.chain(self.data_pointers.iter().map(|p| pointer("data", p))).collect();
        fs::write(d.join("facts.pointers.json"), format!("[{}]", pointers.join(","))).unwrap();
        vec!["--facts".into(), d.join("facts").into(), "--segment".into(), d.join("sgi.bin").into()]
    }
}
