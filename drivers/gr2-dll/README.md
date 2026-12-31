# gr2-dll

`gr2.dll`, the display driver DLL for the Express (GR2) graphics, loaded by stock `win32k.sys` in place of `framebuf.dll`
([D-0033](../../docs/decisions/D-0033-own-display-dll-per-head.md)). It is [`gdi-core`](../../crates/gdi-core)'s platform over the 2D head in
[`gr2::gdi`](../../crates/gr2/src/gdi.rs): a cached mirror of the screen, solid fills as the console `COLOR` and `RECTI2D` tokens, and every other call
pushed from the mirror as runs of one colour. It asks the miniport for the board window and the byte-lane rule with a private request (`IOCTL_REGS`),
then attaches to the board without writing to it.

**The miniport** is [`gr2.sys`](../gr2), which answers `IOCTL_REGS` from the window and lane rule its own probe found.

**Not run.** No NT bench boots a GR2 board (iris's `xz` and `extreme` are in bring-up), so no check runs this DLL. The host test in
[`crates/gr2`](../../crates/gr2/src/tests.rs) drives the head through `gdi-core`'s `Driver` path against a recording board model.

**OpenGL.** `GL` is on with `glesc::CPU_ONLY`, the one pixel format, for [`gr2gl.dll`](../gr2-gl). The `TOKENS` sub-escape replays a recorded store
stream onto the full microcode ([`gr2::stream`](../../crates/gr2/src/stream.rs)) and refuses on the console microcode (host test only).
`tools/build drivers` (or `build.sh` in the toolchain image) makes `gr2.dll`, the ship build (it answers no test escape), and `gr2-bench.dll`, the same with the stats, reset and say escapes (`test-hooks`), and checks that they import only the engine calls the platform makes.
