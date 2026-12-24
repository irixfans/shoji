# A Rust kernel driver on NT 4.0 for MIPS

Question: can a Windows NT 4.0 for MIPS kernel driver written in Rust be built on
x86, and does NT 4.0 load and run it? Companion to the
[toolchain spike](spike-toolchain.md) (whose open question "does NT load what this
route builds" this answers) and the
[magnum trace](spike-magnum-arc-trace.md) (whose installed disk is used here).

Tags: **O** observed in this spike (command run, output or screen read), **I**
inferred, **U** not checked. Code is in the shoji repository, branch
`spike/rust-nt-driver` (three commits on top of `62d1b20`). No Microsoft file is
committed. Kits, images and scratch are released with the session.

## Answer

- **O** Yes. A `no_std` Rust `DriverEntry` built by rustc, linked by the NT 3.5 SDK's
  `LINK32.EXE` under Wine, loads on NT 4.0 Workstation (build 1381) on QEMU `magnum`,
  `net start rustdrv` reports "The rustdrv service was started successfully.", and the
  driver's registry write is there afterwards: `"Marker"="rust driver ran"`.
- **O** The same `DriverEntry` in C, built the existing clang route (ELF, then
  `elf2coff.py`, then `LINK32`), loads and runs the same way
  (`"Marker"="c driver ran"`). So nothing found is Rust-specific.
- **O** rustc's LLVM (23.1.4) writes Microsoft MIPS COFF directly (machine `0x166`,
  `IMAGE_REL_MIPS_REFHI/PAIR/REFLO/JMPADDR`). `LINK32` links that object unchanged, so
  the Rust route needs no converter. Debian's clang 19.1.7 still writes ELF for every
  `mipsel` Windows triple, so the C route still needs `elf2coff.py`.
- **O** `DbgPrint` output was **not** captured (section 6). Execution is proved by the
  registry value instead, which the driver writes with `RtlWriteRegistryValue` after its
  first `DbgPrint`.
- **O** Two things the earlier toolchain spike did not know: the DDK's `ntoskrnl.lib`
  cannot serve a driver with two or more imports under linker 2.42 (section 3), and
  `lld` 23.1.4 accepts `/machine:mips` but cannot link a driver (section 5).

## 1. Target and container

- **O** Target: `tools/toolchain/rust-driver/mipsel-nt-coff.json`. Little-endian, o32,
  `cpu` `mips2`, `+soft-float,+noabicalls`, 32-bit pointers, `panic-strategy` abort,
  static relocation model, LLVM triple `mipsel-pc-windows-msvc`. The data layout is
  `e-m:m-...`: LLVM 23 rejects `m:w` for this triple (error read: data layout differs
  from the LLVM default), so it has the ELF mangling although the object is COFF.
- **I** MIPS II rather than MIPS III (the stock `mipsel-unknown-none` is MIPS32r2 per the
  prior-art note, not checked here):
  NT runs the R4000 in 32-bit mode, so a MIPS III build could use 64-bit instructions
  that trap. Not tested; the C route used `-mcpu=mips3` and the small driver it built
  contains only 32-bit instructions (**O**, disassembly of the linked image).
- **U** `-mips-ssection-threshold=0` in `llvm-args` is a precaution against `gp`-relative
  small data, which NT has no `gp` for. The test driver has no `.sdata`, so the flag was
  never exercised.
- **O** Container: `localhost/shoji-toolchain`, the shoji image (Debian stable, Wine 10,
  clang/llvm/lld 19) with one addition: rustup 1.29.2 and `nightly-2026-10-27` with
  `rust-src`, pin and checksum copied from the run tool's
  `tools/build-env/Containerfile.iris`. `rustc 1.101.0-nightly (16d1ffac1 2026-10-26)`,
  LLVM 23.1.4. Also `mtools`, `dosfstools`, `genisoimage`. Built with
  `tools/container-engine build --memory 8g` (3m45s); every run uses `--memory 8g` and
  `--userns=keep-id` through shoji's `ctr`. Nothing was installed on the host.
