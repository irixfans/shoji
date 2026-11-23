# Spike: the O2 PROM's visual and audio assets

Status: throwaway spike, not reviewed, not for landing. It answers two questions for a Rust clone of the
SGI O2 PROM that has to look and sound like the stock one: what the PROM's screen and sound assets are
and where they live (section 3), and what the stock PROM shows, as a pixel-exact reference (sections 1
and 2). Section 4 closes the loop: a menu rebuilt from the extracted assets matches the reference exactly.

Ratings: **observed** means a command in this note produced it. **inferred** means it follows from
observations or from reading the disassembly. **unknown** is open. Addresses are run-time addresses in the
firmware segment unless marked "file offset".

## Headline

- Observed: the 4.18 PROM draws its whole graphical UI from a few kinds of data inside the firmware
  segment: a computed colour palette, four bitmap fonts, ten layered icons, one run-length logo, a glyph
  table for the yellow tagline, and strings. There is no packed image file and no compression. All of it
  decodes with rules short enough to list (section 6).
- Observed: a single-file script, `prom-assets/render-menu.py`, rebuilds the System Maintenance Menu
  from the PROM image alone and differs from QEMU's screendump of the stock PROM by **0 of 1 310 720
  pixels** (ignoring the 16x22 mouse-pointer corner). Run on both the shipped `ip32prom.image` and the
  raw 512 KiB seed image.
- Observed: there is a start-up sound. It is not a stored sample. The PROM holds 11 tunes, each a few
  32-byte voice descriptors for a plucked-string synthesiser, and plays tune 0 at power-on (the playing
  decision is inferred from code). No WAV was produced; see section 7.
- Inferred: I found no other image data in the firmware segment. The "Starting up the system..." dialog,
  the menu, the install and recovery dialogs and the command monitor all share one toolkit and one
  palette (same draw routines, same colour indices).
- Caution found on the way: the firmware segment is three chunks, and the second and third sit 8 and
  0x10 bytes later in the file than their run-time address implies. Read as one flat blob (what the
  existing disassembly and Ghidra helpers do) every pointer into strings and data lands 8 or 16 bytes
  off. Section 5.

## 1. What was run

- QEMU: QEMU worktree `iris-v12-qemu`, detached at `a0549acefe0`
  (`sgi-origami-11.1.90-2-451-ga0549acefe0`), `build-fast`, run with `--no-build`. I did not build QEMU.
- Machine `o2` (R10000 195 MHz, 1024 MiB shown by `hinv`), launched by `tools/launcher run prom --machine o2
  --firmware <image> --set password-clear-input=0 --set rom-at29c040a-protection=disabled
  --set rom-at29c040a-lower-lock=unlocked --set rom-at29c040a-upper-lock=unlocked --background`. The
  launcher refuses an O2 PROM run without the `password-clear-input` setting; the other three settings
  are the ones the maintainer guide uses for O2 runs.
- PROM: IRIX 6.5.30 media image `firmware/6.5.30/ip32prom.image`, 4.18 (22 Oct 2002),
  sha256 `11230c353cb14fcc50ede286df228e169e32fc9e5a2206276ae29c259fafb23c`, run as the header-less
  `ip32prom.o2-seed.bin` (identical to the image bytes behind its 0x100-byte `PROM` header; checked with
  `cmp`). The firmware assets are not in this worktree; I passed `LAUNCHER_ASSETS` of the main checkout.
- Screenshots: `tools/launcher screendump RUN NAME.png` (QMP screendump of the GBE console, 1280x1024).
  Keyboard and mouse: `tools/launcher qmp RUN send-key` and `input-send-event`.
- Runs: `prom-20261123T004858-918211` (menu, command monitor, hinv), `prom-20261123T005539-25abfe`
  (install, recovery, diagnostics), `prom-20261123T010255-7c353f` (failed serial attempt, below),
  `prom-20261123T020216-094350` (serial capture). All stopped; released at the end.

