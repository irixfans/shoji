# glscene

`glscene.exe`: a Win32 test program for the OpenGL chain. It registers the ICD (`OpenGLDrivers\newport = newptgl`, `crime = crimegl` and `mgras = mgrasgl`, as the display applet's INF would; the offline hive cannot
grow; the value that names the running display driver is the one `opengl32` uses), makes a 256 by 192 popup window at (100, 100), picks the first device pixel format, makes a context current, draws `gl_core::scene` through `opengl32` four times on the one window (the ICD sending the whole frame as pixels, then as a span stream the display driver draws with REX3, and the pair again; `glOrigamiHardware` switches), finishes, swaps,
reads the frame back with `glReadPixels` and prints on the debug port (`ESC_SAY`): the format count, the context state, `GL_RENDERER`, the hash of the read-back frame, each pass's register stores (`gl frames`) and its time in microseconds of the Count register, whole and for `glFinish` plus `SwapBuffers` (`gl time`), and the
counters of the ICD (`glGetOrigamiStats`, an extension of ours found through `wglGetProcAddress`) and of the display driver. A white bar above the taskbar tells the host the
frame is on the screen. The checks are `indy-gl-scene` and `o2-gl-scene`.

`gl-core` is its only dependency, for the scene and the hash, so the same scene code runs in the host tests.
**Build.** `tools/build drivers` runs `build.sh` (hard-float, imports `kernel32`, `user32`, `gdi32`, `advapi32`, `opengl32`).
