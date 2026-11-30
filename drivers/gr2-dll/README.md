# gr2-dll

`gr2.dll`, the display driver DLL for the Express (GR2) graphics, loaded by stock `win32k.sys` in place of `framebuf.dll`
([D-0033](../../docs/decisions/D-0033-own-display-dll-per-head.md)). It is [`gdi-core`](../../crates/gdi-core)'s platform over the 2D head in
[`gr2::gdi`](../../crates/gr2/src/gdi.rs): a cached mirror of the screen, solid fills as the console `COLOR` and `RECTI2D` tokens, and every other call
pushed from the mirror as runs of one colour. It asks the miniport for the board window and the byte-lane rule with a private request (`IOCTL_REGS`),
then probes the board itself. A board of revision 4 or later is refused.

**Not built: `gr2.sys`.** The miniport waits on the port-core crate and the microcode hand-over, so the reply struct and the request code live here
for now and move into `gr2::gdi` with the miniport. The request code is the one the other heads use, unchecked against any miniport.

**Not run.** No NT bench boots a GR2 board (iris's `xz` and `extreme` are in bring-up), so no check runs this DLL. The host test in
[`crates/gr2`](../../crates/gr2/src/tests.rs) drives the head through `gdi-core`'s `Driver` path against a recording board model.

**OpenGL.** `GL` is on with `glesc::CPU_ONLY`, the one pixel format, for [`gr2gl.dll`](../gr2-gl).
`tools/build drivers` (or `build.sh` in the toolchain image) makes `gr2.dll` and checks that it imports only the engine calls the platform makes.
