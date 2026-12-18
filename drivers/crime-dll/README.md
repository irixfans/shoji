# crime-dll

`crime.dll`, the display driver DLL for the O2's CRM graphics, loaded by stock `win32k.sys` in place of `framebuf.dll`
([D-0033](../../docs/decisions/D-0033-own-display-dll-per-head.md), [D-0037](../../docs/decisions/D-0037-graphics-driver-names.md)). It is
[`gdi-core`](../../crates/gdi-core)'s platform over the CRIME head in [`crime::gdi`](../../crates/crime/src/gdi.rs): a cached mirror of the
screen, solid fills and screen copies drawn by the memory transfer engine, or by the rendering engine for copies between different columns (the crime repository's `devices/re/de-2d-drawing.md` sequences), and
everything else written from the mirror to the tiles, by the engine's transfer from the mirror's contiguous memory (8 and 32 bits, reversed byte-order rule) or by the CPU in doublewords (16 bits, pass-through rule). It asks `crime.sys` for the engine window, the tiles, the
mode and the byte-order rule with a private request and counts every store.

Serves the O2 (IP32) at the modes `crime.sys` offers (1280x1024 and smaller, 8, 16 and 32 bits). `build.sh` makes `crime.dll`, the ship build, which answers none of the stats, reset and say escapes (`test-hooks` is off), `crime-bench.dll`, the same with them,
and `crime-punt.dll` (every call written from the mirror, with them), the baseline the accelerated build's store counts are measured against.

**Pointer.** A one-bit pointer goes to GBE's hardware cursor through `crime.sys` (`IOCTL_POINTER_SHAPE` and `IOCTL_POINTER_PLACE`, [the miniport](../crime/README.md)) and GDI is told not to exclude it from drawing; a pointer the cursor cannot show is declined and drawn by GDI into the mirror. `crime-punt.dll` declines every pointer.

**OpenGL.** The DLL carries the kernel half of the ICD chain for [`crimegl.dll`](../crime-gl), the same code as `newport.dll`'s (`gdi-core`): one device pixel format, `OPENGL_GETINFO` (name `crime`) and the `OPENGL_CMD` sub-escapes. A span stream from the ICD is clipped to the window, written to the mirror in the screen's format and drawn by the engine: a flat rectangle as an engine fill, a pixel run as a push from the mirror (the engine's transfer, or stores into the tiles for a short run).

**Run.** `tools/bootcheck/boot o2-gdi-scene-8` (and `-16`, `-32`, `o2-gl-scene`, `o2-desktop`, `o2-net`, `o2-prom-desktop`). Results: the
[graphics notebook](../../docs/notebooks/graphics.md).

**Sources.** The crime repository at the commit [`crime-defs`](../../crates/crime-defs/PIN) pins; the DDK's `winddi.h`.
