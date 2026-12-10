# newport-gl

`newptgl.dll`: the OpenGL installable client driver of the Indy's Newport graphics (XL8 and XL24). It is `gl-core` with a name:
`GL_HEAD` gives the vendor and renderer strings and the driver version, `lib.rs` gives the DLL a process-heap allocator and the C library functions the compiler calls.
The chain follows the era's structure ([nt-opengl-icd-era](../../docs/research/nt-opengl-icd-era.md)): `opengl32` finds the ICD through `OPENGL_GETINFO` answered by
`newport.dll` and the registry value `OpenGLDrivers\newport = newptgl`; the ICD runs the geometry, lighting, depth and texturing on the CPU and sends the pixels it wrote to `newport.dll` with
`ExtEscape(OPENGL_CMD)` as a span stream (flat rectangles and pixel runs, [gl-core](../../crates/gl-core/README.md)), which the display driver clips to the window, keeps in its mirror and has REX3 draw: block fills and packed host pixels
(to the palette's nearest entries on an 8-bit screen). If the display driver refuses the stream the ICD sends whole frames as pixels and `DrvSwapBuffers` converts and pushes them, as it did first. On an XL24 board in 24-bit RGB the flat rectangles are engine fills too (`COLORI`, [newport](../../crates/newport/README.md)). Shaded spans on REX3 wait for the red colour register's RGB-mode field, which the specification gives ambiguously; 24-bit RGB is never dithered, so dither only matters for an RGB visual of 12 bits or fewer
([graphics design, 5.2](../../docs/designs/graphics.md#52-our-icds)). The extension `glOrigamiHardware(0)` forces the pixel path, for comparing the two.

**Product and chip.** Indy (IP24), Newport graphics under `newport.sys` and `newport.dll`. Only the 8-bit colour-index mode has run, on iris.
**Sources.** As `gl-core`, plus the 2026-11-27 loader probe in the [graphics notebook](../../docs/notebooks/graphics.md).
**Build and test.** `tools/build drivers` runs `build.sh` (target `mipsel-nt-user`, `core` and `alloc`, then LINK32 with a `LIB32 -def` export table), which checks the image: machine
0x166, subsystem 2, imports from `kernel32`, `user32` and `gdi32` only, the fourteen `Drv*` exports. `tools/bootcheck/boot indy-gl-scene` runs it with `glscene.exe`. `newptgl.dll` is the ship image: `glGetOrigamiStats` and `glOrigamiHardware` are not found through `DrvGetProcAddress` (`gl-core`'s `nt-ship`). `newptgl-bench.dll` adds them (`test-hooks`) for `glscene.exe`; `build.sh` fails if the ship image holds either name.
