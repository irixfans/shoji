fn main() {
    println!("cargo:rerun-if-changed=link.ld");
    let ld = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("link.ld");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips64") {
        println!("cargo:rustc-link-arg-bins=-T{}", ld.display());
    }
}
