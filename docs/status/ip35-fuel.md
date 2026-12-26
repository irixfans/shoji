# Fuel (IP35)

[Status overview](README.md)

Windows NT 4.0 on the SGI Fuel, in emulation (QEMU). The machine starts SGI's stock IP35 PROM 6.210, which hands over to a small loader of ours in the flash, and then to a logged-in desktop on one R14000 processor. Nothing has run on a real Fuel.

Last checked against the notebooks on 2026-12-05; the head E note was updated for QEMU `8d5905327e1` on 2026-12-10. The newest Fuel desktop run is `fuel-prom-desktop` on 2026-12-05 (`wave4-land-20261205`, one run), and it passed. The 2026-12-02 run also passed; the 2026-11-30 run failed on dialog placement. Every check named below is a boot check in [`tools/bootcheck`](../../tools/bootcheck/README.md): it starts the emulator, drives the guest and compares what it sees.

## What works now

- **Logged-in NT desktop on one R14000 processor, through SGI's PROM.** Check `fuel-prom-desktop`, passed 2026-11-28 on `main` `05fb6935`. The log's header records `bootcheck: fuel-prom-desktop: ok`. System Properties reads `MIPS-R14000`, `SGI-IP35`, 262,144 KB RAM. winmsd's System tab reads `Sindows HAL (IP35)`, and its Version tab reads `MIPS Uniprocessor Free`. This is one run, so there is no rate. Log: [serial](../notebooks/ip35/fuel-prom-desktop-codename-20261128.boot.txt). Screens: [desktop](../notebooks/ip35/fuel-prom-desktop-codename-desktop-20261128.png), [System Properties](../notebooks/ip35/fuel-prom-desktop-codename-sysdm-20261128.png), [winmsd System](../notebooks/ip35/fuel-prom-desktop-codename-winmsd-system-20261128.png), [winmsd Version](../notebooks/ip35/fuel-prom-desktop-codename-winmsd-version-20261128.png).

  ![The NT desktop on the Fuel](../notebooks/ip35/fuel-prom-desktop-codename-desktop-20261128.png)

  ![System Properties on the Fuel: MIPS-R14000, SGI-IP35](../notebooks/ip35/fuel-prom-desktop-codename-sysdm-20261128.png)

