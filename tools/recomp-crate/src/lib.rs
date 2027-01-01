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
    /// An O2 or Indy crate's accesses proven to be RAM, and those the runtime makes.
    pub ram_accesses: usize,
    pub bus_accesses: usize,
}

impl Report {
    pub fn text(&self) -> String {
        let mut s = format!("included\t{}\n", self.included);
        if self.ram_accesses + self.bus_accesses > 0 {
            s += &format!("accesses\tram {}\truntime {}\n", self.ram_accesses, self.bus_accesses);
        }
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

/// What a value may address. Only `Object` (from a static's or a local's own address) and `Fixed` (a constant in
/// the image's RAM, plus constants) are proven to be RAM.
#[derive(Clone, Copy, PartialEq)]
enum Class {
    /// Null, or nothing assigned yet.
    Nothing,
    /// A constant too small to be an address.
    Const,
    Object,
    Fixed,
    Unknown,
}

impl Class {
    fn ram(self) -> bool {
        matches!(self, Class::Object | Class::Fixed)
    }

    /// What a variable assigned both may address.
    fn or(self, other: Class) -> Class {
        match (self, other) {
            (a, b) if a == b => a,
            (Class::Nothing, x) | (x, Class::Nothing) => x,
            (a, b) if a.ram() && b.ram() => Class::Fixed,
            _ => Class::Unknown,
        }
    }

    /// An integer constant's class, `ram` being the image's.
    fn of(v: u64, ram: &[Range<u32>]) -> Class {
        match v as u32 {
            0 => Class::Nothing,
            1..=0xf_ffff => Class::Const,
            v if ram.iter().any(|r| r.contains(&v)) => Class::Fixed,
            _ => Class::Unknown,
        }
    }
}

/// One routine's variables. A parameter, anything loaded or returned and a variable whose address is taken are unknown.
#[derive(Default)]
struct Vars {
    ram: &'static [Range<u32>],
    class: BTreeMap<String, Class>,
    assigned: Vec<(String, Option<syn::BinOp>, syn::Expr)>,
}

impl<'a> syn::visit::Visit<'a> for Vars {
    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.class.entry(p.ident.to_string()).or_insert(Class::Nothing);
    }

    fn visit_fn_arg(&mut self, a: &'a syn::FnArg) {
        if let syn::FnArg::Typed(a) = a {
            if let syn::Pat::Ident(p) = &*a.pat {
                self.class.insert(p.ident.to_string(), Class::Unknown);
            }
        }
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        let pat = match &l.pat {
            syn::Pat::Type(t) => &*t.pat,
            p => p,
        };
        if let (syn::Pat::Ident(p), Some(init)) = (pat, &l.init) {
            self.assigned.push((p.ident.to_string(), None, (*init.expr).clone()));
        }
        syn::visit::visit_local(self, l);
    }

    fn visit_expr_assign(&mut self, a: &'a syn::ExprAssign) {
        if let Some(name) = ident(&a.left) {
            self.assigned.push((name, None, (*a.right).clone()));
        }
        syn::visit::visit_expr_assign(self, a);
    }

    fn visit_expr_binary(&mut self, b: &'a syn::ExprBinary) {
        use syn::BinOp::*;
        let compound = matches!(b.op, AddAssign(_) | SubAssign(_) | MulAssign(_) | DivAssign(_) | RemAssign(_)
            | BitXorAssign(_) | BitAndAssign(_) | BitOrAssign(_) | ShlAssign(_) | ShrAssign(_));
        if let (true, Some(name)) = (compound, ident(&b.left)) {
            self.assigned.push((name, Some(b.op), (*b.right).clone()));
        }
        syn::visit::visit_expr_binary(self, b);
    }

    fn visit_expr_reference(&mut self, r: &'a syn::ExprReference) {
        self.escapes(r.mutability.is_some(), &r.expr);
        syn::visit::visit_expr_reference(self, r);
    }

    fn visit_expr_raw_addr(&mut self, r: &'a syn::ExprRawAddr) {
        self.escapes(matches!(r.mutability, syn::PointerMutability::Mut(_)), &r.expr);
        syn::visit::visit_expr_raw_addr(self, r);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        if m.path.segments.last().is_some_and(|s| s.ident == "addr_of_mut") {
            if let Ok(e) = m.parse_body::<syn::Expr>() {
                self.escapes(true, &e);
            }
        }
    }
}

impl Vars {
    /// A pointer to a variable lets anything be written into it.
    fn escapes(&mut self, mutable: bool, of: &syn::Expr) {
        if let (true, Some(name)) = (mutable, ident(of)) {
            // a static is in no map
            if let Some(c) = self.class.get_mut(&name) {
                *c = Class::Unknown;
            }
        }
    }

