# crime-gl

`crimegl.dll`: the OpenGL installable client driver of the O2's CRM graphics. It is `gl-core` with a name, as [`newport-gl`](../newport-gl) is for the Indy: `GL_HEAD` gives the vendor and renderer strings and the
driver version, `lib.rs` gives the DLL a process-heap allocator and the C library functions the compiler calls. `opengl32` finds the ICD through `OPENGL_GETINFO` answered by `crime.dll` and the registry value
`OpenGLDrivers\crime = crimegl`. The ICD runs the geometry, lighting, depth and texturing on the CPU and sends the pixels it wrote to `crime.dll` with `ExtEscape(OPENGL_CMD)` as a span stream (flat rectangles and
pixel runs, [gl-core](../../crates/gl-core/README.md)), which the display driver clips to the window, keeps in its mirror and has the rendering engine draw: engine fills for the rectangles, pushes from the mirror for the runs.
If the display driver refuses the stream the ICD sends whole frames as pixels and `DrvSwapBuffers` converts and pushes them. `glOrigamiHardware(0)` forces the pixel path, for comparing the two. Untextured, depth-tested triangles go to the engine by default (`glOrigamiHardware(1)` sends spans instead): `crime.dll` copies the tiles under each engine frame's triangles back into its GDI mirror ([graphics design, 4.2.1](../../docs/designs/graphics.md#421-crm-opengl-on-the-rendering-engine)). Textures are not used ([5.2](../../docs/designs/graphics.md#52-our-icds)).

**Product and chip.** O2 (IP32), CRIME rendering engine under `crime.sys` and `crime.dll`. Run on QEMU's O2 at 1280 x 1024 and 32 bits.
**Sources.** As `gl-core`.
**Build and test.** `tools/build drivers` runs `build.sh` (target `mipsel-nt-user`, `core` and `alloc`, then LINK32 with a `LIB32 -def` export table), which checks the image: machine 0x166, subsystem 2, imports from
`kernel32`, `user32` and `gdi32` only, the fourteen `Drv*` exports. `tools/bootcheck/boot o2-gl-scene` runs it with `glscene.exe`. `crimegl.dll` is the ship image: `glGetOrigamiStats` and `glOrigamiHardware` are not found through `DrvGetProcAddress` (`gl-core`'s `nt-ship`). `crimegl-bench.dll` adds them (`test-hooks`) for `glscene.exe`; `build.sh` fails if the ship image holds either name.
