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
    Tree(&mut found).visit_file(&file);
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
                    "current_block" => "state machine",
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

fn register(name: &str) -> bool {
    // Ghidra's names for registers and stack slots it could not turn into variables, with `_hi` and `_lo` halves
    if name.starts_with("unaff_") || name.starts_with("extraout_") || name.starts_with("in_stack_") {
        return true;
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
        || ["FUN_", "func_0x"].iter().any(|p| n.strip_prefix(p).is_some_and(hex))
        || n.split_once("Ram").is_some_and(|(kind, at)| !kind.is_empty() && kind.bytes().all(|b| b.is_ascii_lowercase()) && hex(at))
}

struct Tree<'a>(&'a mut Vec<Finding>);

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
        if let syn::Expr::Path(p) = &*c.func {
            if p.path.segments.last().is_some_and(|s| s.ident == "transmute") {
                if let Some(n) = c.args.first().and_then(target) {
                    self.0.push((line(n.span()), "raw address", n.token().to_string()));
                }
            }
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
    fn findings_carry_their_line() {
        assert_eq!(lint("fn f() {\n    let v0 = 1;\n}\n", false).unwrap(), [(2, "register name", "v0".to_string())]);
        assert!(lint("fn f( {", false).is_err());
    }
}
