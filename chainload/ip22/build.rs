fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    // -N: one read-write segment, which is all the PROM's loader needs.
    println!("cargo:rustc-link-arg-bin=stub=-T{dir}/stub.ld");
    println!("cargo:rustc-link-arg-bin=stub=-N");
    println!("cargo:rustc-link-arg-bin=hook=-T{dir}/hook.ld");
    println!("cargo:rerun-if-changed=stub.ld");
    println!("cargo:rerun-if-changed=hook.ld");
}