- **O** Prior art: `rust-irix` gave the shape (a JSON target spec for a stock nightly,
  `-Z build-std`). Its target is big-endian N32 for IRIX and was not reused. The other
  projects named in the prior-art note (`rust_mips_nt4`, `ruststdwinnt4`,
  `powermac-nt-hal`) were **not** read for this spike (**U**).

## 2. Build commands

From a checkout of the branch, with `NT_KITS` pointing at the software mirror
(the kit mirror (`NT_KITS`) here) and `CONTAINER_ENGINE` at
`tools/container-engine`:

```sh
tools/toolchain/build-all.sh "$scratch"     # extract kits, old driver+hal, then cdrv.sys and rustdrv.sys
```

**O** That run exited 0 (2m41s with kits already extracted). The Rust step is
`build-rust.sh`, run in the container:

```sh
cd rust-driver
cargo rustc --release --target mipsel-nt-coff.json \
  -Zbuild-std=core -Zjson-target-spec -- --emit obj
# the object is under target/.../build/ntdrv/*/out/ntdrv-*.o
export WINEPATH=$(winepath -w $K/win32sdk35/MSTOOLS/BIN/I386)    # LIB32 runs LINK32 by name
wine LIB32.EXE -out:ntimports.lib -machine:mips -def:ntoskrnl.def
wine $K/win32sdk35/MSTOOLS/BIN/I386/LINK32.EXE -out:rustdrv.sys -machine:mips \
  -subsystem:native,4.00 -base:0x10000 -align:0x1000 -entry:DriverEntry \
  -version:4.00 -debug:none rustdrv.obj ntimports.lib
```

- **O** The crate is one `lib.rs` (58 lines): `DriverEntry` calls `DbgPrint` with a marker,
  calls `RtlWriteRegistryValue` on its own service key (`REG_SZ` "Marker"), calls
  `DbgPrint` again with the status, returns `STATUS_SUCCESS`. Both externs are declared by
  hand; the strings are `static [u16; N]` built by a `const fn`. The panic handler is an
  empty loop. `-Zbuild-std=core` compiles `core` and `compiler_builtins` for the target
  (23 s); only the driver's own object is linked.
- **O** The object has one COMDAT `.text` per function, `.rdata` for each string, and
  these relocations: `REFHI` followed by `PAIR` (symbol index 0) and `REFLO` for every
  address, `JMPADDR` for calls. `LINK32` 2.42 accepts COMDAT sections.
- **O** Result, both drivers: 7168 bytes, machine `0x166`, subsystem native 4.0, image
  base `0x10000`, entry RVA `0x1000`, sections `.text .rdata .idata .reloc`, imports
  `ntoskrnl.exe: DbgPrint, RtlWriteRegistryValue`, no exception directory. Linker 2.42
  headers as in the earlier spike (OS version 1.0, `VirtualSize` 0, file alignment
  `0x200`, `.reloc` raw size `0x1200`).
- **O** `check-image.py` disassembles the linked `.text` (`llvm-mc`, `mips3`) and shows the
  `lui`/`addiu` pairs and `jal`s landing on the right `.rdata` strings and on the linker's
  import thunks (`lui t0,1; lw t0,0x3034(t0); jr t0`).
- **O** The files loaded in NT (below) and the ones the final branch builds have identical
  section contents (compared with pefile); only the PE timestamp and checksum differ.

## 3. Import library: the DDK's `ntoskrnl.lib` does not work for two imports

- **O** Linking against the DDK `ntoskrnl.lib` (NT 3.51, NT 4.0 beta and NT 4.0 final
  DDKs all behave the same) succeeds and prints no warning, but the image's import
  address table has one slot per 16 bytes: `a0 30 00 00` then twelve zero bytes, then
  `b0 30 00 00` and twelve more. Both thunks are generated and both name entries exist
  (hint/name strings for `DbgPrint` and `RtlWriteRegistryValue`), but the slots are not
  adjacent. `pefile` and the kit's own `LINK.EXE -dump -imports` list only `DbgPrint`.
  Changing `-align` does not change the stride.
