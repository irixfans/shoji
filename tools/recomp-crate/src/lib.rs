//! Translated units (`r_<addr>.rs`, one routine each) into one crate, so rustc checks callers against callees.

pub mod checks;
pub mod data;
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
const PROVIDED: &[&str] = &["recomp_image_end", "recomp_high_start", "recomp_high_end", "recomp_bss_start", "recomp_bss_end",
    "recomp_spill_load", "recomp_spill_start", "recomp_spill_end",
    "recomp_spill_then"];

// the symbols the compiler's library owns, with how many arguments C's take; each returns a value
const RUNTIME: &[(&str, usize)] = &[("bcmp", 3), ("memcmp", 3), ("memcpy", 3), ("memmove", 3), ("memset", 3), ("strlen", 1)];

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
    /// The other addresses a hand-written routine serves.
    copies: Vec<u64>,
    text: String,
    file: syn::File,
    name: String,
    aliases: BTreeMap<String, syn::ItemType>,
}

impl Unit {
    fn parse(addr: u64, text: String) -> Result<Unit, String> {
        let file = syn::parse_file(&text).map_err(|e| format!("does not parse: {e}"))?;
        // private functions are the unit's own helpers, inline strncpy and the like
        let mut names = file.items.iter().filter_map(|i| match i {
            syn::Item::Fn(f) if matches!(f.vis, syn::Visibility::Public(_)) => Some(f.sig.ident.to_string()),
            _ => None,
        });
        let (Some(name), None) = (names.next(), names.next()) else {
            return Err("not exactly one public function".into());
        };
        let aliases = file.items.iter().filter_map(|i| match i {
            syn::Item::Type(t) => Some((t.ident.to_string(), t.clone())),
            _ => None,
        });
        let aliases = aliases.collect();
        Ok(Unit { hand: false, addr, copies: Vec::new(), text, file, name, aliases })
    }

    fn declares(&self, name: &str) -> bool {
        self.file.items.iter().any(|i| match i {
            syn::Item::ForeignMod(b) => b.items.iter().any(|f| matches!(f, syn::ForeignItem::Fn(f) if f.sig.ident == name)),
            _ => false,
        })
    }

