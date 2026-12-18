# gbe

The O2's GBE display, apart from NT. `parse` finds the first version 1 display block in the resource descriptor the firmware leaves in
the configuration tree (the depth, the tile list, the entry view and the shadow; `crime.sys` keeps it only to put the firmware's mode back). `cmap_entry` builds colour-map entries.
`mode` is the mode set without the firmware's: the timing of 640x480, 800x600, 1024x768 and 1280x1024 at 60 Hz (the 6.5.30 format files' numbers, from the
crime repository's `devices/gbe/gbe.md`), the tile geometry and window type at 8, 16 and 32 bits, and `program`, the PROM's register order with the pixel clock stopped first, over a `Regs` the caller supplies
(register offsets are `crime_defs::gbe`'s, generated from the crime repository). The refresher that copied a linear shadow into the tiles is gone with `framebuf.dll`.

`cursor` is the hardware cursor: `glyph` turns a GDI pointer's AND and XOR masks into the 64 two-bit-pixel words (black as colour 1, white as colour 2; an inverting pixel has no form), `position` packs the pointer less its hot spot as the IRIX kernel does, and `Cursor` loads, places and restores it over `Regs` (crime `devices/gbe/gbe.md`, "Cursor glyph and crosshair" and the `CRS_*` entries).

`display` is the boot text head the windo2 HAL draws `HalDisplayString` with ([the boot display design](../../docs/designs/hal-boot-display.md)):
a `hal_display::Head` over the tile list the stage's display node names, drawing 8-bit colour indices straight into the tiles
(background index 0, foreground index 1, loaded by `reset`) and leaving the shadow and the refresher to the miniport. `parse_list`
reads the node's data as the loader holds it, without the video port's prefix.

Pixel order (software expectation, not measured): inside a 512-byte tile row pixel x is at byte `x * bytes_per_pixel`, leftmost at the lowest address, each pixel big-endian (a 32-bit word is `0xRRGGBBAA`, so NT's `0x00RRGGBB` is stored as `0xRRGGBB00`). It is read from Linux's linear frame buffer and NetBSD's `crmfb`, both of which display correctly on silicon, and `PIXEL_ORDER` is the one place the code states it. The GBE specification's own wording (pages 13 and 14) read strictly would put the leftmost pixel at the highest address of each 32-byte group; crime `devices/gbe/gbe.md`, "Tile and pixel layout by depth, and what a little-endian processor stores" (2026-11-27, crime `f217fe6`), gives the reading and rejects the strict one.

**Hardware.** GBE on the O2 (IP32). The windo2 design cites the GBE 1.1 specification. The crate names no
revision.

**Consumers.** `drivers/crime` (`crime.sys`, the mode set), `crates/crime` (tile geometry for the display driver head) and `ip32/hal` (the boot text head). The windo2 notebook
records NT reaching the logon screen with the driver on the O2 QEMU branch (2026-11-24) and the boot and STOP screens on the head (2026-11-25).

Chips reading repository: the commit the windo2 design pins (`815f5956`). The pages were not re-read for this README.

**Build and test.** The crate's tests are in `lib.rs` (the parser), `cursor.rs` (glyph words, position word, the order of the register writes), `mode.rs` (the register values of the PROM's mode, the order of the clock writes, the tile geometry of each depth) and `display.rs` (the head over a byte-addressed memory):

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p gbe
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windo2-nt-platform.md](../../docs/designs/windo2-nt-platform.md) (sections 3 and 4).
[windo2.md](../../docs/notebooks/windo2.md) (2026-11-24).
