# IA-64 Rust spike

Two `no_std` crates that prove Rust reaches IA-64 for SGI's SN2 machines (the Altix 350 first):

- `hello-efi`: an EFI application that prints a line at SGI's EFI shell (EFI 1.10, snprom 10.54).
- `hello-drv`: a Windows Server 2003 for Itanium kernel driver whose `DriverEntry` calls `DbgPrint`.

rustc nightly-2026-11-26 compiles them through rustc_codegen_gcc on a libgccjit built for
`ia64-linux-gnu`; [`ia64-gcc.json`](ia64-gcc.json) names `mips64` as a stand-in architecture, because
rustc has none for IA-64. The EFI image links with gnu-efi 4.0.4's IA-64 start-up files and
`objcopy -O efi-app-ia64`; the driver goes through [`elf2coff-ia64.py`](../elf2coff-ia64.py) and the
WDK 7.1's IA-64 `LINK` under Wine. The route, versions and gaps are in
[the study](../../../docs/research/ia64-rust-toolchain.md).

```sh
tools/build -w DIR ia64-image                 # once: the IA-64 image, about 30 minutes
tools/build -w DIR ia64-efi                   # DIR/out/ia64-efi/hello.efi and hello.img
NT_KITS=<mirror> tools/build -w DIR ia64-drv  # DIR/out/ia64-drv/hello.sys (kit wdk71ia64)
```

To run the EFI image, boot `hello.img` (a copy: the run writes to it) at SGI's EFI shell from an
Launcher checkout: `tools/launcher run linux --machine altix350 --cpus 1 --disk hello.img
--boot-command 'fs0:' --boot-command 'hello.efi'`.
