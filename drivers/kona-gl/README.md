# kona-gl

`konagl.dll`: the OpenGL installable client driver of the InfiniteReality (KONA) pipe. `gl-core` is the state machine and the `Drv*` exports (feature `nt-ship`; `test-hooks` adds its stats and hardware extensions),
[`crates/kona-gl`](../../crates/kona-gl) is the geometry back end that makes the pipe's token words, and `src/dll.rs` is the head: `DllEntryPoint` registers a hook that gives each new context the back end, and at a flush or finish the head takes the words, cuts them at command boundaries into
`SUBMIT` escape bodies (`src/submit.rs`, at most 2045 words each) and sends them to `kona.dll` through `ExtEscape`. `CREATE` at context creation returns the context's id; a context the display driver gives no id stays on `gl-core`'s CPU path. The cargo package is `kona-gl-dll`
(the crate of the same directory name is `crates/kona-gl`).

**What reaches the pipe.** `kona.dll` answers `CREATE`, `SUBMIT` and `DELETE` (gdi-core's head sub-escape hook, `crates/kona/src/glsub.rs`), so a context gets an id, its words go to the pipe, and deleting the GL context frees the pipe's side
(`Geometry::delete`). `kona-gl` converts the integer forms of `glTexGen` and `glColorTableParameter` and clamps the clear colour to 0 and 1 as the library's sender does. The pipe's request-buffer entry in the Hub is computed
by `crates/kona/src/hub.rs`; the miniport does not write it yet.

**Windows and swaps.** At make-current and before a submit the ICD sends `WINDOW` (client rectangle in screen pixels and the format's double-buffer bit) when the window moved; the display driver paints the window's display ID and
sends its clip with the context's next switch-in, and `SwapBuffers` reaches the board through gdi-core's swap hook (`crates/kona/src/glsub.rs`).

**Not working yet.** The entry-point mask (every function outside `kona_gl::table` raising `GL_INVALID_OPERATION`) is available in `gl-core` but this head does not set it. Unknown, so refused or inferred: the base of the Hub entry's alias and the
meaning of its bit 42, the lanes of words the pipe writes into host memory (K3), overlapped windows (K6) and the first clip of a new context. No guest has run any of it.

**Build and test.** `tools/build drivers` runs `build.sh` (host tests of the chunker, then target `mipsel-nt-user`, `core` and `alloc`, then LINK32 with a `LIB32 -def` export table), which checks the image: machine 0x166,
subsystem 2, imports from `kernel32`, `user32` and `gdi32` only, the fourteen `Drv*` exports.
