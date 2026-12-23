//! `recomp-link` measuring an Origin PROM's crate. Runs in the toolchain image: it builds for MIPS64.

use recomp_crate::images::{Image, IP27, IP35};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const LOAD: u64 = 0xc000_0000_1fc0_0000;

// calls a routine nothing translated, and names SGI's code by its address and by the reset-vector alias
const ENTRY: &str = r#"extern "C" {
    fn leaf(a0: u64) -> u64;
    fn gone();
    static mut g_c00000001fc01000: u8;
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    gone();
    core::ptr::write_volatile(core::ptr::addr_of_mut!(g_c00000001fc01000), leaf(41) as u8);
    core::ptr::write_volatile(0xffffffff80002000u64 as *mut u64, 0xc00000001fc00040u64);
    core::ptr::write_volatile(0xffffffff80002008u64 as *mut u64, 0xffffffffbfc00040u64);
}
"#;

const LEAF: &str = r#"#[no_mangle]
pub unsafe extern "C" fn leaf(a0: u64) -> u64 {
    core::ptr::read_volatile(&a0) + 1
}
"#;

/// Facts with no region kinds, as chips records the Origin PROMs: two routines, then data holding a pointer to `leaf`.
fn facts(d: &Path, segment: &str) {
    let mut seg = vec![0u8; 0x2000];
    seg[0x1000..0x1008].copy_from_slice(&(LOAD + 0x100).to_be_bytes());
    fs::write(d.join("sgi.bin"), &seg).unwrap();
    let sha: String = Sha256::digest(&seg).iter().map(|b| format!("{b:02x}")).collect();
    let prom = format!(r#"{{"segments": [{{"name": "{segment}", "load": "{LOAD:#x}", "sha256": "{sha}", "regions": []}}]}}"#);
    fs::write(d.join("facts.prom.json"), prom).unwrap();
    let at = |a: u64| format!(r#""address": {{"segment": "{segment}", "address": "{a:#x}"}}"#);
    let code = format!(
        r#"{{"functions": [{{{}, "size": "0x100"}}, {{{}, "name": "leaf", "size": "0x40"}}],
            "data": [{{{}, "size": "0x8", "type": "unsigned long long"}}], "objects": [{{{}, "size": "0x10"}}]}}"#,
        at(LOAD),
        at(LOAD + 0x100),
        at(LOAD + 0x1000),
        at(LOAD + 0x3000)
    );
    fs::write(d.join("facts.code.json"), code).unwrap();
    let pointer = format!(
        r#"[{{"segment": "{segment}", "address": "{:#x}", "width": 8, "target": "{:#x}", "target_kind": "routine", "target_row": "{:#x}", "sure": true, "why": "test"}}]"#,
        LOAD + 0x1000,
        LOAD + 0x100,
        LOAD + 0x100
    );
    fs::write(d.join("facts.pointers.json"), pointer).unwrap();
}

fn run(image: &Image, order: &str, options: &[&str]) -> (PathBuf, bool, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("origin-{}-{order}-{}", image.name, options.len()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("units")).unwrap();
    fs::write(d.join(format!("units/r_{LOAD:016x}.rs")), ENTRY).unwrap();
    fs::write(d.join(format!("units/r_{:016x}.rs", LOAD + 0x100)), LEAF).unwrap();
    let results = format!(r#"{{"{LOAD:#x}": {{"status": "pass"}}, "{:#x}": {{"status": "pass"}}}}"#, LOAD + 0x100);
    recomp_crate::generate_for(image, &d.join("units"), &results, &d.join("crate"), &root.join("recomp/rt"), None, None, &BTreeSet::new())
        .unwrap();
    facts(&d, image.segment);
    let o = Command::new(env!("CARGO_BIN_EXE_recomp-link"))
        .arg(d.join("crate"))
        .arg(root.join(format!("ip27/prom/targets/{order}-r10000-none.json")))
        .arg(d.join("out"))
        .arg("--facts")
        .arg(d.join("facts"))
        .arg("--segment")
        .arg(d.join("sgi.bin"))
        .args(options)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    (d.join("out"), o.status.success(), said)
}

#[test]
fn an_origin_crate_is_linked_and_measured_in_both_byte_orders() {
    for (image, order) in [(&IP27, "mips64"), (&IP27, "mips64el"), (&IP35, "mips64"), (&IP35, "mips64el")] {
        let (out, ok, said) = run(image, order, &["--measure"]);
        assert!(ok, "{said}");
        // the facts give no regions: what follows the last routine is data
        assert!(said.contains("SGI data: 0x1ec0 bytes at 0xc00000001fc00140..0xc00000001fc02000"), "{said}");
        assert!(said.contains("constants into SGI's code: 1 cached, 1 uncached"), "{said}");
        assert!(said.contains("pointers: 1 rewritten, 0 unsure, 0 to missing routines"), "{said}");
        assert!(said.contains("unresolved: 1 code, 0 data"), "{said}");
        assert!(said.contains("missing\tcode\tgone\t1"), "{said}");
        assert!(said.contains("discarded: 0 routines"), "{said}");
        assert!(said.contains("code space: 0x140 bytes at 0xc00000001fc00000"), "{said}");
        assert_eq!(said.contains("little-endian data: 8 bytes swapped"), order == "mips64el", "{said}");
        assert!(!out.join("firmware.elf").exists());
    }
}

#[test]
fn an_origin_image_is_not_written() {
    for image in [&IP27, &IP35] {
        let (out, ok, said) = run(image, "mips64", &[]);
        assert!(!ok && said.contains(&format!("no image writer for {}", image.name)), "{said}");
        assert!(!out.join("firmware.elf").exists());
    }
}
