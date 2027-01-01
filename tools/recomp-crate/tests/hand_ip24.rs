//! The Indy's hand-written routines, linked into a stand-alone image and run by hand_ip24.py under Unicorn from the
//! reset entry. Runs in the toolchain image.

mod clippy;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const ROUTINES: &[&str] = &["reset_entry", "recomp_reset", "recomp_exception", "setjmp", "longjmp", "setup_serial_console", "record_cache_sizes", "size_secondary_cache", "read_cpu_eeprom", "flush_secondary_range", "play_startup_tune", "read_clock_ram", "uncache_kseg0", "init_trap_vectors", "probe_address", "map_scsi_dma", "flush_scsi_dma", "wipe_prom_ram", "set_prom_stack", "enter_interactive_mode", "halt_system", "start_over", "caller_address", "counter_delay"];

// the translated routines the hand-written ones call; hand_ip24.py sees the calls
const STAND_INS: &[&str] = &[
    "setup_peripheral_bus",
    "start_audio_transmit",
    "setup_scsi",
    "setup_interrupts",
    "prom_main",
    "audio_alloc",
    "wait_audio_dma",
    "setup_hal2",
    "enable_audio_output",
    "start_audio_dma",
    "build_audio_descriptors",
    "save_vectors",
    "restore_vectors",
    "delay_us",
    "print_message",
    "write_back_dcache",
    "prom_panic",
    "reset_hpc3_channels",
    "size_memory_banks",
    "pulse_gio_reset",
    "arm_power_switch",
    "prom_monitor",
    "close_devices",
    "show_halt",
    "write_back_whole_dcache",
];

// SGI's big-endian addresses for MC registers and HPC3 byte, halfword and word registers, one of them a parameter
const DEVICES: &str = r#"#[no_mangle]
pub unsafe extern "C" fn poke_devices(a0: *mut u32) {
    ::core::ptr::write_volatile(0xbfa000d4usize as *mut u32, 0x11223344);
    ::core::ptr::write_volatile(0xbfbd9833usize as *mut u8, 0x55);
    ::core::ptr::write_volatile(0xbfbd9812usize as *mut u16, 0x6677);
    ::core::ptr::write_volatile(0x9fbd9858usize as *mut u32, 0x8899aabb);
    ::core::ptr::write_volatile(a0, 0xccddeeff);
    // HPC3 GIO_MISC and both SCSI channels' control, as SGI sets them up for a big-endian CPU
    ::core::ptr::write_volatile(0xbfbb0004usize as *mut u32, 0x1);
    ::core::ptr::write_volatile(0xbfb91004usize as *mut u32, 0x10);
    ::core::ptr::write_volatile(0xbfb93004usize as *mut u32, 0x40);
    // a GIO slot's registers: Newport's display bus data
    ::core::ptr::write_volatile(0xbf0f0243usize as *mut u8, 0x77);
    ::core::ptr::write_volatile(0xbf0f0242usize as *mut u16, 0x1d01);
    ::core::ptr::write_volatile(0xbf0f0240usize as *mut u32, 0x2468ace0);
}
"#;

// the loop `delay_us` ends in, as the translator writes it, with the count the calibration gave
const DELAY: &str = r#"#[no_mangle]
pub unsafe extern "C" fn delay_loop(mut a0: i32, a1: i32) -> i32 {
    let mut next = a0 - a1;
    loop {
        let last = next;
        if !(0 < a0) {
            return last;
        }
        next = last - a1;
        a0 = last;
    }
}
"#;

