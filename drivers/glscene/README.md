# glscene

`glscene.exe`: a Win32 test program for the OpenGL chain. It registers the ICD (`OpenGLDrivers\newport = newptgl`, as the display applet's INF would; the offline hive cannot
grow), makes a 256 by 192 popup window at (100, 100), picks the first device pixel format, makes a context current, draws `gl_core::scene` through `opengl32`, finishes, swaps,
reads the frame back with `glReadPixels` and prints on the debug port (`ESC_SAY`): the format count, the context state, `GL_RENDERER`, the hash of the read-back frame, and the
counters of the ICD (`glGetOrigamiStats`, an extension of ours found through `wglGetProcAddress`) and of the display driver. A white bar above the taskbar tells the host the
frame is on the screen. The check is `indy-gl-scene`.

`gl-core` is its only dependency, for the scene and the hash, so the same scene code runs in the host tests.
**Build.** `tools/build drivers` runs `build.sh` (hard-float, imports `kernel32`, `user32`, `gdi32`, `advapi32`, `opengl32`).
