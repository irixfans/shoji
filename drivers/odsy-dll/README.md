# odsy-dll

`odsy.dll`, the display driver DLL for the VPro (Odyssey) board, loaded by stock `win32k.sys` in place of `framebuf.dll`
([D-0033](../../docs/decisions/D-0033-own-display-dll-per-head.md), [D-0037](../../docs/decisions/D-0037-graphics-driver-names.md)). It is
[`gdi-core`](../../crates/gdi-core)'s platform over the VPro head in [`odsy::gdi`](../../crates/odsy/src/gdi.rs): a cached mirror of the
screen, solid fills drawn as quads, screen-to-screen copies of blocks that do not overlap drawn by the board's copy command, and everything else (overlapping copies, glyphs, the pointer) written from the mirror as PIO pixel cells, at most
12 pixels wide. It asks `odsy.sys` for the register window and the byte-lane rule with a private request.

Serves the Octane2 at 1280 x 1024, 32 bits. It carries the OpenGL side (`OPENGL_GETINFO` answering `odsy`, the one CPU pixel format and the span stream) for [`odsygl.dll`](../odsy-gl); it offers board triangles only when the microcode-ready word reads. `build.sh` makes `odsy.dll` and checks its imports, `odsy-punt.dll` (every call written from the mirror) and `odsy-cut.dll` (feature `cut-check`), which also answers `ESC_CUT`: it stores a colour command's header with no operands, leaving the board holding half a command, for `octane2-vpro-stop-cut` and `fuel-vpro-stop-cut`. The shipping `odsy.dll` ignores that escape.

**Run.** `tools/bootcheck/boot octane2-vpro-desktop`. Results: the [graphics notebook](../../docs/notebooks/graphics.md).

**Sources.** The odsy reverse-engineering repository at the commit [`odsy-defs`](../../crates/odsy-defs/PIN) pins, the public OpenBSD console
driver for the fill and pixel-cell word streams, and the DDK's `winddi.h`.
