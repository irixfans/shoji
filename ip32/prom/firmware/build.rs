use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=link.ld");
    println!("cargo:rerun-if-changed=assets.d");
    println!("cargo:rerun-if-changed=../data");
    // The little-endian loader of the dual-order image sits SHOJI_FLASH_SHIFT bytes up the flash (hex): its re-entry
    // and its five ARCS routines move with it. Everything else about the firmware is the same.
    println!("cargo:rerun-if-env-changed=SHOJI_FLASH_SHIFT");
    let shift = env::var("SHOJI_FLASH_SHIFT").ok().filter(|v| !v.is_empty()).map_or(0, |v| u32::from_str_radix(v.trim_start_matches("0x"), 16).unwrap());
    println!("cargo:rustc-env=FLASH_SHIFT={shift}");
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips") {
        let dir = env::var("CARGO_MANIFEST_DIR").unwrap();
        // Every word access of a little-endian build reverses its bytes, which makes the code larger than
        // the 0x48e70 bytes SGI's layout allows. The 25 KiB SGI left empty below the cache routines take
        // the code of three modules; the rest of the layout is SGI's.
        let low = if env::var("CARGO_CFG_TARGET_ENDIAN").as_deref() == Ok("little") {
            "  .text.low 0x81000110 : AT(0x81000110) { *(.text._R*11arcs_loader*) *(.text._R*7arcs_io*) *(.text._R*12loader_reloc*) }\n  ASSERT(ADDR(.text.low) + SIZEOF(.text.low) <= 0x81006518, \"the code moved below the cache routines does not fit\")"
        } else {
            ""
        };
        let script = fs::read_to_string(format!("{dir}/link.ld")).unwrap().replace("/*LE_LOW*/", low);
        let path = PathBuf::from(env::var("OUT_DIR").unwrap()).join("link.ld");
        fs::write(&path, script).unwrap();
        println!("cargo:rustc-link-arg-bins=-T{}", path.display());
    }
    build_assets();
}

/// Put the byte ranges listed in `assets.d/*.txt` (`NAME LO HI`, stock run-time addresses) into one blob, each
/// range at an offset congruent to its address modulo 16. The bytes are `../data/NAME.bin` (see ../README.md).
fn build_assets() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let mut ranges: Vec<(String, u32, u32)> = Vec::new();
    let mut files: Vec<_> = fs::read_dir(manifest.join("assets.d"))
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect())
        .unwrap_or_default();
    files.sort();
    for f in files {
        println!("cargo:rerun-if-changed={}", f.display());
        for line in fs::read_to_string(&f).unwrap().lines() {
            let line = line.split('#').next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            let p: Vec<&str> = line.split_whitespace().collect();
            let num = |s: &str| u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap();
            let (lo, hi) = (num(p[1]), num(p[2]));
            assert!(lo < hi, "{}: empty range {line}", f.display());
            ranges.push((p[0].to_string(), lo, hi));
        }
    }
    let mut blob: Vec<u8> = Vec::new();
    let mut table = String::from("pub static RANGES: &[(u32, u32, u32)] = &[\n");
    for (name, lo, hi) in &ranges {
        while blob.len() % 16 != (*lo as usize) % 16 {
            blob.push(0);
        }
        let off = blob.len();
        let path = manifest.join("../data").join(format!("{name}.bin"));
        let data = fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(data.len(), (hi - lo) as usize, "{}: assets.d wants {} bytes", path.display(), hi - lo);
        blob.extend_from_slice(&data);
        table += &format!("    ({lo:#x}, {hi:#x}, {off}),\n");
    }
    table += "];\n";
    table += &format!("pub const LEN: usize = {};\n", blob.len().max(16));
    if blob.is_empty() {
        blob.resize(16, 0);
    }
    fs::write(out.join("assets.bin"), &blob).unwrap();
    fs::write(out.join("assets_table.rs"), table).unwrap();
}