- **I** The loader reads an IAT as a null-terminated array, so the second import would
  not be resolved and the first call through it would jump to a bad address. Not
  tested in a guest; the image was never loaded.
- **O** Fix: write a `.def` that names the imports (`ntoskrnl.def`, no Microsoft content,
  just two names) and run it through `LIB32.EXE -def` to make the import library. With
  that library the IAT is contiguous (`40 30 00 00`, `4c 30 00 00`, then a null) and
  both imports appear. This is what the committed scripts do, and it removes the DDK `.lib`
  from the build. The library is named `ntimports.lib` so it does not shadow the DDK's
  `ntoskrnl.lib` in the shared `out/` directory.
- **I** The hints are 0, 1 (our order) instead of the real export ordinals; the loader
  treats the hint as a guess, so this should be harmless. The drivers loaded.
- **U** Why the DDK members are padded. The earlier spike linked one import, so it did
  not show.

## 4. Converter changes (`elf2coff.py`, the C route)

- **O** Before: one `.text`, global/undefined function symbols, `R_MIPS_26` only. Now:
  allocated ELF sections merge into `.text`, `.rdata`, `.data`, `.bss` (alignment kept;
  `.reginfo`, `.MIPS.abiflags`, `.pdr`, `.mdebug` dropped), and
  `R_MIPS_26`, `R_MIPS_32`, `R_MIPS_HI16`, `R_MIPS_LO16` are converted to `JMPADDR`,
  `REFWORD`, `REFHI`+`PAIR`, `REFLO`.
- **O** Each reference to a defined symbol gets a COFF static symbol at its final section
  offset, and the addend is cleared from the instruction or data word. HI16 is paired
  with the next LO16 on the same symbol (clang interleaves them) and the combined
  addend is `(hi << 16) + sext(lo)`. The PAIR record carries 0, as rustc's own output does.
- **I** Zeroing the addend and giving each target its own symbol avoids relying on how
  `LINK32` 2.42 reads a non-zero PAIR displacement. Not tested with a non-zero value.
- **O** Checked: the old `driver.c` and `hal.c` still build and link, and the C `DriverEntry`
  (`cdrv.c`: two string literals, a `u"..."` table, calls) produces an image whose
  disassembly resolves every address correctly (strings at `0x12000`, `0x1201a`, ...).
- **U** Not exercised by any test: `R_MIPS_32` (pointer in data, needs an initialised
  table of pointers), `.data`/`.bss` placement, a LO16 without a HI16, calls to local
  functions. They are written but unproven.
- **O** Still missing: `.pdata` and any other relocation type (`GPREL16`, `LITERAL`,
  `R_MIPS_PC16` are refused with an error).

## 5. The clang and lld routes (maintainer's lead on LLVM MIPS COFF)

