# gbe

The logic of the O2's GBE display miniport, separate from NT. `parse` finds the first version 1 display block in
the resource descriptor the firmware leaves in the configuration tree. The block has the depth, the tile list,
the entry view and the shadow. `band_differs` and `copy_band` turn a linear shadow frame into GBE's 64 KiB tiles,
128 rows of 512 bytes each, one 16-line band at a time. `Refresher` walks the bands round-robin so each pass stays
short. `cmap_entry` builds the colour-map entries.

Unsure: the pixel order inside a 32-bit pixel. `PIXEL_ORDER` holds the one value the code uses, and it is unknown
on hardware. The GBE specification leaves the order not fully stated (design, GBE spec pages 13 and 14).

**Hardware.** GBE on the O2 (IP32). The windo2 design cites the GBE 1.1 specification. The crate names no
revision.

**Consumer.** `drivers/gbe`, which builds `gbe.sys`, a VideoPort miniport. The windo2 notebook records NT reaching
the logon screen with it on the O2 QEMU branch (2026-11-24).

Chips reading repository: the commit the windo2 design pins (`815f5956`). The pages were not re-read for this README.

**Build and test.** The crate's eight tests are in `lib.rs`:

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p gbe
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windo2-nt-platform.md](../../docs/designs/windo2-nt-platform.md) (sections 3 and 4).
[windo2.md](../../docs/notebooks/windo2.md) (2026-11-24).
