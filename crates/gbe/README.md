# gbe

The logic of the O2's GBE display miniport, separate from NT. `parse` finds the first version 1 display block in
the resource descriptor the firmware leaves in the configuration tree. The block has the depth, the tile list,
the entry view and the shadow. `band_differs` and `copy_band` turn a linear shadow frame into GBE's 64 KiB tiles,
128 rows of 512 bytes each, one 16-line band at a time. `Refresher` walks the bands round-robin so each pass stays
short. `cmap_entry` builds the colour-map entries.

`display` is the boot text head the windo2 HAL draws `HalDisplayString` with ([the boot display design](../../docs/designs/hal-boot-display.md)):
a `hal_display::Head` over the tile list the stage's display node names, drawing 8-bit colour indices straight into the tiles
(background index 0, foreground index 1, loaded by `reset`) and leaving the shadow and the refresher to the miniport. `parse_list`
reads the node's data as the loader holds it, without the video port's prefix.

Unsure: the pixel order inside a 32-bit pixel (the head's pixels are bytes, so it follows the same one value). `PIXEL_ORDER` holds the one value the code uses, and it is unknown
on hardware. The GBE specification leaves the order not fully stated (design, GBE spec pages 13 and 14).

**Hardware.** GBE on the O2 (IP32). The windo2 design cites the GBE 1.1 specification. The crate names no
revision.

**Consumers.** `drivers/gbe`, which builds `gbe.sys`, a VideoPort miniport, and `windo2/hal` (the boot text head). The windo2 notebook
records NT reaching the logon screen with the driver on the O2 QEMU branch (2026-11-24) and the boot and STOP screens on the head (2026-11-25).

Chips reading repository: the commit the windo2 design pins (`815f5956`). The pages were not re-read for this README.

**Build and test.** The crate's tests are in `lib.rs` (the parser, the refresher) and `display.rs` (the head over a byte-addressed memory):

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p gbe
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windo2-nt-platform.md](../../docs/designs/windo2-nt-platform.md) (sections 3 and 4).
[windo2.md](../../docs/notebooks/windo2.md) (2026-11-24).
