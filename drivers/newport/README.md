# newport

`newport.sys`, a VideoPort miniport for the Indy's Newport graphics, run under stock
`videoprt.sys` with our display driver [`newport.dll`](../newport-dll) over it. The mode and
palette logic is in [`crates/newport`](../../crates/newport) (`rex3`, `vc2`, `xmap9`, `cmap`, `config`) and runs on
the host; this crate is the NT glue: the entry points the video port calls, the register mapping and the private requests.

Build and check the image (kits unpacked in `$W/kits` by
`tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/newport/build.sh
```

It ends with `tools/toolchain/check-videoport.py`: machine `0x166`, native subsystem, relocations,
no `.bss`, imports from `videoprt.sys` and `hal.dll` (`HalDisplayString`) only and only from a
fixed list of names, and no doubleword store in the code.

## Design

Newport has no host-addressable pixels, so the display driver draws through REX3 itself and the
miniport does not touch pixels. It reports the boot mode (1280x1024, 8 bits, palette-driven) and, when the board reports 24 planes (`newport::board`, read once at `HwInitialize`: colour map revision and XMAP9 configuration agree), a second, 1280x1024 at 32 bits a pixel with masks `0x0000FF`, `0x00FF00`, `0xFF0000` (REX3's host pixel, red low). The boot mode stays first, so GDI's default and Setup's text mode are unchanged. It sets the chosen mode: it
first finds which byte lanes REX3 reads from a word store (an XMAP9 read-back, as the newport repository's `devices/rex3/byte-lanes.md` describes;
it refuses the mode when the read-back settles nothing rather than guess), then turns on the VC2 display, timing, display-ID and cursor
functions (the timing tables stay the firmware's), clips off, and sets all 32 XMAP9 mode entries to colour index, 8 bits, gamma bypassed. The colour map
takes `IOCTL_VIDEO_SET_COLOR_REGISTERS` at 8 bits per channel. The standard requests `win32k.sys` sends are answered (number of modes, available and
current mode, set mode, reset, colour registers, pointer capabilities: none, so the engine draws the cursor into the mirror). One private request
(`newport::gdi`) is always answered: `IOCTL_REGS` returns the register window's kernel address and the lane rule. `newport-bench.sys` (`test-hooks`) also answers `IOCTL_SAY`,
which puts a line of text on the HAL's console (the HAL takes the screen to print it), the one way a test program's counts leave the guest; `newport.sys` does not.

`HwResetHw` is the HAL's hand-over for a bug check: it stops the refresher and reloads the 16 console colours, taking no lock.

**The shadow, for clients that draw into memory.** `newport.dll` never asks for a frame buffer, but NT Setup's text mode and the stock `framebuf.dll` do
(`IOCTL_VIDEO_MAP_VIDEO_MEMORY`); answering it with "not implemented" stops Setup with status `(0x5, 0xc0000002)`. The miniport then maps the memory
the firmware reserved for a shadow of the screen and arms a 33 ms timer whose DPC scans eight bands (16 scan lines each) and pushes up to two changed bands through
REX3, a pixel a word (`newport::refresh`). The timer starts only on that request, so a desktop under `newport.dll` is never overdrawn from the shadow. A config block
with no shadow of a frame leaves the request refused, as before, and so does any RGB mode: the shadow is an 8-bit frame, so the refresher is never armed there and `IOCTL_VIDEO_SET_COLOR_REGISTERS` is refused (an RGB mode has no palette). `IOCTL_REGS` also returns the mode's bits per pixel, which `newport.dll` uses to pick its depth.

## Install

`oemsetup.inf` is the Display applet's INF (Display Type, Change, Have Disk): it copies `newport.sys`, `newport.dll` and the ICD `newptgl.dll`, makes the `newport` service (system start, group Video), writes `InstalledDisplayDrivers = newport` with `VgaCompatible = 0` and registers `OpenGLDrivers\newport = newptgl`. No Microsoft file is named. The layout is the one the NT 4.0 DDK's `videoinf.exe` writes; whether the applet reads the ICD sections without the install section naming them is unverified on a guest. The checks are in [`drivers/crime/test_oemsetup.py`](../crime/test_oemsetup.py).

## What it reads

The display controller node's configuration data, through
`VideoPortGetDeviceData(VpControllerData)`: the registry's full resource
descriptor, with a device-specific block of little-endian words: version 1, REX3
base, width, height, bits per pixel, bitplanes, XMAP9 mode in use, shadow base,
shadow size. The miniport refuses to start (`ERROR_DEV_NOT_EXIST`) unless the
mode is 1280x1024x8; a shadow that holds a frame is optional (see above).

## Run under NT

On iris's Indy (the Windy HAL, the NT ARC stage) it is the display service NT starts: the install's `jazzg364.sys` is replaced by it (`DISPLAY_SYS=` in
`ip27/guest/bigdisk.sh`; a new service key grows the SYSTEM hive and osloader calls it corrupt), and `newport.dll` takes `framebuf.dll`'s place (`DISPLAY_DLL=`).
The "Begin Logon" screen, the logon dialog and the desktop at 1280x1024, 256 colours, appear on the Newport screen
([notebook](../../docs/notebooks/graphics.md#2026-11-27-the-indy)). The display controller node sits under the multifunction adapter ("IP22-Internal Bus"), where
`IoQueryDeviceDescription` looks; the HAL's page-flush window must not sit at the index Wired names (see the Indy notebook).

Unverified:

- Which bytes of DCBDATA0 and HOSTRW0 REX3 takes from a word store on a little-endian CPU: iris models the fixed-lane rule and the probe finds it there; no hardware has answered.
- The by-value 64-bit arguments (`PHYSICAL_ADDRESS` to `VideoPortGetDeviceBase`) worked on this run, which does not say they are laid out as the shipped drivers' are.
- The 24-bit mode has not been run on any board or guest. iris's Indy reports a board revision without a depth bit, so it offers the boot mode only. The 24-bit setup follows the newport repository's pages (XMAP9 table 3f, NetBSD's ramp 2 identity load); see `crates/newport` for what is unknown there.
- The XMAP9 mode-write strobe is stretched for the slowest pixel clock, and the XMAP9 configuration register (8 or 24-bit system) is left as the firmware set it.
