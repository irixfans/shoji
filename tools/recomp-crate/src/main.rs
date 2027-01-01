//! `recomp-crate [--image o2|ip27|io6|ip35|ip24|ip30] [--registers FILE] UNITS RESULTS.json OUT [SKIP]`: FILE is the rewrite rules' `registers.rs`; SKIP
//! lists addresses to leave out, one hex address a line.
//!
//! `recomp-crate check [--strict] CRATE CLIPPY.json`: counts what the crate's lint and clippy find.

use recomp_crate::images::{Image, O2};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if args.first().is_some_and(|a| a.as_os_str() == "check") {
        return check(&args[1..]);
    }
    let mut image = &O2;
    if args.first().is_some_and(|a| a.as_os_str() == "--image") && args.len() > 1 {
        let name = args.drain(..2).nth(1).ok_or("no image")?;
        image = name.to_str().and_then(Image::by_name).ok_or("--image is o2, ip27, io6, ip35, ip24 or ip30")?;
    }
    let mut registers = None;
    if args.first().is_some_and(|a| a.as_os_str() == "--registers") && args.len() > 1 {
        registers = Some(args.drain(..2).nth(1).ok_or("no register file")?);
    }
    let (units, results, out, skip) = match args.as_slice() {
        [u, r, o] => (u, r, o, String::new()),
        [u, r, o, s] => (u, r, o, std::fs::read_to_string(s)?),
        _ => return Err("usage: recomp-crate [--image NAME] [--registers FILE] UNITS RESULTS.json OUT [SKIP]".into()),
    };
    let mut left_out = BTreeSet::new();
    for line in skip.split_whitespace() {
        left_out.insert(u64::from_str_radix(line.trim_start_matches("0x"), 16)?);
    }
    let recomp = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../recomp"));
    let (rt, hand) = (recomp.join("rt"), recomp.join(image.hand));
    // the O2's list must be there; another PROM has one once somebody writes it
    let hand = (image.name == "o2" || hand.join("routines.tsv").exists()).then_some(hand);
    let r = recomp_crate::generate_for(image, units, &std::fs::read_to_string(results)?, out, &rt, hand.as_deref(), registers.as_deref(), &left_out)?;
    println!(
        "recomp-crate: {} routines, {} missing callees, {} signature and {} type disagreements, {} skipped",
        r.included,
        r.missing.len(),
        r.signatures.len(),
        r.types.len(),
        r.skipped.len()
    );
    Ok(())
}

fn check(mut args: &[PathBuf]) -> Result<(), Box<dyn std::error::Error>> {
    let strict = args.first().is_some_and(|a| a.as_os_str() == "--strict");
    if strict {
        args = &args[1..];
    }
    let [out, clippy] = args else {
        return Err("usage: recomp-crate check [--strict] CRATE CLIPPY.json".into());
    };
    let checks = recomp_crate::checks::check(out, &std::fs::read_to_string(clippy)?)?;
    for (name, n) in checks.counts() {
        println!("recomp-crate: check {name}: {n}");
    }
    if strict && !checks.findings.is_empty() {
        return Err(format!("{} findings, listed in {}", checks.findings.len(), out.join("findings.tsv").display()).into());
    }
    Ok(())
}
