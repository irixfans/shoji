# Boot-screen art for the rebuilt PROMs: options

Status: option A was picked and its badge redone; the owner chose badge 7 (chrome capitals) of the
[badge variants](#badge-variants-for-option-a) on 2026-11-26 ([D-0027](../decisions/D-0027-boot-badge-variant-7.md)), and on 2026-11-28 the owner added real logos, a chrome glint and a mandatory place in every ship build ([owner decisions](#owner-decisions-of-2026-11-28)). It is built into the O2 PROM rebuild behind the `boot-art` cargo
feature, see [Built: badge 7 on the O2](#built-badge-7-on-the-o2). The other options and badges are mockups only, and
nothing here is named; the on-screen text ("Custom PROM") in them is a placeholder until the owner names the work. The three options are
mockups drawn over real screendumps of the rebuilt O2 PROM's graphical console
([menu](../notebooks/prom/o2-menu-rebuilt.png), and the
[start-up dialog](../notebooks/prom/o2-prom-starting-up-20261123.png), which was captured from the
stock 4.18 image before any module was rebuilt; the rebuilt menu draws byte for byte like stock's,
the rebuilt start-up dialog has not been captured).

The goal is a small, period-correct accent that says "this PROM is a custom build that can start
IRIX or Windows NT" without imitating SGI's own marks, and without moving or hiding anything the stock
screen shows.

![The three menu mockups at half size: plaque, lattice, rail](prom-boot-art/overview.png)

## Summary

| | A. Plaque | B. Lattice | C. Rail |
|---|---|---|---|
| What | a raised plate under "WELCOME TO", twin-pane emblem, two lines of text | an engraved lattice in the empty upper right, tone on tone, with a caption | a thin toolbar along the top edge with two target lamps |
| Screen area | 372 by 76 pixels (2.2% of the screen) | 584 by 528 pixels of faint lines (23%), caption | 1,232 by 39 pixels (3.7%) |
| New palette entries | 4 | 0 | 2 |
| Art data in flash | about 0.13 KB | about 0.1 KB | about 0.05 KB |
| Code (estimate, unbuilt) | about 0.5 KB | about 0.5 KB | about 0.4 KB |
| Fill calls at start-up | 38 | 5,372 | 45 |
| Says "custom" and "IRIX / NT" | yes, plainly | yes, in small type | yes, as two lamps |
| Looks like controls | no | no | yes (risk) |

Recommendation: A. It is the only option that is both clearly legible and small, it reuses the stock
dialog bevel code so it looks like the PROM's own furniture, and it sits on the menu's left margin where
the eye already goes. B is the quietest but too faint to carry the message by itself and costs about 5,000
extra fill calls. C reads as a row of buttons that do nothing.

## What the PROM can draw

All of this is from the O2 rebuild in [ip32/prom](../../ip32/prom/README.md); ratings are the manual
pages' (observed means read in the rebuild's source and its captures).

- **8-bit indexed colour, one 256-entry map** (observed). `gfx_terminal.rs` sets the entries: black,
  white and primaries at 0 to 7, greys at 35 to 39 (the dialog bevels use 0x23 to 0x27), tinted pairs at
  20 to 32, the tagline yellow (48), the logo purple (49, 75/0/131) and its shadow (50, 95/95/146), and a
  160-step background ramp at 0x60 to 0xff. The screendumps re-index exactly to this map (every pixel but
  the pointer's white). **55 entries are unused**: 11 to 13, 15 to 19, 33, 34, 40 to 47 and 59 to 95. The
  mockups use at most four.
- **Primitives** (`gui_toolkit/device.rs`): set the colour index, fill a rectangle, move the pen, blit a
  one-bit bitmap in the current colour, and draw text from the four console fonts, whose glyph tables start at space (0x20). No anti-aliasing, no blending, no full-colour images. The y axis points up.
- **Helpers worth reusing**: `dialog_frame` and `button_frame` (the four-ring bevels), `grey_panel`, and the
  run-length row drawer the logo uses (the logo's data is 1,084 bytes).
- **Where to hook**: `gui_toolkit_fn_048a10` (0x81048a10) paints the gradient and, unless the logo is off,
  the logo, tagline and "WELCOME TO". Art drawn at the end of its logo branch is under every window the PROM
  draws afterwards (the start-up dialog, the install dialog) and disappears wherever the stock logo does: the
  install dialog and the "Unable to boot" console window have no logo, so they stay exactly as stock.
- **Layout comes from the screen width**: `welcome_layout` has one layout under 1,051 pixels (1,024 by 768)
  and one above. The mockups are 1,280 by 1,024 only.
- **Space** (observed in the notebook entry for the menu items; re-measure at build): the O2 firmware
  segment's three RAM chunks have fixed lengths. The read-only chunk is full (47,036 bytes wanted of 45,712);
  the initialised-data chunk held 30,866 of 48,864 bytes, so about 18 KB is free there, and art data and
  strings belong in it. The code chunk's headroom has not been measured here; the link asserts will say.
  The IP27 PROM is one 908,752-byte segment whose free flash is nearly spent: after the overflow routines
  are placed, 10,368 bytes remain in holes of 472 bytes at most.

## The period look

Looked at: the stock O2 4.18 menu and start-up dialog (our captures, above), the stock Octane and Indy 5.3
PROM screens and IRIX 6.5 desktops from our emulator's gallery and the iris repository's journey
assets (`octane2-vpro-prom`, `irix-desktop-octane2-v12`), and our own NT 4 desktop proofs. The Library
search for screenshots found no image holdings (its hits were the graphics source map and manual PDFs); the
user-interface guidelines manual was not opened. Everything below is observed in those captures.

- Hard Motif-style bevels: light top and left, dark bottom and right, four one-pixel rings, greys of
  213, 170, 128 and 85.
- Flat colour, hard pixel edges, no gradients except the background ramp.
- A light periwinkle to slate-violet background, wordmarks in deep purple (75/0/131) with a muted shadow offset
  down and right, letter-spaced capitals for "WELCOME TO", a yellow italic sans tagline, bold serif menu text.
- IRIX desktops are teal with a speckle texture; the NT 4 desktop is flat teal. Teal and violet are therefore
  period colours for both worlds, and the emblem below uses them.

Original art only: the emblem is two tall panes (one violet, one teal) with a two-by-three lattice cut into
each, a shoji-screen nod. It is not a cube, not a four-pane flag, not a lettermark, and no pixel of it comes
from SGI's or Microsoft's artwork. The stock logo, tagline and icons are untouched.

## Option A: plaque

![A, menu](prom-boot-art/a-plaque-menu.png)
![A, start-up](prom-boot-art/a-plaque-starting-up.png)

A grey raised plate in the stock dialog's bevel, aligned to the menu's left margin (x = 150) under "WELCOME
TO", 42 pixels clear of it and 64 pixels from the stock logo. Left: the emblem in a sunken well. Right:
"Custom PROM" in the bold serif menu font and "boots IRIX or Windows NT" in the small sans font.

- **Drawn with**: `dialog_frame`, a three-ring well, eight rectangle records for the panes and their
  lattice, two strings. No bitmaps.
- **Size**: 8 records of 9 bytes (colour, four coordinates) = 72 bytes, strings 37, four palette entries 16:
  about 0.13 KB of data; code about 0.5 KB (estimate from comparable rebuilt routines; nothing built). For
  scale, the same changed pixels as one-bit layers in the logo's run-length format would be 5,541 bytes in 10
  layers, so the helper route is about eight times smaller.
- **Colours**: violet (118/78/190), its light line (178/150/232), teal (24/140/150), its light line
  (112/208/212); the rest are stock entries.
- **Risk**: low. It overlaps nothing the PROM draws on these two screens. It needs a second layout for
  1,024 by 768 (not drawn).

## Badge variants for option A

Option A (the plaque) is chosen. Its badge is a late-1990s "powered" mark with no OS names and no "boots ..." line. The owner chose variant 7 (chrome capitals, "SHOJI" and a "powered" tag) on 2026-11-26 ([D-0027](../decisions/D-0027-boot-badge-variant-7.md)); the other six stay for comparison. "shoji" is the
owner's working name. All seven sit where the plaque sits (x = 150, from y = 868) and cover nothing the stock
screen draws.

![Seven badges on the O2 menu](prom-boot-art/badges/overview.png)

**What made the era's marks look the way they did** (our reading; the images themselves were not
retrievable from public text sources, so this is from the screens we hold and from memory of the period,
not a survey). A partner badge was a sticker on a product, so it was a closed lockup, not a logo on a page:
a framed plate, a pill or a ribbon, small enough to sit on a bezel or in a corner of an advert. The
chip-maker programmes ([Digital's 1997 Alpha campaign](https://adage.com/article/news/dec-touts-computer-chip-10-mil-brand-push-alpha-s-strategy-mimics-intel-s-larger-inside-blitzes/67881)
copied Intel's "inside" model, whose mark was a tilted, hand-lettered lowercase word in a swirl) put the
maker's name in a heavy forward-leaning sans, with "powered" or "inside" demoted to a small tag. The
conventions: italic or sheared heavy type that implies speed, a swoosh or orbit line crossing the lockup, a
dark or saturated plate with a one-to-two-pixel bevel, chrome-gradient letters with a dark horizon line,
a four-point glint on a corner, a drop shadow offset down and right, and a thin outline round white
type. Windows-era "Designed for" marks were plainer: a boxed two-line stack with a rule. SGI's own
1996 to 1999 screens (ours, above) use spaced capitals, deep violet with a muted shadow, and a yellow italic
tagline; the badges borrow the shadow and the yellow, not any shape.

**Drawing.** Rectangles, stepped chamfers and slanted plates are fills; wordmarks, the round shapes and the
chrome bands are one-bit masks drawn in the logo's run-length row format, one layer per colour. Italics are
a shear applied to the mask in code, so the PROM carries no italic font. The mockups cut the masks from DejaVu
Sans Bold (stand-in; the final badge is the masks, not the font). Shadows and outlines draw the same mask
again at an offset, so they cost a draw call, not data. Nothing is built: sizes are the script's counts of
run-length bytes (12-byte header per layer), 9 bytes per explicit rectangle and 4 per new palette entry;
"fills" is the number of rectangle calls, for scale against the 1,024 of the background ramp.

| | Variant | Pixels | New palette entries | Art data | Fills |
|---|---|---|---|---|---|
| 1 | chip sticker, "shoji" with a lattice window and a "POWERED" strap | 262 by 76 | 4 | 0.75 KB | 162 |
| 2 | ticket, "powered by shoji", slanted ends, violet and light halves | 352 by 64 | 1 | 0.90 KB | 360 |
| 3 | moon window, pure wordmark with the "o" a round lattice window, "FIRMWARE" rule | 170 by 104 | 2 | 1.45 KB | 14 |
| 4 | dual-endian, mirror-symmetric hex plate: BE violet, LE teal, "shoji" between | 348 by 72 | 4 | 2.81 KB | 4 |
| 5 | speed banner, "TURN IT ON. TURN IT UP." with racing stripes and a small "shoji firmware" tag | 372 by 74 | 3 | 1.21 KB | 235 |
| 6 | seal and ribbon, round medal with a window, swallow-tail ribbon "shoji" and a yellow italic "firmware" | 297 by 80 | 4 | 2.04 KB | 114 |
| 7 | chrome capitals, "SHOJI" with a horizon-line chrome face, swoosh and a "powered" tag | 183 by 79 | 3 | 1.73 KB | 0 |

Each has the badge alone at 4x beside its full-menu image, under
[`prom-boot-art/badges/`](prom-boot-art/badges/): `N-name-menu.png` and `N-name-4x.png`. Variants 1, 5 (small
tag) and 6 carry the lattice window as an emblem, 3 makes it the "o", and 2, 4 and 7 are type only; 3 and 7 have
no plate. Colours beyond the stock entries are violet and teal tints and a darker violet or two; chrome (7)
adds two blue-greys to the stock greys.

Not checked: any of this on the PROM itself, fill and blit time, the 1,024 by 768 layout, and whether the
slogan in variant 5 is wanted at all (it is the only text in the set that makes a claim).

## Built: badge 7 on the O2

`ip32/prom/firmware` draws the chrome "SHOJI" badge when built with the `boot-art` feature (the ship variant of the little-endian build turns it on;
the proof builds do not, and their firmware segment is byte for byte what it was). It draws through [`crates/shojiart`](#the-shared-art-crate), not a copy of its own.

- **Hook**: the end of the logo branch of `gui_toolkit_fn_048a10` (0x81048a10), after "WELCOME TO", so it sits under every window drawn later and
  appears wherever the stock logo does. The badge's top left is 44 pixels below the "WELCOME TO" text's y and at its x (150, from y = 868 at 1,280 by 1,024). It is skipped on a screen
  where it would not fit.
- **Primitives**: fills only. The art is three one-bit masks (the word, the swoosh, the tag) in the logo's run-length row format, upright; the
  italic is a shift of each row in the drawing code (the same mask is drawn five times for the black outline and once at an offset for the violet
  shadow, so shadow and outline cost no data), and the chrome face is six row bands. 978 bytes in the data chunk, three new palette entries (11 to 13)
  set after the logo's. The firmware's part is one small module, `boot_art.rs`: a `Canvas` over the toolkit's pen (its `fill` takes two corners, the crate's a corner and a size), a call to `shojiart::badge::draw_wordmark`, and `LAST_PLACEMENT`, the badge's x, top, width and height as last drawn, for later art to avoid. The crate's `data-section` feature puts the run-length data in the data chunk. The palette entries come from the crate's `PALETTE` when the console loads its colour map. The stock-comparison build has none of it.
- **Generated**: `render.py --art` writes the crate's `badge_data.rs` from the mockup's masks, with a hash of the badge drawn on a canvas that the crate's host test checks its drawing code against; `render.py --verify SHOT` compares a console=g screendump with the mockup image.
  Change the badge by running the generator, not by editing the data. The firmware's own test checks only that its pen draws what the crate draws on a memory canvas.
- **Serial**: the text menu prints `SHOJI powered` above "System Maintenance Menu", behind the same feature.
- **Differences from the mockup**: the mockup shears with an image transform and the PROM shifts each row, so about 4 percent of the badge's area
  differs at the edges (632 pixels of the badge's 199 by 95 pixel box in the first screendump). The badge is a pure addition: no pixel the stock menu draws moves.
- Not done: the 1,024 by 768 layout (the badge is skipped where it does not fit), the start-up dialog capture, the IP27 and IP35 serial line.

## Owner decisions of 2026-11-28

Decided by owner; recorded in [D-0027](../decisions/D-0027-boot-badge-variant-7.md#amendment-2026-11-28-real-logos-the-art-in-every-ship-build-animated-glint).

- **Mandatory art.** Every rebuilt PROM carries the art. No machine opts out.
- **Two builds.** Each PROM builds twice: a proof build without the art, compared with stock as above, and a ship build with it. The art is the one declared divergence from stock.
- **Real logos.** Badge 7 shows the classic SGI tube cube on the big-endian firmware and an era-correct Windows NT logo (the NT 4.0-era flag) on the little-endian firmware.
- **Glint.** Both marks get a procedural chrome glint (palette cycling or a procedural sweep), drawn by code, not stored frames. It animates only while the PROM already waits, the unpack and the autoboot countdown, and adds no boot delay.
- **Consequence for the glint (point for the owner to confirm, not a changed ruling).** Stage two cannot draw before the display is up: the [unpack-step display spike](dual-boot-image.md#progress-on-the-screen-spiked-2026-11-29-no-go) is no-go (1,644 and 1,880 bytes against a 1,024 limit).
- So the glint would animate only in firmware waits after the display is up, the autoboot countdown and the Esc wait, not during the unpack, where UART A keeps its dots.
  Built as the firmware hook `KeyInput::idle`, called once per poll of the key wait (`poll_key`), which serves both the Esc wait and the autoboot countdown; only the ship build overrides it, `boot_art::LAST_PLACEMENT` guards it, and `wait_for_key` restores the palette when the wait ends. The unpack (stage two) has no glint: the display spike ruled it out (no-go).

Done since: the two marks and their placement ([the logos](#the-logos)). The glint is built ([the shared art crate](#the-shared-art-crate)). Not done: the ship builds' screendump references and any boot of the glint, so its look and the timer rate it assumes are unobserved. Trademark use of either logo is not cleared here.

## The shared art crate

`crates/shojiart` is the art every PROM draws from, `no_std` and edition 2024, with `std` only under test or its `host` feature.

- **Canvas**: a `Canvas` trait with `size`, `colour(idx)`, `fill(x, y, w, h)` (y up, as the PROM's pen) and `set_palette`: the O2 GBE console's 8-bit indexed model. Newport and the IP27 and IP35 consoles get a back end in `cells.rs` later.
- **Raster helpers** (`raster.rs`): a convex polygon, a thick line, a banded tube and an ellipse, all as one-pixel-high fills.
- **Badge** (`badge.rs`): `draw_wordmark` is badge 7's chrome capitals, swoosh and tag, with the masks and per-row shear the O2 firmware used before it moved here; `render.py --art` generates `badge_data.rs`.
- **Host**: `MemCanvas` hashes its pixels and writes PPM and PNG; its test checks the wordmark against the hash the generator records, and `cargo run -p shojiart --features host --example wordmark OUT.png` draws it.
- **Marks**: `cube.rs` and `flag.rs` ([the logos](#the-logos)). **Glint** (`glint.rs`): `step(canvas, mark, last_frame, ticks, drawn)` cycles the wordmark's palette entries 11 to 13 and the mark's highlight entries (`GLINT` in `cube.rs`: 16 to 19; in `flag.rs`: the light shade of each pane, 61, 64, 67 and 70) toward white in one sweep, the mark first (peak at frame 3) and then the wordmark's top band, horizon and swoosh (7, 11, 15). The sweep takes 18 of every 64 frames, a frame being 2^22 ticks of the 66.6665 MHz CRIME timer (63 ms), and rests for the other 46. It writes the lit entries (at most eight) only when the frame changed, and nothing when the lockup was not drawn; `rest` puts every entry back for a wait that ends mid-sweep. Palette cycling won over a fill sweep because a sweep has to redraw the face rows through a diagonal clip (the mask walker again, hundreds of fills a frame) where the cycle is a table of peaks and a few writes. **Stub**: `cells.rs` is empty until its own change.

## The logos

Each mark is one module of `crates/shojiart` with the same five items: `WIDTH`, `HEIGHT` (79, the badge's rows), `PALETTE`, `GLINT` (the entries the glint lifts) and `draw`. They are drawn from fills only, with the
crate's raster helpers: no bitmap is stored, and the data is a palette and a few corner coordinates. The drawings follow the marks' public appearance (the Library had no
holding of either logo that could be searched when this was written); nothing was taken from vendor source.

- **Cube** (`cube.rs`, 77 by 79): the tube cube as a wire cube in three-quarter view. Twelve edges, each a `tube` of four bands (dark to highlight, lit from the upper left, always
  drawn from the lower or left end so the highlight stays up and left) over a one-pixel dark outline `line`. The three edges hidden behind the cube are thinner and two-banded, which
  keeps it from reading as a flat drawing. Palette 15 to 19: outline 15, bands 16 to 19.
- **Flag** (`flag.rs`, 87 by 79): four panes, red and green on top, blue and yellow below, 40 by 29 each with a 4 pixel cross between them. Each pane is ten 4-pixel strips whose
  top and bottom edges follow one wave across the whole flag (7 pixels each way, a sine from two parabolas, integer arithmetic), each a `polygon`; a strip that rises to the right
  takes the light shade, one that falls the dark, a flat one the base. A shadow of the same strips, 3 pixels right and down, goes first. Palette 59 to 70: dark, base, light for each
  pane; 71 the shadow.
- **Layout, one per mark.** The mark's left edge is the lockup's left edge, the menu's left margin (x = 150 at 1,280 by 1,024); its top is the wordmark's top, so both span the same
  79 rows. The wordmark moves right by the mark's width and a gap of 12 pixels (`badge::GAP`). The lockup is 272 pixels wide with the cube and 282 with the flag, against the badge's 183, and
  the same 79 high. The mark does not overlap the wordmark (a test checks the pixels). Where the lockup does not fit the screen (the same 8-pixel margin as before) neither is drawn.
- **Badge box.** `ART_BOX` in `render.py`, the one rectangle a screendump may differ from stock in, is now the lockup with 10 pixels round it: 140, 858 to 440, 958.
- **Byte order.** `firmware/src/boot_art.rs` takes `mark` from `cfg(target_endian)`: the cube big-endian, the flag little-endian. `build.sh`'s ship variant adds `boot-art` for both
  firmwares; proof stays the stock-comparison build with no art. The mark's palette is installed with the colour map in `gfx_terminal.rs`.
- **Host**: `cargo run -p shojiart --features host --example logos OUT.png` draws both lockups on the menu's background. Each mark has a pinned canvas hash, a check that no fill leaves
  the canvas and that every colour is one of the console's free entries, and the overlap and small-screen tests.
- **Where the glint attaches**: `boot_art::glint_tick` and `glint_restore`, behind `LAST_PLACEMENT` (the whole lockup's box); the firmware's `Arcs` key input calls them from `idle` and `wait_for_key` under the `boot-art` feature, reading the CRIME timer and writing entries through the console driver's palette operation.

## Option B: lattice

![B, menu](prom-boot-art/b-lattice-menu.png)
![B, start-up](prom-boot-art/b-lattice-starting-up.png)

A shoji-style grid of engraved lines (a dark band and a light edge) across the empty upper right, each line
a few shades off the background, with a letter-spaced "CUSTOM PROM" in the welcome line's purple-over-shadow
style and "boots IRIX or Windows NT" under it. The start-up dialog sits on top of it.

- **Drawn with**: fills only. Each line's colour is the background ramp's index at that row minus 22 (dark)
  or plus 16 (light), so the lines follow the gradient with no new palette entry. The cost is that vertical
  lines take one fill per row: 5,372 fills against 1,024 for the gradient. Alternative: six bands of fixed
  colour, about 60 fills and 12 palette entries.
- **Size**: strings about 40 bytes, parameters about 24; code about 0.5 KB (estimate). As bitmaps it is not
  viable: the per-row colours make 125 one-bit layers, 69,912 bytes in the logo's format.
- **Risk**: the message is carried by 15-pixel type; the lattice alone says nothing. Fill time was not
  measured (QEMU or hardware). If the PROM repaints only the gradient behind a closed dialog, the lattice
  under the start-up dialog would be wiped there; whether it does is not checked.

## Option C: rail

![C, menu](prom-boot-art/c-rail-menu.png)
![C, start-up](prom-boot-art/c-rail-starting-up.png)

A toolbar-style bar 14 pixels below the top edge: "Custom PROM" at the left, two small recessed wells at the
right, "IRIX" with a violet lamp and "Windows NT" with a teal one. The lamps are static; no menu item or key
changes them.

- **Drawn with**: `dialog_frame`, the well, two lamp rectangles, three strings.
- **Size**: 2 records (18 bytes), strings 28, two palette entries 8: about 0.05 KB; code about 0.4 KB
  (estimate). As layers: 4,302 bytes in 8 layers.
- **Risk**: it looks interactive and is not. It is the heaviest of the three on screen, and the top rows can
  be lost to CRT overscan (the 14-pixel margin is a guess; no tube was checked).

## Serial-only consoles

![Serial banner, IP27 and O2](prom-boot-art/serial-banner.png)

All three options share one text line, printed once: `Custom PROM: boots IRIX or Windows NT`. On the IP27
CPU PROM it goes right after the version line; on the O2 with `console=d` it goes above "System Maintenance
Menu" (that position is a mockup, the print site is not located).

- **IP27**: about 39 bytes of string plus a small print call, roughly 0.1 KB. It fits one of the remaining
  holes (472 bytes at most). The IP27 rebuild is compared with stock by serial bytes and device requests, so
  a build carrying the line needs a declared divergence or a build switch that leaves it out of the
  comparison build.
- **IP35**: the CPU PROM rebuild is only starting ([sources](../research/ip35-prom-sources.md)), so there is
  nothing to change yet; the same line applies when its banner path exists.
- **Graphics on Origin machines**: the IP27 CPU PROM the rebuild covers prints only on the serial port. Its
  successor, the base I/O PROM (loaded after "Loading BASEIO prom"), is a second image that is not rebuilt, so
  graphical art there waits for it. For the IP35 the sources note puts the graphics console (VPro) in that
  nested base I/O image too. For the IP27 where the graphics code lives was not checked.
- **Indy**: the Indy stays on the stock PROM plus a load-time patch
  ([design](indy-firmware-handoff.md)); its screens share this look, but art would have to ride in the patch.
  Not designed here.

## Keeping the stock comparison

The rebuild's checks compare the O2 screendump byte for byte with stock and the serial output with stock.
Any art breaks both on purpose. Build it behind a switch that is off in the comparison build and on in the
image, and add the art build's own screendump as a new reference. The switch's name is a naming question.

## Not verified

- Nothing was built or run on a machine or QEMU; code sizes are estimates and fill times are unmeasured.
- The mockups use stand-in typefaces (DejaVu) at the stock fonts' sizes, not the PROM's glyphs, and the
  start-up dialog capture is stock's.
- Whether the rebuilt PROM starts IRIX today, and whether NT starts from it on each machine, was not checked
  here; the caption states the goal.
- Overlap with other stock windows (the Install dialog has no logo, so it would have no art) and the
  1,024 by 768 layout were read from source and one capture, not run.

## Questions for the owner

1. **Name.** What, if anything, replaces the placeholder "Custom PROM", and in the build switch? Naming is
   yours; nothing here proposes one.
2. **OS names on screen.** The text names IRIX and Windows NT, third-party marks used to say what boots.
   Acceptable, or should the line be generic ("boots your operating systems")?
3. **Any imitation of SGI marks.** Answered 2026-11-28: the tube cube and an NT logo are used ([owner decisions](#owner-decisions-of-2026-11-28)). The old default was no cube, no logo, no purple-with-shadow wordmark of our
   own, and "Silicon Graphics" stays only where stock draws it. Say if you want anything closer.
4. **The claim.** "boots IRIX or Windows NT" is the goal. Keep it as the caption now, or use "for IRIX and
   Windows NT" until each machine's PROM does both?
5. **Where it shows.** Welcome screens only (menu, start-up), as the stock logo does, or also text screens?
   Per machine (one caption per build) or one caption everywhere?
6. **Emblem colours.** Violet and teal are the proposal; any colour or motif you would rather avoid?

## Reproduce

```sh
uv run --script docs/designs/prom-boot-art/render.py OUTDIR
```

The build switch is named `boot-art`; the name is the owner's to change.

From the repository root. It reads the two captures under `docs/notebooks/prom/`, needs the DejaVu fonts at
`/usr/share/fonts/truetype/dejavu/`, and writes the eight images (and `stats.json`, the counts quoted above) and, under `OUTDIR/badges/`, the badge variants' menu images, 4x crops, overview sheet and their own `stats.json`.
`render.py --art [FILE]` writes the badge's data for `crates/shojiart` and `render.py --verify SCREENDUMP` checks a PROM screendump against the mockup.
