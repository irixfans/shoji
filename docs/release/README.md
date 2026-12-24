# Windows NT 4.0 on SGI MIPS: first preview release

shoji is firmware, hardware abstraction layers (HALs) and drivers that let Microsoft's Windows NT 4.0 for MIPS run on SGI
machines. This preview covers four families of machines, in emulation only. Later releases add to it. [The release plan](plan.md)
says what ships and what is still open. This is a tech preview, and its bar is lower than the bar for later releases.

| Family | Machines | Emulator |
|---|---|---|
| Indy | Indy (IP24) | iris, built from our fork (in the release) |
| O2 | O2 (IP32), R5000 and R10000 modules | QEMU, from a `sgi-origami` release |
| Origin 200 and 2000 | Origin 200, Origin 2000 on one and two nodes | QEMU, from a `sgi-origami` release |
| Origin 300 family | Origin 300, Fuel, Origin 350, Tezro, Onyx 350 | QEMU, from a `sgi-origami` release |

**Everything here has run only in an emulator. Nothing has ever been run on real SGI hardware**, and no result in this
release says how a real machine behaves. Read [the feature table](features.md) and [the known issues](known-issues.md)
before you start: several machines reach the desktop but have gaps that you will meet.

## What the release contains, and what it does not

The release assets are our own work: HALs, drivers, answer files, the chain loader and the parts of the Indy's firmware that
we wrote. **They contain no Microsoft files**, and no Microsoft file is in the repository either. The exception is the rebuilt
little-endian PROMs, which are tech preview images that still carry SGI-derived code and data: instruction sequences translated from
SGI's PROMs, and for the O2, SGI's data files in `ip32/prom/data`. Later releases replace them with PROMs rebuilt without SGI code.
Everything else is our own work. You supply the rest:

| You supply | For |
|---|---|
| A Windows NT 4.0 for MIPS CD (Workstation, or Server for the Server variants), as an ISO image | every machine |
| SGI's PROM image for your machine, from a machine you own or your own archive (list below) | the machines that start from SGI's PROM |
| An emulator: QEMU from a `sgi-origami` release (O2, Origin families), or the iris build in the release (Indy) | every machine |

