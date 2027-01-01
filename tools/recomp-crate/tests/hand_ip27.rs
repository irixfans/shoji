//! The IP27's and IP35's hand-written routines, linked into a stand-alone image each and run by hand_ip27.py and
//! hand_ip35.py under Unicorn. Runs in the toolchain image. An Origin crate has no image writer, so the test links its own.

mod clippy;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const ROUTINES: &[&str] = &[
    "test_icache_arrays",
    "test_dcache_arrays",
    "clear_icache",
    "clear_dcache",
    "clear_scache",
    "test_scache_arrays",
    "invalidate_scache",
    "claim_dcache_lines",
    "reset_entry",
    "recomp_reset",
    "recomp_exception",
    "write_window_entry",
    "map_window_flash",
    "map_window_ram_uncached",
    "map_window_ram_cached",
    "map_window_node_ram",
    "read_entry_hi",
    "read_entry_lo",
    "setjmp",
    "longjmp",
    "arm_fault_return",
    "drop_fault_return",
    "save_gpr_context",
    "read_cop0_by_number",
    "write_cop0_by_number",
    "read_fpr_by_index",
    "set_fp_reg_by_index",
];

// the second program's copies, by the names its translated units declare
const COPIES: &[&str] = &[
    "setjmp as fn_c000000011c7e960",
    "longjmp as fn_c000000011c7e994",
    "arm_fault_return as setfault_c000000011c7e9d4",
    "drop_fault_return as restorefault_c000000011c7ea3c",
];

const IP35_COPIES: &[&str] = &[
    "setjmp as fn_c0000000130e5af0",
    "longjmp as fn_c0000000130e5b24",
    "arm_fault_return as setfault_c0000000130e5b64",
    "drop_fault_return as restorefault_c0000000130e5bcc",
];

// what the reset routines call that is translated, or not there yet; hand_ip27.py sees the calls
const STAND_INS: &[&str] = &[
    "init_i2c_controller",
    "start_node_timer",
    "run_prom_main",
    "clear_perf_counters",
    "monitor_stack_top",
    "monitor_main",
    // the monitor's ways out, which hand_io6.rs runs, call the rest
    "sn_halt_message",
    "sn_power_down",
    "sn_restart",
    "sn_reboot",
    "sn_menu",
    "sn_soft_init",
    "sn_cache_geometry",
    "sn_flush_scache",
    "sn_command_loop",
];

const IP35_ROUTINES: &[&str] = &[
    "clear_icache",
    "clear_dcache",
    "clear_scache",
    "claim_dcache_lines",
    "reset_entry",
    "recomp_reset",
    "slave_entry",
    "recomp_exception",
    "write_window_entry",
    "map_window_flash",
    "map_window_ram_uncached",
    "map_window_ram_cached",
    "map_window_node_ram",
    "read_entry_hi",
    "read_entry_lo",
    "setjmp",
    "longjmp",
    "arm_fault_return",
    "drop_fault_return",
    "cache_init_mark_deadbeef",
    "get_cop0",
    "set_cop0",
    "read_fpr_by_index",
    "set_fp_reg_by_index",
    "prom_copy_window_loop",
    "store_scache_tag_way",
    "store_scache_tag_36",
];

const IP35_STAND_INS: &[&str] = &[
    "start_node_timer",
    "run_prom_main",
    "clear_perf_counters",
    "monitor_stack_top",
    "monitor_main",
    // the monitor's ways out, which hand_io6.rs runs, call the rest
    "sn_halt_message",
    "sn_power_down",
    "sn_restart",
    "sn_reboot",
    "sn_menu",
    "sn_soft_init",
    "sn_cache_geometry",
    "sn_flush_scache",
    "sn_command_loop",
];

