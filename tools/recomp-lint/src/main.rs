//! `recomp-lint DIR`: every `.rs` under DIR obeys [`recomp_lint::lint`]; `DIR/rt` is the runtime.

use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            if !path.ends_with("target") {
                sources(&path, out)?;
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(std::env::args_os().nth(1).ok_or("usage: recomp-lint DIR")?);
    let mut files = Vec::new();
    sources(&root, &mut files)?;
    if files.is_empty() {
        return Err(format!("{}: no Rust sources", root.display()).into());
    }
    files.sort();
    let mut bad = 0;
    for f in &files {
        let runtime = f.starts_with(root.join("rt"));
        let found = recomp_lint::lint(&std::fs::read_to_string(f)?, runtime).map_err(|e| format!("{}: {e}", f.display()))?;
        for (line, rule, _) in found {
            println!("{}:{line}: {rule}", f.display());
            bad += 1;
        }
    }
    if bad > 0 {
        return Err(format!("{bad} findings").into());
    }
    println!("recomp-lint: {} files clean", files.len());
    Ok(())
}
