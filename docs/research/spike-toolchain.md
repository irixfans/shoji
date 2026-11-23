# NT 4.0 MIPS kernel-mode toolchain spike

Question: how do we build Windows NT 4.0 for MIPS kernel-mode binaries (a HAL DLL
and a driver) today?

Tags: **O** observed in this spike (command run, output read), **I** inferred,
**U** not checked. Scripts are in [`toolchain-spike/`](toolchain-spike/) and
contain no Microsoft files. Kits and outputs lived in scratch and are released.

## Answer

- **O** No x86-hosted MIPS compiler exists in the software mirror. Every MIPS
  code generator found (`C1`, `C1XX`, `C2`, `CL`, `CFE`, `UGEN`, `UOPT`, `MSAS*`)
  is a MIPS R4000 PE. Path A as specified (cross compiler under Wine) is
  impossible.
- **O** One x86-hosted MIPS tool does exist: the Win32 SDK's `LINK32.EXE`
  (linker 2.42, i386) accepts `-MACHINE:mips`, links MIPS COFF objects against
  the DDK's MIPS import libraries and writes MIPS PE images. It runs under Wine.
- **O** Working route today: clang (mipsel ELF) -> `elf2coff.py` (our 70-line
  wrapper, makes a Microsoft MIPS COFF object) -> `LINK32.EXE` under Wine ->
  PE with machine `0x166`, subsystem native, ntoskrnl import, base relocations.
  Both a driver (`driver.sys`) and a HAL-shaped DLL (`hal.dll`, exports
  `HalInitSystem`, `HalSpikeVersion`) built and dump correctly.
- **I** This proves the image container and import/relocation path only. The
  images have not been loaded by NT, and the code did not come from a
  Microsoft compiler. A faithful build still needs the MIPS-hosted tools in a
  MIPS guest (path B).

## Tools and where they are

Mirror root: the kit mirror (`NT_KITS`). Host architecture is the PE
machine type of the executable (**O**, from `inventory.py`). Counts are PE files
in the extracted tree.

| Kit | Mirror path | Compiler / linker host | Notes |
|---|---|---|---|
| NT 3.1 DDK (Mar 1993, build 404.1) | `archive.org/download/3.10.404.1_DDK/ddk_404.zip` | none (no compiler) | 592 i386, 535 R4000, 6 R3000. `TOOLS/BIN` has MIPSKD only. Also `3.10.340.1_DDK/1992octddk.iso` (not unpacked). |
| NT 3.51 DDK | `archive.org/download/ntddk-351/NTDDK351.iso` | none | Alpha/i386/MIPS/PPC libs, headers. `nt351ddk.iso` in `msdn-platform-1995-disc3of3-final-release` not unpacked. |
| NT 4.0 beta DDK (MSDN Apr 1996 disc 4) | `archive.org/download/msdn-disc4-premium-release-0496-partno-91088/WINNTDDK.iso` | none | `DDK/BIN/{I386,MIPS,...}/FREE`: `BUILD`, `MIPSKD`, `REGINI`, `ML` (i386 MASM, i386 target). `DDK/INC` has `MAKEFILE.DEF`, `MIPSMK.INC`. Same content as `winnt4-beta-2-msdn-release-build-1314/winntddk-disc4.iso` (**I**, per mirror note, not compared). |
| NT 4.0 final DDK (Jan 1997) | `archive.org/download/94396011997WindowsNTDDKForWinNT4.0WorkstationUS.iso.7z/...iso.7z` | none | Same shape; `ddk/bin/mips/free` has `MIPSKD` only. |
| VC++ 2.0 for MIPS (2.0.0.4243) | `winworldpc.com/download/vc-2.0-mips/*.7z` (nested `msvc20-mips.iso`) | **MIPS R4000 only** | 135 R4000 PEs, 1 i386. `MSVC20/BIN`: `CL C1 C1XX LINK LIB RC MC CVTRES NMAKE DUMPBIN`. |
| VC++ 4.0 RISC Edition for MIPS | `winworldpc.com/download/vc-4.0-risc-mips/*.7z`; `archive.org/download/VisualCRISC4.0RISC/VisualC++4.0MIPS.iso` | **MIPS R4000 only** | 251 R4000 PEs, 2 i386 (not compilers), 1 compressed. `MSDEV/BIN`: `CL C1 C1XX C2 LINK LIB MIDL RC MC DUMPBIN NMAKE`. Both copies unpack to the same counts. 4.0a (`winworldpc.com/download/vc-4.0a-risc-mips`) not unpacked. |
| Win32 SDK, NT 3.5 | `ftp.zx.net.nz/Media/Microsoft/WIN32_SDK.iso` | i386 **linker**; MIPS compilers | `MSTOOLS/BIN/I386`: `LINK32 LIB32` (2.42), `CL386 C13232 C1XX3232 C23232 MASM386` (i386 target only, `CL386 -?` lists no MIPS option). `MSTOOLS/BIN/MIPS`: `CL CC CFE CPP UGEN UOPT AS0 AS1 MSAS0 MSAS1 MCL MSU* MIP2COFF LINK32 LIB32`, all R4000. 1767 SZDD-compressed files not expanded. |
| Win32 SDK, NT 4.0 beta | `archive.org/download/winnt4-beta-2-msdn-release-build-1314/win32sdk-disc3.iso` | none | Only `MC`, `RC`, `MIPSKD`, `CAP`. No compiler or linker. |
| `MSDK.iso` (MSDN development platform, license 9/2/94) | `ftp.zx.net.nz/Media/Microsoft/MSDK.iso` | MIPS R4000 / Alpha only | `CONTENT/WIN32SDK/MSTOOLS/BIN`: MIPS `CC CPP UGEN UOPT`; Alpha `C1 C1XX C2 CL LINK`. Version not confirmed. |
| `MSVCNT.iso` (VC++ for NT, i386) | `ftp.zx.net.nz/Media/Microsoft/MSVCNT.iso` | i386 only | `LINK.EXE 1.00` with `-dump`; no MIPS code generation. Its dumper reads MIPS PE. |
| NT 4.0 Workstation build 1381 | `ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso` | n/a | `MIPS/HALFXS.DLL` extracted as a reference image. |
| NT 3.5 MIPS, preinstalled for QEMU | `archive.org/download/WindowsNT3.5MIPSQEMU/Windows NT 3.5 MIPS.zip` | n/a | Contains `mipsel_bios.bin` (262144 bytes, sha256 `93e41c72f77dcb7271e60c124d793e70800b6536cd8e1adf6d41372ed60e0e30`), `nt3.5.img` (500 MB), `nvram`, a Windows `qemu-system-mips64el`, `Start.bat`. Not booted. |