// translated units with the translator's types: two callees, a caller of hand-written routines, and SGI's device accesses
const UNITS: [(u32, &str); 11] = [
    (0xbfc0_28e4, "extern \"C\" {\n    fn fn_bfc110b0(a0: i32, a1: i32, a2: *mut u8) -> *mut u32;\n    fn fn_bfc0e590(a0: i32, a1: i32);\n    fn fn_bfc42030(a0: *mut core::ffi::c_void) -> u32;\n    fn fn_bfc42064(a0: *mut core::ffi::c_void, a1: i32);\n}\n#[no_mangle]\npub unsafe extern \"C\" fn fn_bfc028e4(a0: i32) -> u32 {\n    fn_bfc0e590(a0, a0);\n    let buf = a0 as usize as *mut core::ffi::c_void;\n    if fn_bfc42030(buf) as i32 != 0 {\n        fn_bfc42064(buf, 1);\n    }\n    fn_bfc110b0(a0, a0, core::ptr::null_mut()) as u32\n}\n"),
    (0xbfc0_28c4, "#[no_mangle]\n#[inline(never)]\npub unsafe extern \"C\" fn read_nvram_string(a0: u32, a1: u32) -> u32 {\n    core::ptr::write_volatile(0xa0000004usize as *mut u32, a0 + a1);\n    0\n}\n"),
    (0xbfc4_2710, "#[no_mangle]\n#[inline(never)]\npub unsafe extern \"C\" fn parse_number(a0: *mut u8, a1: *mut core::ffi::c_void) -> *mut u8 {\n    core::ptr::write_volatile(0xa0000008usize as *mut *mut core::ffi::c_void, a1);\n    a0\n}\n"),
    (0xbfc4_2720, DEVICES),
    (0xbfc4_2730, DELAY),
    // Start System's autoboot, which draws its message and then makes the call the NT hook follows
    (0xbfc3_e884, "#[no_mangle]\n#[inline(never)]\npub unsafe extern \"C\" fn fn_bfc3e884() {\n    core::ptr::write_volatile(0xa0000010usize as *mut u32, 1);\n}\n"),
    (0xbfc3_fd30, "extern \"C\" {\n    fn fn_bfc3e884();\n}\n#[no_mangle]\npub unsafe extern \"C\" fn autoboot() -> u32 {\n    fn_bfc3e884();\n    core::ptr::read_volatile(0xa0000010usize as *const u32)\n}\n"),
    // the two paths that build SGI's memory list, the routine they end it with, and its split
    (0xbfc0_2470, "extern \"C\" {\n    fn fn_bfc02808();\n}\n#[no_mangle]\n#[inline(never)]\npub unsafe extern \"C\" fn fn_bfc02470(_mode: i32) {\n    fn_bfc02808();\n}\n"),
    (0xbfc0_276c, "extern \"C\" {\n    fn fn_bfc02808();\n}\n#[no_mangle]\n#[inline(never)]\npub unsafe extern \"C\" fn fn_bfc0276c() {\n    fn_bfc02808();\n}\n"),
    (0xbfc0_2808, "#[no_mangle]\n#[inline(never)]\npub unsafe extern \"C\" fn fn_bfc02808() {\n    core::ptr::write_volatile(0xa000000cusize as *mut u32, 1);\n}\n"),
    (0xbfc1_0c14, "#[no_mangle]\n#[inline(never)]\npub unsafe extern \"C\" fn md_dealloc(a0: u32, a1: i32, a2: u32) -> *mut u32 {\n    core::ptr::write_volatile(0xa0000020usize as *mut u32, a0);\n    core::ptr::write_volatile(0xa0000024usize as *mut i32, a1);\n    core::ptr::write_volatile(0xa0000028usize as *mut u32, a2);\n    core::ptr::null_mut()\n}\n"),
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
        for (addr, text) in UNITS {
            fs::write(d.join(format!("units/r_{addr:08x}.rs")), text).unwrap();
        }
        let results = UNITS.map(|(addr, _)| format!("\"0x{addr:08x}\": {{\"status\": \"pass\"}}")).join(",");
        recomp_crate::generate_for(image, &d.join("units"), &format!("{{{results}}}"), &d.join("crate"), &root.join("recomp/rt"), Some(&hand), None, &BTreeSet::new())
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
        let keep: String = ROUTINES.iter().chain(&["poke_devices", "delay_loop", "autoboot", "fn_bfc02470"]).map(|r| format!("    Address(recomp_ip24::routines::{r} as *const ()),\n")).collect();
        // each stores its own number, or the linker folds them into one; above the RAM vectors
        let stand_ins: String = STAND_INS.iter().enumerate().map(|(i, n)| format!("#[no_mangle]\npub unsafe extern \"C\" fn {n}() {{\n    core::ptr::write_volatile(0xa0001800u32 as *mut u32, {i});\n}}\n")).collect();
        fs::write(
            d.join("image/src/main.rs"),
            format!(
                "#![no_std]\n#![no_main]\n#[panic_handler]\nfn panic(_: &core::panic::PanicInfo) -> ! {{\n    loop {{}}\n}}\n\
                 #[repr(transparent)]\nstruct Address(*const ());\nunsafe impl Sync for Address {{}}\n\
                 #[used]\n#[link_section = \".keep\"]\nstatic KEEP: [Address; {}] = [\n{keep}    Address(exception_entry as *const ()),\n];\n\
                 extern \"C\" {{\n    fn exception_entry();\n}}\n{stand_ins}",
                ROUTINES.len() + 5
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
