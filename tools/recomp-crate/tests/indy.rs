//! `recomp-link` on an Indy (IP24) crate: a flat 32-bit image whose facts give no load address. Runs in the toolchain
//! image: it builds for MIPS III.

use object::{Object, ObjectSection, ObjectSymbol};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const LOAD: u32 = 0xbfc0_0000;
const CACHED: u32 = 0x9fc0_0000;
const RESET_AT: u32 = LOAD + 0x3c0;
const MAIN_AT: u32 = LOAD + 0x400;
const START: u32 = LOAD + 0x440;
const LEAF_AT: u32 = LOAD + 0x500;
const HANDLER_AT: u32 = LOAD + 0x600;
const DELAY_AT: u32 = LOAD + 0x700;
// where SGI's data starts and the segment ends: the reset path's memory set-up needs the room
const DATA: u32 = 0x6000;
const BYTES: u32 = 0x8000;
// where a little-endian image's translated code is unpacked to
const RAM: u32 = 0x8868_0000;

// names SGI's RAM, and its image's data through the cached window
const ENTRY: &str = r#"extern "C" {
    fn leaf(a0: u32) -> u32;
    fn counter_delay() -> u32;
    static mut g_a8740000: u32;
    static g_9fc06010: u32;
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    let v = core::ptr::read_volatile(core::ptr::addr_of!(g_9fc06010));
    core::ptr::write_volatile(core::ptr::addr_of_mut!(g_a8740000), leaf(v) + counter_delay());
}
"#;

// enough varied stores that a fast LZ4 packer and a high-compression one give different blocks
fn leaf_unit() -> String {
    let stores: String = (1u32..64)
        .map(|i| format!("    core::ptr::write_volatile((0xa874_0000u32 + {}) as *mut u32, {:#x});\n", 4 * (i * 7 % 64), i.wrapping_mul(0x9e37_79b9)))
        .collect();
    format!(
        "#[no_mangle]\npub unsafe extern \"C\" fn leaf(a0: u32) -> u32 {{\n{stores}    // a division, so that the image has a panic in it\n    1000 / core::ptr::read_volatile(&a0)\n}}\n"
    )
}

const MAIN: &str = r#"extern "C" {
    fn start();
}
#[no_mangle]
pub unsafe extern "C" fn recomp_reset() -> ! {
    recomp_rt::packed::unpack();
    start();
    loop {
        recomp_rt::nop();
    }
}
"#;

const HANDLER: &str = r#"#[no_mangle]
pub unsafe extern "C" fn recomp_exception(_frame: &mut recomp_rt::Frame) {
    loop {
        recomp_rt::nop();
    }
}
"#;

const DELAY: &str = r#"#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn counter_delay() -> u32 {
    core::ptr::read_volatile(0xbfbd_9858u32 as *const u32)
}
"#;

