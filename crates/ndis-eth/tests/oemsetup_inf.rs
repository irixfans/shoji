//! The four adapters' `oemsetup.inf` files are scripts NT 4.0's Network applet runs and nothing on
//! the host can run them, so these tests check what can be checked: the facts each file must
//! state, that every label, section and variable the script uses is defined, and that the four
//! share one script body, to which ioc3net adds its search for every IOC3.

use std::collections::{BTreeSet, HashMap};

struct Adapter {
    name: &'static str,
    text: &'static str,
    platform: &'static str,
    bus_type: u32,
}

const ADAPTERS: [Adapter; 4] = [
    Adapter { name: "ioc3net", text: include_str!("../../../drivers/ioc3net/oemsetup.inf"), platform: "PCI", bus_type: 5 },
    Adapter { name: "macenet", text: include_str!("../../../drivers/macenet/oemsetup.inf"), platform: "\"IP32-Internal Bus\"", bus_type: 0 },
    Adapter { name: "seeq8003", text: include_str!("../../../drivers/seeq8003/oemsetup.inf"), platform: "\"IP22-Internal Bus\"", bus_type: 0 },
    Adapter { name: "bcm570x", text: include_str!("../../../drivers/bcm570x/oemsetup.inf"), platform: "PCI", bus_type: 5 },
];

/// A line with its `;` comment and indentation removed (no INF string here holds a `;`).
fn code(line: &str) -> &str {
    line.split(';').next().unwrap().trim()
}

/// Section name to its code lines, in file order.
fn sections(text: &str) -> HashMap<String, Vec<&str>> {
    let mut out: HashMap<String, Vec<&str>> = HashMap::new();
    let mut cur = String::new();
    for l in text.lines().map(code).filter(|l| !l.is_empty()) {
        if l.starts_with('[') && l.ends_with(']') {
            cur = l[1..l.len() - 1].to_ascii_lowercase();
            out.entry(cur.clone()).or_default();
        } else {
            out.get_mut(&cur).expect("a line before any section").push(l);
        }
    }
    out
}

fn section<'a>(s: &'a HashMap<String, Vec<&str>>, name: &str) -> &'a Vec<&'a str> {
    s.get(&name.to_ascii_lowercase()).unwrap_or_else(|| panic!("no [{name}] section"))
}

/// The value of `key = value` in a section's lines.
fn value<'a>(lines: &[&'a str], key: &str) -> Option<&'a str> {
    lines.iter().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim().eq_ignore_ascii_case(key)).then(|| v.trim())
    })
}

#[test]
fn each_file_is_a_network_adapter_script_for_its_bus() {
    for a in &ADAPTERS {
        let s = sections(a.text);
        assert_eq!(value(section(&s, "Identification"), "OptionType"), Some("NetAdapter"), "{}", a.name);
        assert_eq!(section(&s, "PlatformsSupported"), &vec![a.platform], "{}", a.name);
        assert_eq!(section(&s, "Options"), &vec![a.name], "{}", a.name);
    }
}

#[test]
fn bus_type_matches_what_the_driver_declares_and_nothing_else_is_written() {
    for a in &ADAPTERS {
        let s = sections(a.text);
        let fc = section(&s, "FileConstants");
        assert_eq!(value(fc, "BusTypeDefault"), Some(a.bus_type.to_string().as_str()), "{}", a.name);
        assert_eq!(value(fc, "BusNumberDefault"), Some("0"), "{}", a.name);
        // Setup sets no !AutoNet variable for an adapter INF (the fuel-setup disk's ioc3net1 key kept BusNumber 0 beside a !AutoNetBusNumber of 1):
        // an unattended bus comes from the answer section's own BusType and BusNumber keys, which AddDefaultNetCardParameters writes after these
        assert!(!a.text.contains("$(!AutoNet"), "{} reads a variable Setup never sets", a.name);
        assert!(a.text.contains("AddDefaultNetCardParameters,$(KeyParameters)"), "{}", a.name);
        let params = section(&s, "InstallOption").join("\n");
        assert!(params.contains("{BusType,$(NoTitle),$(!REG_VT_DWORD),$(BusInterfaceType)}"), "{}", a.name);
        assert!(params.contains("{BusNumber,$(NoTitle),$(!REG_VT_DWORD),$(BusNumber)}"), "{}", a.name);
    }
}

#[test]
fn no_file_writes_a_network_address() {
    for a in &ADAPTERS {
        let writes = a.text.lines().map(code).any(|l| l.contains("{NetworkAddress"));
        assert!(!writes, "{} writes NetworkAddress", a.name);
        // the only mention is the text telling the user where the override goes
        let s = sections(a.text);
        for (name, body) in &s {
            let n = body.iter().filter(|l| l.contains("NetworkAddress")).count();
            assert!(n == 0 || name == "fileconstantseng", "{}: [{name}] names NetworkAddress", a.name);
        }
    }
}

