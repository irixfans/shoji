//! A generated crate into an image: our code where SGI's was, SGI's data where SGI had it. The O2's `firmware`
//! segment puts what does not fit above SGI's zero-initialised data; an Origin PROM's is a flat copy of its segment.

use crate::facts::{written, Facts, IP24_WRITTEN, LE_HIGH, O2_WRITTEN, PERMANENT_END};
use crate::images::{Image as Prom, Layout};
use crate::order;
use object::{Object, ObjectSection, ObjectSymbol, SectionFlags, SectionKind};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

/// The uncached alias of a cached (KSEG0) address.
const UNCACHED: u64 = 0x2000_0000;

/// SGI's load address, which is also where the first stage enters.
fn load_address(modules: &str) -> Result<u64, Box<dyn Error>> {
    let json: serde_json::Value = serde_json::from_str(modules)?;
    let load = json["image"]["load"].as_str().ok_or("no load address")?;
    Ok(u64::from_str_radix(load.trim_start_matches("0x"), 16)?)
}

pub struct Options {
    /// `<image>` of chips' `<image>.{prom,code,pointers}.json`.
    pub facts: PathBuf,
    /// The unpacked firmware segment the facts describe.
    pub segment: PathBuf,
    /// Link whatever is missing as a stub, report the layout and write no image.
    pub measure: bool,
    /// Developer only: each missing routine is a `break` and the image is `prom-with-traps.bin`.
    pub trap_missing: bool,
    /// Developer only: the runtime's device accessors stay out of line, for `tools/recomp-devtrace`.
    pub trace_devices: bool,
    /// The ARC layer a little-endian Indy image carries in a flash slot for `nt_start`.
    pub layer: Option<PathBuf>,
}

/// What the crate's source says: the names it declares but does not define, with how many routines declare each,
/// and its integer constants, with how many files have each.
#[derive(Default)]
struct Source {
    declared: BTreeMap<String, usize>,
    /// Names a unit's own assembly defines: its stub for a call through a null pointer.
    assembled: BTreeSet<String>,
    globals: BTreeMap<String, Range<usize>>,
    addresses: BTreeMap<String, Vec<Range<usize>>>,
    folded: usize,
    constants: BTreeMap<u64, usize>,
    /// The bits of a constant that are an address: the O2's are 32.
    mask: u64,
    /// Files that read SGI's data with the runtime's big-endian readers.
    reversed_reads: usize,
    reversed: bool,
    /// Those of the file being read.
    file: BTreeSet<u64>,
}

impl<'a> Visit<'a> for Source {
    fn visit_foreign_item_fn(&mut self, f: &'a syn::ForeignItemFn) {
        *self.declared.entry(f.sig.ident.to_string()).or_insert(0) += 1;
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        if m.path.segments.last().is_some_and(|s| s.ident == "global_asm") {
            if let Ok(text) = m.parse_body::<syn::LitStr>() {
                self.assembled.extend(text.value().lines().filter_map(|l| l.trim().strip_prefix(".globl ")).map(String::from));
            }
        }
    }

    fn visit_foreign_item_static(&mut self, s: &'a syn::ForeignItemStatic) {
        *self.declared.entry(s.ident.to_string()).or_insert(0) += 1;
        if s.attrs.is_empty() && matches!(s.mutability, syn::StaticMutability::Mut(_)) && crate::is_type(&s.ty, &["u8"]) {
            self.globals.insert(s.ident.to_string(), s.span().byte_range());
        }
    }

    fn visit_expr_cast(&mut self, c: &'a syn::ExprCast) {
        if let syn::Expr::Macro(m) = &*c.expr {
            let path = &m.mac.path;
            if c.attrs.is_empty() && crate::is_type(&c.ty, &["usize"]) && path.leading_colon.is_some()
                && path.segments.iter().map(|s| &s.ident).eq(["core", "ptr", "addr_of_mut"]) {
                if let Ok(id) = m.mac.parse_body::<syn::Ident>() {
                    self.addresses.entry(id.to_string()).or_default().push(c.span().byte_range());
                }
            }
        }
        visit::visit_expr_cast(self, c);
    }

    fn visit_path(&mut self, p: &'a syn::Path) {
        let last = p.segments.last().map(|s| s.ident.to_string());
        self.reversed |= matches!(last.as_deref(), Some("be_read16" | "be_read32" | "be_read64"));
        visit::visit_path(self, p);
    }

    fn visit_lit_int(&mut self, i: &'a syn::LitInt) {
        if let Ok(v) = i.base10_parse::<u128>() {
            self.file.insert(v as u64 & self.mask);
        }
    }

    // c2rust writes a high address as `-(0x.... as c_int)`
    fn visit_expr_unary(&mut self, u: &'a syn::ExprUnary) {
        let mut e = &*u.expr;
        loop {
            e = match e {
                syn::Expr::Paren(p) => &p.expr,
                syn::Expr::Cast(c) => &c.expr,
                _ => break,
            };
        }
        match (&u.op, e) {
            (syn::UnOp::Neg(_), syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(i), .. })) => {
                if let Ok(v) = i.base10_parse::<u128>() {
                    self.file.insert((v as u64).wrapping_neg() & self.mask);
                }
            }
            _ => visit::visit_expr_unary(self, u),
        }
    }
}

// The original declarations still drive the link checks. Only erase one when we can replace every use.
fn fold_data(text: &mut String, source: &Source, fixed: &dyn Fn(u64) -> bool) -> usize {
    let mut edits = Vec::new();
    let mut count = 0;
    for (name, sites) in &source.addresses {
        let Some(decl) = source.globals.get(name) else { continue };
        let Some(a) = data_address(name).filter(|&a| fixed(a)) else { continue };
        if text.matches(name).count() != 1 + sites.len() {
            continue;
        }
        edits.push((decl, String::new()));
        edits.extend(sites.iter().map(|at| (at, format!("{a:#x}usize"))));
        count += sites.len();
    }
    edits.sort_by_key(|(at, _)| at.start);
    for (range, to) in edits.into_iter().rev() {
        text.replace_range(range.clone(), &to);
    }
    count
}

fn prepare_source(dir: &Path, out: &mut Source, fixed: &dyn Fn(u64) -> bool) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            prepare_source(&path, out, fixed)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            let mut text = fs::read_to_string(&path)?;
            let file = syn::parse_file(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            out.visit_file(&file);
            if dir.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("g_")) {
                let folded = fold_data(&mut text, out, fixed);
                if folded > 0 {
                    out.folded += folded;
                    fs::write(&path, text)?;
                }
            }
            out.globals.clear();
            out.addresses.clear();
            for v in std::mem::take(&mut out.file) {
                *out.constants.entry(v).or_insert(0) += 1;
            }
            out.reversed_reads += usize::from(std::mem::take(&mut out.reversed));
        }
    }
    Ok(())
}

/// The names of the routines the generator took from each `r_<addr>.rs`.
fn names(krate: &Path) -> Result<BTreeMap<u64, String>, Box<dyn Error>> {
    let routines = fs::read_to_string(krate.join("src/routines.rs"))?;
    let lines = routines.lines().filter(|l| !l.contains(" as "));
    let parse = |l: &str| {
        let (addr, name) = l.split_once("::r_")?.1.split_once("::")?;
        Some((u64::from_str_radix(addr, 16).ok()?, name.trim_end_matches(';').to_string()))
    };
    Ok(lines.filter_map(parse).collect())
}

/// The crate's routines by name: the translated ones, and the hand-written ones.
fn routines(krate: &Path) -> Result<(Vec<String>, Vec<String>), Box<dyn Error>> {
    let text = fs::read_to_string(krate.join("src/routines.rs"))?;
    let (mut translated, mut hand) = (Vec::new(), Vec::new());
    for line in text.lines().filter(|l| !l.contains(" as ")) {
        let Some((path, name)) = line.trim_end_matches(';').rsplit_once("::") else { continue };
        match path.starts_with("pub use crate::hand::") {
            true => hand.push(name.to_string()),
            false => translated.push(name.to_string()),
        }
    }
    Ok((translated, hand))
}

/// C's own names for what the runtime implements; SGI did not choose them.
const STANDARD: [&str; 2] = ["setjmp", "longjmp"];

