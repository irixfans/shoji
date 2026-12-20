# Windows NT 4.0 on SGI MIPS: first preview release

shoji is firmware, hardware abstraction layers (HALs) and drivers that let Microsoft's Windows NT 4.0 for MIPS run on SGI
machines. This preview covers four families of machines, in emulation only:

| Family | Machines | Emulator |
|---|---|---|
| Indy | Indy (IP24) | iris, branch `indy/nt` |
| O2 | O2 (IP32), R5000 and R10000 modules | QEMU, `sgi-origami` branch |
| Origin 200 and 2000 | Origin 200, Origin 2000 on one and two nodes | QEMU, `sgi-origami` branch |
| Origin 300 family | Origin 300, Fuel, Origin 350, Tezro, Onyx 350 | QEMU, `sgi-origami` branch |

**Everything here has run only in an emulator. Nothing has ever been run on real SGI hardware**, and no result in this
release says how a real machine behaves. Read [the feature table](features.md) and [the known issues](known-issues.md)
before you start: several machines reach the desktop but have gaps that you will meet.

## What the release contains, and what it does not

The release assets are our own work: HALs, drivers, answer files, the chain loader and the parts of the Indy's firmware that
we wrote. **They contain no Microsoft and no SGI files.** You supply those:

| You supply | For |
|---|---|
| A Windows NT 4.0 for MIPS CD (Workstation, or Server for the Server variants), as an ISO image | every machine |
| SGI's PROM image for your machine, from a machine you own or your own archive (list below) | the machines that start from SGI's PROM |
| An emulator: iris built from branch `indy/nt` (Indy), or QEMU built from the `sgi-origami` branch (the others) | every machine |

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

## The assets

| File | What it is |
|---|---|
| `shoji-VERSION-oem-MACHINE.tar.gz` | One per machine: the driver disk (`txtsetup.oem`, the HAL and the drivers) and the answer files that make Setup run unattended, in one directory for each variant of the machine |
| `shoji-VERSION-chainload.tar.gz` | The chain loader for the Origin and Origin 300 families: the program SGI's PROM starts, our firmware layers and ready-made boot disks, with the `vhdisk` tool |
| `shoji-VERSION-indy-firmware.tar.gz` | The parts of our Indy firmware and the packer that joins them with your own PROM image into one flash image |
| `shoji-VERSION-source.tar.gz` | The source of this repository at the release commit |
| `SHA256SUMS` | Checksums of every file above. Check them before you use anything |

There is no ready-made O2 firmware. The O2 image is built from the source with your own PROM image, because the build packs
SGI's modules into it.

## Make the install CD

NT Setup reads a CD. You make the CD from your NT 4.0 MIPS CD and one of the driver sets, with `tools/ntiso`. The tool is
being written and its interface may change, so this is a placeholder. See [tools/ntiso](../../tools/ntiso/README.md) for the
current one.

```sh
# placeholder: check tools/ntiso/README.md for the real command line
tools/ntiso/ntiso --cd NT40-MIPS.iso --oem shoji-VERSION-oem-origin200.tar.gz --variant one-cpu-vga --out origin200-install.iso
```

What the tool does, in words: it lays the driver set's `cd/` directory over a copy of your NT CD's root, extends `TXTSETUP.SIF`
so text-mode Setup installs our HAL and drivers, and writes an ISO. Your NT CD is never modified and nothing of Microsoft's
is copied into the release.

## Install and boot

[install.md](install.md) has the steps for each machine: the emulator settings, which firmware starts the machine, how Setup runs
and how to boot the installed disk afterwards.

## Licence and notices

Our code is under the BSD 3-Clause licence ([LICENSE](../../LICENSE)). Some drivers carry code from other projects, and
binary releases must carry their notices. Every asset includes a `NOTICES` directory. In particular:

- This product includes software developed by Bill Paul. (The Broadcom BCM570x Ethernet driver adapts OpenBSD's `bge` driver.)
- The QLogic ISP12160 firmware inside `ql12160.sys` is QLogic's, redistributed under the licence in `NOTICES`.
- The Adaptec AIC-7880 sequencer code is Adaptec's and Justin Gibbs's, under the licence in its source header.

[publication-checklist.md](publication-checklist.md) lists the files in the source tree that are not ours or cannot be
published as they stand.

## Reporting what you find

Say which machine, which asset version, which emulator revision and which PROM image revision, and attach the serial log. A
result on real hardware, good or bad, is the most useful report we can get.
