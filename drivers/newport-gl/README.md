# newport-gl

`newptgl.dll`: the OpenGL installable client driver of the Indy's Newport graphics (XL8 and XL24; REX3 hardware drawing is a later step). It is `gl-core` with a name:
`GL_HEAD` gives the vendor and renderer strings and the driver version, `lib.rs` gives the DLL a process-heap allocator and the C library functions the compiler calls.
The chain follows the era's structure ([nt-opengl-icd-era](../../docs/research/nt-opengl-icd-era.md)): `opengl32` finds the ICD through `OPENGL_GETINFO` answered by
`newport.dll` and the registry value `OpenGLDrivers\newport = newptgl`; the ICD draws each frame with the CPU rasteriser and sends it to `newport.dll` with
`ExtEscape(OPENGL_CMD)`; `DrvSwapBuffers` in `newport.dll` converts it into the mirror (to the palette's nearest entries on an 8-bit screen) and pushes it.

**Product and chip.** Indy (IP24), Newport graphics under `newport.sys` and `newport.dll`. Only the 8-bit colour-index mode has run, on iris.
**Sources.** As `gl-core`, plus the 2026-11-27 loader probe in the [graphics notebook](../../docs/notebooks/graphics.md).
**Build and test.** `tools/build drivers` runs `build.sh` (target `mipsel-nt-user`, `core` and `alloc`, then LINK32 with a `LIB32 -def` export table), which checks the image: machine
0x166, subsystem 2, imports from `kernel32`, `user32` and `gdi32` only, the fourteen `Drv*` exports. `tools/bootcheck/boot indy-gl-scene` runs it with `glscene.exe`.