/// Every routine name the hand-written modules define, declare or import.
fn hand_names(krate: &Path) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let mut names = BTreeSet::new();
    let dir = krate.join("src/hand");
    if !dir.is_dir() {
        return Ok(names);
    }
    for entry in fs::read_dir(dir)? {
        let file = syn::parse_file(&fs::read_to_string(entry?.path())?)?;
        for item in file.items {
            match item {
                syn::Item::Fn(f) => {
                    names.insert(f.sig.ident.to_string());
                }
                syn::Item::ForeignMod(block) => names.extend(block.items.iter().filter_map(|f| match f {
                    syn::ForeignItem::Fn(f) => Some(f.sig.ident.to_string()),
                    _ => None,
                })),
                syn::Item::Use(u) => {
                    let mut tree = &u.tree;
                    while let syn::UseTree::Path(p) = tree {
                        tree = &p.tree;
                    }
                    if let syn::UseTree::Name(n) = tree {
                        names.insert(n.ident.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    Ok(names)
}

/// The names a module takes from `crate::routines`.
fn called(text: &str) -> impl Iterator<Item = &str> {
    text.split("crate::routines::").skip(1).filter_map(|t| t.split(|c: char| !c.is_alphanumeric() && c != '_').next())
}

/// `crate::routines` names a routine `pub use crate::<dir>::r_<addr>::<name>[ as <alias>];`: its directory, its
/// module, and the name it is known by.
fn entry(line: &str) -> Option<(&str, &str, &str)> {
    let (dir, rest) = line.strip_prefix("pub use crate::")?.split_once("::r_")?;
    let (addr, name) = rest.split_once("::")?;
    Some((dir, addr, name.trim_end_matches(';').rsplit(' ').next()?))
}

/// Copies the crate to `to` with only the routines in `segment` (`name`) and those they call, directly or not: the others
/// belong to the flash's other segments, and what they lack is not this image's to resolve.
fn firmware_only(krate: &Path, segment: &Range<u64>, name: &str, to: &Path) -> Result<(), Box<dyn Error>> {
    let list = fs::read_to_string(krate.join("src/routines.rs"))?;
    let lines: Vec<(&str, &str, &str)> = list.lines().filter_map(entry).collect();
    let by_name: BTreeMap<&str, (&str, &str)> = lines.iter().map(|(dir, addr, name)| (*name, (*dir, *addr))).collect();
    let inside = |addr: &str| u64::from_str_radix(addr, 16).is_ok_and(|a| segment.contains(&a));
    let mut todo: Vec<(&str, &str)> = lines.iter().filter(|(_, a, _)| inside(a)).map(|(d, a, _)| (*d, *a)).collect();
    // the runtime calls the handler by name, so a second program needs it though no routine of its segment does
    todo.extend(by_name.get("recomp_exception"));
    let mut kept = BTreeSet::new();
    while let Some((dir, addr)) = todo.pop() {
        if kept.insert(addr) {
            let text = fs::read_to_string(krate.join(format!("src/{dir}/r_{addr}.rs")))?;
            todo.extend(called(&text).filter_map(|n| by_name.get(n).copied()));
        }
    }

    let (mut outside, mut left) = (BTreeMap::new(), BTreeMap::new());
    for (_, addr, name) in &lines {
        if !inside(addr) {
            if kept.contains(addr) { &mut outside } else { &mut left }.entry(*addr).or_insert(*name);
        }
    }
    println!(
        "routines: {} of the {name} segment, {} from outside it that they call, {} of other segments not linked",
        kept.len() - outside.len(),
        outside.len(),
        left.len()
    );
    for (kind, routines) in [("called-outside", &outside), ("not-linked", &left)] {
        for (addr, name) in routines {
            println!("{kind}\t0x{addr}\t{name}");
        }
    }

    // a line naming a module that was left out goes with it
    let prune = |text: &str, gone: &dyn Fn(&str) -> bool| -> String {
        let keep = |l: &&str| !l.split("r_").nth(1).and_then(|a| a.split(|c: char| !c.is_ascii_hexdigit()).next()).is_some_and(gone);
        text.lines().filter(keep).map(|l| format!("{l}\n")).collect()
    };
    let gone = |addr: &str| left.contains_key(addr);
    if to.exists() {
        fs::remove_dir_all(to)?;
    }
    fs::create_dir_all(to.join("src"))?;
    let mut manifest = fs::read_to_string(krate.join("Cargo.toml"))?;
    // the other program's entry would want its Rust half, which this one does not have
    let other: &[&str] = if name.ends_with("-elf") {
        &["\"ip27-reset\"", "\"ip35-reset\""]
    } else if matches!(name, "ip27prom" | "ip35prom") {
        &["\"monitor-entry\""]
    } else {
        &[]
    };
    for feature in other {
        manifest = manifest.replace(&format!("{feature}, "), "").replace(&format!(", {feature}"), "").replace(feature, "");
    }
    fs::write(to.join("Cargo.toml"), manifest)?;
    for entry in fs::read_dir(krate.join("src"))? {
        let path = entry?.path();
        let name = path.file_name().ok_or("no name")?;
        if path.is_dir() {
            fs::create_dir_all(to.join("src").join(name))?;
            for module in fs::read_dir(&path)? {
                let module = module?.path();
                let file = module.file_name().ok_or("no name")?;
                if !file.to_str().and_then(|f| f.strip_prefix("r_")?.strip_suffix(".rs")).is_some_and(gone) {
                    fs::copy(&module, to.join("src").join(name).join(file))?;
                }
            }
        } else {
            fs::write(to.join("src").join(name), prune(&fs::read_to_string(&path)?, &gone))?;
        }
    }
    Ok(())
}

// Keep the address-taken routines live under --gc-sections without loading the pointer list into the PROM.
const LINK_ROOTS: &str = ".recomp_keep 0 (INFO) : { KEEP(*(.recomp_keep)) }";

/// Some routines are reached only by address (vectors, pointers in SGI's data), so the link must be told of them.
fn keep_list(krate: &str, hand: &[String], pointed: &BTreeSet<String>) -> String {
    let mut declare = String::new();
    let runtime = ["exception_entry", "recomp_spill_entry"];
    let names: BTreeSet<&String> = hand.iter().chain(pointed).filter(|n| !runtime.contains(&n.as_str())).collect();
    let mut kept: Vec<String> = names.iter().map(|n| format!("{krate}::routines::{n}")).collect();
    // what the vectors jump to; it is the runtime's, and calls the hand-written handler
    if hand.iter().any(|n| n == "recomp_exception") || pointed.contains("exception_entry") {
        declare += "extern \"C\" {\n    fn exception_entry();\n}\n";
        kept.push("exception_entry".into());
    }
    if pointed.contains("recomp_spill_entry") {
        declare += "extern \"C\" {\n    fn recomp_spill_entry();\n}\n";
        kept.push("recomp_spill_entry".into());
    }
    let entries: String = kept.iter().map(|k| format!("    Address({k} as *const ()),\n")).collect();
    format!(
        "{declare}#[repr(transparent)]\nstruct Address(*const ());\nunsafe impl Sync for Address {{}}\n\
         #[used]\n#[link_section = \".recomp_keep\"]\nstatic KEEP: [Address; {}] = [\n{entries}];\n",
        kept.len()
    )
}

// The next n64 routine may need eight-byte alignment even after a byte-aligned assembly section.
const CODE_ALIGN: u64 = 8;

/// Aligned sizes of the movable routines and the total space already spoken for in the first region.
fn map_sections(map: &str) -> (BTreeMap<String, u64>, u64) {
    let (mut routines, mut kept) = (BTreeMap::new(), 0);
    for line in map.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let [_, _, size, align, input] = f[..] else { continue };
        let Some((_, section)) = input.strip_suffix(')').and_then(|i| i.rsplit_once(":(")) else { continue };
        let (Ok(size), Ok(align)) = (u64::from_str_radix(size, 16), align.parse::<u64>()) else { continue };
        let size = size.next_multiple_of(align.max(CODE_ALIGN));
        if matches!(section, ".text.monitor_entry" | ".text.spill_entry") {
            kept += size;
        } else if section.starts_with(".text.") {
            *routines.entry(section.to_string()).or_insert(0) += size;
        }
    }
    (routines, kept)
}

/// First fit, largest first: lld alone moves everything after the first routine that overflows a region to the next one.
fn pack(regions: &[Range<u64>], routines: &BTreeMap<String, u64>) -> Vec<Vec<String>> {
    let mut room: Vec<_> = regions.iter().map(|r| r.end.saturating_sub(r.start.next_multiple_of(CODE_ALIGN))).collect();
    let mut placed = vec![Vec::new(); room.len()];
    let mut order: Vec<(&String, &u64)> = routines.iter().collect();
    order.sort_by_key(|(name, size)| (std::cmp::Reverse(**size), *name));
    for (name, size) in order {
        if let Some(i) = room.iter().position(|r| r >= size) {
            room[i] -= size;
            placed[i].push(name.clone());
        }
    }
    placed
}

fn monitor_order(bytes: &[u8]) -> Result<Vec<String>, Box<dyn Error>> {
    let obj = object::File::parse(bytes)?;
    let mut code = Vec::new();
    for s in obj.sections() {
        let name = s.name()?;
        if !name.starts_with(".text.") || matches!(name, ".text.monitor_entry" | ".text.spill_entry") {
            continue;
        }
        if name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.$".contains(&b)) {
            // Ignore the stack adjustment so similar bodies share the 32 KiB DEFLATE window.
            code.push((s.data()?.get(4..).unwrap_or_default(), name));
        }
    }
    code.sort_by_key(|s| s.0);
    Ok(code.into_iter().map(|(_, name)| name.to_string()).collect())
}

fn run(cmd: &mut Command) -> Result<Vec<u8>, Box<dyn Error>> {
    let out = cmd.stderr(Stdio::inherit()).output()?;
    if !out.status.success() {
        return Err(format!("{:?}: {}", cmd.get_program(), out.status).into());
    }
    Ok(out.stdout)
}

/// The CPU PROMs' and the big-endian Indy's flash programs are short of room: let the code generator look further to fill delay slots.
fn codegen_flags(image: &Prom) -> &'static [&'static str] {
    match image.name {
        "ip24" | "ip27" | "ip35" => &["-Cllvm-args=-disable-mips-df-forward-search=false", "-Cllvm-args=-disable-mips-df-succbb-search=false"],
        _ => &[],
    }
}

/// Builds the crate and what it depends on; returns every rlib.
// `lto` is for n64 only: an o32 link with it loses the FPU features the runtime needs
#[allow(clippy::too_many_arguments)]
fn build(
    krate: &Path,
    package: &str,
    hand: &[String],
    pointed: &BTreeSet<String>,
    target: &Path,
    out: &Path,
    lto: bool,
    rustflags: &[&str],
) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let image = out.join("image");
    fs::create_dir_all(image.join("src"))?;
    fs::write(
        image.join("Cargo.toml"),
        format!(
            "[package]\nname = \"recomp-image\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
             [dependencies]\n{package} = {{ path = {krate:?} }}\n\n[workspace]\n\n\
             [profile.release]\npanic = \"abort\"\nopt-level = \"z\"\ncodegen-units = 1\nlto = {lto}\n"
        ),
    )?;
    let lib = package.replace('-', "_");
    // a panic in a routine (a division by zero) has nowhere to go
    fs::write(
        image.join("src/lib.rs"),
        format!(
            "#![no_std]\nextern crate {lib};\n#[panic_handler]\nfn panic(_: &core::panic::PanicInfo) -> ! {{\n    loop {{}}\n}}\n{}",
            keep_list(&lib, hand, pointed)
        ),
    )?;
    let mut cargo = Command::new("cargo");
    cargo
        .args(["build", "--release", "--message-format=json-render-diagnostics", "--target"])
        .arg(target)
        .args(["-Zbuild-std=core,compiler_builtins", "-Zjson-target-spec"])
        // smaller, and panics carry no source paths: nothing prints them
        .arg("-Zbuild-std-features=compiler-builtins-mem,optimize_for_size")
        .env("RUSTFLAGS", rustflags.join(" "))
        .current_dir(&image)
        .env("CARGO_TARGET_DIR", out.join("target"));
    Ok(rlibs(&run(&mut cargo)?))
}

/// The rlibs that cargo's JSON messages name, in link order.
fn rlibs(messages: &[u8]) -> Vec<PathBuf> {
    let mut rlibs = Vec::new();
    for line in String::from_utf8_lossy(messages).lines() {
        let Ok(m) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        for f in m["filenames"].as_array().into_iter().flatten().filter_map(|f| f.as_str()) {
            if f.ends_with(".rlib") {
                rlibs.push(PathBuf::from(f));
            }
        }
    }
    // cargo lists them as they finish, which varies; lld needs no dependency order, so any fixed one does
    rlibs.sort();
    rlibs
}

fn defined(object: &Path) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let data = fs::read(object)?;
    let obj = object::File::parse(&*data)?;
    Ok(obj.symbols().filter(|s| !s.is_undefined()).filter_map(|s| s.name().ok()).map(String::from).collect())
}

