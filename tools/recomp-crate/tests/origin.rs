//! `recomp-link` measuring an Origin PROM's crate. Runs in the toolchain image: it builds for MIPS64.

use recomp_crate::images::{Image, IO6, IP27, IP35};
use object::{Object, ObjectSection};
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
    // data between two code regions, not SGI's code
    core::ptr::write_volatile(0xffffffff80002010u64 as *mut u64, 0xc00000001fc01a00u64);
}
"#;

const LEAF: &str = r#"#[no_mangle]
pub unsafe extern "C" fn leaf(a0: u64) -> u64 {
    core::ptr::read_volatile(&a0) + 1
}
"#;

// reached only through a vector slot
const HANDLER: &str = r#"#[no_mangle]
pub unsafe extern "C" fn handler() {
    core::ptr::write_volatile(0xffffffff80002018u64 as *mut u64, 7);
}
"#;

const START: u64 = LOAD + 0x20;

/// Vector slots, then code, data, code of `code2` bytes and data; a pointer to `leaf` in the first data.
fn facts(d: &Path, segment: &str, code2: u64) {
    let mut seg = vec![0u8; 0x2000];
    seg[8] = 0x0c;
    seg[0x1000..0x1008].copy_from_slice(&(LOAD + 0x100).to_be_bytes());
    seg[0x1008..0x1010].copy_from_slice(&(LOAD + 0x110).to_be_bytes());
    let sum = seg.iter().fold(0u8, |s, b| s.wrapping_add(*b));
    seg[0x1ff0] = seg[0x1ff0].wrapping_add(0x5au8.wrapping_sub(sum));
    fs::write(d.join("sgi.bin"), &seg).unwrap();
    let sha: String = Sha256::digest(&seg).iter().map(|b| format!("{b:02x}")).collect();
    let region = |kind: &str, at: u64, len: u64| {
        format!(r#"{{"kind": "{kind}", "address": "{:#x}", "length": "{len:#x}", "offset": "{at:#x}"}}"#, LOAD + at)
    };
    let regions = [
        region("vectors", 0, 0x20),
        region("code", 0x20, 0x120),
        region("data", 0x140, 0x16c0),
        region("code", 0x1800, code2),
        region("data", 0x1800 + code2, 0x800 - code2),
    ];
    let prom = format!(
        r#"{{"segments": [{{"name": "{segment}", "load": "{LOAD:#x}", "entry": "{LOAD:#x}", "sha256": "{sha}", "regions": [{}]}}]}}"#,
        regions.join(",")
    );
    fs::write(d.join("facts.prom.json"), prom).unwrap();
    let at = |a: u64| format!(r#""address": {{"segment": "{segment}", "address": "{a:#x}"}}"#);
    // the last slot's target is no routine's start
    let vectors: Vec<String> = [START, LOAD + 0x1800, LOAD + 0x1880]
        .iter()
        .enumerate()
        .map(|(n, t)| format!(r#"{{{}, "size": "0x8", "target": "{t:#x}"}}"#, at(LOAD + 8 * n as u64)))
        .collect();
    let code = format!(
        r#"{{"functions": [{{{}, "size": "0xe0"}}, {{{}, "name": "leaf", "size": "0x40"}}, {{{}, "name": "general_exception", "size": "0x40"}}, {{{}, "size": "0x10"}}],
            "data": [{{{}, "size": "0x10", "type": "unsigned int[4]"}}, {{{}, "size": "0x10", "type": "void *[2]"}}, {{{}, "size": "0x1", "type": "unsigned char"}}], "objects": [{{{}, "size": "0x10"}}],
            "vectors": [{}]}}"#,
        at(START),
        at(LOAD + 0x100),
        // what the facts call the exception entry SGI had here
        at(LOAD + 0x1800),
        // a routine the facts give no name
        at(LOAD + 0x1880),
        // a table typed as words, with a sure pointer at its head, and one typed as pointers
        at(LOAD + 0x1000),
        at(LOAD + 0x1010),
        // the byte that sets the image's sum
        at(LOAD + 0x1ff0),
        at(LOAD + 0x3000),
        vectors.join(",")
    );
    fs::write(d.join("facts.code.json"), code).unwrap();
    let pointer = format!(
        r#"[{{"segment": "{segment}", "address": "{:#x}", "width": 8, "target": "{:#x}", "target_kind": "routine", "target_row": "{:#x}", "sure": true, "why": "test"}},
            {{"segment": "{segment}", "address": "{:#x}", "width": 8, "target": "{:#x}", "target_kind": "label", "target_row": "{:#x}", "sure": true, "why": "test"}}]"#,
        LOAD + 0x1000,
        LOAD + 0x100,
        LOAD + 0x100,
        LOAD + 0x1008,
        LOAD + 0x110,
        LOAD + 0x100
    );
    fs::write(d.join("facts.pointers.json"), pointer).unwrap();
}

fn run(image: &Image, order: &str, options: &[&str]) -> (PathBuf, bool, String) {
    build(image, order, options, ENTRY, None)
}

/// `by_hand` is the vector handler's name and text, listed as written by hand.
fn build(image: &Image, order: &str, options: &[&str], entry: &str, by_hand: Option<(&str, &str)>) -> (PathBuf, bool, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let suffix = by_hand.map_or_else(String::new, |(name, _)| format!("-{name}"));
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("origin-{}-{order}-{}{suffix}", image.name, options.concat()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("units")).unwrap();
    let mut results = Vec::new();
    for (addr, text) in [(START, entry), (LOAD + 0x100, LEAF), (LOAD + 0x1800, HANDLER)] {
        fs::write(d.join(format!("units/r_{addr:016x}.rs")), text).unwrap();
        results.push(format!(r#""{addr:#x}": {{"status": "pass"}}"#));
    }
    let results = format!("{{{}}}", results.join(","));
    let hand = by_hand.map(|(name, text)| {
        let hand = d.join("hand");
        fs::create_dir_all(&hand).unwrap();
        fs::write(hand.join("routines.tsv"), format!("{:#x}\t{name}\ttest\n", LOAD + 0x1800)).unwrap();
        fs::write(hand.join(format!("r_{:016x}.rs", LOAD + 0x1800)), text).unwrap();
        hand
    });
    let (units, krate, rt) = (d.join("units"), d.join("crate"), root.join("recomp/rt"));
    recomp_crate::generate_for(image, &units, &results, &krate, &rt, hand.as_deref(), None, &BTreeSet::new()).unwrap();
    // a hand-written handler, or the runtime's exception entry, needs more room than the other routines
    let code2 = if by_hand.is_some() { 0x300 } else { 0x100 };
    facts(&d, image.segment, code2);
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
        assert!(said.contains("SGI data: 0x1dc0 bytes at 0xc00000001fc00140..0xc00000001fc02000"), "{said}");
        assert!(said.contains("constants into SGI's code: 1 cached, 1 uncached"), "{said}");
        assert!(said.contains("pointers: 1 rewritten, 0 unsure, 0 to missing routines"), "{said}");
        assert!(said.contains("vectors: 3 slots, 1 to missing routines"), "{said}");
        assert!(!said.contains("entry: no routine"), "{said}");
        assert!(said.contains("unresolved: 2 code, 0 data"), "{said}");
        assert!(said.contains("missing\tcode\tgone\t1"), "{said}");
        assert!(said.contains("missing\tcode\tfn_c00000001fc01880\t1"), "{said}");
        assert!(said.contains("discarded: 0 routines"), "{said}");
        assert!(said.contains("code space: 0x240 bytes in 3 regions"), "{said}");
        assert_eq!(said.contains("little-endian data: 32 bytes swapped"), order == "mips64el", "{said}");
        assert!(!out.join("firmware.elf").exists());
    }
}

#[test]
fn ip27_folds_the_data_address_and_refuses_a_code_address() {
    use object::ObjectSymbol;
    let entry = r#"extern "C" { static mut g_c00000001fc01000: u8; }
#[no_mangle]
pub unsafe extern "C" fn start() -> usize {
    ::core::ptr::addr_of_mut!(g_c00000001fc01000) as usize
}
"#;
    for order in ["mips64", "mips64el"] {
        let link = |text| build(&IP27, order, &["--trap-missing", "--trace-devices"], text, Some(("handler", HANDLER)));
        let (out, ok, said) = link(entry);
        assert!(ok && said.contains("fixed data addresses folded: 1"), "{order}: {said}");
        assert!(!said.contains("static `g_c00000001fc01000` is never used"), "{order}: {said}");
        let bytes = fs::read(out.join("all.o")).unwrap();
        let obj = object::File::parse(&*bytes).unwrap();
        assert!(!obj.symbols().any(|s| s.is_undefined() && s.name() == Ok("g_c00000001fc01000")));
        let check = r#"
import sys, unicorn
from unicorn import mips_const as mc
endian = unicorn.UC_MODE_BIG_ENDIAN if sys.argv[3] == 'mips64' else unicorn.UC_MODE_LITTLE_ENDIAN
u = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS64 | endian)
u.mem_map(0x1fc00000, 0x2000)
u.mem_write(0x1fc00000, open(sys.argv[1], 'rb').read())
start = 0xffffffffbfc00000 + int(sys.argv[2])
stop = 0xffffffffbfc01ffc
u.reg_write(mc.UC_MIPS_REG_31, stop)
u.emu_start(start, stop, count=100)
assert u.reg_read(mc.UC_MIPS_REG_PC) == stop
assert u.reg_read(mc.UC_MIPS_REG_2) == 0xc00000001fc01000
"#;
        let o = Command::new("python3").args(["-I", "-c", check]).arg(out.join("prom-with-traps.bin"))
            .arg((symbol(&out, "start") - LOAD).to_string()).arg(order).output().unwrap();
        assert!(o.status.success(), "{order}: {}", String::from_utf8_lossy(&o.stderr));
        let (_, ok, said) = link(&entry.replace("1fc01000", "1fc00100"));
        assert!(!ok && said.contains("missing\tdata\tg_c00000001fc00100") && said.contains("no image written"), "{order}: {said}");
    }
}

#[test]
fn an_origin_image_with_missing_routines_is_refused() {
    for image in [&IP27, &IP35] {
        let (out, ok, said) = run(image, "mips64", &[]);
        assert!(!ok && said.contains("no image written"), "{said}");
        assert!(!out.join("prom.bin").exists());
    }
}

// cargo records the flags each unit was built with
fn fingerprints(dir: &Path, into: &mut String) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            fingerprints(&path, into);
        } else if path.to_string_lossy().contains("fingerprint") && path.extension().is_some_and(|x| x == "json") {
            into.push_str(&fs::read_to_string(&path).unwrap());
        }
    }
}

