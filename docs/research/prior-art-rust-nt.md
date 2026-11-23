# Prior art: Rust and NT on MIPS (shoji)

Research pass, 2026-11-22. Sources were web pages and search results, plus README-level
reads of a few repositories. No code was downloaded or run. "Not checked" means the field was
not visible on the page fetched. Licence and activity fields come from repository pages unless
marked otherwise.

Licence matters for reuse. GPL-2.0 code (powermac-nt-hal, maciNTosh, entii-for-workcubes)
can be read as reference, but copying it into shoji makes shoji GPL. Decide that before copying.

## 1. Rust for Windows kernel drivers

| Name | URL | Licence | Activity | What it does | How it could help shoji | Rating |
|---|---|---|---|---|---|---|
| windows-drivers-rs (microsoft) | https://github.com/microsoft/windows-drivers-rs | Apache-2.0 OR MIT | 308 commits; dates not shown | Rust bindings (wdk-sys, wdk-build, cargo-wdk) for WDM, KMDF and UMDF drivers against the WDK | Build plumbing (bindgen in build.rs, a cargo-make driver makefile) is worth reading. Does not target NT 4.0, MIPS or the 1996 DDK. README claims WDF from WDK 22H2 and newer | Useful reference |
| Zero-Tang, wmmc88, and other forks of windows-drivers-rs | linked from the upstream search | not checked | not checked | Forks of the above | Nothing beyond upstream | Not relevant |

No Rust crate found targets NT 4.0 kernel APIs or the NT 3.5 DDK. Shoji would need its own
bindings from the DDK headers it already uses.

## 2. Rust targeting old Windows

| Name | URL | Licence | Activity | What it does | How it could help shoji | Rating |
|---|---|---|---|---|---|---|
| rust9x (rust9x/rust) | https://github.com/rust9x/rust | MIT/Apache-2.0 with some BSD-like parts (per repo page) | Active. Release rust9x-1.100-beta-v1 on 2026-11-01; July 2026 commits add GNU targets | Fork of rustc and std with i586/i686-rust9x-windows-msvc targets. Supports Win9x, NT 3.51, NT 4.0, 2000, XP, Vista | x86 only, but it shows how to make std run on pre-XP NT: avoid post-XP APIs (for example AddVectoredExceptionHandler, which fails on pre-XP systems), dynamic loading of newer exports, and TLS choices. Its patch set is a checklist for a NT 4 std port | Useful reference |
| ruststdwinnt4 (danifunker) | https://github.com/danifunker/ruststdwinnt4 | not shown on page | 19 commits; undated | Rust runtime and then std port for NT 4.0 SP0. Implemented: thumbv7a-nt4-windows-msvc (PINT, ARM) and i686-nt4-windows-msvc. Planned: Alpha and PowerPC via mrustc, and unwinding | Most relevant NT 4 Rust work found. nt4-link wrapper adds a ,4.0 subsystem version so rust-lld output loads on NT 4. Import libraries come from .def files listing NT 4.0 SP0 exports. nt4compat supplies Win32 functions NT 4 lacks as __imp_ pointers. peinfo.py rejects any image importing something NT 4.0 SP0 does not export. Read these for the import and subsystem checks, which apply to shoji too. Licence must be settled before copying | Useful reference (strongest in this area) |
| danifunker/nt4ports | https://github.com/danifunker/nt4ports | not checked | not checked | Application ports to NT 4.0 on Alpha, PowerPC and ARM | Port notes for non-x86 NT 4 | Useful reference (unverified, search summary only) |
| Rust std or core for NT 4 MIPS | none found | n/a | n/a | No Rust std target for NT 4 MIPS, Alpha, PowerPC, or NT 3.51 found | Shoji is the first on this path, as far as search shows. mrustc (referenced by ruststdwinnt4) is the plausible route for older Rust on these CPUs | Not relevant (gap) |

