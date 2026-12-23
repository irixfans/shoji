//! Translated units (`r_<addr>.rs`, one routine each) into one crate, so rustc checks callers against callees.

pub mod checks;
pub mod facts;
pub mod images;
pub mod link;
mod order;

use images::Image;
use quote::ToTokens;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use syn::spanned::Spanned;
use syn::visit_mut::{self, VisitMut};

/// Symbols the link step's script defines, so no routine has to.
const PROVIDED: &[&str] = &["recomp_image_end", "recomp_high_start", "recomp_high_end"];

// stable in the pinned toolchain, where asking for them is a warning
const STABLE: &[&str] = &["c_variadic", "label_break_value", "raw_ref_op"];

/// A declaration that does not match the definition it now resolves to.
#[derive(Debug)]
pub struct Signature {
    pub caller: u64,
    pub callee: String,
    pub declared: String,
    pub defined: String,
}

#[derive(Default, Debug)]
pub struct Report {
    pub included: usize,
    /// Name, number of callers, why it is not in the crate.
    pub missing: Vec<(String, usize, String)>,
    pub signatures: Vec<Signature>,
    /// Aliases with more than one definition; each stays in its own units.
    pub types: Vec<(String, Vec<String>)>,
    pub skipped: Vec<(u64, String)>,
}

impl Report {
    pub fn text(&self) -> String {
        let mut s = format!("included\t{}\n", self.included);
        for (name, callers, why) in &self.missing {
            s += &format!("missing\t{name}\t{callers}\t{why}\n");
        }
        for d in &self.signatures {
            s += &format!("signature\t0x{:08x}\t{}\tdeclared {}\tdefined {}\n", d.caller, d.callee, d.declared, d.defined);
        }
        for (name, defs) in &self.types {
            s += &format!("type\t{name}\t{}\n", defs.join("\t"));
        }
        for (addr, why) in &self.skipped {
            s += &format!("skipped\t0x{addr:08x}\t{why}\n");
        }
        s
    }
}

struct Unit {
    /// Written by hand, from `recomp/hand`.
    hand: bool,
    addr: u64,
    text: String,
    file: syn::File,
    name: String,
    aliases: BTreeMap<String, syn::ItemType>,
}

impl Unit {
    fn parse(addr: u64, text: String) -> Result<Unit, String> {
        let file = syn::parse_file(&text).map_err(|e| format!("does not parse: {e}"))?;
        let mut names = file.items.iter().filter_map(|i| match i {
            syn::Item::Fn(f) => Some(f.sig.ident.to_string()),
            _ => None,
        });
        let (Some(name), None) = (names.next(), names.next()) else {
            return Err("not exactly one function".into());
        };
        let aliases = file.items.iter().filter_map(|i| match i {
            syn::Item::Type(t) => Some((t.ident.to_string(), t.clone())),
            _ => None,
        });
        let aliases = aliases.collect();
        Ok(Unit { hand: false, addr, text, file, name, aliases })
    }

    /// A hand-written unit: one function, or one `pub use` of a runtime routine.
    fn parse_hand(addr: u64, text: String) -> Result<Unit, String> {
        let file = syn::parse_file(&text).map_err(|e| format!("does not parse: {e}"))?;
        if let [syn::Item::Use(u)] = file.items.as_slice() {
            let mut tree = &u.tree;
            while let syn::UseTree::Path(p) = tree {
                tree = &p.tree;
            }
            let syn::UseTree::Name(n) = tree else {
                return Err("not one runtime routine".into());
            };
            let name = n.ident.to_string();
            return Ok(Unit { hand: true, addr, text, file, name, aliases: BTreeMap::new() });
        }
        Ok(Unit { hand: true, ..Unit::parse(addr, text)? })
    }

    fn module_dir(&self) -> String {
        match self.hand {
            true => "hand".into(),
            false => format!("g_{:04x}", self.addr >> 16),
        }
    }

    /// The signature with this unit's aliases expanded and parameter names dropped.
    fn signature(&self, sig: &syn::Signature) -> String {
        let mut expand = Expand(&self.aliases, 0);
        let mut args = Vec::new();
        for a in &sig.inputs {
            if let syn::FnArg::Typed(a) = a {
                args.push(expand.text(&a.ty));
            }
        }
        if sig.variadic.is_some() {
            args.push("...".into());
        }
        let ret = match &sig.output {
            syn::ReturnType::Default => "()".into(),
            syn::ReturnType::Type(_, t) => expand.text(t),
        };
        format!("({}) -> {ret}", args.join(", "))
    }