## 2. Screens captured (all in `prom-assets/`)

| File | Screen | Notes |
|---|---|---|
| `01-starting-up.png` | "Starting up the system..." with hourglass, "Stop for Maintenance" button, logo behind | The first frame I caught, about 20 s after launch. Observed. |
| `02-unable-to-boot.png` | text window "Unable to boot; press any key to continue:" with a Continue button | No disk, so autoboot fails after the dialog. Observed. |
| `03-menu-reference.png` | System Maintenance Menu, six buttons, gradient, logo | The reference for section 4. |
| `04-command-monitor.png` | "Command Monitor. Type "exit" or click on "done" to return to the menu." | Key `5` opens it. |
| `05-hinv.png` | `hinv` output | System IP32, 195 Mhz R10000 with FPU, 32 KB I and D cache, 1024 KB secondary, 1024 MB, Graphics CRM Rev B. |
| `06-help-printenv.png` | `version`, `help`, `printenv` | Scrolling text window; defaults as the chips reading lists. |
| `07-install-system-software.png` | Install System Software dialog, four 80x80 icon buttons | Remote Tape, Remote Directory, Local CD-ROM, Local Tape; Cancel, greyed Install. |
| `08-system-recovery.png` | System Recovery dialog | Same layout, title and "Accept". |
| `09-run-diagnostics.png` | "Starting diagnostic program..." with an `Esc` keycap, then "No SystemPartition set" | |
| `10-keyboard-layout-blank.png` | Select Keyboard Layout | The screen goes black; see below. |
| `11-serial-console-text-menu.txt` | serial console | Text-mode menu with `console=d`. |
| `12-menu-rendered-from-prom-bytes.png` | section 4 output | |

How I drove it (observed): digit keys `1`..`5` pick menu items (I used 2, 3, 4, 5); Esc leaves a dialog
(observed in recovery). The mouse pointer moves (relative events scale by about 2), but a click on a menu
item or an icon button did nothing in this model, and neither hover nor press changed any button. Whether
that is the model or the PROM waiting for an input path I did not exercise is unknown. Select Keyboard
Layout (`6`) blanked the display in two runs, one of them without any earlier `exit`. Whether the PROM
draws something the GBE model cannot show or the model hangs, I did not find out (unknown). A third run
(`setenv console d` then `init` from the monitor) also went black with an empty serial log; unexplained.

Serial console (observed): the graphical run writes nothing to the serial port. To get serial text I built
a variant image with `console=d` in the `env` segment (body `console=d\0` at +0x40, balance word recomputed
so the body sums to zero) and ran that. It prints "Running power-on diagnostics...", "Starting up the
system...", "To perform system maintenance instead, press <Esc>", then the same "Unable to boot" prompt,
the text menu ("System Maintenance Menu", options 1 to 5, "Option?" with no keyboard-layout entry) and, for
option 5, the monitor, where `hinv` prints the same inventory. Saved as `11-serial-console-text-menu.txt`
(a rendering of the raw capture).

Are the screenshots trustworthy? They show what QEMU's CRIME and GBE models draw when the PROM's own draw
calls run. The zero-pixel match in section 4 shows the model draws exactly what the PROM's data and code
specify for the menu, in indexed-colour mode. It does not show what a real O2's GBE outputs: colour-map
gamma, monitor timing and `crt_option`, the hardware cursor (a red arrow here), and the missing hardware
below are all model facts (inferred). `hinv` lists no audio, network or SCSI node, so the PROM found none
of those devices in this model; the stock tune and the other screens that depend on them are therefore
unobserved. Pre-logo frames (before "Starting up") were not caught: the PROM reaches the dialog within
seconds of power-on under QEMU's instruction-count clock, and I polled once a second. Timing and any
animation are unmeasured (unknown).

## 3. The assets: where, what format, how to decode

The firmware segment is 0x5fffc bytes at flash offset 0x9200 of the image (name `firmware`, version
4.18, type 3). The chips reading (`platforms/ip32/prom-software.md`) gives the segment header and
the load map; I confirm it and add the part below.

