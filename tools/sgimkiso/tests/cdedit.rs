//! Host tests of the CD edits: the cabinet reader, the registry hive writer and what they do to a synthetic CD. No Microsoft bytes: the cabinet's blocks and the hive are made up.
mod common;
use common::*;
use sgimkiso::cab;
use sgimkiso::hive::{Hive, Key, Val};

#[test]
fn a_stored_cabinet_and_an_mszip_cabinet_with_a_dictionary_across_blocks_expand_to_their_file() {
    let want = format!("{}{}", text_part(0), text_part(1));
    let blocks = mszip_blocks();
    assert_eq!(cab::expand(&cabinet("display.inf", &blocks, true)).unwrap(), vec![("display.inf".to_string(), want.clone().into_bytes())]);
    assert_eq!(cab::expand(&stored_cabinet("a.txt", b"stored text")).unwrap(), vec![("a.txt".to_string(), b"stored text".to_vec())]);
    // the second block is only readable with the first as its window
    let alone = cabinet("x", &blocks[1..], true);
    assert!(cab::expand(&alone).is_err());
}

#[test]
fn a_damaged_cabinet_is_an_error_and_not_a_guess() {
    let mut c = cabinet("display.inf", &mszip_blocks(), true);
    assert!(cab::expand(b"not a cabinet at all").is_err());
    let n = c.len();
    c[n - 20] ^= 0x55;
    assert!(cab::expand(&c).is_err());
    assert!(cab::expand(&c[..n - 40]).is_err());
}

fn services(h: &Hive) -> Vec<String> {
    h.dump().unwrap().keys().filter(|k| k.starts_with("\\controlset001\\services\\")).filter(|k| k.matches('\\').count() == 3).map(|k| k.rsplit('\\').next().unwrap().to_string()).collect()
}

fn crime() -> Key {
    Key::new(
        "crime",
        vec![("Type", Val::Dword(1)), ("Start", Val::Dword(1)), ("ErrorControl", Val::Dword(0)), ("Group", Val::Sz("Video".into()))],
        vec![Key::new("Device0", vec![("InstalledDisplayDrivers", Val::MultiSz(vec!["crime".into()])), ("VgaCompatible", Val::Dword(0))], vec![])],
    )
}

#[test]
fn keys_added_to_a_hive_read_back_with_every_old_key_and_a_consistent_structure() {
    let old = Hive::open(template_hive()).unwrap();
    assert!(old.check().is_empty(), "{:?}", old.check());
    let mut h = Hive::open(template_hive()).unwrap();
    h.add_keys("ControlSet001\\Services", &[crime()]).unwrap();
    assert_eq!((h.bytes().len() - old.bytes().len()) % 4096, 0);
    let h = Hive::open(h.bytes().to_vec()).unwrap();
    assert!(h.check().is_empty(), "{:?}", h.check());
    assert_eq!(services(&h), ["atdisk", "beep", "crime", "jazzg364"]);
    let (od, nd) = (old.dump().unwrap(), h.dump().unwrap());
    for (k, v) in &od {
        assert_eq!(nd.get(k), Some(v), "{k} changed");
    }
    let dev = &nd["\\controlset001\\services\\crime\\device0"];
    assert_eq!(dev["installeddisplaydrivers"].2, b"c\0r\0i\0m\0e\0\0\0\0\0");
    assert_eq!(dev["vgacompatible"].1, 4);
    assert!(nd["\\controlset001\\services\\crime"].contains_key("errorcontrol"));
}

#[test]
fn a_key_that_is_already_there_or_a_missing_parent_is_refused() {
    let mut h = Hive::open(template_hive()).unwrap();
    assert!(h.add_keys("ControlSet001\\Services", &[Key::new("BEEP", vec![], vec![])]).unwrap_err().contains("already"));
    assert!(h.add_keys("ControlSet001\\Nothing", &[crime()]).unwrap_err().contains("no key"));
    assert!(h.add_keys("ControlSet001\\Services", &[crime(), crime()]).is_err());
    let mut bytes = template_hive();
    bytes[0x40] ^= 1;
    assert!(Hive::open(bytes).is_err(), "a hive whose header was changed has a wrong checksum");
}

#[test]
fn a_long_subkey_list_becomes_an_ri_of_lf_leaves_and_never_an_lh() {
    let mut h = Hive::open(template_hive()).unwrap();
    let many: Vec<Key> = (0..900).map(|i| Key::new(&format!("svc{i:04}"), vec![("Start", Val::Dword(4))], vec![])).collect();
    h.add_keys("ControlSet001\\Services", &many).unwrap();
    let h = Hive::open(h.bytes().to_vec()).unwrap();
    assert!(h.check().is_empty(), "{:?}", h.check());
    assert_eq!(services(&h).len(), 903);
    // NT 4.0 reads lf, li and ri; lh is a later format
    for i in (0x1000..h.bytes().len() - 8).step_by(8) {
        let size = i32::from_le_bytes(h.bytes()[i..i + 4].try_into().unwrap());
        assert!(!(size < 0 && h.bytes()[i + 4..i + 6] == *b"lh"), "an lh cell at {i:#x}");
    }
}

/// What `hivexsh` (libhivex, a reader that shares no code with ours) lists for a key's values.
fn hivexsh(hive: &std::path::Path, script: &str) -> Option<String> {
    use std::io::Write;
    let mut p = std::process::Command::new("hivexsh").arg(hive).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().ok()?;
    p.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(out.status.success(), "hivexsh: {}", String::from_utf8_lossy(&out.stderr));
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn an_independent_reader_sees_the_added_keys_and_values() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hivex");
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = Hive::open(template_hive()).unwrap();
    h.add_keys("ControlSet001\\Services", &[crime()]).unwrap();
    let p = dir.join("SYSTEM");
    std::fs::write(&p, h.bytes()).unwrap();
    let Some(svc) = hivexsh(&p, "cd \\ControlSet001\\Services\\crime\nlsval\n") else {
        eprintln!("no hivexsh here: skipped (tools/ntsetup/checkcd runs it on the real CD)");
        return;
    };
    for want in ["\"Start\"=dword:00000001", "\"Group\"=\"Video\""] {
        assert!(svc.contains(want), "missing {want} in {svc}");
    }
    let dev = hivexsh(&p, "cd \\ControlSet001\\Services\\crime\\Device0\nlsval\n").unwrap();
    for want in ["\"InstalledDisplayDrivers\"=hex(7):63,00,72,00,69,00,6d,00,65,00,00,00,00,00", "\"VgaCompatible\"=dword:00000000"] {
        assert!(dev.contains(want), "missing {want} in {dev}");
    }
    // the services on either side of the new one are still listed in order
    let all = hivexsh(&p, "cd \\ControlSet001\\Services\nls\n").unwrap();
    assert_eq!(all.split_whitespace().collect::<Vec<_>>(), ["Atdisk", "Beep", "crime", "jazzg364"]);
}
