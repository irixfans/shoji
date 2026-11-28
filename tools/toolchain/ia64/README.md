# IA-64 Rust spike

Five `no_std` crates that prove Rust reaches IA-64 for SGI's SN2 machines (the Altix 350 first):

- `hello-efi`: an EFI application that prints a line at SGI's EFI shell (EFI 1.10, snprom 10.54).
- `tables-efi`: an EFI application that prints the EFI configuration tables, the ACPI tables behind the
  RSDP (MADT, SRAT, SLIT, FADT, FACS, any DSDT or SSDT) and the SAL system table, as an OS loader sees
  them at EFI time, then the translation state (region, protection key and control registers,
  `PAL_VM_SUMMARY`, `PAL_VM_TR_READ`) and the ACPI tables again after the SAL call that unhides the DSDT
  and SSDTs. `sys.S` holds its privileged register reads and PAL and SAL calls, because rustc has no
  IA-64 inline assembly; any `*.S` beside a crate is assembled and linked into its EFI image. With the
  `probe` feature (`ia64-probe`, `probe.efi`) the crate instead replays a Windows loader's region register,
  key register, purge and translation register writes one step at a time, running with data translation on
  after each, and stops printing at the step that breaks SGI's firmware. `probe.S` holds those writes and is
  linked into that build only.
- `hello-abi`: an EFI application that calls C compiled by GCC and is called back by it, with structs,
  homogeneous floating-point aggregates and variadic arguments, and prints how many checks failed
  ([`abi.c`](hello-abi/abi.c) is the C half).
- `sintwo-efi`: `sintwo.efi`, a shim to run at the EFI shell before a Windows loader: it masks the timer,
  whose SGI interrupt handler hangs in the loader's translation, and makes the SAL call that unhides the
  DSDT and SSDTs.
- `hello-drv`: a Windows Server 2003 for Itanium kernel driver whose `DriverEntry` calls `DbgPrint`.

rustc nightly-2026-11-26, patched with an `ia64` architecture and its C calling convention
([`rustc-patches/`](rustc-patches), applied by [`install-ia64-rustc.sh`](../install-ia64-rustc.sh)),
compiles them through rustc_codegen_gcc on a libgccjit built for `ia64-linux-gnu`; the target spec is
[`ia64-gcc.json`](ia64-gcc.json). The EFI image links with gnu-efi 4.0.4's IA-64 start-up files and
`objcopy -O efi-app-ia64`; the driver goes through [`elf2coff-ia64.py`](../elf2coff-ia64.py) and the
WDK 7.1's IA-64 `LINK` under Wine. The route, versions and gaps are in
[the study](../../../docs/research/ia64-rust-toolchain.md).

```sh
tools/build -w DIR ia64-image                 # once: the IA-64 image, about 1.5 hours and 10 GB in DIR
tools/build -w DIR ia64-efi                   # DIR/out/ia64-efi/hello.efi and hello.img
tools/build -w DIR ia64-tables               # DIR/out/ia64-tables/tables.efi and tables.img
tools/build -w DIR ia64-abi                   # DIR/out/ia64-abi/abi.efi and abi.img
tools/build -w DIR ia64-probe                 # DIR/out/ia64-probe/probe.efi and probe.img
tools/build -w DIR ia64-sintwo                # DIR/out/ia64-sintwo/sintwo.efi and sintwo.img
NT_KITS=<mirror> tools/build -w DIR ia64-drv  # DIR/out/ia64-drv/hello.sys (kit wdk71ia64)
```

To run an EFI image, boot its disk (a copy: the run writes to it) at SGI's EFI shell from an
Launcher checkout: `tools/launcher run linux --machine altix350 --cpus 1 --disk hello.img
--boot-command 'fs0:' --boot-command 'hello.efi'`; `tables.img` and `abi.img` run the same way with `tables.efi` and `abi.efi`.

[`rsp.py`](rsp.py) reads a running guest's registers and memory through QEMU's gdb stub (the run's
`gdb.sock`), because no gdb build here speaks IA-64.
