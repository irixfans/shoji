# Indy (IP22/IP24)

[Status overview](README.md)

Windows NT 4.0 on the SGI Indy, in emulation. The emulator is iris. The machine boots from SGI's own PROM, with a small hook, to a logged-in desktop. Nothing has run on a real Indy.

Every Indy check was run again on 2026-12-11 on iris branch `indy/nt` at `2311cb13d`, from this repository's tree with that day's fixes. Results below carry that date unless they say otherwise. Every check named below is a boot check in [`tools/bootcheck`](../../tools/bootcheck/README.md): it starts the emulator, drives the guest and compares what it sees. The runs' logs and screens are in the evidence store under `g7-ip22-guest-pass-20261211`, whose README lists them.

## What works now

- **Logged-in NT desktop from SGI's PROM.** Check `indy-prom-desktop`, passed 2026-11-29 once on `main`, on iris branch `indy/nt` at `2311cb13d`. The log shows `SGI-IP22`, `MIPS-R4400` and `Windy HAL (IP24 Indy)` with the clock at 75,008,700 Hz. The install is the prebuilt one the notebook calls the Jazz-made install. The same check passed once on 2026-11-28 ([log](../notebooks/windy/indy-prom-desktop-indy-nt-20261128.boot.txt)). Logs: [serial](../notebooks/windy/indy-prom-desktop-main-2311cb13d-20261129.boot.txt). Screens: [desktop](../notebooks/windy/indy-prom-desktop-main-desktop-20261129.png), [winmsd System tab](../notebooks/windy/indy-prom-desktop-main-winmsd-system-20261129.png).

  ![The NT desktop on the Indy](../notebooks/windy/indy-prom-desktop-main-desktop-20261129.png)

  ![winmsd System tab on the Indy](../notebooks/windy/indy-prom-desktop-main-winmsd-system-20261129.png)

- **NT Setup runs unattended.** Check `indy-setup` passed 2026-12-11 (and three runs on 2026-11-28). Text-mode Setup, the restarts, then the installed system logs on with the mouse working. The answer set installs the SCSI, display, Ethernet and serial drivers as OEM entries, and the network address comes from DHCP so no dialog waits for input. The kept disk's registry names our `newport` display driver and its files are in place. Each run ends with a `checkdisplay` line saying the driver is installed and in use. The other Indy checks boot the disk this check makes. Logs: [run 1](../notebooks/windy/indy-setup-oemdisplay-run1-20261128.boot.txt), [run 2](../notebooks/windy/indy-setup-oemdisplay-run2-20261128.boot.txt), [run 3](../notebooks/windy/indy-setup-oemdisplay-run3-20261128.boot.txt). Screens: [desktop](../notebooks/windy/indy-setup-oemdisplay-run1-desktop-20261128.png), [System Properties](../notebooks/windy/indy-setup-oemdisplay-run1-sysdm-20261128.png), [winmsd System tab](../notebooks/windy/indy-setup-oemdisplay-run1-winmsd-system-20261128.png).

- **Newport drawing.** Check `indy-gdi-scene`: a fixed drawing scene, compared by hash. Passed 2026-11-27 twice on the final driver and 2026-11-28 once on `indy/nt`. Newport is the Indy's graphics board; its drawing chip is REX3. The checks run at 1280 by 1024 with 8 bits per pixel. Rerun 2026-12-11 on the disk `indy-setup` made, with the bench build of the display driver (the ship driver has no counters) copied over the installed one. Log: [2026-11-28](../notebooks/windy/indy-gdi-scene-indy-nt-20261128.boot.txt). Screen: [the scene under `newport.dll`](../notebooks/graphics/indy-gdi-scene-newport-dll-20261127.png).

  ![The drawing scene under newport.dll](../notebooks/graphics/indy-gdi-scene-newport-dll-20261127.png)

- **OpenGL.** Check `indy-gl-scene` passed 2026-12-11 on the disk `indy-setup` made, with the bench build of the OpenGL driver (the ship driver exports no counters, and the first rerun that day printed zeros), and 2026-11-28 twice on `indy/nt`. It draws a lit cube and compares the frame hash. Part of the frame reaches the screen through REX3 and the rest is pushed as pixels. Log: [2026-11-28](../notebooks/windy/indy-gl-scene-indy-nt-20261128.boot.txt). Screen: [the scene on the desktop](../notebooks/graphics/indy-gl-scene-raster-20261128.png).

  ![The lit cube scene on the Indy desktop](../notebooks/graphics/indy-gl-scene-raster-20261128.png)