The PROM images the release expects (the O2 needs none, because its PROM is built from our source and SGI's data files, not from an SGI image):

| Machine | SGI PROM |
|---|---|
| Indy | IP24 PROM 5.3 (Rev B10) flash image |
| Origin 200 | Origin 200 CPU PROM 6.156 |
| Origin 2000 | CPU PROM 6.156 and the base I/O (IO6) PROM |
| Origin 300 family | IP35 CPU PROM 6.210 |

The release script refuses to package a Microsoft or SGI file, and the checks that watch for them are described in
[tools/release](../../tools/release/README.md). The assets are checked, not guaranteed: if you find one in an archive, tell us.

## Boot routes

A machine can start NT by more than one route, and each route that works is shipped and labelled:

1. our bring-up firmware, a small firmware of ours that does what the PROM would do;
2. SGI's PROM plus our chain loader;
3. our own little-endian PROM, a tech preview, shipped on each machine once its checks pass. It is the only route for the Indy and the O2's unattended install, and it also starts the Origin 200 and the Origin 300 family.

The bring-up firmware and SGI's PROM plus our loader ship as rungs of this ladder. The Indigo2 is not part of this release. Its Newport and Express boards install from the Indy's family CD on a blank disk (the Express board's console files travel in the PROM image you build), and its IMPACT board does not run.

[The release plan](plan.md#a-ladder-of-boot-routes) has the table. [The feature table](features.md) says which route each check ran on.

## Emulators

QEMU binaries come from a QEMU `sgi-origami` release. They are not built or shipped from this repository.

**QEMU release:** to be filled in by [the final check pass](final-pass.md).

The O2 needs a QEMU release with the flash model that is now in
review (without it the O2's checks need `-icount`). The O2 IRIX reboot fix and the display timing fix the O2's installs hit are already merged.

The Indy runs on iris, and upstream iris lacks the little-endian Indy and the Windows NT fixes ([which, and why](../status/iris-dependencies.md)).
The release therefore ships an iris build of its own, made by `tools/release/build-iris` from two branches of a fork. Once upstream takes those
changes, the build is no longer needed.

## The assets

| File | What it is |
|---|---|
| `shoji-VERSION-FAMILY.tar.gz` | One per IP family (`ip22`, `ip27`, `ip32`, `ip35`): `sgimkiso`, our HAL and drivers, the firmware of each install route, the scripts that join our firmware with your SGI PROM image, an install guide for the family, `known-issues.md`, `LICENSE` and `NOTICES` |
| `shoji-VERSION-iris-linux-x86_64.tar.gz` | The iris emulator for the Indy, built from the commits named in `IRIS-SOURCE`. It needs glibc 2.39 or newer and a libstdc++ with `GLIBCXX_3.4.30` |
| `shoji-VERSION-source.tar.gz` | The source of this repository at the release commit |
| `SHA256SUMS` | Checksums of every file above. Check them before you use anything |

[tools/release](../../tools/release/README.md) says how a release is built. The O2's rebuilt PROM needs no SGI image: it is built from our source and SGI's data files in `ip32/prom/data`.
For the Indy, the Origin families and their rebuilt PROMs, you join our parts with your own PROM image: the family's guide has the commands.

## Make the install CD

NT Setup reads a CD. You make the CD from your NT 4.0 MIPS CD and our built drivers, with [tools/sgimkiso](../../tools/sgimkiso/README.md), a Rust program that reads and
writes the ISO itself. Its README is the reference for the command line:

```sh
bin/sgimkiso --machine ip35 --nt-iso NTWKS40A.iso --drivers BUILT -o ip35.iso --disk ip35.raw
```

`--machine` takes the IP family of your machine (`ip22` Indy and Indigo2, `ip27` Origin 200 and 2000, `ip30` Octane and Octane2, `ip32` O2, `ip35` Origin 300, Fuel, Origin 350, Tezro and Onyx 350), and `sgimkiso --list` names them. There is one CD per family: Setup picks the kernel and HAL and the SCSI, display, keyboard and pointer drivers of the machine it runs on from the identifiers the firmware reports (`_mp` after the board identifier means more than one processor), and every display driver of the family is installed with each looking for its own board, so there is no machine name, no display choice and no driver option. `BUILT` is a directory of our built files, laid out as the README describes.

With `--disk` the CD pairs with a prepared disk and Setup runs unattended to the desktop. Without it the CD is for a blank disk: the firmware's disk tool
(`arcinst`, which the stage starts from the CD when the disk has no partition) makes the system partition, and you answer Setup's screens; text mode finds our HAL, display,
keyboard and pointer by itself. This has reached the desktop on the Indy, the O2, the Origin 200 (with a VGA card, and with a RAD4 board alone), the Origin 2000 with IMPACT, the Onyx2,
the Origin 300 and the Fuel with VPro ([the feature table](features.md) has the checks). On the O2 it needs the bring-up firmware, not the rebuilt PROM. Text-mode Setup can lose a key that arrives while it repaints a page: if it stays
on the licence page, press Page Down again until F8 is offered.

What the tool does, in words: it adds our HAL, drivers and answer file to a copy of your NT CD's contents, extends `TXTSETUP.SIF`
so text-mode Setup installs them, and writes an ISO. Your NT CD is never modified and nothing of Microsoft's
is copied into the release.

The supported CD is the final NT 4.0 MIPS build: Workstation, kernel 4.0.1381.1, with Service Pack 1, the only service pack
Microsoft shipped for MIPS. Another build or product gets a warning and the tool carries on. It stops only when the CD is not
an NT MIPS CD at all or one of our files is missing.

## Install and boot

Each family archive has its own install guide as `README.md`: the emulator settings, the routes and their pros and cons, how Setup runs
and how to boot the installed disk afterwards. The sources are `install-ip22.md`, `install-ip27.md`, `install-ip32.md` and `install-ip35.md`
in this directory, and the top-level [README](../../README.md) says what works on each machine.

## Licence and notices

One licence file covers the repository: the BSD 3-Clause licence ([LICENSE](../../LICENSE)). Third-party files keep their own
notices. Some drivers carry code from other projects, and binary releases must carry their notices. Every asset includes a `NOTICES` directory. In particular:

- This product includes software developed by Bill Paul. (The Broadcom BCM570x Ethernet driver adapts OpenBSD's `bge` driver.)
- The QLogic ISP12160 firmware inside `ql12160.sys` is QLogic's. It ships, under the licence in `NOTICES`.
- The Adaptec AIC-7880 sequencer code is Adaptec's and Justin Gibbs's, under the licence in its source header.

## Reporting what you find

Say which machine, which asset version, which emulator revision and which PROM image revision, and attach the serial log. A
result on real hardware, good or bad, is the most useful report we can get.