fn undefined(object: &Path) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let data = fs::read(object)?;
    let obj = object::File::parse(&*data)?;
    let names = obj.symbols().filter(|s| s.is_undefined()).filter_map(|s| s.name().ok());
    Ok(names.filter(|n| !n.is_empty()).map(String::from).collect())
}

/// `g_<address>` is how a routine names a piece of SGI's data.
fn data_address(name: &str) -> Option<u64> {
    u64::from_str_radix(name.strip_prefix("g_")?, 16).ok()
}

/// SPECIAL2 and SPECIAL3 opcodes are MIPS release 2; an R5000 or R10000 takes a reserved instruction exception.
pub fn release2(elf: &[u8]) -> Result<Vec<(u64, u32)>, Box<dyn Error>> {
    let obj = object::File::parse(elf)?;
    let mut found = Vec::new();
    for section in obj.sections() {
        let SectionFlags::Elf { sh_flags } = section.flags() else { continue };
        if sh_flags & u64::from(object::elf::SHF_EXECINSTR) == 0 {
            continue;
        }
        for (i, &w) in section.data()?.as_chunks::<4>().0.iter().enumerate() {
            let word = if obj.is_little_endian() { u32::from_le_bytes(w) } else { u32::from_be_bytes(w) };
            if matches!(word >> 26, 0x1c | 0x1f) {
                found.push((section.address() + 4 * i as u64, word));
            }
        }
    }
    Ok(found)
}

/// Where the two halves of our image may go.
struct Memory {
    load: u64,
    /// SGI's data starts here, so what is loaded below must end here.
    low_end: u64,
    /// The first page above SGI's zero-initialised data, or `LE_HIGH`.
    high: u64,
    /// SGI's data ends here; the entry routine clears from it.
    data_end: u64,
}

/// The header the packer and the first stage read, the code, and the symbols for SGI's data. `compose` fills the
/// lengths. The high region is oversized so that an overflow can be measured.
fn script(m: &Memory, entry: &str, symbols: &[(String, u64)], traps: &[String]) -> String {
    let bytes = |s: &str| s.bytes().map(|b| format!("BYTE({b:#x})")).collect::<Vec<_>>().join(" ");
    let Memory { load, low_end, high, data_end } = *m;
    let defined: String = symbols.iter().map(|(n, a)| format!("{n} = {a:#x};\n")).collect();
    let code = "*(.text .text.*)";
    let data = "*(.data .data.* .got .got.* .sdata .sdata.*)";
    // `break N`, one word a routine, so the exception's address names it
    let traps: String = traps.iter().enumerate().map(|(i, n)| format!("{n} = .; LONG({:#x}) ", i << 6 | 0xd)).collect();
    let traps = if traps.is_empty() { traps } else { format!(".traps : {{ {traps}}} > low\n") };
    format!(
        "ENTRY(fw_start)\n\
         MEMORY {{ low (rwx) : ORIGIN = {load:#x}, LENGTH = {low_len:#x}\n\
           high (rwx) : ORIGIN = {high:#x}, LENGTH = 0x1000000 }}\n\
         SECTIONS {{\n\
         .header : {{\n\
           fw_start = .;\n\
           LONG(0x10000000 | ((({entry}) - {load:#x} - 4) >> 2)) LONG(0)\n\
           {magic} LONG(0) BYTE(8) BYTE(4) BYTE(3) BYTE(0) {name}\n\
           LONG(0) LONG(0) LONG(0) LONG(0) LONG(0) LONG(0) {version} LONG(0) LONG(0)\n\
           LONG(0) LONG(0)\n\
         }} > low\n\
         .text ALIGN(16) : {{ KEEP(*(.text.{entry})) {code} }} > low\n\
         {traps}\
         .rodata : {{ *(.rodata .rodata.*) }} > low\n\
         .data : {{ {data} }} > low\n\
         .high.text : {{ recomp_high_start = .; {code} }} > high\n\
         .high : {{ *(.rodata .rodata.*) {data} . = ALIGN(16); recomp_high_end = .; }} > high\n\
         .bss ALIGN(16) (NOLOAD) : {{ *(.bss .bss.* .sbss .sbss.* COMMON) }} > high\n\
         {LINK_ROOTS}\n\
         /DISCARD/ : {{ *(.reginfo .MIPS.abiflags .pdr .gnu.attributes .mdebug.* .comment .eh_frame) }}\n\
         }}\n\
         recomp_bss_end = ADDR(.bss) + SIZEOF(.bss);\n\
         recomp_image_end = {data_end:#x};\n\
         {defined}\
         ASSERT({entry} == ADDR(.text), \"the entry routine is not first\")\n",
        low_len = low_end - load,
        magic = bytes("SHDR"),
        name = bytes("firmware"),
        version = bytes("4.18"),
    )
}

/// What the linked ELF loads: the bytes of each half, each a multiple of the 16 bytes the loader copies at a time,
/// and where `.bss` ends.
struct Image {
    low: Vec<u8>,
    high: Vec<u8>,
    bss: u64,
    end: u64,
}

fn image(elf: &[u8], m: &Memory) -> Result<Image, Box<dyn Error>> {
    let obj = object::File::parse(elf)?;
    let mut out = Image { low: Vec::new(), high: Vec::new(), bss: 0, end: m.high };
    for section in obj.sections() {
        let SectionFlags::Elf { sh_flags } = section.flags() else { continue };
        if sh_flags & u64::from(object::elf::SHF_ALLOC) == 0 || section.size() == 0 {
            continue;
        }
        let at = section.address();
        let (half, base) = if at < m.low_end { (&mut out.low, m.load) } else { (&mut out.high, m.high) };
        if at < base {
            return Err(format!("section {} at {at:#010x}, outside the image", section.name()?).into());
        }
        out.end = out.end.max(if at < m.low_end { 0 } else { at + section.size() });
        if section.kind() == SectionKind::UninitializedData {
            out.bss += section.size();
            continue;
        }
        let from = (at - base) as usize;
        let data = section.data()?;
        half.resize(half.len().max(from + data.len()), 0);
        half[from..from + data.len()].copy_from_slice(data);
    }
    out.low.resize(out.low.len().next_multiple_of(16), 0);
    out.high.resize(out.high.len().next_multiple_of(16), 0);
    Ok(out)
}

/// The loader's load map: the header's record describes the first chunk, each other chunk follows its `{address,
/// length}`, and a record of no length names the entry, then the word that balances the sum.
fn compose(image: &Image, facts: &Facts, m: &Memory) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut seg = image.low.clone();
    // the O2's addresses are 32 bits
    let record = |seg: &mut Vec<u8>, at: u64, len: usize| {
        seg.extend((at as u32).to_be_bytes());
        seg.extend((len as u32).to_be_bytes());
    };
    let first = [(m.load as u32).to_be_bytes(), (image.low.len() as u32).to_be_bytes()].concat();
    seg.get_mut(0x40..0x48).ok_or("no header")?.copy_from_slice(&first);
    let high = (!image.high.is_empty()).then_some((m.high, &image.high));
    for (at, bytes) in facts.data.iter().map(|(a, b)| (*a, b)).chain(high) {
        if bytes.len() % 16 != 0 {
            return Err(format!("the chunk at {at:#010x} is not a multiple of 16 bytes").into());
        }
        record(&mut seg, at, bytes.len());
        seg.extend(bytes);
    }
    record(&mut seg, m.load, 0);
    seg.extend([0; 4]);
    let total = (seg.len() as u32).to_be_bytes();
    seg[12..16].copy_from_slice(&total);
    Ok(seg)
}

/// A load map as a segment of type 4: the header, the map's length, the length of its LZ4 block, the block.
fn compressed(mut map: Vec<u8>) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut seg = map.get(..0x40).ok_or("no header")?.to_vec();
    seg[0x12] = 4;
    // post1 checks the unpacked map's sum, which the packer only gives a segment it sees
    let balance = |b: &[u8]| b.as_chunks::<4>().0.iter().fold(0u32, |s, w| s.wrapping_sub(u32::from_be_bytes(*w)));
    let header = balance(&map[..0x40]);
    map[0x3c..0x40].copy_from_slice(&header.to_be_bytes());
    let last = map.len() - 4;
    let body = balance(&map[0x40..]);
    map[last..].copy_from_slice(&body.to_be_bytes());
    let block = lz4_flex::block::compress(&map);
    seg.extend((map.len() as u32).to_be_bytes());
    seg.extend((block.len() as u32).to_be_bytes());
    seg.extend(block);
    // the last word is the packer's, for the body sum
    seg.resize(seg.len().next_multiple_of(4) + 4, 0);
    let total = (seg.len() as u32).to_be_bytes();
    seg[12..16].copy_from_slice(&total);
    Ok(seg)
}

