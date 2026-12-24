//! SGI's data alone, as a little-endian image would have it, for a checker that runs SGI's code at its own addresses.

use crate::facts::Facts;
use crate::images::Image;
use crate::order;
use std::error::Error;
use std::fs;
use std::path::Path;

/// Writes `data.bin`, `regions.toml` and `unswapped.tsv` into `out`. Pointers are swapped and keep their targets.
pub fn write(image: &Image, facts: &Path, segment: &Path, out: &Path) -> Result<order::Report, Box<dyn Error>> {
    let out = crate::scratch_dir(out)?;
    let mut facts = Facts::read(facts, segment, image)?;
    let report = order::swap(&mut facts)?;
    let (mut raw, mut regions) = (Vec::new(), Vec::new());
    for (address, bytes) in &facts.data {
        regions.push(format!("[[region]]\naddress = \"{address:#010x}\"\noffset = {}\nsize = {}\n", raw.len(), bytes.len()));
        raw.extend_from_slice(bytes);
    }
    fs::write(out.join("data.bin"), raw)?;
    fs::write(out.join("regions.toml"), regions.join("\n"))?;
    fs::write(out.join("unswapped.tsv"), &report.unswapped)?;
    Ok(report)
}