    fn of(routine: &syn::ItemFn, ram: &'static [Range<u32>]) -> Vars {
        let mut vars = Vars { ram, ..Vars::default() };
        syn::visit::Visit::visit_item_fn(&mut vars, routine);
        // classes only move up the few steps to Unknown, so this ends
        loop {
            let mut changed = false;
            for (name, op, value) in &vars.assigned {
                let Some(&old) = vars.class.get(name) else { continue };
                let new = match op {
                    None => vars.value(value),
                    Some(op) => vars.binary(*op, old, value),
                };
                if old.or(new) != old {
                    let new = old.or(new);
                    vars.class.insert(name.clone(), new);
                    changed = true;
                }
            }
            if !changed {
                return vars;
            }
        }
    }

    fn binary(&self, op: syn::BinOp, l: Class, right: &syn::Expr) -> Class {
        use syn::BinOp::*;
        use Class::*;
        let r = self.value(right);
        match (op, l, r) {
            (Add(_) | AddAssign(_), Nothing, x) | (Add(_) | AddAssign(_), x, Nothing) => x,
            // an index into an object stays in it
            (Add(_) | AddAssign(_), Object, x) | (Add(_) | AddAssign(_), x, Object) if !x.ram() => Object,
            (Add(_) | AddAssign(_), Fixed, Const) | (Add(_) | AddAssign(_), Const, Fixed) => Fixed,
            (Add(_) | AddAssign(_) | Sub(_) | SubAssign(_), Const, Const) => Const,
            (Sub(_) | SubAssign(_), x, Nothing) => x,
            (Sub(_) | SubAssign(_), Object, x) if !x.ram() => Object,
            (Sub(_) | SubAssign(_), Fixed, Const) => Fixed,
            // alignment, and a static's uncached alias
            (BitAnd(_) | BitAndAssign(_), x, _) if x.ram() && constant(right).is_some_and(|m| m as u32 >= 0xffff_0000) => x,
            (BitOr(_) | BitOrAssign(_), x, Const | Nothing) if x.ram() => x,
            (BitOr(_) | BitOrAssign(_), x, _) if x.ram() && constant(right) == Some(0x2000_0000) => x,
            _ => Unknown,
        }
    }

    fn value(&self, e: &syn::Expr) -> Class {
        use syn::Expr;
        if let Some(v) = constant(e) {
            return Class::of(v, self.ram);
        }
        match e {
            Expr::Paren(e) => self.value(&e.expr),
            Expr::Group(e) => self.value(&e.expr),
            Expr::Cast(e) => self.value(&e.expr),
            Expr::Path(_) => ident(e).and_then(|n| self.class.get(&n).copied()).unwrap_or(Class::Unknown),
            Expr::Binary(b) => self.binary(b.op, self.value(&b.left), &b.right),
            Expr::MethodCall(m) => {
                let on = self.value(&m.receiver);
                match m.method.to_string().as_str() {
                    "offset" | "add" | "sub" | "wrapping_offset" | "wrapping_add" | "wrapping_sub" => match on {
                        Class::Object => Class::Object,
                        Class::Fixed if m.args.first().is_some_and(|a| constant(a).is_some()) => Class::Fixed,
                        _ => Class::Unknown,
                    },
                    "as_ptr" | "as_mut_ptr" => self.place(&m.receiver),
                    _ => Class::Unknown,
                }
            }
            Expr::Call(c) if matches!(&*c.func, Expr::Path(f) if f.path.segments.iter().any(|s| s.ident == "null" || s.ident == "null_mut")) => {
                Class::Nothing
            }
            Expr::Macro(m) if m.mac.path.segments.last().is_some_and(|s| s.ident == "addr_of" || s.ident == "addr_of_mut") => {
                m.mac.parse_body::<Expr>().map_or(Class::Unknown, |e| self.place(&e))
            }
            Expr::RawAddr(e) => self.place(&e.expr),
            Expr::Reference(e) => self.place(&e.expr),
            _ => Class::Unknown,
        }
    }