#[test]
fn only_the_cpu_proms_search_further_for_delay_slot_instructions() {
    for (image, wanted) in [(&IP27, true), (&IP35, true), (&IO6, false)] {
        // options no other test passes, so a build directory of its own
        let (out, ok, said) = run(image, "mips64", &["--trap-missing", "--trace-devices"]);
        assert!(ok, "{said}");
        let mut records = String::new();
        fingerprints(&out.join("target/mips64-r10000-none"), &mut records);
        assert!(records.contains("-Zlocation-detail=none"), "{}: no record of the build's flags", image.name);
        for search in ["forward", "succbb"] {
            let flag = format!("-disable-mips-df-{search}-search=false");
            assert_eq!(records.contains(&flag), wanted, "{} {flag}", image.name);
        }
        for flag in ["-enable-gvn-hoist", "-enable-gvn-sink"] {
            assert_eq!(records.contains(flag), image.name == "ip27", "{} {flag}", image.name);
        }
    }
}

fn word(image: &[u8], order: &str, at: usize) -> u32 {
    let w: [u8; 4] = image[at..at + 4].try_into().unwrap();
    match order {
        "mips64" => u32::from_be_bytes(w),
        _ => u32::from_le_bytes(w),
    }
}

#[test]
fn an_origin_image_is_sgis_data_our_code_and_jumps_in_the_vector_slots() {
    for (image, order) in [(&IP27, "mips64"), (&IP27, "mips64el"), (&IP35, "mips64")] {
        let (out, ok, said) = run(image, order, &["--trap-missing"]);
        assert!(ok, "{said}");
        let prom = fs::read(out.join("prom-with-traps.bin")).unwrap();
        assert_eq!(prom.len(), 0x2000);
        // the pointer to `leaf` in SGI's data names our routine
        let pointer: [u8; 8] = prom[0x1000..0x1008].try_into().unwrap();
        let leaf = if order == "mips64" { u64::from_be_bytes(pointer) } else { u64::from_le_bytes(pointer) };
        assert!(leaf != LOAD + 0x100 && (LOAD + 0x20..LOAD + 0x140).contains(&leaf), "{leaf:#x}\n{said}");
        let elf = fs::read(out.join("firmware-with-traps.elf")).unwrap();
        let elf = object::File::parse(&*elf).unwrap();
        let roots = elf.section_by_name(".recomp_keep").expect("keep the linker roots in the ELF");
        assert!(matches!(roots.flags(), object::SectionFlags::Elf { sh_flags } if sh_flags & u64::from(object::elf::SHF_ALLOC) == 0));
        assert!(roots.data().unwrap().as_chunks::<8>().0.contains(&pointer));
        // a pointer into `leaf`'s middle has no address of ours, and the link says it kept SGI's
        let label: [u8; 8] = prom[0x1008..0x1010].try_into().unwrap();
        let label = if order == "mips64" { u64::from_be_bytes(label) } else { u64::from_le_bytes(label) };
        assert_eq!(label, LOAD + 0x110);
        assert!(said.contains("pointers into a routine: 1 kept at SGI's address"), "{said}");
        // each slot jumps (or links, as SGI's did) to a routine of ours, the missing one's trap included
        for slot in 0..3 {
            let (j, delay) = (word(&prom, order, 8 * slot), word(&prom, order, 8 * slot + 4));
            assert_eq!((j >> 26, delay), (if slot == 1 { 3 } else { 2 }, 0), "{j:#x}");
            let at = (j as usize & 0x3ff_ffff) * 4 - (LOAD as usize & 0xfff_ffff);
            assert!((0x20..0x140).contains(&at) || (0x1800..0x1900).contains(&at), "{at:#x}\n{said}");
        }
        assert_eq!(prom.iter().fold(0u8, |s, b| s.wrapping_add(*b)), 0x5a, "{said}");
        assert!(out.join("traps.tsv").exists());
    }
}

