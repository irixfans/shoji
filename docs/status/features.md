# Features by machine

[Status overview](README.md)

What Windows NT can do on each SGI machine, feature by feature. The [overview](README.md) says where a machine stands. This page says what is still missing before it is complete, with real graphics, drivers and full features.

**Everything below runs in emulation (QEMU or iris). Nothing has run on real hardware.** A VGA card standing in for the machine's graphics board proves the rest of the system boots, nothing more. It is a smoke test and is never counted as graphics.

Taken from main `e7d13350` (2026-12-20), with the blank-disk install results of 2026-12-22 added to each machine's Setup row. The sections for the Indy, O2, Origin 200, Origin 2000, Origin 300, Fuel, Origin 350, Tezro and Onyx 350 were rebuilt from the check results recorded in [the gap files](gaps/README.md) (runs of 2026-12-18 and 2026-12-19, and the family result commits since 2026-12-05); the Indigo2, Octane, Onyx2 and Visual Workstation sections are as of main `68d783ce` (2026-12-06) and the runs kept in the evidence store that the rows name, and are not refreshed. Sources: the [bootcheck table](../../tools/bootcheck/README.md), the [machine pages](README.md), the [notebooks](../notebooks/README.md), [graphics design section 1](../designs/graphics.md#1-answer-first) and the [graphics notebook's 2026-11-29 table](../notebooks/graphics.md#2026-11-29-which-emulator-boots-nt-40-with-each-heads-board-present) of which emulator boots NT with each head's board. Where a machine page and a notebook entry disagree, the newer notebook entry wins and the page is listed under [Machine pages and this table](#machine-pages-and-this-table). Logs and screens for each pass are linked from the machine pages.

## How to read the tables

| State | Meaning |
|---|---|
| works | A boot check passed on the intended route, and nothing known is missing for this row |
| partial | Part of the row works, or it works on a route that is emulator-only or a stopgap. The gap is named |
| VGA stand-in | Only a QEMU VGA card is driven, so no real graphics board, driver, modes or OpenGL is shown |
| not started | No driver, check or run recorded. This does not mean it fails |
| blocked | Stopped by something outside this repository or by a hardware fact nobody knows |

- Evidence is a boot check named in `tools/bootcheck`, with the date of its newest recorded `bootcheck: CHECK: ok` line. Where the notebook records a pass and no log is kept, the cell says so.
- **Sound passes dated before 2026-11-30 are unconfirmed.** Until `6b679364` the check harness printed `ok` even when its sound step failed. Every machine with a sound check was rerun on the fixed harness on 2026-12-04, and the rows below carry those runs.
- Every host in these runs was heavily loaded (load averages of 75 to several thousand), so no run time says anything about speed.
- "Unverified" marks a statement that rests on a page or note with no kept log.
- **`originfb.sys` is now `bochsvga.sys`** (2026-12-10): an emulated-device driver for QEMU's VGA card, which offers every mode its memory allows instead of the one 800 x 600 x 16 mode. Rows that name `originfb.sys` record runs of that one-mode driver; `bochsvga.sys` has not run on a guest.

## At a glance

Counts of the rows per machine, then the biggest gap. The nine machines of the first release (Indy, O2, Origin 200, Origin 2000, Origin 300, Fuel, Origin 350, Tezro, Onyx 350) were recounted on 2026-12-20 and have 15 to 19 rows; the others were recounted from the tables on 2026-12-10 and have 15. Sound rows count as recorded and carry the caveat above.

| Machine | works | partial | VGA stand-in | blocked | not started | Biggest gap |
|---|---|---|---|---|---|---|
| Indy | 10 | 7 | 0 | 0 | 2 | No USB; no 24-bit Newport mode; the switch to IRIX fails; serial fails on the pinned iris; the R5000 does not start |
| Indigo2 | 9 | 3 | 0 | 0 | 3 | The Express board drew nothing from NT on 2026-12-11 and draws on the blank-disk install of 2026-12-22 only; IMPACT is blocked; no USB, Server or IRIX switch |
| O2 | 12 | 5 | 0 | 0 | 1 | OpenGL is software and shown on test scenes; the playback check is out of date; no IRIX boot from the release's image; no O2 firmware can ship |
| Octane and Octane2 | 2 | 6 | 0 | 1 | 6 | The Octane's other checks run on a VGA stand-in and one IMPACT SI has run (desktop and STOP); no Setup, network or second processor |
| Origin 200 | 5 | 12 | 0 | 0 | 1 | Everything but the PROM-route desktop passed only on the bring-up stage; RAD4 is a framebuffer; no way back to IRIX; two-processor boots are unreliable |
| Origin 2000 | 4 | 9 | 0 | 0 | 2 | As the Origin 200; two-node boots failed in two of three rounds; three and four nodes not accepted; no way back to IRIX |
| Origin 300 | 5 | 10 | 1 | 0 | 1 | Network and the way back to IRIX passed in one of two runs; Server Setup needs a rerun; VGA stand-in only |
| Fuel | 4 | 10 | 0 | 0 | 1 | VPro runs only from the reset-vector stage and fails through the PROM; Setup, network, serial and USB pass on the bring-up stage only; no crash dump |
| Origin 350 | 4 | 11 | 1 | 0 | 1 | Server Setup fails; Setup, network, serial and USB pass on the bring-up stage only |
| Tezro | 3 | 11 | 1 | 0 | 0 | `tezro-setup` hangs in GUI mode (the uniprocessor set passes); VPro Setup passed once after a STOP 0xA fix; no crash dump or profile check |
| Onyx 350 | 2 | 12 | 0 | 0 | 1 | `onyx350-setup` stops with STOP 0x3B; the desktop, network, serial, USB and sound each passed in one run and failed in the next; four processors not run |
| Onyx2 | 2 | 5 | 0 | 0 | 8 | Only the InfiniteReality pipe is checked: no OpenGL, no PROM run, nothing else |
| Visual Workstation | 2 | 7 | 0 | 0 | 6 | No HAL of our own, no desktop display driver, no keyboard or network recorded |

## Indy (IP22 / IP24)

On iris. Details and logs: [Indy page](ip22-indy.md). Every Indy check needs iris branch `indy/nt`, which is not on iris's upstream `main`. Since 2026-12-19 every Indy check that boots an installed disk starts from our little-endian PROM, built from the user's IP24 image (`FW-IP22-ROUTE`); the stage behind SGI's patched PROM is the bench route (`IP22_STAGE=1`). Results below are from 2026-12-18 and 2026-12-19 unless a row says otherwise.

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | partial | Our little-endian PROM (`ip22/prom`) in the one-image flash, with SGI's compressed IP24 5.3 PROM beside it (`tools/pack/ip22dual.py`, built from the user's image): the route of every Indy check that boots an installed disk since 2026-12-19. `indy-le-prom-desktop` passed 2026-12-19 and 2026-12-18 from cold power-on to the desktop. The PROM brings up the memory controller and Newport, reads the settings table and hands over to the layer. The menu, monitor and library are not in the little-endian image, and the big-endian half is SGI's. That the controller keeps its banks across a restart is observed in iris and unknown on hardware. The bench route (`IP22_STAGE=1`, SGI's stock PROM with a 25-word hook) is `indy-prom-desktop` |
| Processors | works | One R4400SC, `1 System Processor`. `indy-le-prom-desktop` 2026-12-19. No multiprocessor kernel is run |
| Memory | works | Two 128 MiB banks, which the PROM places (`indy-le-prom-desktop` 2026-12-19). With four banks NT saw 382 MB against a page file made for 256 MiB, so the run uses two |
| Disk controller and driver | works | WD33C93A, our miniport. Every check reads its disk through it. `indy-le-prom-desktop` 2026-12-19, `indy-setup` 2026-12-18 |
| CD | works | `indy-setup` and `indy-le-prom-setup` 2026-12-18, CD at SCSI id 4 |
| Network | works | `seeq8003.sys`, bound to 192.168.0.2 by Setup's answer set. `indy-net` passed 2026-12-19 on the PROM route: ten of ten echoes answered by iris's gateway. Nothing past ping is tested |
| Keyboard and mouse | works | Stock `i8042prt`: the checks type into the guest (`indy-prom-desktop` 2026-11-29) and the Setup run clicks with the mouse (`indy-setup` 2026-12-11). The mouse attaches because the pointer node's identifier is `SGI-IOC2-PS2` |
| Serial | partial | `sccser.sys`. `indy-serial` passed 2026-12-21 on iris `2311cb13d` with no load-time loopback, which the driver no longer runs: a 4 KiB file out and back at 9600 and 38400 baud, identical. Not run on the release's iris build |
| Real graphics head | partial | Newport (Indy XL8 and XL24). `newport.sys` and `newport.dll` are accelerated: REX3 block fills, copies, stipple text, packed image pushes, VC2 cursor. Mode: 1280 x 1024 at 8 bits only; no 24-bit mode and no XL24 (iris's colour map does not report plane count); timing stays the PROM's. OpenGL: `newptgl.dll` does geometry, depth and texture on the CPU, REX3 draws flat spans, the rest goes as packed pixels; RGB shading and dither are not built. `indy-gdi-scene` and `indy-gl-scene` 2026-12-11, on the disk `indy-setup` made, with the bench builds of the display and OpenGL drivers copied over the installed ones (the ship drivers carry no counters) |
| Sound | partial | HAL2, `hal2.sys` and `hal2.dll`. `indy-audio-install` and `indy-audio` passed 2026-12-19 on the PROM route: playback and the volume pass match the source (earlier gains 1.0000 of 0.75 and 1.0001 of 0.375). No recording check |
| USB | not started | None recorded |
| Setup (unattended install) | works | `indy-le-prom-setup` 2026-12-18 (Setup started from our PROM, restarts included) and `indy-setup` 2026-12-18 (the bring-up stage). Text mode, restarts, logon at 1280 x 1024 x 8 under `newport.dll`. Needs an iris with the unaligned-access fix. DHCP in the answer set leaves no dialog waiting. Install from the SGI CD on a blank disk: `indy-blank-iso-setup` passed twice 2026-12-22. |
| NT Server | not started | No check |
| STOP screen | works | `indy-stop` 2026-12-19 on the PROM route: the blue text screen with nothing of the desktop left. The `STOP_BUSY=1` probe passed 5 of 5 on 2026-12-12 |
| Switch to IRIX and back | partial | Built: `os_type` is SGI's OSLoader field; SGI's half is unpatched and autoboots `nt` from the volume header, which flips the CPU (`chainload/ip22`). `indy-os-type` and `indigo2-os-type` passed 2026-12-21 on an iris with the batch fix (not pushed). `indy-return` fails: SGI's half prints its diagnostics banner and then noise, no IRIX login. Cause not established |
| Crash dump | works | `indy-dump` passed 2026-12-19 on the PROM route: STOP, dump, restart and `MEMORY.DMP` (64,894 pages at 256 MiB) |
| Profile interrupt | works | `indy-profile` and `indy-profile-floor` passed 2026-12-19: 1 ms and 100 us intervals, none after the stop |
| Shut down | partial | `indy-poweroff` passed 2026-12-19; it failed 2026-12-18 in two of three runs with the console ending at "your comput" (a race in the HAL's halt, fix in `d63c313e`) |
| R5000 processor | partial | `indy-r5000-desktop` fails 2026-12-19: no console output, because iris takes the R5000's byte order from a bit the harness's EEROM word leaves big-endian. A limit of the emulator and of what is known about the R5000 board |

## Indigo2 (IP22)

On iris, through the Indy's route. Details: [Indigo2 page](ip22-indigo2.md). Every check was rerun 2026-12-11 on iris `indy/nt` `2311cb13d`.

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | partial | SGI's stock IP22 5.3 Rev E PROM plus the 25-word hook, placed at that image's own flip routine. `indigo2-prom-desktop` 2026-12-11. No request-for-request comparison with stock |
| Processors | works | One R4400SC. `indigo2-prom-desktop` 2026-12-11 |
| Memory | works | 262,144 KB in System Properties. `indigo2-prom-desktop` 2026-12-11 |
| Disk controller and driver | works | WD33C93A, our miniport `wd33c93`, installed by `indigo2-setup` and used by every check (2026-12-11). The second controller is claimed by the miniport (`indigo2-setup`, 2026-12-18); no disk is attached to it, so I/O through it is not run |
| CD | works | `indigo2-setup` 2026-12-11 |
| Network | works | The same `seeq8003.sys`, installed by `indigo2-setup`'s answer set. `indigo2-net` 2026-12-11: ten of ten echoes answered by iris's gateway |
| Keyboard and mouse | works | Stock `i8042prt`: keyboard in every check, mouse in `indigo2-setup` 2026-12-11 (the pointer node's identifier is `SGI-IOC2-PS2`) |
| Serial | works | `sccser.sys`. `indigo2-serial` passed 2026-12-12 with iris's SCC modelling local loopback: the driver's load-time loopback is `bytes ok 00000100` at 9600, and a 4,096-byte file moved out and back at 9600 and 38400 baud, identical |
| Real graphics head | partial | Newport XL on iris's `indigo2_ip22`: `newport.sys` and `newport.dll` installed by `indigo2-setup`; the desktop, `indigo2-gdi` (drawing scene) and `indigo2-stop` pass 2026-12-11, the scenes on the bench builds of the driver. `indigo2-gl-scene` (the Indy's scene values, unchanged) and `indigo2-restart` pass 2026-12-12. The Express boards (XZ, Elan, Extreme): `gr2.sys` and `gr2.dll` exist, and `indigo2-express-setup` gets text-mode Setup past video start-up with a shadow frame, but on 2026-12-11 no pixel from NT reached iris's Express model, which kept the PROM's text screen; a byte-reversal of every FIFO operand and 32-bit stores to the byte and half-word ports (iris takes a word store to the colour table port as a whole entry and reads VC1's half-words unswapped) found since are fixed. The fixed board was seen drawing in a guest once, on the blank-disk install (`indigo2-express-blank-iso-setup`, 2026-12-22; the Setup display box names `gr2` and the desktop is drawn at 1280 x 1024), and `GR2_TRACE=1` captures iris's FIFO for further runs; `indigo2-express-gdi` and `indigo2-express-stop` exist and have not run. `gr2gl.dll` has never run; the board needs SGI microcode from the user's media. IMPACT: blocked, the family CD's `mgras` refuses a GIO board (gr4 `origami-re` `1dd5a21e2768`; evidence `indigo2-blank-disk`) |
| Sound | partial | HAL2, `hal2.sys` and `hal2.dll`. `indigo2-audio-install` and `indigo2-sound` ok 2026-12-11 (gains 1.0000 of 0.75 and 1.0001 of 0.375, as the Indy's). No recording check |
| USB | not started | None |
| Setup (unattended install) | works | `indigo2-setup` 2026-12-11, its own answer set (`ip22/setup-indigo2`). Install from the SGI CD on a blank disk: `indigo2-newport-blank-iso-setup` and `indigo2-express-blank-iso-setup` passed twice each 2026-12-22, the Express board drawing the desktop. IMPACT is blocked (`mgras` refuses a GIO board; evidence `indigo2-blank-disk`). |
| NT Server | not started | None |
| STOP screen | works | `indigo2-stop` 2026-12-11 |
| Switch to IRIX and back | not started | Not designed separately from the Indy's |

## O2 (IP32)

On QEMU `sgi-origami` `0e2174a57e9` from 2026-12-06, and `8d5905327e1` as the test bench's build since 2026-12-09; `o2-prom-desktop` and three other family checks passed on it (evidence `bench-8d5905327e1-20261206`). Earlier O2 results were recorded on the O2 branch build `7c422cb2fc8`, now retired. Details: [O2 page](ip32-o2.md). Rows carry the runs of 2026-12-18 and 2026-12-19 (`94212df5`, `bcb07f49`); the checks started from the rebuilt PROM unless a row says bring-up stage.

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | works | Our rebuild of SGI's PROM 4.18, little-endian, with the NT ARC layer inside the image, built from the repository alone (`ip32/prom/layout.json`, our source and the committed SGI art, sound, environment and sequencer data). `o2-prom-desktop` (R5000) and `o2-r10000-prom-desktop` passed 2026-12-19 and 2026-12-18. All 91 modules rebuilt; 14 assembly blocks remain, most of them word for word SGI's instructions ([the list](../../ip32/prom/README.md#assembly-that-stays)). A dual-order image also exists (`o2-prom-dualboot` 2026-12-18). Which byte order a real module powers up in is unknown. The release has no O2 firmware asset, because the image carries SGI's art, sounds and sequencer program |
| Processors | works | One processor, R5000 and R10000 modules: `1 System Processor`. `o2-prom-desktop` and `o2-r10000-prom-desktop` 2026-12-19. No multiprocessor kernel |
| Memory | works | 131,072 KB (a 128 MiB model) on 2026-11-29. The stage and the PROM layer now describe all the RAM the bank controls give (1 GiB in the emulator; the part above 256 MiB at page `0x50000`); no guest has run with it |
| Disk controller and driver | works | AIC-7880 under Microsoft's own `aic78xx.sys`. `o2-prom-desktop` 2026-11-29 |
| CD | works | `o2-setup` 2026-12-19 (checkinstall 20 of 20, bring-up stage) and `o2-16-setup`, `o2-32-setup` 2026-12-19 (from the rebuilt PROM) |
| Network | works | MACE MAC-110, `macenet.sys`. `o2-net-node` passed 2026-12-19 (it needs the PROM route), and `o2-net` 2026-12-19: pings both ways including 1400 bytes, packets counted. Throughput not measured |
| Keyboard and mouse | works | `macekbd.sys`. `o2-input` passed 2026-12-19 on the PROM route (keys, LED commands and the pointer from QEMU's PS/2 trace); `o2-prom-desktop` clicks Next Tip and the tip text changes |
| Serial | partial | `maceser.sys` for the second UART. `o2-serial` passed 2026-12-19: a 4 KiB file both ways at 9600 and 115200 baud, `fc` clean. A 2026-12-18 run failed receiving at 115200 and the cause is not found. The driver reports through `DbgPrint` and writes its load-time loopback result under its service key. Not run on hardware |
| Real graphics head | partial | CRM, CRIME and GBE (the O2's one option). `crime.sys` and `crime.dll` are accelerated: fills and copies on the rendering engine, pushes by the engine. 8, 16 and 32 bits at 1280 x 1024: `o2-gdi-scene-8`, `-16`, `-32` 2026-11-29. The desktop runs 1024 x 768 at 8 bits. OpenGL: `crimegl.dll`, a software rasteriser with engine-drawn spans, one test scene: `o2-gl-scene` 2026-11-29. The span pass stores more registers than the pixel pass (2,588 against 139), so no gain is shown. CRIME's byte rule is an approximation and GBE's pixel order is a software expectation, not measured |
| Sound | partial | MACE and AD1843, `maceaud.sys` and `maceaud.dll`. `o2-audio-install` passed 2026-12-19 (the Multimedia applet's Add button installed the driver). `o2-audio` last passed 2026-12-11 and has changed since (a record-while-playing run and mixer lines), so that pass does not count until it is rerun |
| USB | not started | None recorded |
| Setup (unattended install) | works | `o2-16-setup` and `o2-32-setup` passed 2026-12-19 and `o2-server-setup` 2026-12-18, all started from the rebuilt PROM. `o2-setup` (8 bits) passed 2026-12-19 on the bring-up stage. `o2-prom-setup`'s 2026-12-05 pass is void: its answer set changed and it has not been rerun. The HAL stores a lone `0x800` doubleword to CRIME's control register and the model resets the machine, so Setup restarts twice with no help from the harness. Install from the SGI CD on a blank disk: `o2-blank-iso-setup` passed 2026-12-21 and 2026-12-22. |
| NT Server | partial | `o2-server-setup` passed 2026-12-18 from the rebuilt PROM (Server CD, `ip32/setup-server`). No Server desktop check. Not required for a one-processor workstation |
| STOP screen | works | `o2-stop` passed 2026-12-19 on the PROM route: the blue text screen on the GBE, nothing of the desktop left |
| Crash dump | works | `o2-dump` 2026-12-22, with 1 GiB: STOP c000021a, dump, restart and `MEMORY.DMP` |
| Profile interrupt | works | `o2-profile` passed 2026-12-19 |
| Shut down | works | `o2-poweroff` passed 2026-12-19 |
| Switch to IRIX and back | partial | `o2-prom-dualboot` and `o2-prom-irix` passed 2026-12-18: the dual-order PROM chooses by `os_type` and boots IRIX 6.5.30 to a login prompt, with the harness setting the module's byte order (an approximation). Neither is part of the release, which has the single-order image |

## Octane and Octane2 (IP30)

On QEMU's `octane` and `octane2`. Emulator only: no real Octane starts little-endian or has RAM at physical 0, and two QEMU properties (`x-cpu-byte-order`, `x-heart-bank-wrap`) paper over both. Details: [Octane page](ip30-octane.md).

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | partial | Our boot stage replaces SGI's PROM at the reset vector. `octane-desktop` 2026-11-28, `octane2-desktop` 2026-11-26. Rebuild of PROM 4.17: first two parts (225 functions) rebuilt and matching stock, third part 80 of 175 new functions; not on the boot path. No known firmware path starts a real Octane little-endian |
| Processors | partial | One processor on each: R10000 (`octane-desktop` 2026-11-28) and R12000 (`octane2-desktop` 2026-11-26). Second processor not started |
| Memory | works | Octane 131,072 KB, Octane2 261,120 KB (255 of 256 MiB). A 512 MiB Octane or Octane2 boots with the same 255 MiB: the model's RAM above 256 MiB lies under the widget windows, so NT cannot use it (`octane-prom-memory`, `octane2-prom-memory`, first runs 2026-12-18 failed on a winmsd fact, corrected and not rerun) |
| Disk controller and driver | works | Onboard ISP1040 under stock `ql10wnt.sys`. `octane-desktop` 2026-11-28 |
| CD | not started | No Setup run; each check boots a prepared install |
| Network | not started | IOC3 Ethernet: no driver |
| Keyboard and mouse | partial | `ioc3kbd.sys`. Keyboard works: `octane-desktop` 2026-11-28. Mouse: the same check moves the pointer onto the Start button and its click opens the Start menu, 2026-12-18 (one run). Lock LEDs and typematic are not driven (IP27-30) |
| Serial | not started | IOC3 ports: none for NT |
| Real graphics head | partial | Octane2: `octane2-vpro-desktop` ok 2026-12-04 (one run). A V12 (`sgi-odyssey`, widget 11) is the only display, with no VGA card, and our accelerated `odsy.sys` and `odsy.dll` draw the desktop at 1280 x 1024 x 32; the HAL's text head draws the STOP screen over it (`octane2-vpro-stop`, one run). `octane2-vpro-gdi-scene` ok 2026-12-04 (one run): the screen hash equals the all-punting build's, and the board stores 10,731,804 against 16,796,804, so only fills are drawn by the board. The boot stage stands in for the PROM's graphics-console install and leaves out SGI's microcode and timing tables. Known defects: winmsd's Version tab draws its picture with red and blue swapped. No OpenGL. The Octane's own IMPACT SI (MGRAS, widget 11) is the only display in `octane-impact-desktop` ok 2026-12-05 (one run): the same `mgras.sys` and `mgras.dll` as the Origin 2000, the HAL's STOP screen over the desktop in `octane-impact-stop` (one run); no drawing check or OpenGL, and the SSI and MXI have not run. The Octane's other checks use `originfb.sys` on QEMU's VGA card in the Bridge's slot 5 at 800 x 600 x 16, a stand-in |
| Sound | partial | Octane: onboard RAD1, `rad1.sys`. `octane-audio` ok 2026-12-04 on the fixed harness (14 minutes): playback gain 1.0000 on both channels, the volume pass at 1.0000 and 1.0001 of the levels asked, recording 0.9986 and 0.9943; it also passed 2026-11-29. `octane-audio-install` ok 2026-12-04 and 2026-11-28; its 2026-11-29 failure was a checker space (fix `8e9f784b`). Octane2 sound not run. 2026-12-05: the output ring is 186 ms and a late refill is counted ([notebook](../notebooks/octane.md#2026-12-05-a-late-refill-no-longer-replays-the-previous-lap-186-ms-of-ring-an-overrun-count-and-the-sp6a-early-completion-not-found)); the check passed again |
| USB | not started | None |
| Setup (unattended install) | not started | No Setup check |
| NT Server | not started | None |
| STOP screen | partial | `octane-stop7b` 2026-11-24: STOP 0x7B text from the HAL on the console (retired: it needed a disk with its boot SCSI driver off). Its replacement `octane-stop` passed 2026-12-18: the STOP text (c000021a, from a hard error) of a Setup disk on the console. The blue screen on a display is not shown on the VGA stand-in; on an IMPACT board `octane-impact-stop-cut` ok 2026-12-18 (one run) draws it over a half-written command, once the HAL resets the board's link and starts it again |
| Switch to IRIX and back | blocked | No software route to the other byte order is known: whether HEART's cold or software reset reloads the mode word is unknown. NT's restart sets the software-reset bit (mode bit 22, as the stock PROM does) and QEMU's HEART resets the machine on it (`eac1c112745`) as well as on the cold-reset bit, mode bit 23 (`8b351c25dc7`), which is Linux's route to a restart. What else HEART's resets restart, and whether IRIX's reboot uses the bit, are unknown ([authentic firmware 12.3](../designs/authentic-firmware.md)) |

## Origin 200 (IP27)

On QEMU's `origin200`. Details: [Origin 200 page](ip27-origin-200.md). Needs a QEMU that reads the node flash a doubleword at a time. Rows say "on the bring-up stage" where a check passed only with the machine started from our own firmware stage and no check runs the same thing through SGI's PROM and the chain loader; those rows are partial.

Results are the runs of 2026-12-18 and 2026-12-19. Three rounds ran on 2026-12-19; a check that passed in the last round and failed in an earlier one with no cause recorded is named as such in its row.

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | works | SGI's stock CPU PROM 6.156 plus our chain loader (shim and stage). `origin200-prom-desktop` passed 2026-12-19 and 2026-12-18. The rebuilt CPU PROM has every function in our source, many as SGI's instructions in `naked_asm!`, and is not on the boot path. `origin200-le-prom-desktop` (the rebuilt PROM alone, no chain loader) reported ok 2026-12-20 in one run after its start-up faults were fixed (a cache self-test, then an address error in `read_device_bytes`); `origin200-mp-le-prom-desktop` has not been rerun. That real hardware replays the mode word at cold reset is inferred |
| Processors | works | One: `origin200-prom-desktop` 2026-12-19. Two: `origin200-mp-prom-desktop` passed in the last run of 2026-12-19 and failed in the two before it with no cause recorded, so it counts as partial for two processors. With one QEMU thread, 29 of 32 two-processor boots stop with 0x3B; cause unverified ([D-0029](../decisions/D-0029-multiprocessor-stop-3b.md)) |
| Memory | works | 131,072 KB (128 MiB). `origin200-prom-desktop` 2026-12-02 |
| Disk controller and driver | works | QLogic ISP1040 under `ql10wnt`. Every desktop check |
| CD | partial | `origin200-setup`, `origin200-mp-setup` and `rad4-setup` passed 2026-12-19: Setup reads the CD (on the bring-up stage; no check runs it through SGI's PROM) |
| Network | partial | IOC3, `ioc3net.sys`. `origin200-net` passed 2026-12-19, ten pings each way, on the bring-up stage; no check runs it through SGI's PROM. Throughput not measured |
| Keyboard and mouse | works | `ioc3kbd`. Keyboard and a click on Start: `origin200-prom-desktop` 2026-12-19. Lock LEDs and typematic are not driven |
| Serial | partial | IOC3 port B as COM1, `ioc3ser.sys`. `origin200-serial` passed 2026-12-19: the 4 KiB pattern both ways at 9600 and 115200 baud, `fc` clean (on the bring-up stage; no check runs it through SGI's PROM). The model does not pace its transmitter, so the rate shows in the divisor writes, not in the transfer time |
| Real graphics head | partial | PsiTech RAD4. `rad4.sys` runs under stock `framebuf.dll`: a framebuffer, no acceleration (the board has no drawing engine that is identified, [D-0033](../decisions/D-0033-own-display-dll-per-head.md)). 1280 x 1024 at 32 bits, the miniport's first of 13 modes; no other mode run. OpenGL: NT's software OpenGL, with no OpenGL driver of ours (none is planned, the board has no engine to drive). `origin200-prom-desktop` 2026-12-02 (on the Setup-made disk), `origin200-desktop` 2026-11-29. `origin200-gdi-scene` ok 2026-12-05 (one run): the board has no drawing engine, `framebuf.dll` draws with CPU stores to BAR2 and the check records the screen hash, not a store count to beat. The two-processor checks use QEMU's VGA. `rad4-setup` (RAD4 as Setup's own display) ok 2026-12-05 (one run) |
| Sound | partial | PCI Digital Audio Board (RAD1), `rad1.sys`, installed by the IP27 family CD. `origin200-audio` 2026-12-22, through SGI's PROM on the CD's disk (`AUDIO_CD=1`): playback gain 1.0000 and the volume pass at the levels asked. Recording then failed; with the 16 KiB input ring and QEMU `b3af32815b8e` (not yet on the bench) the same check records at gain 1.0000, residual 1.8e-5. [why it once stalled](#why-origin-200-sound-stalled) |
| USB | not started | None |
| Setup (unattended install) | partial | `origin200-setup` and `origin200-mp-setup` 2026-12-19, `rad4-setup` (RAD4 as Setup's display, 1280 x 1024) 2026-12-19, on the bring-up stage; no check runs it through SGI's PROM. The Welcome box is off in the answer set, which the facts file needs. Install from the SGI CD on a blank disk: `origin200-blank-iso-setup` on the VGA card, and `rad4-blank-iso-setup` with the RAD4 as the only display, 2026-12-22. |
| NT Server | partial | `origin200-server-setup` 2026-12-18 (`ProductType = ServerNT`, 13 of 13 checks) and `origin200-server-desktop` 2026-12-19, on the bring-up stage; no check runs it through SGI's PROM |
| STOP screen | partial | `origin200-stop` passed 2026-12-18 (one run), on the bring-up stage; no check runs it through SGI's PROM. A forced STOP showed on the RAD4 on 2026-11-24 |
| Crash dump | partial | `origin200-dump` and `origin200-mp-dump` passed 2026-12-19 (and 2026-12-18): STOP `c000021a`, dump counted to 100, `MEMORY.DMP` (134,221,824 bytes, 2 processors) after the second boot, on the bring-up stage; no check runs it through SGI's PROM. The translation-entry path under a dump is covered only by a host test on this machine |
| Profile interrupt | partial | `origin200-profile` and `origin200-mp-profile` passed 2026-12-19: 1882 hits in two seconds on one processor, 1900 and 1986 pinned to each of two, none after the stop, on the bring-up stage; no check runs it through SGI's PROM. `ProfileTime` only: the CPU event counters are not driven. The profile runs at IRQL 7 inside the clock handler, not at `PROFILE_LEVEL` 8 |
| Clock | partial | `origin200-clock` passed 2026-12-19: NT's `date` and `time` set the Timekeeper (leap-cycle byte and checksum read from the store), on the bring-up stage; no check runs it through SGI's PROM |
| Switch to IRIX and back | partial | `os_type`: NT sets the byte through the HAL (`origin200-os-type`: ok in its latest run on the combined tree, failed once in round 3 with no cause recorded) and the CPU PROM's ship build reads it early and flips the mode word (a model run). `origin200-return` is refused: no dual-order image exists (the packer's start-up block and the unpack are built and host-tested). The shim has a `restore` mode, and no check runs the way back |

## Origin 2000 (IP27)

On QEMU's `origin2000`, one node and two. Details: [Origin 2000 page](ip27-origin-2000.md). Rows say "on the bring-up stage" where a check passed only with the machine started from our own firmware stage and no check runs the same thing through SGI's PROM and the chain loader; those rows are partial.

Results are the runs of 2026-12-18 and 2026-12-19, in the same terms as the Origin 200.

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | works | SGI's stock CPU PROM 6.156 and base I/O PROM plus our chain loader. `origin2000-prom-desktop` passed 2026-12-19 and 2026-12-11. Rebuilt CPU PROM not on the path; `origin2000-le-prom-desktop` and `origin2000-mp2-le-prom-desktop` fail in its start-up (fixes in, not rerun) |
| Processors | partial | One node, one processor: `origin2000-prom-desktop` 2026-12-19. Two nodes, one processor each (`2 System Processors [256 MB Memory]`): `origin2000-mp2-prom-desktop` passed three times in the last run of 2026-12-19 and failed in the two before it with no cause recorded; the stock PROM's restart block at `0x1000` outliving the reset is the inferred cause. Four processors on two nodes: `origin2000-mp4-desktop` 2026-12-19 (bring-up stage). Three and four nodes: `origin2000-3node-server-desktop` and `origin2000-4node-server-desktop` passed once and failed once on 2026-12-19, and the five-run acceptance of the routing fix is not met. Single-threaded QEMU stops two-node boots with 0x3B, cause unverified. Whether a real Hub resets the other node the way the model does is unknown |
| Memory | works | 131,072 KB on one node, 262,144 KB on two. Same checks |
| Disk controller and driver | works | `ql10wnt`. Setup installs to it and every desktop check boots from it |
| CD | partial | `origin2000-setup`, `origin2000-mp2-setup`, `origin2000-rad4km-setup` passed 2026-12-19, on the bring-up stage; no check runs it through SGI's PROM. `origin2000-rad4km-mp2-setup` passed once and stopped with STOP 0xA in a later run (an image-mapping race in NT, known, not retried) |
| Network | partial | `ioc3net.sys` on the BaseIO-G's IOC3. `origin2000-net` and `origin2000-mp2-net` passed 2026-12-19: ten pings each way, on the bring-up stage; no check runs it through SGI's PROM. One node and two; no more than ping. Throughput not measured |
| Keyboard and mouse | works | `ioc3kbd`. Keyboard and a click on Start in `origin2000-prom-desktop` 2026-12-19. Lock LEDs and typematic are not driven |
| Serial | partial | `ioc3ser.sys` on the BaseIO-G's IOC3. `origin2000-serial` passed 2026-12-19: a 4 KiB file to the host and back at 9600 and 115200 baud, `fc` clean, on the bring-up stage; no check runs it through SGI's PROM. The drain race of 2026-12-05 is fixed (`68d783ce`) |
| Real graphics head | partial | PsiTech RAD4-KM in the XIO PCI carrier (PCI bus 1, widget 12): `rad4.sys` framebuffer at 1280 x 1024 x 32, as the Origin 200. `origin2000-prom-desktop` and `origin2000-mp2-prom-desktop`, both 2026-12-02. `origin2000-rad4-gdi-scene` passed 2026-12-18 (one run; status page). OpenGL: NT's software OpenGL, with no OpenGL driver of ours (none is planned). The Origin 2000's real option, an IMPACT SI board (MGRAS): `origin2000-impact-desktop` ok 2026-12-04, with `-device sgi-mgras,slot=io3,product=si` in XIO slot 3 in place of the RAD4-KM, and our accelerated `mgras.sys` and `mgras.dll` drawing the desktop at 1280 x 1024 x 32 through the board's command FIFO. The model, not a board, is what ran; no proof stage. OpenGL: `origin2000-impact-gl-scene` draws the scene through our `mgrasgl.dll` with the CPU doing the geometry and the board's solid fills drawing (2026-12-04, one run); the board's own OpenGL path is not built. `origin2000-impact-gdi-scene` ok 2026-12-04 (one run): screen hash equal to the all-punting build's, board stores 5,827,710 against 7,205,710, so only fills are drawn by the board. `origin2000-impact-stop` ok (the HAL's text head draws the STOP screen over the desktop) |
| Sound | partial | MediaIO RAD1, `rad1.sys`, installed by the IP27 family CD. `origin2000-audio` 2026-12-22, through SGI's PROM on the CD's disk (`AUDIO_CD=1`): playback gain 1.0000 and the volume pass at the levels asked. Recording then failed; with the 16 KiB input ring and QEMU `b3af32815b8e` (not yet on the bench) the same check records at gain 1.0000, residual 1.8e-5. `origin2000-audio-bus1` last passed 2026-12-19 on the bring-up stage |
| USB | not started | None |
| Setup (unattended install) | partial | `origin2000-setup` and `origin2000-mp2-setup` passed 2026-12-19, `origin2000-rad4km-setup` 2026-12-19, on the bring-up stage; no check runs it through SGI's PROM. Install from the SGI CD on a blank disk with an IMPACT board as the only display: `origin2000-impact-blank-iso-setup` passed twice 2026-12-22. |
| NT Server | partial | `origin2000-server-setup`, `origin2000-mp2-server-setup` 2026-12-18 (13 and 14 of 14 checks, `ServerNT`) and `origin2000-server-desktop` 2026-12-19, on the bring-up stage; no check runs it through SGI's PROM. `origin2000-mp4-server-desktop` passed once (round 2, 2026-12-19) |
| STOP screen | partial | `origin2000-impact-stop` ok 2026-12-04 and `origin2000-impact-stop-cut` ok 2026-12-18 on the IMPACT board. On the RAD4-KM only a capture of a forced STOP (2026-11-25) exists; `origin2000-rad4-stop` is written and never run |
| Switch to IRIX and back | not started | `origin2000-return`, `origin2000-mp2-return` and `onyx2-return` are refused: no dual-order image exists. As the Origin 200 |

## Origin 300 (IP35)

On QEMU's `origin300`, two processors. Details: [Origin 300 page](ip35-origin-300.md). Rows say "on the bring-up stage" where a check passed only with the machine started from our own firmware stage and no check runs the same thing through SGI's PROM and the chain loader; those rows are partial. Results are the runs of 2026-12-19 unless a row says otherwise.

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | works | SGI's stock PROM 6.210 plus our chain loader. `origin300-prom-desktop` passed 2026-12-19. The rebuilt CPU PROM has every function in our source and is not on the path; `origin300-le-prom-start` passed 2026-12-18 (the processor comes up little-endian after `reflashcommit`) and `origin300-le-prom-desktop` fails (cause not confirmed). Flash erase and program times, and what a reset does to the flash, are unknown on hardware |
| Processors | works | Two processors on NT's multiprocessor kernel: `origin300-prom-desktop` and `origin300-mp-logon` passed 2026-12-19, each `2 System Processors [256 MB Memory] MultiProcessor Kernel`. `origin300-setup` boots both. The restart-block change of 2026-12-03 keeps the one-processor boots after a STOP 0x1E away |
| Memory | works | 262,144 KB; the stage describes one 256 MB bank. `origin300-setup` 2026-12-03 |
| Disk controller and driver | works | ISP1040 in head E under stock `ql10wnt.sys`. `origin300-setup` 2026-12-03 |
| CD | partial | `origin300-setup` passed 2026-12-19: disk at id 1, CD at id 4 on the same ISP1040 (on the bring-up stage; no check runs it through SGI's PROM) |
| Network | partial | `origin300-net` passed 2026-12-19 in one run and failed in the next (cause not confirmed), through SGI's PROM and the chain loader. BCM5701, `bcm570x.sys` |
| Keyboard and mouse | works | USB: `usbohci.sys` on the IO-8's OpenHCI (`origin300-usb` 2026-12-19). `origin300-desktop` clicks Start with it (2026-12-23) |
| Serial | partial | `ioc3ser.sys`. `origin300-serial` passed 2026-12-19, through SGI's PROM and the chain loader |
| Real graphics head | VGA stand-in | The product has no display head ([IP35 family](../designs/ip35-family.md)). `originfb.sys` on QEMU's VGA in a head E slot, 800 x 600 at 16 bits. `origin300-prom-desktop` 2026-11-28. Setup's display is stock `vga.sys` at 640 x 480 |
| Sound | partial | SGI lists no audio option. The IP35 family CD installs `ice1724.sys`, and `origin300-audio` 2026-12-22 played through a DM8 put in head E on QEMU: playback and volume pass. On the bring-up stage, not through SGI's PROM. Of five runs that day one lost typed keys, one lost 565 frames of the second playback and one stopped at start-up with 0x3B ([D-0029](../decisions/D-0029-multiprocessor-stop-3b.md)). The one run of 2026-12-23 lost 5136 frames of the second playback |
| USB | partial | `origin300-usb` and `origin300-usb-setup` passed 2026-12-19: keyboard logs on, mouse clicks the Welcome box, on the bring-up stage; no check runs it through SGI's PROM. One of the two devices sits behind a hub the model adds |
| Setup (unattended install) | partial | `origin300-setup` and `origin300-usb-setup` passed 2026-12-19, on the bring-up stage; no check runs it through SGI's PROM. `origin300-usb-up-setup` has never run. Install from the SGI CD on a blank disk: `origin300-blank-iso-setup` passed twice 2026-12-22. |
| NT Server | not started | `origin300-server-setup` last passed 2026-12-03 (`AdvServerType = SERVERNT`, three two-processor boots) and needs a rerun: the check is older than the done rule's date |
| STOP screen | partial | `origin300-stop` passed 2026-12-19: a hard error from `stopdesk.exe` bug-checks (STOP c000021a) and the HAL's STOP text reaches the IOC3 console. The HAL also draws the blue STOP screen on the VGA card in text mode. The VGA card is a stand-in |
| Crash dump | partial | `origin300-dump` passed 2026-12-19, on the bring-up stage; no check runs it through SGI's PROM |
| Profile interrupt | partial | `origin300-profile` passed 2026-12-19, on the bring-up stage; no check runs it through SGI's PROM |
| Switch to IRIX and back | partial | `origin300-switch` ok 2026-12-17 and `origin300-os-type` ok 2026-12-19; `origin300-return` ok 2026-12-19 in one run and failed in the next (cause not confirmed). NT's `os_type.exe` sets the byte, SGI's PROM boots IRIX, `boot -f dksc(0,2,8)nt` brings NT back. On the model. The IP35 PROM's early check cannot read the table yet |

## Fuel (IP34 board, IP35 software)

On QEMU's `fuel`, one processor. Details: [Fuel page](ip35-fuel.md).

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | works | SGI's stock PROM 6.210 plus the chain loader. `fuel-prom-desktop` passed 2026-12-19. `fuel-le-prom-desktop` (the rebuilt PROM alone) fails at the PROM's wait. Whether a real Fuel's flash takes the same two writes is not shown |
| Processors | works | One R14000, `1 System Processor [256 MB Memory]`. `fuel-prom-desktop` 2026-12-02. No multiprocessor run |
| Memory | partial | NT sees 256 MB of the model's 512 MiB: the stage describes one bank. `fuel-prom-desktop` 2026-12-02 |
| Disk controller and driver | works | Onboard ISP12160, our `ql12160.sys`. `fuel-prom-desktop` 2026-12-02. Second disk, bus reset not run. On QEMU `0e2174a57e9` an ISP1040 in head E never completed a command (no head E interrupts). QEMU `8d5905327e1` wires head E's interrupts for devices 1 and 2 (an approximation: the board's wiring is unknown, `ip35.rst`), yet four runs of a branch's check (`fuel-intx`, not on `main`) still got no command through and the trace shows no interrupt from head E's widget; cause not found (evidence `fuel-intx-20261206`) |
| CD | partial | `fuel-setup` and `fuel-isp-setup` passed 2026-12-19 (on the bring-up stage; no check runs it through SGI's PROM) |
| Network | partial | `fuel-net` passed 2026-12-19 on `cf518b02` and failed in the next run before the IOC3 pin fix (`8c4fc3f0`), through SGI's PROM and the chain loader |
| Keyboard and mouse | partial | `ioc3kbd.sys` on the IOC3's PS/2 port: keyboard works (`fuel-prom-desktop` 2026-12-02); the mouse: `fuel-prom-desktop` moves the pointer onto the Start button and its click opens the Start menu, 2026-12-18 (one run) |
| Serial | partial | `fuel-serial` passed 2026-12-19, through SGI's PROM and the chain loader |
| Real graphics head | partial | `fuel-vpro-desktop`, `fuel-vpro-gdi-scene`, `fuel-vpro-gl-scene`, `fuel-vpro-stop` and `fuel-vpro-stop-cut` passed 2026-12-19: a V12 (`sgi-odyssey`, widget 13) is the only display under `odsy.sys` and `odsy.dll` at 1280 x 1024 x 32, from the reset-vector stage with no PROM. `fuel-vpro-prom-desktop` (through the PROM) fails, and `fuel-vpro-setup` has never run. The stage starts the board without SGI's microcode or timing tables. The ordinary Fuel checks run on QEMU's VGA |
| Sound | partial | DM8 option board, `ice1724.sys`, installed by the IP35 family CD. `fuel-audio` 2026-12-22 through SGI's PROM on the CD's disk (`AUDIO_CD=1`): playback gain 1.0000 and the volume pass at the levels asked. No recording check |
| USB | partial | `fuel-usb` and `fuel-usb-setup` passed 2026-12-18 with the OpenHCI at head F device 5 as keyboard and pointer, on the bring-up stage; no check runs it through SGI's PROM |
| Setup (unattended install) | partial | `fuel-setup` 2026-12-19 (VGA stand-in in head E), `fuel-isp-setup` 2026-12-19 (an ISP1040 option card installs the CD's `ql10wnt.sys`), on the bring-up stage; no check runs it through SGI's PROM. Install from the SGI CD on a blank disk with a VPro board as the only display: `fuel-vpro-blank-iso-setup` passed twice 2026-12-22. |
| NT Server | not started | None |
| STOP screen | partial | `fuel-vpro-stop` ok 2026-12-05 (one run): the HAL's STOP screen replaces the desktop on the V12 (stage route only); `fuel-vpro-stop-cut` and `octane2-vpro-stop-cut` ok 2026-12-05 (one run each): the same screen with a command left half-written, once the HAL resets and restarts the board; a real board would draw nothing from that restart (no microcode or timing tables) |
| Switch to IRIX and back | works | `fuel-return` passed 2026-12-19: NT's `os_type.exe` sets irix, the HAL rewrites the flash, SGI's PROM boots the published IRIX image from SCSI id 3 to its login prompt, and the shim's commit brings NT back to the desktop |

## Origin 350 (IP35)

On QEMU's `origin350`: four processors, IO9 base I/O, PIC. Details: [Origin 350 page](ip35-origin-350.md).

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | works | SGI's stock PROM 6.210 plus the chain loader. `origin350-prom-desktop` and `origin350-mp-prom-desktop` passed 2026-12-19. `origin350-le-prom-desktop` fails. Rebuilt CPU PROM not on the path |
| Processors | works | NT Server on four: `origin350-mp-prom-desktop-server` 2026-12-03, `4 System Processors [256 MB Memory] MultiProcessor Kernel`, `ProductType = ServerNT`. Workstation on two (its licence limit): `origin350-mp-prom-desktop` 2026-12-03. One processor: `origin350-prom-desktop` 2026-12-03. winmsd lists four CPUs under the uniprocessor kernel. What the stock PROM leaves in the other restart blocks is unknown. The Server check failed on 2026-12-02 because its screen crops were recorded for the stock VGA driver's 640 x 480 while the refreshed disk now ran `originfb` at 800 x 600 (inferred from the hive and the order of changes; the old disk is gone). Re-recorded and passing 2026-12-03 |
| Memory | partial | 262,144 KB of the model's 2 GiB (one bank described) |
| Disk controller and driver | works | ISP12160, `ql12160.sys`, system read from bus 0. Same checks |
| CD | partial | `origin350-setup` and `origin350-up-setup` passed 2026-12-19 (on the bring-up stage; no check runs it through SGI's PROM) |
| Network | partial | BCM5701, `bcm570x.sys`. `origin350-net` passed 2026-12-19, through SGI's PROM and the chain loader. It shows agreement with the model, which follows public drivers, not hardware |
| Keyboard and mouse | partial | `ioc4kbd.sys` on the IOC4's PS/2 port. Keyboard works. The real IO9's wiring is unknown. Mouse: `origin350-prom-desktop` moves the pointer onto the Start button and its click opens the Start menu, 2026-12-18; which IOC4 port is the mouse is the model's choice (IP35-53) |
| Serial | partial | `ioc4ser.sys`. `origin350-serial` passed 2026-12-19, through SGI's PROM and the chain loader |
| Real graphics head | VGA stand-in | No graphics board is recorded for the product (the family page lists the display as none). QEMU's VGA in head 0 device 2 under `originfb.sys`; the Server check runs it at 800 x 600 x 16 |
| Sound | partial | DM8 board in head 1, `ice1724.sys`, installed by the IP35 family CD. `origin350-audio` passed 2026-12-19 through SGI's PROM, on an answer-set disk and with `-icount`; not rerun. No recording check |
| USB | partial | `origin350-usb` and `origin350-usb-setup` passed 2026-12-18 with an NEC USB card, on the bring-up stage; no check runs it through SGI's PROM |
| Setup (unattended install) | partial | `origin350-setup` (multiprocessor) and `origin350-up-setup` 2026-12-19, on the bring-up stage; no check runs it through SGI's PROM. `origin350-server-setup` fails (a timeout in its start-up script; `e0077e26` keeps the evidence of the next failure) |
| NT Server | not started | `origin350-mp-prom-desktop-server` last passed 2026-12-03; `origin350-server-setup` fails 2026-12-19, so no current Server disk exists |
| STOP screen | partial | `origin350-stop` passed 2026-12-19: the HAL's STOP text (c000021a) reaches the IOC4 console and the blue screen on the VGA card in text mode is compared. The VGA card is a stand-in |
| Crash dump | partial | `origin350-dump` passed 2026-12-19 on `cf518b02`; a run before the QL12160 dump fix (`d2e59441`) failed, on the bring-up stage; no check runs it through SGI's PROM |
| Profile interrupt | partial | `origin350-profile` passed 2026-12-19, on the bring-up stage; no check runs it through SGI's PROM |
| Switch to IRIX and back | works | `origin350-return` passed 2026-12-18 (one run, QEMU `cf00f64c5de`): the Fuel's return steps on this machine's one-processor desktop. NT's `os_type.exe` sets irix, the HAL rewrites the flash and puts the PIC heads back, SGI's PROM boots the published IRIX image from SCSI id 3 to its login prompt, and the shim's commit brings NT back to the desktop. PIC Control bit 9's sense is inferred (FW-IP35-11) |

## Tezro (IP35)

On QEMU's `tezro`: the one-PIC, one-processor board and the two-PIC board. Details: [Tezro page](ip35-tezro.md).

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | works | SGI's stock PROM 6.210 plus the chain loader and stage. `tezro-prom-desktop` passed 2026-12-19; `tezro-mp-prom-desktop` 2026-12-18; `tezro-two-pic-desktop` passed 2026-12-19 in one run and failed in the next (cause not confirmed). `tezro-le-prom-desktop` fails |
| Processors | partial | One R14000 (the model fits an R16000) on the uniprocessor kernel on both boards, and the multiprocessor kernel in `tezro-mp-prom-desktop` 2026-12-18. The two-PIC board starts four processors in QEMU. What the PROM leaves in the other restart blocks is unknown |
| Memory | partial | 262,144 KB of the model's 4 GiB (one bank described); no Tezro note checks it |
| Disk controller and driver | works | ISP12160, `ql12160.sys`. `tezro-prom-desktop` 2026-11-28 |
| CD | partial | `tezro-up-setup` passed 2026-12-19 (on the bring-up stage; no check runs it through SGI's PROM). `tezro-setup` fails: text mode passes and GUI mode hangs |
| Network | partial | `tezro-net` passed 2026-12-19, through SGI's PROM and the chain loader |
| Keyboard and mouse | partial | `ioc4kbd.sys`. Keyboard works. Mouse: `tezro-prom-desktop` moves the pointer onto the Start button and its click opens the Start menu, 2026-12-18 (one run) |
| Serial | partial | `ioc4ser.sys`. `tezro-serial` passed 2026-12-19, through SGI's PROM and the chain loader |
| Real graphics head | VGA stand-in | VPro (V10 or V12, widget 12 on the tower): the `odsy.sys` answer set `ip35/setup-tezro-vpro-up` and check `tezro-vpro-up-setup` exist and have never run. QEMU's VGA at head 0 device 2, or head 1 on the two-PIC board, under `originfb.sys`. QEMU `sgi-origami` takes an optional V12 at widget 12 on both Tezro boards (`ip53.rst`; the published Tezro inventory has its V12 at widget 12, observed) and the stock PROM finds it on the four-processor board. The route from the XIO connector to the Bedrock is unknown, and no check has given a Tezro a V12. The model has the TI bridge, as the tower's audio path on `tezro-ip53` (IO9 head 0 device 2, the ICE1724 behind it), which is not the VPro's slot. The second PIC's widget 11 heads are empty |
| Sound | partial | Onboard DM8, `ice1724.sys`, installed by the IP35 family CD. `tezro-audio` 2026-12-22 through SGI's PROM, on the uniprocessor answer set's disk: playback and volume pass, after one run whose chain loader stalled before NT on a loaded host. On the CD's disk (multiprocessor kernel) one run stopped with STOP 0xA, [NT's image-mapping race](../decisions/D-0040-stop-a-image-mapping-race.md), and the next played both passes at gain 1.0000; the check still fails there on its one-processor banner. No recording check |
| USB | partial | `tezro-usb` and `tezro-usb-setup` passed 2026-12-18 with an NEC card in head 1, on the bring-up stage; no check runs it through SGI's PROM |
| Setup (unattended install) | partial | `tezro-up-setup` 2026-12-19 and `tezro-server-setup` 2026-12-18, on the bring-up stage; no check runs it through SGI's PROM. `tezro-setup` fails (GUI mode hangs every run). `tezro-vpro-up-setup` stopped with STOP 0xA in the first GUI-mode boot on 2026-12-20 (the HAL left IRQL 8 after a driver's debug line) and passed once with the fix |
| NT Server | partial | `tezro-server-setup` passed 2026-12-18 (18 of 18 install checks, run for `tezro-mp-prom-desktop`), on the bring-up stage; no check runs it through SGI's PROM |
| STOP screen | partial | `tezro-stop` passed 2026-12-19: the HAL's STOP text reaches the IOC4 console and the blue screen on the VGA card in text mode is compared. The VGA card is a stand-in. The tower's STOP on the L1 display has no check |
| Switch to IRIX and back | works | `tezro-return` passed 2026-12-18 (one run, QEMU `cf00f64c5de`) on the two-PIC board: NT's `os_type.exe` sets irix, the HAL rewrites the flash and puts all four PIC heads back (the second PIC's too, inferred), SGI's PROM boots the published IRIX image from SCSI id 3 to its login prompt, and the shim's commit brings NT back to the desktop with widget 11 found again. PIC Control bit 9's sense is inferred (FW-IP35-11) |

## Onyx 350 (IP35)

On QEMU's `onyx350,topology=onyx350-ip53` (four R16000, 8 GiB). The model is a test bench, not evidence of what the machine does. Details: [Onyx 350 page](ip35-onyx-350.md).

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | partial | SGI's stock PROM 6.210 plus the chain loader. `onyx350-prom-desktop` passed 2026-12-19 in one run and failed in the next (cause not confirmed); it also passed 2026-12-18. `onyx350-le-prom-desktop` fails. The stage reads the Bedrock's widget from its widget control register and printed `0xb` on the model's Onyx 350 (`onyx350-return`, 2026-12-18); a published PROM trace of a graphics module, whose Onyx 350 identity is inferred, prints "HUB at 0x0 attached as widget 0xb" (observed). The captured PROM is 6.211 |
| Processors | partial | One processor on the uniprocessor kernel (winmsd lists four). Four not run |
| Memory | partial | 262,144 KB of the model's 8 GiB |
| Disk controller and driver | works | The same ISP12160 and `ql12160.sys`: `onyx350-prom-desktop` 2026-12-03 and 2026-12-18 |
| CD | partial | `onyx350-up-setup` passed 2026-12-19 (on the bring-up stage; no check runs it through SGI's PROM). `onyx350-setup` fails with STOP 0x3B in the installed system's first boot |
| Network | partial | `onyx350-net` passed 2026-12-19 in one run and failed in the next (cause not confirmed), through SGI's PROM and the chain loader |
| Keyboard and mouse | partial | On the model, the IOC4's PS/2 port. The real machine's keyboard is on a four-port USB card in the base module, whose head and device are unknown; the USB driver binds the first controller only and polls |
| Serial | partial | `onyx350-serial` passed 2026-12-19 in one run and failed in the next; one earlier run stalled in QEMU at the cold-reset wait, through SGI's PROM and the chain loader |
| Real graphics head | partial | The default console is QEMU's VGA. The InfiniteReality4 pipe at widget 10 (`ip53.rst`) has an NT path: the stage attaches it and `kona.sys` and `kona.dll` draw the logon and desktop at 1280 x 1024 (`onyx350-kona-desktop`, passed 2026-12-18 on the stage route and its own Setup disk). The pipe's start-up is the model's power-up state, the crossbar word's place and the credits are inferred, and no real-hardware XIO route is known. The stock PROM goes silent on serial with the pipe fitted (GFX-KN-09), and the STOP screen is not drawn on it (GFX-KN-08). The V12 at widget 12 has a Setup profile and no desktop check yet (GFX-VP-05) |
| Sound | partial | `onyx350-audio` and `onyx350-audio-up-setup` passed 2026-12-19 in one run through SGI's PROM, with `-icount`; `onyx350-audio` failed in the next on the BCM5701 device window (fixed). Not rerun. No recording check |
| USB | partial | `onyx350-usb` and `onyx350-usb-setup` passed 2026-12-19 in one run; `onyx350-usb` failed in the next, on the bring-up stage; no check runs it through SGI's PROM. The card's location on a real machine is unknown |
| Setup (unattended install) | partial | `onyx350-up-setup` 2026-12-19, on the bring-up stage; no check runs it through SGI's PROM. `onyx350-setup` fails (STOP 0x3B); `onyx350-server-setup` has never run |
| NT Server | not started | None |
| STOP screen | partial | `onyx350-stop` passed 2026-12-19 in one run and failed in the next (cause not confirmed). The HAL's STOP text reaches the IOC4 console and the blue screen on the VGA card is compared. The VGA card is a stand-in |
| Switch to IRIX and back | works | `onyx350-return` passed 2026-12-18 (one run, QEMU `cf00f64c5de`): the Origin 350's return steps on this machine's one-processor desktop. NT's `os_type.exe` sets irix, the HAL rewrites the flash and puts both PIC heads back, SGI's PROM boots the published IRIX image from SCSI id 3 to its login prompt, and the shim's commit brings NT back to the logon and the facts file. PIC Control bit 9's sense is inferred (FW-IP35-11) |

## Onyx2 (IP27)

On QEMU's Onyx2 rack, one node (`onyx2,topology=onyx2-rack,nodes=1` with `sgi-kona product=ir3`; the rack topology refuses `product=ir2`). The disk is the one `onyx2-setup` made. Evidence: `kona-bench-20261204`, `gfx3-land-20261204`, `kona-pin-20261205`; the [graphics notebook](../notebooks/graphics.md). The machine page is [Onyx2](ip27-onyx2.md).

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | partial | The reset-vector stage for every check but one. `onyx2-prom-desktop` ok 2026-12-18 (one run, QEMU `cf00f64c5de`): SGI's stock PROM 6.156 and the chain loader boot NT to the logon screen and desktop, and the PROM's own `hinv` lists the pipe (a graphics controller, a KONA board in slot io3). The little-endian PROM has not run on this machine (FW-IP27-04, FW-IP27-06) |
| Processors | partial | One node. One processor on the uniprocessor kernel: `onyx2-kona-desktop` and `onyx2-desktop` ok 2026-12-18 (one run each, QEMU `cf00f64c5de`), `1 System Processor` in the banner, one R10000 and `NUMBER_OF_PROCESSORS=1` in the facts. Two processors: `onyx2-mp-desktop` is written (`-smp 2` on the one node, NT's multiprocessor kernel) and has not run, because the Setup disk it boots did not pass (IP27-33) |
| Memory | partial | `onyx2-kona-desktop` ok 2026-12-18 (one run, QEMU `cf00f64c5de`): winmsd's physical memory reads 131,072 K for the machine's 128 MiB, and the kernel banner says `120 MB Memory` because the stage keeps 8 MiB for the pipe's text-mode frame. One node, no PROM run, so the PROM's memory configuration is not read |
| Disk controller and driver | works | The Origin 2000's `ql10wnt` boots the refreshed disk in every check below |
| CD | not started | None |
| Network | works | `onyx2-net` ok 2026-12-18 (one run, QEMU `cf00f64c5de`): `ioc3net.sys` on the BaseIO-G's IOC3, NT's ping and the host's ping each get ten replies. QEMU's VGA card is the display, as in `onyx2-desktop` |
| Keyboard and mouse | partial | The checks type the logon. Mouse: `onyx2-kona-desktop` moves the pointer onto the Welcome box's Close button and its click removes the box, 2026-12-18 (one run; the run of 2026-12-17 never moved the pointer, see IP27-14). Lock LEDs and typematic are not driven (IP27-30) |
| Serial | works | `onyx2-serial` ok 2026-12-18 (QEMU `cf00f64c5de`, rerun on the tree with the interrupt markers): `ioc3ser.sys` makes the IOC3's port B COM1 and NT's own mode and copy move a 4 KiB pattern both ways at 9600 and 115200 baud, `fc` finds no difference, the divisor writes are in the trace. The log also shows the receive arriving by interrupt, not by poll (`ioc3ser: received by interrupt 00000001`, by poll 0). QEMU's VGA card is the display |
| Real graphics head | partial | InfiniteReality pipe (`sgi-kona`, widget 15) under `kona.sys` and `kona.dll`: `onyx2-kona-desktop` ok 2026-12-12 on the disk `onyx2-setup` made. `onyx2-kona-gdi-scene` ok 2026-12-12: screen hash equal to the all-punting build's, pipe stores 7,115,308 against 11,218,558 punting. `onyx2-desktop` ok on QEMU's VGA as the stand-in. One run each, QEMU `cf00f64c5de`. The model draws from power-up: no firmware is loaded and no start-up packets are sent. OpenGL is switched on in `kona.dll` and the code for the real pipe's start-up, a desktop context of its own, GL contexts, windows and swaps is on main (host tests and driver builds only; no guest has run it) |
| Sound | partial | `onyx2-audio-install` ok 2026-12-18 (one run after a fix to the check file, QEMU `cf00f64c5de`): the Multimedia applet installs `rad1` for the MediaIO's RAD1 and `installcheck` finds the service, the `Drivers32` values and both files. Playback fails: `onyx2-audio` FAILED on 2026-12-18 in two runs, the tone arrives at the right amplitude with zero-frame gaps every 240 ms, cause not found (IP27-34). Recording is IP27-19 |
| USB | not started | None |
| Setup (unattended install) | works | `onyx2-setup` ok 2026-12-12: the pipe is the only display, text-mode Setup draws through the stage's text-mode frame, and the OEM display entry installs `kona.sys` and `kona.dll`. Install from the SGI CD on a blank disk, the pipe the only display: `onyx2-blank-iso-setup` passed twice 2026-12-22. |
| NT Server | not started | None |
| STOP screen | works | `onyx2-kona-stop` ok 2026-12-12 (one run): the HAL's text head draws the STOP screen over the desktop through the pipe's command FIFO, and the display driver stays off the pipe afterwards |
| Switch to IRIX and back | not started | None |

## Visual Workstation 320 and 540 (x86)

On QEMU's `visws540`, Windows 2000 SP4 and XP through our own loader, `arcldrxp.exe`. Desktop results are single runs recorded in the notebook, not named checks. Details: [Visual Workstation page](x86-visual-workstation.md).

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Firmware path | works | SGI's PROM 1.1005 starts our loader. `boot-check` (file reads, `visws/loader`) passed 2026-11-28 on its second run. Windows 2000 and XP desktops 2026-11-27, one run each. Two loader fixes since (2026-11-30) have no guest run |
| Processors | partial | The XP desktop runs XP's multiprocessor kernel from the transplant; the processor count is not recorded and multiprocessor is not shown |
| Memory | partial | The loader passes the PROM's memory list to the kernel; no size is recorded |
| Disk controller and driver | works | The kernel's own `atapi.sys`, `PartMgr.sys`, `disk.sys`, `Fastfat.sys`. Every desktop run |
| CD | partial | The loader's ISO 9660 reader reads the CD (`boot-check` 2026-11-28). Setup from the CD: not started |
| Network | not started | None recorded |
| Keyboard and mouse | not started | None recorded |
| Serial | partial | The loader logs to COM2. No Windows serial driver recorded |
| Real graphics head | partial | The desktops use SGI's patched HAL and the boot video (`BOOTVID.dll`) from the disk. Our display driver is not started. The XP desktop reports a very low colour depth. The notebook does not say whether the model's display is SGI's own graphics chip or a stand-in (unverified) |
| Sound | partial | PCI Digital Audio Board, `rad1.sys` and `rad1.dll`, on NT 4.0 SP4 on the 320 model: first guest run 2026-11-30 found the driver did not load and every format played at 44.1 kHz. Both fixed (`8edbe45d`, `506209c4`). Rerun 2026-12-04 on SP4 and SP6a, 320 and 540: the driver loads unpatched and 22.05 kHz, 11.025 kHz and 48 kHz play at their own pitch, but the 44.1 kHz stereo tone is bit-exact in only 2 of 8 plays (cause not settled; the driver's refill margin is the suspect). Two wave devices and a blue screen after `net start rad1` recorded, not fixed. That run's logs are not in this repository |
| USB | not started | None recorded |
| Setup (unattended install) | not started | The loader does not build Setup's block |
| NT Server | not started | None |
| STOP screen | partial | STOP 0x7B screens under our loader on both disks (2026-11-27); STOP 0x7F on XP's test disk, caused by its HAL, not the loader |
| Switch to IRIX and back | not started | None |

## Why Origin 200 sound stalled

The check captured nothing from 2026-11-29 until 2026-12-04. Both causes were in our stage, not QEMU's models. The [Origin 200 and 2000 notebook](../notebooks/origint.md) entry of 2026-12-04 has the measurements.

1. **The flash image's word order, fixed in `e1730171`.** The stage's node-flash image was stored the way an older QEMU read it. QEMU `26d07c743ec` gives a little-endian CPU each flash doubleword unchanged, so the restarted CPU fetched swapped words, took instruction bus errors and printed nothing: an empty serial log and no audio frames. Every Origin stage that boots through `devarc` was hit, not only audio.
2. **The stage ran from flash, fixed 2026-12-04 (`devarc/ip27: run the Origin stage from RAM`).** QEMU executes flash one instruction per translated block, so under the default `-icount shift=3,sleep=off` the stage's one-second ISP1040 command timeout took about 40 minutes of host time. The 2026-12-02 note blamed the ISP1040 model; the 2026-12-04 measurements (ISP trace, Count rate, translated-block statistics) show it was not. The stage now copies its code to RAM first, and `devarc/check-ramtext.py` checks the copy at build time.

The other machines, all rerun on 2026-12-04 on the fixed harness, one run each:

| Machine | Sound state |
|---|---|
| Origin 200 | `origin200-audio` fails before the stage fix and passes after it |
| Origin 2000 | `origin2000-audio` (MediaIO) fails before the stage fix and passes after it. `origin2000-audio-bus1` passes 2026-12-05 once the check makes the carrier IOC3's keyboard the active one |
| O2 and Octane | `o2-audio`, `octane-audio` and both install checks pass |
| Indy | `indy-audio` and `indy-audio-install` pass (rerun 2026-12-11). One 2026-11-29 failure was not reproduced |
| Indigo2 | `indigo2-audio-install` and `indigo2-sound` pass 2026-12-11 |
| Visual Workstation | First guest run of the driver 2026-11-30 found two driver bugs, since fixed and not rerun |

## Machine pages and this table

The Origin 200, Origin 2000, Fuel, Origin 300, O2 and Visual Workstation pages were refreshed on 2026-12-05 to this table; the Origin 200, Origin 2000, Origin 350, Tezro, Fuel and O2 pages were corrected again on 2026-12-10 for the runs of 2026-12-05 and 2026-12-06 and for the test bench's move to QEMU `8d5905327e1`. The Octane, Tezro, Onyx 350 and Origin 350 pages had only their false claims corrected (HEART's cold-reset bit, the TI bridge, the Bedrock port, the serial check). The Indy and Indigo2 pages are dated by their last runs. The Onyx2 has no page. Where a page and this table disagree, this table is newer.

## What this page does not show

- Anything on real hardware.
- Throughput or speed of any driver: all hosts were heavily loaded.
- Checks that exist but have no recorded run: `origin2000-rad4-gdi-scene`. `origin350-serial` now has a kept verdict line (2026-12-06); the earlier pass of `3e6d623e` had none.
- Altix, Challenge, Onyx, Crimson and the Indigo: see the [overview](README.md).