// the pattern tables are SGI's data; hand_ip27.py puts its own there
const SCRIPT: &str = "ENTRY(clear_icache)
SECTIONS {
    . = 0xffffffff80100000;
    .text : { KEEP(*(.text .text.*)) }
    .rodata : { KEEP(*(.keep)) *(.rodata .rodata.*) }
    .data : { *(.data .data.* .got .got.*) }
    .bss : { *(.bss .bss.* .sbss COMMON) }
    /DISCARD/ : { *(.reginfo .MIPS.abiflags .pdr .gnu.attributes .mdebug.*) }
}
g_c00000001fc74b00 = 0xffffffff80200000;
g_c00000001fc74b30 = 0xffffffff80200030;
g_c00000001fc74b90 = 0xffffffff80200090;
/* the monitor's start names these; hand_io6.rs runs it */
recomp_image_end = 0xffffffff80200100;
recomp_bss_end = 0xffffffff80200100;
";

#[test]
fn the_ip27_hand_written_routines_behave_in_both_byte_orders() {
    check(&recomp_crate::images::IP27, ROUTINES, STAND_INS);
}

#[test]
fn the_ip35_hand_written_routines_behave_in_both_byte_orders() {
    check(&recomp_crate::images::IP35, IP35_ROUTINES, IP35_STAND_INS);
}

fn check(image: &recomp_crate::images::Image, routines: &[&str], stand_ins: &[&str]) {
    let (name, krate) = (image.name, image.krate().replace('-', "_"));
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let root = tests.join("../../..");
    for order in ["mips64", "mips64el"] {
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("hand-{name}-{order}"));
        fs::create_dir_all(d.join("units")).unwrap();
        fs::create_dir_all(d.join("image/src")).unwrap();
        let hand = root.join("recomp").join(image.hand);
        recomp_crate::generate_for(image, &d.join("units"), "{}", &d.join("crate"), &root.join("recomp/rt"), Some(&hand), None, &BTreeSet::new())
            .unwrap();
        let routines_rs = fs::read_to_string(d.join("crate/src/routines.rs")).unwrap();
        for copy in if name == "ip27" { COPIES } else { IP35_COPIES } {
            assert!(routines_rs.contains(&format!("::{copy};")), "{copy}");
        }
        let spec = root.join(format!("ip27/prom/targets/{order}-r10000-none.json"));
        assert_eq!(clippy::hand_findings(&d.join("crate"), &spec, &d.join("clippy")), []);
        let keep: String = routines.iter().map(|r| format!("    Address({krate}::routines::{r} as *const ()),\n")).collect();
        // each stores its own number, or the linker folds them into one
        let stand_ins: String = stand_ins.iter().enumerate().map(|(i, n)| format!("#[no_mangle]\npub unsafe extern \"C\" fn {n}() {{\n    core::ptr::write_volatile(0xffffffff80600000u64 as *mut usize, {i});\n}}\n")).collect();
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
        // recomp-link builds at "z", where the loop that waits for a launch must need no stack either; Unicorn faults on
        // what "z" makes of the rest, a page's first store in a delay slot
        let builds: &[(&str, &[&str])] = if name == "ip35" { &[("s", &[]), ("z", &["Launch"])] } else { &[("s", &[])] };
        for (opt, only) in builds {
            fs::write(
                d.join("image/Cargo.toml"),
                format!(
                    "[package]\nname = \"image\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
                     [dependencies]\nrecomp-{name} = {{ path = \"../crate\" }}\n\n[workspace]\n\n\
                     [profile.release]\npanic = \"abort\"\ncodegen-units = 1\nopt-level = \"{opt}\"\n"
                ),
            )
            .unwrap();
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
                .arg(tests.join(format!("hand_{name}.py")))
                .args(*only)
                .env("ELF", d.join(format!("target/{order}-r10000-none/release/image")))
                .env("ORDER", order)
                .env("PYTHONDONTWRITEBYTECODE", "1")
                .output()
                .unwrap();
            assert!(o.status.success(), "{order}, opt-level {opt}: {}", String::from_utf8_lossy(&o.stderr));
        }
    }
}
