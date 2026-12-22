# Booting and installing, machine by machine

This preview has no one-command launcher. The reference launcher is `tools/bootcheck/boot CHECK`: it builds the disks,
starts the emulator with the exact machine, cards and disks for that check, and drives Setup. Each section below names the
check whose set-up it describes. Read the check's entry in [the bootcheck README](../../tools/bootcheck/README.md) and its
profile in `tools/bootcheck/boot` (`setup_profile`) for every emulator argument. The tables here give only what decides
whether it works.

[Install paths](../install-paths.md) lists the other ways to install (the SGI CD on a blank disk, answered at the keyboard, among them) with their pros and cons.

Every machine installs the same way at the top level:

1. Make the install CD from your NT 4.0 MIPS CD and the machine's driver set (see [the guide](README.md#make-the-install-cd)).
2. Give the emulator an empty disk at SCSI id 1 and the CD at SCSI id 4. Setup runs unattended: text mode, a restart, GUI mode,
   a restart, and the installed system logs on by itself.
3. Boot the installed disk by the machine's own route (below).

The answer files turn off the Welcome box and give the Administrator account an empty password, so anyone who can reach
a guest installed this way can log on to it. Set a password before you connect it to a network you care about.

**One difference between the machines matters.** The checks that install NT start the Origin and Origin 300 families
through a bring-up stage (`devarc`, our own firmware stage built from this source, which does what SGI's PROM would do and then
starts NT's loader from the CD). The checks that boot the installed disk start them through SGI's own PROM and our chain
loader. Setup run through SGI's PROM and the chain loader has not been run by any check. The Indy and the O2 install from
the same firmware they then boot from.

## Indy (IP24)

| | |
|---|---|
| Emulator | iris from branch `indy/nt` (not yet in iris's main branch); machine profile `indy_ip24`, an R4400 and two 128 MiB RAM banks |
| Firmware | our little-endian PROM joined with your IP24 5.3 PROM image in one 512 KiB flash image; the steps are in `README.txt` of the Indy firmware asset |
| Start-up state | battery RAM holds `os_type` = `nt`; the CPU board's EEROM word 0 is `0xfbff` (the checks seed both: `devarc/run-iris.py`) |
| Disks | the NT disk at SCSI id 1, the install CD at id 4 |
| Install | `indy-le-prom-setup`: Setup started from the little-endian PROM; the installed system logs on at 1280 x 1024 with 8 bits per pixel |
| Boot | `indy-le-prom-desktop`: the same flash image, cold power-on to the desktop |

Setup needs an iris with the fix for unaligned accesses, which is in branch `indy/nt`. The Indy has no USB. NT's Start,
Shut Down, Restart returns to the desktop, and Shut Down passes only some of the time (see [the known issues](known-issues.md)).

## O2 (IP32)

| | |
|---|---|
| Emulator | QEMU `-M o2`, an R5000 module (or R10000) that is little-endian from power-on (`-cpu R5000,...,big-endian=off`), 1 GiB of RAM, single-threaded TCG; Setup runs add `-icount shift=3,sleep=off` |
| Firmware | our rebuild of SGI's PROM 4.18 with the NT layer inside. It is built from this repository, with no SGI image: `tools/bootcheck/o2prom-image.sh` builds the image from our source and the data files under `ip32/prom/data` |
| Disks | the NT disk at SCSI id 1 on the first AIC-7880, the CD at id 4 |
| Install | `o2-16-setup` or `o2-32-setup` (16 or 32 bits per pixel), started from the rebuilt PROM. The default driver set (`o2-setup`, 8 bits) was run through the bring-up stage |
| Boot | `o2-prom-desktop` (R5000) or `o2-r10000-prom-desktop` |

The desktop runs at 1024 x 768, 8 bits for the default set, and 1280 x 1024 at 16 or 32 bits for the other two. The O2's
byte order comes from the CPU module, so the emulator is told the module is little-endian; what a real module does is not known.

## Origin 200 and Origin 2000 (IP27)

| | |
|---|---|
| Emulator | QEMU `-M origin200` (one node, 128 MiB, one or two processors) or `-M origin2000` (one node, or two, 256 MiB) |
| Firmware | SGI's PROM stays: CPU PROM 6.156 (`-bios` on the Origin 200), plus the base I/O PROM on the Origin 2000 (the machine's `io-prom`). Our chain loader boots from the volume-header disk in the chain loader asset |
| Disks | the NT disk at SCSI id 1, the chain-loader boot disk (`boot-origin200.img` or `boot-origin2000.img`) at id 2, the CD at id 4 |
| Install | the driver set's variant, run by the bring-up stage: `origin200-setup`, `origin200-mp-setup` (two processors), `rad4-setup` (RAD4 as Setup's display), `origin2000-setup`, `origin2000-mp2-setup` (two nodes), `origin2000-rad4km-setup` |
| Boot | `origin200-prom-desktop`, `origin200-mp-prom-desktop`, `origin2000-prom-desktop`, `origin2000-mp2-prom-desktop` |

To boot the installed disk through SGI's PROM: at the PROM menu choose 5, Enter Command Monitor, and run
`boot -f dksc(0,2,8)shim install` (add `2` for a two-node Origin 2000). The machine resets. Choose 5 again and run
`boot -f dksc(0,2,8)shim commit`. The shim then switches the processors to little-endian and our layer starts NT's loader.
The checks do exactly this. `install` rewrites the machine's boot flash; on a real machine that would be a risk, which is one
more reason this release is for emulators.

The Origin 200's display is a PsiTech RAD4 (a plain framebuffer, 1280 x 1024 at 32 bits) or QEMU's VGA card. The Origin
2000's is a RAD4-KM in the XIO PCI carrier, or VGA.

## Origin 300 family (IP35)

| | |
|---|---|
| Emulator | QEMU `origin300` (two processors), `fuel` (one), `origin350`, `tezro` and `onyx350` (QEMU's topologies, one to four processors) |
| Firmware | SGI's IP35 CPU PROM 6.210, seeded into the node's flash with `qemu-sgi-machine-init`, plus our chain loader disk |
| Disks | the NT disk at SCSI id 1, the chain-loader boot disk at id 2 (`boot-origin300.img`, `boot-fuel.img` or `boot-origin350-tezro-onyx350.img`), the CD at id 4 |
| Install | the driver set's variant, run by the bring-up stage: `origin300-setup`, `fuel-setup`, `origin350-setup` or `origin350-up-setup`, `tezro-up-setup`, `onyx350-up-setup` |
| Boot | `origin300-prom-desktop`, `fuel-prom-desktop`, `origin350-prom-desktop`, `tezro-prom-desktop`, `onyx350-prom-desktop` |

At the PROM menu choose 5 and run `boot -f dksc(0,2,8)shim install`, then after the reset, choose 5 and run
`boot -f dksc(0,2,8)shim commit` (on the Origin 300 `boot -f dksc(0,2,8)nt` does the same).

None of these machines has a display of its own in the emulator. The checks put a VGA card (a Cirrus or a plain VGA device)
in a PCI slot and the installed system uses it as a stand-in. That proves the rest of the system works, and nothing about
SGI's graphics boards.

The Tezro and Onyx 350 also take a four-processor configuration; the one-processor driver set is the one that passed Setup. Use
`tezro-up-setup` and `onyx350-up-setup` first.

## After the install

- Log on as Administrator. The desktop opens at the size in the machine's table above.
- What shutting down, restarting and switching back to IRIX do on each machine is in [the feature table](features.md).
- The serial console is the first serial port in every emulator, and the checks read their results from it.