/// Vector slots, code, then data holding a pointer to `leaf` through the cached window.
fn facts(d: &Path) {
    let mut seg = vec![0u8; BYTES as usize];
    seg[DATA as usize..][..4].copy_from_slice(&(CACHED + 0x500).to_be_bytes());
    fs::write(d.join("sgi.bin"), &seg).unwrap();
    let sha: String = Sha256::digest(&seg).iter().map(|b| format!("{b:02x}")).collect();
    let region = |kind: &str, at: u32, len: u32| {
        format!(r#"{{"kind": "{kind}", "address": "{:#x}", "length": "{len:#x}", "offset": "{at:#x}"}}"#, LOAD + at)
    };
    let regions = [region("vectors", 0, 0x3c0), region("code", 0x3c0, DATA - 0x3c0), region("data", DATA, BYTES - DATA)];
    let prom = format!(
        r#"{{"segments": [{{"name": "image", "load": null, "entry": null, "sha256": "{sha}", "regions": [{}]}}]}}"#,
        regions.join(",")
    );
    fs::write(d.join("facts.prom.json"), prom).unwrap();
    let at = |a: u32| format!(r#""address": {{"segment": "image", "address": "{a:#x}"}}"#);
    let functions: Vec<String> =
        [RESET_AT, MAIN_AT, START, LEAF_AT, HANDLER_AT, DELAY_AT].iter().map(|a| format!(r#"{{{}, "size": "0x40"}}"#, at(*a))).collect();
    let vectors: Vec<String> = [(0, RESET_AT), (0x380, HANDLER_AT)]
        .iter()
        .map(|(slot, t)| format!(r#"{{{}, "size": "0x8", "target": "{t:#x}"}}"#, at(LOAD + slot)))
        .collect();
    let code = format!(r#"{{"functions": [{}], "data": [], "objects": [], "vectors": [{}]}}"#, functions.join(","), vectors.join(","));
    fs::write(d.join("facts.code.json"), code).unwrap();
    let pointer = format!(
        r#"[{{"segment": "image", "address": "{:#x}", "width": 4, "target": "{:#x}", "target_kind": "routine", "target_row": "{LEAF_AT:#x}", "sure": true, "why": "test"}}]"#,
        LOAD + DATA,
        CACHED + 0x500
    );
    fs::write(d.join("facts.pointers.json"), pointer).unwrap();
}

#[test]
fn an_indy_crate_links_into_a_flat_image_in_both_byte_orders() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for order in ["mips", "mipsel"] {
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("indy-{order}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("units")).unwrap();
        fs::create_dir_all(d.join("hand")).unwrap();
        let mut results = Vec::new();
        for (addr, text) in [(START, ENTRY.to_string()), (LEAF_AT, leaf_unit())] {
            fs::write(d.join(format!("units/r_{addr:08x}.rs")), text).unwrap();
            results.push(format!(r#""{addr:#x}": {{"status": "pass"}}"#));
        }
        let hand = [(RESET_AT, "reset_entry", "pub use recomp_rt::reset_entry;\n"), (MAIN_AT, "recomp_reset", MAIN), (HANDLER_AT, "recomp_exception", HANDLER), (DELAY_AT, "counter_delay", DELAY)];
        let list: String = hand.iter().map(|(at, name, _)| format!("{at:#x}\t{name}\ttest\n")).collect();
        fs::write(d.join("hand/routines.tsv"), list).unwrap();
        fs::write(d.join("hand/callees.tsv"), format!("{START:#x}\tstart\n")).unwrap();
        for (at, _, text) in hand {
            fs::write(d.join(format!("hand/r_{at:08x}.rs")), text).unwrap();
        }
        let results = format!("{{{}}}", results.join(","));
        let image = &recomp_crate::images::IP24;
        recomp_crate::generate_for(image, &d.join("units"), &results, &d.join("crate"), &root.join("recomp/rt"), Some(&d.join("hand")), None, &BTreeSet::new())
            .unwrap();
        facts(&d);
        let layer: Vec<u8> = (0..0x800u32).map(|i| (i % 251) as u8).collect();
        fs::write(d.join("layer.bin"), &layer).unwrap();
        let link = |extra: &[&str]| {
            let o = Command::new(env!("CARGO_BIN_EXE_recomp-link"))
                .arg(d.join("crate"))
                .arg(root.join(format!("ip22/prom/targets/{order}-r4000-none.json")))
                .arg(d.join("out"))
                .arg("--facts")
                .arg(d.join("facts"))
                .arg("--segment")
                .arg(d.join("sgi.bin"))
                .args(extra)
                .current_dir(&d)
                .output()
                .unwrap();
            (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
        };
        // only a little-endian image has the hook that enters a layer
        let (ok, said) = if order == "mips" { link(&[]) } else { link(&["--layer", "layer.bin"]) };
        assert!(ok, "{said}");
        assert!(said.contains(".bss from 0xa8720000"), "{said}");
        assert!(said.contains("pointers: 1 rewritten, 0 unsure, 0 to missing routines"), "{said}");
        assert!(said.contains("unresolved: 0 code, 0 data"), "{said}");
        let prom = fs::read(d.join("out/prom.bin")).unwrap();
        assert_eq!(prom.len(), BYTES as usize);
        // the flash holds bus words, most significant byte first, whichever order the CPU runs
        let word = |at: u32| u32::from_be_bytes(prom[at as usize..][..4].try_into().unwrap());
        let cpu: Vec<u8> = (0..prom.len()).map(|a| prom[if order == "mips" { a } else { a ^ 3 }]).collect();
        // nothing prints a panic, so the flash does not carry where it was
        assert!(!cpu.windows(3).any(|w| w == b".rs"), "{said}");
        let elf = fs::read(d.join("out/firmware.elf")).unwrap();
        let elf = object::File::parse(&*elf).unwrap();
        let symbol = |name: &str| elf.symbols().find(|s| s.name() == Ok(name)).unwrap_or_else(|| panic!("no {name}\n{said}")).address() as u32;
        // our `leaf`: in a big-endian image still in the flash and through the cached window, else in RAM
        let leaf = word(DATA);
        let at = |name: &str| word(symbol("recomp_packed") - LOAD + 4 * ["block", "packed", "to", "len"].iter().position(|n| *n == name).unwrap() as u32);
        if order == "mips" {
            assert!((CACHED + 0x3c0..CACHED + DATA).contains(&leaf), "{leaf:#x}\n{said}");
            assert_eq!(at("len"), 0, "{said}");
        } else {
            assert_eq!(leaf, symbol("leaf"), "{said}");
            assert!((RAM..RAM + at("len")).contains(&leaf) && (RAM..RAM + at("len")).contains(&symbol("start")), "{said}");
            // timed beside the loop it calibrates, in the same memory
            assert!((RAM..RAM + at("len")).contains(&symbol("counter_delay")), "{said}");
            assert_eq!(at("to"), RAM);
            let from = (at("block") - LOAD) as usize;
            let code = lz4_flex::block::decompress(&cpu[from..from + at("packed") as usize], at("len") as usize).unwrap();
            let linked = elf.section_by_name(".ram").unwrap().data().unwrap();
            assert_eq!(code, linked);
            // the flash has no room for a fast packer's block beside the NT layer
            let high = lz4::block::CompressionMode::HIGHCOMPRESSION(12);
            let best = lz4::block::compress(linked, Some(high), false).unwrap();
            assert_eq!(&cpu[from..from + at("packed") as usize], best);
            assert_ne!(best, lz4_flex::block::compress(linked), "the code no longer tells the packers apart");
            // `jal` cannot leave its 256 MB: none may stand for a call between the flash and RAM
            for section in elf.sections().filter(|s| s.name().is_ok_and(|n| n == ".ram" || n.starts_with(".code"))) {
                for (i, w) in section.data().unwrap().as_chunks::<4>().0.iter().enumerate() {
                    let (pc, w) = (section.address() as u32 + 4 * i as u32, u32::from_le_bytes(*w));
                    if matches!(w >> 26, 2 | 3) {
                        let to = (pc + 4) & 0xf000_0000 | (w & 0x3ff_ffff) << 2;
                        let ram = (RAM..RAM + at("len")).contains(&pc);
                        assert_eq!((RAM..RAM + at("len")).contains(&to), ram, "{pc:#x} jumps to {to:#x}\n{said}");
                    }
                }
            }
        }
        if order == "mips" {
            let (ok, said) = link(&["--layer", "layer.bin"]);
            assert!(!ok && said.contains("little-endian Indy"), "{said}");
            assert!(!d.join("out/prom.bin").exists(), "{said}");
        } else {
            // the slot nt_start looks for: a table on a 256-byte boundary naming the record page and the layer
            let table = (0..cpu.len()).step_by(0x100).find(|&at| cpu[at..].starts_with(b"NTLS")).unwrap_or_else(|| panic!("no slot\n{said}"));
            let be = |at: usize| u32::from_be_bytes(cpu[at..][..4].try_into().unwrap()) as usize;
            assert_eq!(cpu[table + 5], 1);
            let (from, len) = (be(table + 8), be(table + 12));
            assert_eq!(len, 0x200 + layer.len());
            assert_eq!(&cpu[from + 0x200..from + len], layer);
            // the image keeps SGI's sum with the slot in it
            let sum = |b: &[u8]| b.iter().fold(0u8, |s, b| s.wrapping_add(*b));
            assert_eq!(sum(&prom), sum(&fs::read(d.join("sgi.bin")).unwrap()), "{said}");
            fs::write(d.join("layer.bin"), vec![1u8; DATA as usize]).unwrap();
            let (ok, said) = link(&["--layer", "layer.bin"]);
            assert!(!ok && said.contains("the layer slot does not fit"), "{said}");
            assert!(!d.join("out/prom.bin").exists(), "{said}");
        }
        for slot in [0, 0x380] {
            let (j, delay) = (word(slot), word(slot + 4));
            let at = (j & 0x3ff_ffff) * 4 - (LOAD & 0xfff_ffff);
            assert!(j >> 26 == 2 && delay == 0 && (0x3c0..DATA).contains(&at), "{j:#x}\n{said}");
        }
        assert_ne!(word(0), word(0x380));
    }
}
