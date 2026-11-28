# gdi-core

The platform every display driver DLL of ours shares ([graphics design, 3](../../docs/designs/graphics.md#3-the-display-driver)). GDI draws into a cached copy
of the screen, the **mirror**; each hooked call (`DrvBitBlt`, `DrvCopyBits`, `DrvTextOut`, `DrvStrokePath`, `DrvFillPath`, `DrvPaint`) runs the matching `Eng*`
call on the mirror and then puts its result on the screen. A head implements `Chip`: `push` (write the mirror's pixels of a rectangle to the screen, always
possible) and the optional `fill`, `copy` and `glyphs`. `Platform` asks the chip first and pushes the touched rectangle when the chip declines, which makes a head
with no acceleration correct from the start. `Dirty` merges the rectangles of one call into a few pushes. `Counted` counts a register window's stores and loads, the
number a speed claim needs.

The `nt` feature adds the win32k.sys side: the `Drv*` entry points, the mode and palette handling through the miniport's video requests, the engine bitmap behind a
device-managed surface, the private escapes (`ESC_STATS`, `ESC_RESET`, `ESC_SAY`), and for a head that sets `Driver::GL` the OpenGL side (`glesc`): one device pixel format (`DrvDescribePixelFormat`, `DrvSetPixelFormat`), `OPENGL_GETINFO`, `OPENGL_CMD` sub-escapes that size the window's surface and carry an ICD's rows into it, and `DrvSwapBuffers`, which converts the surface into the mirror (palette nearest entry or bit masks) and pushes it like any touched rectangle. A DLL implements `nt::Driver` for its head and names it in `gdi_driver!`.
`IOCTL_SAY` is the one private request every head's miniport answers: it prints a line on the HAL's console, the only channel a test program has out of the guest.

Serves every head's DLL: Newport's (`drivers/newport-dll`) and the O2's (`drivers/crime-dll`). `Chip::glyph_accel` says whether a head draws glyphs itself; one that does not has a text call pushed as one rectangle. No chip knowledge lives here: a head's drawing is in its chip crate (`newport::gdi`).
Not done: `DrvDitherColor`, STOP-screen state in a shared block with the miniport, clipping a swap to the window's visible region (`WNDOBJ`), the O2's OpenGL (the head sets `GL` false).

**Sources.** The DDK's `winddi.h` and display sample (software expectation), the shipped `framebuf.dll` (observed), the spike notes in the
[graphics notebook](../../docs/notebooks/graphics.md).

**Build and test.** The platform logic runs on the host without kits:

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p gdi-core
```

The `nt` module builds only inside a DLL's `build.sh` (it needs the DDK kit through `nt-bindings`).
