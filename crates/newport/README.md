# newport

Newport graphics on the Indy (IP24). The crate has REX3, the engine's host interface, plus the display chips
behind it: VC2 (video timing), XMAP9 (pixel format, two chips on the display bus) and the colour map. Every REX3
access is a 32-bit word, because the window has no 64-bit access.

`cmap::planes` reads the plane count from colour map 0's revision register where it says (board revision above 1: bit 7 set is an 8-bit board, clear a 24-bit one) and says nothing for revisions 0 and 1, which need a 12-bit write-and-read test that is not built (the test's pixel location and read-back sequence are not in the newport repository's pages, so those boards are never taken for 24-plane). `board` combines that register with XMAP9's configuration bit 2 (8-bit system, as the firmware set it): `Board::xl24` is true only when both say 24 planes. The display driver DLL reports the plane count too.

`Newport::set_mode_depth(Depth::Rgb24)` puts an XL24 board in 24-bit RGB (`depth`): an identity ramp in colour-map ramp 2, XMAP9 mode entry `0xF04` for all 32 display IDs, `WRMASK` `0xFFFFFF`, draw depth 24, host depth 32 and RGB mode. It refuses with `SetModeError::NoRgb24`, before writing anything, unless `Board::xl24`. The head (`gdi::Gdi::with_depth`) then pushes each mirror pixel as one `HOSTRW0` word and fills rectangles with the engine: `DRAWMODE1` as the host pixel word (RGB mode, no `DITHER`, since REX3 does not dither 24-bit RGB), then `COLORI` as the packed BGR word (a mirror pixel without its alpha byte), then a block draw (REX3 specification 3.8.2.1 and table 7; the newport repository's `devices/rex3/registers.md` grades `colori` established but does not say what it holds in RGB mode, so the packing is the specification's). That is the flat span of the OpenGL stream. It does no engine copy, stipple or hardware cursor in that mode: what the engine's copy and stipple do at draw depth 24 and what the cursor's colour-map entries mean there are unknown, as is how the colour map applies a ramp address to the three channels.

**Shaded and dithered spans: not built.** A Gouraud span needs `COLORRED`, `COLORGRN`, `COLORBLUE` and the three slopes. Green and blue are `o8.11` and the slopes are sign-magnitude, but the specification's table 7 gives red's RGB-mode field as `o8.15` against `o12.11` for the register, and does not say where the 8-bit red integer sits, and the newport repository's page says of all six "the shading arithmetic is not read". A wrong red field would draw a wrong colour on every span, so shaded runs stay host pixels. Dither does not apply: REX3 dithers only 1 to 4-bit RGB and colour index (specification 3.8.2), and the only RGB modes this driver sets are 8-bit index and 24-bit RGB. Ramp 2 is used because it is the placement whose mode entry and identity load are both documented (NetBSD); the ide diagnostics use ramp 0. `Newport::restore_console` undoes the mode for the HAL's text console.

`lib.rs` puts the display in 1280x1024 8-bit colour-index mode and loads the 16-colour console palette. The mode set first finds REX3's byte lanes
(`xmap9::probe_lanes`: a word write of 0x5A to XMAP9's cursor colour-map MSB, in each of the two candidate lanes, read back; `rex3::Lanes` then orders every display-bus word and
host pixel; no answer is an error, not a guess). `config` reads the display node's configuration data: a version 1 block with the REX3 base, size, depth and XMAP9 mode.
`refresh` pushes a shadow frame buffer to the screen band by band, for the miniport's clients that draw into memory (Setup's text mode, the stock `framebuf.dll`). `gdi` is the head of the display driver DLL (`drivers/newport-dll`): `gdi_core::Chip` over REX3, with block fills, screen-to-screen copies and stipple glyph rows (a glyph wider than 32 columns in strips of 32), and
a push of the mirror's pixels through HOSTRW0 for what REX3 is not asked to draw (packed, four 8-bit pixels a word, the last word of a row padded with zero pixels, which the block drops: REX3 specification 3.5.4.1), and, inside a batch (one OpenGL span stream), no store of a draw-state register that repeats its last value; and VC2's hardware cursor (`vc2`: glyph at RAM 0x500, position, display bits; the colours at colour-map entries 0x1CE1 and 0x1CE2).

**Hardware.** Newport on the Indy. The REX3 base is `0x1f0f0000`. The code cites REX3 specifications 3.1 and 3.13,
and VC2 and XMAP9 specification 3.1. Unsure: which Newport board revision the code was checked against.

**Boot text.** `display` is Newport as a `hal_display::Head`: a block fill per cell, then a stipple row per scan line, and a screen-to-screen copy to scroll. The Indy's HAL draws its blue boot text through it ([design](../../docs/designs/hal-boot-display.md)).

**Consumers.** `drivers/newport` (`newport.sys`, a VideoPort miniport), `drivers/newport-dll` (`newport.dll`, which also answers the OpenGL escapes for `drivers/newport-gl`'s `newptgl.dll`; its span stream is drawn by the block fills and the push above) and the Indy's HAL (`ip22/hal`).

**Sources.** The REX3, VC2 and XMAP9 specifications, read as published manuals.

Chips reading repository: the commit the windy design pins (`07d75a13`); the byte lanes follow the newport repository's `devices/rex3/byte-lanes.md` at `fb008fe`; the cursor follows `devices/vc2/README.md` at `8bf7916` (review fix `8c9cb56`) and the packed host pixels `devices/rex3/host-pixels.md` at `75801c2` (review fix `e800ace`). The other pages were not re-read for this README.

**Build and test.** `display` and `gdi` have tests of their own. The rest of the code runs under the host tests of `ip22hw`
(`tests_newport.rs`):

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ip22hw -p newport
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windy-nt-platform.md](../../docs/designs/windy-nt-platform.md) (section 5.5).
[windy.md](../../docs/notebooks/windy.md) (2026-11-23) has the runs on Newport.
