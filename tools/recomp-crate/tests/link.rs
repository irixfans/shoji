//! `recomp-link` over small generated crates. Runs in the toolchain image: it builds for MIPS.

mod common;

use common::{Facts, SGI_CODE};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ENTRY: &str = r#"extern "C" {
    fn leaf(a0: u32) -> u32;
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    core::ptr::write_volatile(0x80002000u32 as *mut u32, leaf(41));
    loop {}
}
"#;

// inline(never): the call must survive into the image
const LEAF: &str = r#"#[inline(never)]
#[no_mangle]
pub unsafe extern "C" fn leaf(a0: u32) -> u32 {
    core::ptr::read_volatile(&a0) + 1
}
"#;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Generates a crate from the units and runs `recomp-link` on it; returns (the output directory, success, what it said).
fn run(name: &str, order: &str, units: &[(u32, &str)]) -> (PathBuf, bool, String) {
    run_with(name, order, units, &Facts::default(), &[])
}

fn run_with(name: &str, order: &str, units: &[(u32, &str)], facts: &Facts, options: &[&str]) -> (PathBuf, bool, String) {
    run_hand(name, order, units, &[], facts, options)
}

/// `run_with`, with `hand` routines: (address, name, source).
fn run_hand(
    name: &str,
    order: &str,
    units: &[(u32, &str)],
    hand: &[(u32, &str, &str)],
    facts: &Facts,
    options: &[&str],
) -> (PathBuf, bool, String) {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{order}"));
    let _ = fs::remove_dir_all(d.join("units"));
    fs::create_dir_all(d.join("units")).unwrap();
    let mut results = Vec::new();
    for (addr, text) in units {
        fs::write(d.join(format!("units/r_{addr:08x}.rs")), text).unwrap();
        results.push(format!("\"0x{addr:08x}\": {{\"status\": \"pass\"}}"));
    }
    let results = format!("{{{}}}", results.join(","));
    let _ = fs::remove_dir_all(d.join("hand"));
    fs::create_dir_all(d.join("hand")).unwrap();
    let mut list = String::new();
    for (addr, name, text) in hand {
        fs::write(d.join(format!("hand/r_{addr:08x}.rs")), text).unwrap();
        list += &format!("0x{addr:08x}\t{name}\ttest\n");
    }
    fs::write(d.join("hand/routines.tsv"), list).unwrap();
    let hand = Some(d.join("hand"));
    recomp_crate::generate(&d.join("units"), &results, &d.join("crate"), &root().join("recomp/rt"), hand.as_deref(), None, &BTreeSet::new())
        .unwrap();

    // a first-stage segment with no sums: the packer computes them
    let mut seg = vec![0u8; 0x200];
    seg[8..12].copy_from_slice(b"SHDR");
    seg[12..16].copy_from_slice(&0x200u32.to_be_bytes());
    fs::write(d.join("first.bin"), seg).unwrap();
    fs::write(
        d.join("prom.json"),
        r#"{"schema": "shoji-o2-layout", "version": 1,
            "segments": [{"name": "sloader", "file": "first.bin"}, {"name": "firmware", "build": "firmware"}]}"#,
    )
    .unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_recomp-link"))
        .arg(d.join("crate"))
        .arg(root().join(format!("ip32/targets/{order}-r5000-none.json")))
        .arg(d.join("out"))
        .arg(d.join("prom.json"))
        .args(facts.write(&d))
        .args(options)
        .args(["--fix", "sloader"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    (d.join("out"), o.status.success(), said)
}

/// Loads the flash as post1 does (the chunks of the load map, the word sum) and runs from the entry. argv: flash,
/// byte order, then `address=value` words to expect in RAM.
const LOAD_AND_RUN: &str = r#"
import struct, sys, unicorn
from unicorn import mips_const as mc
flash = open(sys.argv[1], 'rb').read()
le = sys.argv[2] == 'mipsel'
seg = flash[0x200:]
word = lambda at: struct.unpack_from('>I', seg, at)[0]
if seg[0x12] == 4:
    # an LZ4 block holding the load map, as post1 unpacks it
    size, packed = word(0x40), word(0x44)
    data, out, i = seg[0x48:0x48 + packed], bytearray(), 0
    def more(n):
        global i
        if n == 15:
            while True:
                i += 1
                n += data[i - 1]
                if data[i - 1] != 255:
                    break
        return n
    while i < len(data):
        token = data[i]
        i += 1
        n = more(token >> 4)
        out += data[i:i + n]
        i += n
        if i == len(data):
            break
        back = data[i] | data[i + 1] << 8
        i += 2
        for _ in range(more(token & 15) + 4):
            out.append(out[-back])
    assert len(out) == size, (len(out), size)
    seg = bytes(out)
uc = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS32 | (unicorn.UC_MODE_LITTLE_ENDIAN if le else unicorn.UC_MODE_BIG_ENDIAN))
uc.mem_map(0, 0x2000000)
# RAM powers up with anything in it
uc.mem_write(0x1000000, b'\xaa' * 0x400000)
at, record, skip, total = 0, 0x40, 0, 0
while True:
    addr, n = word(record), word(record + 4)
    if skip:
        total += addr + n
    if n == 0:
        total += word(at + 8)
        break
    assert addr % 4 == 0 and n % 16 == 0, (hex(addr), hex(n))
    data = seg[at + skip:at + skip + n]
    total += sum(struct.unpack('>%dI' % (n // 4), data))
    uc.mem_write(addr & 0x1fffffff, data)
    at, skip = at + skip + n, 8
    record = at
assert total & 0xffffffff == 0, 'load map sum'
uc.reg_write(mc.UC_MIPS_REG_29, 0x80100000)
# unicorn's PC is not the faulting one inside the interrupt hook, so keep the last block's start
block = [0]
uc.hook_add(unicorn.UC_HOOK_BLOCK, lambda u, a, n, d: block.__setitem__(0, a))
def trapped(u, number, data):
    print('%#x' % block[0])
    u.emu_stop()
uc.hook_add(unicorn.UC_HOOK_INTR, trapped)
uc.emu_start(addr, 0x80003000, count=2000000)
for want in sys.argv[3:]:
    a, v = (int(x, 0) for x in want.split('='))
    got = struct.unpack('<I' if le else '>I', bytes(uc.mem_read(a & 0x1fffffff, 4)))[0]
    assert got == v, (hex(a), hex(got), hex(v))
"#;

/// Returns the address of the exception that stopped the run, if one did.
fn load_and_run_image(flash: &Path, order: &str, expect: &[(u32, u32)]) -> String {
    let words = expect.iter().map(|(a, v)| format!("{a:#x}={v:#x}"));
    let o = Command::new("python3").args(["-I", "-c", LOAD_AND_RUN]).arg(flash).arg(order).args(words).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn load_and_run(out: &Path, order: &str, expect: &[(u32, u32)]) {
    assert_eq!(load_and_run_image(&out.join("prom.bin"), order, expect), "");
}

#[test]
fn links_packs_and_runs_from_the_entry_in_both_byte_orders() {
    for order in ["mips", "mipsel"] {
        // the entry routine has the highest address, so only placement can put it first
        let (out, ok, said) = run("good", order, &[(0x8100_0000, ENTRY), (0x80ff_0000, LEAF)]);
        assert!(ok, "{said}");
        assert!(said.contains("unresolved: 0 code, 0 data"), "{said}");
        let flash = fs::read(out.join("prom.bin")).unwrap();
        // a little-endian image carries the load map compressed, which post1 knows by the segment's type
        let carried = if order == "mips" { "firmware.bin" } else { "firmware.lz4.bin" };
        assert_eq!(flash[0x212], if order == "mips" { 3 } else { 4 });
        let bin = fs::read(out.join(carried)).unwrap();
        let mut packed = flash[0x200..0x200 + bin.len()].to_vec();
        // all the packer changes: the header's balance word and the last word
        packed[0x3c..0x40].copy_from_slice(&bin[0x3c..0x40]);
        packed[bin.len() - 4..].copy_from_slice(&bin[bin.len() - 4..]);
        assert_eq!(packed, bin);
        load_and_run(&out, order, &[(0x8000_2000, 42)]);
    }
}

// units give one structure a type each, so the generator leaves such a call to the linker; and SGI's units name
// RAM below the PROM through its uncached alias (the GBE tile list)
#[test]
fn a_call_left_to_the_linker_and_ram_below_the_prom_resolve() {
    const NODE: &str = "#[repr(C)]\npub struct node {\n    pub word: u32,\n}\n";
    let entry = format!(
        r#"extern "C" {{
    fn leaf(a0: *mut node) -> u32;
    static mut g_a0d60000: u32;
}}
{NODE}#[no_mangle]
pub unsafe extern "C" fn start() {{
    let mut n = node {{ word: 41 }};
    core::ptr::write_volatile(core::ptr::addr_of_mut!(g_a0d60000), leaf(&mut n));
    core::ptr::write_volatile(0x80002000u32 as *mut u32, core::ptr::read_volatile(core::ptr::addr_of!(g_a0d60000)));
    loop {{}}
}}
"#
    );
    let leaf = format!(
        "{NODE}#[inline(never)]\n#[no_mangle]\npub unsafe extern \"C\" fn leaf(a0: *mut node) -> u32 {{\n    core::ptr::read_volatile(&(*a0).word) + 1\n}}\n"
    );
    let (_, ok, said) = run("by-symbol", "mips", &[(0x8100_0000, &entry), (0x80ff_0000, &leaf)]);
    assert!(ok, "{said}");
    assert!(said.contains("unresolved: 0 code, 0 data"), "{said}");
}

#[test]
fn unresolved_names_are_listed_with_their_callers_and_nothing_is_written() {
    let entry = r#"extern "C" {
    fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8;
    fn gone(a0: u32);
    static mut g_81000200: u8;
    fn printf(f: *const u8, ...) -> i32;
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    gone(1);
    printf(b"\n\0".as_ptr());
    memcpy(core::ptr::addr_of_mut!(g_81000200), 0x80002000u32 as *const u8, 4);
    core::ptr::write_volatile((-(0x5efa0020i32)) as *mut u32, 0x81000010);
}
"#;
    let other = r#"extern "C" {
    fn gone(a0: u32);
}
#[no_mangle]
pub unsafe extern "C" fn other() {
    gone(2);
}
"#;
    let (out, ok, said) = run("missing", "mips", &[(0x8100_0000, entry), (0x8100_1000, other)]);
    assert!(!ok);
    assert!(said.contains("missing\tcode\tgone\t2"), "{said}");
    // the compiler's library has a memcpy, which is not the routine the unit means
    assert!(said.contains("missing\tcode\tmemcpy\t1"), "{said}");
    assert!(said.contains("missing\tdata\tg_81000200\t1"), "{said}");
    // printf stays printf: the compiler may not turn it into another routine
    assert!(said.contains("missing\tcode\tprintf\t1") && !said.contains("putchar"), "{said}");
    assert!(said.contains("unresolved: 3 code, 1 data"), "{said}");
    // 0x81000010, and the negated constant, which is past the segment's uncached alias
    assert!(said.contains("1 cached, 0 uncached"), "{said}");
    assert!(!out.join("firmware.elf").exists() && !out.join("firmware.bin").exists() && !out.join("prom.bin").exists());
}