### 3.1 Memory map of the firmware segment (observed)

Three chunks, described by `{address, length}` records:

| Chunk | Run-time address | Length | File offset of the data | Record at file offset |
|---|---|---|---|---|
| text (includes the 0x40-byte segment header) | 0x81000000 | 0x48e70 | 0x00000 | 0x40 |
| read-only data and strings | 0x81048e70 | 0xb290 | 0x48e78 | 0x48e70 |
| initialised data | 0x81054100 | 0xbee0 | 0x54110 | 0x54108 |

So `file_offset = addr - 0x81000000` below 0x81048e70, `+ 8` up to 0x81054100, and `+ 0x10` above. Every
pointer I quote is a run-time address read from the code or from a pointer table; this mapping is what
makes the pointer and the bytes agree. Verified: all pointers in the font, icon and menu tables resolve to
data that decodes to the expected shapes (section 4).

### 3.2 Palette (observed from code, matches the screen)

The colour-map routine at 0x81030270 programs an 8-bit palette through the driver's "set colour" entry
(GBE colour map at +0x50000 of the GBE base, entry = r<<24 | g<<16 | b<<8). Values:

- 0 black, 1 red, 2 green, 3 yellow, 4 blue, 5 magenta, 6 cyan, 7 (240,240,240), 8 (127,158,191),
  14 (64,64,192).
- 9 and 10: the `pagecolor` environment variable if it parses, else (96,96,112): the console text-window
  background (observed in `04-command-monitor.png`).
- 0x14..0x20: a block of tinted pairs (e.g. 0x14 (85,85,213), 0x15 (128,128,255)); read from the routine,
  not exercised by any screen I captured.
- 0x23 (42,42,42), 0x24 (85,85,85), 0x25 (128,128,128), 0x26 (170,170,170), 0x27 (213,213,213): the grey
  ramp for bevels and button faces.
- 0x30 (255,255,0) tagline yellow, 0x31 (75,0,131) logo purple, 0x32 (95,95,146) shadow.
- 0x33 (85,85,85), 0x34 (198,113,113), 0x35 (113,198,113), 0x36 (142,142,56), 0x37 (113,113,198),
  0x38 (142,56,142), 0x39 (56,131,131), 0x3a (170,170,170): icon colours.
- 0x60..0xff: a 160-step ramp, `r = (0x5f0000 + 0x8199*i) >> 16`, `g = (0x5f0000 + 0xb800*i) >> 16`,
  `b = (0x8f0000 + 0xb333*i) >> 16`, i = 0..159, from (95,95,143) to (175,209,254).

### 3.3 Background gradient (observed, zero differences)

The routine at 0x810461a0 fills each scanline with one palette index: `step = 0xa00000 / (1024 - 1)`;
index = `0x60 + ((1024 - y) * step >> 16)` for screen row y counted from the top, clamped at 0xff (the
PROM counts rows from the bottom; the top row would overflow to 0x100). About 6.4 rows per palette step.
Nothing is stored; it is computed.

### 3.4 Fonts (observed; four of them)

A runtime table of four 12-byte records is built by the routine at 0x81032834 (constants in the code),
at 0x810717d8: `{bitmap base, entry table, height u16, descent u16}`.

| Font | Bitmap base | Entry table | Height / descent | Use |
|---|---|---|---|---|
| 0 | 0x8105b970 | 0x8105ca0c | 17 / 4 | console text: fixed 9-pixel pitch, 17-pixel lines. At least 189 entries (0x21..0xdd). |
| 1 | 0x8105cffc | 0x8105d054 | 20 / 4 | box-drawing pieces (corners, bars); I infer these draw the `Esc` keycap outline in `09-run-diagnostics.png`. Not rendered. |
| 2 | 0x8105d08c | 0x8105dfec | 23 / 5 | serif bold: menu labels, dialog titles, "WELCOME TO". 93 entries seen (0x21..); last code not pinned. |
| 3 | 0x8105e2e4 | 0x8105ea08 | 14 / 3 | sans: button captions ("Stop for Maintenance", "Cancel", icon captions). Entry decode as font 2; not pixel-compared. |

