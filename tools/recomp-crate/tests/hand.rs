//! The reviewed hand-written routines, linked over stand-ins for their callees and run by hand.py under Unicorn.
//! Runs in the toolchain image.

mod clippy;
mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// A stand-in that appends `word` to the log at 0x80200300.
macro_rules! mark {
    ($name:literal, $args:literal, $word:literal) => {
        concat!(
            "#[no_mangle]\npub unsafe extern \"C\" fn ", $name, "(", $args, ") {\n",
            "    let n = core::ptr::read_volatile(0x8020_0300 as *const usize);\n",
            "    core::ptr::write_volatile((0x8020_0304 + 4 * n) as *mut u32, ", $word, ");\n",
            "    core::ptr::write_volatile(0x8020_0300 as *mut usize, n + 1);\n}\n"
        )
    };
}

// 0x80200000 up is scratch that hand.py reads
const STANDINS: &[(u32, &str)] = &[
    // more than fits under SGI's data, so that some of the image is above its zero-filled data
    (0x8100_7000, r#"static T: [u8; 0x42000] = [1; 0x42000];
#[inline(never)]
#[no_mangle]
pub unsafe extern "C" fn table_low() -> u32 {
    core::ptr::read_volatile(&T[0]) as u32
}
"#),
    (0x8100_8000, r#"static T: [u8; 0x6000] = [1; 0x6000];
#[inline(never)]
#[no_mangle]
pub unsafe extern "C" fn table_high() -> u32 {
    core::ptr::read_volatile(&T[0]) as u32
}
"#),
    (0x8100_1000, r#"#[no_mangle]
pub unsafe extern "C" fn early_init(a0: i32, a1: i32) {
    core::ptr::write_volatile(0x8020_0000 as *mut i32, a0);
    core::ptr::write_volatile(0x8020_0004 as *mut i32, a1);
}
"#),
    // reached by the name callees.tsv gives this address
    (0x8100_4d18, r#"#[no_mangle]
pub unsafe extern "C" fn translated_hook() {
    core::ptr::write_volatile(0x8020_0008 as *mut u32, 1);
}
"#),
    // changes v0 and the resume address in the register frame, and notes the status it ran with
    (0x8100_3000, r#"extern "C" {
    fn jumps() -> i32;
    fn table_low() -> u32;
    fn table_high() -> u32;
    fn flush_caller();
    fn scache_init_tag(address: i32);
    fn udivmod64_fp(q: *mut core::ffi::c_void, r: *mut core::ffi::c_void, a: i32, b: u32, c: i32, d: u32);
}
#[no_mangle]
pub unsafe extern "C" fn dispatch_interrupts() {
    // never true when run: it only keeps what hand.py calls, and the tables in the image
    if core::ptr::read_volatile(0x8020_0010 as *const u32) == 0x1234 {
        jumps();
        core::ptr::write_volatile(0x8020_0014 as *mut u32, table_low() + table_high());
        flush_caller();
        scache_init_tag(0);
        udivmod64_fp(0x8020_0000 as *mut _, 0x8020_0000 as *mut _, 0, 0, 0, 1);
    }
    core::ptr::write_volatile(0x8020_000c as *mut u32, recomp_rt::mfc0::<12>());
    core::ptr::write_volatile(0x8106_1a40 as *mut u32, 0x1111);
    core::ptr::write_volatile(0x8106_1b38 as *mut u32, 0x8030_0008);
}
"#),
    // jump buffers as translated callers declare them
    (0x8100_4000, r#"extern "C" {
    fn fn_810464c0(a0: *mut u32) -> u64;
    fn fn_810464fc(a0: *mut core::ffi::c_void, a1: i32);
    fn start_system();
    fn init_chain();
}
#[inline(never)]
#[no_mangle]
pub unsafe extern "C" fn jumps() -> i32 {
    // never true: it only keeps Start System's caller and the init chain linked for hand.py
    if core::ptr::read_volatile(0x8020_0700 as *const u32) == 1 {
        start_system();
        init_chain();
    }
    let got = fn_810464c0(0x8020_0100 as *mut u32) as i32;
    if got == 0 {
        fn_810464fc(0x8020_0100usize as *mut core::ffi::c_void, 7);
    }
    got
}
"#),
    // a translated routine a hand-written one replaces under another name, and a caller that knows the old one
    (0x8100_4dac, r#"#[no_mangle]
pub unsafe extern "C" fn translated_flush() {}
"#),
    (0x8100_5000, r#"extern "C" {
    fn translated_flush();
}
#[inline(never)]
#[no_mangle]
pub unsafe extern "C" fn flush_caller() {
    translated_flush();
}
"#),
    // the cache set-up's callees log their calls at 0x80200200; the decoder leaves the L1 sizes
    (0x8100_5100, r#"#[no_mangle]
pub unsafe extern "C" fn cache_decode_config(config: u32) {
    core::ptr::write_volatile(0x8020_0200 as *mut u32, config);
    core::ptr::write_volatile(0x8106_0030 as *mut u32, 0x8000);
    core::ptr::write_volatile(0x8106_0034 as *mut u32, 0x4000);
}
"#),
    (0x8100_5300, r#"#[no_mangle]
pub unsafe extern "C" fn copy_cache_ops(count: i32) {
    core::ptr::write_volatile(0x8020_0208 as *mut i32, count);
}
"#),
    (0x8100_5500, "#[no_mangle]\npub unsafe extern \"C\" fn dcache_tag_match() {}\n"),
    (0x8100_5700, "#[no_mangle]\npub unsafe extern \"C\" fn cache_tag_match_sc() {}\n"),
    (0x8100_5800, "#[no_mangle]\npub unsafe extern \"C\" fn cache_op_noop() {}\n"),
    (0x8100_6728, "#[no_mangle]\npub unsafe extern \"C\" fn dcache_init_tag(a: i32) {\n    core::ptr::write_volatile(0x8020_0600 as *mut i32, a);\n}\n"),
    (0x8100_6a4c, "#[no_mangle]\npub unsafe extern \"C\" fn icache_invalidate_aliases(_a: u32) {}\n"),
    (0x8100_6aac, "#[no_mangle]\npub unsafe extern \"C\" fn dcache_flush_aliases(_a: u32) {}\n"),
    (0x8100_6e24, "#[no_mangle]\npub unsafe extern \"C\" fn dcache_holds_addr(_a: u32) -> i32 {\n    0\n}\n"),
    // a translated caller of the menu actions, with the type the translator gives it
    (0x8100_0370, r#"extern "C" {
    fn run_boot_action(action: u32);
}
#[no_mangle]
pub unsafe extern "C" fn action_caller(action: u32) {
    run_boot_action(action);
}
"#),
    // one of the cache set-ups, whose callers pass what they leave in the argument register
    (0x8100_40c0, r#"extern "C" {
    fn cache_init_with_sc(arg0: i32);
    fn cache_init_maybe_sc(arg0: i32);
    fn init_caches(arg0: i32);
}
#[no_mangle]
pub unsafe extern "C" fn cache_caller(kind: i32) {
    match kind {
        4 => cache_init_with_sc(0),
        35 => cache_init_maybe_sc(0),
        _ => init_caches(0),
    }
}
"#),
    // and one of the stack switch
    (0x8100_0380, r#"extern "C" {
    fn call_on_fresh_stack(a: u32, b: u32, c: u32, f: Option<unsafe extern "C" fn() -> i32>, top: *mut u8) -> i32;
}
#[no_mangle]
pub unsafe extern "C" fn stack_caller(f: Option<unsafe extern "C" fn() -> i32>, top: *mut u8) -> i32 {
    call_on_fresh_stack(1, 2, 3, f, top)
}
"#),
    // Start System's offer to NT: the drawing it hooks, its caller, and the PROM's variable setter logging its call
    (0x8104_5900, "#[no_mangle]\npub unsafe extern \"C\" fn draw_start() {}\n"),
    (0x8104_5a20, r#"extern "C" {
    fn draw_start();
}
#[inline(never)]
#[no_mangle]
pub unsafe extern "C" fn start_system() {
    draw_start();
}
"#),
    (0x8100_a560, r#"#[no_mangle]
pub unsafe extern "C" fn _setenv(name: *mut i8, value: *mut i8, mode: i32) -> i32 {
    core::ptr::write_volatile(0x8020_0400 as *mut [u32; 3], [name as u32, value as u32, mode as u32]);
    core::ptr::write_volatile(0x8020_040c as *mut [u8; 24], *(name as *const [u8; 24]));
    0
}
"#),
    // the SCSI driver's transfer, which logs its arguments, and READ CAPACITY
    (0x8102_8c0c, r#"#[no_mangle]
pub unsafe extern "C" fn fn_81028c0c(unit: *mut core::ffi::c_void, buf: u32, lba: u32, blocks: i32, cdb: *mut u8) -> u32 {
    core::ptr::write_volatile(0x8020_0420 as *mut [u32; 5], [unit as u32, buf, lba, blocks as u32, cdb as u32]);
    1
}
"#),
    (0x8102_992c, "#[no_mangle]\npub unsafe extern \"C\" fn fn_8102992c(_unit: *mut core::ffi::c_void) -> u32 {\n    0x1234\n}\n"),
    // the init chain's call that writes the firmware's memory descriptors, and the routine that adds one
    (0x8100_0498, r#"extern "C" {
    fn firmware_descriptors();
}
#[inline(never)]
#[no_mangle]
pub unsafe extern "C" fn init_chain() {
    firmware_descriptors();
}
"#),
    (0x8100_3ebc, "#[no_mangle]\npub unsafe extern \"C\" fn firmware_descriptors() {\n    core::ptr::write_volatile(0x8020_050c as *mut u32, 1);\n}\n"),
    (0x8101_6568, r#"#[no_mangle]
pub unsafe extern "C" fn translated_split(address: u32, pages: i32, kind: u32) -> *mut u32 {
    core::ptr::write_volatile(0x8020_0500 as *mut [u32; 3], [address, pages as u32, kind]);
    core::ptr::null_mut()
}
"#),
    // the menu actions' callees
    (0x8100_00e0, mark!("translated_firmware", "", "1 << 16")),
    (0x8100_0654, mark!("translated_stop", "", "2 << 16")),
    (0x8100_06d4, mark!("translated_power_off", "a0: u32", "3 << 16 | a0")),
    (0x8100_06f4, mark!("translated_restart", "", "4 << 16")),
    (0x8100_0768, mark!("translated_reboot", "", "5 << 16")),
    (0x8100_0994, mark!("translated_tune", "a0: u32", "6 << 16 | a0")),
    (0x8103_9ac0, mark!("translated_startup", "", "7 << 16")),
];

#[test]
fn the_hand_written_routines_link_and_behave_in_both_byte_orders() {
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let root = tests.join("../../..");
    for order in ["mips", "mipsel"] {
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("hand-{order}"));
        let _ = fs::remove_dir_all(d.join("units"));
        fs::create_dir_all(d.join("units")).unwrap();
        let mut results = Vec::new();
        for (addr, text) in STANDINS {
            fs::write(d.join(format!("units/r_{addr:08x}.rs")), text).unwrap();
            results.push(format!("\"0x{addr:08x}\": {{\"status\": \"pass\"}}"));
        }
        let results = format!("{{{}}}", results.join(","));
        let hand = root.join("recomp/hand");
        recomp_crate::generate(&d.join("units"), &results, &d.join("crate"), &root.join("recomp/rt"), Some(&hand), None, &BTreeSet::new())
            .unwrap();
        let spec = root.join(format!("ip32/targets/{order}-r5000-none.json"));
        assert_eq!(clippy::hand_findings(&d.join("crate"), &spec, &d.join("clippy")), []);
        fs::write(d.join("first.bin"), [&[0; 8][..], b"SHDR", &0x200u32.to_be_bytes(), &[0; 0x1f0]].concat()).unwrap();
        fs::write(
            d.join("prom.json"),
            r#"{"schema": "shoji-o2-layout", "version": 1,
                "segments": [{"name": "sloader", "file": "first.bin"}, {"name": "firmware", "build": "firmware"}]}"#,
        )
        .unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_recomp-link"))
            .arg(d.join("crate"))
            .arg(root.join(format!("ip32/targets/{order}-r5000-none.json")))
            .arg(d.join("out"))
            .arg(d.join("prom.json"))
            .args(common::Facts::default().write(&d))
            .args(["--fix", "sloader"])
            .output()
            .unwrap();
        assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        let o = Command::new("python3")
            .arg(tests.join("hand.py"))
            .env("ELF", d.join("out/firmware.elf"))
            .env("ORDER", order)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .output()
            .unwrap();
        assert!(o.status.success(), "{order}: {}", String::from_utf8_lossy(&o.stderr));
    }
}