/// Everything of ours from the load address in one run, to be measured: no image comes of it.
fn flat_script(load: u64, data_end: u64, symbols: &[(String, u64)]) -> String {
    let defined: String = symbols.iter().map(|(n, a)| format!("{n} = {a:#x};\n")).collect();
    format!(
        "SECTIONS {{\n\
         . = {load:#x};\n\
         .text : {{ *(.text .text.*) }}\n\
         .rodata : {{ *(.rodata .rodata.*) }}\n\
         .data : {{ *(.data .data.* .got .got.* .sdata .sdata.*) }}\n\
         .bss ALIGN(16) (NOLOAD) : {{ *(.bss .bss.* .sbss .sbss.* COMMON) }}\n\
         {LINK_ROOTS}\n\
         /DISCARD/ : {{ *(.reginfo .MIPS.abiflags .MIPS.options .pdr .gnu.attributes .mdebug.* .comment .eh_frame) }}\n\
         }}\n\
         recomp_image_end = {data_end:#x};\n\
         recomp_high_start = {data_end:#x};\n\
         recomp_high_end = {data_end:#x};\n\
         recomp_bss_start = {data_end:#x};\n\
         recomp_bss_end = {data_end:#x};\n\
         recomp_spill_load = {data_end:#x};\nrecomp_spill_start = {data_end:#x};\nrecomp_spill_end = {data_end:#x};\n\
         {defined}"
    )
}

/// SGI's vector slots (and an ELF's entry) jump to ours; code and constants fill the other code regions in order,
/// and `.bss` sits above the RAM SGI's PROM uses. A program that runs from RAM (`spill`) goes on above `.bss` with
/// what the code regions cannot hold.
#[allow(clippy::too_many_arguments)]
fn flat_image_script(
    regions: &[Range<u64>],
    slots: &[(u64, bool, String)],
    exception_ram: Option<u64>,
    bss: Range<u64>,
    pinned: bool,
    spill: bool,
    data_end: u64,
    symbols: &[(String, u64)],
    traps: &[String],
    ram: Option<(&Range<u64>, &[&String])>,
    placed: &[Vec<String>],
) -> String {
    let defined: String = symbols.iter().map(|(n, a)| format!("{n} = {a:#x};\n")).collect();
    let length = if spill { 0x20_0000 } else { bss.end - bss.start };
    let mut memory = format!("bss (rwx) : ORIGIN = {:#x}, LENGTH = {length:#x}\n", bss.start);
    let (mut sections, mut constants) = (String::new(), String::new());
    // ahead of the flash regions, which would take these routines too
    if let Some((at, routines)) = ram {
        memory += &format!("ram (rx) : ORIGIN = {:#x}, LENGTH = {:#x}\n", at.start, at.end - at.start);
        let inputs: String = routines.iter().map(|n| format!("*(.text.{n}) ")).collect();
        sections += &format!(".ram : {{ {inputs}}} > ram\n");
    }
    for (i, r) in regions.iter().enumerate() {
        // an entry's jump takes the head of its region
        let start = slots.iter().filter(|s| s.0 == r.start).map(|_| r.start + 8).next().unwrap_or(r.start);
        memory += &format!("code{i} (rx) : ORIGIN = {start:#x}, LENGTH = {:#x}\n", r.end - start);
        // the entry copies the rest up, so it is never among the rest itself
        let first = if i == 0 { "*(.text.monitor_entry .text.spill_entry) " } else { "" };
        let listed: String = placed.get(i).into_iter().flatten().map(|n| format!("*({n}) ")).collect();
        // Early wildcards let lld evict assigned routines for later code or constants.
        let fallback = placed.is_empty() || i + 1 == regions.len();
        let rest = if fallback { "*(.text .text.*)" } else { "" };
        sections += &format!(".code{i} : {{ {first}{listed}{rest} }} > code{i}\n");
        // apart from the code, so that the release 2 scan reads instructions only
        let data = if fallback { "*(.rodata .rodata.* .data .data.* .got .got.* .sdata .sdata.*)" } else { "" };
        constants += &format!(".data{i} : {{ {data} }} > code{i}\n");
    }
    sections += &constants;
    for (at, links, name) in slots {
        let op: u32 = if *links { 0x0c00_0000 } else { 0x0800_0000 };
        // with `.bss` pinned below the image, lld must not take the slots into its region
        let region = if pinned {
            memory += &format!("slot{at:x} (rx) : ORIGIN = {at:#x}, LENGTH = 8\n");
            format!(" > slot{at:x}")
        } else {
            String::new()
        };
        sections += &format!(".slot_{at:x} {at:#x} : {{ LONG({op:#x} | (({name} >> 2) & 0x3ffffff)) LONG(0) }}{region}\n");
    }
    if let Some(at) = exception_ram {
        sections += &format!(".exception {at:#x} (NOLOAD) : {{ *(.bss.exception) }}\n");
    }
    let words: String = traps.iter().enumerate().map(|(i, n)| format!("{n} = .; LONG({:#x}) ", i << 6 | 0xd)).collect();
    // the last region has the most room left
    let after = match (traps.is_empty(), spill) {
        (true, _) => String::new(),
        (false, false) => {
            sections += &format!(".traps : {{ {words}}} > code{}\n", regions.len() - 1);
            String::new()
        }
        (false, true) => format!(".spill_traps : {{ {words}}} > bss\n"),
    };
    // above `.bss`, which the entry clears up to; the file carries it after SGI's data and the entry copies it up
    let after = match spill {
        true => format!(
            ".spill_text : AT({:#x}) ALIGN(16) {{ LONG(1) *(.text .text.*) }} > bss\n\
             .spill_data : {{ *(.rodata .rodata.* .data .data.* .got .got.* .sdata .sdata.*) }} > bss\n\
             {after}recomp_spill_load = LOADADDR(.spill_text);\nrecomp_spill_start = ADDR(.spill_text);\nrecomp_spill_end = .;\n",
            data_end.next_multiple_of(16)
        ),
        false => format!("recomp_spill_load = {data_end:#x};\nrecomp_spill_start = {data_end:#x};\nrecomp_spill_end = {data_end:#x};\n{after}"),
    };
    // a bare ALIGN would put a RAM program's statics after the last slot, over its own code
    let bss_at = if pinned { format!("{:#x}", bss.start) } else { "ALIGN(16)".into() };
    format!(
        "MEMORY {{ {memory}}}\nSECTIONS {{\n{sections}\
         .bss {bss_at} (NOLOAD) : {{ *(.bss .bss.* .sbss .sbss.* COMMON) }} > bss\n\
         {after}\
         {LINK_ROOTS}\n\
         /DISCARD/ : {{ *(.reginfo .MIPS.abiflags .MIPS.options .pdr .gnu.attributes .mdebug.* .comment .eh_frame) }}\n\
         }}\n\
         recomp_image_end = {data_end:#x};\nrecomp_high_start = {data_end:#x};\nrecomp_high_end = {data_end:#x};\n\
         recomp_bss_start = ORIGIN(bss);\nrecomp_bss_end = ORIGIN(bss) + SIZEOF(.bss);\n{defined}"
    )
}

/// The bytes past its file an ELF64 image of SGI's takes, from its program header.
fn elf_memory(data: &[u8]) -> Option<u64> {
    if !data.starts_with(b"\x7fELF\x02") {
        return None;
    }
    let field = |at: u64| data.get(at as usize..at as usize + 8).and_then(|b| b.try_into().ok()).map(u64::from_be_bytes);
    field(field(0x20)? + 0x28)
}

/// The longest run of code bytes that nothing holds yet.
fn free_run(facts: &Facts, load: u64, used: &[Range<usize>]) -> Range<usize> {
    let mut free = vec![false; facts.length];
    for r in &facts.code {
        free[(r.start - load) as usize..(r.end - load) as usize].fill(true);
    }
    for r in used {
        free[r.clone()].fill(false);
    }
    let (mut best, mut start) = (0..0, 0);
    for (at, free) in free.iter().enumerate() {
        if !free {
            start = at + 1;
        } else if at + 1 - start > best.len() {
            best = start..at + 1;
        }
    }
    best
}

