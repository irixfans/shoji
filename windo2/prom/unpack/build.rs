fn main() {
    println!("cargo:rerun-if-changed=link.ld");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        // The two builds sit side by side in the staging chunk, at the addresses tools/pack/dualpack.py lays out.
        let at = if std::env::var("CARGO_CFG_TARGET_ENDIAN").as_deref() == Ok("big") { 0x8108_044cu32 } else { 0x8108_1c00 };
        println!("cargo:rustc-link-arg-bins=--defsym=UNPACK_AT={at:#x}");
        println!("cargo:rustc-link-arg-bins=-T{dir}/link.ld");
    }
}