#[test]
fn a_stub_the_unit_assembles_is_not_missing() {
    let entry = r#"#![feature(asm_experimental_arch)]
extern "C" {
    fn start_null_call();
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    core::mem::transmute::<usize, unsafe extern "C" fn()>(match core::ptr::read_volatile(0x80002000 as *const usize) {
        0 => start_null_call as usize,
        word => word,
    })();
}
::core::arch::global_asm!(".pushsection .text.start_null_call,\"ax\",@progbits\n.globl start_null_call\n.hidden start_null_call\nstart_null_call:\n jr $0\n.popsection");
"#;
    let (_, ok, said) = run("nullcall", "mips", &[(0x8100_0000, entry)]);
    assert!(ok && said.contains("unresolved: 0 code, 0 data"), "{said}");
}

#[test]
fn no_entry_routine_writes_nothing() {
    let (out, ok, said) = run("noentry", "mips", &[(0x8100_1000, LEAF)]);
    assert!(!ok && said.contains("no routine for the entry address 0x81000000"), "{said}");
    assert!(!out.join("prom.bin").exists());
}

#[test]
fn a_release_2_opcode_fails_the_lint() {
    // mul v0, a0, a1 (SPECIAL2), which the assembler refuses for MIPS IV
    let mul = r#"#![feature(asm_experimental_arch)]
#[no_mangle]
pub unsafe extern "C" fn start() {
    core::arch::asm!(".word 0x70851002");
}
"#;
    let (out, ok, said) = run("release2", "mips", &[(0x8100_0000, mul)]);
    assert!(!ok && said.contains("release 2 opcodes, first 0x70851002"), "{said}");
    assert!(!out.join("firmware.elf").exists() && !out.join("prom.bin").exists());
}