/// The flat image: SGI's data, our sections over its code, and the sum SGI's had. An ELF of SGI's takes our sizes.
/// Code linked into RAM (`.ram`) is carried packed in what the code regions have left, and `layer` in a slot after it.
fn origin_image(elf: &[u8], facts: &Facts, load: u64, layer: Option<&Path>) -> Result<Vec<u8>, Box<dyn Error>> {
    let obj = object::File::parse(elf)?;
    let mut out = vec![0u8; facts.length];
    for (at, bytes) in &facts.data {
        out[(at - load) as usize..][..bytes.len()].copy_from_slice(bytes);
    }
    let symbol = |name: &str| {
        obj.symbols().find(|s| s.name() == Ok(name)).map(|s| s.address()).ok_or_else(|| format!("no symbol {name}"))
    };
    let (mut used, mut ram) = (Vec::new(), 0);
    let mut unpacked = None;
    for section in obj.sections() {
        let SectionFlags::Elf { sh_flags } = section.flags() else { continue };
        if sh_flags & u64::from(object::elf::SHF_ALLOC) == 0 || section.size() == 0 {
            continue;
        }
        if section.kind() == SectionKind::UninitializedData {
            // the exception stack is not above the image
            ram = ram.max((section.address() + section.size()).saturating_sub(load));
            continue;
        }
        if section.name()? == ".ram" {
            unpacked = Some((section.address(), section.data()?.to_vec()));
            continue;
        }
        // what runs above `.bss` is in the file where the entry copies it from
        let at = match section.name()?.starts_with(".spill") {
            true => section.address() - symbol("recomp_spill_start")? + symbol("recomp_spill_load")?,
            false => section.address(),
        };
        let from = at.checked_sub(load).map(|a| a as usize);
        if let Some(a) = from.filter(|_| section.name().is_ok_and(|n| n.starts_with(".spill"))) {
            out.resize(out.len().max(a + section.size() as usize), 0);
        }
        let range = from.map(|a| a..a + section.size() as usize).filter(|r| r.end <= out.len());
        let range = range.ok_or_else(|| format!("section {} outside the image", section.name().unwrap_or("?")))?;
        out[range.clone()].copy_from_slice(section.data()?);
        used.push(range);
    }
    if out.starts_with(b"\x7fELF\x02\x02") {
        // p_filesz and p_memsz of the one segment; SGI's monitor has no section headers
        let header = u64::from_be_bytes(out[0x20..0x28].try_into()?) as usize;
        let length = out.len() as u64;
        let memory = elf_memory(&out).ok_or("no program header")?.max(ram).max(length);
        out[header + 0x20..header + 0x28].copy_from_slice(&length.to_be_bytes());
        out[header + 0x28..header + 0x30].copy_from_slice(&memory.to_be_bytes());
        return Ok(out);
    }
    if let Some((to, code)) = unpacked {
        // the words the runtime's `packed::unpack` reads
        let header = (symbol("recomp_packed")? - load) as usize;
        // high compression: the fast packer's block leaves no room for the NT layer
        let block = lz4::block::compress(&code, Some(lz4::block::CompressionMode::HIGHCOMPRESSION(12)), false)?;
        // the reset path loads it by words
        let run = free_run(facts, load, &used);
        let at = run.start.next_multiple_of(4);
        if at + block.len() > run.end {
            let (n, left) = (block.len(), run.end.saturating_sub(at));
            return Err(format!("the packed code does not fit: {n:#x} bytes, the largest free run is {left:#x}; no image written").into());
        }
        out[at..at + block.len()].copy_from_slice(&block);
        used.push(at..at + block.len());
        let words = [load + at as u64, block.len() as u64, to, code.len() as u64];
        for (i, word) in words.into_iter().enumerate() {
            let word = word as u32;
            out[header + 4 * i..][..4].copy_from_slice(&if obj.is_little_endian() { word.to_le_bytes() } else { word.to_be_bytes() });
        }
        let free = free_run(facts, load, &used);
        println!(
            "packed: {:#x} bytes of code for {to:#010x}, {:#x} in the flash at {:#010x}; largest free run left {:#x} bytes at {:#010x}",
            code.len(),
            block.len(),
            load + at as u64,
            free.len(),
            load + free.start as u64
        );
    }
    if let Some(layer) = layer {
        let free = free_run(facts, load, &used);
        // `nt_start` looks for the table every 256 bytes
        let at = free.start.next_multiple_of(0x100);
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pack/layerslot.py");
        let region = run(Command::new("python3").arg("-I").arg(script).args(["region", "ip22"]).arg(layer).arg(at.to_string()))?;
        if at + region.len() > free.end {
            let (n, left) = (region.len(), free.end.saturating_sub(at));
            return Err(format!("the layer slot does not fit: {n:#x} bytes, the largest free run holds {left:#x}; no image written").into());
        }
        out[at..at + region.len()].copy_from_slice(&region);
        used.push(at..at + region.len());
        println!("layer slot: {:#x} bytes at {:#010x}", region.len(), load + at as u64);
    }
    // the highest code byte that nothing of ours or SGI's data holds
    let code = facts.code.iter().flat_map(|r| (r.start - load) as usize..(r.end - load) as usize);
    let free = code.filter(|a| !used.iter().any(|r| r.contains(a))).max().ok_or("no byte left to keep the sum")?;
    let sum = out.iter().fold(0u8, |s, b| s.wrapping_add(*b));
    out[free] = facts.sum.wrapping_sub(sum);
    Ok(out)
}

/// Prints what each kind of section takes, against the bytes SGI's code and vectors had.
fn report_sizes(elf: &[u8], load: u64, regions: &[Range<u64>]) -> Result<(), Box<dyn Error>> {
    let obj = object::File::parse(elf)?;
    let size = |name: &str| obj.section_by_name(name).map_or(0, |s| s.size());
    let (text, rodata, data, bss) = (size(".text"), size(".rodata"), size(".data"), size(".bss"));
    println!("linked: text {text:#x}, read-only data {rodata:#x}, data {data:#x}, .bss {bss:#x} bytes");
    let (space, ours) = (regions.iter().map(|r| r.end - r.start).sum::<u64>(), text + rodata + data);
    let fit = match ours.checked_sub(space) {
        Some(over) if over > 0 => format!("{over:#x} bytes over"),
        _ => format!("{:#x} bytes free", space - ours),
    };
    println!("code space: {space:#x} bytes in {} regions from {load:#010x}; ours {ours:#x}, {fit}", regions.len());
    Ok(())
}

fn write_traps(out: &Path, traps: &[String], linked: &BTreeMap<&str, u64>) -> Result<(), Box<dyn Error>> {
    let list: String = traps
        .iter()
        .enumerate()
        .map(|(i, n)| format!("{i}\t{:#x}\t{n}\n", linked.get(n.as_str()).copied().unwrap_or(0)))
        .collect();
    fs::write(out.join("traps.tsv"), list)?;
    println!("NOT BOOTABLE: {} missing routines trap ({} lists them); for finding the next blocker only", traps.len(), out.join("traps.tsv").display());
    Ok(())
}

/// The image the generator made the crate for, by its package name.
fn image_of(krate: &Path) -> Result<&'static Prom, Box<dyn Error>> {
    let manifest = fs::read_to_string(krate.join("Cargo.toml"))?;
    let name = manifest.lines().find_map(|l| l.strip_prefix("name = \"recomp-")?.strip_suffix('"'));
    Ok(name.and_then(Prom::by_name).ok_or("not a crate recomp-crate wrote")?)
}

pub fn link(
    krate: &Path,
    target: &Path,
    out: &Path,
    prom: Option<&Path>,
    options: &Options,
    pack_args: &[OsString],
) -> Result<(), Box<dyn Error>> {
    let krate = krate.canonicalize()?;
    let target = target.canonicalize()?;
    let out = crate::scratch_dir(out)?;
    if options.measure && options.trap_missing {
        return Err("--measure writes no image, so there is nothing for --trap-missing to mark".into());
    }
    let stale = ["firmware", "firmware.lz4", "prom", "monitor", "firmware-with-traps", "firmware-with-traps.lz4", "prom-with-traps", "monitor-with-traps"];
    for stale in stale {
        let _ = fs::remove_file(out.join(format!("{stale}.elf")));
        let _ = fs::remove_file(out.join(format!("{stale}.bin")));
    }
    let _ = fs::remove_file(out.join("traps.tsv"));
    let _ = fs::remove_dir_all(out.join("second"));
    let kind = image_of(&krate)?;
    // the O2 packs what it links; no other image has a packer
    let prom = match kind.layout {
        Layout::O2 => Some(prom.ok_or("the O2 image needs PROM.json")?),
        Layout::Flat => None,
    };
    let Some(second) = kind.second() else {
        return link_program(kind, &krate, &target, &out, prom, options, pack_args, None);
    };
    if !Facts::splits(&options.facts, second.segment)? {
        println!("second program: kept SGI's, since the facts do not split {}", second.segment);
        return link_program(kind, &krate, &target, &out, prom, options, pack_args, None);
    }
    let packed = link_second(&second, &krate, &target, &out, options)?;
    println!("flash program ({}):", kind.segment);
    link_program(kind, &krate, &target, &out, prom, options, pack_args, packed.as_ref())
}

/// A flash segment with our second program in it, and the offsets its shorter stream leaves free.
struct Packed {
    segment: Vec<u8>,
    free: Option<Range<u64>>,
}

/// Links the second program as `OUT/second/monitor.bin`; returns the flash segment with it compressed in, or nothing
/// when measuring.
fn link_second(
    kind: &Prom,
    krate: &Path,
    target: &Path,
    out: &Path,
    options: &Options,
) -> Result<Option<Packed>, Box<dyn Error>> {
    let second = out.join("second");
    fs::create_dir_all(&second)?;
    let baseio = |command: &str, args: &[&Path]| {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pack/baseio.py");
        run(Command::new("python3").arg("-I").arg(script).arg(command).args(args))
    };
    let sgi = second.join("sgi.elf");
    baseio("extract", &[&options.segment, &sgi])?;
    println!("second program ({}):", kind.segment);
    let ours = Options { facts: options.facts.clone(), segment: sgi, layer: None, ..*options };
    link_program(kind, krate, target, &second, None, &ours, &[], None)?;
    if options.measure {
        return Ok(None);
    }
    let mark = if options.trap_missing { "-with-traps" } else { "" };
    let packed = second.join("segment.bin");
    let monitor = second.join(format!("monitor{mark}.bin"));
    // the smallest stream leaves the flash program the most room
    let deflated = second.join("monitor.deflate");
    let mut stream = Vec::new();
    zopfli::compress(zopfli::Options::default(), zopfli::Format::Deflate, &fs::read(&monitor)?[..], &mut stream)?;
    fs::write(&deflated, stream)?;
    let report = baseio("embed", &["--deflated".as_ref(), &deflated, &options.segment, &monitor, &packed])?;
    let report = String::from_utf8_lossy(&report);
    // baseio.py only knows that it was handed the stream
    print!("{}", report.replace("(given)", "(zopfli)"));
    let hex = |v: &str| u64::from_str_radix(v.trim().trim_start_matches("0x"), 16).ok();
    let free = report.split_once(", free ").and_then(|(_, r)| r.split_once('-')).and_then(|(a, b)| Some(hex(a)?..hex(b)?));
    Ok(Some(Packed { segment: fs::read(packed)?, free }))
}

