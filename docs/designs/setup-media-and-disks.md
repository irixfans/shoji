# Setup, install media and disks: installing NT on an SGI machine, and sharing the machine with IRIX

Status: design of 2026-11-25, brought up to date on 2026-11-30 against shoji `main` `9299e33b`, the notebooks and the [machine status pages](../status/README.md). Unattended Setup is built and has run in emulation on the Origin 200, Origin 2000, Indy and O2 (sections 2.1 and 6.1). The O2's dual-order image boots both ways ([notebook](../notebooks/windo2.md)) and the Origin 300 returns to IRIX through `OSMODE`, the interim page variable that [D-0039](../decisions/D-0039-os-type.md) replaces with `os_type` ([status](../status/ip35-origin-300.md)). Not built or not recorded: the interactive route, the NT window, the dual-boot checks, and Setup on the Octane, Indigo2, Origin 300/350, Fuel and Tezro. Not independently reviewed. Every "observed" is a result in a notebook, a run of an emulator check, or a reading of the shipped NT 4.0 Workstation CD (build 1381, an archive.org copy of the retail disc, sha256 `56023bbc186c52ae…`; `SETUPLDR` sha256 `2b0b64ea87d69090…`, the same loader the earlier notes hash). Emulator results are results of that model, not of hardware. Names (the OEM disk's label, tag files, `ComputerType` strings) are placeholders until the OEM CD builder chooses them in step 2 of the [install rework](../plans/program.md#the-install-rework); they are not waiting on the owner.

Owner decisions in force ([D-0022](../decisions/D-0022-os-choice-is-the-latch.md), [D-0023](../decisions/D-0023-two-disks-baseline.md), [D-0024](../decisions/D-0024-sdz-mods-leveraged.md)): two disks are the baseline every machine supports; an NT disk inside the SGI volume header is the stretch goal (section 4.5), as a RAW partition now and a volume-directory file explored (4.5.10); the OS choice is sticky, set through the PROM's own `setenv`, and a live view of the byte-order latch, not a stored copy (section 5.1); on the O2, `setenv` starts the switch through an extended sdz-mods emulator ([authentic-firmware, section 11.8](authentic-firmware.md#118-o2-choosing-the-byte-order-from-the-running-machine)); the O2 and Indy PROM parts may be replaced. On the reflashable Origin and Onyx machines the user's control is a `boot ... nt` switch and a Return to IRIX menu item instead ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md)), and the variable is named `osmode` ([D-0001](../decisions/D-0001-shoji-repository-and-port-names.md)).

Ratings are the six of QEMU's SGI manual pages: established, observed, software expectation, inferred, approximation, unknown.