- **STOP screen over the desktop.** Check `indy-stop` passed 2026-12-11 and 2026-11-28. NT raises a bug check on purpose after the desktop is drawn, and the blue text screen appears with none of the desktop left. Log: [2026-11-28](../notebooks/windy/indy-stop-indy-nt-20261128.boot.txt). Screen: [STOP screen](../notebooks/graphics/indy-stop-20261128.png).

  ![The STOP screen over the Indy desktop](../notebooks/graphics/indy-stop-20261128.png)

- **Power-off.** Check `indy-poweroff` passed 2026-12-18. Start > Shut Down > Shut down the computer reached the HAL's halt ("It is now safe to turn off your computer." on serial channel B) and iris noted the guest's power-off. The Setup tree sets Winlogon's `PowerdownAfterShutdown`; without it NT stops at its own "safe to turn off" box and never calls the HAL.

- **Restart.** Check `indy-restart` passed 2026-12-11 and 2026-11-28. Log: [2026-11-28](../notebooks/windy/indy-restart-indy-nt-20261128.boot.txt). Through the little-endian PROM, `indy-le-prom-restart` passed 2026-12-18: the PROM keeps RAM when the memory controller still holds its banks and the layer's marker is in RAM, so the layer restores the NT environment block (that the controller keeps its banks through `WR_ST` is observed in iris, unknown on hardware). `indy-le-prom-setup` passed the same day: NT Setup with both its restarts started from that PROM.

- **Sound playback and master volume.** Check `indy-audio` passed again 2026-12-11 on the disk `indy-audio-install` left, with the same gains (1.0000 of 0.75 and 1.0001 of 0.375), and `indy-audio-install` passed that day. Earlier: `indy-audio` passed 2026-12-04, one run on `main` `c878a0ca` and iris `indy/nt` `2311cb13d`: all 96,000 source frames equal, and the volume pass at gains of 1.0000 of 0.75 and 1.0001 of 0.375. The same check passed on 2026-11-29 and 2026-11-28; one 2026-11-29 run failed and has not been reproduced (see the known issues). `indy-audio-install` passed the same day: the Multimedia applet's Add button installed `hal2.sys` and `hal2.dll` and `installcheck` was ok. No recording check exists. Logs: [indy-audio, 2026-12-04](../notebooks/origint/2026-12-04-indy-audio-ok.boot.txt), [indy-audio-install, 2026-12-04](../notebooks/origint/2026-12-04-indy-audio-install-ok.boot.txt), [2026-11-29 run](../notebooks/windy/indy-audio-per-chip-dll-run3-20261129.boot.txt), [2026-11-28 run](../notebooks/windy/indy-audio-volume-20261128.boot.txt).

- **Ethernet.** Check `indy-net` passed 2026-12-11. `seeq8003.sys` binds to TCP/IP at 192.168.0.2 through Setup's answer set, and NT's ping gets ten answers from iris's gateway at 192.168.0.1. The driver takes the station address from the PROM's network node (`08:00:69:12:34:56` in this run), not from a setting. Nothing about a real Seeq 8003 or a real network is shown.

