# Indigo2 (IP22)

[Status overview](README.md)

Windows NT 4.0 on the SGI Indigo2, in emulation (iris). It boots through SGI's stock IP22 5.3 Rev E PROM, with a small hook, to a logged-in desktop. Nothing has run on a real Indigo2.

Every Indigo2 check was run on 2026-12-11 on iris branch `indy/nt` at `2311cb13d`, from this repository's tree with that day's fixes. Results carry that date unless they say otherwise. The checks are boot checks in [`tools/bootcheck`](../../tools/bootcheck/README.md): they start the emulator, drive the guest and compare what they see. The runs' logs and screens are in the evidence store under `g7-ip22-guest-pass-20261211`, whose README lists them.

## What works now

- **NT Setup runs unattended.** Check `indigo2-setup` passed 2026-12-11. Text-mode Setup, the restarts, then the installed system logs on with a working mouse. The answer set (`ip22/setup-indigo2`) installs the SCSI, display, Ethernet and serial drivers as OEM entries, and the network address comes from DHCP. The other Indigo2 checks boot the disk this check makes.

- **Logged-in NT desktop through SGI's PROM.** Check `indigo2-prom-desktop` passed 2026-12-11 on `2311cb13d` on the disk `indigo2-setup` made, and 2026-11-27 on the prebuilt install, once on iris build `22560160e` and once on `2311cb13d`. The System Properties and winmsd screens name the machine as `SGI-IP22`, `MIPS-R4400` and 262,144 KB. winmsd's HAL row reads `Windy HAL (IP22 Indigo2)`. Logs: [build 22560160e](../notebooks/windy/indigo2-indigo2-prom-desktop-20261127.boot.txt), [build 2311cb13d](../notebooks/windy/indigo2-indigo2-prom-desktop-2311cb13d-20261127.boot.txt). Screens: [desktop](../notebooks/windy/indigo2-prom-desktop-desktop-20261127.png), [System Properties](../notebooks/windy/indigo2-prom-desktop-sysdm-20261127.png), [winmsd System tab](../notebooks/windy/indigo2-prom-desktop-winmsd-system-20261127.png).

  ![winmsd System tab on the Indigo2: MIPS-R4400, Windy HAL (IP22 Indigo2)](../notebooks/windy/indigo2-prom-desktop-winmsd-system-20261127.png)

  ![The NT desktop on the Indigo2, with the Welcome tip](../notebooks/windy/indigo2-prom-desktop-desktop-20261127.png)

- **Same boot from the desktop check.** Check `indigo2-desktop` passed 2026-12-11 on the disk `indigo2-setup` made, and 2026-11-27 on build `22560160e` with the same HAL row. Log: [indigo2-desktop, 2026-11-27](../notebooks/windy/indigo2-indigo2-desktop-20261127.boot.txt). The Setup-made disk shows the System Properties dialog 22 pixels further down and to the right, and winmsd has a Network tab, so the two checks' crops were taken again.

- **Newport drawing and the STOP screen.** Checks `indigo2-gdi` and `indigo2-stop` passed 2026-12-11. The drawing scene matches its hashes and the STOP screen replaces the desktop, with the bench build of the display driver copied over the installed one for the scene (the ship driver has no counters). Check `indigo2-gl-scene` (the Indy's OpenGL scene on this disk) passed 2026-12-12 with the Indy's frame hash, counter bounds and crops unchanged, so iris draws the scene the same on both machines; what a real Indigo2's board revision would show is not measured.

- **Ethernet.** Check `indigo2-net` passed 2026-12-11. `seeq8003.sys` takes its station address from the network node the HAL builds from iris's settings block (`08:00:69:12:34:56`, the same value as the Indy's run), binds to TCP/IP at 192.168.0.2 through the answer set and gets ten answers from iris's gateway.

- **Restart.** Check `indigo2-restart` passed 2026-12-12. `envtest.exe` set a boot variable, Start > Shut Down > Restart ran the HAL's restart, the stage came back with the variable restored from the NT block, and the second logon read it still set. The first run failed on a marker-order mistake in the check file (fixed); a second run passed.