## 3. Rust on MIPS bare metal

| Name | URL | Licence | Activity | What it does | How it could help shoji | Rating |
|---|---|---|---|---|---|---|
| gamozolabs/rust_mips_nt4 | https://github.com/gamozolabs/rust_mips_nt4 | not shown | 15 commits; last commit Nov 2021 | Rust no_std payloads for NT 4.0 MIPS64 under QEMU magnum. Built for mipsel-unknown-none, core and alloc only, with a GlobalAlloc on raw NT virtual-memory calls. Loads flat images through felfserv and an ELF-to-flat converter | Only Rust-on-NT4-MIPS run path found. Shows the no_std runtime pieces: allocator over NT VM calls, entry point, and a QEMU magnum install recipe. The blog says ELF-to-PE via mips64el-pc-windows-msvccoff failed in 2021 because LLVM had no MIPS COFF streamer. That is stale; see section 6 | Useful reference |
| gamozolabs blog post | https://gamozolabs.github.io/fuzzing/2021/11/16/rust_on_nt_mips.html | n/a | 2021-11-16 | Walkthrough of the above | Read for the failure notes on the COFF path | Useful reference |
| mipsel-unknown-none (rustc target) | https://doc.rust-lang.org/rustc/platform-support.html | rustc itself (MIT/Apache) | Shipped since PR #78676 | Bare MIPS little-endian, soft-float, O32. rustc lists it at platform-support level 3 (no CI). Built with -Zbuild-std=core | Target spec and core-only build. Check the -mcpu: the target is described as MIPS32r2 and the R4000 is MIPS III, so MIPS32r2-only instructions could fault on R4000. Confirm in the spec before use | Directly reusable (with the CPU-level check) |
| mips-mti-none-elf / mipsel-mti-none-elf (rustc) | https://github.com/rust-lang/rust/pull/135074 | rustc | Merged in rustc | New bare-metal MIPS targets. The PR author planned to move mipsel-unknown-none to mips2 because LLVM lacks mips1 | Compare CPU levels with shoji's R4000 target | Useful reference |
| mipsel-sony-psx (rustc) and psx-sdk-rs (ayrtonm) | https://doc.rust-lang.org/nightly/rustc/platform-support/mipsel-sony-psx.html ; https://github.com/StanislavSeregin/ps1-rs-game (uses psx-sdk-rs) | not checked | ps1-rs-game updated 2026-03-31 | MIPS I R3000A bare-metal Rust: linker scripts, startup, a cooperative runtime, and a cargo-psx build | Startup and linker-script patterns for a no_std MIPS image. R3000A is MIPS I and little-endian; R4000 is MIPS III, so it is a pattern source, not a target | Useful reference |
| rust-n64 n64-project-template | https://github.com/rust-n64/n64-project-template | not checked | not checked | Rust on VR4300 (MIPS III, big-endian) with a custom mips-nintendo64-none.json target and a no_std allocator | MIPS III target spec and startup for a bare-metal R4000-class CPU. Big-endian, so only the spec and startup layout carry over | Useful reference |
| xSetech/Raku | https://github.com/xSetech/Raku | not checked | not checked | Experimental N64 homebrew in Rust. Notes describe VR4300 and RCP as two MIPS III targets | Reference for a MIPS III target spec | Useful reference |
| rust-irix (own repo) | the rust-irix repository | licence not seen in the README portion read | Branches: main (last commit 2026-10-04), std-1.96.1, std-nightly | Rust for IRIX 6.5: mips64-sgi-irix target (N32, MIPS IV, big-endian), std port, libc IRIX module, a rustc fork, and pkgsrc cross build. Links with clang 21 and lld against the IRIX 6.5.22 sysroot. Crates ported by sibling tools | Already solves: a JSON target spec for stock nightly with -Zbuild-std, the std platform layer for a MIPS target, a crate-porting method, and the clang and lld cross toolchain. Does not do PE, little-endian or NT. Reuse the target-spec and build structure. The forge web UI returns 404 for the README, so I read the README blob with a filtered git fetch | Useful reference (own work) |
| interp_mips (dsheffie) | https://github.com/dsheffie/interp_mips | BSD-3-Clause | 174 commits; dates not shown | Fast functional MIPS R4000 (SGI IP22) interpreter. Boots IRIX 6.5 and IP22 Linux. Search summary says it can also boot NT 4.0 with its own ARC shim | Reference model for R4000 behaviour and a possible second-model cross-check for shoji's CPU. Its ARC shim is a reference for boot services | Useful reference |

