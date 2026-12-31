//! What a generated PROM crate may not contain; `recomp/rt` alone holds inline assembly.

use proc_macro2::{Span, TokenStream, TokenTree};
use syn::visit::{self, Visit};

/// Every rule [`lint`] can report.
pub const RULES: [&str; 5] = ["asm", "raw address", "unnamed routine", "register name", "state machine"];

/// (line, rule, the name or number that broke it)
pub type Finding = (usize, &'static str, String);

/// The rules one source file breaks. `runtime` is set for files of the runtime crate.
pub fn lint(source: &str, runtime: bool) -> Result<Vec<Finding>, String> {
    let tokens: TokenStream = source.parse().map_err(|e| format!("{e}"))?;
    let file: syn::File = syn::parse2(tokens.clone()).map_err(|e| format!("{e}"))?;
    let mut found = Vec::new();
    idents(tokens, runtime, &mut found);
    Tree(&mut found, Vec::new()).visit_file(&file);
    found.sort_unstable();
    Ok(found)
}

fn line(s: Span) -> usize {
    s.start().line
}

/// Walks tokens, not the syntax tree, so macro bodies are seen too.
fn idents(tokens: TokenStream, runtime: bool, found: &mut Vec<Finding>) {
    for t in tokens {
        match t {
            TokenTree::Group(g) => idents(g.stream(), runtime, found),
            TokenTree::Ident(i) => {
                let n = i.to_string();
                let rule = match n.as_str() {
                    "asm" | "naked_asm" | "global_asm" if !runtime => "asm",
                    _ if relooper(&n) => "state machine",
                    _ if register(&n) => "register name",
                    // a working name until the rewrite step gives it one of ours; counted apart from addresses
                    _ if n.strip_prefix("fn_").is_some_and(hex) => "unnamed routine",
                    _ if address_name(&n) => "raw address",
                    _ => continue,
                };
                found.push((line(i.span()), rule, n));
            }
            _ => {}
        }
    }
}

/// c2rust's goto dispatch variable, `current_block` or `current_block_<n>`.
fn relooper(name: &str) -> bool {
    name.strip_prefix("current_block").is_some_and(|n| n.is_empty() || n.strip_prefix('_').is_some_and(|d| d.parse::<u32>().is_ok()))
}

fn register(name: &str) -> bool {
    // Ghidra's names for registers and stack slots it could not turn into variables, with `_hi` and `_lo` halves
    if name.starts_with("unaff_") || name.starts_with("extraout_") || name.starts_with("in_stack_") {
        return true;
    }
    // Ghidra numbers further variables of one name `_00`, `_01`
    let name = match name.rsplit_once('_') {
        Some((base, d)) if d.len() == 2 && d.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => name,
    };
    // the FP and special registers only as Ghidra's inputs: `f0` or `hi` alone may be a variable
    if let Some(r) = name.strip_prefix("in_") {
        let fp = r.strip_prefix('f').is_some_and(|d| d.parse::<u8>().is_ok_and(|d| d < 32));
        if fp || matches!(r, "fp" | "hi" | "lo" | "fcsr" | "fir") || r.starts_with("register_") {
            return true;
        }
    }
    let n = name.strip_prefix("in_").map_or(name, |r| r.trim_end_matches("_hi").trim_end_matches("_lo"));
    if matches!(n, "zero" | "at" | "gp" | "sp" | "ra") {
        return true;
    }
    let mut c = n.chars();
    let class = c.next();
    let number = c.as_str().parse::<u8>().ok().filter(|_| c.as_str().len() == 1);
    matches!((class, number), (Some('v' | 'k'), Some(0..=1)) | (Some('a'), Some(0..=7)) | (Some('t'), Some(0..=9)) | (Some('s'), Some(0..=8)))
}

fn hex(h: &str) -> bool {
    h.len() >= 4 && h.bytes().all(|b| b.is_ascii_hexdigit())
}

fn address_name(name: &str) -> bool {
    let n = name.trim_start_matches('_');
    // Ghidra's data labels, and its `<type>Ram<address>` globals
    ["DAT_", "PTR_"].iter().any(|p| n.starts_with(p))
        || n.strip_prefix("LAB_").is_some_and(hex)
        || ["FUN_", "func_0x"].iter().any(|p| n.strip_prefix(p).is_some_and(hex))
        || n.split_once("Ram").is_some_and(|(kind, at)| !kind.is_empty() && kind.bytes().all(|b| b.is_ascii_lowercase()) && hex(at))
}

/// The findings, and the current function's locals set to a fixed address.
struct Tree<'a>(&'a mut Vec<Finding>, Locals);

type Locals = Vec<(syn::Ident, syn::LitInt)>;

