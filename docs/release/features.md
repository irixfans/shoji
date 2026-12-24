# What works, per machine

**Everything here is emulation only. Nothing has ever been run on real SGI hardware.** An emulator is a model written from
manuals, public drivers and captures. A pass here means NT behaved on the model. It does not mean a real machine would.

## How to read the tables

A check is an automated boot test in [`tools/bootcheck`](../../tools/bootcheck/README.md): it starts the emulator, drives the
guest by keyboard and mouse, and compares the serial console and screenshots with recorded expectations. The dates are those
of the newest recorded run (all in December 2026).

| State | Meaning |
|---|---|
| works | A named check passed on the route this release uses, on or after 2026-12-10, and the check has not changed or failed since |
| partial | Some of the feature works, **or** the check passed only on another route (named in the row), **or** it has also failed recently for a cause nobody has found, **or** it works with a stated gap |
| missing | No check passes. The row says whether it is not built, not run, or failing |

The **route** is how the machine starts. On the Indy it is our little-endian PROM built from your own PROM image,
and on the O2 our little-endian PROM built from our source, with no SGI image. On
the Origin 200, Origin 2000 and Origin 300 families the release route is SGI's own PROM plus our chain loader, which switches
the processors to little-endian. Our own little-endian PROM also starts some of those machines, and the tables say which
checks passed on it.
The checks that **install** NT start the machine from our bring-up stage instead (a small firmware of ours that does what the
PROM would do). So do most of the checks of serial, network, crash dump and profile on the Origin 200 and 2000. On the Origin
300 family every network and serial check goes through SGI's PROM and the chain loader.
The same HAL and drivers run in both, so a bring-up pass is real evidence for the driver, but it is not a pass on the route
the release uses, and the tables say so. Where a row says "partial (bring-up stage)", that is the reason.

Several checks failed in one of three runs on 2026-12-19 and passed in the others, with no cause found. Rows name this
where it happened. Hosts in these runs were heavily loaded, so no run time says anything about speed.

## Indy (IP24)

