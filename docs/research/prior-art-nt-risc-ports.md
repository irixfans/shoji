# Prior art: modern Windows NT ports to new hardware

Research of 2026-12-21. It asks what other people did when they ran NT 4.0 on a machine Microsoft never supported: the firmware, the HAL, how Setup learned about their drivers, which Microsoft files they shipped, and how they packaged and documented the result. Period OEM Setup CDs (what NEC, DeskStation and Siemens Nixdorf shipped) are a separate question and are not repeated here.

[prior-art-nt-mips.md](prior-art-nt-mips.md) and [prior-art-rust-nt.md](prior-art-rust-nt.md) list the same projects from search snippets only. This page replaces their entries for the projects below, because the source documents were read.

## How this was done

- READMEs, provenance files, write-ups and workflow files were read at the commits listed under [Sources](#sources). Where a claim comes only from a project's own README it is marked "per README". Nothing was built or run.
- The release archive of entii-for-workcubes (2025-03-29) was downloaded and its driver floppy image listed and read with `mtools`. Nothing in it was executed.
- No repository was searched for IRIX source, and no leaked Microsoft source was opened. Two of the projects below need such source to build; that is called out where it matters.
- Search found no hobby port of NT to an SGI machine, and nothing new for NT on MIPS beyond what the earlier page lists. ReactOS has no ARC firmware or MIPS port to learn from; its SGI Visual Workstation page says the machine is not ported.

## At a glance

| Project | Hardware | NT | Firmware | How the user installs | Microsoft files in the repository or release | Licence |
|---|---|---|---|---|---|---|
| entii-for-workcubes (Wack0) | GameCube, Wii, Wii U (vWii) | 3.51, 4.0 | Own ARC firmware, started from the Homebrew Channel or Swiss | Stock NT CD as an ISO file; driver floppy image picked under "Other" at each prompt | Yes: Microsoft compiler binaries, DDK headers and import libraries; DirectX files in the release | GPL-2.0 |
| maciNTosh (Wack0) | Power Macs (Gossamer, Mac99) | 3.51, 4.0 | Own ARC firmware over Open Firmware | Stock NT CD; driver ramdisk picked under "Other" | Not found; HAL and drivers ship as binaries with no source in the main repository | GPL-2.0 |
| maciNTosh fork (Absolucy) | Mac99 Power Macs | 4.0 | Same, extended | The same, or a USB installer that pre-registers drivers | Vendored DDK headers and import libraries | GPL-2.0 |
| powermac-nt-hal (pappadf) | Apple Network Server 500/700, 7500/8500 | 4.0 | Own ARC firmware over Open Firmware | Stock NT CD; a 1.44 MB boot floppy holds firmware, HAL, driver and `txtsetup.oem` | None; the CI refuses an image that has one | GPL-2.0-only |
| PINT (tenox7) | Raspberry Pi 2, 3, 4 | 4.0, 3.5 | Own ARC firmware, based on U-Boot | Setup SD card image the build makes | None in the repository; the build needs an NT 4.0 source tree | Says public domain; no licence file |
| PiXPSP1 (danifunker) | Raspberry Pi 2, 3, 4 | XP SP1 | PINT's | As PINT | Same boundary; compiles XP, 2000, 2003 and NT 4.0 source | MIT |
| LiberNT-OFW | Open Firmware PowerPC | n/a | ARC environment over Open Firmware | Scaffold; not hardened | None | GPL-3.0 |
| lemu (tenox7) | QEMU fork: Magnum, RM200, RM300, Jensen, PC, PReP | 3.1, 3.51, 4.0 | The machines' real firmware images | Ready-to-run kits per guest | Unverified; kits are described as holding "the disk" | GPL-2 (QEMU's) |
| QEMU Magnum guides (tmm.cx, Virtually Fun, BetaWiki, Gunkies) | QEMU `magnum` | 3.1 to 4.0 | Microsoft-era Magnum ARC ROM (`NTPROM.RAW`) | Stock NT CD; `arcinst`, then `setupldr` | A preinstalled disk image and a patched ROM are offered by one author | None stated |

