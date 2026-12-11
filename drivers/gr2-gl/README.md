# gr2-gl

`gr2gl.dll`: the OpenGL installable client driver of the Express (GR2) graphics. It is `gl-core` with a name, as [`newport-gl`](../newport-gl) is:
`GL_HEAD` gives the vendor and renderer strings, `lib.rs` a process-heap allocator and the C library functions the compiler calls.
`opengl32` finds it through `OPENGL_GETINFO` answered by [`gr2.dll`](../gr2-dll) and the registry value `OpenGLDrivers\gr2 = gr2gl`. The ICD runs the whole
pipeline on the CPU and ships the frame to `gr2.dll` with `ExtEscape(OPENGL_CMD)`; `DrvSwapBuffers` converts it into the mirror and pushes it as FIFO runs.
`gr2gl.dll` is the ship image: `glGetOrigamiStats` and `glOrigamiHardware` are not found through `DrvGetProcAddress` (`gl-core`'s `nt-ship`). `gr2gl-bench.dll` adds them (`test-hooks`); `build.sh` fails if the ship image holds either name.
The board's own pixel formats and any drawing by the board are not built.

**Not run.** No NT bench boots a GR2 board, so this DLL has not loaded anywhere. `build.sh` (target `mipsel-nt-user`) is the one newport-gl uses with the names changed.
