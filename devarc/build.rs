fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    // The Indy's image is loaded into RAM by the stub, so it has its own layout.
    let ld = if std::env::var_os("CARGO_FEATURE_IP22").is_some() { "link-ip22.ld" } else { "link.ld" };
    println!("cargo:rustc-link-arg-bins=-T{dir}/{ld}");
    println!("cargo:rerun-if-changed=link.ld");
    println!("cargo:rerun-if-changed=link-ip22.ld");
}