## entii-for-workcubes

**What it did.** Wack0's port runs NT 3.51 and 4.0 for PowerPC on the Nintendo GameCube, Wii and Wii U (vWii only). It has its own ARC firmware (`arcfw`), a loader, a HAL for the Flipper interrupt controller and the console, and drivers for the controller ports, SD and IDE-over-EXI storage, and USB (through the Wii's IOS). The display is a GDI driver derived from the DDK's `framebuf` sample. The NT 3.5 line cannot run because it supports only the PowerPC 601. Per README it runs on real hardware; the newest release is 2025-03-29.

**How it installs.** The user copies the stock NT CD to an ISO file on an SD card and makes a blank disk image. The firmware's menu repartitions the image and offers "Run NT setup from cd00". From there the stock `setupldr` runs and Setup behaves as it would on any ARC machine that is not in its tables:

1. "Setup could not determine the type of computer": choose Other, press Enter at the hardware support disk prompt, and pick the one HAL in the list.
2. "Could not determine the type of one or more mass storage drivers": press S, choose Other, Enter, pick each driver.
3. "Could not determine the type of video adapter": Other, Enter, pick the NT 4 or NT 3.x display entry.
4. In the hardware summary the user changes Keyboard and Pointing Device by hand from "Unknown".

**The driver disk.** The release carries `nt/drivers.img`, a 1.44 MB FAT floppy image. Its `txtsetup.oem` has `[Disks]`, `[Defaults]`, `[Computer]` (the HAL), `[scsi]`, `[display]`, `[Files.*]` and `[Config.*]` sections. The display entry sets its own registry values through `Config` lines: `VgaCompatible` as 0 and `InstalledDisplayDrivers` as a `REG_MULTI_SZ` naming the driver. The firmware shows the same image to Setup as a floppy drive in the ARC tree (`arcconfig.c`, `arcdisk.c`), and the storage drivers (`iossdmc`, `fpexiblk`) serve it as the floppy during text-mode copying. NT has no floppy driver for the machine, so something of the port's has to play the floppy.