#[test]
fn read_only_data_above_sgis_is_not_taken_for_code() {
    // neither table is code; the second does not fit below SGI's data, and its words decode as `mul`
    let big = r#"#[no_mangle]
pub unsafe extern "C" fn start() {
    static LOW: [u32; 0x11000] = [1; 0x11000];
    static HIGH: [u32; 0x2000] = [0x70851002; 0x2000];
    let i = core::ptr::read_volatile(0x80002000 as *const usize);
    core::ptr::write_volatile(0x80002004 as *mut u32, core::ptr::read_volatile(&LOW[i]));
    core::ptr::write_volatile(0x80002008 as *mut u32, core::ptr::read_volatile(&HIGH[i]));
}
"#;
    let (out, ok, said) = run("highdata", "mips", &[(0x8100_0000, big)]);
    assert!(ok, "{said}");
    assert!(!said.contains("code and data at 0x810f4000: 0x0 bytes"), "{said}");
    assert!(out.join("prom.bin").exists());
}

#[test]
fn what_nothing_refers_to_is_left_out_and_named() {
    // indexing can panic, which refers to the formatting code in `core`
    let unused = r#"#[no_mangle]
pub unsafe extern "C" fn unused(a0: usize) -> u32 {
    [1u32, 2, 3, 4][core::ptr::read_volatile(&a0)]
}
"#;
    let (_, ok, said) = run("gc", "mips", &[(0x8100_0000, ENTRY), (0x8100_1000, LEAF), (0x8100_2000, unused)]);
    assert!(ok, "{said}");
    assert!(said.contains("discarded: 1 routines"), "{said}");
    assert!(said.contains("discarded\tunused"), "{said}");
    assert!(said.contains("code, read-only data and data at 0x81000000: 0x"), "{said}");
}

