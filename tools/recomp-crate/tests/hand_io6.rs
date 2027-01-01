//! The hand-written entries of the IO6 monitor and of the IP27's and IP35's second programs, linked into a stand-alone
//! image and run by hand_io6.py under Unicorn. Runs in the toolchain image.

mod clippy;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const ROUTINES: &[&str] = &["monitor_entry", "recomp_monitor_stack", "recomp_monitor_map", "recomp_monitor_enter", "recomp_monitor_start", "recomp_exception", "call_on_fresh_stack"];
// the ways out of the monitor, and the translated routines they call
const EXITS: &[&str] =
    &["arc_halt", "arc_power_down", "arc_restart", "arc_reboot", "arc_enter_interactive_mode", "recomp_arc_exit", "recomp_arc_run", "arc_init", "recomp_monitor_clear"];
const CALLEES: &[&str] =
    &["sn_halt_message", "sn_power_down", "sn_restart", "sn_reboot", "sn_menu", "sn_soft_init", "sn_flush_scache"];
// an entry launched on another processor, in the IO6 and the IP27
const LAUNCHED: &str = "launched_set_module";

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

// each writes its own number, so no two share an address
const CALLED: &str = "unsafe fn called(n: u64) {
    core::ptr::write_volatile(0xffffffff80610000u64 as *mut u64, n);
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
    check(&recomp_crate::images::IO6);
}

#[test]
fn the_ip27_monitors_entry_behaves_in_both_byte_orders() {
    check(&recomp_crate::images::IP27);
}

#[test]
fn the_ip35_monitors_entry_behaves_in_both_byte_orders() {
    check(&recomp_crate::images::IP35);
}

fn check(image: &recomp_crate::images::Image) {
    let io6 = image.name == "io6";
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let root = tests.join("../../..");
    for order in ["mips64", "mips64el"] {
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("hand-{}-monitor-{order}", image.name));
        fs::create_dir_all(d.join("units")).unwrap();
        fs::create_dir_all(d.join("image/src")).unwrap();
        // a CPU PROM's other hand-written routines call translated ones this image lacks: only the monitor's own go in
        let mut hand = root.join("recomp").join(image.hand);
        if !io6 {
        let sgi = hand;
        hand = d.join("hand");
        fs::create_dir_all(&hand).unwrap();
        let mut listed = String::new();
        for line in fs::read_to_string(sgi.join("routines.tsv")).unwrap().lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() > 1 && (ROUTINES.contains(&f[1]) || EXITS.contains(&f[1]) || f[1] == LAUNCHED) {
                listed += &format!("{line}\n");
                let file = format!("r_{}.rs", &f[0][2..]);
                fs::copy(sgi.join(&file), hand.join(&file)).unwrap();
            }
        }
        fs::write(hand.join("routines.tsv"), listed).unwrap();
        fs::copy(sgi.join("callees.tsv"), hand.join("callees.tsv")).unwrap();
        }
        let results = if io6 {
            fs::write(d.join("units/r_c000000011c01000.rs"), CALLER).unwrap();
            "{\"0xc000000011c01000\": {\"status\": \"pass\"}}"
        } else {
            "{}"
        };
        recomp_crate::generate_for(image, &d.join("units"), results, &d.join("crate"), &root.join("recomp/rt"), Some(&hand), None, &BTreeSet::new())
            .unwrap();
        let spec = root.join(format!("ip27/prom/targets/{order}-r10000-none.json"));
        assert_eq!(clippy::hand_findings(&d.join("crate"), &spec, &d.join("clippy")), []);
        fs::write(
            d.join("image/Cargo.toml"),
            format!("[package]\nname = \"image\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
             [dependencies]\n{} = {{ path = \"../crate\" }}\n\n[workspace]\n\n\
             [profile.release]\npanic = \"abort\"\nopt-level = \"s\"\n", image.krate()),
        )
        .unwrap();
        let lib = image.krate().replace('-', "_");
        let mut routines = ROUTINES.to_vec();
        let mut stand_ins = STAND_INS.to_string();
        routines.extend(EXITS);
        if image.name != "ip35" {
            routines.push(LAUNCHED);
            stand_ins += "#[no_mangle]\npub unsafe extern \"C\" fn set_own_module() {\n    called(9);\n}\n";
        }
        for (n, name) in CALLEES.iter().enumerate() {
            stand_ins += &format!(
                "#[no_mangle]\npub unsafe extern \"C\" fn {name}() {{\n    called({n});\n}}\n"
            );
        }
        stand_ins += CALLED;
        let keep: String = routines.iter().map(|r| format!("    Address({lib}::routines::{r} as *const ()),\n")).collect();
        fs::write(
            d.join("image/src/main.rs"),
            format!(
                "#![no_std]\n#![no_main]\n#[panic_handler]\nfn panic(_: &core::panic::PanicInfo) -> ! {{\n    loop {{}}\n}}\n\
                 #[repr(transparent)]\nstruct Address(*const ());\nunsafe impl Sync for Address {{}}\n\
                 #[used]\n#[link_section = \".keep\"]\nstatic KEEP: [Address; {}] = [\n{keep}];\n{stand_ins}",
                routines.len()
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
            .env("IMAGE", image.name)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .output()
            .unwrap();
        assert!(o.status.success(), "{order}: {}", String::from_utf8_lossy(&o.stderr));
    }
}
