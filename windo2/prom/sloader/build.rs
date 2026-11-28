fn main() {
    println!("cargo:rerun-if-changed=link.ld");
    // The little-endian loader of the dual-order image sits SHOJI_FLASH_SHIFT bytes up the flash (hex); the other is at 0.
    println!("cargo:rerun-if-env-changed=SHOJI_FLASH_SHIFT");
    let shift = std::env::var("SHOJI_FLASH_SHIFT").ok().filter(|v| !v.is_empty()).map_or(0, |v| u32::from_str_radix(v.trim_start_matches("0x"), 16).unwrap());
    println!("cargo:rustc-env=FLASH_SHIFT={shift}");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let slots = if std::env::var("CARGO_FEATURE_PROM_4_8").is_ok() { 0xbfc0_1590u32 } else { 0xbfc0_15f0 };
        println!("cargo:rustc-link-arg-bins=--defsym=SHIFT={shift:#x}");
        println!("cargo:rustc-link-arg-bins=--defsym=ARCS_SLOTS={:#x}", slots + shift);
        println!("cargo:rustc-link-arg-bins=-T{dir}/link.ld");
    }
}