// reads SGI's bytes where SGI had them, and calls through two pointers stored in its data
const DATA_ENTRY: &str = r#"#![feature(asm_experimental_arch)]
extern "C" {
    static mut g_81049000: u8;
    static mut g_81054200: u8;
    static mut g_81054204: u8;
    static mut g_81060000: u8;
}
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn start() {
    let out = |i: usize, v: u32| core::ptr::write_volatile((0x80002000 + 4 * i) as *mut u32, v);
    let call = |p: *mut u8| {
        let at = core::ptr::read_volatile(p as *const u32);
        let f: unsafe extern "C" fn() -> u32 = core::mem::transmute(at as usize);
        (at, f())
    };
    let byte = |i: usize| core::ptr::read_volatile(core::ptr::addr_of!(g_81049000).add(i)) as u32;
    out(0, byte(0) << 8 | byte(1));
    let (cached, a) = call(core::ptr::addr_of_mut!(g_81054200));
    let (uncached, b) = call(core::ptr::addr_of_mut!(g_81054204));
    out(1, a);
    out(2, b);
    out(3, (uncached == cached + 0x20000000) as u32);
    out(4, core::ptr::addr_of!(g_81060000) as u32);
    core::arch::asm!("j 0x80003000", "nop", options(noreturn));
}
"#;

const PICKED: &str = r#"#[no_mangle]
pub unsafe extern "C" fn picked() -> u32 {
    7
}
"#;

fn data_facts() -> Facts {
    Facts {
        words: vec![
            (0x8104_9000, 0x4f4b_0000),
            (0x8105_4200, 0x8100_2000),
            (0x8105_4204, 0xa100_2000),
            (0x8105_4208, 0x8100_2000),
        ],
        pointers: vec![(0x8105_4200, 0x8100_2000, true), (0x8105_4204, 0x8100_2000, true), (0x8105_4208, 0x8100_2000, false)],
        functions: vec![(0x8100_0000, "start"), (0x8100_2000, "picked")],
        rows: vec![(0x8104_9000, 4, "char[4]"), (0x8105_4208, 4, "unsigned int")],
        ..Facts::default()
    }
}

#[test]
fn sgi_data_stays_put_and_its_sure_pointers_follow_the_routines() {
    for order in ["mips", "mipsel"] {
        // nothing but SGI's data refers to `picked`
        let units = [(0x8100_0000, DATA_ENTRY), (0x8100_2000, PICKED)];
        let (out, ok, said) = run_with("data", order, &units, &data_facts(), &[]);
        assert!(ok, "{said}");
        assert!(said.contains("pointers: 2 rewritten, 1 unsure, 0 to missing routines"), "{said}");
        assert!(said.contains("unsure\t0x81054208\t0x81002000\ttest"), "{said}");
        load_and_run(&out, order, &[(0x8000_2000, 0x4f4b), (0x8000_2004, 7), (0x8000_2008, 7), (0x8000_200c, 1), (0x8000_2010, 0x8106_0000)]);
        let image = fs::read(out.join("firmware.bin")).unwrap();
        assert!(!image.windows(8).any(|w| w == [SGI_CODE; 8]), "SGI's code is in the image");
        // the unsure pointer keeps its target, in the CPU's order
        let unsure = if order == "mips" { 0x8100_2000u32.to_be_bytes() } else { 0x8100_2000u32.to_le_bytes() };
        assert!(image.windows(4).any(|w| w == unsure));
    }
}

