# mgras-gl

`mgrasgl.dll`: the OpenGL installable client driver of the IMPACT (MGRAS) board. It is `gl-core` with a name, as [`crime-gl`](../crime-gl) is: `GL_HEAD` gives the vendor and renderer strings, `lib.rs` a
process-heap allocator and the C library functions the compiler calls. `opengl32` finds it through `OPENGL_GETINFO` answered by [`mgras.dll`](../mgras-dll) and the registry value
`OpenGLDrivers\mgras = mgrasgl`.

**Which path draws.** The design's fallback, and the renderer string says so: the CPU does the geometry, lighting, depth and texturing, and the pixels it writes go to `mgras.dll` with
`ExtEscape(OPENGL_CMD)` as a span stream (flat rectangles and pixel runs). `mgras.dll` clips the stream to the window, keeps it in its mirror and has the board draw it with solid fills: one fill for a
rectangle, one for each run of one colour. Fills are the one drawing the board is known to take with no microcode loaded, so no GL token, no geometry-engine program and no host-interface program is used.
The board's own OpenGL path (GL command tokens, matrix and lighting on the GE11, the rasteriser's triangles) is not wired (see "Board back end" below): it waits on the design's requests I1 (microcode load), I2 (what works with none),
I6 (GL state under one resident context) and I7 (the window mapper), which no reverse-engineering page answers. `glOrigamiHardware(0)` forces the whole-frame pixel path, for comparing the two.

**Product and chip.** IMPACT SI under `mgras.sys` and `mgras.dll`, QEMU's `sgi-mgras` on the Origin 2000 at 1280 x 1024 and 32 bits. No board has been read.
**Sources.** As `gl-core`.
**Build and test.** `tools/build drivers` runs `build.sh` (target `mipsel-nt-user`, `core` and `alloc`, then LINK32 with a `LIB32 -def` export table), which checks the image: machine 0x166, subsystem 2,
imports from `kernel32`, `user32` and `gdi32` only, the fourteen `Drv*` exports. `tools/bootcheck/boot origin2000-impact-gl-scene` runs it with `glscene.exe`.

**Board back end (not wired).** `board` is a `gl_core::Geometry` back end over the IMPACT command stream: `TokenGeometry` takes the application's object-space vertices and the changed
state and writes the words of gr4's `gl-commands.md` (encoded in `mgras::token`) behind a `Handle` the head keeps. The board's geometry engine would transform and light. It is built and
host-tested but no head uses it: the DLL still draws the CPU path above. A head needs three things this lane does not own: a sub-escape in `gdi-core` that hands the words to `mgras.dll`,
which sends them with `Fifo::send_stream`; the host-interface and geometry-engine programs loaded (`mgras::loader`); and a board model that runs them (QEMU's `sgi-mgras` takes only fills and glyphs).
It refuses, never guesses: texturing, an enabled blend and an empty scissor box make `can` false, and `gl-core` draws that frame on the CPU path. Unknown and so not sent: the contents of the five geometry-engine tables
(the caller supplies them, or names `Tables::Omitted`, which may not draw), the `0x9f04` and `0x9e00` visual words, and any per-context save and restore (one context owns the board; taking it
replays its state).
