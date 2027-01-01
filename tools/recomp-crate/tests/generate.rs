use recomp_crate::images::IP27;
use recomp_crate::{generate, generate_for, Report};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("units")).unwrap();
    fs::create_dir_all(d.join("rt/src")).unwrap();
    // the real runtime is MIPS assembly; an empty one lets the host check the generated crate
    fs::write(d.join("rt/Cargo.toml"), "[package]\nname = \"recomp-rt\"\nversion = \"0.0.0\"\n").unwrap();
    fs::write(d.join("rt/src/lib.rs"), "#![no_std]\n").unwrap();
    d
}

fn run(name: &str, units: &[(u32, &str, &str)], skip: &[u64]) -> (PathBuf, Report) {
    let d = dir(name);
    let mut results = Vec::new();
    for (addr, status, text) in units {
        fs::write(d.join(format!("units/r_{addr:08x}.rs")), text).unwrap();
        results.push(format!("\"0x{addr:08x}\": {{\"status\": \"{status}\"}}"));
    }
    let results = format!("{{{}}}", results.join(","));
    let skip = BTreeSet::from_iter(skip.iter().copied());
    let report = generate(&d.join("units"), &results, &d.join("out"), &d.join("rt"), None, None, &skip).unwrap();
    (d.join("out"), report)
}

