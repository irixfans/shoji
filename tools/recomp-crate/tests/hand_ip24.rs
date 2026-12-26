//! The Indy's hand-written routines, linked into a stand-alone image and run by hand_ip24.py under Unicorn from the
//! reset entry. Runs in the toolchain image.

mod clippy;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const ROUTINES: &[&str] = &["reset_entry", "recomp_reset", "recomp_exception", "setjmp", "longjmp", "setup_serial_console", "record_cache_sizes", "size_secondary_cache", "read_cpu_eeprom", "flush_secondary_range", "play_startup_tune", "read_clock_ram", "uncache_kseg0"];

// the translated routines the hand-written ones call; hand_ip24.py sees the calls
const STAND_INS: &[&str] = &[
    "setup_peripheral_bus",
    "start_audio_transmit",
    "setup_scsi",
    "setup_interrupts",
    "prom_main",
    "audio_alloc",
    "read_nvram_string",
    "parse_number",
    "wait_audio_dma",
    "setup_hal2",
    "enable_audio_output",
    "start_audio_dma",
    "build_audio_descriptors",
];

const SCRIPT: &str = "ENTRY(reset_entry)
SECTIONS {
    . = 0xbfc00000;
    .text : { KEEP(*(.text.reset_entry)) *(.text .text.*) }
    .rodata : { KEEP(*(.keep)) *(.rodata .rodata.* .data .data.* .got .got.*) }
    .bss 0xa8720000 (NOLOAD) : { *(.bss .bss.* .sbss COMMON) }
    /DISCARD/ : { *(.reginfo .MIPS.abiflags .pdr .gnu.attributes .mdebug.*) }
}
recomp_bss_start = ADDR(.bss);
recomp_bss_end = ADDR(.bss) + SIZEOF(.bss);
";

#[test]
fn the_indys_hand_written_routines_behave_in_both_byte_orders() {
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let root = tests.join("../../..");
    for order in ["mips", "mipsel"] {
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("hand-ip24-{order}"));
        fs::create_dir_all(d.join("units")).unwrap();
        fs::create_dir_all(d.join("image/src")).unwrap();
        let image = &recomp_crate::images::IP24;
        let hand = root.join("recomp").join(image.hand);
        recomp_crate::generate_for(image, &d.join("units"), "{}", &d.join("crate"), &root.join("recomp/rt"), Some(&hand), None, &BTreeSet::new())
            .unwrap();
        let spec = root.join(format!("ip22/prom/targets/{order}-r4000-none.json"));
        assert_eq!(clippy::hand_findings(&d.join("crate"), &spec, &d.join("clippy")), []);
        fs::write(
            d.join("image/Cargo.toml"),
            "[package]\nname = \"image\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nrecomp-ip24 = { path = \"../crate\" }\n\n[workspace]\n\n\
             [profile.release]\npanic = \"abort\"\nopt-level = \"s\"\n",
        )
        .unwrap();
        let keep: String = ROUTINES.iter().map(|r| format!("    Address(recomp_ip24::routines::{r} as *const ()),\n")).collect();
        // each stores its own number, or the linker folds them into one
        let stand_ins: String = STAND_INS.iter().enumerate().map(|(i, n)| format!("#[no_mangle]\npub unsafe extern \"C\" fn {n}() {{\n    core::ptr::write_volatile(0xa0000000u32 as *mut u32, {i});\n}}\n")).collect();
        fs::write(
            d.join("image/src/main.rs"),
            format!(
                "#![no_std]\n#![no_main]\n#[panic_handler]\nfn panic(_: &core::panic::PanicInfo) -> ! {{\n    loop {{}}\n}}\n\
                 #[repr(transparent)]\nstruct Address(*const ());\nunsafe impl Sync for Address {{}}\n\
                 #[used]\n#[link_section = \".keep\"]\nstatic KEEP: [Address; {}] = [\n{keep}    Address(exception_entry as *const ()),\n];\n\
                 extern \"C\" {{\n    fn exception_entry();\n}}\n{stand_ins}",
                ROUTINES.len() + 1
            ),
        )
        .unwrap();
        fs::write(d.join("link.ld"), SCRIPT).unwrap();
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
            .arg(tests.join("hand_ip24.py"))
            .env("ELF", d.join(format!("target/{order}-r4000-none/release/image")))
            .env("ORDER", order)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .output()
            .unwrap();
        assert!(o.status.success(), "{order}: {}", String::from_utf8_lossy(&o.stderr));
    }
}