- **O** rustc 1.101 nightly, LLVM 23.1.4: object format COFF, `Machine: 0x166`, relocations
  as above. `llvm-objdump` 19 (the container's) prints `file format coff-<unknown arch>`
  and cannot disassemble it; `llvm-readobj` shows `IMAGE_FILE_MACHINE_R4000`. A small
  Python decoder (not committed) read the relocations.
- **O** clang 19.1.7: `-target mipsel-pc-windows-msvc`, `mipsel-unknown-windows-gnu` and
  `mipsel-windows-coff` all produce `elf32-mips`. **U** whether clang 21 or newer would
  emit COFF; no newer clang was tried. **I** from the rustc result, the back end
  supports it and clang 19 is simply older than the merged work.
- **O** `rust-lld -flavor link` (LLD 23.1.4): `/machine:mips` is accepted
  (`/machine:r4000` is not). It does not link our driver:
  - with the DDK `ntoskrnl.lib`: a stack dump after `.debug$S` "unrecognized magic" warnings
    (crash site not read);
  - with the `LIB32`-made import library: `failed to parse archive ... characters in size
    field in archive member header are not all decimal numbers` (the old archive format);
  - with no import library: crash in `getFileLineCodeView` while reporting the undefined
    `DbgPrint`;
  - with a hand-built short-import archive (machine `0x166`, one member per symbol): crash
    in `lld::coff::ImportFile::parse()`.
  Debian's lld 19 rejects `/machine:mips` outright.
- **I** The `ImportFile::parse` crash suggests MIPS has no import-thunk code in lld's COFF
  back end; not diagnosed. The short-import header may also have been wrong. So
  `LINK32` under Wine stays in the route for now. A bug report with the reproducer is
  worth sending to LLVM; I did not.

## 6. How the file reached the guest, and what NT reported

Guest: `nt4-installed-desktop.qcow2` from the magnum trace (never written: a qcow2
overlay in scratch sits on top; its `.nvram` was copied). QEMU: the host's Debian
`qemu-system-mips64el` 11.1.2, no QEMU build or worktree made. Command, per boot:

```sh
qemu-system-mips64el -M magnum -m 128 -bios NTPROM.RAW -rtc base=1995-07-08T11:12:13,clock=vm \
  -global ds1225y.filename=$work/nt.nvram -hda nt.ovl.qcow2 -cdrom drv.iso \
  -nic user,model=dp83932 -display none -serial file:$work/com1.log -serial file:$work/com2.log \
  -qmp unix:$work/nt.qmp,server,nowait
```

- **O** Delivery: an ISO 9660 level-1 image (`genisoimage -iso-level 1`) holding
  `RUSTDRV.SYS`, `RUSTDRV.REG`, `CDRV.SYS`, `CDRV.REG`, attached as the CD (SCSI id 2). NT
  shows it as `E:` (the system partition `C:` is the 6 MB FAT one, `D:` holds `\WINNT`).
  QEMU `change scsi0-cd2 new.iso` swapped the medium while NT ran and NT saw the new
  volume at once.
- **O** Registration, from a `cmd.exe` opened with Start > Run:
  `copy e:\rustdrv.sys d:\winnt\system32\drivers`, then `regedit /s e:\rustdrv.reg`. The `.reg`
  (REGEDIT4, CRLF) creates `HKLM\SYSTEM\CurrentControlSet\Services\rustdrv` with `Type`=1
  (kernel driver), `Start`=3 (demand), `ErrorControl`=1; `ImagePath` is left to default.
  `sc.exe` was not looked for.
- **O** `net start rustdrv` right after the import: "The service name is invalid." (`NET
  HELPMSG 2185`). The service controller reads the database at boot. After an orderly
  shutdown (Start > Shut Down) and a cold start of QEMU (the PROM needs one; see the trace
  note), the same command works.
- **O** After the reboot:
  - `net start rustdrv`: "The rustdrv service was started successfully."
  - `regedit /e d:\out.reg HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Services\rustdrv`
    then `type d:\out.reg`:
    `"Type"=dword:00000001 "Start"=dword:00000003 "ErrorControl"=dword:00000001
    "Marker"="rust driver ran"` and an `Enum` subkey `"0"="Root\\LEGACY_RUSTDRV\\0000"`.
  - The same with `cdrv`: "The cdrv service was started successfully", `"Marker"="c driver ran"`.
  - A third boot (with the debug options below) ran both again: `net stop rustdrv` said
    "The rustdrv service is not started." (it is a fresh boot), `net start` of both
    succeeded.
- **O** No bug check, no error dialog, no event the guest showed. The images have linker 2.42
  headers (OS version 1.0, `VirtualSize` 0, no `.pdata`, no `PAGE`/`INIT`) and the loader
  took them. That removes the earlier spike's biggest unknown for a leaf driver.
- **I** `RtlWriteRegistryValue` returned success (the marker exists), which means the
  calls through the IAT thunks, the `lui`/`addiu` data references, and the REG_SZ buffer
  were all correct. The first `DbgPrint` ran before it; its output was not seen.
- **O** Capturing `DbgPrint`, tried and not achieved:
  - The ARC menu's "Run setup" > "Manage startup" > "Change a boot selection" lets
    `OSLOADOPTIONS` be set. I set `/DEBUG /DEBUGPORT=COM1 /BAUDRATE=19200` (it appears in the
    saved NVRAM). With QEMU's `-serial file:`, COM1 then received 3710 bytes at boot:
    kernel-debugger packets (leader `0000`, type 1 state change, 725 bytes each, repeated
    five times with `\WINNT\System32\ntoskrnl.exe` inside). That is the boot-time symbol
    report. After login, starting both drivers added **no** bytes.
  - **I** With nobody answering, the kernel declares the debugger absent after the
    timeouts, so later `DbgPrint` is dropped.
  - **O** A peer written in Python (`kdresp.py`, not committed) that acks every packet and
    replies to the state change with a `DbgKdContinueApi` packet (ids, sizes 16 and 64
    tried) made the guest stop at the first state change: the screen stays blue and
    the target sent one control packet, type 5 (resend, id 0), after my reply. So my reply
    format is wrong (**I**: the API number, the packet id sequence or the message size
    expected). I stopped there. A real KD client, or `kd.exe` from the DDK under a MIPS
    guest, or an NT 4 driver that writes to a file, would be the next step.
  - Doing it as `rustdrv` writing a registry value was the fallback the task named.

## 7. Remaining gaps

- **No `.pdata`.** The image has no exception directory. A function that is not a leaf,
  or any exception unwinding through driver code, needs function table entries (**I**,
  NT's MIPS unwinder uses them). Our `DriverEntry` ran as a non-leaf (it saves `ra`), but
  nothing raised an exception through it. `LINK32` 2.42 builds `.pdata` from COFF
  `.pdata` sections; neither rustc nor `elf2coff.py` emits them. Rust's `panic=abort`
  hides most of the need; SEH for MIPS does not.
- **Only one object, no runtime.** The driver links one crate's object. Anything that
  makes `core` need `memcpy`, `memset`, 64-bit division or `__atomic` helpers needs
  `compiler_builtins` in the link, or a staticlib / LTO-to-one-object step (**U**,
  not tried). `LINK32` reading rustc's `.a` archives is **U**.
- **HAL imports.** `hal.lib` is still rejected by linker 2.42 ("LIBRARY out of date").
  A `.def`-generated import library, as used here for `ntoskrnl.exe`, works for any DLL's
  names and could stand in for it (**I**, not tried against `hal.dll`).
- **A HAL image.** Everything here is a driver. A HAL must be named `hal.dll`, have an
  export table the kernel expects, and run before the kernel is up; the earlier spike
  built a HAL-shaped DLL but nothing loaded it (**U**).
- **Debug output.** `DbgPrint` is not captured (section 6).
- **Unload, IRPs, device objects.** Not tried: no `DriverUnload`, no device, no
  `IoCreateDevice`. DDK structures would have to be written by hand, with offsets taken
  from headers we may read, not committed. Whether `bindgen` over the DDK headers
  works for a MIPS target is **U**.
- **Untested converter paths** (section 4) and an unverified claim that a MIPS III build
  could break (section 1).
- **Reproducibility.** Images carry a link timestamp; byte-for-byte comparison needs it
  masked. The Rust image is only as pinned as the nightly (the container pins it).
- **Not yet a route to SGI hardware.** Everything ran on the stock Jazz PROM, which is what
  QEMU `magnum` boots. No SGI machine, no little-endian ARC firmware, no SGI HAL was
  involved.

## 8. How I drove the guest (for repeating it)

- **O** `ntctl.py` (from the trace spike) over QMP: `sendkey` for typing and
  `screendump` for screens. Boot to logon takes about 50 s under `-display none`.
- **O** Hazards seen: after each cold start the first screendump is black until a key is
  sent (the trace note's "stale display"); the logon dialog is pre-filled with the last
  user name and focuses the password field, so typing "Administrator" fills the
  password; sixteen backspaces then Enter logs in with the empty password. The "Invalid
  System Time" dialog follows logon and has to be dismissed. The Welcome tips window
  covers the command prompt until it is closed with Alt-Tab, Alt-F4.
- **O** QEMU printed `g364: invalid read at [0000000000102000]` once per boot; the guest
  was unaffected.
