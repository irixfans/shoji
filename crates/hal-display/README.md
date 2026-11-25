# hal-display

The HAL's blue boot text screen: what `HalDisplayString` paints on a machine's display, as the Jazz HALs did. A `Console` (character cells, cursor,
tab stops, scrolling, white on blue) draws through a small `Head` trait, which a display board implements at the level boards differ: fill a
rectangle, draw one glyph cell, move rows up, take the display. `linear::Linear` is the one generic head for boards whose pixels the CPU can store
(32 bits a pixel, any stride). Boards that draw through command registers implement `Head` themselves: Newport in `crates/newport`
(`display`), the GBE in `crates/gbe` (`display`), and later IMPACT, VPro and InfiniteReality.

`loader` reads what the NT loader hands the HAL: the first `DisplayController` node of the configuration tree (identifier and configuration data)
and the OEM font. `lock` is the one lock a HAL takes around the console and its other display exports: it spins a bounded number of tries
and then takes the lock anyway, so a bug check that finds another processor stopped while holding it still draws. `Console::set_cursor` is what
`HalSetDisplayParameters` calls: the kernel's STOP screen places its driver list that way.
`font` copies the glyph rows out of that font, a Windows FNT resource, because the loader's memory is reused. No font data is in
this repository: the font is Microsoft's `vgaoem.fon` from the NT CD, which `osloader` leaves in memory.

**Hardware.** None; this is the layer above the boards. RAD4 (`crates/rad4`, `display`), Newport (`crates/newport`, `display`) and the O2's GBE (`crates/gbe`, `display`) are the heads written.

**Sources.** The FNT resource layout as read from the loader's font in memory (the windo2 design, section 3.9), and the shipped MIPS HALs' display
exports, read in `docs/research/hal-boot-display-shipped-hals.md`. Nothing from an emulator.

**Consumers.** `windy/hal` (Newport), `origint/hal` (RAD4) and `windo2/hal` (GBE). The ARC stage (`ntarc`) brings each board up and writes the display node the HAL reads.

**Build and test.**

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p hal-display -p newport -p rad4 -p gbe
```

`WORK` is a new empty directory; run it after `tools/build image`. The `fixture` feature gives the backends' tests a synthetic font.

**Design.** [hal-boot-display.md](../../docs/designs/hal-boot-display.md). Notebooks: [origint](../../docs/notebooks/origint.md) and
[windy](../../docs/notebooks/windy.md), 2026-11-24; the cursor call and the lock are in [origint](../../docs/notebooks/origint.md) and [windy](../../docs/notebooks/windy.md), 2026-11-25; the GBE head is in
[windo2](../../docs/notebooks/windo2.md), 2026-11-25.