Entry for character c is the 8 bytes at `table + 8*(c - 0x20)`: `off u16` (halfwords from the bitmap base),
`w u8`, `h u8`, `xo s8`, `yo s8`, `adv u16`. The bitmap is `h` rows of `ceil(w/16)` big-endian halfwords,
most significant bit leftmost, **bottom row first**. To draw at pen (x, baseline y): left = x + xo, bottom
edge = y - yo, advance the pen by `adv`. For font 0 the baseline sits at `line top + height - descent`.
Space (0x20) has no bitmap, only an advance.

Checks: 36 distinct console glyphs matched the screenshot with zero difference; all six menu labels
(font 2, black, pen x 210, baseline 164 + 75 k) match with no stray pixels.

### 3.5 Icons (observed, pixel-exact)

Ten layered icons, found by scanning for the object shape (no other object of this kind exists): six
menu icons (0x81057498 start system, 0x810578a0 install, 0x81057bd4 diagnostics, 0x81057f70 recover,
0x81058320 command monitor, 0x81058630 keyboard) and four dialog icons (0x81057234 remote tape,
0x81056520 remote directory, 0x81055e54 local CD-ROM, 0x81056a54 local tape).
Object: `{width, height, x offset, y offset (signed), layer list pointer}`, 5 words. A layer list is
24-byte records `{colour index, x, y, w, h, bitmap pointer}`, ended by a record whose bitmap pointer is 0.
Each layer is a 1-bit stipple in the same bitmap format as a glyph, painted in list order in its colour
index. x is from the left edge; y is **up** from the icon's bottom edge. The drawing routine is at
0x810486c0 and the button that centres an icon is at 0x8103d798 (offset `(box - size + 1) >> 1`).

Checks: the six menu buttons (50x50) match inside the zero-difference menu render. The four 80x80 dialog
icons agree 100% (1848, 1795, 1285 and 1099 layer pixels) with `07-install-system-software.png` at the
centring above; the dialog frame and captions were not rebuilt.

Button frame (inferred from 0x8103d798 and its tables, confirmed by the render): face 0x26, then four
nested one-pixel rings. Bottom and right use colour bytes at 0x8105f5e0 (0x23, 0x24, 0x25, 0x25), top and
left use 0x8105f5d4 (0x24, 0x07, 0x27, 0x27); top and left draw last. The toolkit's y axis points up.

### 3.6 Logo (observed, pixel-exact)

- The O and the 2: one run-length image, 494 x 237, at **file offset 0x5ed14** (run-time 0x8105ed04),
  1095 bytes. Rows are bottom-first (the 2 comes out upside down otherwise). Each row is alternating
  gap/run byte lengths starting with a gap, summing to the width; a zero byte is a zero-length run, so
  runs over 255 use 255, 0, remainder (inferred from the decoder at 0x81048780; no row in this image
  needs it). Drawn twice: colour 0x32 at (540, 722), then colour 0x31 at (530, 708) (top-left, screen
  coordinates). I found the data by scanning, not through its pointer.
- "Silicon Graphics Computer Systems": 33 glyph indices at 0x8105ffbc (ends 0xff), 8-byte entries
  `{off u16, w, h, xo, yo, adv u16}` at 0x8105ff24, bitmap pool at 0x8105fc90 (halfword offsets), same
  bitmap format as fonts. Colour 0x30, pen (670, baseline 975). The routine is 0x810488d8. The glyphs
  are upright; the italic look comes from the stored shapes.
- "WELCOME TO": the string at 0x810540b0 (letters separated by runs of spaces) in font 2. Colour 0x32 at
  (155, 831) under colour 0x31 at (150, 825) (baseline). The drawing routine is 0x81048a10.