Emulator: iris, branch `indy/nt` (not yet in iris's main branch). Route: our little-endian PROM, built from your IP24 5.3
image, for every check below, Setup included since 2026-12-20. The Indigo2 (IP22 Rev E) is not a release family. Its results
appear in the Setup and switch rows below.

A second route needs no PROM image: devarc's flash (`ip22rom`), a whole PROM with nothing of SGI's in it. Its video timings have not been
tried on a real monitor. `indy-rom-desktop` (`indy-le-prom-desktop` started from that flash) and `indy-rom-blank-iso-setup` (the blank-disk
install from it, 39 of 39 assertions) passed on 2026-12-23 and 24 on the iris the release builds. The other rows below are for the rebuilt PROM.

| Feature | State | Check, date and notes |
|---|---|---|
| Start from our PROM to the desktop | works | `indy-le-prom-desktop` 2026-12-19, `indy-desktop` 2026-12-19. One R4400SC processor |
| Install (unattended Setup) | works | `indy-setup` 2026-12-20, from our PROM image (`indy-le-prom-setup` is the same check). Setup leaves the desktop at 1280 x 1024, 8 bits. Indigo2: `indigo2-setup` passed 2026-12-18 through SGI's PROM with our hook, and 2026-12-20 from our little-endian PROM image on an iris with neither the PROM patch nor the low-memory alias but with the batch byte-order fix (shoji `609836ec`, `ce52e4b4`) |
| Install from the SGI CD on a blank disk | works | `indy-blank-iso-setup` passed twice on 2026-12-22 (18 of 18 install assertions): `arcinst` partitions the disk, text mode and GUI mode are answered by key with no answer file, the desktop is at 1280 x 1024 on `newport`. Indigo2 (not a release machine): `indigo2-newport-blank-iso-setup` and `indigo2-express-blank-iso-setup` passed the same way, 18 of 18. The Indigo2 with an IMPACT board, `indigo2-impact-blank-iso-setup`, installs the same way on the emulator. An attended install installs the OpenGL driver and the audio driver, and the Ethernet adapter once the user picks it from Setup's network page (`indy-blank-iso-setup` requires all three) |
| Restart | works | `indy-restart` 2026-12-19: Start, Shut Down, Restart returns to the desktop |
| Shut down | partial | `indy-poweroff` passed 2026-12-19 but failed on 2026-12-18 in two of three runs: the console ends one word short of "computer." A fix is in and has one passing run |
| Disk and CD | works | WD33C93A SCSI, our miniport. Every check boots from it; Setup reads the CD at SCSI id 4 |
| Network | works | `indy-net` 2026-12-19: `seeq8003.sys`, ten of ten pings answered by iris's gateway. Nothing beyond ping is tested |
| Keyboard and mouse | works | Keyboard in every check; the mouse clicks through Setup (`indy-setup` 2026-12-18) |
| Serial | partial | `sccser.sys`. `indy-serial` passed 2026-12-21, a 4 KiB file both ways at 9600 and 38400 baud, after the driver stopped its load-time loopback test. That run used an earlier iris build, not the one this release ships |
| Graphics | partial | Newport at 1280 x 1024, 8 bits only (no 24-bit mode). Drawing: `indy-gdi-scene` 2026-12-19, accelerated. OpenGL: `indy-gl-scene` 2026-12-19 draws one test scene, with the CPU doing geometry; both ran with bench builds of the drivers that count register stores |
| Sound | partial | HAL2: `indy-audio-install` and `indy-audio` 2026-12-19: playback and the volume control match the source. No recording |
| Crash dump | works | `indy-dump` 2026-12-19: STOP, dump, restart, `MEMORY.DMP` written |
| Profile interrupt | works | `indy-profile` and `indy-profile-floor` 2026-12-19 |
| STOP screen | works | `indy-stop` 2026-12-19 |
| Switch to IRIX and back | partial | `indy-os-type` and `indigo2-os-type` passed 2026-12-21 (one run each): SGI's PROM autoboots a small `nt` program from the volume header, which switches the CPU to NT. They need an iris build with a byte-order fix that is not yet in `indy/nt`. The way back, `indy-return`, failed 2026-12-21 (one run): SGI's half printed its diagnostics banner and then noise on iris, so no IRIX login. `indigo2-return` was not run |
| R5000 processor | missing | An R5000 starts big-endian, and devarc's flash says so on the serial console and stops. Where the R5000 module takes its byte order from is [not known](../../ip22/prom/README.md#the-little-endian-build), and iris starts every R5000 big-endian |
| USB, NT Server | missing | The Indy has no USB. No Server check exists |

## O2 (IP32)

Emulator: QEMU `sgi-origami`, `-M o2`. Route: our little-endian rebuild of SGI's PROM 4.18, built from our source and the data files
in `ip32/prom/data`, with no SGI image. The O2's byte order comes from the CPU module. The emulator is started with a little-endian module, which is
an assumption about a module nobody has measured.

| Feature | State | Check, date and notes |
|---|---|---|
| Start from our PROM to the desktop | works | `o2-prom-desktop` 2026-12-19 on the R5000, `o2-r10000-prom-desktop` 2026-12-19 on the R10000. One processor, 1 GiB of RAM in the emulator |
| Install (unattended Setup) | works | `o2-16-setup` and `o2-32-setup` 2026-12-19, from our PROM. The 8-bit default set's `o2-setup` also passed 2026-12-19 (20 of 20 install assertions) on the bring-up stage |
| Install from the SGI CD on a blank disk | partial (bring-up stage) | `o2-blank-iso-setup` passed 2026-12-21 and again 2026-12-22; 12 of 12 install assertions. It needs the bring-up firmware, because the PROM's layer has no disk write path for `arcinst` yet |
| NT Server install | works | `o2-server-setup` 2026-12-18, from our PROM. No Server desktop check |
| Disk and CD | works | AIC-7880 under Microsoft's own `aic78xx.sys`. Every check boots from it |
| Network | works | `o2-net-node` 2026-12-19 on our PROM; `o2-net` 2026-12-19 (ping both ways, packets counted; the record does not say which route it used). Throughput is not measured |
| Keyboard and mouse | works | `o2-input` 2026-12-19: keys, LEDs and the pointer, from the PS/2 trace |
| Serial | partial | `o2-serial` 2026-12-19: a 4 KiB file both ways at 9600 and 115200 baud. A 2026-12-18 run failed receiving at 115200 and the cause is not found |
| Graphics | partial | CRIME and GBE: accelerated fills and copies at 8, 16 and 32 bits (`o2-gdi-scene-8`, `-16`, `-32` 2026-12-19). OpenGL is a software renderer with engine-drawn spans, tested on test scenes only (`o2-gl-scene`, `o2-gl-tri` 2026-12-19) |
| Sound | partial | `o2-audio-install` 2026-12-19: the Multimedia applet installs the driver. The playback check `o2-audio` last passed on 2026-12-11 and has changed since, so it does not count |
| Shut down | works | `o2-poweroff` 2026-12-19 |
| Profile interrupt | works | `o2-profile` 2026-12-19 |
| STOP screen | works | `o2-stop` 2026-12-19 |
| Crash dump | works | `o2-dump` 2026-12-22, with 1 GiB: STOP, dump, restart, `MEMORY.DMP` written |
| Switch to IRIX and back | partial | `o2-prom-dualboot` and `o2-prom-irix` 2026-12-18 boot IRIX 6.5.30 to a login prompt, but only with the harness setting the module's byte order, and only with the dual-order firmware image, which is not part of this release |
| USB | missing | None |

## Origin 200 (IP27)

Emulator: QEMU `sgi-origami`, `-M origin200`, one or two processors. Route: SGI's CPU PROM 6.156 plus our chain loader.
Only the `*-prom-desktop`, `*-prom-setup` and sound checks run on it. Everything else passed on the bring-up stage.

| Feature | State | Check, date and notes |
|---|---|---|
| Start through SGI's PROM to the desktop, one processor | works | `origin200-prom-desktop` 2026-12-19. 128 MiB of RAM; keyboard and mouse |
| Start with two processors | partial | `origin200-mp-prom-desktop` passed in the last run of 2026-12-19 but failed in the two before it, with no cause found |
| Install (unattended Setup) | partial (bring-up stage) | `origin200-setup`, `origin200-mp-setup`, `rad4-setup` 2026-12-19 (bring-up stage). Setup through SGI's PROM and the chain loader, one processor: `origin200-prom-setup` and `origin200-prom-setup-desktop` passed 2026-12-20, one run each. The desktop check runs on the RAD4 disk that `origin200-rad4-prom-setup` made. That Setup check passed once and failed once: its serial log read `dissk(1)` for `disk(1)` in one OS Loader line, a doubled character from QEMU's `logfile=` on the console socket; the run harness is fixed, not rerun through Setup. Two processors through the PROM: not run |
| Install from the SGI CD on a blank disk | partial (bring-up stage) | `origin200-blank-iso-setup` passed 2026-12-21 and twice on 2026-12-22 (21 of 21 assertions), on a VGA card. With a RAD4 board and no VGA card: `rad4-blank-iso-setup` passed twice on 2026-12-22 (21 of 21), `rad4` the only display at 1280 x 1024. It stopped at Display Settings until the family CD gave the RAD4 default settings |
| NT Server | partial (bring-up stage) | `origin200-server-setup` 2026-12-18, `origin200-server-desktop` 2026-12-19 |
| Disk and CD | works | QLogic ISP1040 under the stock `ql10wnt.sys`: every PROM check boots from it. The CD is read by Setup (bring-up stage) |
| Network | partial (bring-up stage) | `origin200-net` 2026-12-19: `ioc3net.sys`, ten pings each way |
| Keyboard and mouse | works | `ioc3kbd.sys`: keys and a click on Start in `origin200-prom-desktop`. The lock LEDs and typematic rate are not driven |
| Serial | partial (bring-up stage) | `origin200-serial` 2026-12-19: `ioc3ser.sys`, a 4 KiB file both ways at 9600 and 115200 baud |
| Graphics | partial | PsiTech RAD4 as a plain framebuffer at 1280 x 1024, 32 bits (`rad4.sys` under Microsoft's `framebuf.dll`), no acceleration and no OpenGL driver of ours: NT's software OpenGL. `origin200-gdi-scene` 2026-12-18. `rad4-blank-iso-setup` (2026-12-22) installs on the RAD4 alone, with no VGA card |
| Sound | partial | PCI Digital Audio Board; the family CD installs `rad1`. `origin200-audio` 2026-12-22 through SGI's PROM on the CD's disk: playback and volume pass, recording fails |
| Crash dump | partial (bring-up stage) | `origin200-dump` and `origin200-mp-dump` 2026-12-19 |
| Profile interrupt | partial (bring-up stage) | `origin200-profile` and `origin200-mp-profile` 2026-12-19. Only the timer source, not CPU event counters |
| STOP screen, clock | partial (bring-up stage) | `origin200-stop` 2026-12-18, `origin200-clock` 2026-12-19 |
| Switch to IRIX and back | missing | NT can write the byte-order setting (`origin200-os-type`), but the way back through SGI's PROM is not shown: `origin200-return` is refused because no dual-order image exists |
| Our own PROM replacing SGI's | partial | `origin200-le-prom-desktop` reported ok on 2026-12-20 in one run: the desktop and Start menu from cold power-on through our PROM, with no chain loader. `origin200-mp-le-prom-desktop` has not been rerun since it failed in the PROM's start-up. This route is not the one the release documents |
| USB | missing | Not supported |

## Origin 2000 (IP27)

Emulator: QEMU `sgi-origami`, `-M origin2000`, one node or two (256 MiB). Route: SGI's CPU PROM 6.156 and base I/O PROM plus
our chain loader. Only the `*-prom-desktop` and sound checks run on it.

| Feature | State | Check, date and notes |
|---|---|---|
| Start through SGI's PROM to the desktop, one node | works | `origin2000-prom-desktop` 2026-12-19 |
| Start with two nodes | partial | `origin2000-mp2-prom-desktop` passed three times in the last run of 2026-12-19 and failed in the two before, with no cause recorded. A restart block left by the stock PROM is the suspect and is not confirmed |
| Three and four nodes | partial | `origin2000-3node-server-desktop` and `origin2000-4node-server-desktop` passed once on 2026-12-19, failed once, and are not repeated. Four processors on two nodes: `origin2000-mp4-desktop` 2026-12-19 on the bring-up stage |
| Install (unattended Setup) | partial (bring-up stage) | `origin2000-setup`, `origin2000-mp2-setup`, `origin2000-rad4km-setup` 2026-12-19. `origin2000-rad4km-mp2-setup` passed once and stopped with a STOP 0xA in a later run: a known race in NT's image mapping |
| Install from the SGI CD on a blank disk | partial (bring-up stage) | With the IMPACT board and no VGA card: `origin2000-impact-blank-iso-setup` passed twice on 2026-12-22 (21 of 21 assertions), `mgras` the only display. With InfiniteReality: `onyx2-blank-iso-setup` (21 of 21), `kona`. Not run on a blank disk: the plain Origin 2000, two nodes, and the RAD4-KM |
| NT Server | partial (bring-up stage) | `origin2000-server-setup`, `origin2000-mp2-server-setup` 2026-12-18, `origin2000-server-desktop` 2026-12-19 |
| Disk and CD | works | `ql10wnt.sys`; every PROM check boots from it |
| Network | partial (bring-up stage) | `origin2000-net` and `origin2000-mp2-net` 2026-12-19: `ioc3net.sys` on the base I/O's IOC3, ping |
| Keyboard and mouse | works | `ioc3kbd.sys`: keys and a click on Start. Lock LEDs and typematic rate are not driven |
| Serial | partial (bring-up stage) | `origin2000-serial` 2026-12-19 |
| Graphics | partial | PsiTech RAD4-KM in the XIO PCI carrier, a plain framebuffer at 1280 x 1024, 32 bits; software OpenGL. `origin2000-rad4-gdi-scene` 2026-12-18. The IMPACT SI board (`mgras`) and the Onyx2's InfiniteReality pipe (`kona`) are in the family's driver set and are each the only display in the blank-disk installs above; no drawing, OpenGL or STOP check of either has a recorded pass here |
| Sound | partial | MediaIO RAD1; the family CD installs `rad1`. `origin2000-audio` 2026-12-22 through SGI's PROM on the CD's disk: playback and volume pass, recording fails |
| STOP screen | missing | `origin2000-rad4-stop` is written and never run on the RAD4-KM |
| Switch to IRIX and back | missing | `origin2000-return` is refused: no dual-order image |
| Our own PROM replacing SGI's | missing | `origin2000-le-prom-desktop` and `origin2000-mp2-le-prom-desktop` failed in the PROM's start-up on 2026-12-18 and 2026-12-19; the fixes that let the Origin 200's pass are in, and these have not been rerun |
| USB | missing | Not supported |

## Origin 300 family (IP35)

Emulator: QEMU `sgi-origami`: `origin300`, `fuel`, `origin350`, `tezro`, `onyx350`. Route: SGI's IP35 CPU PROM 6.210 plus
our chain loader. The network and serial checks run on that route on every machine of the family, and so do the desktop checks.
The installs run on the bring-up stage except `origin300-prom-setup`.

**Most checks here use a VGA card as a stand-in** (the graphics rows say "VGA stand-in" and prove nothing about SGI's boards). The Fuel, Tezro and Onyx 350 do have board models: our VPro driver (`odsy`) and, on the Onyx 350, the InfiniteReality driver (`kona`) are in the family's driver set. `fuel-vpro-iso-setup`, `tezro-vpro-iso-setup`, `onyx350-vpro-iso-setup` and `onyx350-kona-iso-setup` installed from the family CD on a prepared disk on 2026-12-21 with the board's service as `\Device\Video0`, and `fuel-vpro-blank-iso-setup` did it on a blank disk with no VGA card on 2026-12-22. This release records no drawing, OpenGL or STOP pass on those boards.

The cells hold the check and the state.

| Feature | Origin 300 | Fuel | Origin 350 | Tezro | Onyx 350 |
|---|---|---|---|---|---|
| Start through SGI's PROM to the desktop | works: `origin300-prom-desktop` 2026-12-19 (two processors) | works: `fuel-prom-desktop` 2026-12-19 | works: `origin350-prom-desktop`, `origin350-mp-prom-desktop` 2026-12-19 | works: `tezro-prom-desktop` 2026-12-19, `tezro-mp-prom-desktop` 2026-12-18; `tezro-two-pic-desktop` failed in the last run | partial: `onyx350-prom-desktop` passed in one run of 2026-12-19 and failed in the next, cause not found |
| Install (unattended Setup) | partial (bring-up stage): `origin300-setup`, `origin300-usb-setup` 2026-12-19. Through SGI's PROM and the chain loader: `origin300-prom-setup` passed 2026-12-20 and `origin300-prom-setup-desktop` passed on its disk | partial (bring-up stage): `fuel-setup`, `fuel-isp-setup` 2026-12-19 | partial (bring-up stage): `origin350-setup`, `origin350-up-setup` 2026-12-19 | partial (bring-up stage): `tezro-up-setup` 2026-12-19. `tezro-setup` fails: GUI-mode Setup hangs | partial (bring-up stage): `onyx350-up-setup` 2026-12-19. `onyx350-setup` fails with STOP 0x3B |
| Install from the SGI CD on a blank disk | partial (bring-up stage): `origin300-blank-iso-setup` passed 2026-12-21 and twice on 2026-12-22 (18 of 18 assertions), on a VGA card. It stopped at the network page in 8 of 12 runs under about 20 parallel jobs, because a Setup window was left inactive; the check now clicks the page. Passed 2026-12-23 with USB input | partial (bring-up stage): `fuel-vpro-blank-iso-setup` twice on 2026-12-22 (18 of 18), VPro the only display | not run | not run | not run |
| Disk and CD | works: ISP1040 under `ql10wnt.sys` | works: ISP12160 under our `ql12160.sys` | works: ISP12160 | works: ISP12160 | works (as the Origin 350) |
| Multiprocessor | works: two processors | one processor | works: `2 System Processors` (the Workstation licence's limit) | works: `tezro-mp-prom-desktop` | one processor in the checks that pass; four not run |
| Network | partial: `origin300-net` passed in one run of 2026-12-19 and failed in the next; the check has changed since | partial: `fuel-net` passed 2026-12-19, then failed once on a fault since fixed; the check has changed since | partial: `origin350-net` 2026-12-19; the check has changed since | partial: `tezro-net` 2026-12-19; the check has changed since | partial: `onyx350-net` passed in one run, failed in the next |
| Serial | partial: `origin300-serial` 2026-12-19; the check has changed since | partial: `fuel-serial` 2026-12-19; the check has changed since | partial: `origin350-serial` 2026-12-19; the check has changed since | works: `tezro-serial` 2026-12-19 | partial: `onyx350-serial` passed once, failed once |
| Keyboard and mouse | works: USB | works: PS/2 and USB | works: PS/2 and USB | works | partial: logs on in the runs that pass |
| USB | partial (bring-up stage): `origin300-usb` 2026-12-19 | partial: `fuel-usb` 2026-12-18; the check has changed since | partial: `origin350-usb` 2026-12-18; the check has changed since | partial: `tezro-usb` 2026-12-18; the check has changed since | partial: `onyx350-usb` passed once, failed once |
| Sound | not claimed: SGI's manuals list no audio option for this machine. `origin300-audio` tries the driver with a DM8 in the emulator | works (playback and volume): `fuel-audio` 2026-12-22 through SGI's PROM, DM8 option board | partial: `origin350-audio` 2026-12-19 through SGI's PROM, DM8 option board; not rerun since it dropped `-icount` | partial: `tezro-audio` 2026-12-22 through SGI's PROM on the uniprocessor kernel | partial: `onyx350-audio` passed once, failed once |
| Crash dump | partial (bring-up stage): `origin300-dump` 2026-12-19 | missing: no check | partial: `origin350-dump` passed once, failed once before a fix | missing: no check | missing: no check |
| Profile interrupt | partial (bring-up stage): `origin300-profile` 2026-12-19 | missing: no check | works: `origin350-profile` 2026-12-19 | missing: no check | missing: no check |
| STOP screen | VGA stand-in: `origin300-stop` 2026-12-19 | missing: VPro only | VGA stand-in: `origin350-stop` 2026-12-19 | VGA stand-in: `tezro-stop` 2026-12-19 | partial: `onyx350-stop` passed once, failed once |
| Graphics | VGA stand-in only | partial: VPro as the only display in the installs above | VGA stand-in only | partial: `tezro-vpro-iso-setup` (VPro as `\Device\Video0`); the other checks use the VGA stand-in | partial: `onyx350-vpro-iso-setup` and `onyx350-kona-iso-setup` (VPro and an InfiniteReality pipe); the other checks use the VGA stand-in |
| NT Server | missing: `origin300-server-setup` last passed 2026-12-03 and needs a rerun | missing: no check | missing: `origin350-server-setup` fails (a prelude timeout) | partial (bring-up stage): `tezro-server-setup` 2026-12-18 | missing: never run |
| Switch to IRIX and back | partial: `origin300-os-type` 2026-12-19 and `origin300-switch` 2026-12-17 pass; `origin300-return` passed in one run and failed in the next | works: `fuel-return` 2026-12-19 | works: `origin350-return` 2026-12-18 | works: `tezro-return` 2026-12-18 | works: `onyx350-return` 2026-12-18 |
| Our own PROM replacing SGI's | partial: `origin300-le-prom-desktop` reaches the NT desktop with two processors (2026-12-20) | partial: `fuel-le-prom-desktop` reaches the NT desktop (2026-12-20) | partial: `origin350-le-prom-desktop` reaches the NT desktop (2026-12-20) | partial: `tezro-le-prom-desktop` reaches the NT desktop (2026-12-20) | partial: `onyx350-le-prom-desktop` reaches the NT desktop (2026-12-20) |

"Switch to IRIX and back" needs an IRIX disk of your own. NT writes the byte-order setting, SGI's PROM boots IRIX from the
second disk to its login prompt, and the chain loader brings NT back. The checks test that loop in the emulator only.