/// Links one program of the crate; `packed` replaces the flash segment's data with a copy that holds our second program,
/// and the flash code may run on into what that leaves free.
#[allow(clippy::too_many_arguments)]
fn link_program(
    kind: &Prom,
    krate: &Path,
    target: &Path,
    out: &Path,
    prom: Option<&Path>,
    options: &Options,
    pack_args: &[OsString],
    packed: Option<&Packed>,
) -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mark = if options.trap_missing { "-with-traps" } else { "" };
    let mut facts = Facts::read(&options.facts, &options.segment, kind)?;
    if let Some(Packed { segment, .. }) = packed {
        let load = facts.load.ok_or("facts: no load address")?;
        for (at, bytes) in &mut facts.data {
            let len = bytes.len();
            bytes.copy_from_slice(&segment[(*at - load) as usize..][..len]);
        }
    }
    let load = match kind.layout {
        Layout::O2 => load_address(&fs::read_to_string(root.join("ip32/prom/firmware-modules.json"))?)?,
        Layout::Flat => facts.load.ok_or("facts: no load address")?,
    };
    let low_end = facts.data[0].0;
    let data_end = facts.data.iter().map(|(a, b)| a + b.len() as u64).max().unwrap_or(low_end);
    let spec: serde_json::Value = serde_json::from_str(&fs::read_to_string(target)?)?;
    let mipsel = spec["llvm-target"].as_str().is_some_and(|t| t.starts_with("mipsel"));
    let little_o2 = kind.layout == Layout::O2 && mipsel;
    if options.layer.is_some() && !(kind.name == "ip24" && mipsel) {
        return Err("--layer is for a little-endian Indy image; no image written".into());
    }
    let packed_at = kind.packed.clone().filter(|_| mipsel && !options.measure);
    let (high, permanent_end) = match little_o2 {
        true => (LE_HIGH.start, LE_HIGH.end),
        false => (facts.bss_end.next_multiple_of(0x1000), PERMANENT_END),
    };
    let memory = Memory { load, low_end, high, data_end };
    let size: usize = facts.data.iter().map(|d| d.1.len()).sum();
    println!(
        "SGI data: {size:#x} bytes at {low_end:#010x}..{data_end:#010x}, {:#x} of them in no data row (copied: their region is data)",
        size - facts.named
    );

    // the O2's code is all below its data; an Origin PROM's is between data islands, anywhere in the segment
    let extent = match kind.layout {
        Layout::O2 => load..low_end,
        Layout::Flat => load..data_end,
    };
    let regions = facts.code.clone();
    let is_code = |a: u64| regions.iter().any(|r| r.contains(&a));
    // after SGI's code, which `is_code` still means: the free bytes are ours to fill, and hold no routine of SGI's
    facts.code.extend(packed.and_then(|p| p.free.as_ref()).map(|f| load + f.start..load + f.end));
    let linked_crate = out.join("firmware-crate");
    firmware_only(krate, &extent, kind.segment, &linked_crate)?;
    let krate = linked_crate;
    let borrowed: Vec<String> = hand_names(&krate)?
        .into_iter()
        .filter(|n| facts.labels.contains(n) && !STANDARD.contains(&n.as_str()))
        .collect();
    if !borrowed.is_empty() {
        return Err(format!("hand-written routines use a working label: {}; give it a name of ours", borrowed.join(", ")).into());
    }
    let mask = u64::MAX >> (64 - 8 * kind.width);
    let mut source = Source { mask, ..Source::default() };
    let sgi = low_end..facts.bss_end;
    let fixed_data = |a: u64| sgi.contains(&a) && !is_code(a);
    prepare_source(&krate.join("src"), &mut source, &|a| kind.name == "ip27" && fixed_data(a))?;
    if kind.name == "ip27" {
        println!("fixed data addresses folded: {}", source.folded);
    }
    let aliased = |v: u64| kind.alias.is_some_and(|a| v.checked_sub(a).is_some_and(|off| is_code(load.wrapping_add(off))));
    let names = names(&krate)?;
    let (translated, hand) = routines(&krate)?;
    // lui and ori can also build an Origin routine's physical or cached kseg0 address; only hand-written ones are
    // matched, since other 32-bit constants fall in SGI's code by chance
    let by_hand: BTreeSet<u64> = names.iter().filter(|(_, n)| hand.contains(n)).map(|(a, _)| a & 0x1fff_ffff).collect();
    let low = |v: u64| {
        kind.width == 8 && matches!(v & !0x1fff_ffff, 0 | 0xffff_ffff_8000_0000) && by_hand.contains(&(v & 0x1fff_ffff))
    };
    let into_code: Vec<(&u64, &usize)> =
        source.constants.iter().filter(|(v, _)| is_code(**v) || aliased(**v) || low(**v)).collect();
    let cached = into_code.iter().filter(|(v, _)| is_code(**v)).count();
    println!("constants into SGI's code: {cached} cached, {} uncached", into_code.len() - cached);
    for (value, files) in &into_code {
        println!("sgi-code\t{value:#010x}\t{files}");
    }

    let sgi_names: BTreeMap<u64, &str> = facts.routines.iter().map(|(a, n)| (*a, n.as_str())).collect();
    // a facts name the crate gives another routine would bind to that one
    let taken: BTreeSet<&str> = names.values().map(String::as_str).collect();
    let absent_name = |a: u64| {
        sgi_names.get(&a).filter(|n| !taken.contains(**n)).map_or_else(|| format!("fn_{a:08x}"), |n| n.to_string())
    };
    // (the word's address, the symbol it must name)
    let mut rewrite = Vec::new();
    let mut absent: BTreeMap<String, usize> = BTreeMap::new();
    let mut unplaced = Vec::new();
    for p in facts.pointers.iter().filter(|p| p.sure) {
        match names.get(&p.target).filter(|_| p.at_start) {
            // SGI's pointers name the exception entry, which calls the handler written by hand
            Some(n) if n == "recomp_exception" => rewrite.push((p.at, "exception_entry".to_string())),
            Some(n) => rewrite.push((p.at, n.clone())),
            None => {
                let name = if p.at_start { absent_name(p.target) } else { format!("fn_{:08x}", p.target) };
                unplaced.push((p.at, name.clone()));
                *absent.entry(name).or_insert(0) += 1;
            }
        }
    }
    let unsure = facts.pointers.iter().filter(|p| !p.sure);
    println!(
        "pointers: {} rewritten, {} unsure, {} to missing routines",
        rewrite.len(),
        unsure.clone().count(),
        absent.values().sum::<usize>()
    );
    if facts.into_routines > 0 {
        println!("pointers into a routine: {} kept at SGI's address", facts.into_routines);
    }
    for p in unsure {
        println!("unsure\t{:#010x}\t{:#010x}\t{}", p.at, p.target, p.why);
    }
    // a vector slot jumps to its routine, which nothing else may refer to
    let mut unvectored = 0;
    // (slot, whether it links, the symbol it goes to)
    let mut slots = Vec::new();
    let mut vectored = Vec::new();
    let mut targets: Vec<(u64, u64)> = facts.vectors.clone();
    // an image whose entry is no slot gets one there
    let entry_slot = facts.entry.filter(|a| kind.layout == Layout::Flat && !facts.vectors.iter().any(|v| v.0 == *a));
    targets.extend(entry_slot.map(|a| (a, a)));
    let handled = names.values().any(|n| n == "recomp_exception");
    for (at, target) in targets {
        let name = match names.get(&target) {
            _ if handled && Some(at) != entry_slot && at - load >= kind.exceptions => {
                vectored.push("exception_entry".to_string());
                "exception_entry".to_string()
            }
            Some(n) => {
                let n = if n == "recomp_exception" { "exception_entry".to_string() } else { n.clone() };
                vectored.push(n.clone());
                n
            }
            None => {
                let name = absent_name(target);
                unvectored += 1;
                *absent.entry(name.clone()).or_insert(0) += 1;
                name
            }
        };
        slots.push((at, facts.links.contains(&at), name));
    }
    // a RAM program with no entry of ours gets the runtime's, which copies the spill up and goes on to SGI's
    let spill = facts.data[0].1.starts_with(b"\x7fELF");
    let mut then = None;
    if spill && !hand.iter().any(|n| n == "monitor_entry") {
        if let Some(slot) = slots.iter_mut().find(|s| Some(s.0) == entry_slot) {
            then = Some(std::mem::replace(&mut slot.2, "recomp_spill_entry".to_string()));
            vectored.push(slot.2.clone());
        }
    }
    if !facts.vectors.is_empty() {
        println!("vectors: {} slots, {unvectored} to missing routines", slots.len());
    }
    if let Some(at) = entry_slot.filter(|a| !names.contains_key(a)) {
        println!("entry: no routine at {at:#010x}");
    }
    let mut pointed: BTreeSet<String> = rewrite.iter().map(|(_, n)| n.clone()).chain(vectored).collect();
    // with callers missing, what only they reach would be discarded and the layout would read small
    if options.measure {
        pointed.extend(names.range(extent.clone()).map(|(_, n)| n.clone()));
    }

    let package = kind.krate();
    // a vector slot's `j` cannot leave the flash, so what it names stays
    let mut ram_routines: Vec<&String> = translated.iter().filter(|n| !slots.iter().any(|s| s.2 == **n)).collect();
    // times the loop its translated caller runs, which costs far more from the uncached flash
    ram_routines.extend(hand.iter().filter(|n| *n == "counter_delay"));
    let ram = packed_at.as_ref().map(|at| (at, ram_routines.as_slice()));
    let mut flags = vec!["-Zlocation-detail=none"];
    flags.extend(codegen_flags(kind));
    if kind.name == "ip27" {
        flags.extend(["-Cllvm-args=-enable-gvn-hoist", "-Cllvm-args=-enable-gvn-sink"]);
    }
    if options.trace_devices {
        flags.push("--cfg recomp_trace");
    }
    // `jal` cannot reach from the flash to RAM or back
    if ram.is_some() {
        flags.push("-Ctarget-feature=+long-calls");
    }
    let rlibs = build(&krate, &package, &hand, &pointed, target, out, kind.width == 8, &flags)?;
    let library = format!("lib{}-", package.replace('-', "_"));
    let sysroot = String::from_utf8(run(Command::new("rustc").args(["--print", "sysroot"]))?)?;
    let tools = Path::new(sysroot.trim()).join("lib/rustlib/x86_64-unknown-linux-gnu/bin");
    let lld = || {
        let mut c = Command::new(tools.join("rust-lld"));
        c.args(["-flavor", "gnu"]);
        c
    };
    let all = out.join("all.o");
    // every routine whole, and from the libraries only what is referred to
    let (whole, rest): (Vec<&PathBuf>, Vec<&PathBuf>) = rlibs.iter().partition(|p| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with(&library) || name.starts_with("librecomp_image-")
    });
    run(lld().args(["-r", "-o"]).arg(&all).arg("--whole-archive").args(whole).arg("--no-whole-archive").args(rest))?;

    // a declared name is a routine nobody translated, even one a library happens to have (memcpy)
    let mut missing = undefined(&all)?;
    // a name the crate has a routine for was declared to be linked by symbol
    missing.extend(source.declared.keys().filter(|d| !names.values().any(|n| n == *d) && !source.assembled.contains(*d)).cloned());
    missing.retain(|n| !crate::PROVIDED.contains(&n.as_str()));
    // translated code knows the handler's address by the facts' name, and means the entry that SGI's code had there
    let handler = names.iter().find(|(_, n)| *n == "recomp_exception").and_then(|(a, _)| sgi_names.get(a));
    let entry_name = handler.filter(|n| missing.remove(**n)).copied();
    let mut symbols: Vec<(String, u64)> = Vec::new();
    // SGI's data through its uncached alias; the reset-vector window names only code
    let uncached = |a: u64| kind.layout == Layout::O2 && sgi.contains(&a.wrapping_sub(UNCACHED));
    missing.retain(|n| {
        // our flat images' data is also read through the alias, and SGI's variables are where its PROM had them
        let flat = |a: u64| {
            let aliased = kind.width == 4 && kind.alias.is_some_and(|x| a.checked_sub(x).is_some_and(|o| sgi.contains(&(load + o)) && !is_code(load + o)));
            aliased || kind.ram.as_ref().is_some_and(|r| r.contains(&a))
        };
        // the O2's RAM below the PROM, where SGI's code keeps the frame buffer's tile list
        let below = |a: u64| kind.layout == Layout::O2 && (0x8000_0000 + UNCACHED..load + UNCACHED).contains(&a);
        let at = data_address(n).filter(|a| fixed_data(*a) || uncached(*a) || flat(*a) || below(*a));
        symbols.extend(at.map(|a| (n.clone(), a)));
        at.is_none()
    });
    let mut missing: BTreeMap<String, usize> =
        missing.into_iter().map(|n| (n.clone(), source.declared.get(&n).copied().unwrap_or(0))).collect();
    for (name, pointers) in absent {
        *missing.entry(name).or_insert(0) += pointers;
    }
    let mut missing: Vec<(usize, String)> = missing.into_iter().map(|(n, c)| (c, n)).collect();
    missing.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let data = missing.iter().filter(|(_, n)| data_address(n).is_some()).count();
    println!("unresolved: {} code, {data} data", missing.len() - data);
    for (users, name) in &missing {
        let kind = if data_address(name).is_some() { "data" } else { "code" };
        println!("missing\t{kind}\t{name}\t{users}");
    }

    let entry = names.get(&load);
    if kind.layout == Layout::O2 && entry.is_none() {
        return Err(format!("no routine for the entry address {load:#010x}; no image written").into());
    }
    let mut traps = Vec::new();
    if options.measure {
        symbols.extend(missing.iter().map(|(_, n)| (n.clone(), data_address(n).unwrap_or(load))));
    } else if options.trap_missing {
        if data > 0 {
            return Err(format!("{data} data symbols are unresolved, which no trap stands for; no image written").into());
        }
        // a name the compiler's library defines stays the library's: the compiler's own calls use it too
        let library = defined(&all)?;
        let (kept, stubbed): (Vec<_>, Vec<_>) = missing.iter().partition(|(_, n)| library.contains(n));
        for (_, name) in kept {
            println!("library\t{name}");
        }
        traps = stubbed.iter().map(|(_, n)| n.clone()).collect();
        println!("traps: {} stubs", traps.len());
        rewrite.append(&mut unplaced);
    } else if !missing.is_empty() || !into_code.is_empty() {
        let (m, c) = (missing.len(), into_code.len());
        return Err(format!("{m} unresolved symbols and {c} constants into SGI's code; no image written").into());
    }

    let alias = entry_name.map(|n| format!("{n} = exception_entry;\n")).unwrap_or_default();
    let ld = out.join("link.ld");
    // a CPU PROM's flash program has no room to lose to lld's placement
    let repack = kind.width == 8 && !spill && !options.measure;
    let text = match (kind.layout, entry) {
        (Layout::O2, Some(entry)) => script(&memory, entry, &symbols, &traps),
        (Layout::Flat, _) if !options.measure => {
            // a region that holds slots is all slots
            let code: Vec<Range<u64>> = facts.code.iter().filter(|r| !facts.vectors.iter().any(|v| r.contains(&v.0))).cloned().collect();
            let used = elf_memory(&facts.data[0].1).map_or(0, |m| load + m);
            let above = facts.bss_end.max(facts.ram_end).max(used).next_multiple_of(0x1000);
            let bss = kind.bss.clone().unwrap_or(above..above + 0x10_0000);
            println!(".bss from {:#010x}", bss.start);
            let script = |code: &[Range<u64>], placed: &[Vec<String>]| {
                flat_image_script(code, &slots, kind.exception_ram, bss.clone(), kind.bss.is_some() || spill, spill, data_end,
                                  &symbols, &traps, ram, placed)
            };
            let mut placed = Vec::new();
            if repack && code.len() > 1 {
                // a first link with room to spare says which routines are live and how big they are
                let mut roomy = code.clone();
                if let Some(last) = roomy.last_mut() {
                    last.end += 0x10_0000;
                }
                let (probe, map) = (out.join("probe.ld"), out.join("probe.map"));
                fs::write(&probe, script(&roomy, &[]) + &alias)?;
                run(lld().args(["--gc-sections", "--enable-non-contiguous-regions", "--no-check-sections", "-T"]).arg(&probe)
                    .arg("-Map").arg(&map).arg("-o").arg(out.join("probe.elf")).arg(&all))?;
                let (routines, kept) = map_sections(&fs::read_to_string(&map)?);
                let room: Vec<_> = code.iter().enumerate().map(|(i, r)| {
                    let slot = if slots.iter().any(|s| s.0 == r.start) { 8 } else { 0 };
                    r.start + slot..r.end.saturating_sub(if i == 0 { kept.next_multiple_of(16) } else { 0 })
                }).collect();
                placed = pack(&room, &routines);
                fs::remove_file(out.join("probe.elf"))?;
            } else if kind.segment == "ip27prom-elf" && code.len() == 1 {
                placed.push(monitor_order(&fs::read(&all)?)?);
            }
            script(&code, &placed)
        }
        _ => flat_script(load, data_end, &symbols),
    };
    let then = then.map(|n| format!("recomp_spill_then = {n};\n")).unwrap_or_default();
    fs::write(&ld, text + &alias + &then)?;
    let elf = out.join(format!("firmware{mark}.elf"));
    run(lld().args(["--gc-sections", "--enable-non-contiguous-regions", "-T"]).arg(&ld).arg("-o").arg(&elf).arg(&all))?;
    let bytes = fs::read(&elf)?;
    let obj = object::File::parse(&*bytes)?;
    let little = obj.is_little_endian();
    let linked: BTreeMap<&str, u64> = obj.symbols().filter_map(|s| Some((s.name().ok()?, s.address()))).collect();
    let discarded: Vec<&String> = translated.iter().filter(|n| !linked.contains_key(n.as_str())).collect();
    println!("discarded: {} routines that nothing in the image refers to", discarded.len());
    for name in discarded {
        println!("discarded\t{name}");
    }
    // SGI's data is big-endian and routines read it natively
    if little {
        let r = order::swap(&mut facts).inspect_err(|_| {
            let _ = fs::remove_file(&elf);
        })?;
        println!("little-endian data: {} bytes swapped, {} single bytes, {} string", r.swapped, r.bytes, r.string);
        if source.reversed_reads > 0 && !options.measure {
            fs::remove_file(&elf)?;
            let n = source.reversed_reads;
            return Err(format!("be_read in {n} routines would reverse swapped data again; no image written").into());
        }
    }
    let width = facts.width as usize;
    let uncached = if kind.layout == Layout::O2 { UNCACHED } else { 0 };
    for (at, name) in &rewrite {
        let new = *linked.get(name.as_str()).ok_or_else(|| format!("{name}: no symbol for the pointer at {at:#010x}"))?;
        let (start, bytes) = facts.data.iter_mut().find(|(a, b)| (*a..*a + b.len() as u64).contains(at)).ok_or("no region")?;
        let word = &mut bytes[(at - *start) as usize..][..width];
        let old = word.iter().enumerate().fold(0u64, |v, (i, b)| v | u64::from(*b) << (8 * if little { i } else { width - 1 - i }));
        let target = facts.pointers.iter().find(|p| p.at == *at).map(|p| p.target);
        let window = facts.pointers.iter().find(|p| p.at == *at).map_or(0, |p| p.window);
        if target != Some(kind.extended(old & !uncached).wrapping_sub(window)) {
            return Err(format!("the word at {at:#010x} is {old:#010x}, not the pointer the facts give").into());
        }
        // a routine in RAM has no flash window: SGI's pointer through it becomes a plain cached one
        let window = if packed_at.as_ref().is_some_and(|r| r.contains(&new)) { 0 } else { window };
        let new = new.wrapping_add(window) | (old & uncached);
        let bytes = if little { new.to_le_bytes() } else { new.to_be_bytes() };
        word.copy_from_slice(if little { &bytes[..width] } else { &bytes[8 - width..] });
    }
    let bad = release2(&bytes)?;
    if !bad.is_empty() {
        fs::remove_file(&elf)?;
        let (at, word) = bad[0];
        return Err(format!("{} MIPS release 2 opcodes, first {word:#010x} at {at:#010x}; no image written", bad.len()).into());
    }
    let Some(prom) = prom else {
        if options.measure {
            report_sizes(&bytes, load, &facts.code)?;
            fs::remove_file(&elf)?;
            println!("measured: no image written");
            return Ok(());
        }
        // the Indy's RAM of ours: the unpacked code and `.bss`
        if kind.name == "ip24" {
            let bss = (linked["recomp_bss_start"], linked["recomp_bss_end"]);
            let code = obj.section_by_name(".ram").map(|s| (s.address(), s.address() + s.size()));
            for (start, end) in code.into_iter().chain([bss]).filter(|(a, b)| a < b) {
                if let Some(what) = written(&IP24_WRITTEN, &(start & 0x1fff_ffff..end & 0x1fff_ffff)) {
                    fs::remove_file(&elf)?;
                    return Err(format!("{start:#010x}..{end:#010x} of the image is in {what}; no image written").into());
                }
            }
        }
        let mut image = origin_image(&bytes, &facts, load, options.layer.as_deref())?;
        // the Indy's flash holds bus words, most significant byte first, even for a little-endian CPU
        if little && kind.name == "ip24" {
            image.as_chunks_mut::<4>().0.iter_mut().for_each(|word| word.reverse());
        }
        // the base I/O monitor is an ELF, which tools/pack/baseio.py puts into its card image
        let stem = if image.starts_with(b"\x7fELF") { "monitor" } else { "prom" };
        let to = out.join(format!("{stem}{mark}.bin"));
        fs::write(&to, image)?;
        println!("wrote {}", to.display());
        if options.trap_missing {
            write_traps(out, &traps, &linked)?;
        }
        return Ok(());
    };
    let image = image(&bytes, &memory)?;
    println!("code, read-only data and data at {load:#010x}: {:#x} of {:#x} bytes", image.low.len(), low_end - load);
    println!("code and data at {high:#010x}: {:#x} bytes, .bss {:#x}, of {:#x}", image.high.len(), image.bss, permanent_end - high);

    let seg = compose(&image, &facts, &memory)?;
    let bin = out.join(format!("firmware{mark}.bin"));
    fs::write(&bin, &seg)?;
    // the flash is too small for a little-endian load map, which post1 unpacks
    let carried = if little { out.join(format!("firmware{mark}.lz4.bin")) } else { bin.clone() };
    let seg = if little { compressed(seg)? } else { seg };
    fs::write(&carried, &seg)?;
    let mut replace = OsString::from("firmware=");
    replace.push(&carried);
    let pack = |to: &Path, extra: &[&str]| {
        run(Command::new("python3")
            .arg("-I")
            .arg(root.join("tools/pack/pack.py"))
            .arg(prom)
            .arg(to)
            .arg("--replace")
            .arg(&replace)
            .args(pack_args)
            .args(extra))
    };
    let flash = pack(Path::new("/dev/null"), &["--size"]).map(|o| String::from_utf8_lossy(&o).trim().to_string());
    if let Ok(flash) = &flash {
        println!("firmware segment {:#x} bytes; {flash}", seg.len());
    }
    let over = image.end.saturating_sub(permanent_end);
    if options.measure {
        fs::remove_file(&elf)?;
        fs::remove_file(&bin)?;
        let _ = fs::remove_file(&carried);
        flash?;
        println!("memory: {over:#x} bytes past {permanent_end:#010x}");
        println!("measured: no image written");
        return Ok(());
    }
    if over > 0 {
        fs::remove_file(&elf)?;
        fs::remove_file(&bin)?;
        let _ = fs::remove_file(&carried);
        return Err(format!("does not fit: {over:#x} bytes past {permanent_end:#010x}; no image written").into());
    }
    for span in [load..load + image.low.len() as u64, high..image.end] {
        if let Some(what) = written(&O2_WRITTEN, &span).filter(|_| !span.is_empty()) {
            fs::remove_file(&elf)?;
            fs::remove_file(&bin)?;
            let _ = fs::remove_file(&carried);
            let (start, end) = (span.start, span.end);
            return Err(format!("{start:#010x}..{end:#010x} of the image is in {what}; no image written").into());
        }
    }
    flash?;
    print!("{}", String::from_utf8_lossy(&pack(&out.join(format!("prom{mark}.bin")), &[])?));
    if options.trap_missing {
        write_traps(out, &traps, &linked)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_leaves_mixed_uses_and_renamed_symbols_to_the_linker() {
        let mut text = r#"extern "C" {
    static mut g_1234: u8;
    #[link_name = "other"] static mut g_5678: u8;
}
unsafe fn read() {
    let _ = ::core::ptr::addr_of_mut!(g_1234) as usize;
    let _ = ::core::ptr::addr_of_mut!(g_5678) as usize;
    let _ = ::core::ptr::read_volatile(&raw const g_1234);
}"#.to_string();
        let mut source = Source::default();
        source.visit_file(&syn::parse_file(&text).unwrap());
        assert_eq!(source.addresses.len(), 2);
        assert_eq!(fold_data(&mut text, &source, &|_| true), 0);
    }

    #[test]
    fn routines_land_in_the_region_they_were_packed_into() {
        let d = std::env::temp_dir().join(format!("recomp-packed-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        // The leading aligned routines belong in the second region. Their padding must not evict c.
        let asm = [("x", 8), ("y", 8), ("z", 8), ("b", 0x80), ("a", 0xc0), ("c", 0x40)]
            .map(|(n, size)| format!(".section .text.{n},\\\"ax\\\"\\n.balign {}\\n.globl {n}\\n{n}: .zero {size}\\n", if size == 8 { 64 } else { 8 }));
        let extra = ".text\\n.globl plain\\nplain: .zero 8\\n.section .text.extra,\\\"ax\\\"\\n.globl extra\\nextra: .zero 8\\n";
        fs::write(d.join("t.rs"), format!("core::arch::global_asm!(\"{}{extra}\");", asm.concat())).unwrap();
        run(Command::new("rustc").args(["--crate-type=lib", "--emit=obj", "-o"]).arg(d.join("t.o")).arg(d.join("t.rs"))).unwrap();
        let sizes = [("a", 0xc0), ("b", 0x80), ("c", 0x40), ("x", 0x40), ("y", 0x40), ("z", 0x40)];
        let routines = BTreeMap::from(sizes.map(|(n, s)| (format!(".text.{n}"), s)));
        let regions = [0x1000..0x1100, 0x2000..0x2300];
        let placed = pack(&regions, &routines);
        let script = flat_image_script(&regions, &[], None, 0x10000..0x11000, false, false, 0x3000, &[], &["missing".into()], None, &placed);
        fs::write(d.join("t.ld"), script).unwrap();
        let sysroot = String::from_utf8(run(Command::new("rustc").args(["--print", "sysroot"])).unwrap()).unwrap();
        let lld = Path::new(sysroot.trim()).join("lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld");
        run(Command::new(lld).args(["-flavor", "gnu", "--enable-non-contiguous-regions", "-T"]).arg(d.join("t.ld"))
            .arg("-o").arg(d.join("t.elf")).arg(d.join("t.o"))).unwrap();
        let bytes = fs::read(d.join("t.elf")).unwrap();
        let obj = object::File::parse(&*bytes).unwrap();
        let at = |name: &str| obj.symbols().find(|s| s.name() == Ok(name)).unwrap().address();
        let landed = ["a", "b", "c", "x", "y", "z", "plain", "extra", "missing"].map(at);
        fs::remove_dir_all(&d).unwrap();
        assert!(landed.iter().zip([0, 1, 0, 1, 1, 1, 1, 1, 1]).all(|(address, i)| regions[i].contains(address)), "{landed:x?}");
    }

    #[test]
    fn a_second_program_takes_the_exception_handler_from_the_flash_programs_segment() {
        let d = std::env::temp_dir().join(format!("recomp-handler-{}", std::process::id()));
        let (from, to) = (d.join("crate"), d.join("firmware"));
        fs::create_dir_all(from.join("src/g")).unwrap();
        fs::write(from.join("Cargo.toml"), "").unwrap();
        fs::write(from.join("src/routines.rs"), "pub use crate::g::r_1000::recomp_exception;\npub use crate::g::r_2000::other;\n").unwrap();
        for m in ["r_1000", "r_2000"] {
            fs::write(from.join(format!("src/g/{m}.rs")), "").unwrap();
        }
        firmware_only(&from, &(0x3000..0x4000), "x-elf", &to).unwrap();
        let (handler, other) = (to.join("src/g/r_1000.rs").exists(), to.join("src/g/r_2000.rs").exists());
        fs::remove_dir_all(&d).unwrap();
        assert!(handler && !other);
    }

    #[test]
    fn link_order_does_not_follow_the_order_cargo_finishes() {
        let lib = |n: &str| format!(r#"{{"reason":"compiler-artifact","filenames":["/t/deps/lib{n}.rlib"]}}"#);
        let (a, b) = (lib("a-1"), lib("b-2"));
        assert_eq!(rlibs(format!("{a}\n{b}\n").as_bytes()), rlibs(format!("{b}\n{a}\n").as_bytes()));
    }

    #[test]
    fn packing_counts_padding_before_code_and_after_assembly() {
        let (routines, _) = map_sections("0 0 1a4 1 all.o:(.text.exception_entry)\n0 0 8 8 all.o:(.text.next)\n");
        for start in [0x513c, 0x5140] {
            let placed = pack(&[start..0x52ec, 0x6000..0x6100], &routines);
            assert_eq!(placed[0], [".text.exception_entry"]);
            assert_eq!(placed[1], [".text.next"]);
        }
    }

    #[test]
    fn packs_the_largest_routines_first_into_the_first_region_with_room() {
        let line = |size: &str, name: &str| format!("c000 c000 {size} 8         /w/all.o:({name})\n");
        let map = [line("20", ".text.small"), line("60", ".text.big"), line("44", ".text.middle"), line("10", ".text.tiny"),
                   line("18", ".recomp_keep"), line("1c", ".text.monitor_entry"), line("8", ".text.spill_entry"), line("100", ".rodata.x")].concat();
        let (routines, kept) = map_sections(&map);
        assert_eq!(kept, 0x28);
        // 0x44 bytes take 0x48 at 8-byte alignment; lld alone would stop at the first that does not fit
        assert_eq!(pack(&[0..0xc0 - kept, 0..0x68], &routines), [vec!["big".to_string(), "small".into(), "tiny".into()], vec!["middle".into()]]
            .map(|r| r.iter().map(|n| format!(".text.{n}")).collect::<Vec<_>>()));
    }
}