- `sgilogo` and the screen height gate the logo: the window-system setup at 0x8103caa0 sets a "no big
  logo" flag if `sgilogo` starts with `n` or the screen is under 700 lines (inferred from the decompile).
  I only ran 1280x1024.

### 3.7 Menu structure and strings (observed unless marked)

- Strings in read-only data: "System Maintenance Menu", "Option?", "Install System Software",
  "Run Diagnostics", "Recover System", "Enter Command Monitor", "Select Keyboard Layout", "Starting up
  the system...", "Stop for Maintenance", "To perform system maintenance instead, press <Esc>",
  "Press <Esc> to return to the menu.", "Unable to continue; press <enter> to return to the menu:",
  "Command Monitor.  Type "exit" %sto return to the menu." and the dialog titles.
- The six menu records are built at run time by 0x810123f0 into 0x81060c50: `{label, handler, flags,
  icon}`; the labels are at 0x8104b644, 0x8104b654, 0x8104b66c, 0x8104b67c, 0x8104b68c and 0x8104b6a4 (in menu order). Digits `1`..`5` select; in the install and recovery dialogs the key handler at 0x810136d4 also
  looks up a button by a lower-case letter (inferred, not exercised). Esc is "cancel" (observed).
- Layout (menu): button column x 150, tops 129 + 75 k, labels at x 210 baseline 164 + 75 k, k = 0..5.
  The code computes positions from window fields I did not resolve, so these are **measured from the
  screenshot** and then confirmed by the zero-difference render (inferred as constants).
- Dialogs: 80x80 icon buttons at x 456, 552, 648, 744 (pitch 96), top 271, captions in font 3; the frame
  was not decoded.

### 3.8 Small mono bitmaps and the pointer (not decoded)

A five-entry `{pointer, w, h}` table at 0x8105f57c (6x20, 12x23, 11x20, 4x20, 22x22) and the red mouse
pointer are bitmaps I did not render. I believe the 22x22 one is the hourglass in "Starting up the
system..." (inferred, not verified). The pointer in the screenshots is QEMU's GBE hardware cursor; where
the PROM keeps its shape is unknown.

### 3.9 Sound (observed in code; nothing rendered)

- `.play <tune #>` is a hidden monitor command (handler 0x81039930) and the same routine, 0x81000994,
  plays tunes at boot. The dispatch at 0x81000848 calls it with tune 0 for start reasons 0 and 1 (power-on
  and reset, then autoboot and the menu) and tune 1 for reasons 3, 4 and 5 (halt, power-off, restart
  messages). Inferred from the code path; not heard.
- 11 tunes. A jump table at 0x81049414 holds 11 stubs, each loading a descriptor array and a voice count
  (tune 0: 0x81054ab4, 7 voices; tune 1: 0x810544f4, 5 voices; others between 0x81054394 and 0x810549d4).
- A voice is 32 bytes: `{delay length N, frames, start frame, excitation amplitude (float), loss,
  filter a, filter b, gain (floats)}`. The renderer at 0x81001368 runs a delay line of N samples,
  initialised with noise from a linear congruential generator (`s*0x41c64e6d + 0x3039`, in 0x81000e08), with
  a two-tap filter and the loss factor on each pass, and mixes into a 32-bit stereo buffer. This is a
  plucked-string (Karplus-Strong style) voice; that name is mine.
- Tune 0 as stored: seven voices, each rendering 88200 frames (2 s at 44.1 kHz, inferred rate), starting
  every 6013 frames (about 136 ms), delay lengths 168, 112, 133, 112, 125, 112, 83 (about 262, 394, 332,
  394, 353, 394, 531 Hz: a rising C-major-ish arpeggio), loss 0.9914 to 0.9963. Output is sent to the MACE
  audio ring (0x1f30xxxx). The `volume` variable (default 80) sets the output attenuation (`0x11 - volume/0x11`, via 0x81001590).
