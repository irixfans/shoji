# rad4disp-dll

`rad4disp.dll`, the display driver for the PsiTech RAD4 and RAD4-KM under stock `win32k.sys` and the miniport
[`rad4.sys`](../rad4). The working name is the owner's to change, and it is not `rad4.dll`, which is stock `framebuf.dll`
installed under that name.

The board has no drawing engine, so every call is drawn on `gdi-core`'s cached mirror of the screen and each dirty
rectangle is stored to the frame buffer with 32-bit CPU stores (`rad4::gdi`, host-tested in [`crates/rad4`](../../crates/rad4)).
That is `framebuf.dll`'s stores without its reads of the card. Whether that helps is a bus-access count on the model, not
yet measured ([design](../../docs/designs/graphics-rad4.md) section 5).

**What it asks of `rad4.sys`.** Only what `framebuf.dll` asks: the current mode, and `MAP_VIDEO_MEMORY` for the 8 MiB frame
buffer, which it unmaps again when the surface goes. No private request. The DLL maps nothing above the frame buffer, so
the plane mask and board control stay the miniport's: its mode set leaves the mask at `0x00ffffff`, which keeps the
unused top byte of a GDI pixel out of the overlay and window-type byte. A register access through the window is refused
and counted, and `ESC_STATS` returns it as its third extra word after the BAR2 stores and loads.

**Reference build.** `rad4disp-punt.dll` (feature `punt`) stores nothing, so the screen is whatever the mirror holds, for
the scene hash comparison.

**Not here.** Hardware pointer, DMA push, OpenGL (`GL` is off), modes
other than the miniport's 13, depths other than 32 bits.

Build and check the images (kits unpacked in `$W/kits`, this checkout mounted at `/src`):

```sh
TOOLCHAIN_IMAGE=localhost/shoji-kits tools/toolchain/ctr $W sh -c 'ln -sfn /opt/nt/kits /w/kits; ln -sfn /opt/nt/nt4 /w/nt4; sh /src/drivers/rad4disp-dll/build.sh'
```
