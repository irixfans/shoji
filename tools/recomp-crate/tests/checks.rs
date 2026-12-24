//! The crate step's checks, each against a planted violation. Needs cargo clippy.

use recomp_crate::generate;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Assembles one crate from `units` and lints it with clippy on the host.
fn assemble(name: &str, units: &[&str]) -> (PathBuf, PathBuf) {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&d);
    for sub in ["units", "rt/src"] {
        fs::create_dir_all(d.join(sub)).unwrap();
    }
    fs::write(d.join("rt/Cargo.toml"), "[package]\nname = \"recomp-rt\"\nversion = \"0.0.0\"\n").unwrap();
    fs::write(d.join("rt/src/lib.rs"), "#![no_std]\n").unwrap();
    let mut results = Vec::new();
    for (n, text) in units.iter().enumerate() {
        let addr = 0x8100_0000 + 0x100 * n;
        fs::write(d.join(format!("units/r_{addr:08x}.rs")), text).unwrap();
        results.push(format!("\"0x{addr:08x}\": {{\"status\": \"pass\"}}"));
    }
    let out = d.join("out");
    let results = format!("{{{}}}", results.join(","));
    generate(&d.join("units"), &results, &out, &d.join("rt"), None, None, &BTreeSet::new()).unwrap();
    let o = Command::new(env!("CARGO"))
        .args(["clippy", "--offline", "--message-format=json", "--", "--cap-lints", "warn"])
        .current_dir(&out)
        .env("CARGO_TARGET_DIR", out.join("target"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let json = d.join("clippy.json");
    fs::write(&json, o.stdout).unwrap();
    (out, json)
}

fn check(args: &[&str], out: &Path, json: &Path) -> (bool, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_recomp-crate")).arg("check").args(args).arg(out).arg(json).output().unwrap();
    (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

/// The counts `report.tsv` gives, in the order it gives them.
fn counts(out: &Path) -> Vec<(String, usize)> {
    let report = fs::read_to_string(out.join("report.tsv")).unwrap();
    report
        .lines()
        .filter_map(|l| l.strip_prefix("check\t"))
        .map(|l| l.split_once('\t').map(|(c, n)| (c.to_string(), n.parse().unwrap())).unwrap())
        .collect()
}

fn expected(n: [usize; 6]) -> Vec<(String, usize)> {
    ["asm", "raw address", "unnamed routine", "register name", "state machine", "clippy"].iter().map(|c| c.to_string()).zip(n).collect()
}

// the feature is what c2rust asks for; it is stable now, so the crate must not
const CLEAN: &str = r#"#![feature(raw_ref_op, label_break_value, c_variadic)]
#[no_mangle]
pub extern "C" fn clean(x: u32) -> u32 {
    x + 1
}
"#;

#[test]
fn a_clean_crate_counts_nothing_and_passes_strict() {
    let (out, json) = assemble("clean", &[CLEAN]);
    let (ok, said) = check(&["--strict"], &out, &json);
    assert!(ok, "{said}");
    assert_eq!(counts(&out), expected([0; 6]));
}

#[test]
fn each_check_counts_its_planted_violation() {
    let planted: [(&str, &str, [usize; 6], &str); 6] = [
        ("asm", "/// # Safety\n/// None.\npub unsafe fn planted() {\n    core::arch::asm!(\"nop\");\n}\n", [1, 0, 0, 0, 0, 0], "asm"),
        (
            "call",
            "/// # Safety\n/// None.\npub unsafe fn planted() {\n    core::mem::transmute::<usize, unsafe fn()>(0x9fc00400)();\n}\n",
            [0, 1, 0, 0, 0, 0],
            "0x9fc00400",
        ),
        ("register", "pub fn planted(a0: u32) -> u32 {\n    a0\n}\n", [0, 0, 0, 2, 0, 0], "a0"),
        (
            "state",
            "pub fn planted(mut s: u32) {\n    loop {\n        match s {\n            0 => s = 1,\n            1 => s = 2,\n            _ => break,\n        }\n    }\n}\n",
            [0, 0, 0, 0, 1, 0],
            "s",
        ),
        ("clippy", "pub fn planted(x: u32) -> u32 {\n    return x;\n}\n", [0, 0, 0, 0, 0, 1], "clippy::needless_return"),
        // the generated crate may not allow this away
        ("unused", "pub fn planted() {\n    let x = 1;\n}\n", [0, 0, 0, 0, 0, 1], "unused_variables"),
    ];
    for (name, unit, n, what) in planted {
        let (out, json) = assemble(name, &[unit]);
        let (ok, said) = check(&[], &out, &json);
        assert!(ok, "{name}: {said}");
        assert_eq!(counts(&out), expected(n), "{name}");
        let findings = fs::read_to_string(out.join("findings.tsv")).unwrap();
        assert!(findings.contains("src/g_8100/r_81000000.rs\t") && findings.trim_end().ends_with(what), "{name}: {findings}");
        let (ok, said) = check(&["--strict"], &out, &json);
        assert!(!ok && said.contains(&format!("{} findings", n.iter().sum::<usize>())), "{name}: {said}");
    }
}

#[test]
fn a_clippy_run_that_did_not_finish_is_not_a_clean_one() {
    let (out, json) = assemble("unfinished", &[CLEAN]);
    fs::write(&json, "{\"reason\":\"build-finished\",\"success\":false}\n").unwrap();
    let (ok, said) = check(&[], &out, &json);
    assert!(!ok && said.contains("did not finish"), "{said}");
}
