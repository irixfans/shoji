//! Writes the linker script: each rebuilt function goes to SGI's address for it (the `.text.fn_<offset>`
//! section names it), and every function SGI's image has is defined as a symbol for calls into the parts not
//! yet rebuilt. `k1_fn_<offset>` is the same address through the reset-vector alias.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The cached alias the PROM runs from once its reset block has jumped to it (the stock trace's pc is 0x9fc...).
const MAPPED: u64 = 0xffff_ffff_9fc0_0000;
const KSEG1: u64 = 0xffff_ffff_bfc0_0000;

/// A rebuilt function that LLVM inlines into another stops being SGI's function: its size and frame change.
fn check_inline(path: &Path, text: &str) {
    let lines: Vec<&str> = text.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        if !l.contains("export_name = \"rb_fn_") {
            continue;
        }
        let near = |r: std::ops::Range<usize>| lines[r].iter().any(|t| t.contains("inline(never)") || t.contains("naked"));
        assert!(near(i.saturating_sub(4)..i) || near(i + 1..(i + 6).min(lines.len())),
            "{}:{}: a rebuilt function needs #[inline(never)] (or naked)", path.display(), i + 1);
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
            for prefix in [".text.fn_", ".text.k1.fn_"] {
                for part in text.split(prefix).skip(1) {
                    let hex: String = part.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
                    if !hex.is_empty() {
                        out.push(format!("{prefix}{hex}"));
                    }
                }
            }
            // Overflow code waits for the free flash and the PROM's own sum, neither measured yet.
            assert!(!text.contains(".text.ovf."), "{}: overflow code needs the free flash measured first (README.md)", p.display());
        }
    }
}

/// The little-endian image: the reset path at the reset vector, the exception vectors at their offsets in the same window, and
/// the rest of the code behind them. It holds none of SGI's functions, so nothing is placed at SGI's addresses.
const LE_LINK: &str = "ENTRY(_start)
SECTIONS {
  .text.reset 0xffffffffbfc00000 : { KEEP(*(.text.reset)) }
  .text.exc200 0xffffffffbfc00200 : { KEEP(*(.text.exc200)) }
  .text.exc280 0xffffffffbfc00280 : { KEEP(*(.text.exc280)) }
  .text.exc300 0xffffffffbfc00300 : { KEEP(*(.text.exc300)) }
  .text.exc380 0xffffffffbfc00380 : { KEEP(*(.text.exc380)) }
  .text 0xffffffffbfc00400 : { *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.MIPS.options) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }
}
ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, \"the little-endian PROM has no RAM data: its state is on the stack\")
ASSERT(SIZEOF(.text) + SIZEOF(.rodata) < 0x10000 - 0x400, \"the little-endian code runs into the layer's flash slot\")
";

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    if std::env::var("CARGO_CFG_TARGET_ENDIAN").as_deref() == Ok("little") {
        println!("cargo:rerun-if-changed=src");
        let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("link.ld");
        std::fs::write(&out, LE_LINK).unwrap();
        if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips64") {
            println!("cargo:rustc-link-arg-bins=-T{}", out.display());
        }
        return;
    }
    println!("cargo:rerun-if-changed=functions.txt");
    println!("cargo:rerun-if-changed=src");
    let mut found = Vec::new();
    sections(&dir.join("src"), &mut found);
    found.sort();
    found.dedup();
    let mut ld = String::new();
    ld.push_str("ENTRY(0xffffffffbfc00000)\nPHDRS { mapped PT_LOAD; k1 PT_LOAD; }\nSECTIONS {\n");
    // The linker wants output sections in address order within a segment.
    let mut entries: Vec<(bool, u64, String)> = Vec::new();
    for s in &found {
        let k1 = s.starts_with(".text.k1.");
        let off = u64::from_str_radix(s.rsplit('_').next().unwrap(), 16).unwrap();
        let base = if k1 { KSEG1 } else { MAPPED };
        entries.push((k1, base + off, format!("  {s} {:#x} : SUBALIGN(4) {{ KEEP(*({s})) }} :{}\n", base + off, if k1 { "k1" } else { "mapped" })));
    }
    entries.sort_by_key(|e| (e.0, e.1));
    for (_, _, text) in &entries {
        ld.push_str(text);
    }
    ld.push_str("  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }\n  .rodata : { *(.rodata .rodata.*) } :mapped\n}\n");
    for line in std::fs::read_to_string(dir.join("functions.txt")).unwrap().lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let mut f = line.split_whitespace();
        let off = u64::from_str_radix(f.next().unwrap().trim_start_matches("0x"), 16).unwrap();
        let name = f.nth(1).unwrap();
        writeln!(ld, "PROVIDE({name} = {:#x});\nPROVIDE(k1_{name} = {:#x});", MAPPED + off, KSEG1 + off).unwrap();
    }
    ld.push_str("ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0 && SIZEOF(.rodata) == 0, \"the PROM rebuild has no data of its own yet\")\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("link.ld");
    std::fs::write(&out, ld).unwrap();
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips64") {
        println!("cargo:rustc-link-arg-bins=-T{}", out.display());
    }
}
