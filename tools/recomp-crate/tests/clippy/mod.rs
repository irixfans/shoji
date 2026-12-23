use std::path::Path;
use std::process::Command;

/// What the checks find in the hand-written files of the crate in `out`, built for `spec`.
pub fn hand_findings(out: &Path, spec: &Path, target: &Path) -> Vec<recomp_crate::checks::Finding> {
    let o = Command::new("cargo")
        .args(["clippy", "--release", "--target"])
        .arg(spec)
        .args(["-Zbuild-std=core,compiler_builtins", "-Zjson-target-spec", "--message-format=json", "--", "--cap-lints", "warn"])
        .current_dir(out)
        .env("CARGO_TARGET_DIR", target)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let checks = recomp_crate::checks::check(out, &String::from_utf8(o.stdout).unwrap()).unwrap();
    checks.findings.into_iter().filter(|f| f.file.starts_with("src/hand/")).collect()
}