- **Serial.** Check `indy-serial` passed 2026-12-12 on iris `indy/nt` with the SCC's local loopback (iris `ac3e2e119`, applied on `indy/nt` as `3327e7247` with one log macro renamed to build there). `sccser.sys`'s load-time loopback prints `sccser: loopback at 9600 bytes ok 00000100` (115200 is skipped: the SCC's input is 3.672 MHz), and the 4,096-byte pattern file moved out over SCC channel A and back at 9600 and at 38400 baud and compared equal. Evidence: `ip22-serial-loopback-20261212/indy-serial` in the evidence store. The driver has since dropped that load-time loopback, and `indy-serial` passed without it on 2026-12-21 on iris `2311cb13d`. Nothing about a real Z85C30 is shown.

- **Little-endian PROM from a cold power-on, to the NT desktop in the framebuffer.** The rebuilt little-endian PROM (`ip24prom-le` with the layer in flash) brings the memory controller up from reset (`ip22/prom/src/mcinit.rs`, in the order of the chips page `platforms/ip22/prom-memory-bringup.md`) and hands over to the layer. On iris 2311cb13d with the MC's bank registers empty at reset it sized 16 MiB + 32 MiB (the page's worked example: `MEMCFG0` read back as `0x23006704` after the hand-over, `CPUCTRL1` 0x16, `GIO64_ARB` 0x401, `CPU_MEMACC` 0x11453433, `GIO_MEMACC` 0x00034322, `RPSS_DIVIDER` 0x104) and reached the ARC layer, and with two 128 MiB banks it booted the disk `indy-setup` made to the logon dialog and the desktop, read from the REX3 framebuffer. The PROM now also sets up Newport's video (`ip22/prom/src/newport.rs`, from the newport repository's `platforms/newport/prom-bringup.md` at f5968138: graphics reset pulse, Bt445 clock, VC2 tables, XMAP9, colour map, plane clears), taking the timing records from the user's own IP24 5.3 Rev B10 image through `mkflash.py`, so iris reports a 1280 x 1024 mode and its CI screenshot shows the logon dialog and the desktop in the colours the stock route gives (it printed `Newport: monitor ID 10, 1280 x 1024 at 60 Hz, 24 planes`). 2026-12-12, evidence in the evidence store under `indy-cold-mc-20261212` and `indy-newport-init-20261212`. Unknown, marked in `newport.rs`: the Bt445 register meanings, the clock chip at display-bus address 11, the flat-panel probes (a panel board, monitor ID 0x82 or 0x83, is not detected), the delay unit and the byte lanes a little-endian CPU's REX3 transfers use (found by a probe; iris takes the first byte in bits 31:24). Driven by hand; `indy-le-prom-desktop` has not run (no kept Setup disk: `indy-setup` did not finish). Not run on hardware. A run with four banks (128, 128, 128, 64 MiB) reached the NT kernel banner with 382 MB and was not taken further; the revision 5 branch is brought up but refused by the hand-over.
- **NT Setup from the SGI CD on a blank disk.** `indy-blank-iso-setup` passed twice on 2026-12-22 (18 of 18 install assertions): `arcinst` partitions the empty disk, text mode and GUI mode are answered by key with no answer file, and the desktop is `newport` at 1280 x 1024. It needed three fixes found by the first runs: the console's receiver was off, key names such as Page Down were typed as letters, and the bootcheck frame size was IP35's. Evidence `sgi-cd-blank-disk-20261221` (`pass1-*.png`, `pass2-*`, serial logs). Notebook: [shared](../notebooks/shared.md#2026-12-22-the-sgi-cd-installs-nt-on-a-blank-disk-on-the-indy).

## How it boots

SGI's stock IP24 PROM is big-endian. NT here runs the CPU little-endian. So the route uses the stock image with a hook, not a rebuilt PROM.

1. Power-on. SGI's PROM 5.3 runs. The hook is 25 words that a modified PROM chip would carry. The emulator applies it at load time.
2. The hook starts a big-endian stub from the volume header. The stub stages the NT ARC layer, the firmware interface NT's loader expects, and moves a memory bank to physical address 0.
3. The stub calls the PROM's own byte-order flip. It writes word 0 of the EEPROM and restarts the CPU. The memory controller reads the EEPROM and runs the CPU little-endian. The hook then enters the ARC layer.
4. NT's loader starts from the disk and loads our HAL. The log shows `Windy HAL (IP24 Indy)`, R4400SC.
5. The disk's drivers come up: our WD33C93A SCSI miniport, `newport.sys` and `newport.dll` for the display, and `hal2.sys` for sound. The logon dialog and the desktop follow.

`indy-prom-desktop` is the only check that goes through SGI's PROM. The other desktop checks boot the prebuilt install that the notebooks call the Jazz-made install.

## Firmware

**Rebuild.** SGI's PROM is being rebuilt in Rust, one routine at a time, and each stage is compared with stock on iris: the requests on the bus, the RAM stores and the console output.
- The first stage, from reset to the first console line, is complete. Every routine it runs is rebuilt and the stage compares identical to stock. Evidence: [PROM README](../../ip22/prom/README.md), [PROM notebook](../notebooks/prom.md).
- The second stage, from reset to the menu's `Option?` prompt, is partly rebuilt. The hybrid image matches stock at the checkpoints in the notebook. The README and the notebook give different totals for this stage, so this page gives none.
- The stock PROM is used as the reference and is not in the repository. Images come from the user.

**The hook.** The 25-word hook is the stand-in for a modified PROM chip. A real Indy would need a chip that carries it. Which part a real chip is, and whether it is socketed, is not known.

**Boot art.** The badge art needs about 1.7 KB of data and some code. The Indy image has about 1.5 KB free, so the badge is not drawn. Nothing shows it on the screen.

## Drivers and hardware

| Device | Driver | State |
|---|---|---|
| CPU, interrupts, timer | `Windy HAL (IP24 Indy)` | Works on one processor, R4400SC. The clock is calibrated at each boot to about 75 MHz. A real Indy's rate is not shown. |
| SCSI disk (WD33C93A) | Our miniport | Works. Every check reads its disk through it. The STOP 0x1E on the first Setup run of 2026-12-11 came from the CD's stock `Serial` driver, not from the SCSI service (see the serial row). |
| Graphics (Newport, REX3) | `newport.sys` and `newport.dll` (ours) | Works in iris at 1280 by 1024, 8 bits per pixel: the drawing scene, the OpenGL frame and the STOP screen, with the hardware cursor hidden. No other depth is shown. |
| OpenGL | `newport.dll` | Works in iris. Speed on real hardware is not shown. |
| Sound (HAL2) | `hal2.sys` and `hal2.dll` | Playback and master volume work in iris (2026-12-04 and 2026-12-11). Recording is not checked. One run on 2026-11-29 failed, not reproduced. |
| Ethernet | `seeq8003.sys` | Works in iris: `indy-net` pings the gateway ten times with the address read from the PROM's network node. Its ring and request logic has host tests. |
| Serial ports | `sccser.sys` | Moves data at 9600 and 38400 baud in iris, with no load-time loopback self-test: the driver no longer runs one, as IRIX's runs none. The SCC's input clock is 3.672 MHz, so 115200 is not offered. The HAL reports both channels, and stock `Serial` is kept off the SCC nodes: it stopped the first Setup boot because the node's baud clock was not one of the four values it accepts, so the nodes now carry no device data. Channel B is the HAL's debug port. |
| Mouse and keyboard | stock `i8042prt` | Work. The mouse attaches because the pointer node's identifier is `SGI-IOC2-PS2`: stock `i8042prt` only attaches a pointer whose identifier contains `PS2`. |

## Not done yet / known issues

- Nothing has run on a real Indy. Every result is from iris.
- Every Indy check needs iris branch `indy/nt`. It is not on iris's upstream `main`, and the iris build on this repository's `main` cannot start the Indy.
- **A sound run failed on 2026-11-29 and is not reproduced.** The run produced no frames at 48 kHz and Media Player said all wave devices were in use. Its dump held 6.17 million frames at 22.05 kHz (about 280 s of a stream; the 2026-12-04 run has 10 s of it), which fits something holding the device with a looping stream, but the holder was not identified: one passing rerun and no kept failing run cannot tell the driver, iris and an NT sound event apart. Log: [failed run](../notebooks/windy/indy-audio-per-chip-dll-run1-fail-20261129.boot.txt), with [Media Player's message](../notebooks/windy/indy-audio-per-chip-dll-run1-wave-in-use-20261129.png). The harness prints FAILED itself when the sound step fails since 2026-11-30 (`6b679364`).
- **The scene checks draw through the bench driver, not the ship one.** The ship `newport.sys`, `newport.dll` and `newptgl.dll` carry no test hooks, so `indy-gdi-scene` and `indy-gl-scene` copy the bench builds over the installed files. The desktop checks run on the ship drivers.
- **A STOP during a repaint.** The check `indy-stop` passes on the plain run. With `STOP_BUSY=1`, which starts a second thread that keeps pushing pixels, it failed four of six runs on 2026-11-28. A trace on iris suggested a half-fed pixel block was still pending when the HAL cleared the screen, and the HAL now raises to the highest IRQL when the console takes the screen back (`94266f92`). Five runs of the probe on 2026-12-12 all passed. That is five runs on iris, where the earlier failure rate was two in three, not evidence from the chip.
- **Recording is not checked.** Only playback and the volume pass have a check.
- **Sound's volume registers are not understood.** The driver writes them at `0xff` and scales each sample itself. The scale of the chip's registers is unknown.
- The byte order a real Indy starts in, and what a real chip with the hook would need, are unknown.
- The PROM's second stage is partly rebuilt. A third stage is defined but not captured.
- The badge art is not drawn. The image does not have room for it yet.
- Expansion slots are not shown on any Indy check.
- The little-endian PROM sets up Newport's video from the user's own IP24 5.3 Rev B10 image (the timing records are SGI's and not in the tree); without that image at flash-build time the screen stays blank. Both it and the memory controller sequence (the stock PROM's, from the chips page) have the unknowns listed in `ip22/prom/README.md` and have not run on hardware.
- The Indigo2 is covered by its own notebook and not on this page.

## Evidence

All paths are in this repository.

2026-12-11 runs: serial logs, screens and run notes in the evidence store under `g7-ip22-guest-pass-20261211` (its README says which run is which). The repository holds no copy.

Boot logs and run output:
- [indy-prom-desktop, 2026-11-29](../notebooks/windy/indy-prom-desktop-main-2311cb13d-20261129.boot.txt)
- [indy-prom-desktop, 2026-11-28](../notebooks/windy/indy-prom-desktop-indy-nt-20261128.boot.txt)
- [indy-desktop, 2026-11-28](../notebooks/windy/indy-desktop-indy-nt-20261128.boot.txt)
- [indy-setup, three runs on 2026-11-28](../notebooks/windy/indy-setup-oemdisplay-run1-20261128.boot.txt), [run 2](../notebooks/windy/indy-setup-oemdisplay-run2-20261128.boot.txt), [run 3](../notebooks/windy/indy-setup-oemdisplay-run3-20261128.boot.txt)
- [indy-gdi-scene, 2026-11-28](../notebooks/windy/indy-gdi-scene-indy-nt-20261128.boot.txt)
- [indy-gl-scene, 2026-11-28](../notebooks/windy/indy-gl-scene-indy-nt-20261128.boot.txt)
- [indy-stop, 2026-11-28](../notebooks/windy/indy-stop-indy-nt-20261128.boot.txt), with the [STOP log](../notebooks/graphics/indy-stop-20261128.boot.txt)
- [indy-restart, 2026-11-28](../notebooks/windy/indy-restart-indy-nt-20261128.boot.txt)
- [indy-audio, 2026-11-29 passing run](../notebooks/windy/indy-audio-per-chip-dll-run3-20261129.boot.txt), [2026-11-29 failing run](../notebooks/windy/indy-audio-per-chip-dll-run1-fail-20261129.boot.txt), [2026-11-28 volume run](../notebooks/windy/indy-audio-volume-20261128.boot.txt)

Screens:
- [desktop](../notebooks/windy/indy-prom-desktop-main-desktop-20261129.png) and [winmsd System tab](../notebooks/windy/indy-prom-desktop-main-winmsd-system-20261129.png), 2026-11-29
- [Setup desktop](../notebooks/windy/indy-setup-oemdisplay-run1-desktop-20261128.png), [Setup System Properties](../notebooks/windy/indy-setup-oemdisplay-run1-sysdm-20261128.png) and [Setup winmsd](../notebooks/windy/indy-setup-oemdisplay-run1-winmsd-system-20261128.png), 2026-11-28
- [drawing scene](../notebooks/graphics/indy-gdi-scene-newport-dll-20261127.png), 2026-11-27
- [OpenGL scene](../notebooks/graphics/indy-gl-scene-raster-20261128.png), 2026-11-28
- [STOP screen](../notebooks/graphics/indy-stop-20261128.png), 2026-11-28

Check files: [`indy-prom-desktop`](../../tools/bootcheck/checks/indy-prom-desktop.toml), [`indy-audio`](../../tools/bootcheck/checks/indy-audio.toml).

Full history: the [Indy notebook](../notebooks/windy.md), the [graphics notebook](../notebooks/graphics.md), the [PROM notebook](../notebooks/prom.md) and the [Indy PROM rebuild](../../ip22/prom/README.md).
