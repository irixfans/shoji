fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    // -N: one read-write segment, which is all the PROM's loader needs.
    println!("cargo:rustc-link-arg-bin=stub=-T{dir}/stub.ld");
    println!("cargo:rustc-link-arg-bin=stub=-N");
    println!("cargo:rustc-link-arg-bin=nt=-T{dir}/stub.ld");
    println!("cargo:rustc-link-arg-bin=nt=-N");
    println!("cargo:rerun-if-changed=stub.ld");
}