#[test]
fn other_segments_routines_are_linked_only_when_the_firmware_calls_them() {
    let entry = r#"extern "C" {
    fn rom_called() -> u32;
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    core::ptr::write_volatile(0x80002000u32 as *mut u32, rom_called());
}
"#;
    let called = r#"#[no_mangle]
pub unsafe extern "C" fn rom_called() -> u32 {
    3
}
"#;
    // the first stage's own: its callee and its flash variable are not this image's
    let sloader = r#"extern "C" {
    fn gone(a0: u32);
    static mut g_bfc01e8c: u8;
}
#[no_mangle]
pub unsafe extern "C" fn rom_only() {
    gone(core::ptr::read_volatile(core::ptr::addr_of!(g_bfc01e8c)) as u32);
}
"#;
    let units = [(0x8100_0000, entry), (0xbfc0_0100, called), (0xbfc0_0200, sloader)];
    let (_, ok, said) = run("rom", "mips", &units);
    assert!(ok && said.contains("unresolved: 0 code, 0 data"), "{said}");
    assert!(said.contains("routines: 1 of the firmware segment, 1 from outside it that they call, 1 of other segments not linked"), "{said}");
    assert!(said.contains("called-outside\t0xbfc00100\trom_called"), "{said}");
    assert!(said.contains("not-linked\t0xbfc00200\trom_only"), "{said}");
}

#[test]
fn measuring_keeps_what_nothing_refers_to_yet() {
    let units = [(0x8100_0000, ENTRY), (0x8100_1000, LEAF), (0x8100_2000, PICKED)];
    let (_, ok, said) = run_with("keep", "mips", &units, &Facts::default(), &["--measure"]);
    assert!(ok && said.contains("discarded: 0 routines"), "{said}");
}

#[test]
fn what_cannot_be_placed_is_reported_and_nothing_is_written() {
    // a pointer to a routine the crate lacks, SGI data in its code, and SGI code named by a constant
    let entry = r#"extern "C" {
    static mut g_81000100: u8;
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    core::ptr::write_volatile(core::ptr::addr_of_mut!(g_81000100), 1);
    core::ptr::write_volatile(0x80002000 as *mut u32, 0x81002000);
}
"#;
    let mut facts = data_facts();
    facts.pointers.truncate(1);
    let (out, ok, said) = run_with("unplaced", "mips", &[(0x8100_0000, entry)], &facts, &[]);
    assert!(!ok, "{said}");
    assert!(said.contains("pointers: 0 rewritten, 0 unsure, 1 to missing routines"), "{said}");
    assert!(said.contains("missing\tcode\tpicked\t1"), "{said}");
    assert!(said.contains("missing\tdata\tg_81000100\t1"), "{said}");
    assert!(said.contains("sgi-code\t0x81002000\t1"), "{said}");
    for f in ["firmware.elf", "firmware.bin", "prom.bin"] {
        assert!(!out.join(f).exists(), "{f}");
    }

    // the same crate can still be measured
    let (out, ok, said) = run_with("measured", "mips", &[(0x8100_0000, entry)], &facts, &["--measure"]);
    assert!(ok, "{said}");
    assert!(said.contains("code, read-only data and data at 0x81000000: 0x") && said.contains("flash:"), "{said}");
    for f in ["firmware.elf", "firmware.bin", "prom.bin"] {
        assert!(!out.join(f).exists(), "{f}");
    }
}

/// A routine that sums a table of `n` ones: read-only data the link has to place.
fn table(name: &str, n: u32) -> String {
    format!(
        r#"static T: [u8; {n}] = [1; {n}];
#[inline(never)]
#[no_mangle]
pub unsafe extern "C" fn {name}() -> u32 {{
    core::ptr::read_volatile(&T[0]) as u32 + core::ptr::read_volatile(&T[{n} - 1]) as u32
}}
"#
    )
}

const TWO_TABLES: &str = r#"#![feature(asm_experimental_arch)]
extern "C" {
    fn big() -> u32;
    fn small() -> u32;
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    core::ptr::write_volatile(0x80002000 as *mut u32, big() + small());
    core::arch::asm!("j 0x80003000", "nop", options(noreturn));
}
"#;

