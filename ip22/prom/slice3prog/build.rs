fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bin=slice3prog=-T{dir}/prog.ld");
    println!("cargo:rustc-link-arg-bin=slice3prog=-N");
    println!("cargo:rerun-if-changed=prog.ld");
}