## 4. Rust firmware projects

| Name | URL | Licence | Activity | What it does | How it could help shoji | Rating |
|---|---|---|---|---|---|---|
| oreboot | https://github.com/oreboot/oreboot | not checked | Search snippets suggest activity in 2026, but not confirmed. Focus moved to RISC-V; x86 parked | Rust fork of coreboot, without C | No MIPS or ARC. Platform-start patterns only | Not relevant |
| uefi-rs (rust-osdev) | https://github.com/rust-osdev/uefi-rs | Apache-2.0 OR MIT | Active; dates not shown | UEFI wrapper plus uefi-raw ABI types. Targets x86_64, ia32 and aarch64 | ARC is not UEFI. Raw ABI types are a model for firmware-side table layouts. No MIPS | Not relevant (layout reference only) |
| r-efi | https://crates.io/crates/r-efi | not checked | not checked | Raw UEFI bindings | Same as uefi-rs | Not relevant |
| Rust ARC or ARCS firmware | none found | n/a | n/a | No Rust ARC or ARCS implementation found | Shoji's PROM would be first on this path, as far as search shows | Not relevant (gap) |

## 5. ARC firmware and NT boot on non-x86

| Name | URL | Licence | Activity | What it does | How it could help shoji | Rating |
|---|---|---|---|---|---|---|
| maciNTosh (Wack0) | https://github.com/Wack0/maciNTosh | GPL-2.0 | Releases before 2024-11-11; dates otherwise not shown | ARC firmware and loader for PowerPC Macs. Supports NT 3.51 and NT 4.0 betas. Its README says NT HAL and drivers have no source in the repo | PowerPC, not MIPS. Shows the ARC service set, NT loader handoff and the boot-device faking used to load driver floppies | Useful reference |
| entii-for-workcubes (Wack0) | https://github.com/Wack0/entii-for-workcubes | GPL-2.0 | Not dated | PowerPC NT 4.0 on GameCube, Wii and vWii | Non-x86 NT 4 boot on a non-PC platform, with its own HAL work | Useful reference |
| maciNTosh-bandit (MCJack123) | https://github.com/MCJack123/maciNTosh-bandit | GPL-2 (per search summary) | not checked | Fork for Bandit-based Macs. Includes ARC firmware and loader source and Cuda and ADB drivers | Same as maciNTosh for a second machine family | Useful reference |
| powermac-nt-hal (pappadf) | https://github.com/pappadf/powermac-nt-hal | GPL-2.0-only | 118 commits; dates not shown; releases at pappadf.github.io/powermac-nt-hal | NT 4.0 PowerPC HAL, about 2,800 lines of C and assembly, built from source with clang and lld. NT 4.0 installs from stock CD and boots an emulated Apple Network Server | Closest process model to shoji: NT 4 non-x86 HAL built with clang and lld, with a PROVENANCE.md and a no-leaked-source statement. Read PROVENANCE.md for the provenance method (DDK docs, COFF symbols of shipped binaries, debugger observation). GPL terms apply to any copied code | Useful reference (highest in this area) |
| ReactOS FreeLoader (boot/freeldr) | https://github.com/reactos/reactos (boot/freeldr) | GPL (not checked on this run) | Active | NT loader that fills the ARC block (ArcBootDeviceName) and checks NT 4.0 version. freeldr.h has an _M_MIPS branch that includes arch/mips/arcbios.h | No evidence of a working MIPS port. Useful for the ARC block fill-in. Do not treat the MIPS branch as working | Useful reference |
| NetBSD/arc | https://wiki.netbsd.org/ports/arc/ ; sys/arch/arc in NetBSD src | BSD-style (not checked) | NetBSD 11.0 released; 11.1 current per wiki template | ARC boot code for Jazz and other R4000-class ARC machines (Magnum, PICA, RISCstation). Drivers for SONIC, NCR53C94 and the Jazz VGA console | Strongest open MIPS ARC source. Compare how it calls the firmware and its device drivers for the Jazz chipset. Reference only, do not copy without checking licence | Useful reference |
| OpenBSD/arc | https://www.openbsd.org/arc.html | not checked | Discontinued after 2.3 | Earlier ARC port that NetBSD/arc built on | History only | Not relevant |
| QEMU magnum machine (upstream QEMU) and Poussineau's 2007 ARC firmware | https://lists.gnu.org/archive/html/qemu-devel/2007-02/msg00221.html ; http://hpoussineau.free.fr/qemu/firmware (URL from the 2007 mail) | QEMU GPL-2.0 | Upstream QEMU is active | The magnum board that NT 4.0 MIPS runs on, with ARC firmware. Notes: NT 3.51 setup loads drivers but hands off badly; NT 4.0 setup returned to firmware; NVRAM needs a boot selection set | Our emulator base. Firmware notes are a model source, not hardware fact. NTPROM.RAW comes from Microsoft's setup media and must not be copied into the repo | Useful reference |
| Haiku ARC firmware thread | https://discuss.haiku-os.org/t/arc-firmware-alternative-for-ppc-mips-dec-alpha/15589 | n/a | 2020s | Lists alternative ARC firmware efforts | Leads only, not reviewed | Useful reference (leads) |
| BetaWiki and gunkies install guides | https://betawiki.net/wiki/Draft:Installing_Windows_NT_on_MIPS ; https://gunkies.org/wiki/Installing_Windows_NT_4.0_on_Qemu(MIPS) | n/a | Guides | How NT 3.1 to 4.0 MIPS installs on magnum. Notes a QEMU range (after 8.2, before 10.1) where NT MIPS bugchecks INACCESSIBLE_BOOT_DEVICE | Install and regression recipes. The QEMU version warning matters for our test baseline | Useful reference |