#[test]
fn a_hand_written_routines_address_built_in_a_register_is_refused() {
    // what lui and ori can build beside the aliases the facts know: the handler's physical and cached kseg0 addresses
    let values = ["0x1fc01800", "0xffffffff9fc01800"];
    let write = |v: &&str| format!("    core::ptr::write_volatile(0xffffffff80002020u64 as *mut u64, {v}u64);\n");
    let writes: String = values.iter().map(write).collect();
    let entry = ENTRY.replace("    gone();\n", &format!("    gone();\n{writes}"));
    let (_, ok, said) = build(&IP27, "mips64", &["--measure"], &entry, Some(("handler", HANDLER)));
    assert!(ok, "{said}");
    for value in values {
        assert!(said.contains(&format!("sgi-code\t{value}")), "{value}: {said}");
    }
}

// SGI's code takes the handler's address under the facts' name: both the sizing link and the image's need that name
#[test]
fn a_flash_program_may_take_the_handlers_address_by_the_facts_name() {
    let handler = "#[no_mangle]\npub unsafe extern \"C\" fn recomp_exception(_frame: &mut recomp_rt::Frame) {}\n";
    let entry = ENTRY
        .replace("    fn gone();\n", "    fn gone();\n    fn general_exception();\n")
        .replace("    gone();\n    core", "    gone();\n    core::ptr::write_volatile(0xffffffff80002020u64 as *mut u64, general_exception as usize as u64);\n    core");
    let (out, ok, said) = build(&IP27, "mips64", &["--trap-missing"], &entry, Some(("recomp_exception", handler)));
    assert!(ok, "{said}");
    assert_eq!(symbol(&out, "general_exception"), symbol(&out, "exception_entry"), "{said}");
}

