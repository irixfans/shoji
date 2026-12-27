# odsy-gl

`odsygl.dll`: the OpenGL installable client driver of the VPro (Odyssey) board. It is `gl-core` with a name, as [`crime-gl`](../crime-gl) is: `GL_HEAD`
gives the vendor and renderer strings, `lib.rs` a process-heap allocator and the C library functions the compiler calls. `opengl32` finds it through
`OPENGL_GETINFO` answered by [`odsy.dll`](../odsy-dll) and the registry value `OpenGLDrivers\odsy = odsygl`. The CPU runs the whole pipeline and sends the pixels it wrote to
`odsy.dll` with `ExtEscape(OPENGL_CMD)` as a span stream: flat rectangles become quad fills and pixel runs are pushed from the mirror. If the display DLL refuses the stream the ICD sends whole frames as pixels.

**Board triangles.** After `glShojiHardware(2)`, a frame of untextured, unblended triangles goes as engine ops, and `odsy.dll` draws each with the board's primitive
begin (type 4), a colour and a float position per vertex, and primitive end, on the state the console driver left. `odsy.dll` offers this only when the board's microcode-ready word reads
`0x003d0046` ([`odsy::gdi`](../../crates/odsy/src/gdi.rs)). Depth is tested and cleared in the depth bytes of each framebuffer pixel
(odsy `ffccaa18c375`, `devices/buzz/measured.md` section 8, inferred), with z scaled to the clear's far value (`devices/buzz/raster.md`,
"The depth clear"; that a vertex z is in the same units is inferred and no board has run it). The depth and stencil split of those four bytes is unknown, and stencil is not used.

**Not built.** The board's own geometry (transform, lighting, texture): `gl-core`'s geometry back end is on `main`, but the layout of the transform tables the board takes is unknown in the odsy
repository, and so is the field meaning of the raster state blocks a GL context sets. The board's own pixel formats (single-buffered, no depth, 10/10/10/2), textures and a context switch are not built.

**Not run.** No bench has booted this DLL on a board or on QEMU's model. `build.sh` (target `mipsel-nt-user`) is the one `crime-gl` uses with the names changed.

**Sources.** As `gl-core`; the words are odsy `devices/buzz/state-sequences.md` ("Points, lines, triangles") and `words.md` (the position and colour slots).