/// The number in `n as *mut _`; a null pointer is no address, and a function cast is reported wherever it is.
fn fixed(c: &syn::ExprCast) -> Option<&syn::LitInt> {
    integer(&c.expr).filter(|n| matches!(*c.ty, syn::Type::Ptr(_)) && !function(&c.ty) && n.base10_digits() != "0")
}

struct Assigned(Locals);

impl<'ast> Visit<'ast> for Assigned {
    fn visit_expr_assign(&mut self, a: &'ast syn::ExprAssign) {
        if let (syn::Expr::Path(p), syn::Expr::Cast(c)) = (&*a.left, &*a.right) {
            if let (Some(name), Some(n)) = (p.path.get_ident(), fixed(c)) {
                self.0.push((name.clone(), n.clone()));
            }
        }
        visit::visit_expr_assign(self, a);
    }

    fn visit_local(&mut self, l: &'ast syn::Local) {
        let mut pat = &l.pat;
        if let syn::Pat::Type(t) = pat {
            pat = &t.pat;
        }
        if let (syn::Pat::Ident(p), Some(syn::Expr::Cast(c))) = (pat, l.init.as_ref().map(|i| &*i.expr)) {
            if let Some(n) = fixed(c) {
                self.0.push((p.ident.clone(), n.clone()));
            }
        }
        visit::visit_local(self, l);
    }
}

fn integer(e: &syn::Expr) -> Option<&syn::LitInt> {
    match e {
        syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(i), .. }) => Some(i),
        syn::Expr::Paren(p) => integer(&p.expr),
        syn::Expr::Cast(c) => integer(&c.expr),
        _ => None,
    }
}

/// The number a call target is made of: the number itself, or the pointer loaded from it.
fn target(e: &syn::Expr) -> Option<&syn::LitInt> {
    match e {
        syn::Expr::Unary(syn::ExprUnary { op: syn::UnOp::Deref(_), expr, .. }) => integer(expr),
        _ => integer(e),
    }
}

/// Integers cast to pointers in a call target: the call goes through a fixed address. Nested calls report their own.
struct Fixed<'a>(&'a mut Vec<Finding>, &'a Locals);

impl<'ast> Visit<'ast> for Fixed<'_> {
    fn visit_expr_cast(&mut self, c: &'ast syn::ExprCast) {
        match fixed(c) {
            Some(n) => self.0.push((line(n.span()), "raw address", n.token().to_string())),
            None => visit::visit_expr_cast(self, c),
        }
    }

    fn visit_expr_path(&mut self, p: &'ast syn::ExprPath) {
        for (_, n) in self.1.iter().filter(|(name, _)| p.path.is_ident(name)) {
            self.0.push((line(n.span()), "raw address", n.token().to_string()));
        }
    }

    fn visit_expr_call(&mut self, c: &'ast syn::ExprCall) {
        if callee(c).is_some_and(|name| name != "transmute") {
            visit::visit_expr_call(self, c);
        }
    }
}

/// The name a call is made by, when it is made by name.
fn callee(c: &syn::ExprCall) -> Option<&syn::Ident> {
    match &*c.func {
        syn::Expr::Path(p) => p.path.segments.last().map(|s| &s.ident),
        _ => None,
    }
}

/// A function, or a pointer to one.
fn function(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::BareFn(_) => true,
        syn::Type::Ptr(p) => function(&p.elem),
        _ => false,
    }
}

/// The local a `match` in a loop dispatches on, when one of its arms sets that local to a constant and the loop never
/// sets it to anything else.
struct Dispatch<'a>(&'a mut Vec<Finding>, &'a syn::Block);

impl<'ast> Visit<'ast> for Dispatch<'_> {
    fn visit_expr_match(&mut self, m: &'ast syn::ExprMatch) {
        if let syn::Expr::Path(p) = &*m.expr {
            if let Some(state) = p.path.get_ident() {
                let mut arms = Sets(state, false, false);
                m.arms.iter().for_each(|a| arms.visit_arm(a));
                let mut body = Sets(state, false, false);
                body.visit_block(self.1);
                if arms.1 && !body.2 {
                    self.0.push((line(state.span()), "state machine", state.to_string()));
                }
            }
        }
        visit::visit_expr_match(self, m);
    }
}

/// Whether the local is set to a constant, and whether to anything else.
struct Sets<'a>(&'a syn::Ident, bool, bool);

impl<'ast> Visit<'ast> for Sets<'_> {
    fn visit_expr_assign(&mut self, a: &'ast syn::ExprAssign) {
        if let syn::Expr::Path(p) = &*a.left {
            if p.path.is_ident(self.0) {
                let constant = integer(&a.right).is_some();
                self.1 |= constant;
                self.2 |= !constant;
            }
        }
        visit::visit_expr_assign(self, a);
    }
}