Compiler-bearing media with an i386 host and a MIPS target: **none** (**O**, by
machine type across 10 kits, and by `CL386 -?`, `C13232`/`LINK32` string checks).
Caveat: the SZDD-compressed files (142 in the DDKs, 1767 in the NT 3.5 SDK)
were counted, not expanded; none under `BIN` has a compiler name (**O** by
name). The NT 4.0 final DDK ships no compiler, matching the sibling
requirements study.

## Path A: what ran

Container: `localhost/nt-mips-spike` from
[`Containerfile`](toolchain-spike/Containerfile) (Debian stable, wine 10.0 with
wine32, p7zip, pefile, clang/llvm 19, binutils-multiarch). Built with
`tools/container-engine build --memory 8g`. Every run uses `--memory 8g`.
Reproduce end to end with
`toolchain-spike/run-all.sh "$(tools/launcher scratch new nt-mips-toolchain-spike)"`
(**O**: a second run in a fresh scratch dir, extraction included, gave the same
results; image checksums differ because the linker stamps a time).

Steps and findings:

1. **O** `LINK32.EXE` runs under Wine
   (`Microsoft(R) Windows NT Linker Version 2.42`). `LIB32.EXE` runs when the
   kit directory is on the Wine path.
2. **O** DDK headers parse with clang for a MIPS target. The kit trees are
   upper case, so `mkinc.sh` makes lower-case symlink farms of the DDK `INC` and
   the VC++ 4.0 `INCLUDE` (for `excpt.h`, `string.h`...). Needed defines:
   `-D_MIPS_=1 -D_M_MRX000=4000 -D__unaligned=` and renames of the five
   `_Interlocked*` names that clash with clang builtins. `ntddk.h` then
   compiles `DriverEntry` with no errors.
3. **O** clang cannot emit MIPS COFF. `-target mipsel-pc-windows-msvc` and
   `mipsel-unknown-windows-gnu` both write `elf32-mips`. So clang emits ELF
   (`-mcpu=mips3 -fno-pic -mno-abicalls -G0 -O2`) and
   [`elf2coff.py`](toolchain-spike/elf2coff.py) repackages `.text`, the global
   symbols and `R_MIPS_26` calls (to `IMAGE_REL_MIPS_JMPADDR`) as a Microsoft
   MIPS COFF object. Scope is deliberately tiny: one `.text`, no data, no
   `HI16/LO16`.