- **Power-off.** Check `indigo2-poweroff` passed 2026-12-18. Start > Shut Down > Shut down the computer reached the HAL's halt ("It is now safe to turn off your computer." on serial channel B) and iris noted the guest's power-off. The Setup tree sets Winlogon's `PowerdownAfterShutdown`; without it NT stops at its own "safe to turn off" box and never calls the HAL. The Express disk's tree sets it too; `indigo2-express-poweroff` passed 2026-12-18 on iris's Express board.

- **Serial.** Check `indigo2-serial` passed 2026-12-12 on iris `indy/nt` with the SCC's local loopback (iris `ac3e2e119`, applied on `indy/nt` as `3327e7247` with one log macro renamed to build there). `sccser.sys`'s load-time loopback prints `sccser: loopback at 9600 bytes ok 00000100` (115200 is skipped: the SCC's input is 3.672 MHz), and the 4,096-byte pattern file moved out over SCC channel A and back at 9600 and at 38400 baud and compared equal. Evidence: `ip22-serial-loopback-20261212/indigo2-serial` in the evidence store. Nothing about a real Z85C30 is shown.

- **Sound playback and master volume.** Checks `indigo2-audio-install` and `indigo2-sound` passed 2026-12-11: the Multimedia applet's Add button installs `hal2.sys` and `hal2.dll` from the OEM driver disk, and the played tone's volume pass reads gains of 1.0000 of 0.75 and 1.0001 of 0.375 over 93,360 frames, the same as the Indy's. No recording check exists.

- **Only the HAL row differs from the Indy.** The same HAL runs on both machines with no change. The Indigo2's first run failed the crop of the HAL row and nothing else; the logon dialog, Start button and processor row match the Indy's.
- **NT Setup from the SGI CD on a blank disk, with a Newport or an Express board.** `indigo2-newport-blank-iso-setup` passed twice and `indigo2-express-blank-iso-setup` twice, 18 of 18 install assertions each: our little-endian PROM in the Rev E one-image flash, `arcinst` from the CD, text mode and GUI mode answered by key with no answer file, the desktop at 1280 x 1024, Setup's Detected Display box naming `newport` or `gr2`. Evidence `indigo2-blank-disk` (`desktop.png`, `detected-display.png`, `hardware.png` and the serial log for each board). Notebook: [shared](../notebooks/shared.md#2026-12-22-the-sgi-cd-installs-nt-on-a-blank-disk-on-the-indigo2).

## How it boots

SGI's stock IP22 PROM is not rebuilt for the Indigo2. The route is the Indy's, with the Indigo2 PROM's own address for the byte-order routine.

1. Power-on. iris starts its own copy of SGI's IP22 5.3 Rev E PROM. At load, a 25-word hook is written into the PROM's free area and the call to the PROM's byte-order routine is redirected to it. On this image that routine is at `0xbfc01f00`; the Indy's PROM image has it at a different address. The hook is pinned to the image's hash.
2. The hook switches the CPU to little-endian. EEROM word 0 reads `0xfbff` after the switch, and the layer reads the CPU control register back with the little-endian bit set on both boards. That bit is bit 18 (`0x40000`): the stock PROM's start-up code builds its two byte orders with initial values that differ by exactly it (chips `platforms/ip22/reset-byte-order.md`, section 4, read from the PROM source), which ranks above Linux's header naming bit 17.
3. The layer builds the same ARC tree the Indy's does, with the board's name changed. ARC is the firmware interface NT's loader expects. The board is taken from the system ID: `Windy HAL (IP22 Indigo2): MC rev 3, IOC 0.8, R4400SC`.
4. NT loads its kernel and the HAL, logs on and shows the desktop. The proof screens are taken from the desktop.

Setup from the CD runs unattended with its own check, `indigo2-setup`, and its own answer set (`ip22/setup-indigo2`).

## Firmware

**Stock, not rebuilt.** The Indigo2 boots SGI's IP22 5.3 Rev E PROM unchanged except for the hook. The rebuild has its starting point: `ip22/prom` lists the image's 1,395 functions and builds each as assembly or, for 158 of them, as a Rev E module checked by differential scenarios against the stock image; laid over the image the result equals it byte for byte outside those 158. None of it runs on iris. No comparison of the Indigo2 boot against stock is recorded, so the byte-order route is shown by the boot, not by a request-for-request match. The O2 has that comparison; see [the O2 page](ip32-o2.md).

**Hook.** The hook is 25 words, placed in the image's zero-filled area. A search of the image found no reference into that area, which is a pattern search and not a proof that the PROM never reads it. The check passing is the evidence for now.

## Drivers and hardware

| Device | Driver | State |
|---|---|---|
| CPU, interrupts, timer, clock | `Windy HAL (IP22 Indigo2)` | Works on one R4400SC processor. Interrupts come through INT2 at `0x1fbd9000`, the address Linux's IP22 code uses (a software expectation); the keyboard and disk interrupts reach the HAL through it on iris. |
| SCSI disk (WD33C93A, two controllers) | Our miniport (`wd33c93`) | Works. Setup installs it as an OEM entry and every check boots from the first controller. The stage lists the HPC3's second port as a second adapter node and the miniport claims it (`indigo2-setup`, 2026-12-18). With a disk on the second port (`indigo2-scsi2-disk`, 2026-12-18) the stage lists it under that node and reads its sector 0, and NT copies a 1 MiB file off it with a matching hash. |
| Keyboard and mouse (PS/2) | stock `i8042prt` | Work on iris. The checks type into the guest. The mouse attaches because the pointer node's identifier is `SGI-IOC2-PS2`: stock `i8042prt` only attaches a pointer whose identifier contains `PS2`. |
| Display (Newport) | `newport.sys` and `newport.dll` | Setup installs them; the desktop, the drawing scene and the STOP screen show on iris (2026-12-11). `indigo2-gl-scene` (OpenGL scene, the Indy's values) passed 2026-12-12. |
| Display (Express, GR2) | `gr2.sys` and `gr2.dll` | Shown once, on the blank-disk install: `indigo2-express-blank-iso-setup` passed twice on 2026-12-22, Setup's Detected Display box names `gr2` and `gr2.dll` draws the desktop at 1280 x 1024 (evidence `indigo2-blank-disk`). Before that: `indigo2-express-setup` gets through text-mode Setup's video start-up once `gr2.sys` maps a shadow frame, and then no pixel from NT reached iris's Express board on 2026-12-11. Two code defects found since by reading iris's board model are fixed and unproved in a guest (see below). `indigo2-express-gdi` and `indigo2-express-stop` exist beside `indigo2-express-desktop`; none has run. |
| Sound (HAL2) | `hal2.sys` and `hal2.dll` | Playback and master volume work in iris (2026-12-11). Recording is not checked. |
| Ethernet | `seeq8003.sys` | Works in iris: `indigo2-net` pings the gateway ten times with the address read from the network node (2026-12-11). |
| Serial ports | `sccser.sys` | Moves data at 9600 and 38400 baud in iris. The driver runs no load-time loopback self-test, as IRIX's runs none. The HAL reports both channels, and stock `Serial` is kept off the SCC nodes: it stopped the first Setup boot with STOP 0x1E because the node's baud clock was not one of the four values it accepts. |
| EISA | none | Not shown. EISA is deferred in the design. |
| Setup from the CD | `indigo2-setup` | Works (2026-12-11). |

## Not done yet / known issues

- Nothing has run on a real Indigo2. Every result is from iris.
- **The Express board drew nothing from NT in iris (2026-12-11). It draws on the blank-disk install of 2026-12-22.** `indigo2-express-blank-iso-setup` passed twice once our PROM staged the board's console files from the flash (`tools/pack/ip22dual.py --express`, `stage_express` in `ip22/prom/src/le.rs`); its first run failed only because two screens' hashes were still Newport's. `indigo2-express-setup`, `-desktop`, `-gdi` and `-stop` have not been rerun, so the account below of why 2026-12-11 drew nothing, and the two defects it found, were not tied to the fix by a before-and-after run. The 2026-12-11 analysis: `indigo2-express-setup` ran text-mode Setup past video start-up and the installed system booted, but iris's Express model kept the PROM's text screen and its counters did not move, while the same tokens typed by hand through iris's monitor drew. Reading our FIFO writer against iris's model (iris `indy/nt` `2311cb13d`, `src/dev/gr2/mod.rs` and `hq2.rs`) found that every token word and the status read went through the byte-lane rule the probe settles on for the narrow ports. iris's narrow ports take the register value from the low byte, so the probe settles on the reversing rule there, and the writer then byte-reversed each operand (a box corner of 1023 arrived as `0xff030000`); iris's interpreter turns such a box into at most one stray pixel, and puts the glyphs far off the screen. The crate's own contract says words are the same in both byte orders and only the narrow ports follow the rule, so `Fifo` now takes no lane (commit `gr2: send FIFO words and read the status word without the byte-lane rule`). This is a reading of code and one host test, not a guest result: the text start's own words never used the rule, and the 2026-12-11 evidence does not show the start's clear on the screen either, so a second cause (the head refused before it started) is not excluded. For that, the HAL now writes `[ip22] Express ...` lines on the serial console saying why a head was refused or stopped (files, lane, probe, screen, timing, a poll that ran out), and `GR2_TRACE=1` on `indigo2-express-setup` has iris write its annotated capture of the guest's FIFO words to `gr2-fifo.trace` (an iris built with `gputrace`). `indigo2-express-desktop`, `indigo2-express-gdi` and `indigo2-express-stop` stay blocked until a run shows a pixel. A second defect, found afterwards in iris's decode (iris `indy/nt` `2311cb13d`, `src/dev/gr2/xmap5.rs`, `vc1.rs`): the byte and half-word ports were reached by 32-bit stores of the value in the first lane, and iris takes a word store to the colour table port as a whole packed entry and a word store to VC1's command and sram ports as the register value, so the text colours came out empty and every VC1 timing, display-ID and cursor half-word was byte-swapped by the reversing rule the probe settles on. The ports are now reached with byte and half-word accesses at the lane-equivalent address (+3 and +2), which the gr2 host contract advises first, and the 32-bit forms stay as the fallback the probe tries only when the narrow ones do not stick (commit `gr2: reach the byte and half-word ports with byte and half-word accesses`). This too is a reading of code with host tests, not a guest result, and no guest was run for it: the IRIX media the console microcode is cut from were not unpacked on the build host. The glyph row order and the bottom-left origin of the character command are no longer open choices: the gr2 pages now establish the words the PROM and kernel send (bottom row first, a halfword a row, six header words, 18 row words) and rate the board's reading of them (top bit leftmost, first row at the bottom) as inferred from the PROM banner reading upright only that way; our code sends exactly that, and a screenshot of a glyph is still what would settle the inference.
- The scene check draws through the bench build of the display driver, not the ship one: the ship `newport.sys` and `newport.dll` carry no test hooks.
- EISA and an R5000 module are not run.
- IMPACT graphics runs on the emulator only (`indigo2-impact-blank-iso-setup`, one Solid IMPACT in the graphics slot). On a real board it may stay dark or draw wrongly: the raster and RDRAM set-up a cold board needs is not written, and the byte-lane decode for a little-endian host is unknown ([mgras](../../crates/mgras/README.md#host-layouts)). OpenGL, the STOP screen and GDI scenes are not run on it.
- Iris's own Indigo2 notes give the MC system ID as `0x10`, and its MC test expects `0x13`. The HAL read revision 3 on every run, so the boot does not depend on it. The two iris records have not been reconciled.

## Evidence

All paths are in this repository.

2026-12-11 runs: serial logs, screens and run notes in the evidence store under `g7-ip22-guest-pass-20261211` (its README says which run is which). The repository holds no copy.

Boot logs:
- [indigo2-prom-desktop, build 22560160e](../notebooks/windy/indigo2-indigo2-prom-desktop-20261127.boot.txt)
- [indigo2-prom-desktop, build 2311cb13d](../notebooks/windy/indigo2-indigo2-prom-desktop-2311cb13d-20261127.boot.txt)
- [indigo2-desktop](../notebooks/windy/indigo2-indigo2-desktop-20261127.boot.txt)

Screens:
- [desktop](../notebooks/windy/indigo2-prom-desktop-desktop-20261127.png)
- [System Properties](../notebooks/windy/indigo2-prom-desktop-sysdm-20261127.png)
- [winmsd System tab, build 22560160e](../notebooks/windy/indigo2-prom-desktop-winmsd-system-20261127.png)
- [winmsd System tab, build 2311cb13d](../notebooks/windy/indigo2-prom-desktop-winmsd-system-2311cb13d-20261127.png)

Full history: the [Indy and Indigo2 notebook](../notebooks/windy.md), entries dated 2026-11-27, and the [Windy design](../designs/windy-nt-platform.md).