#[test]
fn what_does_not_fit_under_sgi_data_goes_above_its_zero_filled_data() {
    for order in ["mips", "mipsel"] {
        let (big, small) = (table("big", 0x46000), table("small", 0x6000));
        let units = [(0x8100_0000, TWO_TABLES), (0x8100_1000, &big), (0x8100_2000, &small)];
        let (out, ok, said) = run("spill", order, &units);
        assert!(ok, "{said}");
        // a little-endian image is bigger, and goes where nothing writes instead
        let high = if order == "mips" { "0x810f4000" } else { "0x81300000" };
        assert!(said.contains(&format!("code and data at {high}: 0x")), "{said}");
        load_and_run(&out, order, &[(0x8000_2000, 4)]);
    }
    let (big, small) = (table("big", 0x46000), table("small", 0xc000));
    let units = [(0x8100_0000, TWO_TABLES), (0x8100_1000, &big), (0x8100_2000, &small)];
    let (out, ok, said) = run("nofit", "mips", &units);
    assert!(!ok && said.contains("bytes past 0x81100000"), "{said}");
    assert!(!out.join("firmware.bin").exists() && !out.join("prom.bin").exists());
    // the little-endian window is bigger than what is left of the megabyte
    let (out, ok, said) = run("fits", "mipsel", &units);
    assert!(ok, "{said}");
    load_and_run(&out, "mipsel", &[(0x8000_2000, 4)]);
}

// one item of each kind, read natively, as translated code reads them
const READS: &str = r#"#![feature(asm_experimental_arch)]
#[no_mangle]
pub unsafe extern "C" fn start() {
    let word = |at: u32| core::ptr::read_volatile(at as *const u32);
    let half = |at: u32| core::ptr::read_volatile(at as *const u16) as u32;
    let byte = |at: u32| core::ptr::read_volatile(at as *const u8) as u32;
    let double = core::ptr::read_volatile(0x81049008 as *const u64);
    let out = [
        word(0x81049000),
        half(0x81049004) << 16 | half(0x81049006),
        (double >> 32) as u32,
        double as u32,
        byte(0x81049010) << 24 | byte(0x81049011) << 16 | byte(0x81049012) << 8 | byte(0x81049014),
        word(0x81054220),
        (word(0x81054224) >> 20 == 0x810) as u32,
        word(0x81054228),
        word(0x81054230),
        word(0x81054240),
        word(0x81054250),
    ];
    for (i, v) in out.iter().enumerate() {
        core::ptr::write_volatile((0x80002000 + 4 * i) as *mut u32, *v);
    }
    core::arch::asm!("j 0x80003000", "nop", options(noreturn));
}
"#;

fn typed_facts() -> Facts {
    Facts {
        labels: vec![],
        words: vec![
            (0x8104_9000, 0x1122_3344),
            (0x8104_9004, 0x5566_7788),
            (0x8104_9008, 0x0102_0304),
            (0x8104_900c, 0x0506_0708),
            (0x8104_9010, 0x6162_6300),
            (0x8104_9014, 0x999a_9b9c),
            (0x8105_4224, 0x8100_2000),
            (0x8105_4228, 0x8104_9000),
            (0x8104_9018, 0x0102_0304),
        ],
        pointers: vec![(0x8105_4224, 0x8100_2000, true)],
        data_pointers: vec![(0x8105_4228, 0x8104_9000, true)],
        rows: vec![
            (0x8104_9000, 4, "unsigned int"),
            (0x8104_9004, 4, "unsigned short[2]"),
            (0x8104_9008, 8, "unsigned long long"),
            (0x8104_9010, 4, "char[4]"),
            (0x8104_9014, 1, "unsigned char"),
            (0x8104_9015, 1, "char"),
            (0x8104_9016, 2, "char[2]"),
            (0x8104_9018, 4, "unsigned char[4]"),
        ],
        accessed: vec![0x8104_9018],
        functions: vec![(0x8100_0000, "start"), (0x8100_2000, "picked")],
    }
}

/// SGI's read-only data from `at` as the image carries it, found by its load record.
fn in_image(out: &Path, at: u32, len: usize) -> Vec<u8> {
    let image = fs::read(out.join("firmware.bin")).unwrap();
    let record = [common::RODATA.to_be_bytes(), (common::DATA - common::RODATA).to_be_bytes()].concat();
    let from = image.windows(8).position(|w| w == record).expect("no record for SGI's data") + 8;
    image[from + (at - common::RODATA) as usize..][..len].to_vec()
}