- So there is no sample to cut out. A WAV needs either a port of the synthesiser or a capture of the MACE
  audio output while the stock PROM runs.

## 4. Pixel comparison (observed)

`prom-assets/render-menu.py IMAGE [REFERENCE.png]` (PEP 723, numpy and pillow, about 160 lines) reads the
PROM, rebuilds the palette, gradient, logo, tagline, "WELCOME TO", six buttons with icons and six labels
at the measured positions above, and writes `rendered-menu.png`.

Result against `03-menu-reference.png` (QEMU screendump, 1280x1024, ignoring the 16x22 corner that holds
the pointer): **0 differing pixels of 1 310 720**, for both `ip32prom.image` and the raw seed.
Progress to there, for honesty about what was fitted: glyph decode was confirmed pixel by pixel first,
then icons (65 to 100% layer agreement before the +0x10 data-chunk shift and bottom-up y were found),
then a 713-pixel residual from missing palette entries, and the final script is exact. Positions were
fitted to the reference, not derived from layout code, apart from the shadow offsets (+10, +14, same as the
code's constants), the button bevel tables and the icon centring formula, which come from the code.

Not compared: the "Starting up" dialog, install and recovery dialog frames and captions, the command
monitor window, the text window frame, the `Esc` keycap and the mouse pointer.

## 5. Tooling notes (what each existing tool did and where it fell short)

- `tools/launcher run prom`, `screendump`, `qmp`, `console`, `logs`: worked as documented. The run needs
  `password-clear-input`, and `--firmware` must lie under the mounted assets root (an out-of-tree path
  is refused; I used `--assets-root` with a scratch directory holding `assets/firmware/`).
- `tools/prom-banner`: reads the banner (offset 0x69384) of `ip32prom.image`; no segment or asset
  support, which is all it claims.
- `tools/promgen-unpack`: "no promgen64 header found" on the O2 image. Expected: the O2 uses `SHDR`
  segments, not promgen64.
- iris-prom (a local iris checkout's `iris-prom` directory): I read it but did not run it; the host has no cargo
  and building needs the iris container, which I judged too heavy for a spike. By source it handles the
  installer header (`PROM`), version-six containers and nested promgen segments, and has no `SHDR` or
  chunk-map knowledge (`grep` finds neither). `iris-prom extract --segment firmware` on an O2 image
  therefore cannot succeed as written (inferred from source, not run).
- `tools/launcher disasm build --object firmware.seg --base 0xffffffff81000000`: worked (93 971
  instructions, 1 549 functions, about 40 s). Two problems. It wrote `docs/analysis/firmware.seg-work/`
  into the Launcher worktree (I deleted that; it was untracked), and it treats the file as one flat blob, so
  rodata and data addresses are off by 8 and 0x10 (3.1). Text addresses are right.
- `tools/object-analyze --workspace DIR --object firmware.seg --base 0xffffffff81000000 --decompile-all`:
  worked in about 1 minute (909 of 1 549 functions decompiled). Function boundaries are partial (the menu
  builder at 0x810123f0 sits inside a larger Ghidra "function"), call targets print as
  `func_0xc00000001100...` (low 32 bits of the address with a 0xc000... prefix), and data references
  use the flat addresses, so every pointer into data needs the section 3.1 correction. The decompile was
  still enough to read the toolkit.
- Neither helper knows a three-chunk load map. A proper loader (a Ghidra loader or a flat map with gaps)
  would remove the 8 and 0x10 mistakes for every future reading.

## 6. For the retools PROM toolkit

Input: an O2 flash image (optionally behind the 0x100-byte `PROM` installer header).

1. Segments: `SHDR` at +8 of each 0x100-aligned segment; length at +0xc, name length at +0x10, name at
   +0x14, type at +0x12. The art lives in segment `firmware` (type 3).
2. Load map: records `{address, length}`: first at +0x40 (data from +0), each next 8 bytes before its data
   at (previous data + previous length). Chunks and the +8 / +0x10 shifts: table in 3.1.
3. Palette: parse the calls in 0x81030270 (index, r, g, b) or hard-code the table in 3.2; indices 0x60..0xff
   are a formula.
4. Background: formula in 3.3.
5. Fonts: the four records at 0x810717d8 (stored in code, so a toolkit needs the constants from 0x81032834
   or a signature scan). Entry and bitmap rules in 3.4.
6. Icons: object and layer rules in 3.5. Locate by scanning data for `{w, h, ox, oy, ptr}` whose pointer
   starts a run of valid 6-word layer records ending with a zero bitmap pointer; ten objects exist.
7. Logo run-length image: rule in 3.6; locate by scanning for rows that sum to a constant width (found
   by scan at file offset 0x5ed14, 494 wide).
8. Glyph strings: 8-byte entries, pool, index list in 3.6.
9. Strings: C strings in rodata at the true (not flat) addresses; env defaults table at 0x810552f4 per
   the chips reading.
10. Tunes: jump table at 0x81049414, voice arrays and the 32-byte voice layout in 3.9.

Verification for the toolkit: decode, compose as in `render-menu.py`, compare with `03-menu-reference.png`.
Needed constants not yet extracted programmatically: the menu positions (3.7), the logo and tagline
positions (3.6), and the font table, all currently measured or read by hand.

## 7. What a 1:1 clone still needs

- Layout derivation. Positions for the logo, tagline, buttons and dialogs should come from the toolkit's
  rules, not from screenshots; the code derives them from root-window fields I did not resolve (the
  routine at 0x81048a10 and the window system at 0x8103c068 and 0x8103d148). Other resolutions
  (the `<700 lines` branch, `monitor`, `crt_option`) will lay out differently and were never run.
- The other screens. Dialog frames (0x8103c818, 0x8103c2d0), the captions in font 3, the hourglass, the
  `Esc` keycap, the text-window frame and scroller, the `Done`, `Continue`, `Cancel`, `Install`/`Accept`
  buttons with their return-arrow glyph, and the greyed state. Button press, hover and focus drawing:
  not seen, because the model ignored clicks.
- Behaviour. The autoboot wait and the `<Esc>` window (timing unmeasured), what Start System and Recover
  do, how input is routed (the key handler at 0x810136d4 and the mouse and pointer dispatch at 0x8103d148
  were read only in part), selection by letter in the dialogs, key repeat, the keyboard-layout dialog (blank in this
  model, never seen), the `NoAutoLoad` message path, what the `diskless` flag does to the menu.
- Timing and animation. Nothing was measured: how long each screen stays, whether the hourglass animates
  (I saw only still frames), cursor blink rate (a green block cursor blinks in the text windows, rate
  unknown), and the order and pacing of power-on drawing before the "Starting up" frame.
- Sound. Port the synthesiser (0x81000e08 excitation and 0x81001368 filter loop, the final scaling and
  the volume path through 0x81001590) and check the rendered samples against a capture of the stock PROM's
  MACE audio output. The sample rate, channel layout and the exact output conversion are inferred, not
  checked. QEMU has an O2 audio model (see `o2-audio-functional-20261029.md`) that could capture it, but
  `hinv` here shows no audio node, so the PROM may not play in this model without extra work (unknown).
- Real hardware. The reference is a model's drawing. The real GBE colour path, monitor timings and the
  hardware cursor were not compared, and a physical O2 was not used.

## Provenance

Everything here comes from the shipped 4.18 PROM image and a QEMU run of it. I read the disassembly and a
Ghidra decompile; no non-public source was used, and `refs/irix-source/` and the restricted software store
were not opened. The existing chips reading (`platforms/ip32/prom-software.md`) was the starting point for
the segment layout, the environment and the command table. Names above are mine or are the strings the
PROM prints; nothing is copied from SGI source. No code was added to shoji; the one script kept is
`prom-assets/render-menu.py`.
