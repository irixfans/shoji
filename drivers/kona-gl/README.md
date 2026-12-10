# kona-gl

`konagl.dll`: the OpenGL installable client driver of the InfiniteReality (KONA) pipe. `gl-core` is the state machine and the `Drv*` exports (feature `nt-ship`; `test-hooks` adds its stats and hardware extensions),
[`crates/kona-gl`](../../crates/kona-gl) is the geometry back end that makes the pipe's token words, and `src/dll.rs` is the head: `DllEntryPoint` registers a hook that gives each new context the back end, and at a flush or finish the head takes the words, cuts them at command boundaries into
`SUBMIT` escape bodies (`src/submit.rs`, at most 2045 words each) and sends them to `kona.dll` through `ExtEscape`. `CREATE` at context creation returns the context's id; a context the display driver gives no id stays on `gl-core`'s CPU path. The cargo package is `kona-gl-dll`
(the crate of the same directory name is `crates/kona-gl`).

**Not working yet.** The display DLL does not answer `CREATE` or `SUBMIT`: `gdi-core` has no hook for a head's own sub-escapes, so a context gets no id and draws on the CPU path, and a run the display driver refuses is dropped. The entry-point
mask (every function outside `kona_gl::table` raising `GL_INVALID_OPERATION`) needs a hook in `gl-core` too. The window sizes, the second context's pinned memory and the deactivate event's wait are unknown, so
only one context draws. No pixel format is offered by `kona.dll` for this DLL yet, and no guest has run it.

**Build and test.** `tools/build drivers` runs `build.sh` (host tests of the chunker, then target `mipsel-nt-user`, `core` and `alloc`, then LINK32 with a `LIB32 -def` export table), which checks the image: machine 0x166,
subsystem 2, imports from `kernel32`, `user32` and `gdi32` only, the fourteen `Drv*` exports.