#[test]
fn typed_data_is_in_the_cpus_order() {
    for order in ["mips", "mipsel"] {
        let units = [(0x8100_0000, READS), (0x8100_2000, PICKED)];
        let (out, ok, said) = run_with("order", order, &units, &typed_facts(), &[]);
        assert!(ok, "{said}");
        let want = [0x1122_3344, 0x5566_7788, 0x0102_0304, 0x0506_0708, 0x6162_6399, 0, 1, 0x8104_9000, 0, 0, 0];
        let want: Vec<(u32, u32)> = want.iter().enumerate().map(|(i, v)| (0x8000_2000 + 4 * i as u32, *v)).collect();
        load_and_run(&out, order, &want);
        if order == "mips" {
            assert_eq!(in_image(&out, 0x8104_9000, 8), [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
            assert!(!said.contains("little-endian data"), "{said}");
            continue;
        }
        assert_eq!(in_image(&out, 0x8104_9000, 8), [0x44, 0x33, 0x22, 0x11, 0x66, 0x55, 0x88, 0x77]);
        assert_eq!(in_image(&out, 0x8104_9010, 8), [0x61, 0x62, 0x63, 0, 0x99, 0x9a, 0x9b, 0x9c]);
        // two words, a short pair, a doubleword and two sure pointers
        assert!(said.contains("little-endian data: 24 bytes swapped, 6 single bytes, 6 string"), "{said}");
    }
}

#[test]
fn an_under_typed_table_fails_the_little_endian_link() {
    let mut facts = typed_facts();
    // only the first word of a table of rates has a type, and a table of words is called bytes
    facts.words.extend([(0x8105_4300, 9600), (0x8105_4304, 19200), (0x8105_4308, 38400), (0x8105_4400, 32)]);
    facts.rows.extend([(0x8105_4300, 4, "unsigned int"), (0x8105_4400, 8, "unsigned char[8]")]);
    let units = [(0x8100_0000, READS), (0x8100_2000, PICKED)];
    let (_, ok, said) = run_with("under", "mips", &units, &facts, &[]);
    assert!(ok, "{said}");
    let (out, ok, said) = run_with("under", "mipsel", &units, &facts, &[]);
    assert!(!ok, "{said}");
    for line in ["0x81054304\t0x", "\tno data row", "0x81054400\t0x8\tdeclared an array of bytes"] {
        assert!(said.contains(line), "{line}: {said}");
    }
    assert!(!out.join("prom.bin").exists() && !out.join("firmware.elf").exists());
}

#[test]
fn a_sure_pointer_inside_a_string_is_a_contradiction() {
    let mut facts = typed_facts();
    facts.data_pointers.push((0x8104_9010, 0x8104_9000, true));
    let units = [(0x8100_0000, READS), (0x8100_2000, PICKED)];
    let (out, ok, said) = run_with("contradiction", "mipsel", &units, &facts, &[]);
    assert!(!ok && said.contains("the pointer at 0x81049010 is inside another kind of row"), "{said}");
    assert!(!out.join("prom.bin").exists());
}

#[test]
fn big_endian_reads_of_swapped_data_are_refused() {
    let entry = r#"#[no_mangle]
pub unsafe extern "C" fn start() {
    core::ptr::write_volatile(0x80002000 as *mut u32, recomp_rt::be_read32(0x81049000));
}
"#;
    // the runtime's exception entry comes with `be_read32`, and calls this
    let handler = "#[no_mangle]\npub unsafe extern \"C\" fn recomp_exception() {}\n";
    let units = [(0x8100_0000, entry), (0x8100_1000, handler)];
    let (_, ok, said) = run("beread", "mips", &units);
    assert!(ok, "{said}");
    let (out, ok, said) = run("beread", "mipsel", &units);
    assert!(!ok && said.contains("be_read in 1 routines"), "{said}");
    assert!(!out.join("prom.bin").exists());
}

#[test]
fn trap_missing_writes_a_marked_image_that_stops_in_the_missing_routine_it_reaches() {
    // one call by name, and one through a pointer SGI's data holds to a routine the crate lacks
    let entry = r#"extern "C" {
    fn gone(a0: u32);
    static mut g_81054200: u8;
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    core::ptr::write_volatile(0x80002000u32 as *mut u32, 1);
    if core::ptr::read_volatile(0x80002004u32 as *const u32) == 0 {
        let f: unsafe extern "C" fn() = core::mem::transmute(core::ptr::read_volatile(core::ptr::addr_of!(g_81054200) as *const usize));
        f();
    }
    gone(1);
}
"#;
    let mut facts = data_facts();
    facts.words = vec![(0x8105_4200, 0x8100_2000)];
    facts.pointers = vec![(0x8105_4200, 0x8100_2000, true)];
    for order in ["mips", "mipsel"] {
        let (out, ok, said) = run_with("traps", order, &[(0x8100_0000, entry)], &facts, &["--trap-missing"]);
        assert!(ok, "{said}");
        assert!(said.contains("traps: 2 stubs"), "{said}");
        assert!(!out.join("prom.bin").exists() && !out.join("firmware.bin").exists());
        let pc = load_and_run_image(&out.join("prom-with-traps.bin"), order, &[(0x8000_2000, 1)]);
        let list = fs::read_to_string(out.join("traps.tsv")).unwrap();
        let hit = list.lines().find(|l| l.split('\t').nth(1) == Some(&pc)).unwrap_or_else(|| panic!("{pc}: {list}"));
        assert_eq!(hit.split('\t').nth(2), Some("picked"), "{list}");
    }
}

#[test]
fn a_missing_routine_whose_facts_name_the_crate_uses_elsewhere_gets_its_own_trap() {
    // the facts call the absent routine `leaf`; the crate's `leaf` is another one
    let entry = r#"extern "C" {
    static mut g_81054200: u8;
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    let f: unsafe extern "C" fn() = core::mem::transmute(core::ptr::read_volatile(core::ptr::addr_of!(g_81054200) as *const usize));
    f();
}
"#;
    let mut facts = data_facts();
    facts.words = vec![(0x8105_4200, 0x8100_2000)];
    facts.pointers = vec![(0x8105_4200, 0x8100_2000, true)];
    facts.functions = vec![(0x8100_2000, "leaf")];
    let units = [(0x8100_0000, entry), (0x8100_1000, LEAF)];
    let (out, ok, said) = run_with("namesake", "mips", &units, &facts, &["--trap-missing"]);
    assert!(ok, "{said}");
    let pc = load_and_run_image(&out.join("prom-with-traps.bin"), "mips", &[]);
    let list = fs::read_to_string(out.join("traps.tsv")).unwrap();
    assert!(list.lines().any(|l| l.split('\t').nth(1) == Some(&pc) && l.ends_with("fn_81002000")), "{pc}: {list}");
}