fn check(out: &PathBuf) -> (bool, String) {
    let o = Command::new(env!("CARGO"))
        .args(["check", "--offline", "--message-format=short"])
        .current_dir(out)
        .env("CARGO_TARGET_DIR", out.join("target"))
        .output()
        .unwrap();
    (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
}

const LEAF: &str = r#"#![allow(unused_mut)]
#![feature(raw_ref_op)]
pub type word = ::core::ffi::c_uint;
#[no_mangle]
pub unsafe extern "C" fn leaf(mut a0: word) -> word {
    a0
}
"#;

const CALLER: &str = r#"#![allow(unused_mut)]
extern "C" {
    fn leaf(a0: ::core::ffi::c_uint) -> ::core::ffi::c_uint;
    fn outside(a0: ::core::ffi::c_int);
}
pub type word = ::core::ffi::c_uint;
#[no_mangle]
pub unsafe extern "C" fn caller(mut a0: word) -> word {
    outside(1);
    leaf(a0)
}
"#;

#[test]
fn callees_in_the_set_are_imported_and_the_rest_listed() {
    let (out, r) = run("link", &[(0x8100_0000, "pass", LEAF), (0x8101_0000, "passrecorded", CALLER)], &[]);
    assert_eq!(r.included, 2);
    assert_eq!(r.missing, [("outside".to_string(), 1, "no unit".to_string())]);
    assert!(r.signatures.is_empty() && r.types.is_empty());
    let caller = fs::read_to_string(out.join("src/g_8101/r_81010000.rs")).unwrap();
    assert!(caller.contains("use crate::routines::leaf;") && !caller.contains("fn leaf("));
    assert!(caller.contains("fn outside(") && !caller.contains("pub type"));
    assert_eq!(fs::read_to_string(out.join("src/types.rs")).unwrap().matches("pub type word").count(), 1);
    let (ok, err) = check(&out);
    assert!(ok, "{err}");
}

#[test]
fn a_call_that_passes_a_units_own_structure_links_by_symbol() {
    let def = "#[repr(C)]\npub struct node {\n    pub word: u32,\n}\n";
    let callee = format!("{def}#[no_mangle]\npub unsafe extern \"C\" fn take(a0: *mut node) -> i32 {{\n    0\n}}\n");
    let caller = format!(
        "extern \"C\" {{\n    fn take(a0: *mut node) -> i32;\n}}\n{def}#[no_mangle]\npub unsafe extern \"C\" fn use_it(a0: *mut node) -> i32 {{\n    take(a0)\n}}\n"
    );
    let (out, r) = run("structs", &[(0x8100_0000, "pass", &callee), (0x8101_0000, "pass", &caller)], &[]);
    assert!(r.signatures.is_empty(), "{:?}", r.signatures);
    // recomp-link reads this name to keep a callee from another flash segment
    assert!(fs::read_to_string(out.join("src/g_8101/r_81010000.rs")).unwrap().contains("crate::routines::take"));
    let (ok, err) = check(&out);
    assert!(ok && !err.contains("unused import"), "{err}");
}

#[test]
fn a_routine_that_fails_or_is_skipped_stays_declared() {
    let (out, r) = run("skip", &[(0x8100_0000, "differs", LEAF), (0x8101_0000, "pass", CALLER)], &[]);
    assert_eq!(r.included, 1);
    assert_eq!(r.missing[0], ("leaf".to_string(), 1, "differs".to_string()));
    assert!(check(&out).0);
    let (_, r) = run("skip2", &[(0x8100_0000, "pass", LEAF), (0x8101_0000, "pass", CALLER)], &[0x8100_0000]);
    assert_eq!(r.missing[0], ("leaf".to_string(), 1, "does not compile".to_string()));
}

#[test]
fn disagreements_are_reported_and_rustc_sees_them() {
    let other = CALLER
        .replace("fn leaf(a0: ::core::ffi::c_uint)", "fn leaf(a0: *mut u8)")
        .replace("type word = ::core::ffi::c_uint", "type word = ::core::ffi::c_int")
        .replace("leaf(a0)", "leaf(a0 as *mut u8) as word");
    let (out, r) = run("clash", &[(0x8100_0000, "pass", LEAF), (0x8101_0000, "pass", &other)], &[]);
    assert_eq!(r.signatures.len(), 1);
    assert_eq!((r.signatures[0].caller, r.signatures[0].callee.as_str()), (0x8101_0000, "leaf"));
    assert_eq!(r.types.len(), 1);
    assert_eq!(r.types[0].0, "word");
    let (ok, err) = check(&out);
    assert!(!ok && err.contains("src/g_8101/r_81010000.rs"), "{err}");
}

// what compiles to the same call is no disagreement: C's names for the ints, their signedness, a writable pointer
// where a read-only one is taken, an ignored result, and a declaration taken only for the routine's address
#[test]
fn declarations_that_make_the_same_call_are_not_reported() {
    let callee = "#[no_mangle]\npub unsafe extern \"C\" fn take(a0: ::core::ffi::c_int, a1: *const u64) -> i32 {\n    0\n}\n";
    let fill = "#[no_mangle]\npub unsafe extern \"C\" fn fill(a0: u32) -> i32 {\n    0\n}\n";
    let caller = "extern \"C\" {\n    fn take(a0: u32, a1: *mut u64);\n    fn fill();\n}\n#[no_mangle]\npub unsafe extern \"C\" fn use_them() -> usize {\n    take(1, 0 as *mut u64);\n    fill as *const () as usize\n}\n";
    let (out, r) = run("same-call", &[(1, "pass", callee), (2, "pass", fill), (3, "pass", caller)], &[]);
    assert!(r.signatures.is_empty(), "{:?}", r.signatures);
    let (ok, err) = check(&out);
    assert!(ok, "{err}");
}

#[test]
fn a_narrower_or_wider_argument_or_a_missing_result_is_still_reported() {
    let callee = "#[no_mangle]\npub unsafe extern \"C\" fn take(a0: u64) {}\n";
    let caller = "extern \"C\" {\n    fn take(a0: u32) -> u32;\n}\n#[no_mangle]\npub unsafe extern \"C\" fn use_it() {}\n";
    let (_, r) = run("other-call", &[(1, "pass", callee), (2, "pass", caller)], &[]);
    assert_eq!(r.signatures.len(), 1);
}

#[test]
fn a_unit_may_carry_private_helpers_beside_its_one_routine() {
    let unit = r#"unsafe extern "C" fn helper(a0: u32) {}
#[no_mangle]
pub unsafe extern "C" fn routine() -> u32 {
    helper(1);
    0
}
"#;
    let (out, r) = run("helpers", &[(0x8100_0000, "pass", unit)], &[]);
    assert_eq!(r.included, 1);
    assert!(fs::read_to_string(out.join("src/routines.rs")).unwrap().contains("::r_81000000::routine;"));
    let (ok, err) = check(&out);
    assert!(ok, "{err}");
}

#[test]
fn two_routines_with_one_name_are_both_left_out() {
    let (out, r) = run("dup", &[(0x8100_0000, "pass", LEAF), (0xbfc0_0000, "pass", LEAF), (0x8101_0000, "pass", CALLER)], &[]);
    assert_eq!(r.included, 1);
    assert_eq!(r.skipped.len(), 2);
    assert!(check(&out).0);
}

#[test]
fn output_inside_a_git_checkout_is_refused() {
    let d = dir("git");
    fs::create_dir_all(d.join("repo/.git")).unwrap();
    let e = generate(&d.join("units"), "{}", &d.join("repo/out"), &d.join("rt"), None, None, &BTreeSet::new()).unwrap_err();
    assert!(e.to_string().contains("git"), "{e}");
}

#[test]
fn a_listed_hand_written_routine_replaces_the_translated_one() {
    let d = dir("hand");
    fs::create_dir_all(d.join("hand")).unwrap();
    fs::write(d.join("hand/routines.tsv"), "# comment\n0x81000000\tleaf\twhy\n0x81000100\tjump\twhy\n").unwrap();
    fs::write(d.join("hand/r_81000000.rs"), LEAF.replace("    a0\n", "    a0 + 1\n")).unwrap();
    fs::write(d.join("hand/r_81000100.rs"), "pub use recomp_rt::jump;\n").unwrap();
    fs::write(d.join("rt/src/lib.rs"), "#![no_std]\npub unsafe fn jump() {}\n").unwrap();
    // the caller knows the second routine by its address only
    let caller = CALLER.replace("fn outside(a0: ::core::ffi::c_int);", "fn fn_81000100();").replace("outside(1)", "fn_81000100()");
    fs::write(d.join("units/r_81000000.rs"), LEAF).unwrap();
    fs::write(d.join("units/r_81010000.rs"), caller).unwrap();
    let results = r#"{"0x81000000": {"status": "pass"}, "0x81010000": {"status": "pass"}}"#;
    let out = d.join("out");
    let r = generate(&d.join("units"), results, &out, &d.join("rt"), Some(&d.join("hand")), None, &BTreeSet::new()).unwrap();
    assert_eq!((r.included, r.missing.len()), (3, 0));
    assert!(fs::read_to_string(out.join("src/hand/r_81000000.rs")).unwrap().contains("a0 + 1"));
    assert!(!out.join("src/g_8100").exists());
    let (ok, err) = check(&out);
    assert!(ok, "{err}");

    fs::write(d.join("hand/routines.tsv"), "0x81000000\tother\twhy\n").unwrap();
    let e = generate(&d.join("units"), results, &out, &d.join("rt"), Some(&d.join("hand")), None, &BTreeSet::new()).unwrap_err();
    assert!(e.to_string().contains("the list says other"), "{e}");
}

#[test]
fn a_second_line_for_a_name_is_another_copy_of_the_hand_written_routine() {
    let d = dir("copy");
    fs::create_dir_all(d.join("hand")).unwrap();
    fs::write(d.join("hand/routines.tsv"), "0x81000000\tleaf\twhy\n0x81000200\tleaf\twhy\n").unwrap();
    fs::write(d.join("hand/r_81000000.rs"), LEAF).unwrap();
    fs::write(d.join("hand/callees.tsv"), "0x81000200\tour_name\n").unwrap();
    // the callers know the copy by its address, the translator's name for it and ours
    let caller = CALLER.replace("fn outside(a0: ::core::ffi::c_int);", "fn fn_81000200(a0: u32); fn theirs(a0: u32); fn our_name_81000200(a0: u32);");
    fs::write(d.join("units/r_81000200.rs"), LEAF.replace("fn leaf", "fn theirs")).unwrap();
    fs::write(d.join("units/r_81010000.rs"), caller.replace("outside(1)", "fn_81000200(1); theirs(2); our_name_81000200(3)")).unwrap();
    let results = r#"{"0x81000200": {"status": "pass"}, "0x81010000": {"status": "pass"}}"#;
    let out = d.join("out");
    let r = generate(&d.join("units"), results, &out, &d.join("rt"), Some(&d.join("hand")), None, &BTreeSet::new()).unwrap();
    assert_eq!((r.included, r.missing.len()), (2, 0), "{:?}", r.missing);
    assert!(!out.join("src/g_8100").exists());
    let (ok, err) = check(&out);
    assert!(ok, "{err}");
}

#[test]
fn a_hand_declaration_reaches_a_translated_routine_by_the_name_callees_gives_its_address() {
    let d = dir("callees");
    fs::create_dir_all(d.join("hand")).unwrap();
    fs::write(d.join("hand/routines.tsv"), "0x81000100\tstart\twhy\n").unwrap();
    fs::write(d.join("hand/r_81000100.rs"), CALLER.replace("leaf", "our_name").replace("caller", "start")).unwrap();
    fs::write(d.join("hand/callees.tsv"), "# comment\n0x81000000\tour_name\n").unwrap();
    fs::write(d.join("units/r_81000000.rs"), LEAF).unwrap();
    let results = r#"{"0x81000000": {"status": "pass"}}"#;
    let out = d.join("out");
    let r = generate(&d.join("units"), results, &out, &d.join("rt"), Some(&d.join("hand")), None, &BTreeSet::new()).unwrap();
    assert_eq!(r.missing, [("outside".to_string(), 1, "no unit".to_string())]);
    assert!(fs::read_to_string(out.join("src/routines.rs")).unwrap().contains("::leaf as our_name;"));
    let (ok, err) = check(&out);
    assert!(ok, "{err}");

    // a routine that failed its check is missing under our name, for its own reason
    let results = r#"{"0x81000000": {"status": "differs"}}"#;
    let r = generate(&d.join("units"), results, &out, &d.join("rt"), Some(&d.join("hand")), None, &BTreeSet::new()).unwrap();
    assert!(r.missing.contains(&("our_name".to_string(), 1, "differs".to_string())), "{:?}", r.missing);
}

#[test]
fn a_translated_call_to_the_reset_routine_does_not_bind_to_our_reset_half() {
    let d = dir("reset");
    fs::create_dir_all(d.join("hand")).unwrap();
    fs::write(d.join("hand/routines.tsv"), "0x81000000\trecomp_reset\twhy\n").unwrap();
    fs::write(d.join("hand/r_81000000.rs"), LEAF.replace("fn leaf", "fn recomp_reset")).unwrap();
    let caller = CALLER.replace("    fn leaf(a0: ::core::ffi::c_uint) -> ::core::ffi::c_uint;\n", "    fn fn_81000000();\n");
    fs::write(d.join("units/r_81000100.rs"), caller.replace("leaf(a0)", "fn_81000000();\n    a0")).unwrap();
    let results = r#"{"0x81000000": {"status": "differs"}, "0x81000100": {"status": "pass"}}"#;
    let out = d.join("out");
    let r = generate(&d.join("units"), results, &out, &d.join("rt"), Some(&d.join("hand")), None, &BTreeSet::new()).unwrap();
    assert!(r.missing.iter().any(|m| m.0 == "fn_81000000"), "{:?}", r.missing);
    let (ok, err) = check(&out);
    assert!(ok, "{err}");
}

// the units suffix a name with the address when two routines have it
#[test]
fn a_suffixed_name_reaches_the_hand_written_routine_at_its_address() {
    let d = dir("suffixed");
    fs::create_dir_all(d.join("hand")).unwrap();
    fs::write(d.join("hand/routines.tsv"), "0x81000000\tleaf\twhy\n0x81000200\tother\twhy\n").unwrap();
    fs::write(d.join("hand/r_81000000.rs"), LEAF).unwrap();
    fs::write(d.join("hand/r_81000200.rs"), LEAF.replace("fn leaf", "fn other")).unwrap();
    fs::write(d.join("hand/callees.tsv"), "0x81000200\tour_name\n").unwrap();
    let caller = CALLER.replace("fn leaf(", "fn leaf_81000000(").replace("leaf(a0)", "leaf_81000000(our_name_81000200(a0))");
    let caller = caller.replace("    fn outside", "    fn our_name_81000200(a0: ::core::ffi::c_uint) -> ::core::ffi::c_uint;\n    fn outside");
    fs::write(d.join("units/r_81000100.rs"), caller).unwrap();
    let results = r#"{"0x81000100": {"status": "pass"}}"#;
    let out = d.join("out");
    let r = generate(&d.join("units"), results, &out, &d.join("rt"), Some(&d.join("hand")), None, &BTreeSet::new()).unwrap();
    assert_eq!(r.missing, [("outside".to_string(), 1, "no unit".to_string())]);
    let (ok, err) = check(&out);
    assert!(ok, "{err}");
}

#[test]
fn units_reach_the_rules_register_file_as_crate_registers() {
    let d = dir("registers");
    fs::write(d.join("registers.rs"), "#![allow(dead_code)]\npub const CONTROL: u32 = 0xb400_0008;\n").unwrap();
    let unit = LEAF.replace("    a0\n", "    a0 + crate::registers::CONTROL\n");
    fs::write(d.join("units/r_81000000.rs"), unit).unwrap();
    let results = r#"{"0x81000000": {"status": "pass"}}"#;
    let out = d.join("out");
    generate(&d.join("units"), results, &out, &d.join("rt"), None, Some(&d.join("registers.rs")), &BTreeSet::new()).unwrap();
    let (ok, err) = check(&out);
    assert!(ok, "{err}");
}

#[test]
fn an_origin_crate_names_its_routines_by_64_bit_address() {
    let d = dir("origin");
    let caller = CALLER.replace("fn outside(a0: ::core::ffi::c_int);", "fn fn_c00000001fc00040();").replace("outside(1)", "fn_c00000001fc00040()");
    fs::write(d.join("units/r_c00000001fc00000.rs"), LEAF).unwrap();
    fs::write(d.join("units/r_c00000001fc00080.rs"), caller).unwrap();
    let results = r#"{"0xc00000001fc00000": {"status": "pass"}, "0xc00000001fc00080": {"status": "pass"}}"#;
    let out = d.join("out");
    let r = generate_for(&IP27, &d.join("units"), results, &out, &d.join("rt"), None, None, &BTreeSet::new()).unwrap();
    assert_eq!((r.included, r.missing.len()), (2, 1));
    assert!(fs::read_to_string(out.join("Cargo.toml")).unwrap().contains("name = \"recomp-ip27\""));
    assert!(fs::read_to_string(out.join("src/routines.rs")).unwrap().contains("r_c00000001fc00080::caller;"));
    let (ok, err) = check(&out);
    assert!(ok, "{err}");
}

#[test]
fn a_routine_that_never_returns_and_matched_as_far_as_checked_is_linked() {
    let (_, r) = run("prefix", &[(0x8100_0000, "pass", LEAF), (0x8101_0000, "passprefix", CALLER)], &[]);
    assert_eq!(r.included, 2);
}

#[test]
fn a_routine_under_a_runtime_symbol_without_its_signature_is_exported_under_another_name() {
    // SGI's memset returns nothing, which rustc refuses under C's name; its memcpy takes what C's does
    let memset = "#[no_mangle]\npub unsafe extern \"C\" fn memset(a0: i32, a1: i32, a2: i32) {}\n";
    let memcpy = "#[no_mangle]\npub unsafe extern \"C\" fn memcpy(a0: *mut u8, a1: *const u8, a2: usize) -> *mut u8 {\n    a0\n}\n";
    let caller = CALLER.replace("fn outside(a0: ::core::ffi::c_int);", "fn memset(a0: i32, a1: i32, a2: i32);").replace("outside(1)", "memset(1, 2, 3)");
    let (out, r) = run("runtime", &[(0x8100_0000, "pass", memset), (0x8101_0000, "pass", memcpy), (0x8102_0000, "pass", LEAF), (0x8103_0000, "pass", &caller)], &[]);
    assert_eq!((r.included, r.missing.len(), r.signatures.len()), (4, 0, 0));
    let routines = fs::read_to_string(out.join("src/routines.rs")).unwrap();
    assert!(routines.contains("::r_81000000::sgi_memset;") && routines.contains("::sgi_memset as memset;"), "{routines}");
    assert!(routines.contains("::r_81010000::memcpy;"), "{routines}");
    let (ok, err) = check(&out);
    assert!(ok, "{err}");
}

#[test]
fn callers_of_the_hand_written_instruction_cache_fill_pass_its_address_unsigned() {
    let d = dir("fill");
    let caller = CALLER
        .replace("fn outside(a0: ::core::ffi::c_int);", "fn icache_fill_block(a0: u32);")
        .replace("outside(1)", "icache_fill_block(1)");
    fs::write(d.join("units/r_81000000.rs"), LEAF).unwrap();
    fs::write(d.join("units/r_81010000.rs"), caller).unwrap();
    let results = r#"{"0x81000000": {"status": "pass"}, "0x81010000": {"status": "pass"}, "0x81006640": {"status": "differs"}}"#;
    let hand = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../recomp/hand");
    let r = generate(&d.join("units"), results, &d.join("out"), &d.join("rt"), Some(&hand), None, &BTreeSet::new()).unwrap();
    assert!(!r.signatures.iter().any(|s| s.callee == "icache_fill_block"), "{:?}", r.signatures);
}

#[test]
fn a_variadic_caller_keeps_its_declaration_of_a_routine_that_takes_its_argument_registers_by_name() {
    let print = "#[no_mangle]\npub unsafe extern \"C\" fn print(a0: *const u8, a1: u64, a2: u64, a3: u64) {}\n";
    let caller = CALLER.replace("fn outside(a0: ::core::ffi::c_int);", "fn print(a0: *const u8, ...);").replace("outside(1)", "print(0 as *const u8, 1u64)");
    let (out, report) = run("variadic", &[(1, "pass", LEAF), (2, "pass", &caller), (3, "pass", print)], &[]);
    let text = fs::read_to_string(out.join("src/g_0000/r_00000002.rs")).unwrap();
    assert!(text.contains("fn print(") && !text.contains("use crate::routines::print;"), "{text}");
    assert!(report.signatures.iter().any(|s| s.callee == "print"));
    let (ok, errors) = check(&out);
    assert!(ok, "{errors}");
}

#[test]
fn a_hook_runs_after_its_callers_call_on_a_little_endian_cpu() {
    let d = dir("hook");
    let hand = d.join("recomp/hand");
    fs::create_dir_all(&hand).unwrap();
    fs::create_dir_all(d.join("crates/arcfw/src")).unwrap();
    fs::write(d.join("crates/arcfw/Cargo.toml"), "[package]\nname = \"arcfw\"\nversion = \"0.0.0\"\n").unwrap();
    fs::write(d.join("crates/arcfw/src/lib.rs"), "#![no_std]\n").unwrap();
    fs::write(hand.join("routines.tsv"), "").unwrap();
    fs::write(hand.join("hooks.tsv"), "# comment\n0x81000100\t0x81000000\tafter\twhy\n").unwrap();
    fs::write(hand.join("after.rs"), "pub unsafe fn run() {}\n").unwrap();
    let callee = "#[no_mangle]\npub unsafe extern \"C\" fn draw() {}\n";
    let caller = "extern \"C\" {\n    fn draw();\n}\n#[no_mangle]\npub unsafe extern \"C\" fn start() {\n    draw();\n}\n";
    fs::write(d.join("units/r_81000000.rs"), callee).unwrap();
    fs::write(d.join("units/r_81000100.rs"), caller).unwrap();
    let results = r#"{"0x81000000": {"status": "pass"}, "0x81000100": {"status": "pass"}}"#;
    let out = d.join("out");
    generate(&d.join("units"), results, &out, &d.join("rt"), Some(&hand), None, &BTreeSet::new()).unwrap();
    let unit = fs::read_to_string(out.join("src/g_8100/r_81000100.rs")).unwrap();
    assert!(unit.contains("#[cfg(not(target_endian = \"little\"))]\nuse crate::routines::draw;"), "{unit}");
    assert!(unit.contains("crate::routines::draw();\n    crate::hooks::after::run();"), "{unit}");
    // the host is little-endian, so the hook is what compiles
    let (ok, err) = check(&out);
    assert!(ok, "{err}");

    fs::write(hand.join("hooks.tsv"), "0x81000000\t0x81000100\tafter\twhy\n").unwrap();
    let e = generate(&d.join("units"), results, &out, &d.join("rt"), Some(&hand), None, &BTreeSet::new()).unwrap_err();
    assert!(e.to_string().contains("does not call"), "{e}");
}

#[test]
fn a_translated_access_that_may_reach_a_device_goes_through_the_runtime() {
    let unit = "extern \"C\" {\n    static mut g_81000000: *mut u32;\n}\n#[no_mangle]\n\
pub unsafe extern \"C\" fn poll(a: *mut u32, b: *mut u64) {\n    \
    let mut frame = [0u32; 2];\n    \
    ::core::ptr::write_volatile(a, core::ptr::read_volatile::<u32>(a));\n    \
    recomp_rt::store64(b, recomp_rt::load64(b));\n    \
    ::core::ptr::write_volatile((&raw mut frame as *mut u32).offset(1), 0);\n    \
    ::core::ptr::write_volatile(\n        \
        ::core::ptr::read_volatile((::core::ptr::addr_of_mut!(g_81000000) as usize) as *mut u32)\n            \
        .wrapping_add(8) as *mut u32,\n        1,\n    );\n}\n";
    let (out, _) = run("bus", &[(0x8100_0100, "pass", unit)], &[]);
    let text = fs::read_to_string(out.join("src/g_8100/r_81000100.rs")).unwrap();
    assert!(text.contains("recomp_rt::bus_write(a, recomp_rt::bus_read::<u32>(a));"), "{text}");
    assert!(text.contains("recomp_rt::bus_store64(b, recomp_rt::bus_load64(b));"), "{text}");
    // a local and a static are RAM; a pointer read from a static may name a device
    assert!(text.contains("::core::ptr::write_volatile((&raw mut frame"), "{text}");
    assert!(text.contains("::core::ptr::read_volatile((::core::ptr::addr_of_mut!(g_81000000)"), "{text}");
    assert!(text.contains("recomp_rt::bus_write(\n"), "{text}");
}

#[test]
fn only_an_access_proven_to_be_ram_stays_plain() {
    let unit = "extern \"C\" {\n    static mut g_81000000: [u32; 4];\n    static mut g_bf390000: u32;\n}\n#[no_mangle]\n\
pub unsafe extern \"C\" fn walk(a: *mut u32, n: i32) {\n    \
    let mut table: *mut u32 = core::ptr::null_mut::<u32>();\n    \
    let mut mixed: *mut u32 = core::ptr::null_mut::<u32>();\n    \
    let mut taken: *mut u32 = core::ptr::null_mut::<u32>();\n    \
    let mut at: i32 = 0;\n    \
    table = ::core::ptr::addr_of_mut!(g_81000000) as *mut u32;\n    \
    mixed = table;\n    mixed = a;\n    \
    taken = table;\n    outside(&mut taken);\n    \
    at = (::core::ptr::addr_of_mut!(g_81000000) as i32) + n * 4;\n    \
    ::core::ptr::write_volatile(table.offset(n as isize), 1);\n    \
    ::core::ptr::write_volatile(at as *mut u32, 2);\n    \
    ::core::ptr::write_volatile(0xa0001020usize as *mut u32, 3);\n    \
    ::core::ptr::write_volatile((-(0x40c70000 as i32) + 4) as *mut u32, 4);\n    \
    ::core::ptr::write_volatile(mixed, 5);\n    \
    ::core::ptr::write_volatile(taken, 6);\n    \
    ::core::ptr::write_volatile(0xbf390000usize as *mut u32, 7);\n    \
    ::core::ptr::write_volatile((0xa0000000u32 | n as u32) as *mut u32, 8);\n    \
    ::core::ptr::write_volatile((0xa0000000usize as *mut u32).offset(n as isize), 9);\n    \
    ::core::ptr::write_volatile(::core::ptr::addr_of_mut!(g_bf390000), 10);\n}\n";
    let (out, r) = run("ram", &[(0x8100_0100, "pass", unit)], &[]);
    let text = fs::read_to_string(out.join("src/g_8100/r_81000100.rs")).unwrap();
    for (value, ram) in [(1, true), (2, true), (3, true), (4, false), (5, false), (6, false), (7, false), (8, false), (9, false), (10, false)] {
        let line = text.lines().find(|l| l.ends_with(&format!(", {value});"))).unwrap();
        assert_eq!(line.contains("core::ptr::write_volatile"), ram, "{line}");
        assert_eq!(line.contains("recomp_rt::bus_write"), !ram, "{line}");
    }
    assert_eq!((r.ram_accesses, r.bus_accesses), (3, 7));
}

#[test]
fn an_indy_crate_sends_its_device_accesses_to_the_runtime_too() {
    let unit = "#[no_mangle]\npub unsafe extern \"C\" fn poll(a: *mut u32) {\n    \
::core::ptr::write_volatile(0xa8720000usize as *mut u32, 1);\n    \
::core::ptr::write_volatile(0xbfbd9833usize as *mut u8, 2);\n    \
::core::ptr::write_volatile(0x9fa00004usize as *mut u32, 3);\n    \
::core::ptr::write_volatile(a, 4);\n}\n";
    let d = dir("indy-bus");
    fs::create_dir_all(d.join("units")).unwrap();
    fs::write(d.join("units/r_bfc00400.rs"), unit).unwrap();
    let results = r#"{"0xbfc00400": {"status": "pass"}}"#;
    let out = d.join("crate");
    let rt = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../recomp/rt");
    let image = &recomp_crate::images::IP24;
    let r = recomp_crate::generate_for(image, &d.join("units"), results, &out, &rt, None, None, &BTreeSet::new()).unwrap();
    let text = fs::read_to_string(out.join("src/g_bfc0/r_bfc00400.rs")).unwrap();
    for (value, ram) in [(1, true), (2, false), (3, false), (4, false)] {
        let line = text.lines().find(|l| l.ends_with(&format!(", {value});"))).unwrap();
        assert_eq!(line.contains("recomp_rt::bus_write"), !ram, "{line}");
    }
    assert_eq!((r.ram_accesses, r.bus_accesses), (1, 3));
    // and the runtime takes the Indy's addresses for them, not the O2's byte order
    assert!(fs::read_to_string(out.join("Cargo.toml")).unwrap().contains("features = [\"ip24\"]"));
}

#[test]
fn a_word_read_through_a_halfword_pointer_is_two_halfword_loads() {
    let unit = "#[no_mangle]\npub unsafe extern \"C\" fn glyph(arg0: *mut u16, b: *mut u32) {\n    \
let mut p: *mut u16 = core::ptr::null_mut::<u16>();\n    \
p = arg0;\n    \
::core::ptr::write_volatile(b, ::core::ptr::read_volatile(p as *mut u32));\n    \
::core::ptr::write_volatile(b, ::core::ptr::read_volatile(arg0 as *mut u32));\n    \
::core::ptr::write_volatile(b, ::core::ptr::read_volatile(b as *mut u32));\n}\n";
    let (out, _) = run("halves", &[(0x8100_0100, "pass", unit)], &[]);
    let text = fs::read_to_string(out.join("src/g_8100/r_81000100.rs")).unwrap();
    assert!(text.contains("recomp_rt::read_halves(p as *mut u32)"), "{text}");
    assert!(text.contains("recomp_rt::read_halves(arg0 as *mut u32)"), "{text}");
    assert!(text.contains("recomp_rt::bus_read(b as *mut u32)"), "{text}");
}

#[test]
fn a_piece_of_a_scalar_is_found_at_the_other_end_on_a_little_endian_cpu() {
    for method in ["offset", "wrapping_offset"] {
        let unit = format!("#[no_mangle]\npub unsafe extern \"C\" fn low(mut arg1: u32) -> u16 {{\n    \
::core::ptr::read_volatile((&raw mut arg1 as *mut i8).{method}(2i32 as isize) as *mut u16)\n}}\n");
        let (out, _) = run(&format!("piece-{method}"), &[(0x8100_0100, "pass", &unit)], &[]);
        let text = fs::read_to_string(out.join("src/g_8100/r_81000100.rs")).unwrap();
        assert!(text.contains(&format!(".{method}(if cfg!(target_endian = \"little\") {{ 0 }} else {{ 2 }}) as *mut u16")), "{text}");
        let (ok, err) = check(&out);
        assert!(ok, "{err}");
    }
}

#[test]
fn a_byte_of_a_word_global_is_read_from_the_other_end_on_a_little_endian_cpu() {
    let writer = "#[no_mangle]\npub unsafe extern \"C\" fn put(v: u32) {\n    \
::core::ptr::write_volatile(0xa8720004usize as *mut u32, v);\n}\n";
    let reader = "#[no_mangle]\npub unsafe extern \"C\" fn get() -> u8 {\n    \
::core::ptr::read_volatile::<u8>(0xa8720007usize as *mut u8)\n        \
+ ::core::ptr::read_volatile::<u8>(0xa8720009usize as *mut u8)\n}\n";
    // the decompiler casts an address through a byte pointer on the way to a word one
    let base = "#[no_mangle]\npub unsafe extern \"C\" fn base() -> *mut u32 {\n    0xa8720004u32 as *mut u8 as *mut u32\n}\n";
    let d = dir("word-byte");
    fs::write(d.join("units/r_bfc00600.rs"), base).unwrap();
    fs::write(d.join("units/r_bfc00400.rs"), writer).unwrap();
    fs::write(d.join("units/r_bfc00500.rs"), reader).unwrap();
    let results = r#"{"0xbfc00400": {"status": "pass"}, "0xbfc00500": {"status": "pass"}, "0xbfc00600": {"status": "pass"}}"#;
    let out = d.join("crate");
    let rt = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../recomp/rt");
    let image = &recomp_crate::images::IP24;
    recomp_crate::generate_for(image, &d.join("units"), results, &out, &rt, None, None, &BTreeSet::new()).unwrap();
    let text = fs::read_to_string(out.join("src/g_bfc0/r_bfc00500.rs")).unwrap();
    assert!(text.contains("(if cfg!(target_endian = \"little\") { 0xa8720004usize } else { 0xa8720007usize }) as *mut u8"), "{text}");
    let base = fs::read_to_string(out.join("src/g_bfc0/r_bfc00600.rs")).unwrap();
    assert!(base.contains("0xa8720004u32 as *mut u8") && !base.contains("cfg!"), "{base}");
    // nothing stores a word there, so it is a byte of its own
    assert!(text.contains("(0xa8720009usize as *mut u8)"), "{text}");
}

#[test]
fn a_word_the_decompiler_stores_as_bytes_keeps_its_value_on_a_little_endian_cpu() {
    let stores = |name: &str, ty: &str, values: [u32; 4]| {
        let body: String = (8..12).zip(values).map(|(at, v)| format!("    ::core::ptr::write_volatile(p.offset({at}i32 as isize), {v});\n")).collect();
        format!("#[no_mangle]\npub unsafe extern \"C\" fn {name}(mut p: *mut {ty}) {{\n{body}}}\n")
    };
    let word = stores("count", "u8", [0, 0, 0, 3]);
    let wrapping = stores("total", "u8", [0, 0, 0, 3]).replace("offset", "wrapping_offset");
    let bytes = stores("name", "u8", [83, 71, 73, 0]);
    let words = stores("table", "u32", [0, 0, 0, 3]);
    let (out, _) = run("split-word", &[(0x8100_0100, "pass", &word), (0x8100_0200, "pass", &bytes), (0x8100_0300, "pass", &words), (0x8100_0400, "pass", &wrapping)], &[]);
    let read = |a: &str| fs::read_to_string(out.join(format!("src/g_8100/r_{a}.rs"))).unwrap();
    assert!(read("81000100").contains("p.offset(if cfg!(target_endian = \"little\") { 11 } else { 8 }), 0)"), "{}", read("81000100"));
    assert!(read("81000100").contains("p.offset(if cfg!(target_endian = \"little\") { 8 } else { 11 }), 3)"), "{}", read("81000100"));
    assert!(read("81000400").contains("p.wrapping_offset(if cfg!(target_endian = \"little\") { 8 } else { 11 }), 3)"), "{}", read("81000400"));
    assert!(!read("81000200").contains("cfg!") && !read("81000300").contains("cfg!"));
}
