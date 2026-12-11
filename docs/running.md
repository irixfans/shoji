# Running the machines that reach the NT desktop

This page says how to build and boot each machine in this tree that reaches the NT 4.0 desktop, with `tools/build` and
`tools/bootcheck`. The facts come from the check files in [`tools/bootcheck/checks`](../tools/bootcheck/checks), the
READMEs and the notebooks. Where a fact rests on one of those alone, the page says so, and what is unsure is marked.
Every result is from an emulator. None of these machines has been run on real hardware.

## What reaches the desktop

| Machine | Checks | Emulator | Firmware path | Result |
|---|---|---|---|---|
| Indy (IP24) | `indy-desktop`, `indy-restart`, `indy-setup` | iris, branch `indy/nt` | the stock PROM with a hook, then devarc (the stock-PROM route, built) | logon and desktop; a restart keeps a boot variable |
| O2 (IP32) | `o2-prom-desktop`, `o2-r10000-prom-desktop` (primary); `o2-desktop` | QEMU `sgi-origami` `0e2174a57e9` | `o2-prom-desktop`: the little-endian PROM rebuild with the layer inside, on a module whose mode PROM selects little-endian (the primary route, R5000 and R10000). `o2-desktop`: devarc at reset (proving path, retiring) | logon, desktop, System Properties and winmsd |
| Origin 200 (IP27) | `origin200-desktop`, `origin200-mp-desktop` | QEMU `sgi-origami`, `fcb8415d77e` | devarc at reset (proving path). Through the stock PROM and the chain loader: `origin200-prom-desktop`, `origin200-mp-prom-desktop` (built, [chain-load](designs/chain-load.md)) | logon and desktop, one and two processors |
| Origin 200, serial and network | `origin200-serial`, `origin200-net` | the same | the same | COM1 moves a file both ways; ping both ways |
| Origin 2000, one node (IP27) | `origin2000-desktop` | QEMU `sgi-origami` `0b261798b42` or later (the carrier's catalogue slots) | devarc at reset (proving path). Through the stock PROM, the base I/O PROM and the chain loader: `origin2000-prom-desktop` (built, [chain-load](designs/chain-load.md)) | logon and desktop on a RAD4-KM in the XIO PCI carrier |
| Origin 2000, two nodes | `origin2000-mp2-desktop` | the same | the same; through the stock PROM, the base I/O PROM and the chain loader with node count 2: `origin2000-mp2-prom-desktop` (built, [chain-load](designs/chain-load.md#36-two-processors-and-two-nodes)) | logon and desktop, two processors, the same display |
| Origin 2000, three and four nodes | `origin2000-3node-server-desktop`, `origin2000-4node-server-desktop` | the same | devarc at reset: the stage numbers nodes 2 and 3 through the module's routers and offers each node's RAM; one processor on each node, NT Server (licensed for four) | not run |
| Origin 300 (IP35) | `origin300-logon`, `origin300-mp-logon`, `origin300-desktop`, `origin300-usb` | QEMU `origin300`, `d48d8dabc8b` (and held draft an earlier change for the logon screen; an earlier change on it for the Cad Duo) | devarc at reset (proving path); through the stock PROM 6.210 and the chain loader: `origin300-prom-desktop` (built, [chain-load](designs/chain-load.md)) | the Begin Logon screen on one or two processors; the desktop with a Cad Duo keyboard (`origin300-desktop`) or with the board's USB keyboard and mouse (`origin300-usb`) |
| Fuel (IP34) | `fuel-prom-desktop` | QEMU `fuel`, `b5d0e2ed2da` | through the stock PROM 6.210 and the chain loader ([chain-load](designs/chain-load.md)); the disk is the onboard ISP12160 under `ql12160.sys` | logon and desktop on one processor, the IOC3's PS/2 keyboard, System Properties and winmsd (identifier `SGI-IP35`) |
| Origin 350 (IP53) | `origin350-prom-desktop` | QEMU `origin350` with an earlier change (`e5558ae9d39`) | through the stock PROM 6.210 and the chain loader; the disk is the IO9's ISP12160 under `ql12160.sys`, the display a VGA fixture in head 0 | logon and desktop on one processor, the IOC4's PS/2 keyboard (`ioc4kbd.sys`), COM1 on the IOC4's UART 1 (`ioc4ser.sys`, its loopback only), System Properties and winmsd (identifier `SGI-IP35`) |
| Tezro, one processor (IP53) | `tezro-prom-desktop` | QEMU `tezro,topology=tezro-one-processor` with an earlier change (`e5558ae9d39`) | the Origin 350's route unchanged: one PIC at widget 15; the display is a VGA fixture in head 0, where a real Tezro has a TI bridge | logon and desktop, the IOC4's PS/2 keyboard, COM1 under `ioc4ser.sys` (loopback only), System Properties and winmsd (identifier `SGI-IP35`, one processor listed) |
| Octane and Octane2 (IP30) | `octane-desktop`, `octane2-desktop` | QEMU `octane` and `octane2`, `e5dd758b28e`; emulator only | devarc at reset (proving path); target: a little-endian module and PROM rebuild, not started | logon and desktop, one processor |

Firmware order (owner direction 2026-11-26, [replan section 4](plans/replan.md#4-firmware-the-authentic-route-per-machine)): the target on each
machine is the route that uses its real hardware mechanism, and the checks that name a stock PROM (`*-prom-desktop`, [chain-load](designs/chain-load.md))
are landing. The reset-vector boots in this table are the bring-up tool's, kept green and never retired.
`origin200-prom-desktop`, `origin200-mp-prom-desktop`, `origin2000-prom-desktop`, `origin2000-mp2-prom-desktop`, `origin300-prom-desktop`, `fuel-prom-desktop`, `o2-prom-desktop` and `o2-r10000-prom-desktop` exist; the other `*-prom-desktop` names are placeholders until those checks land.

`origin300-stop7b` is the Origin 300 check that expects a kernel stop with `ql10wnt` switched off. `o2-ntdll` runs the O2
under devarc up to its missing display driver, the step before `o2-desktop`.

## Build and boot

Build the checks' inputs once. `tools/build check` needs no kits. `NT_KITS=<mirror> tools/build images` builds the HALs
and drivers and needs the NT 4.0 kits, which are not in this repository. `tools/bootcheck/stage-build WORK BUILD` builds
each port's HAL, the drivers the checks install and the Indy restart check's test program, and copies them to `BUILD`.

`tools/bootcheck/boot CHECK` then builds the disk, runs the machine and compares the serial console and screenshots with
the check file. It reads these variables, all absolute paths:

- `WORK`: a scratch directory for outputs and runs.
- `BUILD`: the directory `stage-build` filled.
- `INSTALLED`: a raw image of a Jazz-made NT 4.0 MIPS install, made by installing NT 4.0 on QEMU's `magnum` machine with
  Microsoft's PROM (the shared notebook, 2026-11-22).
- `NT_KITS`: the software mirror, for the NT 4.0 CD.
- `IRIS`, `QEMU`, `QEMU_O2`: the emulator for each machine (below).
- `STAGE`: `devarc` (the default), the bring-up tool, never a route ([authentic-firmware section 4](designs/authentic-firmware.md#4-the-arc-library-and-the-bring-up-tool)).
- `RAMDISK`: `1` runs devarc's RAM-disk mode on the O2, Origin and Indy checks, where the loader's files come from an image in RAM and the stage drives no controller. The default reads the disk through the stage.
- `SECS`: caps the run length.

The toolchain runs in the `localhost/shoji-kits` image by default (`TOOLCHAIN_IMAGE`). Leave `TMPDIR` unset for the
container steps: it makes wine segfault. A check takes about eight minutes on the Origin, about ten for the O2, and the
Indy desktop run is capped at 420 seconds (the restart check at 720).

## Indy (IP24) on iris

The checks are `indy-desktop`, `indy-restart`, `indy-gdi-scene`, `indy-gl-scene`, `indy-stop` (a bug check after the desktop, [notebook](notebooks/graphics.md#2026-11-28-the-stop-screen-over-the-indy-desktop-and-the-recorders-cost)), `indy-prom-desktop` and `indy-setup`. Iris is the emulator. Every Indy check needs iris `indy/nt` (little-endian CPU, doubleword-invariant memory, the EEROM byte-order latch): the stub stores for that memory and cannot start on `spike/indy-ps2-tab`. `indy-prom-desktop` is the check for the real route. `IRIS` names the directory holding `iris` and
`mkvh`, built from iris `indy/nt`, which has the `prom_patch` option.

The firmware is SGI's stock PROM, patched at load by iris's `prom_patch` (devarc's hook; the image of a modified PROM chip), which loads the big-endian stub
from the volume-header disk. The stub hands over to devarc (the `ip22` front-end in [devarc](../devarc/README.md)), which reads the disk itself. The notebook's ten runs are of that build, then called the ARC stage.

The disk is the Jazz-made install on the WD33C93A (`wd33c93.sys`, which the boot script names `wdhpc3`). The display is
`newport.sys` at 1280 by 1024, 8 bits, drawn by our display driver `newport.dll` in `framebuf.dll`'s place; `indy-gdi-scene` adds a fixed GDI scene and counts its register stores ([graphics notebook](notebooks/graphics.md#2026-11-27-the-indy)); `indy-gl-scene` adds our OpenGL driver `newptgl.dll` and a fixed OpenGL scene ([notebook](notebooks/graphics.md#2026-11-27-the-opengl-chain-on-the-indy)), drawn once as pixels and once as REX3 spans ([notebook](notebooks/graphics.md#2026-11-27-rex3-draws-the-opengl-frame-on-the-indy)). The keyboard is the stock `i8042prt.sys` on the Indy's own 8042. Stock
`serial.sys` is switched off, because it crashes on the Indy's Zilog controller.

```sh
IRIS=/path/to/iris-dir WORK=... BUILD=... INSTALLED=... NT_KITS=... tools/bootcheck/boot indy-desktop
```

It works: logon and the desktop, in ten of ten runs. In three of three runs, Start, Shut Down and Restart returns NT to logon
and the desktop, and a boot variable NT set before the restart is still there after it.

`indy-setup` runs NT Setup itself on iris `indy/nt`: `setupldr` from a CD at SCSI id 4, text mode, GUI mode, two restarts and the installed system to the desktop and the proof screens. Setup's text mode draws into `newport.sys`'s shadow frame buffer ([notebook](notebooks/windy.md), 2026-11-27), and the installed system runs `newport.sys` and `newport.dll`, installed by Setup from an OEM display entry: the run keeps the disk and `tools/ntsetup/checkdisplay` reads it back.

Not shown: the HAL's return to the PROM from NT (`SIN`); a one-bank Indy; anything
on hardware.

Proof: the [Indy notebook](notebooks/windy.md), 2026-11-24. Screenshots: [desktop](notebooks/windy/indy-desktop-ntarc.png),
[restart logon dialog](notebooks/windy/indy-restart-logon-dialog.png),
[restart desktop](notebooks/windy/indy-restart-desktop.png). Boot logs:
[ten desktop runs](notebooks/windy/indy-desktop-ntarc-10-boots.boot.txt),
[one restart run](notebooks/windy/indy-restart-ntarc.boot.txt).

## Indigo2 (IP22) on iris

The checks are `indigo2-desktop` and `indigo2-prom-desktop`, on iris `indy/nt` with `DEVARC_IRIS_MACHINE=indigo2_ip22` (the boot script sets it): an R4400,
Newport graphics, the PS/2 keyboard, the WD33C93A on the first of its two controllers. The route is the Indy's: iris's built-in IP22 5.3 Rev E PROM,
patched at load with the 25-word hook at that image's flip routine (`0xbfc01f00`, the call site `0xbfc003f4` is the same as the Indy's), the stub from the
volume header (`devarc/build.sh ip22` with `FEATURES=,newport,indigo2` builds the stub, hook and layer for it), the EEROM flip and `WR_ST`. The same HAL runs
on both boards and names the board from the IOC's system ID (`Windigo2 HAL (IP22 Indigo2)`). `indigo2-prom-desktop` also requires the layer's CPUCTRL0 line to read
LITTLE 1 and EEROM word 0 `0xfbff`; on this iris the two checks take the same route. Not shown: the second SCSI controller, EISA, GR2 or Impact graphics, an R5000,
the Indigo2's INT2 beyond what the keyboard and disk need, a power-off return to the PROM, hardware. Proof: the [Indy and Indigo2 notebook](notebooks/windy.md), 2026-11-27.

## O2 (IP32)

The primary check is `o2-prom-desktop`. It boots the little-endian rebuild of SGI's PROM 4.18 with the NT ARC layer as a segment of
its image, on QEMU's R5000 module, and ends logged on with System Properties and winmsd open: the PROM starts, waits five seconds for
Esc, offers the boot to the layer, which reads the Jazz-made disk through the PROM's own SCSI layer and runs `osloader`. There is no
separate ARC stage. `QEMU_O2` names the `qemu-system-mips64` binary, `sgi-origami` `0e2174a57e9` (the same as `QEMU`);
`PROM_UNPACK` is promkit's unpack of SGI's PROM 4.18 (`promkit unpack ip32prom.image --out DIR`, sha256 `11230c35...`), whose bitmaps the
rebuilt PROM's graphical console copies at build time.

```sh
QEMU_O2=/path/to/qemu-system-mips64 PROM_UNPACK=... WORK=... BUILD=... INSTALLED=... NT_KITS=... tools/bootcheck/boot o2-prom-desktop
```

**Byte order is a module variant, not a flip.** The shipped O2 is big-endian and SGI's PROMs are big-endian code, so the target is a
CPU module whose mode PROM stream says little-endian (R5000 stream bit 8 clear; the sdz-mods mode-PROM emulator is the public example of such
a module). QEMU models that module as a launch property, `-cpu R5000,...,big-endian=off`, applied before the first instruction and
never touched again: no monitor command, no `x-` switch, no restart hack on this route (`devarc/run-qemu.py` sets byte order by monitor only for the
Origin and Octane boards). That the byte order of an
R5000-family CPU comes from the module's stream and nothing software can change is established for the processor (VR5000 manual) and unknown for the O2
module's wiring; that this module variant exists on the owner's module is inferred. What a little-endian CPU gets from CRIME, MACE and
GBE is unknown, and the model's byte-address view of them is an approximation (see [authentic-firmware](designs/authentic-firmware.md), section 3.2).

The disk is the Jazz-made install on the first AIC-7880, read through the PROM's SCSI layer and by the stock `aic78xx.sys` under NT. The display is
`crime.sys` with our display driver `crime.dll` (1024 by 768, 8 bits for these checks; `o2-gdi-scene-8`, `-16` and `-32` run 1280 by 1024 at each depth and count the scene's stores, [graphics notebook](notebooks/graphics.md#2026-11-27-the-o2); `o2-stop` bug-checks after the desktop and requires the HAL's blue STOP screen with nothing of the desktop left) and the keyboard `macekbd.sys`. The three checks above were run with `gbe.sys` and `framebuf.dll` when the proof below was taken. Both modules reach the desktop: `o2-prom-desktop` on the R5000 and `o2-r10000-prom-desktop` on the R10000 (the same command with the other check name; its byte order is mode word bit 15, established for the CPU and CRIME 1.5).
The R10000 failed until the O2 HAL told the kernel 64 TLB entries and kept its page-flush window wired ([notebook](notebooks/windo2.md), 2026-11-26).

Proof: the [O2 notebook](notebooks/windo2.md), 2026-11-26, with screenshots and the boot log.

`o2-desktop` is the proving path: devarc's `o2` front-end ([devarc](../devarc/README.md)) at the reset vector, which does the PROM's
CRIME, MACE, AIC-7880 and GBE set-up itself, and reads the disk. It stays green as a bring-up check.

```sh
QEMU_O2=/path/to/qemu-system-mips64 WORK=... BUILD=... INSTALLED=... NT_KITS=... tools/bootcheck/boot o2-desktop
```

It works: the logon dialog and the desktop, in four runs of about 520 seconds each, on a host at a load average of about 230. Not shown for it:
a run on a quiet host; the CD path (`setupldr`), since no CD was on the bus; the stage's AIC-7880 start (SCSI ID 7, no SEEPROM, a 32 ms
selection timeout), which the devarc README rates as an approximation; anything on hardware. Proof: the [O2 notebook](notebooks/windo2.md),
2026-11-24 ([logon dialog](notebooks/windo2/o2-desktop-ntarc-logon-dialog.png), [desktop](notebooks/windo2/o2-desktop-ntarc-desktop.png),
[boot log](notebooks/windo2/o2-desktop-ntarc.boot.txt)).

## Origin 200 (IP27)

The checks are `origin200-desktop`, `origin200-mp-desktop`, `origin200-serial` and `origin200-net`. The emulator is QEMU's
`sgi-origami` branch at `fcb8415d77e`, the commit the notebook records, named by `QEMU`.

The firmware here is devarc, the current proving path (`RAMDISK=1` boots its loader's files from a RAM image instead). The flash
image is ours and runs little-endian through QEMU's byte-order setting (`x-cpu-byte-order little`, which `devarc/run-qemu.py` sets), and the
stock PROM is not used. The target is the stock PROM plus the chain loader ([chain-load](designs/chain-load.md)), landing.

The disk is the Jazz-made install on the ISP1040, read by the stock `ql10wnt.sys`. The keyboard is `ioc3kbd.sys`. The
display is `rad4.sys` on a PsiTech RAD4 in slot 5 for `origin200-desktop` (1280 by 1024, 32 bits), and QEMU's VGA card
with `bochsvga.sys` (an emulated-device driver) for the other checks. `origin200-serial` puts `ioc3ser.sys` in place of `serial.sys`, with the IOC3's
port B as COM1. `origin200-net` puts `ioc3net.sys` in place of the Jazz adapter's driver.

```sh
tools/bootcheck/boot origin200-desktop
RAMDISK=1 tools/bootcheck/boot origin200-desktop    # the RAM-disk mode
tools/bootcheck/boot origin200-mp-desktop          # two processors
tools/bootcheck/boot origin200-serial
```

`origin200-net` needs an install that already has TCP/IP. Make it once, as the [bootcheck README](../tools/bootcheck/README.md)
describes, and set `INSTALLED` to it. The check sends ten pings from NT to the host and ten from the host to NT.

It works: the desktop on the RAD4 and on the VGA card, with one and with two processors. The notebook records 128 of 128
passes for each multiprocessor check after its fixes (2026-11-24). Under `-accel tcg,thread=single` the Origin boots still
stopped in 29 of 32 runs with 0x3B, so the checks use the default MTTCG. COM1 moved a 4 KiB file both ways at 9600 and at
115200 baud. Ping got ten replies each way.

The station address is the `NetworkAddress` registry value if there is one, else the PROM's `eaddr`, else the IOC3's one-wire part (`ioc3net.sys`
reads QEMU's add-only part; the HAL's `eaddr` also reads a UniqueWare record, family `0x91`, as IRIX does). Not shown: the one-wire read on real
hardware; TCP under load; multicast; the other 12 RAD4 modes.

Proof: the [Origin notebook](notebooks/origint.md), 2026-11-24. Screenshots:
[RAD4 desktop](notebooks/origint/origin200-rad4-desktop.png),
[ARC stage desktop](notebooks/origint/origin200-desktop-ntarc.png),
[two processors, ARC stage](notebooks/origint/origin200-mp-desktop-ntarc.png),
[ping](notebooks/origint/origin200-net-ping.png),
[serial, after the copies](notebooks/shared/drivers/origin200-serial-done.png). Boot logs:
[RAD4](notebooks/origint/origin200-rad4-desktop.boot.txt),
[net](notebooks/origint/origin200-net.boot.txt),
[serial](notebooks/shared/drivers/origin200-serial.boot.txt).

## Origin 2000 (IP27)

The checks are `origin2000-desktop` (one node) and `origin2000-mp2-desktop` (two nodes, one processor each, 256 MiB, NT's
multiprocessor kernel). The emulator is QEMU's `origin2000` machine from `sgi-origami` at `0b261798b42` or later, in the
`origin2000-deskside` topology with the IO6G BaseIO. The firmware is devarc at reset (the proving path; its RAM-disk mode does not know the PCI
carrier). The target is the stock PROM plus the chain loader, landing. The disk is read by `ql10wnt.sys`.

The display is `rad4.sys` on a PsiTech RAD4-KM, PsiTech's own Origin 2000 card, in the XIO PCI carrier in slot 2 (QEMU's
`-device sgi-pci-carrier,slot=io2,id=io2 -device psitech-rad4,bus=io2.0,addr=0,product=rad4-km`, which `tools/bootcheck/boot` adds),
at 1280 by 1024, 32 bits. The carrier is a second Bridge, PCI bus 1. The keyboard is `ioc3kbd.sys`, on the IO6G.

```sh
tools/bootcheck/boot origin2000-desktop
tools/bootcheck/boot origin2000-mp2-desktop
```

It works: the logon dialog and the desktop on the RAD4-KM on one node and on two, System Properties and winmsd naming `SGI-IP27`, and
the HAL's boot text and a deliberate STOP screen on the card (2026-11-25). The notebook records 128 of 128 passes for the two-node
check on the earlier VGA fixture, after its fixes (2026-11-24); the RAD4-KM runs are single boots.

Not shown: repeated boots on the RAD4-KM; the carrier's interrupts and DMA, and a second card in it; the serial and network drivers on
this machine; a real carrier or card.

Proof: the [Origin notebook](notebooks/origint.md), 2026-11-25. Screenshots:
[logon dialog](notebooks/origint/origin2000-rad4km-logon-dialog-20261125.png),
[desktop](notebooks/origint/origin2000-rad4km-desktop-20261125.png),
[System Properties](notebooks/origint/origin2000-rad4km-sysdm-20261125.png),
[boot text](notebooks/origint/origin2000-rad4km-boot-text-20261125.png),
[STOP screen](notebooks/origint/origin2000-rad4km-stop-20261125.png),
[two nodes](notebooks/origint/origin2000-mp2-rad4km-desktop-20261125.png). Boot logs:
[one node](notebooks/origint/origin2000-rad4km-desktop.boot.txt),
[two nodes](notebooks/origint/origin2000-mp2-rad4km-desktop.boot.txt). Earlier, on the VGA fixture, 2026-11-24:
[one node, ARC stage](notebooks/origint/origin2000-desktop-ntarc.png),
[two nodes](notebooks/origint/origin2000-mp2-patch-free.png),
[two nodes, after the interrupt fix](notebooks/origint/origin2000-mp2-s8-fix-desktop.png). Boot logs:
[two nodes](notebooks/origint/origin2000-mp2-patch-free.boot.txt),
[one node, ARC stage](notebooks/origint/origin2000-desktop-ntarc.boot.txt).

## Origin 300 (IP35)

The checks are `origin300-logon`, `origin300-mp-logon` (two processors), `origin300-desktop` (a Cad Duo keyboard), `origin300-usb` (the board's USB keyboard and mouse) and `origin300-stop7b`. The emulator is QEMU's
`origin300` at `d48d8dabc8b`, with the IP35 byte-order restart (an earlier change) and the XBridge little-endian mode (an earlier change), both
landed. The logon checks also need held draft an earlier change, which wires head E's option slots to their interrupts, and
`origin300-desktop` needs an earlier change on it, which wires the Cad Duo's interrupt. The
notebook's two-processor run used QEMU `e5dd758b28e` with an earlier change cherry-picked.

The firmware here is always devarc at reset (the proving path). It writes the Bedrock's memory
configuration before it touches RAM, which a RAM disk loaded by the emulator would precede, so this board has no RAM-disk mode. The target is the stock PROM plus the chain loader, landing.

The disk is the Jazz-made install behind an ISP1040 option card in head E, read by `ql10wnt.sys`. `origin300-logon` puts
QEMU's VGA card in head E's second slot with `bochsvga.sys`. The IOC3 is on head F, presented to NT as PCI bus 1 in the
two-processor check; the one-processor logon check has no drivers on it.

```sh
tools/bootcheck/boot origin300-logon
tools/bootcheck/boot origin300-mp-logon
tools/bootcheck/boot origin300-stop7b
```

It works: NT starts, the HAL reports the Count rate (about 250 MHz), and the logon check reaches the Begin Logon screen with
the Service Control Manager's box for the drivers the machine does not describe. With `ql10wnt` off, the kernel stops with
0x7B and C0000034 (the boot device's ARC name has no driver), which is what `origin300-stop7b` expects.

On two processors, `origin300-mp-logon` runs NT's multiprocessor kernel. The IOC3 is on PCI bus 1, where `ioc3kbd.sys` and
`ioc3ser.sys` find it, and the serial loopback passes at 9600 and 115200 baud. The screen shows Begin Logon with no Service
Control Manager box over it (notebook, 2026-11-24, later entry).

The IO-8 board has no PS/2 ports, so the IOC3 keyboard path finds nothing there. Input comes from a Cad Duo
(`origin300-desktop`) or from the board's USB keyboard and mouse on the Lucent OHCI at head F (`origin300-usb`, which runs
`usbohci.sys` on our USB stack; the driver polls, and the interrupt route is not known). Device interrupts on the second processor are not enabled. On the base topology, without an earlier change,
`ql10wnt` waits for an interrupt that never arrives.

Proof: the [IP35 notebook](notebooks/ip35.md), 2026-11-24. Screenshots:
[Begin Logon](notebooks/ip35/origin300-logon.png),
[two processors](notebooks/ip35/origin300-mp-logon.png). Boot logs:
[logon](notebooks/ip35/origin300-logon.boot.txt),
[two processors](notebooks/ip35/origin300-mp-logon.boot.txt),
[stop 0x7B](notebooks/ip35/origin300-stop7b.boot.txt).

## Octane and Octane2 (IP30)

The checks are `octane-desktop` and `octane2-desktop`, which reach the desktop, and `octane-logon`, which reaches the Begin
Logon screen with the Service Control Manager's box. `octane-stop7b` is the Octane check that stops with 0x7B and `ql10wnt`
switched off. The emulator is QEMU's `octane` or `octane2` machine on the `sgi-origami` branch at `e5dd758b28e` (an earlier change,
merged), set as `QEMU`. The boot script runs the machine with `-M octane,x-heart-bank-wrap=on` and sets
`x-cpu-byte-order little`, which restarts the CPU at the reset vector in flash.

The firmware is always devarc's `ip30` front-end ([devarc](../devarc/README.md)). It replaces
the PROM at the reset vector, so the stock PROM is not used. This is the proving path; the target is a little-endian module and a rebuilt PROM, not started. The disk is the Jazz-made install on the onboard ISP1040, read by
`ql10wnt.sys`. The keyboard is `ioc3kbd.sys` on the IOC3. The display is QEMU's VGA card with `bochsvga.sys` in the onboard
Bridge's slot 5. No Octane has that slot, so the card is a fixture.

This is emulator only. A real Octane has no RAM at physical 0 and does not start little-endian. The route relies on two QEMU
properties for that: the bank wrap, which lets RAM answer at physical 0 once the stage rewrites HEART's bank descriptor, and
the restart. The replan accepts this under ruling 15.

```sh
tools/bootcheck/boot octane-desktop
tools/bootcheck/boot octane2-desktop
```

It works: the Logon Information dialog and the desktop, on one processor. `octane` is an R10000 with 128 MiB. `octane2` is an
R12000 with 256 MiB, of which NT gets 255 MiB because HEART's registers lie in the rest. `octane-stop7b` stops with 0x7B and
C0000034, since nothing serves the boot device's ARC name, which is what it expects.

Not shown: a restart. QEMU's HEART has no cold-reset bit, so `HalReturnToFirmware` does nothing on the model. Also: more than
one RAM bank; a second processor; the IOC3's serial ports and Ethernet; the PCI module, graphics boards and audio; anything on
hardware.

Proof: the [Octane notebook](notebooks/octane.md), 2026-11-24. Screenshots:
[logon dialog](notebooks/octane/octane-logon-dialog.png), [desktop](notebooks/octane/octane-desktop.png),
[Octane2 desktop](notebooks/octane/octane2-desktop.png). Boot logs:
[octane-desktop](notebooks/octane/octane-desktop.boot.txt), [octane2-desktop](notebooks/octane/octane2-desktop.boot.txt),
[octane-stop7b](notebooks/octane/octane-stop7b.boot.txt).

## What no check covers

- Real hardware. Every result above is from an emulator.
- The target firmware route on each machine other than the Indy. The Origin, O2 (except `o2-prom-desktop`), Origin 300 and Octane boots above are
  the proving path: our image at the reset vector, started little-endian through QEMU's settings. The chain loader, then the rebuilt
  PROMs, are the next steps, per the [replan](plans/replan.md), section 4.
- Origin 2000 RAD4-KM display, and the Origin 2000's serial and network drivers.
- Origin 300 keyboard and desktop.

The designs for each machine are in [designs/](designs/), and the engineering notebooks are linked from
[notebooks/README.md](notebooks/README.md).
