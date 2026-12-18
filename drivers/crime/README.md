# crime

`crime.sys`, the VideoPort miniport of the O2's CRM graphics (CRIME's rendering engine and GBE), under stock `videoprt.sys` with our
display driver [`crime.dll`](../crime-dll/README.md) ([D-0037](../../docs/decisions/D-0037-graphics-driver-names.md); it was `gbe.sys`).
The display driver draws into the tiles itself; the shadow frame and refresher that `framebuf.dll` needed are back, for a client that asks (below).

Serves the O2 (IP32), GBE reached at `0x16000000`, CRIME at `0x14000000` and its rendering engine at `0x15000000`.

**Modes.** 640x480, 800x600, 1024x768 and 1280x1024 at 60 Hz, each at 8, 16 and 32 bits (twelve), set by the miniport from the timing in
[`gbe::mode`](../../crates/gbe/src/mode.rs) and not from the PROM's mode. The timing and PLL scalars are the 6.5.30 video format files'
numbers as the crime repository's `devices/gbe/gbe.md` gives them (established); the files themselves are not read at run time here. The
mode set allocates one contiguous pool at start-up (a tile of tile list and the tiles of the largest mode, 5.1 MiB), writes it back from the
CPU's cache once, and reaches it uncached. Per mode it writes the tile list and the engine's tile table and programs GBE in the PROM's order
with the pixel clock stopped first. The window type is I8, ARGB5 or RGB8 by depth. The 16-bit mode is 5-5-5; the 32-bit mode's masks put
red, green and blue at increasing addresses, as the display reads them, so a mirror in memory needs no per-pixel conversion.

**Byte order.** The miniport reads the CRIME ID once (`crime::rule::init_at`) and every GBE register, tile-list word and engine register
follows that rule; it fails to load when the ID matches neither. It hands the display driver the rule with the engine window and the tiles. That is its only read at start-up. The full byte-rule probe (`crime::probe`: the ID, the engine status word, GBE's device ID) is a bench aid: only `crime-bench.sys` (the `test-hooks` feature) answers `IOCTL_PROBE`, which the bench display driver's stats escape (`ESC_STATS`) sends. The ship `crime.sys` carries neither the request nor the probe code, and the ship `crime.dll` answers no stats escape. The reads are the contract ones.

**The shadow, for clients that draw into memory.** `crime.dll` never asks for a frame buffer, but NT Setup's text mode and GUI mode and the CD's `framebuf.dll`
(which Setup installs beside this miniport) do (`IOCTL_VIDEO_MAP_VIDEO_MEMORY`); answering "not implemented" stops Setup with status `(0x5, 0xc0000002)`.
When the loader's display block has a shadow (the memory it kept out of NT's), the miniport claims it, and the request maps it into the caller and arms a 33 ms timer whose DPC
scans 16 bands (16 scan lines each) and pushes up to four changed bands into the tiles in doublewords, in the byte-order rule's lanes (`crime::refresh`). The timer starts
only on that request, so a desktop under `crime.dll` is never overdrawn from the shadow. The shadow serves 8-bit modes whose frame fits the firmware's (1024x768 at most); the
request is refused in the others. A mode set zeroes the shadow unless the caller says not to, and marks every band for a push. The pass-through rule's lanes are checked on the host only.

**Private requests** (`crime::gdi`): `IOCTL_REGS` returns the engine window, the tile pool, the mode and the rule. In the bench build `IOCTL_PROBE` returns the diagnostic probe's five words and `IOCTL_SAY` prints a line on
the HAL's console, the only channel `gdiscene.exe` has out of the guest. `HwResetHw` sets the firmware's mode back (from the display block the
loader leaves) so the HAL's text draws where the display scans (`o2-stop` passed 2026-12-04: the blue text screen replaces the desktop).

**The pointer.** The display driver shows GDI's one-bit pointers in GBE's hardware cursor through two private requests, `IOCTL_POINTER_SHAPE` (a glyph and a position) and `IOCTL_POINTER_PLACE` (a position, or hidden). The miniport owns the registers: it writes the glyph and the two colours (black, white) with the cursor off, places the glyph at the pointer less its hot spot as the IRIX kernel's `crimePositionCursor` packs it (x in bits 11:0, y in 27:16; established), and moves it with the kernel's retrace order (off, position, on). A mode set clears the cursor and the miniport puts it back from what it kept; `HwResetHw` leaves it off for the HAL's STOP text. A pixel that inverts the screen, a colour or animated pointer, or a glyph corner above or left of the origin has no cursor form: the pointer is hidden in the last case (the register's width and sign are unknown, crime `devices/gbe/gbe.md` "Cursor glyph and crosshair") and the display driver declines the others, so the engine draws them. The glyph's pixel placement on the screen is the IRIX presets' (`CRS_START_XY`, written with the mode); the specification's own (31, 31) offset is not applied, as no shipped software or public driver applies it with those presets. The video port's own pointer requests are not answered.

**Install.** `oemsetup.inf` is the Display applet's INF (Display Type, Change, Have Disk): it copies `crime.sys`, `crime.dll` and the ICD `crimegl.dll`, makes the `crime` service (system start, group Video), writes `InstalledDisplayDrivers = crime` with `VgaCompatible = 0` and registers `OpenGLDrivers\crime = crimegl`. No Microsoft file is named. The layout is the one the NT 4.0 DDK's `videoinf.exe` writes; whether the applet reads the ICD sections without the install section naming them is unverified on a guest. `test_oemsetup.py` (`python3 -m unittest` here) checks this INF and Newport's against the sources.

**Not done:** the 1600x1024 flat panel, reading the
user's format files, and the shadow at 16 and 32 bits or above 1024x768.

Build and check the image (kits unpacked in `$W/kits`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/crime/build.sh
```

Run: `tools/bootcheck/boot o2-desktop`, `o2-gdi-scene-8`, `-16` and `-32` for the scene, and `o2-setup` for the shadow.

Sources: the crime repository (`devices/gbe/gbe.md`, `devices/re/de-2d-drawing.md`, `devices/re/memory.md`) at the commit `crime-defs` pins;
SGI's PROM bring-up as `devarc/src/gbe.rs` reproduces it. The QEMU model is the test bench, not a source.