- **Passed again on 2026-12-02.** `fuel-prom-desktop` on `main` `d9b8423b` (QEMU `a6d4df441a5`, host load average 75 to 290): `bootcheck: fuel-prom-desktop: ok`, one run. The console reads `1 System Processor [256 MB Memory]`. The System Properties dialog was back at x 133, where the 2026-11-28 run had it, and the check's crop matched; why the 2026-11-30 run placed it 22 pixels left is still not found. Log: [serial](../notebooks/ip35/2026-12-02-recheck-fuel-prom-desktop-ok.serial.txt), [verdict](../notebooks/ip35/2026-12-02-recheck-fuel-prom-desktop-ok.boot.txt). Screens: [desktop](../notebooks/ip35/2026-12-02-recheck-fuel-prom-desktop-ok.desktop.png), [System Properties](../notebooks/ip35/2026-12-02-recheck-fuel-prom-desktop-ok.sysdm.png).
- **Same check on the earlier HAL.** Passed 2026-11-28 on `main` `f77fb950`, before the HAL's display name changed to `Sindows`. Its screens show `OrigiNT HAL (IP35)`. Log: [serial](../notebooks/ip35/fuel-prom-desktop-20261128.boot.txt). Screens: [desktop](../notebooks/ip35/fuel-prom-desktop-desktop-20261128.png), [winmsd System](../notebooks/ip35/fuel-prom-desktop-winmsd-system-20261128.png).
- **Keyboard and mouse on the IOC3's PS/2 port.** The same check reads `ioc3kbd: keyboard reset replies`, `mouse reset replies` and `ioc3kbd: ready`. It types Ctrl+Alt+Delete on the keyboard and waits for the logon box. Screen: [logon dialog](../notebooks/ip35/fuel-prom-desktop-logon-dialog-20261126.png), from the first pass on 2026-11-26.
- **Disk on the onboard QLogic ISP12160.** The desktop boots from a disk on the Fuel's own SCSI chip, through our `ql12160.sys` driver. The stage reads the same disk through the same chip code.
- **Serial loopback on the IOC3's port B.** Not a check marker. The 2026-11-28 log shows `ioc3ser: loopback at 9600 bytes ok` and `loopback at 115200 bytes ok`, and `COM1 is the IOC3's port B`. A loopback runs the chip against itself. No cable or second machine is involved. The data check over a host socket is `fuel-serial` (below).
- **NT Setup from the SGI CD on a blank disk, on a VPro board.** `fuel-vpro-blank-iso-setup` passed twice on 2026-12-22 (18 of 18 install assertions) with no VGA card: GUI mode's Detected Display box names `odsy` and the desktop is drawn by the board at 1280 x 1024. Evidence `sgi-cd-blank-disk-20261221`. The VPro desktop on the installed system passed earlier as `fuel-vpro-iso-setup` (2026-12-21).

## How it boots

1. Power-on. SGI's stock IP35 PROM 6.210 starts and finds a volume header on the onboard SCSI chip. The header holds our shim.
2. The shim writes a boot block and a stub into sector 0 of the node flash, and keeps a copy of the stock PROM in the flash tail. The mode word still says big-endian, so the shim resets the node.
3. The PROM runs again. The shim reads the memory configuration, writes the stage into the flash tail, and clears bit 15 of the mode word (`549aa985` to `549a2985`). It resets the node again. The CPU now comes up little-endian.
4. The boot block restores the memory configuration and starts our stage from RAM. The stage prints `board Fuel (IP34), CPU R14000, RAM 256 MiB`.
5. The stage hands over to NT's loader. The kernel starts with `Sindows HAL (IP35)` on one processor, prints `1 System Processor [256 MB Memory]`, brings up the keyboard, and shows the logon box and then the desktop.

The emulator is QEMU's `sgi-origami` branch, build `b5d0e2ed2da`, with the `fuel` machine on one processor and 512 MiB. The stage describes only the first 256 MiB bank, so NT sees 256 MB. Whether a real Fuel's PROM and flash accept the same two writes is not shown.

## Firmware

**The PROM.** SGI's stock IP35 PROM 6.210, from the flash, not our rebuild. Our rebuild of the CPU PROM has every function in our source since 2026-12-03 (`16be82a1`), 563 `naked_asm!` uses remain ([ip35/prom](../../ip35/prom/README.md)); no check boots it. The Origin 300 boots the same PROM.

**The shim.** Our code. Its check lines show each step: `shim: sector 0 rewritten with the dual-order block and the stub`, `shim: record and layer written to the flash tail`, `shim: mode word bit 15 cleared`, and `shim: stock copy in the flash tail verifies`.

**Shim status, no OS.** On 2026-11-26 the stock PROM with the shim's status command read the flash on QEMU's `fuel`. It reported the CFI query, the AMD command set, big-endian, boot block not installed, and payload byte sum 0. Log: [shim status](../notebooks/ip35/fuel-shim-status-20261126.boot.txt).

## Drivers and hardware

| Device | Driver | State |
|---|---|---|
| CPU, interrupts, timer | `Sindows HAL (IP35)` | Works on one processor. The boot log reads the counter at 249,996,040 Hz. A real Fuel's rate is not shown. |
| Onboard SCSI (QLogic ISP12160) | `ql12160.sys` | Works in QEMU. The desktop boots from its disk. A second disk and a second bus are not run. |
| Keyboard and mouse (IOC3 PS/2) | `ioc3kbd.sys` | Works. The check types into the guest. |
| Serial (IOC3 port B) | `ioc3ser` | Loopback at 9600 and 115200 bytes passes in the boot log. `fuel-serial` ended `ok` on 2026-12-18 (one run): NT's own `mode` and `copy` moved a 4 KiB pattern file both ways over COM1 at both rates through a host socket on port B, and `fc` found no differences. The model does not pace its transmitter, so the rate shows only in the divisor writes. |
| Display | QEMU's VGA card, in head E; a V12 on the reset-vector stage | The PROM-route desktop draws on the VGA card. `fuel-vpro-desktop` passed 2026-12-05 (one run): a V12 at widget 13 is the only display under `odsy.sys` and `odsy.dll`, 1280 x 1024 x 32. Through the PROM a fitted V12 takes the console off the serial line, so that route is not run. `fuel-vpro-gdi-scene` and `fuel-vpro-gl-scene` are written and not run: they boot the disk `fuel-vpro-setup` makes. The OpenGL check runs the CPU rasteriser with the span stream drawn as quads and pixel pushes; the emulator starts the board with no microcode, so the board's triangle path is not run. [winmsd System](../notebooks/graphics/fuel-vpro-desktop-winmsd-system-20261205.png) |
| USB (OHCI) | none | Not yet shown. A USB keyboard on the Fuel's OHCI has not run. |
| Option SCSI card in head E (ISP1040) | none | Does not work in QEMU. See the known issues. |
| Ethernet | `ioc3net.sys` | Not yet shown. The stage reads the station address from the L1 (request 8) and `fuel-net` is written, not run. |
| Audio | none | Not yet shown. |
| STOP screen | the HAL | `fuel-vpro-stop` passed 2026-12-05 (one run): the HAL's STOP screen replaces the desktop on the V12 (stage route only). |

## NT Setup on the model

Check `fuel-setup` ended `ok` on 2026-12-12 (`main` `6e937c68`): NT 4.0 Setup runs unattended through setupldr, text mode and GUI mode on the Fuel's XBridge, restarts into the installed system and reaches the desktop with the check's `[[fact]]` tables matched. `fuel-net` needs the disk that run made and its 2026-12-12 attempt died when the host's runtime-directory tmpfs filled, so it has no result yet. `fuel-serial` refuses to start: the IOC3's port B has no known host-side chardev on QEMU's `fuel` (unknown).

## Not done yet / known issues

- Nothing has run on a real Fuel. Every result is from QEMU.
- **The 2026-11-30 desktop check failed, on dialog placement only; the 2026-12-02 rerun passed.** `fuel-prom-desktop` ran once on `main` `7f1c9478`, after the four-processor HAL change (`6c7e20b0`). System Properties came up reading `MIPS-R14000`, `SGI-IP35` and `262,144 KB RAM`, the same text as the 2026-11-28 pass, but the dialog sat 22 pixels further left (title bar at x 111, was 133), so the check's fixed crop of its title bar never matched and the script stopped. Why the window moved is not found, and the serial log has no error lines. The run was on a host at load about 220. Logs: [run](../notebooks/ip35/2026-11-30-fuel-prom-desktop-FAILED.boot.txt). Screens: [System Properties](../notebooks/ip35/2026-11-30-fuel-sysdm-failed.png), [desktop](../notebooks/ip35/2026-11-30-fuel-welcome.png).
- **Head E option cards do not complete commands.** An ISP1040 in head E on QEMU's Fuel never finished a command on `0e2174a57e9`, because the model connected no interrupt lines from head E. The onboard chip avoids this. QEMU `8d5905327e1`, the bench's build since 2026-12-09, wires head E's interrupts for devices 1 and 2; the Fuel's own slot wiring is not published, so that map is an approximation (`ip35.rst`). On it a branch's check (`fuel-intx`, not on `main`) still got no command through in four runs, and the trace shows no interrupt from head E's widget; cause not found (evidence `fuel-intx-20261206`). Log of the original failure: [blocked run](../notebooks/ip35/fuel-prom-desktop-blocked-20261126.boot.txt). Trace: [head E trace](../notebooks/ip35/fuel-head-e-no-interrupt-20261126.trace.txt).
- The desktop names the machine `SGI-IP35`, the platform name. The word "Fuel" appears only in the stage's console line.
- NT sees 256 MB of the 512 MiB the model is set up with (`fuel-setup` and `fuel-prom-desktop`, 2026-12-12 and 2026-12-18): the PROM's second 256 MiB bank is a gigabyte up and the stage describes only RAM contiguous from 0. Gap item IP35-77.
- The shim's volume header shows up to NT as a second 4 MiB disk. This is harmless.
- Each Fuel desktop result is one run, so there are no repeat rates.
- Not run on the Fuel: the IRIX switch and return (built for the Origin 300 only), the USB keyboard, and a second disk or a bus reset. VPro is covered by the two checks above.

## Evidence

All paths are in this repository.

Boot logs and run output:
- [fuel-prom-desktop-codename-20261128.boot.txt](../notebooks/ip35/fuel-prom-desktop-codename-20261128.boot.txt) (newest, `main` `05fb6935`)
- [fuel-prom-desktop-20261128.boot.txt](../notebooks/ip35/fuel-prom-desktop-20261128.boot.txt) (`main` `f77fb950`)
- [fuel-prom-desktop-20261126.boot.txt](../notebooks/ip35/fuel-prom-desktop-20261126.boot.txt) (first desktop)
- [fuel-prom-desktop-blocked-20261126.boot.txt](../notebooks/ip35/fuel-prom-desktop-blocked-20261126.boot.txt) (head E option card, no desktop)
- [fuel-shim-status-20261126.boot.txt](../notebooks/ip35/fuel-shim-status-20261126.boot.txt) (shim status, no OS)

Other records:
- [fuel-head-e-no-interrupt-20261126.trace.txt](../notebooks/ip35/fuel-head-e-no-interrupt-20261126.trace.txt) (model trace of the head E card)
- [fuel-prom-desktop.toml](../../tools/bootcheck/checks/fuel-prom-desktop.toml) (the check's markers and screen hashes)

Screendumps:
- 2026-11-28, `05fb6935`: [desktop](../notebooks/ip35/fuel-prom-desktop-codename-desktop-20261128.png), [System Properties](../notebooks/ip35/fuel-prom-desktop-codename-sysdm-20261128.png), [winmsd System](../notebooks/ip35/fuel-prom-desktop-codename-winmsd-system-20261128.png), [winmsd Version](../notebooks/ip35/fuel-prom-desktop-codename-winmsd-version-20261128.png)
- 2026-11-28, `f77fb950`: [desktop](../notebooks/ip35/fuel-prom-desktop-desktop-20261128.png), [System Properties](../notebooks/ip35/fuel-prom-desktop-sysdm-20261128.png), [winmsd System](../notebooks/ip35/fuel-prom-desktop-winmsd-system-20261128.png), [winmsd Version](../notebooks/ip35/fuel-prom-desktop-winmsd-version-20261128.png)
- 2026-11-30 (failed on placement): [run](../notebooks/ip35/2026-11-30-fuel-prom-desktop-FAILED.boot.txt), [System Properties](../notebooks/ip35/2026-11-30-fuel-sysdm-failed.png), [desktop](../notebooks/ip35/2026-11-30-fuel-welcome.png)
- 2026-11-26: [logon dialog](../notebooks/ip35/fuel-prom-desktop-logon-dialog-20261126.png), [desktop](../notebooks/ip35/fuel-prom-desktop-desktop-20261126.png), [System Properties](../notebooks/ip35/fuel-prom-desktop-sysdm-20261126.png), [winmsd System](../notebooks/ip35/fuel-prom-desktop-winmsd-system-20261126.png), [winmsd Version](../notebooks/ip35/fuel-prom-desktop-winmsd-version-20261126.png)

Full history: the [IP35 notebook](../notebooks/ip35.md), the [IP35 platform design](../designs/ip35-nt-platform.md) and the [IP35 family design](../designs/ip35-family.md).
