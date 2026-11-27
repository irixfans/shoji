fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let ld = if std::env::var_os("CARGO_FEATURE_CHAIN").is_some() {
        "link-ip27-chain.ld"
    } else if std::env::var_os("CARGO_FEATURE_IP27").is_some() || std::env::var_os("CARGO_FEATURE_IP35").is_some() || std::env::var_os("CARGO_FEATURE_IP30").is_some() {
        "link-ip27.ld"
    } else if std::env::var_os("CARGO_FEATURE_O2").is_some() {
        "link-o2.ld"
    } else if std::env::var_os("CARGO_FEATURE_O2PROM").is_some() {
        "link-o2prom.ld"
    } else {
        "link-ip22.ld"
    };
    println!("cargo:rustc-link-arg-bins=-T{dir}/{ld}");
    println!("cargo:rerun-if-changed=link-ip27.ld");
    println!("cargo:rerun-if-changed=link-ip27-chain.ld");
    println!("cargo:rerun-if-changed=link-ip22.ld");
    println!("cargo:rerun-if-changed=link-o2.ld");
    println!("cargo:rerun-if-changed=link-o2prom.ld");
}
