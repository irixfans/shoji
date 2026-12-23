fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    let wide = std::env::var("CARGO_CFG_TARGET_POINTER_WIDTH").unwrap() == "64";
    let base = if wide { "0xffffffff80100000" } else { "0x80100000" };
    let script = std::fs::read_to_string("link.ld").unwrap().replace("@BASE@", base);
    std::fs::write(format!("{out}/link.ld"), script).unwrap();
    println!("cargo:rustc-link-arg=-T{out}/link.ld");
    println!("cargo:rerun-if-changed=link.ld");
}
