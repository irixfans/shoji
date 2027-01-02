# mgras-gl

`mgrasgl.dll`: the OpenGL installable client driver of the IMPACT (MGRAS) board. It is `gl-core` with a name, as [`crime-gl`](../crime-gl) is: `GL_HEAD` gives the vendor and renderer strings, `lib.rs` a
process-heap allocator and the C library functions the compiler calls. `opengl32` finds it through `OPENGL_GETINFO` answered by [`mgras.dll`](../mgras-dll) and the registry value
`OpenGLDrivers\mgras = mgrasgl`.

**Which path draws.** The design's fallback: the CPU does the geometry, lighting, depth and texturing, and the pixels it writes go to `mgras.dll` with
`ExtEscape(OPENGL_CMD)` as a span stream (flat rectangles and pixel runs). `mgras.dll` clips the stream to the window, keeps it in its mirror and has the board draw it with solid fills: one fill for a
rectangle, one for each run of one colour. Fills are the one drawing the board is known to take with no microcode loaded, so with no microcode loaded no GL token is sent. With the user's microcode loaded the board also hears the GL token stream (see "Board back end" below), but the CPU path still produces the screen: the board's
frame output and swap wait on the design's requests I2 (what works with none), I6 (GL state under one resident context) and I7 (the window mapper), which no reverse-engineering page answers. `glShojiHardware(0)` forces the whole-frame pixel path, for comparing the two.

**Product and chip.** IMPACT SI under `mgras.sys` and `mgras.dll`, QEMU's `sgi-mgras` on the Origin 2000 and iris's Solid IMPACT on the Indigo2, at 1280 x 1024 and 32 bits. No board has been read.
**Sources.** As `gl-core`.
**Build and test.** `tools/build drivers` runs `build.sh` (target `mipsel-nt-user`, `core` and `alloc`, then LINK32 with a `LIB32 -def` export table), which checks the image: machine 0x166, subsystem 2,
imports from `kernel32`, `user32` and `gdi32` only, the fourteen `Drv*` exports. `tools/bootcheck/boot origin2000-impact-gl-scene` (or `indigo2-impact-gl-scene`) runs it with `glscene.exe`.

**Board back end (sends, does not draw).** `board` is a `gl_core::Geometry` back end over the IMPACT command stream: `TokenGeometry` takes the application's object-space vertices and the changed
state and writes the words of gr4's `gl-commands.md` (encoded in `mgras::token`) behind a `Handle` the head keeps. When the display driver reports the host-interface microcode running and the library's table held
(`HEAD_INFO` words, answered by `mgras.dll` from the miniport's `IOCTL_UCODE_STATE`), `src/dll.rs` attaches it with `CpuPath::Also`: each context also collects its words, `src/tables.rs` builds the five
table loads of the listing's destinations (the exp tables, and the three blocks from the table file the install step copied), and `src/submit.rs` cuts the stream at command boundaries into `TOKENS` escape bodies
(at most 1024 words each) that `mgras.dll` sends with `Fifo::send_stream`. The CPU path still draws every frame, because the swap, the buffer-select write and the board's frame output are unknown, so the screen does not depend on the stream.
Without microcode, or without the table file, no context attaches and the DLL is the fill path above. Nothing here has run on a guest.
It refuses, never guesses: texturing and an empty scissor box make `can` false, and `gl-core` draws that frame on the CPU path. Unknown and so not sent: the `0x9f04` and `0x9e00` visual words, the idle wait after `glFinish`,
and any per-context save and restore (one context owns the board; taking it replays its state).