impl<'ast> Visit<'ast> for Tree<'_> {
    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        let mut assigned = Assigned(Vec::new());
        assigned.visit_block(&f.block);
        let outer = std::mem::replace(&mut self.1, assigned.0);
        visit::visit_item_fn(self, f);
        self.1 = outer;
    }

    fn visit_expr_loop(&mut self, l: &'ast syn::ExprLoop) {
        Dispatch(self.0, &l.body).visit_block(&l.body);
        visit::visit_expr_loop(self, l);
    }

    fn visit_expr_while(&mut self, w: &'ast syn::ExprWhile) {
        Dispatch(self.0, &w.body).visit_block(&w.body);
        visit::visit_expr_while(self, w);
    }

    fn visit_expr_cast(&mut self, c: &'ast syn::ExprCast) {
        if function(&c.ty) {
            if let Some(n) = integer(&c.expr) {
                self.0.push((line(n.span()), "raw address", n.token().to_string()));
            }
        }
        visit::visit_expr_cast(self, c);
    }

    fn visit_expr_call(&mut self, c: &'ast syn::ExprCall) {
        match callee(c) {
            Some(name) if name == "transmute" => {
                if let Some(a) = c.args.first() {
                    match target(a) {
                        Some(n) => self.0.push((line(n.span()), "raw address", n.token().to_string())),
                        None => Fixed(self.0, &self.1).visit_expr(a),
                    }
                }
            }
            Some(_) => {}
            None => Fixed(self.0, &self.1).visit_expr(&c.func),
        }
        visit::visit_expr_call(self, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(src: &str, runtime: bool) -> Vec<&'static str> {
        let mut r: Vec<_> = lint(src, runtime).unwrap().into_iter().map(|f| f.1).collect();
        r.dedup();
        r
    }

    #[test]
    fn inline_assembly_only_in_the_runtime() {
        for src in [
            r#"unsafe fn f() { core::arch::asm!("sync"); }"#,
            r#"use core::arch::asm as emit; fn f() {}"#,
            r#"core::arch::global_asm!(".word 0");"#,
            r#"#[unsafe(naked)] extern "C" fn f() { core::arch::naked_asm!("jr $ra") }"#,
            r#"macro_rules! m { () => { asm!("sync") } }"#,
        ] {
            assert_eq!(rules(src, false), ["asm"], "{src}");
            assert_eq!(rules(src, true), [""; 0], "{src}");
        }
        assert_eq!(rules(r#"// asm!("x")
/// asm!
fn f() -> &'static str { "asm!" }"#, false), [""; 0]);
    }

    #[test]
    fn register_names() {
        for src in ["fn f(a0: u64) {}", "fn f() { let v0 = 1; }", "fn f() { let x = in_v0; }", "fn f() { unaff_s0 = 0; }",
                    "fn f() { let x = extraout_a1; }", "fn f(sp: u32) {}"] {
            assert_eq!(rules(src, false), ["register name"], "{src}");
        }
        assert_eq!(rules("fn f(in_buf: u8, s9x: u8, gpio: u8) {}", false), [""; 0]);
    }

    #[test]
    fn raw_addresses_as_names_and_call_targets() {
        for src in ["fn f() { FUN_bfc01234(); }", "fn f() { func_0x9fc00400(1); }",
                    "static X: u32 = DAT_81000000;",
                    "fn f() { (0xbfc00000usize as *const fn())(); }",
                    "fn f() { unsafe { core::mem::transmute::<usize, fn()>(0x9fc00400)() } }",
                    "fn f() { let p = 0x9fc00400u32 as extern \"C\" fn(); }",
                    "fn f() { unsafe { core::mem::transmute::<*mut u8, fn()>(*(0x9fc00400usize as *mut *mut u8))() } }"] {
            assert_eq!(rules(src, false), ["raw address"], "{src}");
        }
        assert_eq!(rules("#[link_section = \".text.fn_5a7a0\"] fn read_table() { let p = 0xbf000000 as *const u32; }", false), [""; 0]);
    }

    #[test]
    fn a_routine_still_named_by_its_address_is_counted_apart() {
        for src in ["fn f() { fn_c00000001fc5a7a0(); }", "fn fn_81000498() {}", r#"extern "C" { fn fn_81000498(); }"#] {
            assert_eq!(rules(src, false), ["unnamed routine"], "{src}");
        }
    }

    #[test]
    fn ghidra_leftovers() {
        for name in ["_DAT_81000000", "PTR_DAT_81000000", "PTR_fn_81000000_81000004", "uRambf000000", "_lRam81000000", "puRam81000000"] {
            assert_eq!(rules(&format!("fn f() {{ let x = {name}; }}"), false), ["raw address"], "{name}");
        }
        for name in ["in_a1_hi", "in_v1_lo", "in_stack_00000010"] {
            assert_eq!(rules(&format!("fn f() {{ let x = {name}; }}"), false), ["register name"], "{name}");
        }
        assert_eq!(rules("fn f(dramSize: u32, in_stacked: u8, Ramp: u8, scan_PTR: u8) {}", false), [""; 0]);
    }

    #[test]
    fn state_machines() {
        for src in ["fn f() { let mut current_block: u64; }",
                    "fn f() { let mut s = 0; loop { match s { 0 => s = 1, _ => break } } }",
                    "fn f() { let mut s = 0; while go() { match s { 0 => { g(); s = 1; } _ => {} } } }"] {
            assert_eq!(rules(src, false), ["state machine"], "{src}");
        }
        assert_eq!(rules("fn f() { let mut n = 0; loop { match read() { 0 => n = 1, _ => break } } }", false), [""; 0]);
        // input the loop reads, then reuses as a counter
        assert_eq!(rules("fn f(mut c: i32) { loop { c = read(); match c { 0 => c = 0, _ => break } } }", false), [""; 0]);
    }

    #[test]
    fn forms_the_decompiled_units_use() {
        // Ghidra numbers further variables of one name, and names the FP and special registers it reads
        for name in ["a0_00", "v1_01", "in_f0", "in_f12", "in_fp", "in_hi", "in_fcsr", "in_fir", "in_register_00001040"] {
            assert_eq!(rules(&format!("fn f() {{ let x = {name}; }}"), false), ["register name"], "{name}");
        }
        assert_eq!(rules("fn f(in_cksum: u8, f0: u8, r12: u8, a0_0: u8, in_fill: u8, buf_00: u8) {}", false), [""; 0]);
        assert_eq!(rules("fn f() { let mut current_block_34: u64; }", false), ["state machine"]);
        assert_eq!(rules("fn f() { '_LAB_bfc011c4: loop { break '_LAB_bfc011c4; } }", false), ["raw address"]);
    }

    #[test]
    fn calls_through_a_pointer_at_a_fixed_address() {
        for src in [
            "fn f() { transmute::<isize, fn()>(core::ptr::read_volatile::<u32>(0x9fc00400usize as *mut u32) as isize)(); }",
            "fn f(i: i32) { transmute::<*mut c_void, fn()>(Some(read((0x9fc00400u32 as *mut u32 as i32 + i * 4) as *mut Option<fn()>).expect(\"x\")))(); }",
            "fn f() { (*(0x9fc00400usize as *mut Option<unsafe extern \"C\" fn()>)).expect(\"x\")(); }",
        ] {
            assert_eq!(lint(src, false).unwrap().len(), 1, "{src}");
            assert_eq!(rules(src, false), ["raw address"], "{src}");
        }
        for src in [
            "fn f(p: i32) { transmute::<*mut c_void, fn()>(Some(read((p + 8) as *mut Option<fn()>).expect(\"x\")))(); }",
            "fn f() { transmute::<isize, fn()>(read((addr_of_mut!(g_8100) as usize - 4096) as *mut u32) as isize)(); }",
            "fn f() { (*(0 as *mut Option<fn()>)).expect(\"x\")(); }",
            "fn f() { g(0x9fc00400usize as *mut u32); }",
        ] {
            assert_eq!(rules(src, false), [""; 0], "{src}");
        }
    }

    #[test]
    fn a_table_walked_from_a_fixed_address_and_called() {
        let src = "fn f() {\n let mut p: *mut u32;\n p = 0xa0005b60u32 as *mut c_void as *mut u32;\n transmute::<u32, fn()>(read_volatile(p))();\n}";
        assert_eq!(lint(src, false).unwrap(), [(3, "raw address", "0xa0005b60u32".to_string())]);
        for src in [
            "fn f() { let p = 0xa0005b60u32 as *mut u32; write(p); }",
            "fn f() { let p = 0xa0005b60u32 as *mut u32; } fn g(p: u32) { transmute::<u32, fn()>(p)(); }",
        ] {
            assert_eq!(rules(src, false), [""; 0], "{src}");
        }
    }

    #[test]
    fn findings_carry_their_line() {
        assert_eq!(lint("fn f() {\n    let v0 = 1;\n}\n", false).unwrap(), [(2, "register name", "v0".to_string())]);
        assert!(lint("fn f( {", false).is_err());
    }
}
