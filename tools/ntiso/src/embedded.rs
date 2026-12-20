//! The answer sets and the INF files they name, which build.rs compiles into the binary.
include!(concat!(env!("OUT_DIR"), "/embedded.rs"));

use std::collections::BTreeMap;

pub fn get(path: &str) -> Option<&'static [u8]> {
    FILES.iter().find(|(p, _)| *p == path).map(|(_, b)| *b)
}

/// The files of one answer set (`ip35/setup`) by path inside it.
pub fn answer_set(dir: &str) -> BTreeMap<String, Vec<u8>> {
    let prefix = format!("{dir}/");
    FILES.iter().filter_map(|(p, b)| p.strip_prefix(&prefix).map(|r| (r.to_string(), b.to_vec()))).collect()
}
