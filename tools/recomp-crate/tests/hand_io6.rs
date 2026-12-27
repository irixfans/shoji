//! The IO6 monitor's hand-written routines, linked into a stand-alone image and run by hand_io6.py under Unicorn. Runs
//! in the toolchain image.

mod clippy;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const ROUTINES: &[&str] = &["monitor_entry", "recomp_monitor_map", "recomp_monitor_start", "recomp_exception"];

// the translated routines they call; hand_io6.py sees the calls
const STAND_INS: &str = "#[no_mangle]
pub unsafe extern \"C\" fn node_id() -> i64 {
    1
}
#[no_mangle]
pub unsafe extern \"C\" fn monitor_stack_top() -> i64 {
    0xffffffff80480000u64 as i64
}
#[no_mangle]
pub unsafe extern \"C\" fn clear_perf_counters() {}
#[no_mangle]
pub unsafe extern \"C\" fn monitor_main(argument: u64) -> ! {
    core::ptr::write_volatile(0xffffffff80600000u64 as *mut u64, argument);
    loop {}
}
";

// a translated caller of the fault buffer routines, with the translator's types
const CALLER: &str = "extern \"C\" {
    fn fn_c000000011c84440(a0: *mut core::ffi::c_void) -> i64;
    fn fn_c000000011c84474(a0: *mut core::ffi::c_void, a1: i64);
    fn setfault(a0: i64, a1: *mut core::ffi::c_void) -> i64;
    fn restorefault(a0: i64);
}
#[no_mangle]
pub unsafe extern \"C\" fn fault_caller(buf: *mut core::ffi::c_void) {
    if fn_c000000011c84440(buf) != 0 {
        fn_c000000011c84474(buf, 1);
    }
    setfault(0, buf);
    restorefault(0);
}
";

// the image's bounds; hand_io6.py fills between them
const SCRIPT: &str = "ENTRY(monitor_entry)
SECTIONS {
    . = 0xffffffff80100000;
    .text : { KEEP(*(.text .text.*)) }
    .rodata : { KEEP(*(.keep)) *(.rodata .rodata.*) }
    .data : { *(.data .data.* .got .got.*) }
    .bss : { *(.bss .bss.* .sbss COMMON) }
    /DISCARD/ : { *(.reginfo .MIPS.abiflags .pdr .gnu.attributes .mdebug.*) }
}
recomp_image_end = 0xffffffff80200003;
recomp_bss_end = 0xffffffff80201000;
/* a word of code to copy up, in the area the start-up code clears */
recomp_spill_load = 0xffffffff80200008;
recomp_spill_start = 0xffffffff80700000;
recomp_spill_end = 0xffffffff80700008;
";

#[test]
fn the_io6_hand_written_routines_behave_in_both_byte_orders() {
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let root = tests.join("../../..");
    for order in ["mips64", "mips64el"] {
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("hand-io6-{order}"));
        fs::create_dir_all(d.join("units")).unwrap();
        fs::create_dir_all(d.join("image/src")).unwrap();
        let hand = root.join("recomp/hand/io6");
        let image = &recomp_crate::images::IO6;
        fs::write(d.join("units/r_c000000011c01000.rs"), CALLER).unwrap();
        let results = "{\"0xc000000011c01000\": {\"status\": \"pass\"}}";
        recomp_crate::generate_for(image, &d.join("units"), results, &d.join("crate"), &root.join("recomp/rt"), Some(&hand), None, &BTreeSet::new())
            .unwrap();
        let spec = root.join(format!("ip27/prom/targets/{order}-r10000-none.json"));
        assert_eq!(clippy::hand_findings(&d.join("crate"), &spec, &d.join("clippy")), []);
        fs::write(
            d.join("image/Cargo.toml"),
            "[package]\nname = \"image\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nrecomp-io6 = { path = \"../crate\" }\n\n[workspace]\n\n\
             [profile.release]\npanic = \"abort\"\nopt-level = \"s\"\n",
        )
        .unwrap();
        let keep: String = ROUTINES.iter().map(|r| format!("    Address(recomp_io6::routines::{r} as *const ()),\n")).collect();
        fs::write(
            d.join("image/src/main.rs"),
            format!(
                "#![no_std]\n#![no_main]\n#[panic_handler]\nfn panic(_: &core::panic::PanicInfo) -> ! {{\n    loop {{}}\n}}\n\
                 #[repr(transparent)]\nstruct Address(*const ());\nunsafe impl Sync for Address {{}}\n\
                 #[used]\n#[link_section = \".keep\"]\nstatic KEEP: [Address; {}] = [\n{keep}];\n{STAND_INS}",
                ROUTINES.len()
            ),
        )
        .unwrap();
        fs::write(d.join("link.ld"), SCRIPT).unwrap();
        let o = Command::new("cargo")
            .args(["rustc", "--release", "--target"])
            .arg(root.join(format!("ip27/prom/targets/{order}-r10000-none.json")))
            .args(["-Zbuild-std=core,compiler_builtins", "-Zjson-target-spec", "--"])
            .arg(format!("-Clink-arg=-T{}", d.join("link.ld").display()))
            .current_dir(d.join("image"))
            .env("CARGO_TARGET_DIR", d.join("target"))
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let o = Command::new("python3")
            .arg(tests.join("hand_io6.py"))
            .env("ELF", d.join(format!("target/{order}-r10000-none/release/image")))
            .env("ORDER", order)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .output()
            .unwrap();
        assert!(o.status.success(), "{order}: {}", String::from_utf8_lossy(&o.stderr));
    }
}
