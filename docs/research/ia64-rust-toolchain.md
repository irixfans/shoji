# Rust for IA-64 Windows and EFI

Question: the owner wants the SN2 port's HAL, EFI driver and drivers in Rust rather than C
([the SN2 design](../designs/sintwo-nt-platform.md)). rustc and LLVM have no IA-64 target. Is
there a route from Rust source to an IA-64 EFI image and an IA-64 Windows kernel-mode PE, and
does it work? Second question: which IA-64 Windows releases exist, what they need from the
firmware, and how well each suits SGI's SN2 PROM.

Tags: **O** observed here (command run, output read), **I** inferred, **U** not checked.
Checked on 2026-11-27 and 28. No Microsoft file is committed; the kits and media are read from
the software mirror at build time, as for every other kit.

## Answer

- **O** Rust runs as IA-64 code at SGI's EFI shell. A `no_std` crate built by rustc nightly
  2026-11-26 through rustc_codegen_gcc and a libgccjit built for `ia64-linux-gnu`, linked with
  gnu-efi's IA-64 start-up files and converted by `objcopy -O efi-app-ia64`, printed
  `hello from Rust on IA-64` at SGI's EFI shell (snprom 10.54, SAL 5.04) on QEMU `altix350`,
  and returned to the shell ([boot log](../notebooks/sintwo/efi-hello-20261128.boot.txt),
  [screenshot](../notebooks/sintwo/efi-hello-20261128.png)).
- **O** The same route makes an IA-64 Windows kernel-mode PE. The crate's ELF object goes
  through a new converter, [`elf2coff-ia64.py`](../../tools/toolchain/elf2coff-ia64.py), and
  the WDK 7.1's own IA-64 `LINK.EXE` (9.00.30729) links it under Wine against the WDK's IA-64
  `ntoskrnl.lib`. The result is machine `0x200`, subsystem native 5.02, imports `DbgPrint`
  from `ntoskrnl.exe`, and its entry point is a function descriptor whose code and gp are
  right (checked by disassembly below). It has not been loaded by Windows: nothing on SN2
  runs Windows yet.
- **O** The WDK 7.1's x86-hosted IA-64 compiler and linker (the Visual C++ 2008 generation) run under the
  Wine the toolchain image already has. A C `DriverEntry` compiled and linked by them gives
  the same image shape. That settles the design's P0 toolchain question for C as well.
