# newport-dll

`newport.dll`, the display driver DLL for the Indy's Newport graphics, loaded by stock `win32k.sys` in place of `framebuf.dll`
([D-0033](../../docs/decisions/D-0033-own-display-dll-per-head.md), [D-0037](../../docs/decisions/D-0037-graphics-driver-names.md)). It is [`gdi-core`](../../crates/gdi-core)'s
platform over the REX3 head in [`newport::gdi`](../../crates/newport/src/gdi.rs): a cached mirror of the screen, with fills, screen copies and solid text drawn by REX3,
the pointer by VC2's hardware cursor, and everything else written from the mirror through the host port, four 8-bit pixels a word (packed host writes; the ragged right edge of a rectangle one pixel a word). It asks the miniport (`newport.sys`) for the register window and the byte lane rule
with a private request and counts every register access.

Serves the Indy (IP24), Newport 8-bit (XL8), 1280 by 1024, 8 bits, the mode the PROM leaves, and on an XL24 board a 32-bit RGB mode (`newport.sys` offers it only when the board reports 24 planes). In that mode the engine draws as the shipped X server does (newport `devices/rex3/colour-and-patterns.md`): `DRAWMODE1` `0x3000f319`, fills `0x326` with the packed colour in `COLORI` (red in bits 7:0), copies `0x327` with `XYMOVE`, glyphs as a transparent stipple `0x9106`, and the same hardware cursor and colour map entries as at 8 bits; a call the head declines is written from the mirror, one `HOSTRW0` word a pixel. The shade registers' red field in RGB mode is still unknown, so nothing shaded is drawn by the engine. Not run on a board or guest. Other depths are not done.

**OpenGL.** The DLL carries the kernel half of the ICD chain for [`newptgl.dll`](../newport-gl): one device pixel format (`DrvDescribePixelFormat`, `DrvSetPixelFormat`, which makes the window's `WNDOBJ`), `OPENGL_GETINFO` (version 2, driver version 1, name `newport`), and `OPENGL_CMD` sub-escapes that size a surface at the window's place and take the ICD's frame in rows; `DrvSwapBuffers` converts the frame into the mirror (nearest palette entry on this 8-bit screen) and pushes it like any touched rectangle. A span stream (`0x42`) from the ICD is drawn by block fills and packed host pixels (`gdi-core`'s `glstream`); shaded and dithered spans and engine lines are not built ([graphics design, 5.2](../../docs/designs/graphics.md#52-our-icds)).

**Bug checks.** The miniport's reset routine (`newport.sys`, called by the HAL before its STOP screen) stops the refresher, hides the VC2 cursor and restores the text palette; `tools/bootcheck/boot indy-stop` raises a bug check after the desktop and checks the screen it leaves.

**Pointer.** `DrvSetPointerShape` and `DrvMovePointer` take a black, white and transparent image up to 32 by 32 into VC2's cursor RAM (glyph at word 0x500, colours
at colour-map entries 0x1CE1 and 0x1CE2 through XMAP9's cursor MSB 0xE7) and place it by writing the hot-spot-corrected position plus 29 and 31. A colour image, one over 32 by 32, one
with a pixel that inverts the screen, an animated one, and the whole pointer in `newport-punt.dll`, are declined, so GDI draws the pointer into the mirror as before. The X origin of 29 is IRIX's on every board; on **board revision 3 it is unknown**
(Linux uses 21 there, IRIX 29), so the driver uses 29 there too: rating *approximation* (it may be 8 pixels off on that board; no run can tell), from the newport repository's `devices/vc2/README.md` at `8c9cb56`. The board revision, read from colour map 0, is reported as `board_rev` in
the driver's counters (`gdiscene.exe` prints it), with `planes` (8 or 24 where the register says, 0 where it does not: boards of revision 0 and 1, which includes iris's); the DLL has no console of its own to note it on at start-up. The lane rule for the cursor's display-bus words is the one the mode set found, under the same unknown for a little-endian CPU as every other display-bus write.

`tools/build drivers` (or `build.sh` in the toolchain image) makes `newport.dll`, the ship build (the stats, reset and say escapes are not answered), `newport-bench.dll`, the same with them (`test-hooks`), and `newport-punt.dll`, the same code with every call written from the mirror and the escapes on: the
baseline the accelerated build's counts are measured against. The image check allows only the `win32k.sys` calls the platform makes.

**Run.** `tools/bootcheck/boot indy-gdi-scene` and `indy-gl-scene` (and `indy-desktop`, `indy-restart`, which use the DLL too). Results and the counts: [graphics notebook](../../docs/notebooks/graphics.md), 2026-11-27.

**Sources.** REX3 specification 3.1 and 3.13 (as `crates/newport` cites); the newport repository's `devices/vc2/README.md` at `8bf7916` (review fix `8c9cb56`) for the cursor and `devices/rex3/host-pixels.md` at `75801c2` (review fix `e800ace`) for packed host pixels; the byte lanes are the newport repository's `devices/rex3/byte-lanes.md` at `fb008fe` (unknown for a little-endian
CPU; the miniport finds the rule at mode set); the DDK's `winddi.h`.
