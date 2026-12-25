# Windows NT 4.0 on SGI machines: first preview

shoji adds what Windows NT 4.0 for MIPS needs to run on SGI machines: firmware, HALs and drivers. This first release is a tech preview.
**It has only run in emulators, never on real SGI hardware.**

## Start here

Each guide begins with the ready-made disk: download it and boot it. Installing from your own NT CD comes after.

| Guide | Machines | Emulator |
|---|---|---|
| [Indy](install-ip22.md) | Indy (R4400) | iris, in the release |
| [O2](install-ip32.md) | O2 (R5000 and R10000) | QEMU `sgi-origami` |
| [Origin 200 and 2000](install-ip27.md) | Origin 200, Origin 2000 | QEMU `sgi-origami` |
| [Origin 300 family](install-ip35.md) | Origin 300, Fuel, Origin 350, Tezro, Onyx 350 | QEMU `sgi-origami` |

[Known issues](known-issues.md) lists what is missing or unreliable.

## Downloads

`VERSION` is to be filled in at release.

| File | What it is |
|---|---|
| `shoji-VERSION-nt4-MACHINE.chd` | A disk with NT 4.0 installed, one for each machine |
| `shoji-VERSION-FAMILY.tar.gz` | Firmware, drivers and the CD builder. `FAMILY` is `ip22` (Indy), `ip32` (O2), `ip27` (Origin 200 and 2000) or `ip35` (Origin 300 family) |
| `shoji-VERSION-iris-linux-x86_64.tar.gz` | The iris emulator for the Indy |
| `shoji-VERSION-source.tar.gz` | The source |
| `SHA256SUMS` | Checksums of the archives. Check with `sha256sum -c --ignore-missing SHA256SUMS` |

SGI's PROM images, for the routes that need one, are at [shoji.irix.fans/downloads](https://shoji.irix.fans/downloads/).

## Emulators

QEMU comes from [its own releases](https://github.com/jamesbraid/qemu-sgi-origami/releases), not from this repository.

**QEMU release:** `QEMU-VERSION`, to be filled in by [the final check pass](final-pass.md).

The Indy runs on iris. Upstream iris lacks [changes the Indy needs](../status/iris-dependencies.md), so the release carries its own build.

## What is whose

- The ready-made disks contain Microsoft's Windows NT 4.0.
- The source repository and the release archives (firmware, loaders, drivers, `sgimkiso`) contain no Microsoft files.
- The rebuilt PROMs carry SGI-derived code, and the O2's also carries SGI's art, sound and data files.
- Our code is under the BSD 3-Clause [licence](../../LICENSE). Each archive has the third-party notices in `NOTICES`. The Broadcom Ethernet
  driver adapts OpenBSD's `bge` driver: this product includes software developed by Bill Paul. `ql12160.sys` carries QLogic's firmware, and
  the Adaptec AIC-7880 sequencer code is Adaptec's and Justin Gibbs's.

## Reporting what you find

Say which machine, which release, which emulator version and which PROM image, and attach the serial log. A result on real hardware, good or
bad, is the most useful report we can get.

The tests behind each claim are in [the test records](features.md).