    /// Where a place is: a local or a static of ours, or through a pointer.
    fn place(&self, e: &syn::Expr) -> Class {
        use syn::Expr;
        match e {
            Expr::Paren(e) => self.place(&e.expr),
            Expr::Field(e) => self.place(&e.base),
            Expr::Index(e) => self.place(&e.expr),
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.value(&u.expr),
            Expr::Path(_) => match ident(e) {
                Some(name) if self.class.contains_key(&name) => Class::Object,
                // a `g_<address>` static is wherever its name says, a device register included
                Some(name) => match name.strip_prefix("g_").and_then(|a| u64::from_str_radix(a, 16).ok()) {
                    Some(a) if Class::of(a, self.ram) == Class::Fixed => Class::Object,
                    _ => Class::Unknown,
                },
                None => Class::Unknown,
            },
            _ => Class::Unknown,
        }
    }
}

fn is_type(t: &syn::Type, names: &[&str]) -> bool {
    matches!(t, syn::Type::Path(p) if names.iter().any(|n| p.path.is_ident(n)))
}

fn ident(e: &syn::Expr) -> Option<String> {
    match e {
        syn::Expr::Path(p) => p.path.get_ident().map(|i| i.to_string()),
        _ => None,
    }
}

/// An integer constant, through casts and the negation c2rust writes a high address with.
fn constant(e: &syn::Expr) -> Option<u64> {
    match e {
        syn::Expr::Paren(e) => constant(&e.expr),
        syn::Expr::Group(e) => constant(&e.expr),
        syn::Expr::Cast(e) => constant(&e.expr),
        syn::Expr::Unary(u) if matches!(u.op, syn::UnOp::Neg(_)) => constant(&u.expr).map(u64::wrapping_neg),
        syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(i), .. }) => i.base10_parse().ok(),
        _ => None,
    }
}

/// The accesses that may reach a device, which the runtime makes: SGI wrote them for a big-endian CPU. An access not
/// proven to be RAM is one of them.
#[derive(Default)]
struct Bus {
    vars: Vars,
    /// The routine's halfword pointers.
    halfwords: BTreeSet<String>,
    ram: usize,
    at: Vec<(Range<usize>, &'static str)>,
}

impl<'a> syn::visit::Visit<'a> for Bus {
    fn visit_item_fn(&mut self, f: &'a syn::ItemFn) {
        self.vars = Vars::of(f, self.vars.ram);
        self.halfwords.clear();
        syn::visit::visit_item_fn(self, f);
    }

    fn visit_pat_type(&mut self, p: &'a syn::PatType) {
        if let (syn::Pat::Ident(name), syn::Type::Ptr(to)) = (&*p.pat, &*p.ty) {
            if is_type(&to.elem, &["u16", "i16"]) {
                self.halfwords.insert(name.ident.to_string());
            }
        }
        syn::visit::visit_pat_type(self, p);
    }

    fn visit_expr_call(&mut self, call: &'a syn::ExprCall) {
        if let (syn::Expr::Path(f), Some(at)) = (&*call.func, call.args.first()) {
            let last = f.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
            // the decompiler joins two halfword loads into one word, which faults or swaps the halves
            let joined = matches!(at, syn::Expr::Cast(c) if matches!(&*c.ty, syn::Type::Ptr(to) if is_type(&to.elem, &["u32"]))
                && ident(&c.expr).is_some_and(|n| self.halfwords.contains(&n)));
            let to = match last.as_str() {
                "read_volatile" if joined => Some("recomp_rt::read_halves"),
                "read_volatile" => Some("recomp_rt::bus_read"),
                "write_volatile" => Some("recomp_rt::bus_write"),
                "load64" => Some("recomp_rt::bus_load64"),
                "store64" => Some("recomp_rt::bus_store64"),
                _ => None,
            };
            if let (Some(to), Some(s)) = (to, f.path.segments.last()) {
                if to != "recomp_rt::read_halves" && self.vars.value(at).ram() {
                    self.ram += 1;
                } else {
                    self.at.push((f.path.span().byte_range().start..s.ident.span().byte_range().end, to));
                }
            }
        }
        syn::visit::visit_expr_call(self, call);
    }
}

/// The text with its device accesses made by the runtime, and how many accesses stayed plain and how many did not.
fn on_the_bus(mut text: String, ram: &'static [Range<u32>]) -> Result<(String, usize, usize), syn::Error> {
    let mut bus = Bus { vars: Vars { ram, ..Vars::default() }, ..Bus::default() };
    syn::visit::Visit::visit_file(&mut bus, &syn::parse_file(&text)?);
    bus.at.sort_by_key(|r| r.0.start);
    let through = bus.at.len();
    for (at, to) in bus.at.into_iter().rev() {
        text.replace_range(at, to);
    }
    Ok((text, bus.ram, through))
}

/// The RAM words the units store or load whole at a constant address, by physical address.
struct Words {
    ram: &'static [Range<u32>],
    at: BTreeSet<u64>,
}

impl<'a> syn::visit::Visit<'a> for Words {
    fn visit_expr_cast(&mut self, c: &'a syn::ExprCast) {
        if let syn::Type::Ptr(to) = &*c.ty {
            let fixed = constant(&c.expr).filter(|&a| Class::of(a, self.ram) == Class::Fixed);
            if let (Some(4), Some(a)) = (width(&to.elem), fixed) {
                self.at.insert(a & 0x1fff_ffff);
            }
        }
        syn::visit::visit_expr_cast(self, c);
    }
}

/// Where the decompiler reads a piece of a scalar by its big-endian place: the text, and what each CPU has there.
struct Pieces<'w> {
    words: &'w BTreeSet<u64>,
    widths: BTreeMap<String, u64>,
    bytes: BTreeSet<String>,
    at: Vec<(Range<usize>, String, String)>,
}

