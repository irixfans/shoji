//! Writes the linker script: each rebuilt function goes to SGI's address for it (the `.text.fn_<offset>` section
//! names it), and every function SGI's image has is defined as a symbol for calls into the parts not yet rebuilt.
//! The PROM runs from flash at 0xbfc00000 and, once the caches are up, 0x9fc00000; a `jal` keeps its caller's
//! 256 MiB region, so code linked at the first alias serves both.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const FLASH: u64 = 0xbfc0_0000;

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

/// The Rev E build places its own modules' functions (the generated `pk_reve.rs`, the Rust `pk_reve_*.rs`); the IP24 modules name other offsets.
fn in_build(p: &Path, rev_e: bool) -> bool {
    p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("pk_reve") == rev_e)
}

fn sections(dir: &Path, rev_e: bool, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            sections(&p, rev_e, out);
        } else if p.extension().is_some_and(|x| x == "rs") && in_build(&p, rev_e) {
            let text = std::fs::read_to_string(&p).unwrap();
            check_inline(&p, &text);
            for part in text.split(".text.fn_").skip(1) {
                let hex: String = part.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
                if !hex.is_empty() {
                    out.push(format!(".text.fn_{hex}"));
                }
            }
            assert!(!text.contains(".text.ovf."), "{}: overflow code needs the flash budget first (README.md)", p.display());
        }
    }
}

/// The little-endian image: the reset path at the reset vector, the exception vectors at their offsets in the same window, and
/// the rest of the code behind them. It holds none of SGI's functions, so nothing is placed at SGI's addresses. In the one-image
/// flash the window starts at the flash offset LE_AT and has LE_ROOM bytes (tools/pack/ip22dual.py); the big-endian vectors branch to it.
fn le_link(at: u64, room: u64) -> String {
    let base = 0xbfc0_0000 + at;
    format!("ENTRY(_start)
SECTIONS {{
  .text.reset {base:#x} : {{ KEEP(*(.text.reset)) }}
  .text.exc200 {e200:#x} : {{ KEEP(*(.text.exc200)) }}
  .text.exc280 {e280:#x} : {{ KEEP(*(.text.exc280)) }}
  .text.exc300 {e300:#x} : {{ KEEP(*(.text.exc300)) }}
  .text.exc380 {e380:#x} : {{ KEEP(*(.text.exc380)) }}
  .text {text:#x} : {{ *(.text .text.*) }}
  .rodata : {{ *(.rodata .rodata.*) }}
  /DISCARD/ : {{ *(.MIPS.abiflags) *(.MIPS.options) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }}
}}
ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, \"the little-endian PROM has no RAM data: its state is on the stack\")
ASSERT(SIZEOF(.text) + SIZEOF(.rodata) < {room:#x} - 0x400, \"the little-endian code runs into the flash that follows it\")
", e200 = base + 0x200, e280 = base + 0x280, e300 = base + 0x300, e380 = base + 0x380, text = base + 0x400)
}

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    if std::env::var("CARGO_CFG_TARGET_ENDIAN").as_deref() == Ok("little") {
        println!("cargo:rerun-if-changed=src");
        let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("link.ld");
        println!("cargo:rerun-if-env-changed=LE_AT");
        println!("cargo:rerun-if-env-changed=LE_ROOM");
        let hex = |name: &str, default: u64| std::env::var(name).ok().filter(|v| !v.is_empty()).map_or(default, |v| u64::from_str_radix(v.trim_start_matches("0x"), 16).unwrap());
        // The standalone image holds the slot table at 0x10000, right after the code.
        std::fs::write(&out, le_link(hex("LE_AT", 0), hex("LE_ROOM", 0x1_0000))).unwrap();
        if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips") {
            println!("cargo:rustc-link-arg-bins=-T{}", out.display());
        }
        return;
    }
    let rev_e = std::env::var_os("CARGO_FEATURE_REV_E").is_some();
    let list = if rev_e { "functions-reve.txt" } else { "functions.txt" };
    println!("cargo:rerun-if-changed={list}");
    println!("cargo:rerun-if-changed=src");
    let mut found = Vec::new();
    sections(&dir.join("src"), rev_e, &mut found);
    found.sort();
    found.dedup();
    let mut ld = String::new();
    ld.push_str("ENTRY(0xbfc00000)\nPHDRS { flash PT_LOAD; }\nSECTIONS {\n");
    // The linker wants output sections in address order within a segment.
    let mut entries: Vec<(u64, String)> = Vec::new();
    for s in &found {
        let off = u64::from_str_radix(s.rsplit('_').next().unwrap(), 16).unwrap();
        entries.push((off, format!("  {s} {:#x} : SUBALIGN(4) {{ KEEP(*({s})) }} :flash\n", FLASH + off)));
    }
    entries.sort_by_key(|e| e.0);
    for (_, text) in &entries {
        ld.push_str(text);
    }
    ld.push_str("  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }\n  .rodata : { *(.rodata .rodata.*) } :flash\n}\n");
    for line in std::fs::read_to_string(dir.join(list)).unwrap().lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let mut f = line.split_whitespace();
        let off = u64::from_str_radix(f.next().unwrap().trim_start_matches("0x"), 16).unwrap();
        let name = f.nth(1).unwrap();
        if name.starts_with("fn_") {
            writeln!(ld, "PROVIDE({name} = {:#x});", FLASH + off).unwrap();
        }
    }
    ld.push_str("ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0 && SIZEOF(.rodata) == 0, \"the PROM rebuild has no data of its own yet\")\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("link.ld");
    std::fs::write(&out, ld).unwrap();
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips") {
        println!("cargo:rustc-link-arg-bins=-T{}", out.display());
    }
}