#[test]
fn the_driver_has_its_own_service_and_file_name() {
    for a in &ADAPTERS {
        let s = sections(a.text);
        let fc = section(&s, "FileConstants");
        let n = a.name;
        assert_eq!(value(fc, "ProductSoftwareName"), Some(format!("\"{n}\"").as_str()));
        assert_eq!(value(fc, "ProductHardwareName"), Some(format!("\"{n}\"").as_str()));
        assert_eq!(value(fc, "ProductSoftwareImagePath"), Some(format!("\"\\SystemRoot\\System32\\drivers\\{n}.sys\"").as_str()));
        assert!(section(&s, &format!("Files-{n}"))[0].starts_with(&format!("1, {n}.sys, SIZE=")), "{n}");
        // never a Microsoft file: the only file the script copies is the driver
        assert_eq!(section(&s, &format!("Files-{n}")).len(), 1);
    }
}

#[test]
fn an_update_section_recopies_the_driver() {
    for a in &ADAPTERS {
        let s = sections(a.text);
        let up = section(&s, "Install-Update");
        assert!(up.iter().any(|l| l.starts_with("AddSectionFilesToCopyList Files-$(Option)")), "{}", a.name);
        assert!(section(&s, "InstallOption").iter().any(|l| l.contains("install \"Install-Update\"")), "{}", a.name);
    }
}

#[test]
fn every_label_section_and_variable_is_defined() {
    for a in &ADAPTERS {
        let s = sections(a.text);
        let lines: Vec<&str> = a.text.lines().map(code).collect();
        let labels: BTreeSet<String> = lines
            .iter()
            .filter_map(|l| l.strip_suffix("= +").map(|k| k.trim().to_ascii_lowercase()))
            .collect();
        let mut defined: BTreeSet<String> = labels.clone();
        for (_, body) in s.iter() {
            for l in body {
                let l = l.strip_prefix("set ").or_else(|| l.strip_prefix("Set ")).unwrap_or(l);
                if let Some((k, _)) = l.split_once('=') {
                    defined.insert(k.trim().trim_start_matches('!').to_ascii_lowercase());
                }
            }
        }
        // set by NCPA or the shell when the script runs
        for k in ["stf_install_outcome", "stf_contextinfname", "stf_cwddir", "shellcode"] {
            defined.insert(k.into());
        }
        for l in &lines {
            let low = l.to_ascii_lowercase();
            if let Some(t) = low.split("goto ").nth(1) {
                let t = t.trim().trim_matches('"');
                if !t.starts_with('$') {
                    assert!(labels.contains(t), "{}: goto {t} has no label", a.name);
                }
            }
            if let Some(t) = l.split("install \"").nth(1) {
                let t = t.split('"').next().unwrap();
                assert!(s.contains_key(&t.to_ascii_lowercase()), "{}: install {t}", a.name);
            }
            if let Some(t) = l.strip_prefix("read-syms ") {
                let t = t.replace("$(!STF_LANGUAGE)", "ENG");
                assert!(s.contains_key(&t.to_ascii_lowercase()), "{}: read-syms {t}", a.name);
            }
            // $(Name) uses, outside nested names (Files-$(Option), ProductHardware$(Option)...)
            let mut rest = *l;
            while let Some(i) = rest.find("$(") {
                rest = &rest[i + 2..];
                let end = rest.find(')').unwrap_or(rest.len());
                let name = &rest[..end];
                if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !name.is_empty() {
                    assert!(defined.contains(&name.to_ascii_lowercase()), "{}: ${{{name}}} is never set in: {l}", a.name);
                }
            }
        }
        // the nested per-option names the script builds
        for k in ["Title", "Description"] {
            assert!(defined.contains(&format!("producthardware{}{}", a.name, k).to_ascii_lowercase()), "{} {k}", a.name);
        }
    }
}

#[test]
fn the_four_files_share_one_script() {
    // from [InstallOption] to the end of [Install-Update], with the adapter's name replaced
    fn body(a: &Adapter) -> String {
        let t = a.text.replace(a.name, "@OPT@");
        let from = t.find("[InstallOption]").unwrap();
        let to = t.find("[Source Media Descriptions]").unwrap();
        t[from..to].to_string()
    }
    let [ioc3net, first, rest @ ..] = &ADAPTERS;
    for a in rest {
        assert_eq!(body(a), body(first), "{} differs from {}", a.name, first.name);
    }
    // ioc3net keeps the shared lines in order; only the two bus defaults move, ahead of its search
    let ioc3 = body(ioc3net);
    let mut lines = ioc3.lines().map(code);
    let moved = |l: &str| l.starts_with("set BusInterfaceType =") || l.starts_with("set BusNumber =");
    for l in body(first).lines().map(code).filter(|l| !l.is_empty() && !moved(l)) {
        assert!(lines.any(|x| x == l), "ioc3net lacks or reorders: {l}");
    }
}