    fn addresses(&self) -> impl Iterator<Item = u64> + '_ {
        std::iter::once(self.addr).chain(self.copies.iter().copied())
    }

    /// rustc denies a runtime symbol's name on a routine that does not take and return as much, so it gets `sgi_`
    /// before it; the old name, for callers, when it did.
    fn leave_runtime_symbol(&mut self) -> Result<Option<String>, String> {
        let ours = self.file.items.iter().find_map(|i| match i {
            syn::Item::Fn(f) if f.sig.ident == self.name.as_str() => Some(&f.sig),
            _ => None,
        });
        let c = RUNTIME.iter().find(|(n, _)| *n == self.name);
        let (Some(sig), Some(&(_, args))) = (ours, c) else { return Ok(None) };
        if sig.inputs.len() == args && sig.variadic.is_none() && !matches!(sig.output, syn::ReturnType::Default) {
            return Ok(None);
        }
        let name = format!("sgi_{}", self.name);
        let mut text = self.text.clone();
        text.replace_range(sig.ident.span().byte_range(), &name);
        let old = std::mem::replace(&mut self.name, name);
        self.file = syn::parse_file(&text).map_err(|e| format!("does not parse: {e}"))?;
        self.text = text;
        Ok(Some(old))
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
            return Ok(Unit { hand: true, addr, copies: Vec::new(), text, file, name, aliases: BTreeMap::new() });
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
        let (args, ret) = self.types(sig);
        format!("({}) -> {ret}", args.join(", "))
    }

    /// Whether a call by the declaration `sig` is the call the definition `defined` takes. rustc checks what it must
    /// of the rest: a result or argument used as the other type does not compile.
    fn calls(&self, sig: &syn::Signature, callee: &Unit, defined: &syn::Signature) -> bool {
        let ((args, ret), (their_args, their_ret)) = (self.types(sig), callee.types(defined));
        // taken for its address only: a call would not compile
        if args.is_empty() && ret == "()" {
            return true;
        }
        // one register either way, and a writable pointer is taken where a read-only one is
        let register = |t: &str| {
            let t = t.replace(":: core", "core").replace("core :: ffi :: c_uint", "u32").replace("core :: ffi :: c_int", "i32");
            match t.as_str() {
                "u8" | "u16" | "u32" | "u64" => t.replacen('u', "i", 1),
                _ => t,
            }
        };
        args.len() == their_args.len()
            && args.iter().zip(&their_args).all(|(a, b)| register(a) == register(b).replacen("* const", "* mut", usize::from(a.starts_with("* mut"))))
            && (ret == "()" || register(&ret) == register(&their_ret))
    }

    fn types(&self, sig: &syn::Signature) -> (Vec<String>, String) {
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
        (args, ret)
    }

    fn variadic(&self) -> bool {
        self.definition().is_none_or(|d| d.contains("...) ->"))
    }

    /// None for a runtime routine, whose signature is the runtime's.
    fn definition(&self) -> Option<String> {
        self.definition_item().map(|sig| self.signature(sig))
    }

    fn definition_item(&self) -> Option<&syn::Signature> {
        self.file.items.iter().find_map(|i| match i {
            syn::Item::Fn(f) if f.sig.ident == self.name.as_str() => Some(&f.sig),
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

/// `hooks.tsv`: a caller, a routine it calls that takes and returns nothing, and the hand-written module to run after
/// each such call on a little-endian CPU, with its reason.
struct Hook {
    caller: u64,
    callee: u64,
    module: String,
}

fn hooks(dir: &Path) -> Result<Vec<Hook>, Box<dyn Error>> {
    let list = match fs::read_to_string(dir.join("hooks.tsv")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        list => list?,
    };
    let lines = list.lines().filter(|l| !l.is_empty() && !l.starts_with('#'));
    let hex = |s: &str| u64::from_str_radix(s.trim_start_matches("0x"), 16);
    lines
        .map(|l| match l.split('\t').collect::<Vec<_>>()[..] {
            [caller, callee, module, _why] => Ok(Hook { caller: hex(caller)?, callee: hex(callee)?, module: module.to_string() }),
            _ => Err(format!("hooks.tsv: not caller, callee, module and reason: {l}").into()),
        })
        .collect()
}

/// The accesses of a routine that may reach a device, to be made by the runtime: the O2's registers are big-endian
/// whichever way the CPU runs.
struct Bus(Vec<(Range<usize>, &'static str)>);

impl<'a> syn::visit::Visit<'a> for Bus {
    fn visit_expr_call(&mut self, call: &'a syn::ExprCall) {
        if let (syn::Expr::Path(f), Some(at)) = (&*call.func, call.args.first()) {
            let last = f.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
            let to = match last.as_str() {
                "read_volatile" => Some("recomp_rt::bus_read"),
                "write_volatile" => Some("recomp_rt::bus_write"),
                "load64" => Some("recomp_rt::bus_load64"),
                "store64" => Some("recomp_rt::bus_store64"),
                _ => None,
            };
            if let (Some(to), false, Some(s)) = (to, in_ram(at), f.path.segments.last()) {
                self.0.push((f.path.span().byte_range().start..s.ident.span().byte_range().end, to));
            }
        }
        syn::visit::visit_expr_call(self, call);
    }
}

/// Whether a pointer is made from a static's or a local's own address, so it cannot name a device.
fn in_ram(e: &syn::Expr) -> bool {
    use syn::Expr;
    match e {
        Expr::Paren(e) => in_ram(&e.expr),
        Expr::Group(e) => in_ram(&e.expr),
        Expr::Cast(e) => in_ram(&e.expr),
        Expr::Binary(e) => in_ram(&e.left) || in_ram(&e.right),
        Expr::MethodCall(e) => {
            let m = e.method.to_string();
            matches!(m.as_str(), "offset" | "add" | "sub" | "wrapping_offset" | "wrapping_add" | "wrapping_sub")
                && in_ram(&e.receiver)
        }
        Expr::Macro(m) => {
            let taken = m.mac.path.segments.last().is_some_and(|s| s.ident == "addr_of" || s.ident == "addr_of_mut");
            taken && m.mac.parse_body::<syn::Ident>().is_ok_and(|i| i.to_string().starts_with("g_"))
        }
        Expr::RawAddr(e) => own_place(&e.expr),
        Expr::Reference(e) => own_place(&e.expr),
        _ => false,
    }
}

fn own_place(e: &syn::Expr) -> bool {
    use syn::Expr;
    match e {
        Expr::Path(_) => true,
        Expr::Paren(e) => own_place(&e.expr),
        Expr::Field(e) => own_place(&e.base),
        Expr::Index(e) => own_place(&e.expr),
        Expr::Unary(e) => matches!(e.op, syn::UnOp::Deref(_)) && in_ram(&e.expr),
        _ => false,
    }
}

fn on_the_bus(mut text: String) -> Result<String, syn::Error> {
    let mut bus = Bus(Vec::new());
    syn::visit::Visit::visit_file(&mut bus, &syn::parse_file(&text)?);
    bus.0.sort_by_key(|r| r.0.start);
    for (at, to) in bus.0.into_iter().rev() {
        text.replace_range(at, to);
    }
    Ok(text)
}

/// The unit's module: its text less what the crate now provides. `after` is a callee's name and the hook run after it.
fn module(u: &Unit, set: &BTreeMap<String, &Unit>, shared: &BTreeMap<String, String>, after: &[(&str, &str)]) -> String {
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
                        // a variadic declaration of a routine taking its argument registers by name links by symbol
                        let by_symbol = |c: &&Unit| f.sig.variadic.is_some() && c.name == name && name != u.name && !c.variadic();
                        if set.get(&name).is_some_and(|c| !by_symbol(c)) {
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
        match after.iter().find(|h| h.0 == name) {
            Some((_, hook)) => {
                out += &format!(
                    "#[cfg(not(target_endian = \"little\"))]\nuse crate::routines::{name};\n\
                     #[cfg(target_endian = \"little\")]\nunsafe extern \"C\" fn {name}() {{\n    \
                     crate::routines::{name}();\n    crate::hooks::{hook}::run();\n}}\n"
                )
            }
            None => out += &format!("use crate::routines::{name};\n"),
        }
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

/// The reviewed list, `routines.tsv`: address, name and reason, one routine a line. A later line with the same name is
/// another copy of that routine and has no file.
fn hand_written(dir: &Path) -> Result<Vec<Unit>, Box<dyn Error>> {
    let list = fs::read_to_string(dir.join("routines.tsv"))?;
    let mut units: Vec<Unit> = Vec::new();
    for line in list.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut fields = line.split('\t');
        let (Some(addr), Some(name), Some(_why)) = (fields.next(), fields.next(), fields.next()) else {
            return Err(format!("routines.tsv: not address, name and reason: {line}").into());
        };
        let addr = u64::from_str_radix(addr.trim_start_matches("0x"), 16)?;
        if let Some(u) = units.iter_mut().find(|u| u.name == name) {
            u.copies.push(addr);
            continue;
        }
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

/// `callees.tsv`: address and our name, for translated routines that hand-written ones declare.
fn callees(dir: &Path) -> Result<Vec<(u64, String)>, Box<dyn Error>> {
    let list = match fs::read_to_string(dir.join("callees.tsv")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        list => list?,
    };
    let lines = list.lines().filter(|l| !l.is_empty() && !l.starts_with('#'));
    lines
        .map(|l| {
            let (addr, name) = l.split_once('\t').ok_or_else(|| format!("callees.tsv: not address and name: {l}"))?;
            Ok((u64::from_str_radix(addr.trim_start_matches("0x"), 16)?, name.to_string()))
        })
        .collect()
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
    let callees = hand.map(callees).transpose()?.unwrap_or_default();
    let hooks = hand.map(hooks).transpose()?.unwrap_or_default();
    let hand_dir = hand;
    let hand = hand.map(hand_written).transpose()?.unwrap_or_default();
    let by_hand: BTreeSet<u64> = hand.iter().flat_map(Unit::addresses).collect();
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
        let passed = matches!(status, "pass" | "passrecorded" | "passprefix");
        let unit = fs::read_to_string(units.join(format!("r_{addr:08x}.rs")))
            .map_err(|e| format!("no unit: {e}"))
            .and_then(|text| Unit::parse(addr, text));
        match unit {
            Ok(u) if passed && !skip.contains(&addr) => good.push(u),
            Ok(u) => {
                let why = if passed { "does not compile" } else { status };
                for (_, name) in callees.iter().filter(|c| c.0 == addr) {
                    absent.insert(name.clone(), why.to_string());
                }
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
    let mut renamed = Vec::new();
    for u in &mut good {
        renamed.extend(u.leave_runtime_symbol()?.map(|old| (old, u.addr)));
    }
    good.extend(hand);
    report.included = good.len();
    let mut set: BTreeMap<String, &Unit> = good.iter().map(|u| (u.name.clone(), u)).collect();
    // translated callers know a hand-written routine by its address or by the translator's name for it
    let mut unnamed: BTreeMap<String, &Unit> = good
        .iter()
        // recomp_reset takes the runtime's arguments, so a translated call to SGI's reset routine must not reach it
        .filter(|u| u.hand && u.name != "recomp_reset")
        .flat_map(|u| u.addresses().map(move |addr| (u, addr)))
        .flat_map(|(u, addr)| {
            // units suffix a name with the address when another routine has it too
            let names = [format!("fn_{addr:08x}"), format!("{}_{addr:08x}", u.name)];
            names.into_iter().chain(replaced.get(&addr).cloned()).map(move |n| (n, u))
        })
        .filter(|(n, _)| !set.contains_key(n))
        .collect();
    for (addr, name) in &callees {
        if let Some(u) = good.iter().find(|u| u.addresses().any(|a| a == *addr)) {
            unnamed.insert(format!("{name}_{addr:08x}"), u);
            if u.name != *name {
                unnamed.insert(name.clone(), u);
            }
        }
    }
    for (old, addr) in &renamed {
        unnamed.extend(good.iter().find(|u| u.addr == *addr).map(|u| (old.clone(), u)));
    }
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
                        if let Some(defined) = callee.definition_item().filter(|d| !u.calls(&f.sig, callee, d)) {
                            let (declared, defined) = (u.signature(&f.sig), callee.signature(defined));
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
    // a PROM's entry is assembled only for a crate that lists it
    let listed = |entry: &str| good.iter().any(|u| u.hand && u.name == entry);
    let reset = match image.name {
        _ if !listed("reset_entry") => None,
        "ip24" => Some("ip24-reset"),
        "ip35" => Some("ip35-reset"),
        _ => Some("ip27-reset"),
    };
    let wanted: Vec<String> =
        reset.into_iter().chain(listed("monitor_entry").then_some("monitor-entry")).map(|f| format!("\"{f}\"")).collect();
    let asked = if wanted.is_empty() { String::new() } else { format!(", features = [{}]", wanted.join(", ")) };
    fs::write(
        &manifest,
        format!(
            "[package]\n{name}\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
             [dependencies]\nrecomp-rt = {{ path = {:?}{asked} }}\n\n[workspace]\n\n\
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
    let mut hooked = BTreeSet::new();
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
            let mut after = Vec::new();
            for h in hooks.iter().filter(|h| h.caller == u.addr) {
                let called = good.iter().find(|c| c.addr == h.callee).map(|c| c.name.as_str());
                let declared = |name: &str| u.declares(name);
                match called.filter(|n| declared(n)) {
                    Some(name) => after.push((name, h.module.as_str())),
                    None => return Err(format!("hooks.tsv: {:#010x} does not call a routine at {:#010x}", h.caller, h.callee).into()),
                }
                hooked.insert(h.module.clone());
            }
            let mut text = module(u, &set, &shared, &after);
            if image.name == "o2" && !u.hand {
                text = on_the_bus(text).map_err(|e| format!("{m}: {e}"))?;
            }
            fs::write(src.join(&group).join(format!("{m}.rs")), text)?;
        }
        fs::write(src.join(format!("{group}.rs")), mods)?;
    }
    if let Some(dir) = hand_dir.filter(|_| !hooked.is_empty()) {
        fs::create_dir_all(src.join("hooks"))?;
        let mut mods = String::new();
        for name in &hooked {
            mods += &format!("pub mod {name};\n");
            fs::copy(dir.join(format!("{name}.rs")), src.join("hooks").join(format!("{name}.rs")))?;
        }
        fs::write(src.join("hooks.rs"), mods)?;
        lib += "#[cfg(target_endian = \"little\")]\npub mod hooks;\n";
        // the hooks share their structures with the ARC layer
        let arcfw = dir.join("../../crates/arcfw").canonicalize()?;
        let mut text = fs::read_to_string(&manifest)?;
        text += &format!(
            "\n[target.'cfg(target_endian = \"little\")'.dependencies]\narcfw = {{ path = {arcfw:?}, default-features = false }}\n"
        );
        fs::write(&manifest, text)?;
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