4. **O** Link, with the DDK's switches for `TARGETTYPE=DRIVER` and `HAL` (from
   `MAKEFILE.DEF`):
   ```
   LINK32 -out:driver.sys -machine:mips -subsystem:native,4.00 -base:0x10000 -align:0x1000 \
          -entry:DriverEntry -version:4.00 -debug:none driver.obj ntoskrnl.lib
   LIB32  -out:hal.lib -machine:mips -def:hal.def hal.obj          # makes hal.exp
   LINK32 -out:hal.dll -machine:mips -subsystem:native,4.00 -base:0x80010000 -align:0x1000 -dll \
          -entry:HalInitSystem -version:4.00 -debug:none hal.exp hal.obj ntoskrnl.lib
   ```
   `LIB` is set to the DDK `LIB\MIPS\FREE` directory as a Windows path
   (`Z:\w\kits\ddk40b2\DDK\LIB\MIPS\FREE`); `-libpath` and `/`-style file names
   do not work (`/` is a switch character; the script runs from `out/`).
   Linker 2.42 lacks `-driver`, `-osversion`, `-merge` and `-miscrdata`
   (`error 126: Unknown switch`), and `-export:` is ignored without a `.exp`.
5. **O** `hal.lib` from the NT 4.0 beta and final DDKs is rejected:
   `hal.lib() : error 124: LIBRARY out of date` (library format newer than 2.42).
   `ntoskrnl.lib` from the NT 3.51 DDK, the NT 4.0 beta DDK and (by the same
   error ordering, **I**) the final DDK is accepted. The NT 3.51 `hal.lib` is
   accepted but supplied nothing for this driver (`warning 505: No modules
   extracted`), so drivers that import HAL functions are untested.
   The NT 3.1 DDK `ntoskrnl.lib` is not usable either (`warning 505: No modules
   extracted`, then `warning 516: KeQueryTimeIncrement is undefined`; older
   library format, **I**).
6. `-align:0x20` (what the DDK makefile uses) was dropped: with 2.42 the file
   alignment stays `0x200`, which is invalid for sub-page section alignment
   (**I**, PE rule). The default `0x10000` also builds; `0x1000` was used.

## Validation (observed)

`peinfo.py` (pefile) and the kit's own `LINK.EXE -dump -headers -imports`
(VC++ for NT, i386, under Wine). Output for `driver.sys` (6144 bytes):

```
machine        0x0166 (IMAGE_FILE_MACHINE_R4000)
characteristics 0x818e
opt magic      0x10b  linker 2.42
subsystem      1 (IMAGE_SUBSYSTEM_NATIVE) ver 4.0
os/image ver   1.0 / 4.0
image base     0x10000  entry RVA 0x1000  size 0x5000
align          section 0x1000 file 0x200
sections:  .text 0x1000  .idata 0x2000  .reloc 0x3000
imports:   ntoskrnl.exe: KeQueryTimeIncrement
base relocs    5 entries in 1 blocks, types {5: 1, 4: 1, 2: 2, 0: 1}
exception dir  RVA 0x0 size 0x0
```

The dumper agrees: `166 machine (r4000)`, `1 subsystem (Native)`,
`Import Directory 2000 [b0]`, `Base Relocation Directory 3000 [14]`,
`KeQueryTimeIncrement` under `ntoskrnl.exe`.

`hal.dll` (7168 bytes): same machine and subsystem, base `0x80010000`, entry
RVA `0x1000`, sections `.text .edata .idata .reloc`, exports
`1 HalInitSystem RVA 0x1000`, `2 HalSpikeVersion RVA 0x1020`, import of
`KeQueryTimeIncrement`, base reloc types `{5,4,3,2,0}`.

`.text` disassembled with `llvm-mc -triple=mipsel -mcpu=mips3`: `DriverEntry`
(`addiu sp,-24; sw ra; jal 0x11020; nop; addiu v0,zero,0; lw ra; jr ra; addiu sp,24`)
followed by a linker-made import thunk at RVA `0x1020`
(`lui t0,1; lw t0,8288(t0); jr t0`), whose load address `0x12060` is the IAT slot
in `.idata`. So the relocation and import thunk generation are real MIPS.

Comparison with shipped images (**O**, `peinfo.py`): NT 3.1 DDK `HAL.DLL`
(linker 2.29): characteristics `0xa18a`, sections `.text .bss .rdata .edata
.data .pdata .idata .rsrc .reloc`, align `0x1000`/`0x200`. NT 4.0
`HALFXS.DLL` (linker 3.10): characteristics `0x2302`, file align `0x20`, also
`PAGE` and `INIT` sections, `.pdata`, OS version 4.0.

