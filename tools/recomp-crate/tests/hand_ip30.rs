//! The Octane's reset entry, linked with its hand-written routines into a stand-alone image and run by hand_ip30.py
//! under Unicorn. Runs in the toolchain image.

mod clippy;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

// the translated routines the reset path calls; hand_ip30.py sees the calls
const STAND_INS: &[&str] = &["bring_up_console", "set_up_clock", "main_startup"];

const SCRIPT: &str = "ENTRY(reset_entry)
SECTIONS {
    . = 0xffffffffbfc00000;
    .text : { KEEP(*(.text.reset_entry)) *(.text .text.*) }
    .rodata : { *(.rodata .rodata.* .data .data.* .got .got.*) }
    .bss : { *(.bss .bss.* .sbss COMMON) }
    /DISCARD/ : { *(.reginfo .MIPS.abiflags .pdr .gnu.attributes .mdebug.*) }
}
";

#[test]
fn the_octanes_reset_runs_with_no_stack_at_every_opt_level() {
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let root = tests.join("../../..");
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hand-ip30");
    fs::create_dir_all(d.join("units")).unwrap();
    fs::create_dir_all(d.join("image/src")).unwrap();
    let image = &recomp_crate::images::IP30;
    let hand = root.join("recomp").join(image.hand);
    recomp_crate::generate_for(image, &d.join("units"), "{}", &d.join("crate"), &root.join("recomp/rt"), Some(&hand), None, &BTreeSet::new())
        .unwrap();
    let spec = root.join("ip27/prom/targets/mips64-r10000-none.json");
    assert_eq!(clippy::hand_findings(&d.join("crate"), &spec, &d.join("clippy")), []);
    // each stores its own number, or the linker folds them into one
    let stand_ins: String = STAND_INS.iter().enumerate().map(|(i, n)| format!("#[no_mangle]\npub unsafe extern \"C\" fn {n}() {{\n    core::ptr::write_volatile(0xffffffff80001000u64 as *mut usize, {i});\n}}\n")).collect();
    fs::write(
        d.join("image/src/main.rs"),
        format!(
            "#![no_std]\n#![no_main]\n#[panic_handler]\nfn panic(_: &core::panic::PanicInfo) -> ! {{\n    loop {{}}\n}}\n\
             #[used]\nstatic KEEP: unsafe extern \"C\" fn() -> ! = recomp_ip30::routines::reset_entry;\n{stand_ins}"
        ),
    )
    .unwrap();
    fs::write(d.join("link.ld"), SCRIPT).unwrap();
    // recomp-link builds at "z"; the reset must not depend on it
    for opt in ["\"z\"", "\"s\"", "1", "2", "3"] {
        fs::write(
            d.join("image/Cargo.toml"),
            format!(
                "[package]\nname = \"image\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
                 [dependencies]\nrecomp-ip30 = {{ path = \"../crate\" }}\n\n[workspace]\n\n\
                 [profile.release]\npanic = \"abort\"\ncodegen-units = 1\nlto = true\nopt-level = {opt}\n"
            ),
        )
        .unwrap();
        let o = Command::new("cargo")
            .args(["rustc", "--release", "--target"])
            .arg(&spec)
            .args(["-Zbuild-std=core,compiler_builtins", "-Zjson-target-spec", "--"])
            .arg(format!("-Clink-arg=-T{}", d.join("link.ld").display()))
            .current_dir(d.join("image"))
            .env("CARGO_TARGET_DIR", d.join("target"))
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let o = Command::new("python3")
            .arg(tests.join("hand_ip30.py"))
            .env("ELF", d.join("target/mips64-r10000-none/release/image"))
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .output()
            .unwrap();
        assert!(o.status.success(), "opt-level {opt}: {}", String::from_utf8_lossy(&o.stderr));
    }
}
