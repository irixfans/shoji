# Windows NT 4.0 on SGI MIPS: first preview release

shoji is firmware, hardware abstraction layers (HALs) and drivers that let Microsoft's Windows NT 4.0 for MIPS run on SGI
machines. This preview covers four families of machines, in emulation only. Later releases add to it. [The release plan](plan.md)
says what ships and what is still open. This is a tech preview, and its bar is lower than the bar for later releases.

| Family | Machines | Emulator |
|---|---|---|
| Indy | Indy (IP24) | iris, with changes that are under review (not shipped here) |
| O2 | O2 (IP32), R5000 and R10000 modules | QEMU, from a `sgi-origami` release |
| Origin 200 and 2000 | Origin 200, Origin 2000 on one and two nodes | QEMU, from a `sgi-origami` release |
| Origin 300 family | Origin 300, Fuel, Origin 350, Tezro, Onyx 350 | QEMU, from a `sgi-origami` release |

**Everything here has run only in an emulator. Nothing has ever been run on real SGI hardware**, and no result in this
release says how a real machine behaves. Read [the feature table](features.md) and [the known issues](known-issues.md)
before you start: several machines reach the desktop but have gaps that you will meet.

## What the release contains, and what it does not

The release assets are our own work: HALs, drivers, answer files, the chain loader and the parts of the Indy's firmware that
we wrote. **They contain no Microsoft and no SGI files**, and no Microsoft file is in the repository either. You supply those:

| You supply | For |
|---|---|
| A Windows NT 4.0 for MIPS CD (Workstation, or Server for the Server variants), as an ISO image | every machine |
| SGI's PROM image for your machine, from a machine you own or your own archive (list below) | the machines that start from SGI's PROM |
| An emulator: QEMU from a `sgi-origami` release (O2, Origin families), or an iris build that carries the changes under review (Indy) | every machine |

The PROM images the release expects:

| Machine | SGI PROM |
|---|---|
| Indy | IP24 PROM 5.3 (Rev B10) flash image |
| O2 | O2 PROM 4.18 flash image |
| Origin 200 | Origin 200 CPU PROM 6.156 |
| Origin 2000 | CPU PROM 6.156 and the base I/O (IO6) PROM |
| Origin 300 family | IP35 CPU PROM 6.210 |

The release script refuses to package a Microsoft or SGI file, and the checks that watch for them are described in
[tools/release](../../tools/release/README.md). The assets are checked, not guaranteed: if you find one in an archive, tell us.

## Boot routes

A machine can start NT by more than one route, and each route that works is shipped and labelled:

1. our bring-up firmware, a small firmware of ours that does what the PROM would do;
2. SGI's PROM plus our chain loader;
3. our own little-endian PROM, a tech preview, shipped on each machine once its checks pass. Today that is the Origin 200, the Origin 300 family and the Indy.

The bring-up firmware and SGI's PROM plus our loader ship as rungs of this ladder. The Indigo2 is not part of this release, and its Express graphics checks are off until our PROM loads that board's console files.

[The release plan](plan.md#a-ladder-of-boot-routes) has the table. [The feature table](features.md) says which route each check ran on.

## Emulators

QEMU binaries come from a QEMU `sgi-origami` release. They are not built or shipped from this repository.

iris builds are not shipped from here either. The Indy depends on iris changes that are under review
([which, and why](../status/iris-dependencies.md)). The Indy ships once a usable iris build carries them, upstream or as a
tagged build, and [the cross-check against other emulators](../research/indy-emulator-crosscheck.md) contradicts none of them.
Until then, the Indy runs only on an iris build that carries the changes.

## The assets

| File | What it is |
|---|---|
| `shoji-VERSION-oem-FAMILY.tar.gz` | One per IP family: the driver disk (`txtsetup.oem`, the HAL and the drivers) and the answer files that make Setup run unattended, in one directory for each variant of a machine in the family |
| `shoji-VERSION-chainload.tar.gz` | The chain loader for the Origin and Origin 300 families: the program SGI's PROM starts, our firmware layers and ready-made boot disks, with the `vhdisk` tool |
| `shoji-VERSION-indy-firmware.tar.gz` | The parts of our Indy firmware and the packer that joins them with your own PROM image into one flash image |
| `shoji-VERSION-source.tar.gz` | The source of this repository at the release commit |
| `SHA256SUMS` | Checksums of every file above. Check them before you use anything |

There is no ready-made O2 firmware. The O2 image is built from the source with your own PROM image, because the build packs
SGI's modules into it.

## Make the install CD

NT Setup reads a CD. You make the CD from your NT 4.0 MIPS CD and our built drivers, with [tools/sgimkiso](../../tools/sgimkiso/README.md), a Rust program that reads and
writes the ISO itself. Its README is the reference for the command line:

```sh
target/release/sgimkiso --machine ip35 --nt-iso NTWKS40A.iso --drivers BUILT -o ip35.iso --disk ip35.raw
```

`--machine` takes the IP family of your machine (`ip22` Indy and Indigo2, `ip27` Origin 200 and 2000, `ip30` Octane and Octane2, `ip32` O2, `ip35` Origin 300, Fuel, Origin 350, Tezro and Onyx 350), and `sgimkiso --list` names them. There is one CD per family: Setup picks the kernel and HAL and the SCSI, display, keyboard and pointer drivers of the machine it runs on from the identifiers the firmware reports (`_mp` after the board identifier means more than one processor), and every display driver of the family is installed with each looking for its own board, so there is no machine name, no display choice and no driver option. `BUILT` is a directory of our built files, laid out as the README describes.

With `--disk` the CD pairs with a prepared disk and Setup runs unattended to the desktop. Without it the CD is for a blank disk: the firmware's disk tool
(`arcinst`, which the stage starts from the CD when the disk has no partition) makes the system partition, and you answer Setup's screens; text mode finds our HAL, display,
keyboard and pointer by itself. On the O2 that completes text mode and starts GUI mode, which stops at the display driver for the reason the [tool's README](../../tools/sgimkiso/README.md) gives, so for a
working install today use `--disk`.

What the tool does, in words: it adds our HAL, drivers and answer file to a copy of your NT CD's contents, extends `TXTSETUP.SIF`
so text-mode Setup installs them, and writes an ISO. Your NT CD is never modified and nothing of Microsoft's
is copied into the release.

The supported CD is the final NT 4.0 MIPS build: Workstation, kernel 4.0.1381.1, with Service Pack 1, the only service pack
Microsoft shipped for MIPS. Another build or product gets a warning and the tool carries on. It stops only when the CD is not
an NT MIPS CD at all or one of our files is missing.

## Install and boot

[install.md](install.md) has the steps for each machine: the emulator settings, which firmware starts the machine, how Setup runs
and how to boot the installed disk afterwards.

## Licence and notices

One licence file covers the repository: the BSD 3-Clause licence ([LICENSE](../../LICENSE)). Third-party files keep their own
notices. Some drivers carry code from other projects, and binary releases must carry their notices. Every asset includes a `NOTICES` directory. In particular:

- This product includes software developed by Bill Paul. (The Broadcom BCM570x Ethernet driver adapts OpenBSD's `bge` driver.)
- The QLogic ISP12160 firmware inside `ql12160.sys` is QLogic's. It ships, under the licence in `NOTICES`.
- The Adaptec AIC-7880 sequencer code is Adaptec's and Justin Gibbs's, under the licence in its source header.

## Reporting what you find

Say which machine, which asset version, which emulator revision and which PROM image revision, and attach the serial log. A
result on real hardware, good or bad, is the most useful report we can get.