**What applies to us.**
- It is the clearest worked example of the mechanism our blank-disk install lacks; [the section below](#what-the-prior-art-says-about-our-open-problem) says how.
- The firmware is C built with devkitPPC; the HAL and drivers build with Microsoft's PowerPC compiler, which the repository vendors. Neither fits us.
- The README documents the install with every prompt and key, and lists known issues. It is a good template for a preview README.

**Licence and reuse.** GPL-2.0 for the project's code. The repository also holds Microsoft binaries (`msvc-ppc/bin`: compiler, linker, `pasm.exe`, `mspdb*.dll`), and about 400 files of NT 4.0 SDK, DDK and HAL-kit headers under `nt4/`. Its `nt4/hal` headers are, per README, a reconstruction of what the HAL kit had, because there is no public dump. The release zip holds `nt4dx5d3d7.ppc.zip`, which contains DirectX binaries such as `dxdiag.exe` and `D3DRM.DLL`, and the floppy image has a 1995-dated `SNAP.DLL` whose origin was not established. We cannot copy GPL code into a BSD repository, and we must not copy the Microsoft material at all. Facts about the NT interfaces, and the shape of `txtsetup.oem`, are fine.

## maciNTosh and its forks

**What it did.** Wack0's maciNTosh is the same approach for Power Macintosh machines. Open Firmware starts a stage 1 loader (limit 16 KB) that starts the stage 2 ARC firmware (limit 224 KB); the firmware presents Open Firmware's disks and ADB or USB input to NT in ARC form and loads the stock `setupldr`. The repository holds the firmware; per README "NT HAL and drivers have no source present for now", and they ship as binaries in the release's `drivers.img`.

**How it installs.** Boot media is a hybrid HFS and ISO 9660 image, or a USB stick, per machine class. The firmware menu repartitions the disk (an MBR for NT beside Mac partitions) and runs `cd:\ppc\setupldr` from the user's NT CD. Setup is driven as in entii: Other at the computer type, S and Other for storage, Other for video, with the driver ramdisk (`drivers.img`) as the hardware support disk. A ramdisk driver in NT plays the floppy during copying.

**Forks worth knowing.**
- Absolucy's fork (GPL-2.0, active in December 2026) adds a Mac99 HAL, drivers and an installer written in LLVM C and Rust. Per README it runs installed NT 4.0 to the desktop on a real Power Mac G4. Its `macpanel/installer.py` builds an install image whose text-mode Setup needs no OEM disk prompt. It edits the user's own media: it adds rows to `TXTSETUP.SIF` and `LAYOUT.INF` (sizes rounded to 512 bytes, as on the CD) and writes the service keys into the Setup `SYSTEM` hive with `hivex`.
- MCJack123's maciNTosh-bandit (GPL-2.0) ports the firmware to Bandit-class machines; powermac-nt-hal credits it.

**What applies to us.**
- The hive route has a trap that is already paid for. `hivex` writes `lh` hash-leaf subkey lists. NT 4.0's hive check (`CmpCheckKey`) accepts only `li`, `lf` and `ri`, so Setup stops with "Setup cannot set required Windows NT configuration information". Absolucy's `nt4hive.py` rewrites the lists and checks the result. We do not edit hives (our design forbids it), but anything that ever writes one must pass this check. Read as stated in the file; not tried by us.
- Their driver builds keep the default 4096-byte PE section alignment. Per README, linking with `/ALIGN:0x20` makes `StartService` fail with 0xC000007B on drivers that have a BSS section. PowerPC only; unchecked on MIPS.
- Their `LAYOUT.INF` edit is a question for us: does NT 4.0 MIPS Setup need our files listed there as well as in `TXTSETUP.SIF`? Our CDs install without it, so the answer is probably no for the `$OEM$` route. Not verified.

**Licence and reuse.** GPL-2.0 throughout. Absolucy's fork vendors DDK headers and import libraries and says the original kit terms apply to them. Nothing to copy.

## powermac-nt-hal

**What it did.** pappadf's project is the closest match to ours in structure and in rules, and it is new (its provenance rows start on 2026-09-06; the newest release, v1.3, is 2026-12-07). It is a HAL (`HALSHINR.DLL`, about 2,800 lines of C and assembly), an ADB keyboard and mouse driver, and its own ARC firmware over Open Firmware, for the Apple Network Server 500/700 and, with its own SCSI and video drivers, the Power Macintosh 7500/8500. Everything builds with `clang` and `lld`; no Microsoft tool, header or library is in the build. The build is reproducible, and two builds are byte-identical. Per README it has only run in the Granny Smith emulator, never on hardware, and the README opens with a caution box that says so.

**How it installs.** One 1.44 MB boot floppy and the user's stock, untouched NT 4.0 CD:
- Open Firmware reads the project's ARC firmware off the floppy as raw blocks and starts it. The firmware gives NT's loaders the ARC interface, then loads `SETUPLDR` from the CD.
- At "Setup could not determine the type of computer" the user picks Other; `SETUPLDR` reads `txtsetup.oem` from the same floppy and offers "Apple Network Server 500/700". The ADB driver goes in under Setup's `[SCSI]` class, which pappadf calls "the one OEM class SETUPLDR loads arbitrary drivers for". NT has no driver for the floppy drive, so a boot script reads the whole floppy into RAM and the ADB driver serves it to the copy phase as `\Device\Floppy0`.
- The disk is prepared by the firmware's equivalent of `ARCINST`, because Setup wants a FAT system partition with 750 KB free and a `SYSTEMPARTITION` variable.

An earlier design rewrote the CD's `TXTSETUP.SIF` to make a HAL under another HAL's name; the PR text records it was dropped, because Setup copies and checksums a HAL over the length the CD's directory record claims, so a smaller HAL under a stock name fails with "was not copied correctly". The floppy route leaves the CD byte-identical.

**What the write-ups give us.** `docs/STORY.md` lists 51 problems with their causes. These bear on our work:
- *Display.* NT splits video into a miniport that finds the chip and a display DLL win32k loads. Setup wrote the x86 default `InstalledDisplayDrivers = vga | cirrus | vga256 | vga64K`; NT tried `vga.dll` first and stopped with 0xC0000143 (DISPLAY_DRIVER.DLL missing). Their fix reorders the value to put the matching driver first, then `framebuf`, then `vga`. This is the same stop our release notes record for a blank disk.
- *Miniport detection.* A miniport that has to find its part probes chip registers (an unlock round trip, a chip ID, a memory size code); "zero meant zero modes". Real hardware answers; an emulator model that is a flat byte array does not.
- *Firmware contract.* `docs/2026-11-05-the-arc-firmware.md` measures what NT's loaders call: 48 `GetEnvironmentVariable` calls (the ten variables named), 82 `GetChild`, 62 `GetPeer`, 24 `GetConfigurationData`, 48 `GetMemoryDescriptor`, 21 `Open`, 938 `Read`/`Seek`; `GetTime`, `GetFileInformation`, `Mount`, `Load` and `Execute` were never called. It also dumps the parameter block, restart block and configuration tree byte for byte. A table like it would let us check `devarc` and the PROMs against what NT really uses.
- *HAL ABI.* Eight-byte return values come back through a hidden pointer on their ABI; a stubbed `HalAssignSlotResources` looked like an interrupt that never arrived; the partition-table exports (`IoReadPartitionTable`, `IoWritePartitionTable`, `IoSetPartitionInformation`) are HAL exports, and stubbing them makes every disk look empty. Layout pins (`_Static_assert` on `sizeof`) caught a 24-byte descriptor that should have been 16.
- *Compiler hazard.* LLVM merged byte loads and stores back into misaligned word accesses three times, and a little-endian 604 traps on them. Their fix is a compiler flag for stores and `volatile` for loads. Whether the same applies to our Rust HALs on MIPS NT depends on how the kernel handles unaligned accesses there; not checked.
- *Method.* Every NT structure layout was read from shipped binaries (symbol tables, export tables, disassembly) and checked against them by a script (`check-nt-layouts.py`, 21 rows). A ledger of workarounds says which patches the authors are not proud of, and later caught two workarounds applied where their reason no longer held.

**Rules it follows, for a published repository.** `PROVENANCE.md` has one row per borrowed fact: origin and commit, licence, extent (verbatim, adapted, or "rewritten from reading"), date, who. A pull request without a row is refused. A "not to be used" list names the Microsoft kit files, leaked source, other projects' binaries and vendor documents. `CONTRIBUTING.md` says leaked Windows NT source is not consulted and a contributor who has seen it cannot contribute to the files it would inform. The release workflow builds the floppy, refuses to publish if it holds a Microsoft 8.3 file name, checks the build is reproducible, writes `SHA256SUMS`, and publishes a GitHub Release and a per-release Pages site that keeps every version's HOWTO. The README asks the reader to bring a ROM, an NT CD and the emulator and says what is missing and untested. One AI-use paragraph states the policy.

**Licence.** GPL-2.0-only. The provenance file argues that this follows from having read GPL HAL sources to learn their structure, even though no lines were copied ("rewritten from reading ... is still a derivation"). That is a conservative position the author chose, not a settled rule. For a BSD-3 repository the safer reading is: facts about the NT interface and about hardware are ours to use; GPL code and structure are not.

**What applies to us.** Everything above except the code. It also shows the interactive route working end to end with a stock CD. Their Setup is interactive at the prompts above and their tests drive the GUI wizard with key presses; ours is unattended.

## PINT, PiXPSP1 and the leaked-source boundary

**What they did.** tenox7's PINT runs NT 4.0 build 1381 (and NT 3.5 build 782 on a branch) on the Raspberry Pi 2, 3 and 4 and the Zero 2 W, on its own ARM ARC firmware. Per README it runs on real boards and in QEMU with Ethernet, WPA2 wireless, sound, USB, multiprocessor and crash dumps. danifunker's PiXPSP1 does the same for XP SP1 on PINT's firmware.

**How it builds and installs.** The README says the NT 4.0 source tree ("`private`, `public`") sits beside the repository and is not part of it; PINT's changes are edit scripts (`*.ntdiff`) that the build applies to it. The build produces a system SD image and a Setup SD card image; on a blank card the user runs `arm\setupldr` from the firmware menu and NT 4.0's own Setup does the rest. PiXPSP1's README lists the source trees it compiles (XP SP1, Server 2003, 2000, NT 4.0). The PINT repository says it holds no Microsoft code and is public domain, but it has no licence file, and the system it builds is Microsoft's code compiled from source the user must already have.

**What applies to us.** Not the method. We cannot adopt a build that needs leaked Microsoft source, and should not link to such builds as dependencies or ask contributors to use them. Two things carry over:
- the ARC firmware here is small and is written for a board with no ARC firmware of its own, as ours are;
- the README reports the Pi's "boot settings kept on the SD card, as an ARC machine keeps them in NVRAM", a pattern we use for the environment on machines without NVRAM.

**Licence.** PINT: stated public domain, unlicensed in the repository (treat as all rights reserved). PiXPSP1: MIT. Neither is a source for us.

## lemu and the QEMU Magnum guides

**What they are.** lemu is a QEMU fork by tenox7 with ready-to-run kits for NT 3.1, 3.51 and 4.0 on the Magnum (Jazz), the Siemens Nixdorf RM200 and RM300 (up to four processors), the DEC Jensen, PCs, and the IBM 40P; it is the most active NT-on-MIPS work found, and its README says it is made for use with AI agents. Its MIPS kit scripts build portable QEMU binaries for six host platforms and run a feature check against the previous release. A page in the repository describes patching 316 bytes of the stock MIPS `cirrus.sys` for 1280 by 1024 (it adds a mode record, fixes the VRAM guess and the PE checksum, and checks the MD5 of the file it patches). The Magnum guides (tmm.cx 2022, Virtually Fun 2009 and 2021, Computernewb, Gunkies, BetaWiki) describe the same install: a QEMU `magnum` machine with a ROM (`NTPROM.RAW`) as BIOS, `cd:\mips\arcinst` to make a small system partition, then `cd:\mips\setupldr`. They report that `arcinst` marks every partition as a system partition, which stops NT formatting one as NTFS, and that a second partition is needed.

**How the Microsoft files are handled.** Unclear and mostly the other way from ours. tmm.cx offers a modified ISO of NT 4 Server with tools, a preinstalled disk image and a hand-patched ROM, and the guide gives no licence or provenance for any of them. lemu's kit descriptions list "the disk" and "the firmware"; whether the released kits contain a preinstalled Microsoft disk was not checked. The ROM's provenance is not documented in any guide read.

**What applies to us.**
- They are what a user already knows. A reader who has installed NT on QEMU Magnum will arrive with the `arcinst` and `setupldr` steps in mind; our install docs can map to those names.
- The `arcinst` partition caveat is the same step our blank-disk route runs (`o2-blank-iso-setup`).
- Their per-host kit and feature-check scripts are an idea for how to package an emulator-and-firmware bundle, not code.
- Do not copy the distribution practice: we ship no Microsoft file and no preinstalled disk.

**Licence.** lemu is GPL-2 like QEMU. The ROM, ISO and disk images in the guides have no stated licence and are Microsoft's or derived from it.

## LiberNT-OFW and others

- **LiberNT-OFW** (GPL-3.0) is an Open Firmware client that provides an ARC environment, a PE loader, FAT and ISO 9660, and USB keyboard and mouse, for a different operating system called LiberNT. Its own README calls it a scaffold that is "not yet production-hardened". Another example of the "ARC over something else" shape; nothing for MIPS.
- **x86matthew/WoWMIPS** runs NT MIPS user-mode programs on x86; no licence file, last pushed 2024. Not a source for us.
- **hpvb/newlib-arc** is a port of newlib to ARC firmware (GPL-2.0, last pushed 2024); its contents were not read.
- **ReactOS** has no ARC firmware or MIPS port. Its pages on the SGI Visual Workstation HAL describe NT-era x86 hardware.

## What the prior art says about our open problem

[The release plan](../release/plan.md#windows-nt) records that a blank disk does not reach the desktop: unattended text-mode Setup will not start on a disk that only `arcinst` partitioned, and text mode cannot write the service key or `InstalledDisplayDrivers` of a display driver from our `TXTSETUP.SIF`; those values come from the `Config` lines of an OEM `txtsetup.oem`, which text mode reads when it is unattended with an OEM preinstall or from a floppy the user picks under "Other" ([OEM driver install design](../designs/oem-driver-install.md), [probe](setup-unattended-probe.md)).

All four PowerPC projects use the second route, and it works in their hands for the display class: a firmware that shows the driver disk as a floppy in the ARC tree, a driver that serves the same image as a floppy device in text mode, and a `txtsetup.oem` whose `Config` lines write `InstalledDisplayDrivers`. entii runs it on hardware per its README, and powermac-nt-hal in an emulator to the logon screen. That is evidence about NT's Setup, not about ours: nothing here shows the MIPS `setupldr` reads a floppy in the ARC tree the same way, or that our firmware's ARC tree can carry one. It is a probe to run, not a result.

The trade-off is interactive Setup. In the PowerPC projects the user answers the computer-type, storage and display prompts and fixes the keyboard and pointer by hand. Our CD already selects the HAL and the first-boot drivers from the firmware's identifiers, so a hybrid is the thing to test: our map entries keep working and only the display class comes from the driver floppy.

## What to adopt

In order of value to us:

1. **Probe a virtual hardware-support floppy on the blank-disk route.** Give the firmware an ARC floppy component backed by a small image holding our `txtsetup.oem`, and see whether `setupldr` offers it under Other for the display class and whether text mode then writes `InstalledDisplayDrivers`. If it does, the blank disk reaches a desktop with a display driver of ours. It needs a driver to serve the image as a floppy during the copy phase; entii, maciNTosh and powermac-nt-hal each wrote one inside a storage or input driver. Rate the result as observed only when a run shows it.
2. **Order the display driver list ours first and a generic driver after it** in the `Config` line of every display entry, as pappadf's fix does with `framebuf` and `vga`, so a failure of the board driver falls back to one that cannot stop at 0xC0000143. The PowerPC CD has `framebuf.dll`; whether the MIPS CD does is unchecked. Read what our `Config` lines write today before changing anything.
3. **Check the firmware against the ARC calls NT's loaders make.** Reproduce the call census in `2026-11-05-the-arc-firmware.md` with our firmware's call log and compare the variables, tree and descriptors it measured with `devarc` and the PROMs. Cheap, and it catches calls we stub that NT's loader or kernel really makes.
4. **Move [provenance](../provenance.md) to a row per borrowed fact** with origin, commit, licence, extent (verbatim, adapted, rewritten from reading) and date, required in the same commit as the code, with a list of what must never be used. Add a short `CONTRIBUTING.md` with the clean-room statement (no leaked Microsoft source consulted; a contributor who has seen it cannot touch the files it would inform). We need this before we publish; pappadf's wording is a ready model.
5. **Write the public README like theirs.** A caution box at the top (experimental, emulator only, Setup formats disks, no warranty, no hardware tried); what works and what does not yet, per machine; the user brings an NT 4.0 MIPS CD and, where needed, an SGI PROM image; every Setup screen and key with a screenshot of each; a trademark and non-affiliation paragraph; and a short statement of how AI was used, if the owner wants one.
6. **Keep each release's documentation at a fixed address.** powermac-nt-hal publishes `vX.Y/` pages from the tag so an old release's HOWTO stays readable. Our per-release archives already have `SHA256SUMS` and a scan for Microsoft and SGI files (`tools/release`), which is stricter than their check. Add the byte-identical rebuild check; I did not find one in `tools/release`.
7. **Verify structure layouts against shipped binaries.** Our `nt-bindings` crate asserts sizes; pappadf's `check-nt-layouts.py` additionally checks each layout against instruction patterns in the real kernel and class drivers, and states what each row proves. Worth doing for the structures our HALs and Rust drivers share with NT 4.0 MIPS.
8. **Record the hive and image pitfalls where a future author will see them:** NT 4.0 rejects `lh` subkey lists in a hive; NT checks driver image checksums (PowerPC projects hit `STATUS_IMAGE_CHECKSUM_MISMATCH`); Setup copies and checksums a file over the length the CD's directory record claims, so never replace a stock file under its own name (we already follow this). Mark which were seen on PowerPC only.

## What not to do

- Do not vendor DDK or SDK headers, import libraries or Microsoft compilers (entii, Absolucy's fork), and do not ship Microsoft redistributables (entii's DirectX bundle).
- Do not build from, depend on or link users to leaked source (PINT, PiXPSP1).
- Do not distribute preinstalled Microsoft disk images or patched Microsoft ROMs (the QEMU guides).
- Do not copy code from these GPL projects into our BSD-3 tree. Our rules treat Linux drivers as facts only ([AGENTS.md](../../AGENTS.md#sources)); treat these projects the same way and log what we take.

## Not established

- Which kits lemu actually releases and what is in them.
- The origin and licence of `NTPROM.RAW` and the Magnum ROM.
- Whether any of these projects has run on hardware beyond its README's statement; only Absolucy's fork, PINT and entii claim it, and I did not test the claims.
- Whether the MIPS `setupldr` treats a floppy in the ARC tree like the PowerPC loaders do (item 1 above is the probe).
- The contents of `newlib-arc`.

## Sources

Pinned to the commits read. GitHub paths are under the repository's root.

| Project | Link | Commit read |
|---|---|---|
| entii-for-workcubes | https://github.com/Wack0/entii-for-workcubes | `1619ca67`; release `v20250329` |
| maciNTosh | https://github.com/Wack0/maciNTosh | `f3ea80d8` |
| maciNTosh-bandit | https://github.com/MCJack123/maciNTosh-bandit | `bafef574` |
| maciNTosh fork | https://github.com/Absolucy/maciNTosh | `d418c467` |
| powermac-nt-hal | https://github.com/pappadf/powermac-nt-hal, `PROVENANCE.md`, `CONTRIBUTING.md`, `docs/STORY.md`, `docs/2026-11-05-the-arc-firmware.md`, `tools/README.md`, `.github/workflows/release.yml`; pull request 1 | `cf3aa449` |
| PINT | https://github.com/tenox7/PINT | `35d70e14` |
| PiXPSP1 | https://github.com/danifunker/PiXPSP1 | `682d003f` |
| LiberNT-OFW | https://github.com/RetroSoftwareRepository/LiberNT-OFW | `ff65b0a0` |
| lemu | https://github.com/tenox7/lemu, `machines/rm200/cirrus-1280/README.md`, `machines/rm200/release/README.md` | `5474648` |
| peppc | https://github.com/Wack0/peppc | `0345fd3a` (README only; not used) |
| WoWMIPS | https://github.com/x86matthew/WoWMIPS | not pinned |
| newlib-arc | https://github.com/hpvb/newlib-arc | not read |
| QEMU Magnum guides | https://blog.tmm.cx/2022/06/11/running-windows-nt-4-mips-on-qemu-in-3-easy-steps/ · https://virtuallyfun.com/2021/11/10/revisiting-windows-nt-4-0-mips-on-qemu/ · https://gunkies.org/wiki/Installing_Windows_NT_4.0_on_Qemu(MIPS) · https://computernewb.com/wiki/How_to_install_Windows_NT_on_MIPS_in_QEMU · https://betawiki.net/wiki/Draft:Installing_Windows_NT_on_MIPS (not fetched; the site refused the request) | as fetched 2026-12-21 |
| Press | https://www.theregister.com/on-prem/2024/07/17/windows-nt-on-a-whole-new-platform-powermac/1553890 · https://wiibrew.org/wiki/Entii-for-workcubes | as fetched |
| ReactOS | https://reactos.org/wiki/SGI_320/540 | Wayback 2026-11-22 |