/// A symbol's address in the image linked with traps.
fn symbol(out: &Path, name: &str) -> u64 {
    let linked = fs::read(out.join("firmware-with-traps.elf")).unwrap();
    let linked = object::File::parse(&*linked).unwrap();
    let found = linked.symbols().find(|s| object::ObjectSymbol::name(s) == Ok(name)).unwrap_or_else(|| panic!("no {name}"));
    object::ObjectSymbol::address(&found)
}

// left to itself lld moves the routine it reads last, here the largest, out of the first code region
#[test]
fn a_flash_programs_largest_routine_is_placed_first() {
    let stores = |at: u64, count: u32| -> String {
        (0..count).map(|n| format!("    core::ptr::write_volatile({at:#x}u64 as *mut u64, {n});\n")).collect()
    };
    // a hand-written handler is read first, and the entry last
    let handler = HANDLER.replace("    core::ptr::write_volatile(0xffffffff80002018u64 as *mut u64, 7);\n", &stores(0xffff_ffff_8000_2018, 20));
    let entry = ENTRY.replace("    gone();\n", &format!("    gone();\n{}", stores(0xffff_ffff_8000_2060, 6)));
    let (out, ok, said) = build(&IP27, "mips64", &["--trap-missing"], &entry, Some(("handler", &handler)));
    assert!(ok, "{said}");
    let first = START..LOAD + 0x140;
    assert!(first.contains(&symbol(&out, "start")), "{:#x}\n{said}", symbol(&out, "start"));
    // and they do not all fit there
    assert!(!first.contains(&symbol(&out, "handler")), "{said}");
}