## 6. PE/COFF tooling and MIPS

| Name | URL | Licence | Activity | What it does | How it could help shoji | Rating |
|---|---|---|---|---|---|---|
| object (gimli-rs) | https://github.com/gimli-rs/object | Apache-2.0 OR MIT | 1,335 commits; release date not shown | Reads and writes object formats. object::pe has IMAGE_FILE_MACHINE_R4000 = 0x0166, R3000 = 0x0162, R10000 = 0x0168. Low-level write::coff::Writer and pe::Writer exist | Could replace our ELF-to-COFF converter. The high-level COFF writer's relocation translator has I386 and X86_64 arms and no visible MIPS arm (source snippet; the full match was not read), so the low-level writer with hand-built IMAGE_REL_MIPS_* relocations is the likely route. Unverified | Useful reference, reuse candidate |
| goblin (m4b) | https://github.com/m4b/goblin | MIT | Release date not shown | ELF, PE, Mach-O reader | Parsing only, no writer. Use to check our output | Useful reference |
| pelite | https://github.com/CasualX/pelite | not checked | not checked | PE reader | Parsing only. Not checked for MIPS | Not relevant (unverified) |
| LLVM MIPS COFF work | https://github.com/llvm/llvm-project/pull/107744 (closed; split into the PRs below) | LLVM Apache-2.0 with LLVM exception | Merged pieces dated Nov 2024 to Jan 2025 | Adds mipsel-windows-* COFF support across clang, lld, llvm-lib, objdump, yaml2obj and MC. The lld change in the original PR touched only lld/COFF/Config.h | Merged: #112591 (yaml2obj, objdump; merged 2024-11-01, 19f2f67), #121254 (llvm-lib; 2025-01-05, c983ae8), #120876 (MC IMAGE_REL_MIPS_PAIR relocation; 2025-01-20, 3b67383), #120912 (dllimport on mipsel-windows; 2025-01-21, 26b87aa). Whether clang emits linkable MIPS PE and whether lld links it is unverified. Test current clang against shoji's objects before writing new converter code | Useful reference, high priority to test |
| mips-tool (neozeed) | https://github.com/neozeed/mips-tool | not checked | not checked | Runs the 1991 MIPS NT compiler and linker tools natively on x64 Windows | Possible replacement for Wine plus LINK32. The tools are Microsoft's, so check the licence and what the repo redistributes before using | Useful reference (licence check first) |