This is the "Setup and install media" and "dual-boot disk layout and NT boot store" gap in [prom-rebuilds](../plans/prom-rebuilds.md#design-gaps). It follows
the [replan's NT Setup section](../plans/replan.md#5-nt-setup), the [unattended Setup probe](../research/setup-unattended-probe.md) and the dual-boot
design in [authentic-firmware](authentic-firmware.md#11-two-firmwares-in-one-flash).

## Summary

- **Setup works unattended on four machines, in emulation.** The Origin 200 (one pass on 2026-11-25, 640 x 480 on QEMU's VGA card, no RAD4, no network), Origin 2000 (one node; two nodes 3 of 3 on 2026-11-28), Indy (three runs on 2026-11-28) and O2 (2026-11-29, R5000 module) reach the installed desktop from the NT CD ([status pages](../status/README.md)). Not run: Octane, Indigo2, Origin 300/350, Fuel, Tezro. The path is Microsoft's own OEM preinstall: an answer file, an OEM set under `$OEM$\TEXTMODE`, and a local source staged on the target disk. The authentic interactive route (the "Other" entry on the computer list, an OEM disk in drive A:) cannot work on these machines as they are: NT's text-mode kernel reads `\device\floppy0`, and the replan found no ISA floppy controller on them (inferred).
- **Media.** The user brings the stock NT 4.0 MIPS CD. We publish only our HALs, drivers, `txtsetup.oem`, `oemsetup.inf` files and the answer file. One OEM tree is
  the source for every delivery form. Recommended: a private overlay CD made by a host tool (what exists), later an OEM-only image that the ARC layer merges over
  the unmodified CD, so a user never writes into Microsoft's disc.
- **Disks.** Baseline, decided: two disks, one per OS, with a HAL guard so NT never writes a label disk. Stretch goal (section 4.5): the NT disk lives inside the SGI label as a complete, position-independent NT disk image, a RAW partition (chosen now) or a volume-directory file (promoted only if the measurements of section 4.5.10 pass on the shipped IRIX tools). A hybrid sector 0 is rejected (section 4.2). By a reading of the shipped kernel, not a run, it can match the loader's disk when sector 0 is a label, under three conditions (section 4.5.3). Every check so far has one disk, which the kernel accepts without matching, so a label disk plus an NT disk is the first real test.
- **Boot variables and the OS choice.** The two OSes use the same names with different meanings, so each build keeps its own set (section 5). Today NT's HAL writes the Origin 200's shared NVRAM fields, which would overwrite IRIX's `OSLoader`; that must end before dual-boot. The OS choice is one variable that is a live view of the platform's latch, sticky, set with `setenv` and read back with `printenv` (section 5.1). Setup restarts twice and needs the stickiness.
- **Acceptance.** A per-machine `<machine>-setup` check shaped like `origin200-setup`, plus a proof of the installed system and an assertion that a second, SGI-labelled disk's sector 0 is untouched. One dual-boot check per machine with our PROM; the O2 is the only one that can have it first. The window has its own tests (section 4.5.9).

## 1. What the shipped CD looks like

Read from the retail disc image with `xorriso` (read-only listing and file extraction), `strings`, and a Capstone disassembly of the kernel for section 4.5.3. No source was opened.

| Fact | Rating |
|---|---|
| One ISO 9660 disc for all four NT architectures. The root holds `ALPHA`, `I386`, `MIPS`, `PPC`, `DRVLIB`, `SUPPORT`, `LANGPACK`, `AUTORUN.INF` and the 6-byte tag file `CDROM_W.40`. The one El Torito image is for the BIOS platform, so every ARC machine starts a program from the firmware | observed |
| `\MIPS` holds 2,747 files in this copy (an earlier note counted 2,769 in another copy). The ones that matter: `SETUPLDR` (MIPS little-endian ECOFF, 404,992 bytes, names not stripped), `OSLOADER.EX_` (a Microsoft cabinet), `ARCINST.EXE`, `TXTSETUP.SIF` (129,510 bytes), `SETUPDD.SYS`, `SETUPP.INI`, `DOSNET.INF`, `LAYOUT.INF`, `WINNT32.EXE`, `I8042PRT.SYS`, `ATDISK.SYS` and 15 HAL DLLs | observed |
| There is no `WINNT.EXE` in `\MIPS` (the DOS installer is x86's, inferred; `DOSNET.INF` is there as on every architecture). The MIPS equivalent of floppyless staging is `WINNT32.EXE /b`, which runs inside an already installed NT, writes `\$WIN_NT$.~LS` and sets the firmware variables `SYSTEMPARTITION`, `OSLOADER`, `OSLOADPARTITION`, `OSLOADFILENAME`, `OSLOADOPTIONS`, `LOADIDENTIFIER`, `AUTOLOAD` and `COUNTDOWN` (strings of the shipped `WINNT32.EXE`). It cannot start from a blank disk | observed (strings), inferred (that it needs a running NT) |
| `TXTSETUP.SIF` carries 29 `[Map.Computer]` lines, 18 `[Hal]` entries that share 15 HAL DLLs, and `[Computer]` display names for NEC, Siemens Nixdorf, DeskStation, NeTpower, Jazz and PICA machines. So makers' HALs did ship on the retail disc, and a later machine needed an OEM disk. None of its patterns (`*Jazz`, `*Duo`, `*R94`, `*R96`, `*R98`, `*TYNE`, `*Orion`, exact strings) occurs in `SGI-IP22`, `SGI-IP27` or `SGI-IP32` | observed |
| `[SourceDisksNames.mips]` names the tag `\cdrom_w.40` and the subdirectory `\mips`: Setup identifies the disc by that tag, so an overlay must keep it | observed |
| `SETUPLDR` carries the OEM code: the strings `ForceOemHal`, `ForceOemScsi`, `OemPreinstall`, `$OEM$\TEXTMODE`, `winnt.sif`, `txtsetup.oem`, `computertype`, `massstoragedrivers`, the floppy path form `multi(0)disk(0)fdisk(%d)` and the prompts "Setup could not determine the type of computer you have…select 'Other' if you have a device support disk provided by your computer manufacturer", "Please insert the disk labeled 'Manufacturer-supplied hardware support disk' into Drive A:" and "To specify additional SCSI adapters… press S". Its messages also name a floppy, a keyboard, a SCSI port and a video driver as always loaded | observed (strings; the probe observed the CD-root `$OEM$\TEXTMODE` and `\MIPS\WINNT.SIF` paths in a run) |
| `SETUPDD.SYS`, the text-mode kernel component, opens `\device\floppy0\txtsetup.oem` and `\device\floppy0` repeatedly, and also knows `OemPreinstall`, `$OEM$\TEXTMODE`, `floppyless`, `MsDosInitiated` and `oem%s%02d.inf` (an OEM `.inf` copied into the system's `inf` directory) | observed (strings) |

What this says about authenticity. A MIPS OEM's Setup was the disc plus, for hardware that was not on the disc, a floppy:

1. The firmware starts `cd:\mips\setupldr` (a menu entry or `boot -f`), after `arcinst` makes a small FAT system partition.
2. `SETUPLDR` matches the firmware's root identifier against `[Map.Computer]`. On no match it shows the computer list and "Other (requires an OEM driver diskette)".
   Choosing it reads `txtsetup.oem` and the HAL from the floppy found as `multi(0)disk(0)fdisk(n)`. `S` does the same for a mass-storage driver.
3. Text-mode Setup needs the diskette again when it copies the HAL and drivers (the `\device\floppy0` reads above).
4. A network adapter or other Control Panel item comes from an `oemsetup.inf` on the same kind of disk in GUI mode; `txtsetup.oem` covers only what text mode needs
   (computer, mass storage, display, keyboard, mouse).

Unknown here: that this is exactly the prompt order on an interactive MIPS install (the screens above were read from strings, not run on an SGI stage).

Display, from the shipped `SETUPLDR` and `SETUPDD.SYS` (disassembly, 2026-11-26) and one run
([notebook](../notebooks/shared.md), Setup fixes): `SETUPLDR` finds the display by walking the tree for display controllers, takes the one on the console's
path (else the last) and looks its identifier up in `[Map.Display]`, as a substring when the map value starts with `*`. A miss always opens the menu
("Setup could not determine the type of video adapter", the retail entries and "Other"); the loader's HAL and mass-storage prompts skip their menu when the
answer file names an OEM entry, the video prompt has no such case. "Other" reads `txtsetup.oem` from a floppy found as a floppy peripheral under a disk
controller. `SETUPDD.SYS` reads `[DisplayDrivers]`, `[KeyboardDrivers]` and `[PointingDeviceDrivers]` with `= OEM` entries from `$OEM$\TEXTMODE\txtsetup.oem`, but
only after the loader has loaded a display driver. So an OEM display entry cannot be unattended, and the interactive one needs a floppy device. | observed
(one run: the real controller `SGI-CRM, Rev B/C` alone gave the menu on the O2) and read from the disassembly

The OEM display entry that does work, observed on the Indy (iris `indy/nt`, 2026-11-28, [notebook](../notebooks/windy.md)): with the stand-in in place the loader has a display driver, and text mode then honours `[DisplayDrivers] "..." = OEM` in `winnt.sif` against a `[Display]` entry of `txtsetup.oem`. It copies the entry's `driver` and `dll` files to `system32\drivers` and `system32` and makes the service (system start, group Video), but no `Device0` key: the entry's `[Config]` lines write `Device0\InstalledDisplayDrivers`, and without them Win32 stops at `DISPLAY_DRIVER.DLL` (STOP c0000143). GUI mode then sets the stand-in service (`Jazzg364`) to disabled, so the installed system runs our miniport and DLL by their own names. GUI mode's own route, `[Display] InstallDriver`, `InfFile` and `InfOption` in `winnt.sif`, was tried first and does not install anything unattended: `InfFile` is a file name under `$OEM$\DISPLAY` of the source (`D:\$WIN_NT$.~LS`), `InfOption` is the model's description in that INF, and the install it makes registers the service disabled (Start 4) without copying files; `ConfigureAtLogon = 1` instead shows Display Properties at first logon. So an OEM display entry belongs in text mode, with the stand-in kept for the loader.

## 2. NT Setup, per machine

### 2.1 What works today

The chain on the Origin 200, observed in `tools/bootcheck/boot origin200-setup` (QEMU sgi-origami `fcb8415d77e`, 128 MiB, ISP1040 with the disk at target 1 and the
CD at target 4, QEMU's VGA card; passed once, 2026-11-25, boot log and screens in the [shared notebook](../notebooks/shared.md)):

1. The ARC stage finds no disk holding an NT system and a 2048-byte-sector device holding `\mips\setupldr`, and sets `OSLOADER` to it with `AutoLoad`. The CD's target
   number is not fixed: the stage scans every CD-sized device for the file. The system partition defaults to the first hard disk's partition 1.
2. `SETUPLDR` reads `\MIPS\WINNT.SIF` (from the directory it was loaded from) and `\$OEM$\TEXTMODE\` (from the disc root), loads our HAL as the OEM HAL and
   stock `atdisk.sys`, `vga.sys`, and our `ioc3kbd.sys` under the name `i8042prt.sys`.
3. Text mode reads from the local source on D:, copies files, writes the boot variables through `HalSetEnvironmentVariable` and restarts.
4. GUI mode runs unattended, restarts, and the installed system boots to the logon dialog and the desktop.

The answer file's keys, each found by a failure in the probe, are the contract of this route:

| Key | Why |
|---|---|
| `[data] MsDosInitiated = "1"` and a `\$WIN_NT$.~LS` on the target disk | without them unattended Setup reads a NULL target partition and stops with 0x3B |
| `[Unattended] OemPreinstall = yes`, `ComputerType = "<name>", OEM` | the OEM HAL; `[MassStorageDrivers]` takes `"<name>" = OEM` for a driver. Each item needs its own line |
| `NoWaitAfterTextMode = 1`, `OEMBlankAdminPassword = 1`, `ProductId` under `[UserData]` | no key after text mode, no password page, no CD-key page |
| the disk's CHS fields are `arcinst`'s (64 heads, 32 sectors) | a table made with 255 heads made Setup demand a reboot |

The local source is `winnt.exe`'s staging done on the host: `\$WIN_NT$.~LS\MIPS` (the CD's `\MIPS`), `KBDUS.DLL` beside it, and the OEM files under
`\$WIN_NT$.~LS\$OEM$\TEXTMODE`. [`tools/ntsetup/prepare`](../../tools/ntsetup/prepare) builds `setup.iso` (the user's CD with our files overlaid) and `disk.raw`
(an `arcinst`-style layout holding the staged tree). Both hold Microsoft's files and stay private.

What does not work yet on the Origin 200, from the notebooks: `arcinst` run on an SGI stage (the disk is laid out offline), the restart into autoboot by firmware rather than by the stage (the emulator's run script flips the CPU back to little-endian each restart), the RAD4 as Setup's display, the IOC3 Ethernet from the answer file's network section, the interactive path and the HAL choice screen. The stage names the display controller `S3` so Setup maps it to stock `vga.sys`; that is a stand-in for QEMU's VGA card, not an SGI display. The Indy and O2 install their own display drivers through the OEM entry (section 1; [Indy](../status/ip22-indy.md), [O2](../status/ip32-o2.md)).

### 2.2 What each machine's stage or PROM must offer

The ARC stage is the same code on every machine (`crates/arcfw`); what differs is how it starts and what it finds. Setup needs the same six things everywhere:

1. A CD that `SETUPLDR` is read from, as `scsi(c)cdrom(t)fdisk(0)\mips\setupldr`. The CD's peripheral is the floppy-disk type under a CDROM controller (observed in the
   Jazz trace). Our stage emits that; SGI's own PROM does not (its builder gives a CD a disk peripheral), so a PROM-hosted layer must too.
2. ISO 9660 and FAT readers over byte-granular raw reads, and `partition(0)` as the whole disk. SGI's PROMs show no sign of reading either (binary scan of the O2 PROM).
3. A root identifier that `[Map.Computer]` does not match and an OEM entry that names it: `SGI-IP22`, `SGI-IP27`, `SGI-IP32`, one per board ([D-0005](../decisions/D-0005-one-arc-identifier-per-board.md)).
4. A configuration tree Setup can complete on: SCSI adapter with the identifier `[Map.SCSI]` maps, a display controller whose identifier `[Map.Display]` maps, the
   keyboard (`PCAT_ENHANCED`) and mouse (`PS2 MOUSE`) nodes. Without them Setup stops with 0x3B or asks for a video adapter (observed).
5. Boot variables that persist across Setup's two restarts and that `HalSetEnvironmentVariable` writes (section 5).
6. A restart that comes back little-endian by itself (the latch; the emulator's property today).

| Machine | Starts Setup how | Finds the CD and the disk how | Status | What is missing |
|---|---|---|---|---|
| Origin 200 (IP27, QEMU) | stage autostarts `\mips\setupldr` when no disk holds NT | any 2048-byte device with `\mips\setupldr`; first 512-byte disk with an MBR partition 1 (observed: CD target 4, disk target 1) | observed, one pass | RAD4 display, IOC3 network, `arcinst` on the stage, firmware-driven restart |
| Origin 2000 (IP27, one and two nodes) | same stage | same, behind each BaseIO ISP1040; the second node's RAM is offered as a second block | observed: `origin2000-setup` and `origin2000-mp2-setup` pass (2026-11-28, [status](../status/ip27-origin-2000.md)) | nodes beyond two (not run); otherwise the Origin 200's set (one board identifier) |
| Indy, Indigo2 (IP22/IP24, iris) | the stock PROM autoloads a big-endian stub from the volume-header disk; the stub stages the layer, which runs the same autostart | the layer's WD33C93A code; iris models a Sony CD-ROM at target 4 and the design puts the volume-header disk at 1 and the NT disk at 2 | observed: `indy-setup` passes on iris `indy/nt`, installing `newport.sys` and `newport.dll` ([notebook](../notebooks/windy.md), 2026-11-28) | the desktop checks still boot Jazz-made disks; a firmware-driven restart is the PROM hook's |
| O2 (IP32, QEMU O2 branches) | the rebuilt PROM's Start System copies the `o2prom` segment and calls it; or the stand-alone stage | the PROM's own SCSI layer (`dksc` unit code) on two AIC-7880 controllers; no SGI label needed | observed: `o2-setup` passed 2026-11-29 on the R5000 module ([status](../status/ip32-o2.md)) | Setup at 16 and 32 bits; no R10000 Setup run is recorded |
| Octane, Octane2 (IP30, QEMU) | the stage replaces the PROM | ISP1040s on the Bridge slots | not run | emulator-only ([D-0013](../decisions/D-0013-octane-emulator-only.md)); the set is the Origin 200's with the IP30 identifier |
| Origin 300/350, Fuel, Tezro (IP35) | the stage | the ISP1040 option card on head E, which the desktop checks already boot from; the IO-8's own SCSI is not driven | not run: `origin300-setup` exists with no recorded run ([status](../status/ip35-origin-300.md)) | a `ql12160.sys` for the onboard parts (driver names, [D-0004](../decisions/D-0004-driver-names-are-device-names.md)) |

A rebuilt PROM that hosts the layer also needs, for Setup: a menu entry or `boot -f` form that runs a CD path, and `arcinst` as a runnable program on the
CD (it uses 19 ARC calls and writes the partition table through `partition(0)`, which on our layer is the whole disk; see section 4 for why that matters with a
label disk).

### 2.3 The OEM set

One OEM tree per machine family, keyed to the ARC identifier (replan, kept). It is what a MIPS OEM's disk held:

| File | Role | Per family |
|---|---|---|
| `txtsetup.oem` | `[Disks]`, `[Computer]` (the HAL), `[scsi]` (mass storage), `[Display]`, `[Keyboard]`, `[Mouse]`, `[Files.*]`, `[Config.*]`, `[HardwareIds.*]` | IP27 today: one HAL entry, `SGI_IP27`, display name "SGI Origin 200 (IP27)" |
| the HAL | the computer entry, copied as `hal.dll` | `origint.dll`; the other families' HALs from their designs |
| drivers | text mode: mass storage, keyboard and mouse port, display miniport | stock `ql10wnt`, `aic78xx`, `i8042prt` (Indy) stay stock where they work ([D-0006](../decisions/D-0006-stock-drivers-stay.md)); ours: `ioc3kbd`, `macekbd`, `wdhpc3`, `gbe`, `newport`, `rad4` |
| `oemsetup.inf` and files | GUI mode "Have Disk" items: network adapters (`ioc3net`, `macenet`, `seeq8003`, `bcm570x`). A display is a `txtsetup.oem` entry instead (above); the GUI-mode display INF route installs nothing unattended | one `oemsetup.inf` per adapter driver in `drivers/<name>/`; the Indy and Indigo2 answer sets install `seeq8003`'s from `$OEM$\NET\SEEQ8003` |
| the tag file named by `[Disks]` | what Setup looks for when it asks for the disk | `\origint.tag`; whether it is checked in the preinstall path was never varied (unknown) |

Superseded by [oem-driver-install, section 3.3](oem-driver-install.md#33-the-oem-setup-cd): the OEM Setup CD removes the stand-in `I8042PRT.SYS`, so the overwrite below is not the design.

Two limits of today's set. The keyboard driver the loader needs is replaced on the CD copy (`I8042PRT.SYS` is overwritten) because the loader loads that file by
name whatever the machine has; no OEM entry for it was tried (unknown). That is the one place the overlay changes a Microsoft file. The probe could also not tell
whether `[Keyboard]` and `[Mouse]` entries are honoured from `$OEM$\TEXTMODE` (`[Display]` is not usable there, see section 1); only the HAL and the mass-storage driver were varied.

## 3. Install media

### 3.1 What a user needs

1. NT 4.0 Workstation for MIPS, build 1381, the user's own CD or image. The prepare tool checks the files it depends on by hash, not the image (two different
   images of the disc were seen, with the same `SETUPLDR`): `\MIPS\SETUPLDR`, `\MIPS\TXTSETUP.SIF`, the tag `CDROM_W.40`. Server, service packs and other languages are untested (unknown).
2. Our OEM set (published): the HALs, drivers, `txtsetup.oem`, `oemsetup.inf` files, `winnt.sif`.
3. A way to make the target disk's local source (the unattended route only).
4. A machine with the CD and the disk or disks attached. For a real machine the user burns the CD and writes the disk image with `dd`; whether an SGI SCSI CD-ROM
   reads the overlay's level-1 ISO 9660 names the way QEMU's does is unknown.

### 3.2 Delivery forms

All forms are built from the one OEM tree. Redistribution follows the replan's ruling: published artifacts contain none of Microsoft's files, and disk and CD images
made from the user's disc stay private (screenshots and transcripts may be published).

| Form | What the user holds | Works with | Verdict |
|---|---|---|---|
| A. OEM floppy image: a 1.44 MB FAT12 image of the OEM tree (the authentic OEM disk) | the stock CD plus the image | the interactive route, if `fdisk(n)` and `\device\floppy0` exist (section 3.3) | the right artifact for the HAL choice screen; unusable until a floppy is faked. Size of our set against 1,474,560 bytes not measured |
| B. Overlay CD: the user's CD copied with our files laid over it by `xorriso` (what `tools/ntsetup/mkiso.sh` does) | one private ISO | the unattended route today | **works now.** Writes our files into a copy of the disc; private, so within the licensing rule |
| C. OEM-only CD or disk, merged by the ARC layer over the unmodified CD | the stock CD plus a small image (an ISO with `\MIPS\WINNT.SIF`, `\$OEM$\TEXTMODE`, `\MIPS\I8042PRT.SYS`) | the unattended route | **recommended next.** Needs an overlay in the layer's ISO reader (the layer's own code, so no PROM change). The kernel phase reads the local source, not the CD, so Setup never needs the merged view (inferred from the probe's trace of `setupdd` paths) |
| D. Files carried in the PROM or stage image | nothing extra | either | rejected: flash is spent (IP27 has 8,752 free bytes; the O2's dual layout leaves about 156 KB) |
| E. `WINNT32.EXE /b` staging from a running NT | a prior install | upgrades and reinstalls | the authentic upgrade route; useless on a blank disk |

Form C is superseded by [oem-driver-install, section 3.3](oem-driver-install.md#33-the-oem-setup-cd): the stand-in files and the ARC layer's overlay of an OEM-only image are removed, and form B, with `TXTSETUP.SIF` extended, is the product's CD.

The local source (`$WIN_NT$.~LS`, about 75 MB from the CD plus the OEM set) is the other half of the unattended route. Today a host tool writes it into the disk image.
A user with a real disk needs the same image written to it. Staging it from the stage itself would mean a FAT write path and a format in `ntarc`, which has FAT readers only
(`fat.rs` reads; the NVRAM and flash writers are separate): not designed here. Whether `SETUPLDR` started from the disk (a `$WIN_NT$.~BT` directory, as `winnt32 /b`
arranges) would find `winnt.sif` and `$OEM$` without any CD overlay is the probe's own open question (unknown).

### 3.3 The authentic interactive route and what it would take

Superseded by [oem-driver-install, section 3.3](oem-driver-install.md#33-the-oem-setup-cd): the OEM Setup CD removes the stand-in display and keyboard files and the virtual floppy, "neither is needed"; what follows is the earlier analysis.

The shipped route needs a diskette twice, so it needs two things on an SGI machine:

- In `SETUPLDR`: an ARC floppy node `multi(0)disk(0)fdisk(0)` that our layer serves from a file (the OEM image on a CD, or an image file on a small FAT disk). The layer
  owns its tree, so this is a node and a reader (inferred).
- In the text-mode kernel: a device named `\Device\Floppy0` serving the same image, because `setupdd.sys` reopens the disk. The loader always loads a driver called
  `floppy.sys` from the CD, so a stand-in under that name on the overlay CD could serve it, the way `ioc3kbd` stands in for `i8042prt`. Whether `setupdd` accepts a non-floppy
  device object behind that name is unknown, and the image would have to reach the driver from the loader (loader block memory) or from the CD.

This is also the only way to drop the stand-in display: the loader's video menu cannot be answered from `winnt.sif` (section 1), so the stages name a stand-in display until it exists. A text-mode OEM display entry installs our driver today (section 1), with the stand-in kept for the loader.

Until that is built, the HAL choice screen is not reachable. The owner decides whether it is worth building (section 8). A cheaper approximation of the experience is
a `winnt.sif` with only `OemPreinstall = yes`: whether Setup then stays interactive for everything else with the HAL already chosen was not tried (unknown).

## 4. Dual-boot disk layout

### 4.1 What each reader actually parses

| Reader | What it reads at sector 0 and beyond | Source |
|---|---|---|
| Stock PROMs (IP22/24, IP27, IP32, IP35) | the volume header's magic `0x0be5a941` at three sites in the O2 image; no sign of the MBR signature `0xaa55`, FAT, ISO 9660 or EFS in a byte and immediate scan. Files come from the header's directory or the network. The O2 derives `SystemPartition` and `OSLoadPartition` from the first disk carrying the magic. A disk without it gets "no volume header on device" | observed in the O2 image ([arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md)); that no other magic is computed at run time is inferred, as is the same for the other PROMs |
| IRIX (kernel, `fx`, `dvhtool`, `mkfs`, `sash`) | the volume header: 512 bytes, magic, root and swap partition numbers, a 16-byte boot file name, device parameters, a 15-entry volume directory (name, start block, byte count), a 16-entry partition table (blocks, first block, type) and a checksum word chosen so the sum of all 128 words is zero. The header file says the formatters, partition builders `fx`, `dvhtool` and `mkfs`, and the drivers all manipulate it | established (dvhtool's `dvh.h` in the Library, commit `f0f9d16c`; the field offsets are computed below) |
| Linux (reference parser) | the same layout: magic, a checksum over the whole 512 bytes, then every partition entry with a non-zero size becomes a partition | established (Linux `block/partitions/sgi.c`) |
| `dvhtool` (public Linux port) | opens the disk, reads 512 bytes, refuses a bad magic or non-zero checksum, edits fields, and writes the whole 512-byte structure back after recomputing the checksum, so unknown bytes such as the fill word survive. Adding or removing a volume-directory file reads every file into memory and rewrites all of them back to back from block 4 of partition 8; `vd_lbn` counts 512-byte blocks from the start of the disk | observed (dvhtool `dvhlib.c`, commit `f0f9d16c`); SGI's own `dvhtool` was not read |
| `SETUPLDR`, `OSLOADER`, `ARCINST` | everything through ARC calls. `Open(partition(n))`, `Seek`, `Read`; they parse FAT, NTFS and ISO themselves over raw reads. `OSLOADER` reads sector 0 of `partition(0)`, checksums it and records the signature at offset `0x1b8` | observed (Jazz trace, [arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md)) |
| The NT kernel and `disk.sys` | the MBR through the HAL: the three partition routines `IoReadPartitionTable`, `IoSetPartitionInformation` and `IoWritePartitionTable` are HAL exports that shoji's HALs forward to `HalDispatchTable`, whose defaults are the kernel's own. A HAL can therefore replace them. The kernel's own call to `IoReadPartitionTable` goes through the HAL's export, and the code that names boot disks reads physical sector 0 itself (section 4.5.3) | observed (the shipped HAL export list, shoji's `exports.rs`, and a disassembly of build 1381's `NTOSKRNL.EXE`), inferred that the kernel's default is the plain MBR |
| `setupdd.sys` partition screens | the disk's layout through the same calls, and it writes a new table when the user creates, deletes or formats | inferred |

Sector 0, byte by byte (computed from the structure above and the MBR layout: 440 bytes of code, a 4-byte disk signature at 440, entries at 446 to 509, `0x55 0xaa` at 510):

| Bytes | SGI label | MBR |
|---|---|---|
| 0 to 3 | magic | boot code |
| 4 to 311 | root, swap, boot file, device parameters, volume directory | boot code (to 439) |
| 312 to 431 | partitions 0 to 9 | boot code |
| 432 to 443 | partition 10 (IRIX's whole-disk slot by convention, type 6 in `dvh.h`; the slot convention was not read here): blocks, first block, **type at 440 to 443** | **disk signature at 440 to 443** |
| 444 to 455 | partition 11 | two reserved bytes, then **entry 1** from 446 |
| 456 to 503 | partitions 12 to 15 | entries 1 (to 461), 2, 3 and most of 4 |
| 504 to 507 | **checksum** | entry 4's start and size bytes |
| 508 to 511 | fill | entry 4's last bytes and the signature `0xaa55` at 510 |

### 4.2 The options

**A. Two disks.** One SGI-labelled disk for IRIX and one MBR disk for NT. Each OS's tools see their own disk's sector 0 only.

- Stock PROM and IRIX: unchanged. The NT disk has no magic and is skipped.
- NT side: the layer and `SETUPLDR` read the MBR disk as today. The risk is the other direction. NT sees the label disk as a disk with no MBR; its tools would offer
  that disk's whole size as unpartitioned space and could write an MBR over the label (Setup's partition screen, Disk Administrator's offer to write a signature). The second
  claim is a recollection of NT 4's behaviour, not read here (inferred). The guard: our HAL's partition-table hook recognises the label magic and reports the disk as one
  foreign partition with no free space, and refuses a write. That hook is the same code option B needs, so it is not a cost that separates the options.
- Cost: a second disk. How many internal bays each machine has is not established here.
- Observed precedent: the Indy design already uses a volume-header boot disk and a separate MBR disk (windy design, section 7.1).

**B. An NT disk inside the label (the "window"), designed in section 4.5.** The label has one raw partition holding a complete MBR disk; the layer and the HAL
read the partition table at the partition's first sector.

- Stock PROM and IRIX: a raw partition they ignore. IRIX tools that relabel the disk can move or free it (user error, not a parse conflict).
- NT side: NT never sees an MBR at sector 0, so the HAL reports the layout from the window. The kernel's disk matching, which looked like the blocker, works with a label
  at sector 0 under three conditions (section 4.5.3). The remaining costs are layer code, HAL code and a label builder, and one hazard: NT sizes free space from the disk's
  geometry, so the HAL appends hidden foreign partitions for everything outside the window.
- Benefit: one disk.

**C. A hybrid sector 0** valid as a label and as an MBR. Computed from the table above:

- Entries 1 to 3 of the MBR cover label partitions 11 to 15, which IRIX is assumed to leave unused (not established; Linux would treat any non-zero entry as a partition).
- NT's disk signature (440 to 443) is label partition 10's type word. IRIX's whole-disk partition conventionally has type 6, so either the signature is a constant (NT
  disks must be unique) or partition 10 changes (unknown for IRIX).
- Entry 4 would overlay the label checksum, so it must stay empty (type byte 0), leaving three primary entries (enough: one system partition and an extended partition).
- The checksum word is adjustable, so a valid label and a valid MBR can coexist at creation. They do not survive maintenance. NT's partition-table write rewrites all four
  entries and the signature, which zeroes the checksum bytes; any `fx` or `dvhtool` label write rewrites the unused partition words and fill (both inferred from how such tools work, not read). Either OS's ordinary partitioning
  destroys the other's table. A HAL hook could protect the NT side. Nothing can protect IRIX's.
- The NT partitions must also be covered by a label partition so IRIX does not allocate over them, which puts them back into a window anyway.

Verdict: C is the same work as B (the HAL hook, a covering partition) plus an unprotectable collision. Rejected.

### 4.3 Pick, per family

Owner decision: two disks is the baseline for every family; the window (section 4.5) is the stretch goal for every family. The table keeps the reasons.

| Family | Layout | Why |
|---|---|---|
| Indy, Indigo2, Indigo | two disks | the stock PROM stays until its rebuild; the stub already lives on a volume-header disk; the NT disk is a plain MBR disk (observed in the Indy checks) |
| O2 | two disks; the window is the first stretch candidate | the rebuilt PROM's layer needs no label on the NT disk (`o2prom` opens disks by the PROM's own unit code); a single-disk variant would suit a machine with one bay (the O2's count is not established here) |
| Origin 200, 2000, Origin 300/350, Fuel, Tezro | two disks | the stage is the only reader and sees every disk through the ISP; no stock-PROM parse is involved; two bays or an external disk are available on the chassis (not established per model) |
| Octane, Octane2 | two disks | emulator-only; same reasoning |

So every family gets the same layout, and the HAL guard is common. The window needs the same three pieces everywhere (HAL hooks, layer reader, label tool); families differ only in how the layer is reached.

### 4.4 What the rebuilt PROM's dual-boot menu needs from this

- **Classify disks by sector 0.** Label magic means an IRIX disk (and an NT disk too if it holds a window); `0xaa55` with a valid table and no label means an NT disk; neither means blank. The little-endian menu lists the
  disks that way, so the user sees which is which.
- **Never write a labelled disk.** `arcinst` and the layer's write paths refuse a disk whose sector 0 carries the label magic, and say why. The big-endian build keeps
  SGI's behaviour, which never writes the NT disk.
- **Menu entries.** "Start Windows NT" (the NT boot set), "Install Windows NT from CD" (`\mips\setupldr` found by scanning, section 2.2), "Run arcinst" (MBR disks only),
  "Start IRIX" (the switch; it is `setenv` of the OS-choice variable, section 5.1) and the command monitor with `boot -f` accepting `scsi(c)cdrom(t)fdisk(0)\mips\setupldr`.
  With the window (4.5): "Create NT disk in this IRIX disk" and "Repair NT window".
- **The NT disk is chosen by layout, not by number.** The layer scans for `\os\winnt40\osloader.exe` as the stage does today, so the NT disk's SCSI id does not
  matter and the O2 PROM's first-labelled-disk rule for IRIX stays untouched.
- **Nothing from the BE build.** The big-endian PROM ignores the NT disk because it has no magic, which is already what the stock PROM does.

### 4.5 The NT window in the SGI label (stretch goal)

The owner's stretch goal: NT inside the SGI volume header (dvh), designed properly, so one disk holds both systems and the stock PROM and IRIX tools still see only a label. "Inside the volume header" means inside the label's own structures.

#### 4.5.1 Where in the label: a RAW partition or a volume-directory file

Two placements fit: a RAW partition (chosen now) and a volume-directory file (explored, 4.5.10). The table compares them on what routine tools do to them.

| | P1, a RAW partition | P2, a volume-directory file |
|---|---|---|
| What | one label partition of type RAW (3, which dvhtool lists as "Data") with its own start and length | one directory entry (8-character name, start block, byte count) inside the volume header partition (type 0, slot 8) |
| Size ceiling | the free space outside IRIX's partitions; 16 slots | the volume header partition, which the published `fx` examples show at 2,835 to 4,096 blocks (about 1.4 to 2 MiB), so the window means a much larger header partition; the entry's count is a signed 32-bit integer; 15 entries shared with `sgilabel`, `sash`, `symmon`, `ide` and the `xlvlab` label files |
| Made after IRIX is installed | yes, in space IRIX left free | no: root starts where the header ends, so the header cannot grow in place. The window comes first |
| Public dvhtool, adding or removing any header file | untouched: it edits sector 0's fields and keeps the rest (observed) | reads every entry into memory, then writes all of them back to back from block 4 of partition 8 in slot order (observed). The window's size is the tool's memory need, and it moves whenever an earlier entry changes size |
| SGI's dvhtool | its `-v` operations act on the directory; the page leaves partitions to `fx` | the published page says that when free space in the header is fragmented the tool copies all files to the temporary directory and back, so it needs the window's size free there and may move it (established as published text; the allocation order is unknown) |
| `fx` | its standard layouts write a new partition table and warn that all data is lost, which drops a RAW partition outside the standard set (inferred from the examples); the expert mode keeps custom layouts | `label/create/directory` clears the directory, so the entry goes (established as published text); a standard layout resets the header to its default size (inferred from the examples) |
| Other writers of the header: `xlv_make` labels, the installer's copy of `sash` | none | unknown whether they pack or move other entries |
| Position stable under routine use | yes | no: a routine `dvhtool` add can relocate it. NT's per-disk records are keyed by a partition's absolute offset (inferred, a recollection of NT 4), so a move may change drive letters |
| Found how | scan the RAW partitions for an MBR and a table inside the partition (no name, no private type) | by name, the way the PROM and `sash` find every header file |
| What the stock PROM and `sash` show | an unmounted data partition | a file that lists beside `sash`, which `boot` would refuse to run (not checked) |
| IRIX-side save and restore | `dd` on the partition device | `dvhtool` `get` and `creat` copy the whole disk image to and from a file, within the memory and temporary-directory limits above |

**Choice now: P1, the RAW partition.** Routine IRIX tools never move it and never read it into memory, it can be made after IRIX is installed, and its size is only the free space. P2's
merits are real: it is found by name, it lives in the region IRIX already reserves for the header, and `dvhtool` gives IRIX users a file-level backup. Its costs are all in routine use:
a large entry is copied by every header edit, may be relocated, and needs the header partition enlarged before IRIX's partitions exist. Those costs are only partly measured (the
public tool's behaviour is read, SGI's is documented in two paragraphs, and `fx`, `xlv_make` and the installer are unknown), so the design does not dismiss P2. The window reader
takes a locator, and one locator is a RAW partition and the other a directory name (4.5.10). Build P1 first. P2 is promoted for a platform if the measurements in 4.5.10 pass on
the shipped IRIX binaries, and the Indy under the stock PROM, whose stub and layer already live in the header, is the first place to try it.

Rejected: a directory entry that only points at a RAW partition. Both dvhtools treat every entry with a non-zero length as a file inside the header: the public one reads it and writes it
back at its packed position, which would overwrite whatever the pointer named.

#### 4.5.2 The layout contract

1. **Sector 0 is a valid label.** Magic, a zero-sum checksum, and the 4-byte fill word set to `00 00 55 aa`, so bytes 510 and 511 read `0x55 0xaa`. dvhtool preserves the fill
   word (it writes back the whole structure it read). IRIX's own tools were not read (unknown).
2. **The window is one region holding a standalone NT disk**: a RAW partition, or the directory file of 4.5.10. Its first sector is an MBR, and every LBA in it, including extended-partition chains, is relative to the
   window start. The window's bytes are then exactly a disk image such as `tools/ntsetup/prepare` makes: that image can be dropped in and extracted unchanged, and it survives a move.
3. **Identification.** The directory entry of 4.5.10 if the name is present, else the lowest-numbered RAW partition whose first sector ends in `0x55 0xaa` and whose table lies inside
   the partition. No private type code, so IRIX tools see ordinary data.
4. **Alignment.** Window start and length are multiples of IRIX's cylinder (`dvh.h` says a partition's first block should be cylinder aligned) and of NT's cylinder for that
   controller. An unaligned table made Setup demand a reboot in the probe, and NT's geometry is what the miniport reports (64 x 32 on the Origin 200's QEMU disk). The label builder
   reads both.
5. **The rest of the disk is IRIX's.** A label with no free space has no room for a window.
6. **Unique per disk.** Two disks with identical sector 0 are ambiguous to the kernel (4.5.3). The builder puts a per-disk 32-bit value in a device-parameter field `dvh.h` calls unused.

#### 4.5.3 What the NT kernel does with a label at sector 0 (read, not run)

The function in build 1381's `NTOSKRNL.EXE` that creates the `\ArcName\multi(0)disk(0)rdisk(n)partition(m)` links (virtual address `0x11fc08`, image base `0x10000`; found by its
format strings, calls named from the export table; no source or symbol file was opened). For each disk the loader listed:

- It reads sector 0 of `\Device\HarddiskN\Partition0` itself, by an IRP at offset 0, and sums its 128 words.
- It gets a drive layout from the HAL's `IoReadPartitionTable` (through the HAL import slot) and takes the layout's `Signature`.
- It accepts the loader's entry only if `Signature` equals the entry's, the entry's checksum plus that sum is zero, and the entry's valid-partition-table byte is set.
- If the loader's list has exactly one entry and the machine has one disk, it skips the comparison and accepts.

So the three conditions on a window disk, and one trap:

| Condition | Why |
|---|---|
| The layer's `partition(0)` is the physical disk, reads included | the loader checksums `partition(0)`'s sector 0 and the kernel sums the physical one |
| The HAL's layout reports as `Signature` the word the loader took from bytes 440 to 443 of that sector (label partition 10's type word, inferred: the loader's rule was read from notes, not from `OSLOADER`) | otherwise the signatures differ |
| The label's fill word carries `0x55 0xaa` | the valid byte is set by the loader when it sees `0xaa55` at offset 510 (inferred; `OSLOADER` not read) |
| Trap: a single-disk machine passes even when all three are wrong | so only a two-disk run proves them, and the baseline needs that run too |

The `ArcName` links for partitions use `\Device\HarddiskN\PartitionM` with M the order in the layout, which must equal the layer's `partition(M)`. The Origin 200 run proved this
numbering for primaries and logical drives. The HAL's layout puts the window's entries first and the hidden foreign entries after them.

#### 4.5.4 The layer

- `partition(0)`: the whole physical disk, for reads and writes. `partition(n)` for n of 1 or more: the n-th partition of the window's MBR, primaries then logical drives, with the
  window start added. `rdisk(0)` is the disk; the tree is unchanged.
- Writes to a disk whose sector 0 carries the label magic are refused, except by the label-aware functions of the PROM menu (create, repair).
- **`arcinst` is not used on a window disk.** It writes its table through `partition(0)`, which is the label. The window arrives with its system partition: the `prepare` disk image
  (a 6 MB FAT system partition and an extended partition), or the menu's "Create NT disk in this IRIX disk", which lays that template into free space (a small FAT formatter: new
  code). `SYSTEMPARTITION` derives as `partition(1)`.
- Reuse: `fat::Vol::mount` takes a base offset today and `disk::mbr_partitions` returns absolute starts. A window is a base offset added in front of both.

#### 4.5.5 The HAL

One shared implementation of the partition routines, used by every family's HAL, which also gives option A its guard:

1. `IoReadPartitionTable`: if sector 0 is a valid label, find the window and read its MBR; return the layout with each StartingOffset plus the window start, `PartitionNumber` in the
   window's order, then hidden foreign entries (not recognised, so Setup shows them as unknown) covering the label's area before the window and the rest of the disk after it, and
   `Signature` as in 4.5.3. A label with no window returns one foreign entry for the whole disk.
2. `IoSetPartitionInformation`: change a partition's type inside the window's MBR; refuse a foreign entry.
3. `IoWritePartitionTable`: write only the window's MBR and extended-partition sectors; refuse any entry outside the window; never write physical sector 0.
4. A second HAL call the kernel's name code makes with the constant `0x55` (`HalExamineMBR`, inferred from the constant; it detects disk-manager disks) answers "not that kind" for a label disk.

The foreign entries are synthetic. A user deleting one in Setup removes it for the session; creating a partition in the freed space is refused by item 3.

#### 4.5.6 Setup on a window disk

The unattended route is unchanged: `\$WIN_NT$.~LS` is on the window's D:, reached as `partition(2)`. The geometry and alignment rule of 4.5.2 applies. The interactive partition screen
shows the foreign regions as unknown partitions (inferred; the interactive path is not built).

#### 4.5.7 IRIX and the window

- **Order of installation.** The window needs free label space outside IRIX's partitions. IRIX's default layout gives root the rest of the disk, so the user either leaves free space when
  partitioning (custom root size) or the window is made first. Whether IRIX's installer keeps a RAW partition it did not create is not read (unknown), so the safe order is install IRIX,
  then run "Create NT disk in this IRIX disk" on the free space.
- **Relabelling.** An `fx` relabel can destroy the window or clear the fill word. The published `fx` text says its standard layouts lose all data and that `label/create/directory` clears
  the directory. "Repair NT window" rescans RAW partitions for an MBR and restores the fill word and checksum (for a file window, 4.5.10 describes the scan). A relabel that frees the
  partition loses the NT data.
- **dvhtool.** Adding or removing a header file leaves a RAW window and the fill word alone (observed in the public port), unlike a window held as a directory file (4.5.10).
- **The Indy under the stock PROM** (its primary route until a rebuild). Under the stock PROM the stub and layer are directory files in the same header, and the layer reads the window as above, so one disk works there too.

#### 4.5.8 What it costs

Three pieces and no PROM flash: the shared HAL partition hooks, the layer's window reader with its write protection, and the label tool (host side for the checks, and the PROM menu items).
The layer is new code in the PROM image's NT segment, which fits every platform's budget as the layer is a few tens of KB (the O2's is 47,004 bytes).

#### 4.5.9 Tests

| Test | What it shows |
|---|---|
| A label verifier over the disk after every NT phase (host check on the image) | magic, zero-sum checksum and the fill word intact |
| Two disks, one window disk and one MBR disk, Setup then boot | the kernel assigns the ArcNames; this is the first multi-disk matching run |
| The same with the fill word cleared, then with one label byte changed | the boot fails to find its disk (STOP 0x7B expected): proves the dependency, so a pass above means something |
| Unattended Setup on the window disk with the label hashed before and after | sector 0 unchanged, only the window's MBR region changed |
| A layout unit test of the HAL on synthetic labels | translated offsets, foreign entries last, writes outside the window refused, a label with no window reported as one foreign entry |
| The public dvhtool adds and removes a header file on the image, then NT boots | the fill word and window survive |
| An `fx`-style relabel that clears the fill word, then "Repair NT window" | the repair restores boot |
| For a file window: the public dvhtool adds a small file, then NT boots; the directory entry is cleared, then "Repair NT window"; the label tool's own edits leave every other entry's bytes identical | the window is found by name after a move, the tag finds it after losing its entry, and the tool touches only its entry |
| For a file window: NT's own tools (Disk Administrator, `arcinst`, Setup's partition screen) run on the window | the tag in the boot-code area survives, or the repair finds the window another way |

Unknown after this design: `OSLOADER`'s valid-table rule and signature offset (to read next, from the cabinet-packed `OSLOADER.EX_`), IRIX's own tools and installer, NT's cylinder per controller on the
O2, Indy and Origin 300, and the interactive partition screen.

#### 4.5.10 The file route in detail

What each tool is known to do, so the design rests on stated behaviour:

| Source | What it says | Rating |
|---|---|---|
| Public dvhtool `dvhlib.c` (commit `f0f9d16c`), adding a file | every entry with a non-zero length is read into a buffer first, so the tool dies with "No memory" before writing if one will not fit; the first free slot takes the new file; then every entry is written back to back from block 4 of partition 8 in slot order; the new header is written last with its checksum recomputed; the fill word is kept as read | observed |
| Same, removing a file | the same read-all and write-all pass without the removed entry | observed |
| Same, replacing | the old entry is zeroed and the file lands in the first free slot, which may be earlier, so the order can change | observed |
| Same, capacity test | compares the sum of lengths with the header partition's size without rounding to blocks or counting the four leading blocks | observed |
| `dvhtool(1M)`, IRIX 6.2 reference page | `creat` overwrites an entry of the same name and `add` does not; several megabytes of temporary space may be needed and the tool runs slower when free space in the header is fragmented, because all files are copied to the temporary directory and back | established as published |
| Disks and Filesystems guide (007-2825-013) and the `fx(1M)` page | the header holds `sgilabel` (created by `fx`, not to be deleted), `sash`, `symmon`, `ide`, `fx` and `xlvlab*` files that XLV creates automatically; `fx` adds no files and clears the directory on `label/create/directory`; the listings show first files at blocks 2 and 3 and an 11 KB `xlvlab` followed by a gap; header partitions of 2,835 to 4,096 blocks | established as published |
| SGI's `dvhtool`, `fx`, the XLV label writer, the installer's `sash` copy, `sash` and the PROM's header reader on an entry that is large or last | not read; shipped binaries could be run for behaviour only | unknown |

**The label tool.** The window is made and checked by our own tool (a host tool for the checks, and the PROM menu's "Create NT disk in this IRIX disk" on a disk with no data). It edits
only its own entry:

- It reads sector 0, validates magic and checksum, changes the one directory slot (and, at creation, partition 8's size and the partitions after it), recomputes the checksum and writes sector 0.
  It never copies another entry's data, never reorders the directory, and keeps the fill word and every byte it does not own.
- Creation is a label-time act. Partition 8 is sized as the existing files, a gap, and the window, rounded to cylinders. The gap is 8 MiB (a placeholder: the published listing shows an `ide` of
  977,920 bytes beside a `sash` of 159,232), so small files can be added in place beneath the window.
- The window is the **last entry in slot order and the highest in block order**, one contiguous extent, start and length cylinder aligned (4.5.2, item 4), the length under 2 GiB, the name eight
  characters or fewer (a placeholder `NTWIN`). With the public tool this makes the window move only if an earlier entry changes size; with SGI's tool the gap is where small files should land.
  No placement satisfies both tools' unknown policies, so the design does not depend on the position staying put.
- **It survives a move.** The layer and the HAL look the window up by name on every start and keep no stored position. The window is position independent (4.5.2), so a complete copy anywhere
  inside the header is still the same disk.
- **It survives losing its entry.** The first sector of the window is an MBR, and our tag (a magic, the window length and a generation) goes in the first bytes of its boot-code area, which an
  ARC machine never runs (inferred). "Repair NT window" scans the cylinder-aligned starts inside partition 8 for the tag and writes the entry back, which covers `fx`'s directory clear. Whether
  NT's own tools keep those bytes is a test (4.5.9).

**The ARC layer.** On a label disk the layer reads sector 0, checks the label, and looks for the directory name. If it finds the name it takes the entry's start block (counted in 512-byte blocks
from the start of the disk, as the public tool counts) and length as the window and presents `partition(0)` as the physical disk and `partition(n)` as the n-th partition of the window's MBR, with the
window start added, exactly as 4.5.4 has it for a RAW window. If it does not, it looks for a RAW partition (4.5.2). A window found by neither is "no NT window" and nothing is written.

**The HAL** uses the same lookup in `IoReadPartitionTable` (4.5.5): sector 0 holds both the directory and the partition table, so the HAL needs no more reads than for a RAW window.

**Measurements that promote the file route.** Each runs the shipped IRIX binaries on a disk image from the run tool's IRIX image builder, for behaviour only. None has been run.

| Check | Run | Passes if |
|---|---|---|
| M1 | SGI's `dvhtool` `add`, `creat` and `delete` of a small file on a header that holds a large last entry, with a small temporary directory | the large entry is unchanged or moved whole, and the tool fails without damage when the temporary directory is too small |
| M2 | `fx` writing `sgilabel`, and the other `label` commands used in an installation | the directory and the window's bytes are unchanged, apart from `create/directory`, which the repair covers |
| M3 | creating and deleting an XLV volume on a disk whose header holds the window | the window's entry and bytes are unchanged |
| M4 | the installer's `sash` copy onto the prepared disk, with and without a repartition | the entry and bytes survive an install that keeps the layout |
| M5 | a move of the window by `dvhtool`, then NT boots | the system partition and drive letters are unchanged |

If M1 to M4 pass and M5 shows no drive-letter change, the file route is as safe as the RAW partition in routine use, and the choice between them is then the creation order (the file route
needs the window first) and the size limits. Otherwise P1 stays.

## 5. Boot-variable stores

The two OSes use the same names with different meanings. IRIX: `OSLoader` is a bare file name in the volume header (`sash`), `SystemPartition` the device,
`OSLoadPartition` and `OSLoadFilename` locate the kernel. NT: `OSLOADER` is a full ARC path to `osloader.exe`, `SYSTEMPARTITION` the FAT partition,
`OSLOADPARTITION` and `OSLOADFILENAME` the Windows directory, plus `LOADIDENTIFIER`, `COUNTDOWN`, `FWSEARCHPATH` and `LASTKNOWNGOOD`, which IRIX has no field for. `WINNT32 /b` and
text-mode Setup both write the NT set (observed in the shipped `WINNT32.EXE` strings and the Origin 200 run), through `HalSetEnvironmentVariable`.

Rule, consistent with the dual-boot design's shape: **each build keeps its own set and neither writes the other's.** The big-endian build and IRIX keep SGI's store untouched.
The little-endian build and the HAL read and write the NT set only. Names that mean the same in both (`console`, `TimeZone`, the Ethernet address) are read by the
little-endian build from SGI's store, read-only. `AutoLoad` belongs to the NT set, so each OS has its own autoboot. The layer's boot logic stays derivable: with no
stored set it scans for the standard layout (`\os\winnt40\osloader.exe`, `\WINNT\system32\ntoskrnl.exe`) and derives the variables, which the Origin and O2 stages already
do (README). So a lost NT set costs only non-default choices (multiple entries, countdown, last-known-good), never the ability to boot.

| Machine | SGI's store | NT's store today | NT's store in dual-boot |
|---|---|---|---|
| O2 | the flash `env` segment, SGI's format (big-endian words, checksummed) | the same segment, rewritten by the layer or the HAL | a second `env` segment in the little-endian image (authentic-firmware section 11 says each image keeps its own). Whether the budget there counts a second segment is not stated (unknown) |
| Origin 200, 2000 | the M48T35's environment, fixed fields behind one checksum | the same fields: `OSLOADER`, `OSLOADPARTITION`, `OSLOADFILENAME`, `OSLOADOPTIONS`, `SYSTEMPARTITION`, `AUTOLOAD`. The four names with no field stay in RAM (README) | **must separate.** Today NT's `OSLOADER=…\osloader.exe;sash` overwrites the field IRIX reads. Candidates: a second checksummed record where the NVRAM has room (the free space is unknown); a record in the CPU PROM's variable sectors (they survive a code flash, but the HAL cannot write flash at run time safely); a file on the NT system partition found by scan (the replan's choice for the four unfielded names, not built). Lean: the file, with the scan as the fallback |
| Origin 300/350, Fuel, Tezro | the node's boot flash; the IP35 PROM keeps its own | RAM only (README) | as the Origin, with the second flash part's variable area as another candidate (inferred to survive a code flash) |
| Indy, Indigo2 | the NVRAM and EEPROM, fixed fields: `OSLoader` 18 bytes, `OSLoadFilename` 28, `OSLoadOptions` 12, `SystemPartition` and `OSLoadPartition` 48 each. An NT loader path is at least 47 characters | an NT block in a firmware-permanent page seeded from `ntenv` on the volume-header disk; a power cycle returns to the seed | the file on the NT disk plus the scan. The layer reads a FAT file already; a write path is new. 8 bytes are labelled free at offset 242 inside the checksummed area, enough for a two-byte disk and partition pointer if the scan is not wanted (whether IRIX leaves them alone is unknown) |
| Octane | SGI's PROM is not used | RAM only | the stage's RAM store; nothing durable is needed for the emulator |

### 5.1 The OS choice: one variable, sticky, set with `setenv`

Superseded by [D-0039](../decisions/D-0039-os-type.md): the variable is `os_type`, a stored one-byte row that both halves check early, not a live view of the latch with a `setenv` hook. The passages below that say `osmode` are history; [os-type](os-type.md) is the design.

Owner decision, 2026-11-26 ([authentic-firmware, section 11.6](authentic-firmware.md#116-decisions), item 5): the OS choice is sticky, is set through the PROM's regular commands as an environment variable, and the variable is a live view of the byte-order latch, not a stored copy. A one-shot choice would also break Setup, which restarts the machine after text mode and again after GUI mode and must come back the same way each time. A stored variable read at start-up by a small big-endian module was rejected: a stored copy can disagree with the latch after a lost write or a reflash, the Indy's NVRAM has no field for a new name (8 free bytes at offset 242, and whether IRIX keeps them is unknown), and the module would add code to the boot path. The variable is `osmode` with the values `irix` and `nt` ([D-0001](../decisions/D-0001-shoji-repository-and-port-names.md)).

- **A view of the latch, not a stored copy.** Reading `osmode` returns what the platform's latch holds for the next cold reset; writing it calls the platform's latch writer and resets. There is no second
  copy to disagree with the hardware, and so no loop in which the big-endian build sends the machine to NT because of a value the little-endian build then reverses (the two builds keep different
  stores, section 5).
- **Where the writer goes.** Both builds' command monitors carry the variable: a default-table entry (so `printenv` lists it and `setenv` accepts it without the `-p` an unknown name needs)
  and a write hook. In the dual image's big-endian half that is a declared divergence; the comparison build that proves step 1 stays stock-identical. The hook is confined to `printenv`,
  `setenv`, `unsetenv` and `resetenv`, so the boot-path traces are unaffected unless a scenario runs those commands.
- **`resetenv` and `unsetenv` mean `irix`**, so SGI's own recovery command returns the machine to the stock path.
- **The "Start Windows NT" menu item stays** as a convenience that sets the variable, and so does "Start IRIX" in the little-endian build.
- **Effect.** The change applies at the next cold reset, as the latches do (authentic-firmware section 11.2), and `setenv` resets so it applies at once. The user changes it from the command monitor (Esc at the
  autoboot countdown). IRIX userland cannot change it, because the writer is PROM code, except on an O2 with the phase 2 emulator, where IRIX talks to the emulator itself (section 11.8 of the dual-boot design).

| Machine | What `setenv osmode` writes | Limit |
|---|---|---|
| Indy, Indigo2 | CPU-board EEPROM word 0, mask `0x8400`, with the write path of the stock flip and a timeout added; takes effect at the restart | the dual image fits the Indy's part without a larger chip ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), amendment of 2026-11-27); whether `WR_ST` reloads CPUCTRL0 `LITTLE` is unknown (authentic-firmware section 11) |
| Origin 200, 2000, Origin 300/350, Tezro | the flash mode word at `+0x64`, bit 15, through our flash routine (on these machines the user's control is the `boot ... nt` switch and the Return to IRIX item, [D-0031](../decisions/D-0031-two-firmwares-alpha-style.md)); IRIX to NT is a program-only change, NT to IRIX needs an erase of the sector with the reset code, done from RAM | replay of the word at a cold reset is inferred; the Fuel and a one-node `setmodebits` are refused by SGI's own tool and need our routine |
| O2, phase 1 (the stock emulator) | nothing: the module's mode PROM cannot be written by firmware (CRIME 1.5 has no pin; established). `setenv` records the request, prints that the module's profile must be switched and the machine power-cycled, and does not reset. `printenv` shows what the CPU runs and a pending line | a note for the user and a start-up banner, never read by a boot decision. In QEMU the module property stands in and is logged as an approximation |
| O2, phase 2 (the extended emulator) | the select command to the emulator over serial port 2, then a cold reset; the profile is stored in the emulator, and IRIX can send the same command | needs the board and firmware of authentic-firmware section 11.8; with no reply from the emulator `setenv` falls back to phase 1 |
| Octane, Octane2 | no firmware path | refused with a message |

## 6. Acceptance

### 6.1 A setup check per machine

Shaped like `origin200-setup`: markers in order, three screen crops, a begin-logon wait, and then the proof the repository requires, System Properties or `winmsd`
showing the SGI system identifier (`tools/bootcheck` already has that proof stage for the desktop checks). Beyond the Origin 200's, each setup check adds:

1. **An untouched second disk.** Attach an SGI-labelled disk next to the target disk, hash its sector 0 before and after, and fail if it changed. This is the check for the
   HAL guard of section 4.2 (inferred hazard, so the first run decides whether the guard is needed at all).
2. **Disk made by Setup becomes the desktop checks' disk.** The setup check keeps the installed disk (private durable evidence), and the machine's desktop check boots it, so Jazz-made disks retire
   per machine (policy in [D-0014](../decisions/D-0014-setup-and-test-policy.md)).
3. **64 of 64** before the workstream closes, as the replan requires, once the check is stable; the Origin 200's single pass is not that.
4. **The two-disk run.** Each setup check also runs with the label disk attached, so the baseline exercises the multi-disk path that one-disk checks skip (section 4.5.3); the window variant adds the tests of 4.5.9.

| Check | Machine and emulator | State | Prerequisites |
|---|---|---|---|
| `origin200-setup` | Origin 200, QEMU | exists, passed once | the proof stage; the untouched-disk assertion; repeats |
| `origin2000-setup` | one-node Origin 2000, QEMU | exists, passed again 2026-11-28 (recorded in the notebook only; no log kept) | the proof stage; repeats |
| `origin2000-mp2-setup` | two-node Origin 2000, QEMU | exists, passed 3 of 3 on 2026-11-28 | the answer file's computer id ends in `_mp` so Setup installs the multiprocessor kernel |
| `indy-setup` | Indy, iris `indy/nt` | exists; three runs passed on 2026-11-28 with the display driver as an OEM entry (earlier: two runs passed and one hung at the restart, not diagnosed) | more repeats; retire the Indy's Jazz-made disk; the Setup disk refresh is not on `main` |
| `o2-setup` | O2, QEMU O2 branches | exists; passed 2026-11-29 (8 bits, R5000 module) | repeats; Setup at 16 and 32 bits |
| `o2-prom-setup` | O2, QEMU O2 branches | written 2026-12-04, passes 2026-12-05 with the layer's CD fallback (evidence wave5-land-20261205; the first try broke `origin2000-setup` and is being redone), and as it stands text-mode Setup copies files, then the restart runs `setupldr` again | adds the rebuilt PROM's Start System to `o2-setup` |
| `octane-setup` | Octane, QEMU | not written | emulator-only; low priority |
| `origin300-setup` | Origin 300, QEMU | exists, no recorded run | its processor and identifier crops copy the Origin 2000's and are expected to fail until it is recorded |
| `origin300-usb-up-setup` | Origin 300 with no Cad Duo, QEMU, NT's uniprocessor kernel | written, no run | `origin300-usb-setup`'s answer set with a computer id that has no `_mp` ending (`ip35/setup-origin300-usb-up`) | 
| `origin300-usb-setup` | Origin 300 with no Cad Duo, QEMU | written, no run | `usbohci.sys` and `ioc3ser.sys` installed under their own services; the Cirrus CL-GD5446 console; the stage (devarc) must describe the USB keyboard and pointer as `SGI-USB-KEYB` and `SGI-USBM` before text mode loads the driver; crops copy `origin300-setup`'s |
| `origin350-up-setup`, `tezro-up-setup`, `onyx350-up-setup` | the PIC boards, QEMU | written, no run | the uniprocessor kernel (computer id `SGI_IP35`), the BCM5701 and the IOC4 serial port installed from the OEM tree; the desktop, boot, net and serial checks boot the disk these make; crops copy the multiprocessor checks' |
| `tezro-audio-up-setup` | the four-processor Tezro, QEMU | written, no run | `tezro-up-setup`'s answer set plus `ice1724.sys` and `ice1724.dll` (service `ice1724`, boot start 1) installed by `drivers/ice1724/unattend.inf` from `cmdlines.txt`, as the Octane's sets install `rad1`; `tezro-audio` boots its disk. Separate because only the `tezro-ip53` topology has the DM8 |
| `origin350-audio-up-setup` | the Origin 350 with a DM8 option board in head 1 device 1, QEMU | passes 2026-12-18 | `origin350-up-setup`'s answer set plus `ice1724.sys` and `ice1724.dll` (service `ice1724`, boot start 1) installed by `drivers/ice1724/unattend.inf` from `cmdlines.txt`; `origin350-audio` boots its disk. Separate from `origin350-up-setup` so the other Origin 350 checks boot a disk with no audio driver |
| `onyx350-audio-up-setup` | the Onyx 350 with a DM8 option board in head 1 device 1, QEMU | passes 2026-12-18 | `onyx350-up-setup`'s answer set plus `ice1724.sys` and `ice1724.dll` (service `ice1724`, boot start 1) installed by `drivers/ice1724/unattend.inf` from `cmdlines.txt`; `onyx350-audio` boots its disk. Separate from `onyx350-up-setup` so the other Onyx 350 checks boot a disk with no audio driver |
| `fuel-audio-setup` | the Fuel with a DM8 option board in head E device 1, QEMU | passes 2026-12-18 | `fuel-setup`'s answer set plus `ice1724.sys` and `ice1724.dll` (service `ice1724`, boot start 1) installed by `drivers/ice1724/unattend.inf` from `cmdlines.txt`; `fuel-audio` boots its disk. Separate from `fuel-setup` so the other Fuel checks boot a disk with no audio driver |
| `fuel-vpro-setup` | Fuel with a V12, QEMU | written, no run | the V12 as an OEM display entry (`odsy.sys`, `odsy.dll` on a `sgiodsy.tag` disk, `odsygl.dll` registered from an INF); the stage already describes the board as `SGI-ODSY`; the desktop and STOP checks boot its disk |
| `tezro-vpro-up-setup`, `onyx350-vpro-up-setup` | the PIC boards with a V12 | answer sets written, refused by `boot` | no stage starts a V12 on a PIC board (widget 12 is inferred) and QEMU's slot name for it there is unknown |
| `onyx350-kona-up-setup` | the Onyx 350 with an InfiniteReality4 pipe at widget 10, QEMU | passes 2026-12-18 | `onyx350-up-setup`'s answer set with `kona.sys` and `kona.dll` as an OEM display entry (service `kona`, group Video, boot start) and no bench card; the stage is built with `kona-display` and attaches the pipe |

### 6.2 A dual-boot check per machine with our PROM

Only the O2 has a PROM that can host one: its dual-order image boots both ways ([notebook](../notebooks/windo2.md)). The others follow their PROM rebuild: IP27 after slice 6 and its little-endian build, the Indy after the IP24 rebuild, IP35 after its first slice, Octane never (no firmware path).

`o2-prom-dualboot` is written and covers the PROM's side of the O2, from images seeded with `os_type`, with the harness setting the module's byte order (an approximation the verdict prints). `os_type=nt` on a little-endian R5000 module boots the NT desktop and proof screens with no notice. `os_type=irix` on a big-endian module reaches the big-endian half's menu and command monitor with no notice, `printenv` reads `irix` and `setenv` refuses other text. `os_type=nt` on a big-endian module, and `os_type=irix` on a little-endian one with `AutoLoad=Yes`, each print the notice that names what to set on the module (the second before "Starting up the system"). No IRIX kernel boots in these runs (`o2-prom-irix` boots one from the published disk), and the switch from `os_type` and the reset it implies are not done. The steps below are the fuller check that is not written (two disks, an SGI-labelled disk with IRIX from the run tool's IRIX image builder, which this repository does not
duplicate, and the NT disk that `o2-prom-setup` made, and optionally the CD):

1. Cold start with the module big-endian: the PROM menu, Start System, IRIX reaches its login banner on the serial console.
2. Switch to NT. On the Indy and the Origins the check types `setenv os_type nt` at the command monitor and resets; the early check in the PROM flips the byte order and restarts once, and `printenv os_type` must read `nt` ([D-0039](../decisions/D-0039-os-type.md), [os-type](os-type.md)). On the O2 in phase 1 the PROM records the
   request and prints the instruction without resetting (the check asserts both), so the harness sets the module's mode property and cold-resets, which is an approximation and is logged as one.
   In phase 2 the harness attaches the test double on serial port 2 and the same `setenv` does the select and the reset.
3. The little-endian menu, Start System: NT's banner marker, then the desktop crop and the System Properties proof.
4. In the little-endian build's monitor `setenv os_type irix` (the menu's "Start IRIX" does the same), then reset: the machine comes back to the big-endian build and IRIX reaches the login banner
   again. A further cold start with no change must land in IRIX again: the choice is sticky.
5. Assertions across the whole run: sector 0 of each disk is byte-identical at the start and end (the label disk after the NT session, the MBR disk after the IRIX session);
   SGI's `env` segment is equal before and after the NT session (the regression for NT overwriting IRIX's `OSLoader`); the NT set after step 3 is the one Setup left.

A failed boot of either OS must leave the other one's menu reachable (the dual-boot design's rule that the little-endian build always reaches its own menu).

## 7. Established, inferred, unknown

The ratings sit on each fact above. Still unknown: the interactive path on any SGI stage; how SGI's own `dvhtool`, `fx`, the XLV label writer and IRIX's installer treat a RAW partition, the fill word, and a large last directory entry (the checks of 4.5.10); the effect of a standard `fx` layout on a non-standard partition and on an enlarged header; NT's cylinder per controller on the O2, Indy and Origin 300; whether `[Display]`, `[Keyboard]`, `[Mouse]` OEM entries are honoured from preinstall; the tag file's role; partial `winnt.sif` behaviour; IRIX's use of label partitions 11 to 15; free NVRAM on the IP27; internal bays per model; our set's size against a floppy.

## 8. Decisions for the owner

Decided items are in the header and in the [decision records](../decisions/README.md).

1. **Window placement.** The RAW partition is the choice for now (section 4.5.1). The volume-directory file is designed (4.5.10) and is promoted if the five measurements there pass on the shipped
   IRIX tools; the owner decides whether to fund those runs. Also whether the installation-order constraint is acceptable: IRIX first, window after, in space IRIX left free for a RAW window, or the
   window first for a file window (4.5.7).
2. **Media delivery.** The private overlay CD as the supported route now and the OEM-only merged form later (lean), or the merged form first. This is the deferred media-redistribution ruling ([D-0014](../decisions/D-0014-setup-and-test-policy.md)).
3. **The interactive HAL choice screen.** Build the floppy stand-ins (an `fdisk(0)` node and a `floppy.sys` replacement) so the shipped OEM-disk experience works, or keep
   preinstall as the only route and treat the screen as documented history. Setup is tested unattended only ([D-0014](../decisions/D-0014-setup-and-test-policy.md)), so this is about product authenticity, not tests.
4. **One OEM disk or one per family.** Ruled 2026-12-10: one per family ([ruling 1](oem-driver-install.md#rulings-of-2026-12-10)).
5. **Where NT's boot set lives** on the Origin, IP35 and Indy: file on the NT system partition (lean), a second NVRAM or flash record, or the Indy's two-byte pointer. Needs the IP27 free-NVRAM fact.
6. **The O2's channel.** Decided: extend the sdz-mods emulator (authentic-firmware section 11.8). Still the owner's: whether the serial link of that section is the target (lean) with the
   reset-pulse code as the no-cable fallback, and whether to write to sdz-mods asking for permission and offering the protocol upstream.
7. **Real-hardware media.** Whether a user burning the private overlay to a CD-R and writing the staged disk with `dd` is an acceptable product story, or Setup must stage its own local source.
8. **Names.** Ruled 2026-12-10: the OEM disk's label, the tag files and the `ComputerType` strings ([rulings 1 and 2](oem-driver-install.md#rulings-of-2026-12-10)).
9. **Which checks block a merge.** `origin200-setup` runs nightly as the replan says; which of the other setup and dual-boot checks are required before landing.

## Sources

Shipped CD (archive.org retail copy of the NT 4.0 Workstation disc, read-only): file listing, `TXTSETUP.SIF`, `SETUPLDR`, `SETUPDD.SYS`, `WINNT32.EXE`, `SETUPP.INI`. Repository: [setup-unattended-probe](../research/setup-unattended-probe.md),
[arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md), [nt4-mips-requirements](../research/nt4-mips-requirements.md), [authentic-firmware](authentic-firmware.md),
[windy-nt-platform](windy-nt-platform.md), [origint-nt-platform](origint-nt-platform.md), [windo2-nt-platform](windo2-nt-platform.md), [prom-rebuilds](../plans/prom-rebuilds.md),
the [replan](../plans/replan.md), the [devarc README](../../devarc/README.md), `tools/ntsetup/` and `tools/bootcheck/checks/origin200-setup.toml`, the shared and windy notebooks.
Public references from the Library: dvhtool's `dvh.h` and `dvhlib.c` (commit `f0f9d16c`), Linux `block/partitions/sgi.c`, and the published SGI manuals *IRIX Admin: Disks and Filesystems* (007-2825-013) and *IRIX Admin: Selected Reference Pages* (007-2159-005, the `dvhtool(1M)`, `fx(1M)` and `prtvtoc(1M)` pages, IRIX 6.2 text). The kernel reading of section 4.5.3 is of build 1381's `NTOSKRNL.EXE` from the CD, disassembled with Capstone. No IRIX source, restricted store, leaked Windows source or WRK was opened.