    /// None for a runtime routine, whose signature is the runtime's.
    fn definition(&self) -> Option<String> {
        self.file.items.iter().find_map(|i| match i {
            syn::Item::Fn(f) => Some(self.signature(&f.sig)),
            _ => None,
        })
    }
}

struct Expand<'a>(&'a BTreeMap<String, syn::ItemType>, usize);

impl Expand<'_> {
    fn text(&mut self, ty: &syn::Type) -> String {
        let mut ty = ty.clone();
        self.visit_type_mut(&mut ty);
        ty.to_token_stream().to_string()
    }
}

impl VisitMut for Expand<'_> {
    fn visit_type_mut(&mut self, ty: &mut syn::Type) {
        if let syn::Type::Path(p) = ty {
            if let Some(a) = p.path.get_ident().and_then(|i| self.0.get(&i.to_string())) {
                // bounded, so a self-referential alias cannot recurse for ever
                if self.1 < 16 {
                    self.1 += 1;
                    *ty = (*a.ty).clone();
                    self.visit_type_mut(ty);
                    self.1 -= 1;
                    return;
                }
            }
        }
        visit_mut::visit_type_mut(self, ty);
    }
}

/// The unit's module: its text less what the crate now provides.
fn module(u: &Unit, set: &BTreeMap<String, &Unit>, shared: &BTreeMap<String, String>) -> String {
    let mut cut: Vec<Range<usize>> = u.file.attrs.iter().map(|a| a.span().byte_range()).collect();
    let mut uses = BTreeSet::new();
    let mut types = BTreeSet::new();
    for item in &u.file.items {
        match item {
            syn::Item::Type(t) if shared.contains_key(&t.ident.to_string()) => {
                types.insert(t.ident.to_string());
                cut.push(t.span().byte_range());
            }
            syn::Item::ForeignMod(block) => {
                let mut gone = Vec::new();
                for f in &block.items {
                    if let syn::ForeignItem::Fn(f) = f {
                        let name = f.sig.ident.to_string();
                        if set.contains_key(&name) {
                            if name != u.name {
                                uses.insert(name);
                            }
                            gone.push(f.span().byte_range());
                        }
                    }
                }
                if gone.len() == block.items.len() {
                    cut.push(block.span().byte_range());
                } else {
                    cut.append(&mut gone);
                }
            }
            _ => {}
        }
    }
    let mut out = String::new();
    for name in uses {
        out += &format!("use crate::routines::{name};\n");
    }
    if !types.is_empty() {
        out += &format!("use crate::types::{{{}}};\n", Vec::from_iter(types).join(", "));
    }
    cut.sort_by_key(|r| r.start);
    let mut at = 0;
    for r in cut {
        out += &u.text[at..r.start];
        at = r.end;
    }
    out += &u.text[at..];
    out
}

/// Crate features the units ask for; they are only legal at the crate root.
fn features(u: &Unit, out: &mut BTreeSet<String>) {
    for a in &u.file.attrs {
        if let syn::Meta::List(l) = &a.meta {
            if l.path.is_ident("feature") {
                out.extend(l.tokens.to_string().split(',').map(|f| f.trim().to_string()));
            }
        }
    }
}

/// The reviewed list, `routines.tsv`: address, name and reason, one routine a line.
fn hand_written(dir: &Path) -> Result<Vec<Unit>, Box<dyn Error>> {
    let list = fs::read_to_string(dir.join("routines.tsv"))?;
    let mut units = Vec::new();
    for line in list.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut fields = line.split('\t');
        let (Some(addr), Some(name), Some(_why)) = (fields.next(), fields.next(), fields.next()) else {
            return Err(format!("routines.tsv: not address, name and reason: {line}").into());
        };
        let addr = u64::from_str_radix(addr.trim_start_matches("0x"), 16)?;
        let file = format!("r_{addr:08x}.rs");
        let unit = Unit::parse_hand(addr, fs::read_to_string(dir.join(&file))?).map_err(|e| format!("{file}: {e}"))?;
        // the runtime's exception entry calls its handler by this name, so the list and the file must agree
        if unit.name != name {
            return Err(format!("{file}: defines {}, the list says {name}", unit.name).into());
        }
        units.push(unit);
    }
    Ok(units)
}