Gap: no MIPS PE linker in Rust (no crate links MIPS PE images). The nearest is the
object crate for writing plus a linker step to be built.

## 7. NT DDK bindings and headers in Rust

| Name | URL | Licence | Activity | What it does | How it could help shoji | Rating |
|---|---|---|---|---|---|---|
| ntapi (MSxDOS) | https://lib.rs/crates/ntapi (repo: https://github.com/MSxDOS/ntapi) | Apache-2.0 OR MIT | Latest 0.4.3, 2026-02-10 | Native API FFI based on System Informer's phnt headers. no_std, kernel feature | Structure and constant names for the native layer. Built against newer NT layouts, so NT 4 structure offsets must be checked against our SDK headers | Useful reference |
| windows-native | https://crates.io/crates/windows-native | not checked | v1.0.44 | Native API bindings with phnt layout, built on windows-rs | Same as ntapi, against windows-rs | Useful reference (lower priority) |
| windows-sys | https://crates.io/crates/windows-sys | not checked | not checked | Win32 bindings | No NT 4.0 or MIPS coverage shown | Not relevant (unverified) |
| nt_native, ntstatus, ntcall | https://lib.rs/crates/nt_native | not checked | nt_native last released 2020 | Small NT wrappers | Not for NT 4 MIPS | Not relevant |

No crate covers NT 4.0-era kernel APIs or the NT 3.5 DDK headers. Generating bindings with
bindgen from the DDK headers shoji already uses is the realistic route.

## 8. Anything else close

| Name | URL | Licence | Activity | What it does | How it could help shoji | Rating |
|---|---|---|---|---|---|---|
| QEMU magnum and Siemens-Nixdorf fork (mmoeller86) | https://github.com/mmoeller86/SiemensNixdorfMIPSQemu | GPL-2.0 (per search summary) | not checked | Attempt to emulate Siemens-Nixdorf MIPS machines for NT | Another Jazz-like NT MIPS target. Possible source of board-specific notes | Useful reference |
| 86Box | n/a | n/a | n/a | x86 only; no MIPS NT support | None | Not relevant |
| MAME | n/a | n/a | n/a | Per BetaWiki, no sound card support for MIPS NT | Not a driver-development host for MIPS NT | Not relevant |
| tenox7/ntrdpc | https://github.com/tenox7/ntrdpc | not checked | not checked | C RDP client for NT 3.1 to 4.0 across MIPS, Alpha, PowerPC | Shows old-SDK build practice for MIPS NT binaries. Not Rust | Not relevant |
| mrustc (via ruststdwinnt4 plan) | not fetched | n/a | n/a | C++ Rust bootstrap compiler | Named as the route for Rust 1.90 on Alpha and PowerPC NT 4. Not checked further | Useful reference (unverified) |

## Most useful

