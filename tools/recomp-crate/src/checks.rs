//! What the generated code may not contain: `recomp-lint`'s rules and clean clippy.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::Path;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub check: &'static str,
    pub file: String,
    pub line: u64,
    /// The offending name or number, or the lint's name.
    pub what: String,
}

#[derive(Debug)]
pub struct Checks {
    pub findings: Vec<Finding>,
}

impl Checks {
    /// Every check, including those that found nothing.
    pub fn counts(&self) -> Vec<(&'static str, usize)> {
        recomp_lint::RULES.iter().chain(&["clippy"]).map(|&c| (c, self.findings.iter().filter(|f| f.check == c).count())).collect()
    }
}

/// Lints the crate in `out` and reads cargo's JSON messages of a clippy run over it; adds the counts to its `report.tsv`
/// and lists the findings in `findings.tsv`.
pub fn check(out: &Path, clippy: &str) -> Result<Checks, Box<dyn Error>> {
    let mut findings = Vec::new();
    lint(out, &out.join("src"), &mut findings)?;
    findings.extend(warnings(out, clippy)?);
    findings.sort();
    let checks = Checks { findings };

    let report = out.join("report.tsv");
    let mut text: String = fs::read_to_string(&report)?.lines().filter(|l| !l.starts_with("check\t")).map(|l| format!("{l}\n")).collect();
    for (name, n) in checks.counts() {
        text += &format!("check\t{name}\t{n}\n");
    }
    fs::write(report, text)?;
    let list: String = checks.findings.iter().map(|f| format!("{}\t{}\t{}\t{}\n", f.check, f.file, f.line, f.what)).collect();
    fs::write(out.join("findings.tsv"), list)?;
    Ok(checks)
}

fn lint(out: &Path, dir: &Path, findings: &mut Vec<Finding>) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            lint(out, &path, findings)?;
            continue;
        }
        let file = path.strip_prefix(out)?.display().to_string();
        let found = recomp_lint::lint(&fs::read_to_string(&path)?, false).map_err(|e| format!("{file}: {e}"))?;
        findings.extend(found.into_iter().map(|(line, check, what)| Finding { check, file: file.clone(), line: line as u64, what }));
    }
    Ok(())
}

/// The warnings and errors in the crate's own sources. A run that did not finish would count too few, so it is an error.
fn warnings(out: &Path, messages: &str) -> Result<BTreeSet<Finding>, Box<dyn Error>> {
    let manifest = out.canonicalize()?.join("Cargo.toml");
    let mut found = BTreeSet::new();
    let mut finished = false;
    for line in messages.lines() {
        let m: serde_json::Value = serde_json::from_str(line)?;
        if m["reason"] == "build-finished" {
            finished = m["success"] == true;
        }
        if m["reason"] != "compiler-message" || m["manifest_path"].as_str().map(Path::new) != Some(&manifest) {
            continue;
        }
        let m = &m["message"];
        // summaries such as "3 warnings emitted" point nowhere
        let Some(span) = m["spans"].as_array().and_then(|s| s.iter().find(|s| s["is_primary"] == true)) else { continue };
        found.insert(Finding {
            check: "clippy",
            file: span["file_name"].as_str().unwrap_or_default().to_string(),
            line: span["line_start"].as_u64().unwrap_or_default(),
            what: m["code"]["code"].as_str().or_else(|| m["message"].as_str()).unwrap_or_default().to_string(),
        });
    }
    if !finished {
        return Err("the clippy run did not finish".into());
    }
    Ok(found)
}
