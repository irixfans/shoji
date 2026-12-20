//! Writes the linker script: each rebuilt function goes to SGI's address for it (the `.text.fn_<offset>` section
//! names it), and every function SGI's image has is defined as a symbol for calls into the parts not yet rebuilt.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

// Where the monitor is loaded; an offset in a section name is the distance from here.
const BASE: u64 = 0xc000_0000_11c0_0000;
// Past the image's bss (memory size 0x35cbe0): a rebuilt function that does not fit SGI's range keeps its body here, entered by a jump at SGI's address.
const SPILL: u64 = BASE + 0x35d000;

/// A rebuilt function that LLVM inlines into another stops being SGI's function: its size and frame change.
fn check_inline(path: &Path, text: &str) {
    let lines: Vec<&str> = text.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        if !l.contains("export_name = \"rb_fn_") {
            continue;
        }
        let before = lines[..i].iter().rev().take_while(|t| t.trim_start().starts_with("#[") || t.trim_start().starts_with("//"));
        let after = lines[i + 1..(i + 6).min(lines.len())].iter();
        let ok = before.chain(after).any(|t| t.contains("inline(never)") || t.contains("naked"));
        assert!(ok, "{}:{}: a rebuilt function needs #[inline(never)] (or naked)", path.display(), i + 1);
    }
}

fn sections(dir: &Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            sections(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            let text = std::fs::read_to_string(&p).unwrap();
            check_inline(&p, &text);
            for prefix in [".text.fn_", ".text.ovf.fn_"] {
                for part in text.split(prefix).skip(1) {
                    let hex: String = part.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
                    if !hex.is_empty() {
                        out.push(format!("{prefix}{hex}"));
                    }
                }
            }
        }
    }
}

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rerun-if-changed=functions.txt");
    println!("cargo:rerun-if-changed=src");
    let mut found = Vec::new();
    sections(&dir.join("src"), &mut found);
    found.sort();
    found.dedup();
    let mut ld = String::from("ENTRY(0xc000000011c00140)\nSECTIONS {\n");
    for s in found.iter().filter(|s| !s.starts_with(".text.ovf.")) {
        let off = u64::from_str_radix(s.rsplit('_').next().unwrap(), 16).unwrap();
        writeln!(ld, "  {s} {:#x} : SUBALIGN(4) {{ KEEP(*({s})) }}", BASE + off).unwrap();
    }
    writeln!(ld, "  . = {SPILL:#x};").unwrap();
    for s in found.iter().filter(|s| s.starts_with(".text.ovf.")) {
        writeln!(ld, "  {s} : ALIGN(16) SUBALIGN(4) {{ KEEP(*({s})) }}").unwrap();
    }
    ld.push_str("  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }\n}\n");
    for line in std::fs::read_to_string(dir.join("functions.txt")).unwrap().lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let mut f = line.split_whitespace();
        let off = u64::from_str_radix(f.next().unwrap().trim_start_matches("0x"), 16).unwrap();
        let name = f.nth(1).unwrap();
        writeln!(ld, "PROVIDE({name} = {:#x});", BASE + off).unwrap();
    }
    ld.push_str("ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0 && SIZEOF(.rodata) == 0, \"the monitor rebuild has no data of its own\")\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("link.ld");
    std::fs::write(&out, ld).unwrap();
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips64") {
        println!("cargo:rustc-link-arg-bins=-T{}", out.display());
    }
}
