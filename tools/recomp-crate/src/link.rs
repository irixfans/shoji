//! A generated crate into the O2's `firmware` segment: our code where SGI's was, SGI's data where SGI had it, and what
//! does not fit below it above SGI's zero-initialised data. An Origin PROM is linked and measured only.

use crate::facts::{Facts, PERMANENT_END};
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
}

/// What the crate's source says: the names it declares but does not define, with how many routines declare each,
/// and its integer constants, with how many files have each.
#[derive(Default)]
struct Source {
    declared: BTreeMap<String, usize>,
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

    fn visit_foreign_item_static(&mut self, s: &'a syn::ForeignItemStatic) {
        *self.declared.entry(s.ident.to_string()).or_insert(0) += 1;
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

fn read_source(dir: &Path, out: &mut Source) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            read_source(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            let file = syn::parse_file(&fs::read_to_string(&path)?).map_err(|e| format!("{}: {e}", path.display()))?;
            out.visit_file(&file);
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
    fs::copy(krate.join("Cargo.toml"), to.join("Cargo.toml"))?;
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

/// Some routines are reached only by address (vectors, pointers in SGI's data), so the link must be told of them.
fn keep_list(krate: &str, hand: &[String], pointed: &BTreeSet<String>) -> String {
    let mut declare = "";
    let names: BTreeSet<&String> = hand.iter().chain(pointed).filter(|n| *n != "exception_entry").collect();
    let mut kept: Vec<String> = names.iter().map(|n| format!("{krate}::routines::{n}")).collect();
    // what the vectors jump to; it is the runtime's, and calls the hand-written handler
    if hand.iter().any(|n| n == "recomp_exception") || pointed.contains("exception_entry") {
        declare = "extern \"C\" {\n    fn exception_entry();\n}\n";
        kept.push("exception_entry".into());
    }
    let entries: String = kept.iter().map(|k| format!("    Address({k} as *const ()),\n")).collect();
    format!(
        "{declare}#[repr(transparent)]\nstruct Address(*const ());\nunsafe impl Sync for Address {{}}\n\
         #[used]\n#[link_section = \".recomp_keep\"]\nstatic KEEP: [Address; {}] = [\n{entries}];\n",
        kept.len()
    )
}

fn run(cmd: &mut Command) -> Result<Vec<u8>, Box<dyn Error>> {
    let out = cmd.stderr(Stdio::inherit()).output()?;
    if !out.status.success() {
        return Err(format!("{:?}: {}", cmd.get_program(), out.status).into());
    }
    Ok(out.stdout)
}

/// Builds the crate and what it depends on; returns every rlib.
fn build(
    krate: &Path,
    package: &str,
    hand: &[String],
    pointed: &BTreeSet<String>,
    target: &Path,
    out: &Path,
) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let image = out.join("image");
    fs::create_dir_all(image.join("src"))?;
    fs::write(
        image.join("Cargo.toml"),
        format!(
            "[package]\nname = \"recomp-image\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
             [dependencies]\n{package} = {{ path = {krate:?} }}\n\n[workspace]\n\n\
             [profile.release]\npanic = \"abort\"\nopt-level = \"s\"\ncodegen-units = 1\n"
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
    let messages = run(Command::new("cargo")
        .args(["build", "--release", "--message-format=json-render-diagnostics", "--target"])
        .arg(target)
        .args(["-Zbuild-std=core,compiler_builtins", "-Zjson-target-spec"])
        .current_dir(&image)
        .env("CARGO_TARGET_DIR", out.join("target")))?;
    let mut rlibs = Vec::new();
    for line in String::from_utf8_lossy(&messages).lines() {
        let Ok(m) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        for f in m["filenames"].as_array().into_iter().flatten().filter_map(|f| f.as_str()) {
            if f.ends_with(".rlib") {
                rlibs.push(PathBuf::from(f));
            }
        }
    }
    Ok(rlibs)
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
    /// The first page above SGI's zero-initialised data.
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
         .rodata : {{ KEEP(*(.recomp_keep)) *(.rodata .rodata.*) }} > low\n\
         .data : {{ {data} }} > low\n\
         .high : {{ recomp_high_start = .; {code} KEEP(*(.recomp_keep)) *(.rodata .rodata.*) {data} . = ALIGN(16); recomp_high_end = .; }} > high\n\
         .bss ALIGN(16) (NOLOAD) : {{ *(.bss .bss.* .sbss .sbss.* COMMON) }} > high\n\
         /DISCARD/ : {{ *(.reginfo .MIPS.abiflags .pdr .gnu.attributes .mdebug.* .comment .eh_frame) }}\n\
         }}\n\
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

/// Everything of ours from the load address in one run, to be measured: no image comes of it.
fn flat_script(load: u64, data_end: u64, symbols: &[(String, u64)]) -> String {
    let defined: String = symbols.iter().map(|(n, a)| format!("{n} = {a:#x};\n")).collect();
    format!(
        "SECTIONS {{\n\
         . = {load:#x};\n\
         .text : {{ *(.text .text.*) }}\n\
         .rodata : {{ KEEP(*(.recomp_keep)) *(.rodata .rodata.*) }}\n\
         .data : {{ *(.data .data.* .got .got.* .sdata .sdata.*) }}\n\
         .bss ALIGN(16) (NOLOAD) : {{ *(.bss .bss.* .sbss .sbss.* COMMON) }}\n\
         /DISCARD/ : {{ *(.reginfo .MIPS.abiflags .MIPS.options .pdr .gnu.attributes .mdebug.* .comment .eh_frame) }}\n\
         }}\n\
         recomp_image_end = {data_end:#x};\n\
         recomp_high_start = {data_end:#x};\n\
         recomp_high_end = {data_end:#x};\n\
         {defined}"
    )
}

/// Prints what each kind of section takes, against the bytes SGI's routines had.
fn report_sizes(elf: &[u8], load: u64, code_end: u64) -> Result<(), Box<dyn Error>> {
    let obj = object::File::parse(elf)?;
    let size = |name: &str| obj.section_by_name(name).map_or(0, |s| s.size());
    let (text, rodata, data, bss) = (size(".text"), size(".rodata"), size(".data"), size(".bss"));
    println!("linked: text {text:#x}, read-only data {rodata:#x}, data {data:#x}, .bss {bss:#x} bytes");
    let (space, ours) = (code_end - load, text + rodata + data);
    let fit = match ours.checked_sub(space) {
        Some(over) if over > 0 => format!("{over:#x} bytes over"),
        _ => format!("{:#x} bytes free", space - ours),
    };
    println!("code space: {space:#x} bytes at {load:#010x}; ours {ours:#x}, {fit}");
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
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let krate = krate.canonicalize()?;
    let target = target.canonicalize()?;
    let out = crate::scratch_dir(out)?;
    if options.measure && options.trap_missing {
        return Err("--measure writes no image, so there is nothing for --trap-missing to mark".into());
    }
    let mark = if options.trap_missing { "-with-traps" } else { "" };
    for stale in ["firmware", "prom", "firmware-with-traps", "prom-with-traps"] {
        let _ = fs::remove_file(out.join(format!("{stale}.elf")));
        let _ = fs::remove_file(out.join(format!("{stale}.bin")));
    }
    for stale in ["unswapped.tsv", "traps.tsv"] {
        let _ = fs::remove_file(out.join(stale));
    }
    let kind = image_of(&krate)?;
    // the O2 packs what it links; no other image has a packer
    let prom = match kind.layout {
        Layout::O2 => Some(prom.ok_or("the O2 image needs PROM.json")?),
        Layout::Origin if options.measure => None,
        Layout::Origin => return Err(format!("no image writer for {} yet; use --measure", kind.name).into()),
    };
    let mut facts = Facts::read(&options.facts, &options.segment, kind)?;
    let load = match kind.layout {
        Layout::O2 => load_address(&fs::read_to_string(root.join("ip32/prom/firmware-modules.json"))?)?,
        Layout::Origin => facts.load.ok_or("facts: no load address")?,
    };
    let low_end = facts.data[0].0;
    let data_end = facts.data.iter().map(|(a, b)| a + b.len() as u64).max().unwrap_or(low_end);
    let memory = Memory { load, low_end, high: facts.bss_end.next_multiple_of(0x1000), data_end };
    let size: usize = facts.data.iter().map(|d| d.1.len()).sum();
    println!(
        "SGI data: {size:#x} bytes at {low_end:#010x}..{data_end:#010x}, {:#x} of them in no data row (copied: their region is data)",
        size - facts.named
    );

    let code = load..low_end;
    let linked_crate = out.join("firmware-crate");
    firmware_only(&krate, &code, kind.segment, &linked_crate)?;
    let krate = linked_crate;
    let mask = match kind.layout {
        Layout::O2 => u64::from(u32::MAX),
        Layout::Origin => u64::MAX,
    };
    let mut source = Source { mask, ..Source::default() };
    read_source(&krate.join("src"), &mut source)?;
    let aliased = |v: u64| kind.alias.is_some_and(|a| v.checked_sub(a).is_some_and(|off| off < low_end - load));
    let into_code: Vec<(&u64, &usize)> = source.constants.iter().filter(|(v, _)| code.contains(v) || aliased(**v)).collect();
    let cached = into_code.iter().filter(|(v, _)| code.contains(v)).count();
    println!("constants into SGI's code: {cached} cached, {} uncached", into_code.len() - cached);
    for (value, files) in &into_code {
        println!("sgi-code\t{value:#010x}\t{files}");
    }

    let names = names(&krate)?;
    let sgi_names: BTreeMap<u64, &str> = facts.routines.iter().map(|(a, n)| (*a, n.as_str())).collect();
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
                let name = sgi_names.get(&p.target).filter(|_| p.at_start);
                let name = name.map_or_else(|| format!("fn_{:08x}", p.target), |n| n.to_string());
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
    for p in unsure {
        println!("unsure\t{:#010x}\t{:#010x}\t{}", p.at, p.target, p.why);
    }
    if let Some(at) = facts.entry.filter(|a| kind.layout == Layout::Origin && !names.contains_key(a)) {
        println!("entry: no routine at {at:#010x}");
    }
    let mut pointed: BTreeSet<String> = rewrite.iter().map(|(_, n)| n.clone()).collect();
    // with callers missing, what only they reach would be discarded and the layout would read small
    if options.measure {
        pointed.extend(names.range(code.clone()).map(|(_, n)| n.clone()));
    }

    let (translated, hand) = routines(&krate)?;
    let package = kind.krate();
    let rlibs = build(&krate, &package, &hand, &pointed, &target, &out)?;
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
    missing.extend(source.declared.keys().cloned());
    missing.retain(|n| !crate::PROVIDED.contains(&n.as_str()));
    // SGI's data is where SGI had it, so its address is all a routine needs
    let sgi = low_end..facts.bss_end;
    let mut symbols: Vec<(String, u64)> = Vec::new();
    // SGI's data through its uncached alias; the reset-vector window names only code
    let uncached = |a: u64| kind.layout == Layout::O2 && sgi.contains(&a.wrapping_sub(UNCACHED));
    missing.retain(|n| {
        let at = data_address(n).filter(|a| sgi.contains(a) || uncached(*a));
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

    let ld = out.join("link.ld");
    let text = match (kind.layout, entry) {
        (Layout::O2, Some(entry)) => script(&memory, entry, &symbols, &traps),
        _ => flat_script(load, data_end, &symbols),
    };
    fs::write(&ld, text)?;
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
        let r = order::swap(&mut facts)?;
        fs::write(out.join("unswapped.tsv"), &r.unswapped)?;
        println!(
            "little-endian data: {} bytes swapped, {} single bytes, {} string, {} ambiguous, {} unnamed \
             (the last two keep SGI's order: unswapped.tsv)",
            r.swapped, r.bytes, r.string, r.ambiguous, r.unnamed
        );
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
        if target != Some(old & !uncached) {
            return Err(format!("the word at {at:#010x} is {old:#010x}, not the pointer the facts give").into());
        }
        let new = new | (old & uncached);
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
        report_sizes(&bytes, load, low_end)?;
        fs::remove_file(&elf)?;
        println!("measured: no image written");
        return Ok(());
    };
    let image = image(&bytes, &memory)?;
    let high = memory.high;
    println!("code, read-only data and data at {load:#010x}: {:#x} of {:#x} bytes", image.low.len(), low_end - load);
    println!("code and data at {high:#010x}: {:#x} bytes, .bss {:#x}, of {:#x}", image.high.len(), image.bss, PERMANENT_END - high);

    let seg = compose(&image, &facts, &memory)?;
    let bin = out.join(format!("firmware{mark}.bin"));
    fs::write(&bin, &seg)?;
    let mut replace = OsString::from("firmware=");
    replace.push(&bin);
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
    let over = image.end.saturating_sub(PERMANENT_END);
    if options.measure {
        fs::remove_file(&elf)?;
        fs::remove_file(&bin)?;
        flash?;
        println!("memory: {over:#x} bytes past {PERMANENT_END:#010x}");
        println!("measured: no image written");
        return Ok(());
    }
    if over > 0 {
        fs::remove_file(&elf)?;
        fs::remove_file(&bin)?;
        return Err(format!("does not fit: {over:#x} bytes past {PERMANENT_END:#010x}; no image written").into());
    }
    flash?;
    print!("{}", String::from_utf8_lossy(&pack(&out.join(format!("prom{mark}.bin")), &[])?));
    if options.trap_missing {
        let list: String = traps
            .iter()
            .enumerate()
            .map(|(i, n)| format!("{i}\t{:#x}\t{n}\n", linked.get(n.as_str()).copied().unwrap_or(0)))
            .collect();
        fs::write(out.join("traps.tsv"), list)?;
        println!("NOT BOOTABLE: {} missing routines trap ({} lists them); for finding the next blocker only", traps.len(), out.join("traps.tsv").display());
    }
    Ok(())
}
