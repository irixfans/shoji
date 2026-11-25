# gbe

`gbe.sys`, a VideoPort miniport for the O2's GBE display under stock `videoprt.sys` and `framebuf.dll`. The display
logic (the display data the firmware leaves in the configuration tree, and the copy of the linear shadow into GBE's
64 KiB tiles) is in [`crates/gbe`](../../crates/gbe) and runs on the host; this crate is the VideoPort glue.

Serves the O2 (IP32). GBE is reached at `0x16000000` on the internal bus, as the O2's display controller.

Design: `framebuf.dll` draws into one linear buffer and reports nothing about what it touched, and GBE scans tiles, so the
miniport presents the shadow the firmware reserved and a DPC timer (33 ms ticks) compares it in 16-line bands with a
private copy. Each tick scans up to 16 bands and copies at most 4 changed bands into the tiles. The miniport offers one
mode, the one the firmware left running, at 8 bits a pixel. It sets the window mode to 8-bit colour index and loads the
colour map; it does not program the timing or the pixel clock.

`HwResetHw` is the HAL's hand-over for a bug check: it stops the refresher, without a lock or a wait, so the HAL's STOP text (drawn into
the tiles by the `gbe` crate's `display` head, which also reloads the two colours it uses) is not overwritten by a stale shadow. It
has no other effect; the head repaints the whole screen.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/gbe/build.sh
```

Run: `STAGE=ntarc QEMU_O2=... tools/bootcheck/boot o2-desktop` (the O2 under the NT ARC stage; it reaches the logon dialog
and the desktop with `macekbd.sys`).

Sources: the GBE 1.1 specification (the O2 design's source list); the shipped SGI PROM's GBE bring-up, which the miniport
follows for the window mode and the colour-map FIFO (software expectation); the public Linux `gbefb` and NetBSD `crmfb`
drivers for the tile list and tile rows. The QEMU model is the test bench, not a source.

Unsure: the pixel order inside a 32-bit GBE fetch is unknown on hardware (the crate says so); the refresher's cost on
hardware is unmeasured; no real O2 has run this driver. Only the 8-bit mode is implemented.

See [the O2 design, 4.3](../../docs/designs/windo2-nt-platform.md#4-3-display) and the
[O2 notebook](../../docs/notebooks/windo2.md) (2026-11-24, the NT ARC stage run).