#[test]
fn a_translated_routine_that_names_the_handler_gets_the_exception_entry() {
    // the facts' name for the address recomp_exception replaces
    let start = r#"extern "C" {
    fn exc_common_entry();
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    let same = exc_common_entry as *const () as usize == recomp_rt::exception_entry_address();
    core::ptr::write_volatile(0x80002000u32 as *mut u32, same as u32);
    loop {}
}
"#;
    let handler = "#[no_mangle]\npub unsafe extern \"C\" fn recomp_exception() {}\n";
    let dispatch = (0x8100_1000, "recomp_exception", handler);
    let facts = Facts { functions: vec![(0x8100_1000, "exc_common_entry")], ..Facts::default() };
    let (out, ok, said) = run_hand("entryname", "mips", &[(0x8100_0000, start)], &[dispatch], &facts, &[]);
    assert!(ok, "{said}");
    load_and_run(&out, "mips", &[(0x8000_2000, 1)]);
}

#[test]
fn a_hand_routine_may_not_use_a_working_label() {
    let start = r#"extern "C" {
    fn Borrowed();
}
#[no_mangle]
pub unsafe extern "C" fn start() {
    Borrowed();
    loop {}
}
"#;
    let facts = Facts { labels: vec![(0x8100_1000, "Borrowed")], ..Facts::default() };
    let (out, ok, said) = run_hand("label", "mips", &[], &[(0x8100_0000, "start", start)], &facts, &["--measure"]);
    assert!(!ok && said.contains("working label: Borrowed"), "{said}");
    assert!(!out.join("firmware.elf").exists());
}

#[test]
fn a_panic_carries_no_source_path_into_the_image() {
    let entry = r#"#[no_mangle]
pub unsafe extern "C" fn start() {
    let i = core::ptr::read_volatile(0x80002000 as *const usize);
    core::ptr::write_volatile(0x80002004 as *mut u32, [1u32, 2, 3, 4][i]);
    loop {}
}
"#;
    let (out, ok, said) = run("paths", "mips", &[(0x8100_0000, entry)]);
    assert!(ok, "{said}");
    let bin = fs::read(out.join("firmware.bin")).unwrap();
    assert!(!bin.windows(13).any(|w| w == b"r_81000000.rs"));
}
