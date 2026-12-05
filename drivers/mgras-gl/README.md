# mgras-gl

`mgrasgl.dll`: the OpenGL installable client driver of the IMPACT (MGRAS) board. It is `gl-core` with a name, as [`crime-gl`](../crime-gl) is: `GL_HEAD` gives the vendor and renderer strings, `lib.rs` a
process-heap allocator and the C library functions the compiler calls. `opengl32` finds it through `OPENGL_GETINFO` answered by [`mgras.dll`](../mgras-dll) and the registry value
`OpenGLDrivers\mgras = mgrasgl`.

**Which path draws.** The design's fallback, and the renderer string says so: the CPU does the geometry, lighting, depth and texturing, and the pixels it writes go to `mgras.dll` with
`ExtEscape(OPENGL_CMD)` as a span stream (flat rectangles and pixel runs). `mgras.dll` clips the stream to the window, keeps it in its mirror and has the board draw it with solid fills: one fill for a
rectangle, one for each run of one colour. Fills are the one drawing the board is known to take with no microcode loaded, so no GL token, no geometry-engine program and no host-interface program is used.
The board's own OpenGL path (GL command tokens, matrix and lighting on the GE11, the rasteriser's triangles) is not built: it waits on the design's requests I1 (microcode load), I2 (what works with none),
I6 (GL state under one resident context) and I7 (the window mapper), which no reverse-engineering page answers. `glOrigamiHardware(0)` forces the whole-frame pixel path, for comparing the two.

**Product and chip.** IMPACT SI under `mgras.sys` and `mgras.dll`, QEMU's `sgi-mgras` on the Origin 2000 at 1280 x 1024 and 32 bits. No board has been read.
**Sources.** As `gl-core`.
**Build and test.** `tools/build drivers` runs `build.sh` (target `mipsel-nt-user`, `core` and `alloc`, then LINK32 with a `LIB32 -def` export table), which checks the image: machine 0x166, subsystem 2,
imports from `kernel32`, `user32` and `gdi32` only, the fourteen `Drv*` exports. `tools/bootcheck/boot origin2000-impact-gl-scene` runs it with `glscene.exe`.