## Path B: running the MIPS-hosted tools

Needed for output from a Microsoft compiler, and for NT 4 linker 3.10 features
(`-driver`, `-merge:.xdata=.rdata`, `-miscrdata`, `-osversion`) and a
newer-format `hal.lib` (**I**).

- A MIPS guest of NT 3.51 or later runs VC++ 2.0 MIPS (**I**, 1995 product for
  NT 3.5x) and VC++ 4.0 RISC (**I**, for NT 3.51/4.0). QEMU system emulation
  (`qemu-system-mips64el -M magnum`) is the only way to execute them; nothing
  in this spike executes a MIPS PE on x86 (Wine cannot: `CL.EXE` from the MIPS
  directory gives `Application could not be started`, **O**). No user-mode
  MIPS-PE-to-x86 translator was found (**U**, not searched beyond the mirror).
- Firmware: the mirror holds a Jazz-class image, `mipsel_bios.bin`, only inside
  the NT 3.5 preinstalled zip (**O**, size and hash above; provenance **U**).
  `Start.bat` (**O**): `qemu-system-mips64el -hda nt3.5.img -M magnum -nic
  user,model=dp83932 -m 128 -global ds1225y.filename=nvram -global
  ds1225y.size=8200`. I did not boot it, and did not install NT: the sibling
  trace spike is installing NT 4.0 on magnum and keeps that disk.
- When that disk exists, the in-guest build is: attach an ISO of the DDK
  (`INC`, `LIB\MIPS\FREE`, `BIN\MIPS\FREE\BUILD.EXE`, `SRC`) and the VC++ 4.0
  `MSDEV` tree, run `BUILD` or `NMAKE` with the DDK `MAKEFILE.DEF`, and copy the
  result out through a disk image (**I**). `BUILD.EXE` is in the MIPS `FREE`
  directory (**O**, listed, not run).
- A QEMU mips64el build (`tools/launcher build qemu`) was not needed or run.

## Modern toolchains (observed)

- clang 19 / llvm: MIPS backend present, no MIPS COFF writer. A Windows triple
  silently yields ELF. `lld-link /machine:mips` -> `unknown /machine argument:
  mips`. `llvm-readobj` reads our COFF object's header (`R4000 (0x166)`) as
  `Arch: unknown` and rejects the linked `.sys` (`RVA 0x1200 for import table
  not found`; old 64K-era section layout).
- binutils 2.44 (`binutils-multiarch`): PE targets are aarch64, i386, x86-64,
  loongarch64, riscv64. No MIPS PE (`MIPS PE targets: 0`); MIPS is ELF and
  ECOFF only.
- So a modern route needs our own COFF back end. `elf2coff.py` is that, minimal.

## Still missing

- **Real compiler output.** No Microsoft MIPS compiler has run. clang's o32
  code is probably call-compatible for leaf and simple functions (**I**), but
  nothing proves the NT MIPS conventions (argument spill, `gp`, frame layout).
- **`.pdata`.** The images have no exception directory (`size 0x0`); shipped
  images have `.pdata`, and the NT unwinder needs function entries for non-leaf
  code (**I**). `elf2coff.py` also has no data sections, no `HI16/LO16`
  relocations and no `.pdata` generation, so any real HAL needs more of it.
- **Linker 3.x output.** Ours has linker 2.42, OS version 1.0, characteristics
  with the byte-reversed bits `0x8080`, section `VirtualSize` 0, a 4 KiB file
  alignment gap, no `PAGE`/`INIT` sections. Whether the NT 4.0 MIPS loader
  accepts these is unknown (**U**). Test: boot NT 4.0 MIPS on magnum and load
  `driver.sys` as a boot-start driver, or run the sibling trace tool's loader
  path.
- **HAL imports.** `hal.lib` from the NT 4.0 DDK cannot be read by 2.42.
  Drivers that call HAL routines need either the NT 3.51 `hal.lib` (accepted,
  not exercised) or a linker 3.x.
- **Firmware and boot.** NT 4.0 MIPS loads `OSLOADER` (ECOFF, per the sibling
  study) through ARC firmware. This spike builds no ARC firmware and has no
  PE-to-ROM step; a HAL is a normal `hal.dll` on disk, so none is needed for it
  (**I**). A different machine (anything but magnum) needs its own ARC firmware.
- **No Microsoft-compiled reference** for the same source, so a byte-level
  comparison against genuine compiler output is not possible yet.
