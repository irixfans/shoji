// Embeds the committed answer sets, the INF files their manifests name and the bench files, so the binary needs no checkout.
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut ents: Vec<_> = rd.flatten().collect();
    ents.sort_by_key(|e| e.file_name());
    for e in ents {
        let name = e.file_name().to_string_lossy().into_owned();
        let p = e.path();
        if p.is_dir() {
            if name != "__pycache__" {
                walk(&p, &format!("{rel}/{name}"), out);
            }
        } else if !name.ends_with(".py") && name != "installed.toml" {
            out.push((format!("{rel}/{name}"), p));
        }
    }
}

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..").canonicalize().unwrap();
    let mut files = Vec::new();
    for port in ["ip22", "ip27", "ip30", "ip32", "ip35"] {
        let mut sets: Vec<_> = fs::read_dir(root.join(port)).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("setup")).collect();
        sets.sort();
        for s in sets {
            walk(&root.join(port).join(&s), &format!("{port}/{s}"), &mut files);
        }
        println!("cargo:rerun-if-changed={}", root.join(port).display());
    }
    // `drv:PATH` sources are files under drivers/
    let mut drv: Vec<String> = Vec::new();
    for (rel, p) in &files {
        if rel.ends_with("/manifest.toml") {
            let text = fs::read_to_string(p).unwrap();
            for part in text.split("\"drv:").skip(1) {
                drv.push(part.split('"').next().unwrap().to_string());
            }
        }
    }
    drv.sort();
    drv.dedup();
    for d in drv {
        files.push((format!("drivers/{d}"), root.join("drivers").join(&d)));
    }
    for b in ["bench.inf", "facts.bat"] {
        files.push((format!("bench/{b}"), root.join("tools/ntsetup/bench").join(b)));
    }
    println!("cargo:rerun-if-changed={}", root.join("drivers").display());
    println!("cargo:rerun-if-changed={}", root.join("tools/ntsetup/bench").display());
    let mut src = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for (rel, p) in files {
        assert!(p.is_file(), "{} is not a file", p.display());
        writeln!(src, "    ({rel:?}, include_bytes!({:?})),", p.display().to_string()).unwrap();
    }
    src.push_str("];\n");
    fs::write(PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("embedded.rs"), src).unwrap();
}
