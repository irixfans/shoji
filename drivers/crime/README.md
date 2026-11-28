# crime

`crime.sys`, the VideoPort miniport of the O2's CRM graphics (CRIME's rendering engine and GBE), under stock `videoprt.sys` with our
display driver [`crime.dll`](../crime-dll/README.md) ([D-0037](../../docs/decisions/D-0037-graphics-driver-names.md); it was `gbe.sys`).
It replaces the shadow frame and the 33 ms refresher that `framebuf.dll` needed: the display driver draws into the tiles itself.

Serves the O2 (IP32), GBE reached at `0x16000000`, CRIME at `0x14000000` and its rendering engine at `0x15000000`.

**Modes.** 640x480, 800x600, 1024x768 and 1280x1024 at 60 Hz, each at 8, 16 and 32 bits (twelve), set by the miniport from the timing in
[`gbe::mode`](../../crates/gbe/src/mode.rs) and not from the PROM's mode. The timing and PLL scalars are the 6.5.30 video format files'
numbers as the crime repository's `devices/gbe/gbe.md` gives them (established); the files themselves are not read at run time here. The
mode set allocates one contiguous pool at start-up (a tile of tile list and the tiles of the largest mode, 5.1 MiB), writes it back from the
CPU's cache once, and reaches it uncached. Per mode it writes the tile list and the engine's tile table and programs GBE in the PROM's order
with the pixel clock stopped first. The window type is I8, ARGB5 or RGB8 by depth. The 16-bit mode is 5-5-5; the 32-bit mode's masks put
red, green and blue at increasing addresses, as the display reads them, so a mirror in memory needs no per-pixel conversion.

**Byte order.** The miniport reads the CRIME ID once (`crime::rule::init_at`) and every GBE register, tile-list word and engine register
follows that rule; it fails to load when the ID matches neither. It hands the display driver the rule with the engine window and the tiles.

**Private requests** (`crime::gdi`): `IOCTL_REGS` returns the engine window, the tile pool, the mode and the rule; `IOCTL_SAY` prints a line on
the HAL's console, the only channel `gdiscene.exe` has out of the guest. `HwResetHw` sets the firmware's mode back (from the display block the
loader leaves) so the HAL's text draws where the display scans.

**Not done:** the hardware cursor (GBE's cursor registers are documented; the engine draws the pointer), the 1600x1024 flat panel, reading the
user's format files, the STOP screen over a running desktop (checked only by hand), and the Setup route: `o2-setup` installs the CD's
`framebuf.dll`, which needs the shadow this miniport no longer has.

Build and check the image (kits unpacked in `$W/kits`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/crime/build.sh
```

Run: `STAGE=ntarc tools/bootcheck/boot o2-desktop`, and `o2-gdi-scene-8`, `-16` and `-32` for the scene.

Sources: the crime repository (`devices/gbe/gbe.md`, `devices/re/de-2d-drawing.md`, `devices/re/memory.md`) at the commit `crime-defs` pins;
SGI's PROM bring-up as `ntarc/src/gbe.rs` reproduces it. The QEMU model is the test bench, not a source.
