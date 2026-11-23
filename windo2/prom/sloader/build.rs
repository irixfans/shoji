fn main() {
    println!("cargo:rerun-if-changed=link.ld");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let slots = if std::env::var("CARGO_FEATURE_PROM_4_8").is_ok() { 0xbfc0_1590u32 } else { 0xbfc0_15f0 };
        println!("cargo:rustc-link-arg-bins=--defsym=ARCS_SLOTS={slots:#x}");
        println!("cargo:rustc-link-arg-bins=-T{dir}/link.ld");
    }
}
