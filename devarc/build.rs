fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let origin = std::env::var_os("CARGO_FEATURE_IP27").is_some() || std::env::var_os("CARGO_FEATURE_IP35").is_some();
    let ld = if std::env::var_os("CARGO_FEATURE_CHAIN").is_some() && origin {
        "link-origin-chain.ld"
    } else if std::env::var_os("CARGO_FEATURE_CHAIN").is_some() {
        "link-ip27-chain.ld"
    } else if std::env::var_os("CARGO_FEATURE_IP27").is_some() {
        "link-ip27-ram.ld"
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
    // the closure check (devarc/check-switch.py) reads the way back to IRIX through the relocations and the link map
    println!("cargo:rerun-if-env-changed=DEVARC_MAP");
    if let (Some(_), Ok(map)) = (std::env::var_os("CARGO_FEATURE_IRIX"), std::env::var("DEVARC_MAP")) {
        println!("cargo:rustc-link-arg-bins=--emit-relocs");
        println!("cargo:rustc-link-arg-bins=-Map={map}");
    }
    println!("cargo:rerun-if-changed=link-ip27.ld");
    println!("cargo:rerun-if-changed=link-ip27-ram.ld");
    println!("cargo:rerun-if-changed=link-ip27-chain.ld");
    println!("cargo:rerun-if-changed=link-origin-chain.ld");
    println!("cargo:rerun-if-changed=link-ip22.ld");
    println!("cargo:rerun-if-changed=link-o2.ld");
    println!("cargo:rerun-if-changed=link-o2prom.ld");
}