/// Creates and resolves an output directory, refusing one in a checkout: what goes there is decompiled SGI code.
fn scratch_dir(out: &Path) -> Result<PathBuf, Box<dyn Error>> {
    fs::create_dir_all(out)?;
    let out = out.canonicalize()?;
    if let Some(repo) = out.ancestors().find(|d| d.join(".git").exists()) {
        return Err(format!("{}: inside the git checkout {}", out.display(), repo.display()).into());
    }
    Ok(out)
}

/// `results` is the checker's JSON; `hand` is the directory of hand-written routines, each taken over any unit for
/// its address; `registers` is the file the rewrite rules' generator wrote; `skip` holds routines to leave out because
/// they do not compile.
pub fn generate(
    units: &Path,
    results: &str,
    out: &Path,
    rt: &Path,
    hand: Option<&Path>,
    registers: Option<&Path>,
    skip: &BTreeSet<u64>,
) -> Result<Report, Box<dyn Error>> {
    generate_for(&images::O2, units, results, out, rt, hand, registers, skip)
}

/// `generate` for any PROM's crate.
#[allow(clippy::too_many_arguments)]
pub fn generate_for(
    image: &Image,
    units: &Path,
    results: &str,
    out: &Path,
    rt: &Path,
    hand: Option<&Path>,
    registers: Option<&Path>,
    skip: &BTreeSet<u64>,
) -> Result<Report, Box<dyn Error>> {
    let out = scratch_dir(out)?;
    let manifest = out.join("Cargo.toml");
    let name = format!("name = \"{}\"", image.krate());
    let ours = fs::read_to_string(&manifest).is_ok_and(|m| m.contains(&name));
    if !ours && (manifest.exists() || out.join("src").exists()) {
        return Err(format!("{}: holds something this tool did not write", out.display()).into());
    }

    let results: BTreeMap<String, serde_json::Value> = serde_json::from_str(results)?;
    let mut report = Report::default();
    let hand = hand.map(hand_written).transpose()?.unwrap_or_default();
    let by_hand: BTreeSet<u64> = hand.iter().map(|u| u.addr).collect();
    let mut good = Vec::new();
    // why each routine that is not in the crate is not, by name
    let mut absent = BTreeMap::new();
    // what the translator calls each routine that a hand-written one replaces
    let mut replaced = BTreeMap::new();
    for (key, value) in &results {
        let addr = u64::from_str_radix(key.trim_start_matches("0x"), 16)?;
        if by_hand.contains(&addr) {
            let text = fs::read_to_string(units.join(format!("r_{addr:08x}.rs")));
            if let Some(u) = text.ok().and_then(|text| Unit::parse(addr, text).ok()) {
                replaced.insert(addr, u.name);
            }
            continue;
        }
        let status = value["status"].as_str().ok_or_else(|| format!("{key}: no status"))?;
        let passed = matches!(status, "pass" | "passrecorded");
        let unit = fs::read_to_string(units.join(format!("r_{addr:08x}.rs")))
            .map_err(|e| format!("no unit: {e}"))
            .and_then(|text| Unit::parse(addr, text));
        match unit {
            Ok(u) if passed && !skip.contains(&addr) => good.push(u),
            Ok(u) => {
                let why = if passed { "does not compile" } else { status };
                absent.insert(u.name, why.to_string());
            }
            Err(why) if passed => report.skipped.push((addr, why)),
            Err(_) => {}
        }
    }

    let mut count = BTreeMap::new();
    for u in good.iter().chain(&hand) {
        *count.entry(u.name.clone()).or_insert(0) += 1;
    }
    good.retain(|u| {
        let unique = count[&u.name] == 1;
        if !unique {
            report.skipped.push((u.addr, format!("name {} is used by {} routines", u.name, count[&u.name])));
            absent.insert(u.name.clone(), "ambiguous name".into());
        }
        unique
    });
    good.extend(hand);
    report.included = good.len();
    let mut set: BTreeMap<String, &Unit> = good.iter().map(|u| (u.name.clone(), u)).collect();
    // translated callers know a hand-written routine by its address or by the translator's name for it
    let unnamed: BTreeMap<String, &Unit> = good
        .iter()
        .filter(|u| u.hand)
        .flat_map(|u| [Some(format!("fn_{:08x}", u.addr)), replaced.get(&u.addr).cloned()].into_iter().flatten().map(move |n| (n, u)))
        .filter(|(n, _)| !set.contains_key(n))
        .collect();
    set.extend(unnamed.iter().map(|(n, u)| (n.clone(), *u)));

    let mut defs: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for u in &good {
        for (name, t) in &u.aliases {
            let text = u.text[t.span().byte_range()].to_string();
            defs.entry(name.clone()).or_default().insert(t.ty.to_token_stream().to_string(), text);
        }
    }
    let mut shared = BTreeMap::new();
    for (name, d) in defs {
        if d.len() == 1 {
            shared.insert(name, d.into_values().next().unwrap_or_default());
        } else {
            report.types.push((name, d.into_keys().collect()));
        }
    }

    let mut missing: BTreeMap<String, usize> = BTreeMap::new();
    for u in &good {
        for item in &u.file.items {
            let syn::Item::ForeignMod(block) = item else { continue };
            for f in &block.items {
                let name = match f {
                    syn::ForeignItem::Fn(f) => f.sig.ident.to_string(),
                    syn::ForeignItem::Static(s) => s.ident.to_string(),
                    _ => continue,
                };
                match (f, set.get(&name)) {
                    (syn::ForeignItem::Fn(f), Some(callee)) => {
                        let declared = u.signature(&f.sig);
                        if let Some(defined) = callee.definition().filter(|d| *d != declared) {
                            report.signatures.push(Signature { caller: u.addr, callee: name, declared, defined });
                        }
                    }
                    _ if PROVIDED.contains(&name.as_str()) => {}
                    _ => *missing.entry(name).or_insert(0) += 1,
                }
            }
        }
    }
    report.missing = missing
        .into_iter()
        .map(|(name, n)| {
            let why = absent.get(&name).cloned().unwrap_or_else(|| "no unit".into());
            (name, n, why)
        })
        .collect();
    report.missing.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let src = out.join("src");
    if src.exists() {
        fs::remove_dir_all(&src)?;
    }
    fs::create_dir_all(&src)?;
    fs::write(
        &manifest,
        format!(
            "[package]\n{name}\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
             [dependencies]\nrecomp-rt = {{ path = {:?} }}\n\n[workspace]\n\n\
             [profile.release]\npanic = \"abort\"\nopt-level = 2\ncodegen-units = 1\n",
            rt.canonicalize()?
        ),
    )?;

    let mut groups: BTreeMap<String, Vec<&Unit>> = BTreeMap::new();
    let mut wanted = BTreeSet::new();
    for u in &good {
        groups.entry(u.module_dir()).or_default().push(u);
        features(u, &mut wanted);
    }
    // without no_builtins the compiler turns SGI's printf into puts and putchar
    let mut lib = String::from("#![no_std]\n#![no_builtins]\n");
    // c2rust still asks for features that have since become stable
    wanted.retain(|f| !STABLE.contains(&f.as_str()));
    if !wanted.is_empty() {
        lib += &format!("#![feature({})]\n", Vec::from_iter(wanted).join(", "));
    }
    // names keep the case the facts and C gave them; everything else is for the checks to count
    lib += "#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals)]\n\n\
            pub mod routines;\npub mod types;\n";
    let mut routines = String::new();
    for (group, members) in groups {
        lib += &format!("pub mod {group};\n");
        fs::create_dir_all(src.join(&group))?;
        let mut mods = String::new();
        for u in members {
            let m = format!("r_{:08x}", u.addr);
            mods += &format!("pub mod {m};\n");
            routines += &format!("pub use crate::{group}::{m}::{};\n", u.name);
            for (alias, _) in unnamed.iter().filter(|(_, a)| a.addr == u.addr) {
                routines += &format!("pub use crate::{group}::{m}::{} as {alias};\n", u.name);
            }
            fs::write(src.join(&group).join(format!("{m}.rs")), module(u, &set, &shared))?;
        }
        fs::write(src.join(format!("{group}.rs")), mods)?;
    }
    if let Some(registers) = registers {
        let text = fs::read_to_string(registers).map_err(|e| format!("{}: {e}", registers.display()))?;
        fs::write(src.join("registers.rs"), text)?;
        lib += "pub mod registers;\n";
    }
    fs::write(src.join("lib.rs"), lib)?;
    fs::write(src.join("routines.rs"), routines)?;
    fs::write(src.join("types.rs"), shared.into_values().map(|t| t + "\n").collect::<String>())?;
    fs::write(out.join("report.tsv"), report.text())?;
    Ok(report)
}
