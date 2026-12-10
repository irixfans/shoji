# nt-bindings

Rust bindings for the NT 4.0 DDK, generated when the crate builds. The DDK
headers are read from a kit you supply; no Microsoft header, library or
generated output is ever committed.

Each subset is a cargo feature: `kernel` (the `ntddk.h` slice drivers use),
`scsiport` (the ScsiPort miniport interface), `hal` (the structures and kernel
imports a HAL uses), `ndis` (NDIS 3.0 miniports, with the OIDs) and `videoport`
(video miniports under `videoprt.sys`) and `winddi` (display driver DLLs under `win32k.sys`: the DDI structures, the `Eng*` calls and the video IOCTLs) exist.
`winddi.h` includes DirectDraw's header, which the kits do not carry, so `subsets/stubs/ddraw.h` is a placeholder of our own with the types it names.

## Using it

1. Unpack the NT 4.0 DDK and the VC++ C runtime headers (the DDK headers
   include `excpt.h`, `pshpack1.h` and friends). `tools/toolchain/extract.sh`
   does it for the mirror layout.
2. Make a lower-case include farm of symlinks (the kit trees are upper case):
   `sh farm.sh DDK_ROOT FARM_DIR CRT_INCLUDE_DIR`. It makes `inc`, `storage`,
   `network`, `video` and `crt` under `FARM_DIR`.
3. Build with `NT_DDK_FARM=FARM_DIR` set. Depend on the crate with the
   features you need. `NT_DDK_DEF_DIR` says where the import definitions go
   (default: cargo's `OUT_DIR`).

`build.rs` writes `<subset>.rs`, included as `nt_bindings::<subset>`, and
`<subset>.def`. The `.def` lists the functions the generated extern block
declares; feed it to `LIB32.EXE -def:` to make the import library, as
`drivers/wd33c93/build.sh` does. Our own `.def` is used instead of the DDK's
`.lib` files because linker 2.42 lays out the DDK's import members 16 bytes
apart, so the loader would resolve only the first import (see the toolchain
spike notes).

Types are NT's ILP32 ones (`c_long` is 32 bits) whatever machine compiles the
bindings; bindgen parses the headers as little-endian MIPS o32.

## Adding a subset

1. Write `subsets/<name>.h`: a header that includes what the subset needs,
   nothing else.
2. Add an entry to `SUBSETS` in `build.rs`: the header, the farm directories to
   search (`inc`, `storage`, `network`, `video`, `crt`), allow-list regexes for
   the functions, types and constants to generate (dependencies come along),
   and the image the functions are imported from (`ndis.sys`, `videoprt.sys`).
3. Add the feature to `Cargo.toml` and a gated `pub mod <name>` in `src/lib.rs`.
4. Check the layout of every structure you use against clang's for the same
   header (a probe with `sizeof` and `offsetof` through
   `clang -target mipsel-unknown-linux-gnu -emit-llvm`), and put the numbers in
   `const` assertions in the driver, gated on `target_pointer_width = "32"`.
   `drivers/wd33c93/src/lib.rs` has the pattern. The bindings compile on the host
   with host layouts, so the assertions only run in the MIPS build.
5. Add the subset's expected imports to the driver's image check.

The `kernel` subset includes the file calls a driver loads firmware with
(`ZwCreateFile`, `ZwReadFile`, `ZwQueryInformationFile`, `ZwClose`, `OBJECT_ATTRIBUTES`,
`IO_STATUS_BLOCK`, `FILE_STANDARD_INFORMATION`); `kernel::InitializeObjectAttributes` is
a function for the macro. `test.sh` checks their layouts against the DDK headers
(`layout-probe.c`) and runs `tests/kernel_files.rs`, in the kits image.

Macros do not survive bindgen: in the DDK's non-x86 builds `NdisQueryBuffer`,
`NdisMEthIndicateReceive` and friends are macros over `MDL` and `NDIS_MINIPORT_BLOCK`
fields, so a driver writes the same few lines itself. `NDIS_STATUS_*` are cast
macros; `subsets/ndis.h` runs them through an anonymous enum, which clang
evaluates, and they come out as `K_NDIS_STATUS_*`.

Variadic functions (`ScsiPortNotification`, `NdisWriteErrorLogEntry`) come out
as C-variadic externs, which Rust can call. Calling-convention equivalence with
Microsoft's compiler on MIPS is **unverified** until a driver runs under NT.
