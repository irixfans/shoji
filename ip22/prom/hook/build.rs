// The packer (tools/pack/ip22dual.py) owns where the hook sits (HOOK_AT, a flash offset) and where the PROM's printf is in RAM (PRINTF_AT).
fn main() {
    println!("cargo:rerun-if-env-changed=HOOK_AT");
    println!("cargo:rerun-if-env-changed=PRINTF_AT");
    println!("cargo:rerun-if-changed=link.ld");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("mips") {
        let num = |name: &str| {
            let v = std::env::var(name).unwrap_or_else(|_| panic!("{name}: see ip22dual.py hook-env"));
            u32::from_str_radix(v.trim_start_matches("0x"), 16).unwrap()
        };
        println!("cargo:rustc-link-arg-bins=--defsym=HOOK_AT={:#x}", 0xbfc0_0000u32 + num("HOOK_AT"));
        println!("cargo:rustc-link-arg-bins=--defsym=prom_printf={:#x}", num("PRINTF_AT"));
        println!("cargo:rustc-link-arg-bins=-T{}/link.ld", std::env::var("CARGO_MANIFEST_DIR").unwrap());
    }
}
