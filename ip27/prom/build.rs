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
// Where the free link's measuring pass starts its sections: inside the 4 MiB window a `jal` reaches from the boot window.
const SCRATCH: u64 = 0x20_0000;
const HELPERS: &str = ".text.helpers";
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

/// A section name in the source, `<prefix><offset>[_<alias>][.<piece>]`. The script places it under the name without the
/// alias, which the tools reading the ELF expect, and matches the input section by its full name.
struct Placed {
    input: String,
    output: String,
}

fn section_name(prefix: &str, token: &str) -> Result<Placed, String> {
    let alnum = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric());
    let (head, piece) = match token.split_once('.') {
        Some((h, p)) if prefix == ".text.ovf.fn_" && alnum(p) => (h, Some(p)),
        Some(_) => return Err(format!("`{prefix}{token}` has a piece the prefix does not allow")),
        None => (token, None),
    };
    let hex = match head.split_once('_') {
        Some((h, a)) if prefix.starts_with(".text.") && alnum(a) => h,
        Some(_) => return Err(format!("`{prefix}{token}` has an alias the prefix does not allow")),
        None => head,
    };
    if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)) {
        return Err(format!("`{prefix}{token}` does not name a flash offset in lower-case hex"));
    }
    let output = match piece {
        Some(p) => format!("{prefix}{hex}.{p}"),
        None => format!("{prefix}{hex}"),
    };
    Ok(Placed { input: format!("{prefix}{token}"), output })
}

/// A section that starts a function, not an overflow piece of one (`.text.ovf.fn_4def0.show`).
fn is_main(s: &str) -> bool {
    !s.rsplit("fn_").next().unwrap().contains('.')
}

/// SGI's flash offset in an output section name (`.text.ovf.fn_58c3c.post` is 0x58c3c).
fn section_offset(s: &str) -> u64 {
    u64::from_str_radix(s.rsplit('_').next().unwrap().split('.').next().unwrap(), 16).unwrap()
}

fn sections(dir: &Path, out: &mut Vec<Placed>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            sections(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            // the ship builds' pieces are named in ostype.rs and handover.rs; the stock build's script must not know them
            if p.file_name().is_some_and(|n| n == "ostype.rs") && std::env::var_os("CARGO_FEATURE_OS_TYPE").is_none() {
                continue;
            }
            if p.file_name().is_some_and(|n| n == "handover.rs") && std::env::var_os("CARGO_FEATURE_NT_HANDOVER").is_none() {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            check_inline(&p, &text);
            // `link_section` attributes and `.section` lines in global_asm both name a placed section.
            for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim_start().starts_with("//")) {
                for prefix in [".text.fn_", ".text.k1.fn_", ".text.ovf.fn_", ".rodata.at_"] {
                    for part in line.split(prefix).skip(1) {
                        let token: String = part.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.').collect();
                        match section_name(prefix, &token) {
                            Ok(s) => out.push(s),
                            Err(why) => panic!("{}:{}: {why}", p.display(), n + 1),
                        }
                    }
                }
            }
        }
    }
}

/// The function-list entries that are code: not the `data_` ones and not the rows of subsystems.tsv that say
/// "data and not code" (tools/pack/datamap.py reads the same two).
fn code_entries(dir: &Path) -> Vec<(u64, String)> {
    let tsv = std::fs::read_to_string(dir.join("subsystems.tsv")).unwrap_or_default();
    let data: Vec<u64> = tsv
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            u64::from_str_radix(f[0].trim_start_matches("0x"), 16).ok().filter(|_| f.len() >= 4 && f[3].contains("data and not code"))
        })
        .collect();
    let mut out = Vec::new();
    for line in std::fs::read_to_string(dir.join("functions.txt")).unwrap().lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let mut f = line.split_whitespace();
        let off = u64::from_str_radix(f.next().unwrap().trim_start_matches("0x"), 16).unwrap();
        let name = f.nth(1).unwrap();
        if !name.starts_with("data_") && !data.contains(&off) {
            out.push((off, name.to_string()));
        }
    }
    out
}

