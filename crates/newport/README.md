# newport

Newport graphics on the Indy (IP24). The crate has REX3, the engine's host interface, plus the display chips
behind it: VC2 (video timing), XMAP9 (pixel format, two chips on the display bus) and the colour map. Every REX3
access is a 32-bit word, because the window has no 64-bit access.

`lib.rs` puts the display in 1280x1024 8-bit colour-index mode, loads the 16-colour console palette, and pushes
shadow-buffer pixels to the screen. `Refresher` does this in 16-line bands. `config` reads the display node's
configuration data: a version 1 block with the REX3 base, size, depth and XMAP9 mode.

**Hardware.** Newport on the Indy. The REX3 base is `0x1f0f0000`. The code cites REX3 specifications 3.1 and 3.13,
and VC2 and XMAP9 specification 3.1. Unsure: which Newport board revision the code was checked against.

**Boot text.** `display` is Newport as a `hal_display::Head`: a block fill per cell, then a stipple row per scan line, and a screen-to-screen copy to scroll. The Indy's HAL draws its blue boot text through it ([design](../../docs/designs/hal-boot-display.md)).

**Consumers.** `drivers/newport`, which builds `newport.sys`, a VideoPort miniport, and the Indy's HAL (`windy/hal`).

**Sources.** The REX3, VC2 and XMAP9 specifications, read as published manuals.

Chips reading repository: the commit the windy design pins (`07d75a13`). The pages were not re-read for this README.

**Build and test.** `display` has three tests of its own. The rest of the code runs under the host tests of `ip22hw`
(`tests_newport.rs`):

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ip22hw -p newport
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windy-nt-platform.md](../../docs/designs/windy-nt-platform.md) (section 5.5).
[windy.md](../../docs/notebooks/windy.md) (2026-11-23) has the runs on Newport.
