// The packer (tools/pack/ip22dual.py) owns where the unpacker sits; UNPACK_AT is its flash offset and the descriptor is the 0x40 bytes before the code.
fn main() {
    println!("cargo:rerun-if-env-changed=UNPACK_AT");
    println!("cargo:rerun-if-changed=link.ld");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips") {
        let at = std::env::var("UNPACK_AT").expect("UNPACK_AT: the unpacker's flash offset (ip22dual.py unpack-at)");
        let at = u32::from_str_radix(at.trim_start_matches("0x"), 16).unwrap();
        println!("cargo:rustc-link-arg-bins=--defsym=DESC_AT={:#x}", 0xbfc0_0000u32 + at);
        println!("cargo:rustc-link-arg-bins=-T{}/link.ld", std::env::var("CARGO_MANIFEST_DIR").unwrap());
    }
}