- **Recommended route:** rustc with rustc_codegen_gcc on a libgccjit for IA-64, GNU binutils
  for EFI images, and `elf2coff-ia64.py` plus Microsoft's IA-64 linker for Windows images.
  It works today with three stated gaps (unwind data, the high floating-point registers and
  inline assembly; see [Gaps](#gaps-and-the-work-to-close-them)), each a bounded piece of work.
  rustc carries our two-patch `ia64` architecture (see [rustc's ia64 architecture](#rustcs-ia64-architecture)).
- **O** GCC's IA-64 port is alive on GCC master as of 2026-11-28: only `ia64*-*-hpux*`,
  `*vms*` and `*-elf*` are listed obsolete in `config.gcc`, and `ia64-linux-gnu` builds. Its
  future past GCC 16 is not assured (see [GCC's IA-64 port](#gccs-ia-64-port)), so the image
  pins one commit.
- **O** Every IA-64 Windows release worth running is already in the software mirror, from
  archive.org, and so are the WDK 7.1 and the Server 2003 SP1 DDK with their IA-64 parts.
  Nothing was fetched for this study. Server 2003 SP1 Enterprise, slipstreamed with SP2, stays
  the first target ([ranking](#which-ia-64-windows-to-run)).
- **O** The IA-64 Server 2003 and XP media ship **one** HAL (`hal.dll`, as `acpipic_up` and
  `acpipic_mp`) and an in-box **`ql12160.sys`**, the QLogic ISP12160 driver the Altix 350's
  IO9 needs. The design's risk 2 (no in-box SCSI driver) does not arise; whether that driver
  works behind the PIC is still open.

## Routes from Rust to IA-64

| Route | State on 2026-11-27 | Gives | Verdict |
|---|---|---|---|
| rustc + rustc_codegen_gcc + libgccjit for ia64 | **O** spiked end to end, below | ELF objects; EFI through `objcopy`, Windows PE through the converter and Microsoft's linker | **recommended** |
| A restored LLVM IA-64 backend under rustc | **O** `linux-ia64/llvm-project`, branch `ia64-restoration`, last pushed 2026-10-16, with LLVM 22 and 23 backport branches; `llvm/lib/Target/IA64` has instruction selection, bundling and an asm printer. **U** whether it writes objects or passes real code | rustc's normal backend, if rustc is built against that LLVM | watch; a rustc built on a forked LLVM is a much larger toolchain to carry than a backend plugin |
| mrustc to C, then Microsoft's IA-64 `cl` | **O** mrustc's README: fully bootstraps rustc 1.90, tested hosts x86-64 Linux and Windows, C as its only backend, custom target specs. **O** Microsoft's IA-64 `cl` runs under Wine | real PE/COFF from Microsoft's tools | not chosen: that `cl` is a C89 compiler with Microsoft extensions (**I**, from its generation), mrustc emits C11 for GCC or MSVC 2015 and later (**I**: will not compile without a translation layer), libcore must be built by mrustc, and the language stays at 1.90 |
| rustc_codegen_clr in C mode | **O** README: C output exists, tested on x86-64 Linux only | C, as mrustc | not chosen, same C problem and less mature |
| gccrs (Rust front end in GCC) | **O** LWN, September 2026: still cannot compile the Linux kernel; core support improving | native GCC Rust, so IA-64 for free once usable | not usable yet |
| LLVM's old IA-64 backend | **O** removed in LLVM 2.6 (2009): "not actively supported and had bitrotted"; the SourceForge `llvm-ia64` branch is dormant | nothing current | dead |
| Cranelift | **I** no IA-64 backend (x86-64, AArch64, RISC-V 64, s390x) | nothing | no |

## GCC's IA-64 port

- **O** GCC 14 release notes: the `ia64*-*-` ports were "declared obsolete in GCC 14" and
  "the next release of GCC will have their sources permanently removed".
- **O** René Rebe volunteered as maintainer (gcc mailing list, March 2024) and in June 2024
  posted "Remove ia64*-*-linux from the list of obsolete targets"; GCC 15's and GCC 16's
  release notes say nothing about IA-64, and GCC 16.1 shipped in April 2026.
- **O** Removal was raised again for GCC 16 in August 2025 (Phoronix) and argued in December
  2025 ("Deprecating IA64 and selective scheduling", gcc list). GCC master `61839fa800c`
  (2026-11-28) keeps `ia64*-*-linux*` live; `releases/gcc-16` and `rust-lang/gcc` master have
  `gcc/config/ia64`.
- **O** binutils 2.47 has the IA-64 assembler, linker and the `pei-ia64` (EFI) BFD target;
  binutils master still carries `tc-ia64.c`.
- **I** If GCC drops the port, the pinned `rust-lang/gcc` commit keeps working; moving the
  backend forward would then mean carrying the port ourselves.

## The spike

Built in the IA-64 image (`tools/build ia64-image`, [Containerfile.ia64](../../tools/toolchain/Containerfile.ia64),
[install-ia64.sh](../../tools/toolchain/install-ia64.sh)), on the toolchain image so Wine is there:

| Part | Version | Source |
|---|---|---|
| binutils for `ia64-linux-gnu` | 2.47 | ftp.gnu.org, sha256 pinned |
| GCC (C and libgccjit) for `ia64-linux-gnu`, no libc | `rust-lang/gcc` `d6dc5f647d39` (GCC 17.0.0 master plus the libgccjit additions), the commit rustc_codegen_gcc's `libgccjit.version` names | GitHub archive, sha256 pinned |
| rustc_codegen_gcc | the copy in that source tree (`compiler/rustc_codegen_gcc`), feature `master` | the tarball above |
| rustc | `nightly-2026-11-26` (rustc 1.102.0-nightly `6c709eb42`) built from its source tarball with [two patches](../../tools/toolchain/ia64/rustc-patches), LLVM for x86-64 only | static.rust-lang.org, sha256 pinned |
| cargo and `-Zbuild-std` source | the same nightly's, from rustup | rustup |
| EFI start-up | gnu-efi 4.0.4 `crt0-efi-ia64.S`, `reloc_ia64.S`, `elf_ia64_efi.lds` (BSD licence, HP 1999) | GitHub archive, sha256 pinned |
| Windows linker and libraries | WDK 7.1.0 (7600.16385.1): `buildtools_x86fre_cab001.cab`'s IA-64 cross tools, `wnetlibs_ia64fre_cab001.cab`'s `ntoskrnl.lib` and `hal.lib` | software mirror, `extract.sh` kit `wdk71ia64` |

- **O** The GCC build (binutils, then `all-gcc` with C and jit) took 17 minutes at `-j96` by hand, and the whole image about 30 minutes at the script's `-j24`;
  the backend 32 seconds; `core`, `compiler_builtins` and the crate 24 seconds.
- **O** Stock rustc has no `ia64` architecture. With `"arch": "ia64"` in a target spec it panics
  computing any `extern "C"` call ("no lowering implemented"), and `core` and `compiler_builtins`
  have such calls. The first spike therefore named `mips64` (n64) as a stand-in architecture for `cfg`
  and the C ABI classifier, and `ia64-unknown-linux-gnu` as the backend's target, so the code was
  IA-64; a `powerpc64` stand-in failed because the backend has no PowerPC `f128` type. The spec
  ([ia64-gcc.json](../../tools/toolchain/ia64/ia64-gcc.json)) now says `"arch": "ia64"` and the image's
  rustc carries the patches in [rustc's ia64 architecture](#rustcs-ia64-architecture).
- **O** `tools/build ia64-efi` builds `hello.efi` (18,988 bytes, PE32+, machine `0x200`,
  subsystem 10, entry RVA at the gnu-efi `_start_plabel` descriptor) and `hello.img`, a
  64 MiB disk with one FAT16 partition. SGI's EFI mapped the partition but did not mount a
  FAT32 volume of 32 MiB (`fs0:` gave "No mapping"); FAT16 mounts.
- **O** Booted with `tools/launcher run linux --machine altix350 --cpus 1 --disk hello.img
  --boot-command 'fs0:' --boot-command 'hello.efi'` on QEMU `sgi-origami` `3681df864e5`.
  The shell mapped `fs0 : Acpi(PNP0A03,1)/Pci(3|0)/Scsi(Pun1,Lun0)/HD(Part1,Sig00000000)`,
  ran the image and printed the line.
- **O** `tools/build ia64-drv` builds `hello.sys`: `ld -r --gc-sections -e DriverEntry`
  over the staticlib, `elf2coff-ia64.py`, then `LINK /machine:ia64 /driver
  /subsystem:native,5.02 /entry:DriverEntry`. The linker added its import thunk; GNU
  `objdump` on the PE shows `movl r35=0xffffffffffdfe000` plus `gp` (`0x216000`) reaching the
  string at `0x14000`, and `br.call` to the thunk, which loads the IAT slot at `gp-0x200000`
  and branches through the imported descriptor.

### What the converter maps

Microsoft's IA-64 objects name a function's code `.Name` and its descriptor `Name`, a 16-byte
record `{code, _gp}` that the compiler emits; calls go `PCREL21B` to `.Name`, and the linker
supplies a thunk for imports (**O**, read from `LINK /dump` of a `cl` object). Both formats
encode an instruction relocation's slot in the low bits of the bundle offset (**O**). So the
mapping is direct:

| ELF (`R_IA64_`) | COFF (`IMAGE_REL_IA64_`) |
|---|---|
| `PCREL21B`, `PCREL21M`, `PCREL21F` | same, to `.Name` for an external function |
| `GPREL22`, `GPREL64I`, `GPREL32LSB` | `GPREL22`, `IMMGPREL64`, `GPREL32` |
| `LTOFF22`, `LTOFF22X` (with `LDXMOV` dropped) | `LTOFF22` |
| `DIR64LSB`, `DIR32LSB`, `IMM64`, `IMM22`, `IMM14` | `DIR64`, `DIR32`, `IMM64`, `IMM22`, `IMM14` |
| `FPTR64LSB`, `LTOFF_FPTR22` | `DIR64`, `LTOFF22` to a descriptor the converter emits |

Any other type stops the conversion with its number. COFF type numbers are from the public
`winnt.h`.

## rustc's ia64 architecture

Three patches in [`tools/toolchain/ia64/rustc-patches`](../../tools/toolchain/ia64/rustc-patches),
applied to the nightly's source tarball by [`install-ia64-rustc.sh`](../../tools/toolchain/install-ia64-rustc.sh)
when the image is built. They are not a rustc fork.

1. **`Arch::Ia64`.** The architecture name (`"ia64"` in a target spec, `cfg(target_arch = "ia64")`) and
   every place the compiler matches exhaustively on architectures: the symbol, the target-feature
   tables (none), inline assembly (none, so `asm!` is rejected), the object-file architecture (none:
   the `object` crate rustc pins has no IA-64, so rustc cannot write IA-64 objects itself, which
   rustc_codegen_gcc does not ask it to), the LLVM `va_arg` lowering (a `bug!`, as there is no LLVM
   backend), `miri`'s allocator alignment and rustdoc's name. `extern "C"` variadic definitions are
   the unstable `c_variadic_experimental_arch` set, as for other untested architectures.
2. **The C calling convention** ([`callconv/ia64.rs`](../../tools/toolchain/ia64/rustc-patches/0002-callconv-add-the-ia64-classifier.patch)).
   rustc_codegen_gcc gives GCC the cast type and GCC assigns registers, so the classifier only
   chooses a type GCC treats like the C aggregate. It follows GCC's backend, `gcc/config/ia64/ia64.cc` at
   the commit the image builds (`d6dc5f647d39`): `hfa_element_mode`, `ia64_function_arg_1`,
   `ia64_function_arg_offset`, `ia64_return_in_memory`, `ia64_function_value` and `PROMOTE_MODE` in `ia64.h`.
   - Integers narrower than 32 bits are extended to 32.
   - A homogeneous aggregate of `f32` or `f64` (an HFA; 128-bit floats are not members) is passed as
     that many floating-point values, so GCC puts it in `f8` upward; one of more than 8 members is
     returned through a hidden pointer, as GCC does.
   - Any other aggregate is passed as whole 64-bit integers, or 128-bit ones when its alignment is above 8
     bytes, which starts it on an even argument slot; GCC's own rule is the same.
   - A non-HFA aggregate of more than 32 bytes is returned through a hidden pointer (`r8`); up to 32 bytes come back in `r8` to `r11`.
   - The ABI document (Intel's Itanium Software Conventions and Runtime Architecture Guide) was looked for in the
     Library on 2026-11-28 and not found (the search was partial: one of its three backends failed,
     and the other two returned unrelated hits), so GCC's backend is the cited source.
3. **rustc_codegen_gcc keeps a call's variadic arguments out of the callee type.** The backend made the
   function-pointer type of a variadic call from every argument, so GCC saw them all as named. On IA-64 a
   named `f64` goes in a floating-point register and an unnamed one in an integer slot, and a C callee read
   garbage (observed: a floating-point fault in `c_va_sum`'s `fcvt` on QEMU `altix350`). This is the one
   change outside `rustc_target`, and an upstream candidate on its own.

What is not covered: a variadic *definition* in Rust (unstable, untested here), `repr(simd)` vectors,
`f128` and `i128` aggregates other than the 16-byte-aligned ones in the test, and `repr(packed)`.

The compiler is built with LLVM for x86-64 only. Bootstrap can build a rustc without LLVM, but then
cargo's host builds (build scripts, including `compiler_builtins`') need a backend, so a host libgccjit
would be a second GCC build, and the backend's own dependencies would have to compile with it.
Measured on 2026-11-28 in a container on the 224-thread host, at `-j48`: LLVM (X86 only) 9 minutes,
the stage-1 compiler and the backend 17 minutes in all; the source and the build output take about
10 GB. The image build as a whole took about 1.5 hours, an hour of it unpacking the source tarball
on a busy disk.

**The ABI test** is [`hello-abi`](../../tools/toolchain/ia64/hello-abi) (`tools/build ia64-abi`): an EFI
application in Rust and C compiled by GCC. 22 aggregate types (sizes 1 to 40 bytes, 16-aligned ones,
`f32` and `f64` HFAs of 1 to 9 members, mixed int and float) each get a constructor, a by-value sum, a
function with scalars around two by-value aggregates, and one with more arguments than the eight register
slots. Rust calls the C versions and C calls the Rust ones, 176 checks, plus a variadic C function called
from Rust with `i64`, `f64` and `i32` arguments. **O** On QEMU `altix350` (SGI snprom 10.54) it printed
`ia64 abi: 177 checks, 0 failed`. As a control, the same test built the old way (stock nightly, `mips64`
stand-in spec, the unpatched backend) crashed at the EFI shell with a floating-point fault, both with
and without the variadic call, so the test can fail; its failures show as that crash, not as a list. A
build with two deliberately wrong checks printed `failed check 91failed check 92ia64 abi: 179 checks, 2
failed`.

SGI's EFI console on QEMU lost output: nothing written before a crash appeared (the control crashed that
way, with only the PROM's POD prompt), and in runs that returned, the type names the test printed first
never appeared, line ends after a number were dropped, and a line written in one piece was cut at its
23rd character. The test prints its result in the pieces and the order that came out whole, so the
failed checks run together. Whether that is the PROM or the QEMU model was not examined.

## Gaps and the work to close them

1. **Struct passing across the C boundary.** Closed by the patches above and checked by the ABI test.
   It is the C ABI as GCC's IA-64 backend defines it; Microsoft's IA-64 compiler's rules for the same
   types are **U** (the WDK 7.1 `cl` is only used for the C `DriverEntry` spike).
2. **Unwind data.** The converter drops `.IA_64.unwind`; the images have no `.pdata`. Windows
   needs it to unwind through our frames (exceptions, `KeBugCheck` stack walks). Both formats
   use the Intel unwind descriptors, so converting the table is bounded work; **U** whether
   Microsoft's `.xdata` header matches GCC's.
3. **High floating-point registers.** EFI code should be built with `-mfixed-range=f32-f127`
   (gnu-efi does), and the Windows kernel's rules for f32 to f127 in drivers are **U**. The
   backend passes no free-form GCC options; plumbing one target feature through is a small
   patch to rustc_codegen_gcc.
4. **Inline assembly.** The `ia64` architecture has no register classes, so `asm!` is rejected. PAL and SAL calls, `cr.*` access and `rfi` go in `.S` files assembled by GNU `as`
   and converted with the same tool; `global_asm!` text passes through to the assembler.
5. **EFI driver images.** `sintwo.efi` is a boot-service driver: **O** the same `hello.so`
   through `objcopy -O efi-bsdrv-ia64` gives machine `0x200`, subsystem 11. A driver also needs
   its own entry that installs protocols or tables and stays resident; not yet written.

## Which IA-64 Windows to run

SGI's SN2 PROM gives EFI 1.10, SAL 3.2, ACPI 2.0 tables with MADT, SRAT, SLIT and FADT and no
DSDT, no I/O SAPIC, and a Madison (Itanium 2) processor on QEMU (the design's section 3). The
files below were listed from each held image (**O**); boot loader and HAL facts come from
`txtsetup.sif`.

| Release | Build | Loader | HAL and kernel | Held (archive.org item) | Fit for SN2 |
|---|---|---|---|---|---|
| Windows Server 2003 Enterprise with SP1, then SP2 | 5.2.3790.1830, SP2 3959 | `setupldr.efi` on the CD, `ia64ldr.efi` installed | one `hal.dll` (`acpipic_up`, `acpipic_mp`); `ntkrnlmp.exe` installed as `ntoskrnl.exe` | `en_windows_server_2003_with_sp1_enterprise_ia64_dvd`; SP2 CD in `windows-server-2003-service-pack-2`; Datacenter SP1 in `en_windows_server_2003_datacenter_wsp1_ia64_dvd_vl_x13-33839` | **1st.** Owner's choice; newest 5.x kernel; in-box `ql12160.sys`, `vga.sys`. Its `setupldr.efi` checks the PAL version, rejects pre-B3 Itanium steppings and has "Your system's firmware version is less than %d" (**O**, strings); what it reads for that is **U** and P2 shows it |
| Windows Server 2003 Enterprise RTM | 5.2.3790.0 | as above | as above | `microsoft-windows-server-2003-enterprise-edition-for-itanium-based-systems-retai`; evaluation `windowsserver2003ent_ia64_x0945915` | **2nd**: the fallback if SP1's loader refuses SGI's firmware revision |
| Windows XP 64-Bit Edition Version 2003 | 5.2.3790.0 | as above | as above | `windows-xp-64-bit-edition-version-2003-itanium` | **3rd**: the workstation for the Prism, same kernel generation as Server 2003 RTM |
| Windows Server 2008, 2008 R2 (RTM and SP1/SP2) | 6.0.6001, 6.0.6002, 6.1.7600, 6.1.7601 | `bootmgr.efi` (the Windows Boot Manager), `winload.efi` | **U** (inside the WIM images) | `srv2008ia64`, `srv2008r2ia64` (both releases each) | **4th**: a different loader and boot configuration store; the last IA-64 Windows; requirements unread |
| Windows XP 64-Bit Edition (Version 2002) | 5.1.2600.0 | `setupldr.efi`, `ia64ldr.efi` | `hal.dll` and `halaacpi.dll` listed; `ntoskrnl.exe`, `ntkrnlmp.exe` | `windows-xp-ia64` (with SP1 zip) | **5th**: Itanium (Merced) era; Itanium 2 support **I** absent |
| Windows Advanced Server, Limited Edition | 5.1 pre-release | **U** | **U** | not held. The archive.org item `Win2000AdvSrvLE-IA64` is titled "Windows Server 2003 (Build 3663)", a pre-release | not ranked |

Pre-release IA-64 builds exist on archive.org (Whistler server 2462, XP 64-Bit RC1 2505,
Longhorn 4051 and 4074, Longhorn Server beta 2, and build collections). They are leaked or
tester builds, not public releases, so none was fetched or read; the owner decides whether
any is wanted (question 4 below).

Acquired on 2026-11-27 from archive.org through the Library, and copied into the software mirror's `archive.org/download/<item>/` layout with `SOURCE.txt` and `SHA256SUMS`. Checked by size and archive.org's SHA-1 only; no image was extracted or opened:

- XP 64-Bit Edition build 2505 RC1, IA-64 free build, `windows-xp-64bit-2505-ia64fre/XR1PIFRE_EN.iso`: 537968640 bytes, SHA-256 `62504dc416aef3c4c3bcaf2f2e42c565cb0e28ba74d9148886347a511791fad1`.
- Longhorn build 4051, IA-64 free build, `windows-longhorn-build-4051-and-4074-ia64/6.0.4051.idx02.031001-1340 (IA-64).iso`: 698906624 bytes, SHA-256 `0c7b1261a7f6d5ac9c1bae748d6f8ba592d8a56ad2a58c5fbf37ce07763f90fb`.
- Longhorn build 4074, IA-64 free build, `windows-longhorn-build-4051-and-4074-ia64/6.0.4074.idx02.040425-1535 (IA-64).iso`: 1154170880 bytes, SHA-256 `75a376b43f9de4c343ca2829f2feef5a75af7bdc917fbec02b7afef22def8dd2`.
- Windows Advanced Server Limited Edition, IA-64 build 3663 (`en_win_adv_svr_1.2.iso`, item `windows-advanced-server-limited-edition`): 598063104 bytes, SHA-256 `473365f94311da1da50761bde3bc587be7afd0a58b3723abef22addaa1758798`.

Not found on archive.org: a Whistler 2462 IA-64 image (the only leak named is on BetaArchive, not an open item), and a Longhorn Server beta 2 IA-64 image (the 5384 Server builds in `os-microsoft-windows-longhorn-server` are x86 and x64). The Longhorn chk (debug) builds were not acquired.

Firmware requirements, by source:

- **O** (loader strings) Server 2003 SP1's `setupldr.efi` makes PAL calls (`PAL_VERSION`,
  `PAL_CACHE_INFO`, `PAL_VM_SUMMARY`, `PAL_PTCE_INFO` and others), adds an `Efi-PAL` firmware
  table entry and enforces minimum PAL and firmware versions.
- Software expectation (Microsoft's logo requirements, already in the design): ACPI 2.0 with
  a MADT, EFI 1.10 console redirection, El Torito no-emulation CD boot.
- **I** SAL 3.0 or later: SGI's SAL 3.2 system table satisfies any 5.x loader that reads it.

## Questions for the owner

1. The EFI driver's name: `sintwo.efi` (proposed) or `sn2boot.efi`.
2. ~~May we carry a small rustc patch (an `ia64` architecture and its C calling convention) in
   the toolchain image, to retire the `mips64` stand-in, or wait for upstream?~~ Done on the
   owner's decision of 2026-11-27 (the design's list): the patches are in the image; offering them
   upstream is still open.
3. The kernel images link with Microsoft's WDK 7.1 IA-64 linker under Wine (Microsoft's own,
   as on MIPS). Is that acceptable as the permanent linker, rather than writing our own PE
   writer around GNU `ld`?
4. Pre-release IA-64 builds (Whistler 2462, Longhorn 4051) are on archive.org but are not
   public releases. Leave them alone (this study's assumption), or acquire any of them?

## Sources

- GCC: release notes for 14, 15 and 16 (gcc.gnu.org); `gcc/config.gcc` at GCC master
  `61839fa800c`; gcc mailing list "Stepping up as maintainer for ia64" (March 2024), gcc-patches
  "[PATCH 0/3] Remove ia64*-*-linux from the list of obsolete targets" (June 2024), "Deprecating
  IA64 and selective scheduling" (December 2025); Phoronix, "Itanium IA-64 Support May Revert
  Back To Being Deprecated/Obsolete For GCC 16" (August 2025).
- binutils: release 2.47, sourceware `gas/config/tc-ia64.c` at HEAD.
- rustc: `compiler/rustc_target/src/callconv/mod.rs` and `spec/mod.rs` on `main` (2026-11-28); the nightly-2026-11-26 source tarball.
- GCC: `gcc/config/ia64/ia64.cc` and `ia64.h` at `d6dc5f647d39` (rust-lang/gcc), for the calling convention.
- rustc_codegen_gcc: README and `doc/tips.md` at `56ac7d156934`; issues 742 (DEC Alpha) and 744
  (m68k rustc).
- LLVM 2.6 release notes; `linux-ia64/llvm-project` (GitHub API, 2026-11-28).
- mrustc README (GitHub, 2026-11-28); rustc_codegen_clr README; LWN "Compiling the kernel with
  gccrs" (September 2026).
- gnu-efi 4.0.4 README and IA-64 start-up files.
- Media and kits read from the software mirror's archive.org copies named in the table, and the
  WDK 7.1 ISO (`grmwdk-en-7600-1`).
- Exposure: no IRIX source, leaked Windows source or WRK opened. No pre-release Windows build
  fetched or read. Search result lists only.