/// The `(function offset, addend)` of each `k1_rb_fn_<offset>_at_<addend>` the sources under `dir` name.
fn k1_labels(dir: &Path, out: &mut std::collections::BTreeSet<(String, String)>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            k1_labels(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            let text = std::fs::read_to_string(&p).unwrap();
            for tail in text.split("k1_rb_fn_").skip(1) {
                if let Some((fn_hex, rest)) = tail.split_once("_at_") {
                    let at: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
                    if !fn_hex.is_empty() && fn_hex.chars().all(|c| c.is_ascii_hexdigit()) && !at.is_empty() {
                        out.insert((fn_hex.to_string(), at));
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
    // PROM_LAYOUT=free: code goes where free-layout.txt (tools/pack/freelink.py layout) puts it, and `fn_<offset>`
    // names the section instead of SGI's address. The first pass has no layout file and only measures sizes.
    let free = std::env::var("PROM_LAYOUT").as_deref() == Ok("free");
    println!("cargo:rerun-if-env-changed=PROM_LAYOUT");
    println!("cargo:rustc-check-cfg=cfg(free_link)");
    if free {
        println!("cargo:rustc-cfg=free_link");
    }
    println!("cargo:rerun-if-changed=free-layout.txt");
    let free_layout: std::collections::HashMap<String, u64> = std::fs::read_to_string(dir.join("free-layout.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            Some((f.next()?.to_string(), u64::from_str_radix(f.next()?.trim_start_matches("0x"), 16).ok()?))
        })
        .collect();
    let (mut scratch_started, mut scratch_next) = ([false; 2], 0u64);
    println!("cargo:rerun-if-changed=src");
    let mut placed = Vec::new();
    sections(&dir.join("src"), &mut placed);
    // Two spellings of one function's section would leave one of them unplaced and dropped by the linker.
    let mut by_output = std::collections::BTreeMap::new();
    for s in placed {
        if let Some(prev) = by_output.insert(s.output.clone(), s.input.clone()) {
            assert!(prev == s.input, "{} and {} both place {}", prev, s.input, s.output);
        }
    }
    let found: Vec<(String, String)> = by_output.into_iter().collect();
    let missing: Vec<String> = code_entries(&dir)
        .into_iter()
        .filter(|(off, _)| !found.iter().any(|(o, _)| o.starts_with(".text.") && section_offset(o) == *off))
        .map(|(off, name)| format!("{off:#x} {name}"))
        .collect();
    assert!(missing.is_empty(), "functions.txt has {} code entries with no .text.[k1.|ovf.]fn_<offset> section in src: {}", missing.len(), missing.join(", "));
    let mut ld = String::new();
    ld.push_str("ENTRY(0xc00000001fc00000)\nPHDRS { mapped PT_LOAD; k1 PT_LOAD; }\nSECTIONS {\n");
    // The linker wants output sections in address order within a segment. Overflow functions without a
    // laid-out address follow one another from the tail's start (the first measuring build).
    let mut entries: Vec<(u8, u64, String)> = Vec::new();
    let mut tail_next = 0u64;
    for (s, input) in &found {
        let k1 = s.starts_with(".text.k1.");
        if free && s.starts_with(".text.") {
            let (base, seg) = if k1 { (KSEG1, "k1") } else { (MAPPED, "mapped") };
            // The layout pass gave this section its offset; the measuring pass (no layout file) lines them up from SCRATCH.
            let at = match free_layout.get(s) {
                Some(off) => format!("{:#x}", base + off),
                None if !std::mem::replace(&mut scratch_started[k1 as usize], true) => format!("{:#x}", base + SCRATCH),
                None => String::new(),
            };
            scratch_next += 1;
            let key = base + free_layout.get(s).copied().unwrap_or(SCRATCH + scratch_next);
            entries.push((k1 as u8, key, format!("  {s} {at} : SUBALIGN(4) {{ KEEP(*({input})) }} :{seg}\n")));
            continue;
        }
        if s.starts_with(".text.ovf.") {
            let name = format!("fn_{}", s.rsplit("fn_").next().unwrap());
            if let Some(a) = layout.get(&name) {
                entries.push((0, *a, format!("  {s} {a:#x} : SUBALIGN(4) {{ KEEP(*({input})) }} :mapped\n")));
            } else {
                let at = if tail_next == 0 { format!("{TAIL:#x}") } else { String::new() };
                entries.push((0, TAIL + tail_next, format!("  {s} {at} : SUBALIGN(4) {{ KEEP(*({input})) }} :mapped\n")));
                tail_next += 1;
            }
            continue;
        }
        let off = section_offset(s);
        let base = if k1 { KSEG1 } else { MAPPED };
        entries.push((
            k1 as u8,
            base + off,
            format!("  {s} {:#x} : SUBALIGN(4) {{ KEEP(*({input})) }} :{}\n", base + off, if k1 { "k1" } else { "mapped" }),
        ));
    }
    if free {
        // The compiler-made functions (the little-endian bus accessors) have no fn_<offset> name: one section takes them,
        // which freelink.py places (the linker's own orphan placement overlaps flash the layout gave to code).
        let (at, key) = match free_layout.get(HELPERS) {
            Some(off) => (format!("{:#x}", KSEG1 + off), KSEG1 + off),
            None => (String::new(), KSEG1 + SCRATCH + (1 << 20)),
        };
        entries.push((1, key, format!("  {HELPERS} {at} : SUBALIGN(4) {{ *(.text._R* .text._ZN*) }} :k1\n")));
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
    // The ship builds' data pieces are sections the linker places an orphan `.MIPS.options` after, inside the layout's pieces.
    let options = if std::env::var_os("CARGO_FEATURE_OS_TYPE").is_some() || std::env::var_os("CARGO_FEATURE_NT_HANDOVER").is_some() { "*(.MIPS.options) " } else { "" };
    writeln!(ld, "  /DISCARD/ : {{ *(.MIPS.abiflags) {options}*(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }}\n}}").unwrap();
    for line in std::fs::read_to_string(dir.join("functions.txt")).unwrap().lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let mut f = line.split_whitespace();
        let off = u64::from_str_radix(f.next().unwrap().trim_start_matches("0x"), 16).unwrap();
        let name = f.nth(1).unwrap();
        if free {
            // The section that holds the function, wherever it was placed, reached through either alias.
            if let Some((out, _)) = found.iter().find(|(o, _)| o.starts_with(".text.") && is_main(o) && section_offset(o) == off) {
                let (fn_at, k1_at) = if out.starts_with(".text.k1.") {
                    (format!("{MAPPED:#x} + ADDR({out}) - {KSEG1:#x}"), format!("ADDR({out})"))
                } else {
                    (format!("ADDR({out})"), format!("{KSEG1:#x} + ADDR({out}) - {MAPPED:#x}"))
                };
                writeln!(ld, "PROVIDE({name} = {fn_at});\nPROVIDE(k1_{name} = {k1_at});").unwrap();
                continue;
            }
        }
        writeln!(ld, "PROVIDE({name} = {:#x});\nPROVIDE(k1_{name} = {:#x});", MAPPED + off, KSEG1 + off).unwrap();
    }
    // `k1_rb_fn_<offset>_at_<addend>`: the reset-vector alias of a label the little-endian rewrite puts at an offset inside a function
    // (tools/pack/leasm.py), for the reset code's `j k1_fn_<offset> + N`.
    let mut aliased = std::collections::BTreeSet::new();
    k1_labels(&dir.join("src"), &mut aliased);
    for (fn_hex, at) in &aliased {
        let off = u64::from_str_radix(fn_hex, 16).unwrap();
        let delta = match found.iter().find(|(o, _)| o.starts_with(".text.") && is_main(o) && section_offset(o) == off) {
            Some((o, _)) if o.starts_with(".text.k1.") => 0,
            _ => KSEG1 - MAPPED,
        };
        writeln!(ld, "PROVIDE(k1_rb_fn_{fn_hex}_at_{at} = rb_fn_{fn_hex}_at_{at} + {delta:#x});").unwrap();
    }
    ld.push_str("ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, \"the PROM rebuild has no RAM data\")\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("link.ld");
    std::fs::write(&out, ld).unwrap();
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips64") {
        println!("cargo:rustc-link-arg-bins=-T{}", out.display());
    }
}