/// Where the second program loads.
const SECOND: u64 = 0xc000_0000_11c0_0000;

const SECOND_ENTRY: &str = r#"extern "C" {
    fn second_leaf(a0: u64) -> u64;
}
#[no_mangle]
pub unsafe extern "C" fn second_start() {
    core::ptr::write_volatile(0xffffffff80002030u64 as *mut u64, second_leaf(2));
}
"#;

const SECOND_LEAF: &str = r#"#[no_mangle]
pub unsafe extern "C" fn second_leaf(a0: u64) -> u64 {
    core::ptr::read_volatile(&a0) + 3
}
"#;

fn put(at: &mut [u8], offset: usize, v: u64) {
    at[offset..offset + 8].copy_from_slice(&v.to_be_bytes());
}

fn sum(bytes: &[u8]) -> u64 {
    bytes.iter().map(|b| u64::from(*b)).sum()
}

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Adds to `facts` what the real ones say of a CPU PROM's second program: a container (4 KiB header, then the gzip'd
/// ELF) in a data region of the flash, and the ELF's own segment. SGI's program is `filler`, which compresses badly.
fn second_facts(d: &Path, segment: &str) {
    let mut elf = vec![0u8; 0x1000];
    elf[..6].copy_from_slice(b"\x7fELF\x02\x02");
    put(&mut elf, 0x18, SECOND + 0x140);
    put(&mut elf, 0x20, 0x40);
    elf[0x40..0x44].copy_from_slice(&1u32.to_be_bytes());
    for (at, v) in [(0x50, SECOND), (0x60, 0x1000), (0x68, 0x2000)] {
        put(&mut elf, at, v);
    }
    let mut x = 1u32;
    for b in &mut elf[0x140..] {
        x = x.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        *b = (x >> 16) as u8;
    }
    fs::write(d.join("elf"), &elf).unwrap();
    let gzip = Command::new("gzip").args(["-6", "-n", "-c"]).arg(d.join("elf")).output().unwrap().stdout;

    let mut seg = fs::read(d.join("sgi.bin")).unwrap();
    let old_sha = sha(&seg);
    seg.resize(0x4000, 0);
    seg[0x2040..0x2048].copy_from_slice(b"JFKSWCSM");
    seg[0x207c..0x2080].copy_from_slice(&1u32.to_be_bytes());
    let fields = [0, 0x1000, SECOND + 0x140, SECOND, elf.len() as u64, gzip.len() as u64, sum(&elf), sum(&gzip), 0x2000];
    for (i, v) in fields.into_iter().enumerate() {
        put(&mut seg, 0x2090 + 8 * i, v);
    }
    seg[0x3000..0x3000 + gzip.len()].copy_from_slice(&gzip);
    seg[0x3ff0] = seg[0x3ff0].wrapping_add(0x5au8.wrapping_sub(sum(&seg) as u8));
    fs::write(d.join("sgi.bin"), &seg).unwrap();

    let region = |kind: &str, at: u64, len: u64, offset: &str| {
        format!(r#"{{"kind": "{kind}", "address": "{at:#x}", "length": "{len:#x}", "offset": {offset}}}"#)
    };
    let regions = [
        region("data", SECOND, 0x140, "\"0x0\""),
        region("code", SECOND + 0x140, 0x6c0, "\"0x140\""),
        region("data", SECOND + 0x800, 0x800, "\"0x800\""),
        region("zero", SECOND + 0x1000, 0x1000, "null"),
    ];
    let name = format!("{segment}-elf");
    let second = format!(
        r#"{{"name": "{name}", "load": "{SECOND:#x}", "entry": "{:#x}", "sha256": "{}", "regions": [{}]}}"#,
        SECOND + 0x140,
        sha(&elf),
        regions.join(",")
    );
    let prom = fs::read_to_string(d.join("facts.prom.json")).unwrap().replace(&old_sha, &sha(&seg));
    let flash = region("data", LOAD + 0x2000, 0x2000, "\"0x2000\"");
    let prom = prom.strip_suffix("]}]}").unwrap();
    fs::write(d.join("facts.prom.json"), format!("{prom},{flash}]}},{second}]}}")).unwrap();
    let at = |a: u64| format!(r#""address": {{"segment": "{name}", "address": "{a:#x}"}}"#);
    let code = fs::read_to_string(d.join("facts.code.json")).unwrap();
    let functions = format!(r#""functions": [{{{}, "size": "0x40"}}, {{{}, "size": "0x40"}}, "#, at(SECOND + 0x140), at(SECOND + 0x200));
    fs::write(d.join("facts.code.json"), code.replace(r#""functions": ["#, &functions)).unwrap();
}

/// The second program with its second routine `writes` stores longer, linked into the flash.
fn second(name: &str, image: &Image, writes: usize, by_hand: bool) -> (PathBuf, String) {
    second_and_flash(name, image, writes, by_hand, 0)
}

/// `second` with the flash program's `leaf` also `flash` stores longer.
fn second_and_flash(name: &str, image: &Image, writes: usize, by_hand: bool, flash: usize) -> (PathBuf, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut body: String = (0..writes).map(|n| format!("    core::ptr::write_volatile(0xffffffff80002040u64 as *mut u64, {n});\n")).collect();
    if writes > 0 {
        body += "    extern \"C\" {\n        fn untranslated();\n    }\n    untranslated();\n";
    }
    // one static of ours, so that there is a .bss
    let body = match writes {
        0 => body,
        _ => format!("    static mut COUNT: u8 = 0;\n    core::ptr::write_volatile(core::ptr::addr_of_mut!(COUNT), a0 as u8);\n{body}"),
    };
    let stores: String = (0..flash).map(|n| format!("    core::ptr::write_volatile(0xffffffff80002050u64 as *mut u64, {n});\n")).collect();
    let leaf = LEAF.replace("    core::ptr::read_volatile", &format!("{stores}    core::ptr::read_volatile"));
    let second_leaf = SECOND_LEAF.replace("    core::ptr::read_volatile", &format!("{body}    core::ptr::read_volatile"));
    {
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", image.name));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("units")).unwrap();
        let mut results = Vec::new();
        for (addr, text) in
            [(START, ENTRY), (LOAD + 0x100, &leaf), (LOAD + 0x1800, HANDLER), (SECOND + 0x140, SECOND_ENTRY), (SECOND + 0x200, &second_leaf)]
        {
            fs::write(d.join(format!("units/r_{addr:016x}.rs")), text).unwrap();
            results.push(format!(r#""{addr:#x}": {{"status": "pass"}}"#));
        }
        let results = format!("{{{}}}", results.join(","));
        let (units, krate, rt) = (d.join("units"), d.join("crate"), root.join("recomp/rt"));
        // a stand-in for the IO6's entry, which copies the rest up itself
        let hand = by_hand.then(|| {
            let hand = d.join("hand");
            fs::create_dir_all(&hand).unwrap();
            fs::write(hand.join("routines.tsv"), format!("{:#x}\tmonitor_entry\ttest\n", SECOND + 0x600)).unwrap();
            fs::write(hand.join(format!("r_{:016x}.rs", SECOND + 0x600)), HANDLER.replace("handler", "monitor_entry")).unwrap();
            hand
        });
        recomp_crate::generate_for(image, &units, &results, &krate, &rt, hand.as_deref(), None, &BTreeSet::new()).unwrap();
        facts(&d, image.segment, 0x100);
        second_facts(&d, image.segment);
        let o = Command::new(env!("CARGO_BIN_EXE_recomp-link"))
            .arg(&krate)
            .arg(root.join("ip27/prom/targets/mips64-r10000-none.json"))
            .arg(d.join("out"))
            .arg("--facts")
            .arg(d.join("facts"))
            .arg("--segment")
            .arg(d.join("sgi.bin"))
            .arg("--trap-missing")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
        assert!(o.status.success(), "{said}");
        // baseio.py checks the container's lengths and sums against the stream
        let extract = Command::new("python3")
            .arg("-I")
            .arg(root.join("tools/pack/baseio.py"))
            .arg("extract")
            .arg(d.join("out/prom-with-traps.bin"))
            .arg(d.join("inflated"))
            .output()
            .unwrap();
        assert!(extract.status.success(), "{}\n{said}", String::from_utf8_lossy(&extract.stderr));
        let elf = fs::read(d.join("inflated")).unwrap();
        assert_eq!(elf, fs::read(d.join("out/second/monitor-with-traps.bin")).unwrap());
        (d.join("out"), said)
    }
}

#[test]
fn a_cpu_proms_second_program_is_linked_and_compressed_into_it() {
    for image in [&IP27, &IP35] {
        let (out, said) = second("second", image, 0, false);
        let elf = fs::read(out.join("second/monitor-with-traps.bin")).unwrap();
        // the best codec, not only one that fits SGI's room: the flash program runs on into what it saves
        assert!(said.contains("(zopfli)"), "{said}");
        let ours = fs::metadata(out.join("second/monitor.deflate")).unwrap().len();
        let level9 = "import sys, zlib; z = zlib.compressobj(9, 8, -15); \
                      print(len(z.compress(open(sys.argv[1], 'rb').read()) + z.flush()))";
        let o = Command::new("python3").args(["-I", "-c", level9]).arg(out.join("second/monitor-with-traps.bin")).output().unwrap();
        let theirs: u64 = String::from_utf8_lossy(&o.stdout).trim().parse().unwrap();
        assert!(ours < theirs, "{ours} {theirs}");
        // and the spill's first word and the trap word, which a RAM program carries above its .bss
        assert_eq!(elf.len(), 0x1014);
        // the entry jumps to our routine
        let j = word(&elf, "mips64", 0x140);
        let at = (j as usize & 0x3ff_ffff) * 4 - (SECOND as usize & 0xfff_ffff);
        assert!(j >> 26 == 2 && (0x148..0x800).contains(&at), "{j:#x}\n{said}");
        let entry = symbol(&out.join("second"), "recomp_spill_entry");
        assert_eq!(entry, SECOND + 0x148);
        assert_eq!(SECOND + at as u64, entry);
        let prom = fs::read(out.join("prom-with-traps.bin")).unwrap();
        assert_eq!((prom.len(), sum(&prom) as u8), (0x4000, 0x5a), "{said}");
    }
}

// SGI's gzip compresses its program worse than ours, so the flash program may run on into what its stream leaves
#[test]
fn a_flash_program_bigger_than_sgis_code_goes_on_after_the_compressed_stream() {
    for image in [&IP27, &IP35] {
        // `second` checks that the stream still inflates to our second program
        let (out, said) = second_and_flash("flash-overflow", image, 0, false, 60);
        let linked = fs::read(out.join("firmware-with-traps.elf")).unwrap();
        let linked = object::File::parse(&*linked).unwrap();
        let end = linked
            .sections()
            .filter(|s| s.name().is_ok_and(|n| n.starts_with(".code") || n.starts_with(".data") || n == ".traps"))
            .filter(|s| s.size() > 0)
            .map(|s| s.address() + s.size())
            .max()
            .unwrap();
        assert!(end > LOAD + 0x3000 && end <= LOAD + 0x4000, "{end:#x}\n{said}");
        let prom = fs::read(out.join("prom-with-traps.bin")).unwrap();
        assert_eq!((prom.len(), sum(&prom) as u8), (0x4000, 0x5a), "{said}");
    }
}

// it runs from RAM, so what SGI's code regions cannot hold is linked above .bss and carried after SGI's data
#[test]
fn a_program_bigger_than_sgis_code_goes_on_above_its_bss() {
    // a routine nothing translated gets a trap, which is carried up with the rest
    let (out, said) = second("overflow", &IP27, 200, true);
    let elf = fs::read(out.join("second/monitor-with-traps.bin")).unwrap();
    let field = |at: usize| u64::from_be_bytes(elf[at..at + 8].try_into().unwrap());
    let (file, memory) = (field(0x60), field(0x68));
    assert!(file == elf.len() as u64 && file > 0x1000 && file < 0x2000 + 0x1000 && memory >= 0x2000, "{file:#x} {memory:#x}\n{said}");
    let linked = fs::read(out.join("second/firmware-with-traps.elf")).unwrap();
    let linked = object::File::parse(&*linked).unwrap();
    // our statics and the rest of our code are past SGI's zero-initialised data, which ends at 0x2000
    let bss = linked.section_by_name(".bss").unwrap().address();
    assert!(said.contains(&format!(".bss from {bss:#010x}")) && bss >= SECOND + 0x2000, "{bss:#x}\n{said}");
    let spill = linked.section_by_name(".spill_text").unwrap();
    let data = spill.data().unwrap();
    assert!(spill.address() >= bss && !data.is_empty() && elf[0x1000..0x1000 + data.len()] == *data, "{said}");
}

/// Runs a linked program from its ELF entry until `until`; argv: the ELF file, its load address, entry, `until`, the
/// spill section's address and the bytes it must hold there.
const ENTER: &str = r#"
import sys, unicorn
from unicorn import mips_const as mc
elf = open(sys.argv[1], 'rb').read()
load, entry, until, spill = (int(x, 0) for x in sys.argv[2:6])
want = bytes.fromhex(sys.argv[6])
uc = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS64 | unicorn.UC_MODE_BIG_ENDIAN)
uc.ctl_set_tlb_mode(unicorn.UC_TLB_VIRTUAL)
def translate(u, address, kind, out, data):
    out.paddr, out.perms = address & 0x1fff000, unicorn.UC_PROT_ALL
    return True
uc.hook_add(unicorn.UC_HOOK_TLB_FILL, translate)
uc.mem_map(0, 0x2000000)
uc.mem_write(load & 0x1ffffff, elf)
saved = {4: 0x1234567890, 5: 5, 8: 8, 31: 0xffffffff80001234}
for n, v in saved.items():
    uc.reg_write(mc.UC_MIPS_REG_0 + n, v)
uc.emu_start(entry, until, count=100000)
assert uc.reg_read(mc.UC_MIPS_REG_PC) == until, hex(uc.reg_read(mc.UC_MIPS_REG_PC))
got = {n: uc.reg_read(mc.UC_MIPS_REG_0 + n) for n in saved}
assert got == saved, got
assert bytes(uc.mem_read(spill & 0x1ffffff, len(want))) == want, 'spill not copied'
"#;

// the CPU PROMs' programs have no entry written by hand: the linker's copies the rest up and goes on to SGI's. With
// nothing overflowing, the rest is only the trap stubs, past a .bss that ends off a word boundary
#[test]
fn a_second_program_copies_the_rest_up_before_its_entry_routine() {
    for (image, writes, section) in [(&IP27, 200, ".spill_text"), (&IP35, 200, ".spill_text"), (&IP35, 1, ".spill_traps")] {
        let (out, said) = second(&format!("spill-entry-{writes}"), image, writes, false);
        let linked = fs::read(out.join("second/firmware-with-traps.elf")).unwrap();
        let linked = object::File::parse(&*linked).unwrap();
        let start = object::ObjectSymbol::address(&linked.symbols().find(|s| object::ObjectSymbol::name(s) == Ok("second_start")).unwrap());
        let spill = linked.section_by_name(section).expect(&said);
        let want: String = spill.data().unwrap().iter().map(|b| format!("{b:02x}")).collect();
        assert!(!want.is_empty(), "{said}");
        // entered at its linked address, or as the CPU PROM does before the program is mapped: through an unmapped alias
        for alias in [|a: u64| a, |a: u64| 0xa800_0000_0000_0000 | (a & 0x0fff_ffff)] {
            let o = Command::new("python3")
                .args(["-I", "-c", ENTER])
                .arg(out.join("second/monitor-with-traps.bin"))
                .args([SECOND, alias(SECOND + 0x140), alias(start), spill.address()].map(|v| format!("{v:#x}")))
                .arg(&want)
                .output()
                .unwrap();
            assert!(o.status.success(), "{section}: {}\n{said}", String::from_utf8_lossy(&o.stderr));
        }
    }
}