1. powermac-nt-hal: NT 4 non-x86 HAL built from source with clang and lld, plus a provenance file. Closest process model; GPL-2.0-only.
2. ruststdwinnt4: NT 4 link wrapper, .def-driven import libraries, and an import check against NT 4.0 SP0 exports. Licence not shown.
3. gamozolabs/rust_mips_nt4: the only Rust-on-NT4-MIPS run path found; no_std allocator over NT VM calls.
4. LLVM MIPS COFF merges (#112591, #121254, #120876, #120912): may make the Python converter unnecessary. Test current clang first.
5. object crate: COFF writer with the R4000 machine constant; set machine 0x0166 and hand-build MIPS relocations.
6. rust-irix: own target-spec and cross-build method for MIPS IV; reuse structure, not PE.
7. mipsel-unknown-none and mips-mti targets: bare-metal MIPS target specs; confirm the CPU level against the R4000 (MIPS III).
8. Wack0/maciNTosh: ARC firmware services and NT loader handoff for NT 3.51 and 4.0 betas (PowerPC).

## Round 2: kernel-mode bindings (2026-11-23)

Second pass, WebSearch and WebFetch only. Nothing downloaded or run. Rows marked "fetched"
were read on the repository or file page. Rows marked "snippet" come from search results only.
"Not checked" means the field was not visible. No leaked Windows source or Windows Research
Kernel material was opened. Microsoft-copyrighted header mirrors appeared in results; they were
used only to check their licence notice and are not used for anything here.

Short answer: no Rust crate or project provides NT 4.0 kernel bindings, or a ScsiPort, NDIS 3/4
or VideoPort miniport or HAL in Rust. The usable material is public-domain or LGPL header sets,
and reference projects for build plumbing.

### 2a. Rust kernel-mode bindings and frameworks

| Name | URL | Licence | Activity | What it covers | Works without the WDK? | Rating |
|---|---|---|---|---|---|---|
| winapi-rs, official `km` module | https://docs.rs/winapi/latest/winapi/ | Apache-2.0 OR MIT (crate) | Mature, old | The `km` module exists, but the only km feature on lib.rs is `d3dkmthk`. No ntddk, wdm or ScsiPort features (snippet) | Yes, but nothing useful for ntddk or ScsiPort | Not relevant |
| Trantect/winapi-rs, branch `feature/km` | https://github.com/Trantect/winapi-rs | Not checked | Not checked | Adds `wdm` and `ntstatus` features; used by a Codentium tutorial that its author said was about five years old (snippet) | Needs the Windows Kit headers at build time, so it is not WDK-free | Useful reference (weak) |
| pravic/kmd-env-rs | https://github.com/pravic/kmd-env-rs | Not shown (fetched search snippet only) | Last activity about 2016 (snippet) | Cargo profile and custom kernel target specs for x86 and x64. Import libraries for ntoskrnl, hal and ntdll for Win2K, XP and Win7. Patched core with floating point disabled | Yes. It has its own import libraries and does not need the WDK libraries | Reusable (after licence check) |
| pravic/winapi-kmd-rs | https://github.com/pravic/winapi-kmd-rs | Not shown | About 2016, unmaintained (snippet) | Kernel bindings for XP onward. README says tested on XP SP3, XP x64, Win7 x64, Win10 x64 and ReactOS 0.4.0. Targets i686-sys-windows-msvc and x86_64-sys-windows-msvc. Examples: minimal, unload, urandom | Yes, uses kmd-env-rs | Useful reference. Not NT4 tested |
| radkum/windows-kernel-rs (km-api-sys, kernel-alloc, kernel-init, kernel-string) | https://github.com/radkum/windows-kernel-rs | Not shown. Sibling sysmon-rs is BSD-3-Clause, which does not prove this repo's licence | Not shown | Hand-ported kernel API surface, a global pool allocator over ExAllocatePoolWithTag, and UNICODE_STRING helpers. Targets modern kernels (snippet and fetched README) | Yes, no WDK required in the README. Modern API set | Useful reference. Licence must be checked first |
| StephanvanSchaik/windows-kernel-rs (windows-kernel-sys, windows-kernel-rs) | https://github.com/StephanvanSchaik/windows-kernel-rs | MIT (fetched) | 123 commits, dates not shown | Bindgen-generated `-sys` crate plus a safe layer. Version, affinity, device, FastMutex, PushLock, process and section (snippet) | Not checked. Bindgen input is the WDK, so it is modern | Useful reference (split pattern: sys crate plus safe layer) |
| rmccrystal/winkernel-rs, StephanvanSchaik/windows-kernel-rs (older crates), mandiant/STrace | linked from not-matthias 2022 post: https://not-matthias.github.io/posts/kernel-driver-with-rust-2022/ | Not checked | Not checked | Named by that post as earlier kernel-Rust work. Not opened | Not checked | Not checked |
| ntapi `kernel` feature | https://github.com/MSxDOS/ntapi | Apache-2.0 OR MIT (from round 1) | Latest 0.4.3, 2026-02-10 (round 1) | Kernel-side native API names, per not-matthias post. Built on newer layouts | Yes, pure Rust FFI | Useful reference (already in round 1) |
| storport-sys (crates.io) | https://crates.io/crates/storport-sys | Not checked | Not checked | Bindgen 0.71 bindings for Storport (storport.h, srb.h, scsi.h, ntddscsi.h) from WDK headers (snippet). SCSI_REQUEST_BLOCK written by hand | No, generated from WDK headers. Storport, not ScsiPort | Not relevant (wrong API generation). SRB and SCSI struct layouts are a weak cross-check |
| ndisapi-rs (wiresock, NT Kernel) | https://github.com/wiresock/ndisapi-rs | Not checked | Not checked | User-mode client for Windows Packet Filter (snippet) | Not a kernel binding | Not relevant |
| Microsoft windows-drivers-rs (wdk-sys, ntddk module) | https://github.com/microsoft/windows-drivers-rs | Apache-2.0 OR MIT (round 1) | Round 1 | Modern WDK bindings. The 2025 blog (snippet) gives version 0.3 | No. Needs the WDK | Not relevant to NT4. Round 1 covers it |
| nt61-core (MobtgZhang) | https://github.com/MobtgZhang/nt61-core | Not checked | Not checked | A Rust NT 6.1 kernel clone with per-architecture HAL, an NDIS-style miniport, VGA and framebuffer video (snippet) | Not a driver for real Windows. It is its own kernel | Useful reference (HAL layering only, weak). Not a binding source |

### 2b. C header sets that could feed bindgen (no WDK)

| Name | URL | Licence | Activity | What it covers | Works without the WDK? | Rating |
|---|---|---|---|---|---|---|
| ReactOS DDK `ntddk.h` (sdk/include/xdk/ntddk.template.h) | https://github.com/reactos/reactos/blob/master/sdk/include/xdk/ntddk.template.h | Public domain, "THIS SOFTWARE IS NOT COPYRIGHTED" (fetched) | Active upstream | Kernel ntddk and wdm base. Has `#elif defined(_M_MIPS)` pulling in `mips/ke.h`. No NTDDI_WINNT4 or `_WIN32_WINNT 0x0400` check (fetched) | Yes | Useful reference. Not an NT 4 ABI source: it targets Win2K and later |
| ReactOS DDK `ndis.h` (sdk/include/ddk/ndis.h) | https://github.com/reactos/reactos/blob/master/sdk/include/ddk/ndis.h | Public domain (fetched) | Active upstream | NDIS. Refuses miniports below NDIS 5.0 ("Only NDIS miniport drivers with version >= 5 are supported"). MIPS appears only as an enum value. Protocols default to NDIS 4.0 (fetched) | Yes | Not relevant to NDIS 3/4 miniports. Useful only for NDIS 5 layout comparison |
| ReactOS NDK (native APIs) | https://github.com/reactos/reactos (sdk/include/ndk); mirror https://github.com/arizvisa/ndk | Tri-licence: GPL, LGPL or an NDK licence, chosen by the user (round 1 snippet from ReactOS Newsletter 7) | Active | Undocumented native and kernel APIs. Cannot be combined with winternl.h (snippet) | Yes | Useful reference. Licence choice blocks reuse until settled |
| MinGW-w64 DDK headers (ddk/, ntddk.h, ndis.h, miniport.h, video.h) | https://sourceforge.net/p/mingw-w64/mingw-w64/ci/master/tree/mingw-w64-headers/ ; MSYS2 packaging https://packages.msys2.org/packages/mingw-w64-ucrt-x86_64-headers | Notice says DirectX and DDK headers are LGPL-2.1+ (snippet, not read in the file). Package label ZPL-2.1 AND LGPL-2.1-or-later. ddk-readme.txt in the tree is the source to check | Active | ndis.h, miniport.h, video.h, and a full ntddk.h (snippet, mirror pcrtstub). Headers came from ReactOS. ntddscsi.h sits outside ddk/ (snippet) | Yes | Reusable after licence check (LGPL). Best candidate for an NT4-era layout cross-check. NT 4 guards not confirmed |
| Wine `include/ddk/wdm.h` and `include/ntddscsi.h` | https://github.com/wine-mirror/wine/blob/master/include/ddk/wdm.h | LGPL-2.1+ (snippet, file header read in search result) | Active | wdm and SCSI pass-through definitions | Yes | Useful reference. Modern Win32 layout, not NT4 |
| Wine `ntddvideo.h` | not found | Not checked | n/a | VideoPort-side definitions | n/a | Not checked |
| Older MinGW-style `ntddk.h` with `win2k.h` and `winnt4.h` (uni-mainz.de) | https://www.staff.uni-mainz.de/uschaefe/browsable/_VS-Projects/Sources/ntddk.h | Not shown | Old | Splits NT4-only and Win2K-only definitions into separate headers (snippet) | Yes | Useful reference (weak). Check licence and contents before use |
| tpn/winddk-8.1 and tpn/winsdk-10 mirrors of Microsoft headers | https://github.com/tpn/winddk-8.1 ; https://github.com/tpn/winsdk-10 | No licence. Each file says "Copyright (c) Microsoft Corporation. All rights reserved." (snippet) | Mirror of 8.1 and 10 kits, 1 commit | km/ntddk.h, km/ndis.h, shared/sdkddkver.h (snippet) | Yes, but the copyright blocks redistribution | Not relevant as a source. Also post-NT4 (WDK 8.1 ships NDIS 640) |

Gap: no Rust crate or project of any kind covers ScsiPort, NDIS 3/4 miniports, VideoPort miniports
or a HAL for NT 4.0. The searches for those returned only user-mode tools and a Rust NT clone.

### 2c. Licence notes

- ReactOS ntddk and ndis headers: public domain. Safe to vendor, subject to the rest of this
  pass.
- MinGW-w64 and Wine headers: LGPL-2.1 or later. The MinGW notice says including these headers
  does not make the LGPL apply to the code that includes them. Confirm against ddk-readme.txt
  before copying a file.
- Microsoft mirror headers: all rights reserved. Do not vendor them.
- ReactOS NDK: pick GPL, LGPL or the NDK licence. Do not mix.

### 2d. Use this

Bindgen the NT 4.0 DDK headers already in use. Cross-check layouts against the public-domain ReactOS ntddk/wdm headers, not as the ABI. Borrow the target-spec and import-library setup from pravic/kmd-env-rs and the sys/safe split from windows-kernel-rs (MIT), once their licences are confirmed. No NDIS, VideoPort or ScsiPort crate exists to adopt.