/// The translator has written pointer arithmetic both ways.
fn offsets(m: &syn::ExprMethodCall) -> bool {
    m.method == "offset" || m.method == "wrapping_offset"
}

/// `base.offset(n)` and the constant a statement stores there.
fn byte_store(s: &syn::Stmt) -> Option<(String, &syn::Expr, u64, u64)> {
    let syn::Stmt::Expr(syn::Expr::Call(call), _) = s else { return None };
    let syn::Expr::Path(f) = &*call.func else { return None };
    let (Some(syn::Expr::MethodCall(m)), Some(value)) = (call.args.first(), call.args.get(1)) else { return None };
    let store = &f.path.segments.last()?.ident;
    if (store != "write_volatile" && store != "bus_write") || !offsets(m) {
        return None;
    }
    let offset = m.args.first()?;
    Some((ident(&m.receiver)?, offset, constant(offset)?, constant(value)?))
}

fn width(t: &syn::Type) -> Option<u64> {
    [(1, ["u8", "i8"]), (2, ["u16", "i16"]), (4, ["u32", "i32"]), (8, ["u64", "i64"])]
        .into_iter()
        .find_map(|(w, names)| is_type(t, &names).then_some(w))
}

impl<'a> syn::visit::Visit<'a> for Pieces<'_> {
    fn visit_item_fn(&mut self, f: &'a syn::ItemFn) {
        self.widths.clear();
        self.bytes.clear();
        syn::visit::visit_item_fn(self, f);
    }

    /// A word of three zero bytes and a value is SGI's one word store, split by the decompiler.
    fn visit_block(&mut self, b: &'a syn::Block) {
        for four in b.stmts.windows(4) {
            let Some(s) = four.iter().map(byte_store).collect::<Option<Vec<_>>>() else { continue };
            let (base, first) = (&s[0].0, s[0].2);
            let run = s.iter().zip(0..).all(|(x, i)| x.0 == *base && x.2 == first + i && (x.3 == 0) == (i < 3));
            if run && first % 4 == 0 && self.bytes.contains(base) {
                for (x, i) in s.iter().zip(0..) {
                    self.at.push((x.1.span().byte_range(), (first + i).to_string(), (first + 3 - i).to_string()));
                }
            }
        }
        syn::visit::visit_block(self, b);
    }

    fn visit_pat_type(&mut self, p: &'a syn::PatType) {
        if let (syn::Pat::Ident(name), Some(w)) = (&*p.pat, width(&p.ty)) {
            self.widths.insert(name.ident.to_string(), w);
        }
        if let (syn::Pat::Ident(name), syn::Type::Ptr(to)) = (&*p.pat, &*p.ty) {
            if width(&to.elem) == Some(1) {
                self.bytes.insert(name.ident.to_string());
            }
        }
        syn::visit::visit_pat_type(self, p);
    }

    fn visit_expr_cast(&mut self, c: &'a syn::ExprCast) {
        if let (syn::Type::Ptr(to), syn::Expr::MethodCall(m)) = (&*c.ty, &*c.expr) {
            let whole = match &*m.receiver {
                syn::Expr::Paren(p) => match &*p.expr {
                    syn::Expr::Cast(bytes) => match &*bytes.expr {
                        syn::Expr::RawAddr(a) => ident(&a.expr).and_then(|n| self.widths.get(&n)),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            };
            if let (true, Some(&whole), Some(size), Some(arg)) = (offsets(m), whole, width(&to.elem), m.args.first()) {
                if let Some(big) = constant(arg).filter(|big| big + size <= whole) {
                    self.at.push((arg.span().byte_range(), big.to_string(), (whole - size - big).to_string()));
                }
            }
        }
        syn::visit::visit_expr_cast(self, c);
    }

    /// A byte or halfword loaded or stored at a constant address inside a word global.
    fn visit_expr_call(&mut self, call: &'a syn::ExprCall) {
        let access = matches!(&*call.func, syn::Expr::Path(f) if f.path.segments.last().is_some_and(|s| s.ident == "read_volatile" || s.ident == "write_volatile"));
        if let (true, Some(syn::Expr::Cast(c))) = (access, call.args.first()) {
            if let syn::Type::Ptr(to) = &*c.ty {
                if let (Some(size @ (1 | 2)), Some(a)) = (width(&to.elem), constant(&c.expr)) {
                    if self.words.contains(&(a & 0x1fff_fffc)) {
                        let little = (a & !3) + (4 - size - (a & 3));
                        self.at.push((c.expr.span().byte_range(), format!("{a:#x}usize"), format!("{little:#x}usize")));
                    }
                }
            }
        }
        syn::visit::visit_expr_call(self, call);
    }
}

/// The text with each such piece taken from the other end of its scalar on a little-endian CPU.
fn pieces(mut text: String, words: &BTreeSet<u64>) -> Result<String, syn::Error> {
    let mut pieces = Pieces { words, widths: BTreeMap::new(), bytes: BTreeSet::new(), at: Vec::new() };
    syn::visit::Visit::visit_file(&mut pieces, &syn::parse_file(&text)?);
    pieces.at.sort_by_key(|r| r.0.start);
    for (at, big, little) in pieces.at.into_iter().rev() {
        let either = format!("if cfg!(target_endian = \"little\") {{ {little} }} else {{ {big} }}");
        // an address is cast where it stands, which needs the parentheses
        text.replace_range(at, &if big.ends_with("usize") { format!("({either})") } else { either });
    }
    Ok(text)
}

/// The unit's module: its text less what the crate now provides. `after` is a callee's name and the hook run after it.
fn module(u: &Unit, set: &BTreeMap<String, &Unit>, shared: &BTreeMap<String, String>, after: &[(&str, &str)]) -> String {
    let mut cut: Vec<Range<usize>> = u.file.attrs.iter().map(|a| a.span().byte_range()).collect();
    let mut uses = BTreeSet::new();
    let mut imports = BTreeSet::new();
    let mut types = BTreeSet::new();
    let own: BTreeSet<String> = u.file.items.iter().filter_map(|i| match i {
        syn::Item::Struct(s) => Some(s.ident.to_string()),
        syn::Item::Union(s) => Some(s.ident.to_string()),
        _ => None,
    }).collect();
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
                        // another module's structure of the same name is another type to rustc
                        let structs = u.signature(&f.sig).split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| own.contains(w));
                        let linked = structs && name != u.name && set.get(&name).is_some_and(|c| c.name == name);
                        if linked {
                            // recomp-link follows `crate::routines::` to what another segment holds
                            imports.insert(name.clone());
                        }
                        if set.get(&name).is_some_and(|c| !by_symbol(c) && !linked) {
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
    // a comment, because importing a function as `_` is an unused import and recomp-link only reads the name
    for name in imports {
        out += &format!("// links crate::routines::{name}\n");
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
        "ip30" => Some("ip30-reset"),
        "ip35" => Some("ip35-reset"),
        _ => Some("ip27-reset"),
    };
    // whose device addresses the runtime's bus accesses translate
    let board = (image.name == "ip24").then_some("ip24");
    let wanted = board.into_iter().chain(reset).chain(listed("monitor_entry").then_some("monitor-entry"));
    let wanted: Vec<String> = wanted.map(|f| format!("\"{f}\"")).collect();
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
    let mut words = Words { ram: image.bus_ram, at: BTreeSet::new() };
    for u in &good {
        syn::visit::Visit::visit_file(&mut words, &u.file);
    }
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
            if !image.bus_ram.is_empty() && !u.hand {
                let (bused, ram, through) = on_the_bus(text, image.bus_ram).map_err(|e| format!("{m}: {e}"))?;
                text = bused;
                report.ram_accesses += ram;
                report.bus_accesses += through;
            }
            // after the bus pass, which classes an access by its plain address
            if !u.hand {
                text = pieces(text, &words.at).map_err(|e| format!("{m}: {e}"))?;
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
    }
    // the O2's hooks share their structures with the ARC layer
    if image.name == "o2" && !hooked.is_empty() {
        let dir = hand_dir.unwrap_or(Path::new("."));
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
