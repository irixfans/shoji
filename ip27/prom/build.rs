//! Writes the linker script: each rebuilt function goes to SGI's address for it (the `.text.fn_<offset>`
//! section names it), and every function SGI's image has is defined as a symbol for calls into the
//! parts not yet rebuilt. `k1_fn_<offset>` is the same address through the reset-vector alias.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const MAPPED: u64 = 0xc000_0000_1fc0_0000;
const KSEG1: u64 = 0xffff_ffff_bfc0_0000;
// The flash's unused tail, between the payload's end (0xdddd0) and the environment sectors at 0xe0000,
// holds the functions that came out larger than SGI's (`.text.ovf.fn_<offset>`, entered by a jump the
// overlay writes at SGI's address) and then data that has no SGI address to replace.
const TAIL: u64 = MAPPED + 0xd_de00;

/// A rebuilt function that LLVM inlines into another rebuilt function stops being SGI's function: its
/// size and frame change. Every `export_name = "fn_..."` needs `#[inline(never)]` (or `naked`).
fn check_inline(path: &Path, text: &str) {
    let lines: Vec<&str> = text.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        if !l.contains("export_name = \"rb_fn_") {
            continue;
        }
        let mut ok = false;
        let mut j = i;
        while j > 0 {
            j -= 1;
            let t = lines[j].trim_start();
            if !(t.starts_with("#[") || t.starts_with("//")) {
                break;
            }
            ok |= t.contains("inline(never)") || t.contains("naked");
        }
        let after = lines[i + 1..(i + 6).min(lines.len())].iter().any(|t| t.contains("inline(never)") || t.contains("naked"));
        assert!(ok || after, "{}:{}: a rebuilt function needs #[inline(never)] (or naked)", path.display(), i + 1);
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
            // `link_section` attributes and `.section` lines in global_asm both name a placed section.
            for prefix in [".text.fn_", ".text.k1.fn_", ".text.ovf.fn_", ".rodata.at_"] {
                for part in text.split(prefix).skip(1) {
                    let hex: String = part.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
                    if !hex.is_empty() {
                        // An overflow function may continue in a second piece, `.text.ovf.fn_<offset>.<word>`.
                        let rest = part[hex.len()..].strip_prefix('.').filter(|_| prefix == ".text.ovf.fn_");
                        let piece: String = rest.map(|r| r.chars().take_while(|c| c.is_ascii_alphanumeric()).collect()).unwrap_or_default();
                        let dot = if piece.is_empty() { "" } else { "." };
                        out.push(format!("{prefix}{hex}{dot}{piece}"));
                    }
                }
            }
        }
    }
}

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rerun-if-changed=functions.txt");
    println!("cargo:rerun-if-changed=ovf-layout.txt");
    // Where each overflow function goes (tools/ovf_layout.py); without the file they all go to the tail.
    let layout: std::collections::HashMap<String, u64> = std::fs::read_to_string(dir.join("ovf-layout.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            Some((f.next()?.to_string(), u64::from_str_radix(f.next()?.trim_start_matches("0x"), 16).ok()?))
        })
        .collect();
    println!("cargo:rerun-if-changed=src");
    let mut found = Vec::new();
    sections(&dir.join("src"), &mut found);
    found.sort();
    found.dedup();
    let mut ld = String::new();
    ld.push_str("ENTRY(0xc00000001fc00000)\nPHDRS { mapped PT_LOAD; k1 PT_LOAD; }\nSECTIONS {\n");
    // The linker wants output sections in address order within a segment. Overflow functions without a
    // laid-out address follow one another from the tail's start (the first measuring build).
    let mut entries: Vec<(u8, u64, String)> = Vec::new();
    let mut tail_next = 0u64;
    for s in &found {
        let k1 = s.starts_with(".text.k1.");
        if s.starts_with(".text.ovf.") {
            let name = format!("fn_{}", s.rsplit("fn_").next().unwrap());
            if let Some(a) = layout.get(&name) {
                entries.push((0, *a, format!("  {s} {a:#x} : SUBALIGN(4) {{ KEEP(*({s})) }} :mapped\n")));
            } else {
                let at = if tail_next == 0 { format!("{TAIL:#x}") } else { String::new() };
                entries.push((0, TAIL + tail_next, format!("  {s} {at} : SUBALIGN(4) {{ KEEP(*({s})) }} :mapped\n")));
                tail_next += 1;
            }
            continue;
        }
        let off = u64::from_str_radix(s.rsplit(|c| c == '_').next().unwrap(), 16).unwrap();
        let base = if k1 { KSEG1 } else { MAPPED };
        entries.push((
            k1 as u8,
            base + off,
            format!("  {s} {:#x} : SUBALIGN(4) {{ KEEP(*({s})) }} :{}\n", base + off, if k1 { "k1" } else { "mapped" }),
        ));
    }
    entries.sort_by_key(|e| (e.0, e.1));
    // The mapped segment's sections sit in the order of their addresses; the tail-only ones come last.
    entries.sort_by_key(|e| (e.0, e.1 >= MAPPED + 0xd_de00 && e.1 < MAPPED + 0xe_0000 && layout.is_empty(), e.1));
    for (_, _, text) in &entries {
        ld.push_str(text);
    }
    // `.rodata.at_<offset>` replaces SGI's data object at that flash offset; the rest lands in the tail.
    let at = if layout.is_empty() && tail_next == 0 { format!("{TAIL:#x}") } else { String::new() };
    writeln!(ld, "  .rodata {at} : {{ *(.rodata .rodata.*) }} :mapped").unwrap();
    ld.push_str("  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }\n}\n");
    for line in std::fs::read_to_string(dir.join("functions.txt")).unwrap().lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let mut f = line.split_whitespace();
        let off = u64::from_str_radix(f.next().unwrap().trim_start_matches("0x"), 16).unwrap();
        let name = f.nth(1).unwrap();
        writeln!(ld, "PROVIDE({name} = {:#x});\nPROVIDE(k1_{name} = {:#x});", MAPPED + off, KSEG1 + off).unwrap();
    }
    ld.push_str("ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, \"the PROM rebuild has no RAM data\")\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("link.ld");
    std::fs::write(&out, ld).unwrap();
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips64") {
        println!("cargo:rustc-link-arg-bins=-T{}", out.display());
    }
}
