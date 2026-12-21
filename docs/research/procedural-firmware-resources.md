# Generating the PROM resources in code: what SGI stores, what the scene does, what to build

Research note, 2026-12-20. No firmware code was written or changed. Every claim carries one of four ratings:
**established** (read in the instructions in full, by this repository or by a reverse-engineering page that says so),
**observed** (a measurement or run, including the ones made for this note), **inferred** (follows from established or
observed facts) and **unknown**. Where a fact comes from a reverse-engineering page that read public PROM source rather
than a PROM image, the table says so in its basis column and the rating is at most **inferred**: this note did not
open the IRIX source tree, `refs/irix-source`, `assets/` or any SGI image. Sizes marked "computed" are arithmetic on
addresses and ranges that are committed in this repository or in the reverse-engineering pages, not a new measurement
of an image.

Citations: `shoji` = this repository at `6dcfc91b`. `chips` = the reverse-engineering repository `chips` at
`06dee598cbba65afd929fcd7aa39924b4b1ca396` (`origin/main` on 2026-12-20), pages under `platforms/`.

## Answer

- SGI's own PROMs do not all store their sound. The O2 (4.18) and the Indigo2 (5.3 Rev E) synthesise their start-up tune
  at power-on from 32-byte voice records, with a plucked-string (Karplus-Strong) model: no sample, about 2 KB of data
  for all eleven O2 tunes. The Indy (5.3 Rev B10) and the Octane (4.17) store 4-bit adaptive-differential audio instead:
  about 98 KB for the Indy's three tunes and 31.9 KB for one Octane tune. So the model for our firmware is not
  exotic: the stock O2 PROM already is "a synth and player running in the firmware".
- The graphics are stored, not computed, except the background gradient, the palette and the gamma ramp, which are
  formulas. Fonts are 1-bit bitmaps with an 8-byte entry per glyph, the logo is one 1,084-byte run-length image,
  the icons are layered 1-bit stipples. The O2 holds 30,075 bytes of such data (7.6 percent of its RAM image). The
  Indy and Octane PROMs use the same toolkit (established from their routines; the Indigo2's is inferred from
  the Indy's lineage); their data sizes are not measured here. The Origin 200/2000 and Origin 300 family PROMs are text-only and hold no such assets.
- Tables are mixed. CRC tables, the character-class table, a gamma ramp and the palette are computable exactly. The
  4-bit audio step table is not: no simple formula reproduces it (measured below). Keyboard layouts and
  strings are content, not computable.
- The earlier note framed procedural generation as a build-time job, rendering sound on the host. That is the opposite
  of what is wanted and of what the stock O2 PROM does. It also said Shrinkler has no licence. It has one, and a
  permissive one (below).
- Recommendation in one line each: port the stock plucked-string voice and generate the tunes from note lists; draw
  the logo and icons from path and primitive programs and the fonts from stroke programs on the pixel grid, each only
  if it passes a pixel gate against the converted original (below); compute the CRC and class tables at start-up,
  without tables where possible; keep the palette and gradient formulas; use neither Shrinkler nor upkr for
  resources, and decide between them and LZMA only for the remaining code and text, by measurement.

## Part 1. How SGI's PROMs produce each resource today

### 1.1 Which PROMs, and where the facts come from

| PROM | Image | Facts from |
|---|---|---|
| Indy (IP24) | 5.3 Rev B10, 070-9101-011, 524,288 bytes, code ends at flash offset `0x4a8a0` | `shoji` `ip22/prom/README.md`, `docs/research/specs/spec-ip24prom-*.md`; `chips` `platforms/ip22/boot-chime.md`, `prom-software.md` |
| Indigo2 (IP22) | 5.3 Rev E, 070-1367-012, 524,288 bytes | the same, and `chips` `platforms/ip22/boot-chime.md` |
| O2 (IP32) | 4.18 firmware segment, 393,184 bytes in RAM | `shoji` `docs/research/spike-prom-assets.md`, `ip32/prom/firmware/assets.d/`, `ip32/prom/firmware-modules.json`, `docs/research/specs/spec-fw-audio-chime.md`; `chips` `platforms/ip32/prom-assets.md` |
| Octane (IP30) | 4.17, 879,312 bytes | `chips` `platforms/ip30/prom-boot-tune.md`; `shoji` `docs/research/specs/spec-ip30prom-m.md` |
| Origin 200/2000 (IP27) | CPU PROM 6.156, 908,752-byte payload | `shoji` `ip27/prom/data.txt` (read with `tools/pack/datamap.py report`) |
| Origin 300 family (IP35) | CPU PROM 6.210, 1,476,264-byte payload | `shoji` `ip35/prom/data.txt` |

The reverse-engineering page for the Indy and Indigo2 chime says its facts come from the public IRIX 6.5.7 PROM source
and from images; the rows below say which. That is a fact about that page, not something re-read here.

### 1.2 Sound

| PROM | What it is | Data size | Code | Rating and basis |
|---|---|---|---|---|
| O2 4.18 | Synthesised. 11 tunes, each 4 to 7 voices of 32 bytes: delay length, sample count (88,200 in every voice), start offset, then four to five single-precision floats (peak, loss, two filter weights, all-pass coefficient). A noise burst fills a delay line, then a two-tap filter and an all-pass stage run for 88,200 samples per voice and the result is summed into a 32-bit stereo buffer. Tune 0 plays at power-on and reset, tune 1 at halt, power-off and restart | 64 voice records x 32 = 2,048 bytes (computed from the `audio_tunes` range `0x81054394`..`0x81054b94`); tune 0 alone is 7 x 32 = 224 | synth routines 120 + 1,376 + 552 = 2,048 bytes (noise fill 1,376, one voice 552, tune builder 120; computed from `firmware-modules.json`); the whole audio module with codec power-up is 4,500 bytes | established: algorithm and record layout, read in full and reproduced under an instruction-level emulator (`spec-fw-audio-chime.md`). Unknown: the noise generator's first seed is stale stack contents, so the stock noise is not reproducible from the image; the output sample rate (44.1 kHz inferred from 88,200-sample voices lasting 2 s) |
| Indigo2 5.3 Rev E | Synthesised, the same model: start tune 7 rows, stop tune 5, bad-graphics tune 18, 32 bytes each at image offsets `0x5dba4`, `0x5dc84`, `0x5dd24` | 30 x 32 = 960 bytes (computed; the three offsets are contiguous) | not sized | established for offsets and record size (image read by the `chips` page); inferred for play lengths 85,000, 80,000 and 132,300 frames (PROM source). Same unseeded noise state |
| Indigo2 5.1 Rev B | Sampled: three 4-bit adaptive-differential tunes | 43,746 + 27,350 + 16,319 = 87,415 bytes (computed from the stored length words) | not sized | inferred (`chips` page, software expectation) |
| Indy 5.3 Rev B10 | Sampled, three tunes, 4-bit codes, two per byte, high nibble first, a common IMA-style adaptive decoder with its own arithmetic. The decoder runs from a RAM copy, with its tables copied to RAM first | tunes decode to 92,150, 74,460 and 30,200 frames (44.1 kHz inferred), so 46,075 + 37,230 + 15,100 = 98,405 bytes (computed; 45 percent of the 218,976-byte data area after the code, 18.8 percent of the whole part). Step table 89 words = 356 bytes, index table 16 words = 64 bytes, at flash offsets `0x55954` and `0x55914` | decode loop about 72 bytes at `0x3408`..`0x3450` for the 5.3 B10 image (`chips` page); the player routine at `0x32cc` | established: decoder and table sizes (`spec-ip24prom-y.md`). Inferred: frame counts (RE page, assets) and rate |
| Octane 4.17 | Stored 4-bit codes decoded into 16-bit samples, high nibble first, each stored twice (left and right) after a shift left of 8. Tune 0 is 31,941 bytes of codes; the other tunes' sizes are not known | 31,941 bytes for tune 0 (established, length word at `0x1fcab488`); tunes 1 and 2 unknown | decoder `0x1fc34f78`..`0x1fc35130` = 440 bytes (computed) | established for size, layout and the register sequence. Unknown: the decoder's arithmetic family (the page says "4-bit stored tune", not which codec); real duration (2.252 s at 32 kHz is inferred); whether the boot-tune check can pass on hardware |
| Origin 200/2000, Origin 300 family | No audio code found in the held reading or the data maps | none | none | unknown. Absence is not shown: the Fuel and Tezro have audio hardware and their PROM-time behaviour is not read |

What the plain list means for us: the O2 and Indigo2 stock chime is ours to port nearly as is. The Indy and Octane
chimes are recordings, and a generated replacement is a different sound, not a smaller copy of the same one.

### 1.3 Fonts, logo, icons and boot graphics

All of the PROMs below with a graphical console draw through one small toolkit. The routines are the same shape on
every machine that was read: a font table of glyph entries (8 bytes: halfword offset, width, height, two signed offsets,
advance), a 1-bit bitmap blit, a layered-icon draw, a run-length logo draw, a tagline drawn from a glyph index list,
and a per-scanline gradient fill.

| Item | O2 4.18 (established, `chips` `prom-assets.md`, `spike-prom-assets.md`) | Indy 5.3 B10 | Octane 4.17 | IP27, IP35 |
|---|---|---|---|---|
| Palette | Code, not data: 41 explicit entries plus a 160-step ramp from three running sums (`0x5f0000 + 0x8199 i` and so on). Zero stored bytes | not read | not read | none |
| Background | Computed per scanline, one palette index per row: `0x600000 + y * 0xa00000/(H-1)`, shifted 16. Zero stored bytes | routine at flash `0x492b0` has the same shape: step `0xa00000/(H-1)`, colour from `0x600000` (established, `spec-ip24prom-p.md`) | routine `0x8e140`, constant written `0xa0000` in the page (not reconciled with the O2's `0xa00000`) (established; observed) | none |
| Fonts | 4 fonts, 1-bit, bottom row first: font 0 (9 by 17 console text, 190 entries) 4,252 bytes of bitmap + 1,520 of entries; font 1 (7 box and key-cap pieces) 88 + 56; font 2 (23-pixel serif bold, 95 entries) 3,936 + 760; font 3 (14-pixel sans, 95 entries) 1,828 + 760. Total 13,200 bytes (computed from the `gfx-fonts` range and entry counts) | same glyph-record shape (8 bytes) and font array of 12-byte entries (`spec-ip24prom-p.md`, established); font data sizes **unknown**, not measured | same glyph shape; font entries are 24 bytes in the table (`spec-ip30prom-m.md`, established; observed); sizes **unknown** | none found in the CPU PROMs. The base I/O PROM has a glyph-table text layer (`spec-io6prom-h.md`), not sized |
| Logo | One run-length image 494 by 237, 1,095 bytes, drawn twice (shadow and body); rows alternating gap and run lengths | run-length draw routine at `0x48e00` (established); image size unknown | run-length draw at `0x91a58` (established); image size unknown | none |
| Tagline "Silicon Graphics Computer Systems" | glyph pool 660 bytes + 19 entries x 8 = 152 + index list 33 bytes = 845 (the `gui_tagline` range is 847) | pool `0x7f530`, entries `0x7f7c4`, list `0x7f85c`: gaps of 660 and 152 bytes, the same as the O2's (inferred from the address gaps; contents not compared) | list `0x9fcd6ab8`, entries `0x9fcd6a10`; draw routine `0x91c10` (established) | none |
| Icons | 10 layered icons, 6 menu icons (50 by 50 buttons) and 4 dialog icons (80 by 80); each layer a 1-bit stipple in a colour index; 11,636 bytes (computed from `gui_icons`) | not read | not read | none |
| Other bitmaps | cursor 128 bytes, dialog marks 344, tab-pane bitmaps 788 (computed from `assets.d`) | not read | not read | none |
| Boot art of ours | the "SHOJI powered" badge is three 1-bit run-length masks, 978 bytes, already drawn by code (`docs/designs/prom-boot-art.md`) | not built | not built | not built |

O2 total, computed from `ip32/prom/firmware/assets.d`: tunes 2,048 + cursor 128 + fonts 13,200 + logo 1,084 + icons
11,636 + dialog marks 344 + tagline 847 + tab bitmaps 788 = **30,075 bytes**. The 1,696-byte SCSI sequencer program
the same file copies is chip microcode, not a resource this note can generate. Today `build.rs` copies all of it out of
the user's SGI image at build time, which is what a from-scratch image has to stop doing.

Observed (the O2): a menu rebuilt from the decoded fonts, icons, logo and formulas matched a stock 1280 by 1024 screen
dump in 0 of 1,310,720 pixels (`spike-prom-assets.md`, section 4). That script is the existing pixel gate.

Unknown, not measured by anyone here: how well the font and icon bitmaps compress with a general packer (the earlier
note cited a vendor figure of 30 to 70 percent of original size for 4-bit anti-aliased fonts, which is a different
kind of font), and the Indy's and Octane's asset sizes.

### 1.4 Tables

| Table | Where and how big | Stored or computed in the stock PROM | Rating |
|---|---|---|---|
| Character class (ctype) | O2 `0x8105f200`, one byte per character, index c+1; Indy `0x7eef0` | stored, about 257 bytes | established |
| CRC-8, Dallas 1-wire | O2: computed by a bit-at-a-time routine `0x8100354c`, polynomial `x^8+x^5+x^4+1`, xor `0x8c`. IP27: 256-byte table at flash `0xd9620`. IP35: a table-driven CRC over 8 bytes with a 256-byte table at `0x163bb8` (polynomial not stated) | O2 computed; IP27 and IP35 stored | established (`spec-fw-env.md`, `spec-ip27prom-h.md`, `spec-ip35prom-f.md`) |
| CRC-16 | IP27: parity-nibble table at flash `0xd9720`. IP30: reflected, polynomial `0xa001`, with a parity-word table in the data | stored (16 entries is inferred from the nibble index; size not stated) | inferred |
| CRC-32 | IP27: reflected table at data + 28,776 in the PROM's data segment, state at +30,176 | stored (1,024 bytes by construction; the size is inferred, the page does not state it) | inferred |
| 4-bit audio step and index tables | Indy: 89 words (356 bytes) and 16 words (64 bytes) | stored, copied to RAM before use | established |
| Gamma ramp | O2 GBE: 256 entries `v<<24 | v<<16 | v<<8` written in a loop (`0x8100d1ac`) | computed (an identity ramp) | established |
| Keyboard maps | O2: 142-halfword scancode map, 12-byte key records with four strings each, 19 layouts | stored; this repository already holds them in Rust source (`keyboard_ps2_layouts.rs`, about 21 KB of source) | established |
| Strings (messages, environment defaults, command names) | IP27 104,589 bytes (11.5 percent of the payload), IP35 173,564 (11.8 percent) | stored | observed (`datamap.py report`) |
| Records and numeric tables, all kinds together | IP27 51,512 bytes (5.7 percent), IP35 113,039 (7.7 percent) | stored | observed (`datamap.py report`; an upper bound for numeric tables, since the class holds every non-text, non-pointer, non-zero byte) |

The remaining bytes of the two big PROMs are code (IP27 40.9 percent, IP35 29.9 percent), the base I/O monitor's gzip
stream (IP27 344,599 bytes, 37.9 percent; IP35 656,023, 44.4 percent), code-pointer tables (2.9 and 2.2 percent) and
zero fill. None of that is a resource in this sense.

Not candidates for generation, whatever the technique: message strings, the environment defaults, the keyboard
layouts, the SCSI sequencer microcode, the monitor gzip stream.

## Part 2. State of the art, as of 2026-12

Everything here was checked against the repository, release page or API on 2026-12-20 unless marked otherwise.

### 2.1 Tiny synths and players

| Synth | Licence | Last push / latest release | Size claim | What it is |
|---|---|---|---|---|
| Sointu, `vsariola/sointu` | MIT | push 2026-12-06; release 0.6.0 on 2026-03-12 | README: a "fairly capable synthesis engine can already be fitted in 600 bytes (386, compressed), with another few hundred bytes for the patch and pattern data"; the sizecoding.org table lists 562 bytes for one note and one instrument (second-hand, a search result, not opened) | Fork and evolution of 4klang. A bytecode virtual machine does the work. Targets 386, amd64 and WebAssembly; a pure Go interpreter exists. The change log's unreleased entry adds a per-row WebAssembly export. No ARM, MIPS, Rust or `no_std` |
| 4klang, `gopher-atz/4klang` | MIT (GitHub licence field) | push 2025-10-05 | 4k intros; sizecoding.org table lists 620 bytes for one note and one instrument (second-hand) | The original; x86 assembly built with YASM. Source and VSTi |
| Oidos, `askeksa/Oidos` | zlib/libpng (`LICENSE.md`) | push 2026-03-07 | README: reverb adds about 100 bytes, panning 10 to 30 | Additive synthesis for 4 and 8 KB intros. Precomputes and caches each tone. The player is x86 assembly (`player/oidos.asm`); the repository also has Rust crates (`synth`, `rust_example`) whose scope was not read |
| WaveSabre, `logicomacorp/WaveSabre` | MIT | push 2025-06-12 | README: for 64K intros | C++ with a VST toolchain; Windows |
| Clinkster | not found | n/a | sizecoding.org lists 590 bytes (second-hand) | FM synth by the Oidos and Shrinkler author, distributed as a zip. No licence turned up: do not use |
| Bytebeat and floatbeat | public formulas | Lovebyte 2025 had a bytebeat compo; one entry, MUZAK58 (Lovebyte 2024), is reported at 58 bytes | | The sound is one expression of a running index. Fits 1 KB intros, not a chime with a plucked-string character |

Findings: I found no newer 1k, 4k or 8k intro synth that is open source and smaller than Sointu. The search was not
exhaustive (Pouet and Demozoo were not crawled). None of these has a MIPS or `no_std` Rust player.

What a port to `no_std` Rust on MIPS involves:

- A Sointu or 4klang style VM is a patch in bytecode plus about 20 unit types (oscillator, filter, envelope, delay,
  panning and so on). It would be written fresh in Rust from the documented unit semantics; the x86 and WebAssembly
  back ends are not reusable on MIPS. Licences allow this (MIT) with the notice kept.
- `core` has no `sin`, `exp` or `powf`. The `libm` crate (MIT, version 0.2.16 on 2026-03-17) supplies them in pure Rust;
  its repository is archived and development moved into `compiler-builtins`. A table-free alternative is an integer
  recurrence for sine and a shift-and-add exponential.
- Float results are bit-identical between a big-endian and a little-endian build only if the operation order is fixed
  and no fused multiply-add is generated; Rust does not fuse by default. Integer fixed-point sidesteps the question and
  needs no floating-point unit state at boot: the Indigo2 player clears the FPU enable and cause bits before its noise
  step because nothing used the FPU earlier (the `chips` page's reading of the PROM source).
- Rust 1.82 allows floating-point arithmetic in `const fn`, but the release notes say the result may differ from run
  time and code must not rely on it. Tables meant to be bit-exact must be integer-only.
- The stock voice is small when written for size. A fixed-point voice (noise fill, two-tap loss filter, delay line
  and mix into a 32-bit buffer, written in C as a stand-in for Rust) assembled to **272 bytes** of MIPS III text at
  `-Os` and at `-O2`, big and little endian alike (observed: `mips64-linux-gnu-gcc -mabi=32 -march=mips3`). The stock
  noise fill plus voice is 1,928 bytes, unrolled four times with floating point. The 272 bytes leave out the mean
  removal and peak scaling the stock voice performs.
- Rendering strategy: the stock PROM renders the whole buffer (about 497 KB for tune 0) before the ring starts.
  Rendering into the 4 KiB ring from the existing 1 ms top-up loop needs only the delay lines (up to 168 words per voice;
  7 voices about 4.7 KB). That is how 4klang and Sointu play, and it removes the start-up delay the Indigo2 page notes.
  It changes the bus trace, so a stock-trace comparison needs a declared divergence.

A tracker replayer for stored samples (the Amiga and DOS replayers) does not apply: the samples are the thing we are
trying not to store. A chip-register replayer (a PSG or SID register stream into a chip emulation) is procedural but
needs the emulation, which is larger than the voice above.

### 2.2 Fonts and logos in size-coded work

What exists, with sizes where the source gives one:

| Technique | Source and size | Fit for a 9 by 17, 14 or 23 pixel bitmap font |
|---|---|---|
| Stroke fonts (Hershey family) | smolhershey, BSD-2, 2024: renderer 188 bytes on Cortex-M4, 250 on RV64, 381 on amd64 (README, `-Os`); font tables average 7 KB per face, 2.5 KB for the smallest bundled. The Hershey data may be used for any purpose if the acknowledgement text ships with it and it is not converted into the NTIS format | Poor at small sizes: a 7 KB face is not smaller than our four bitmaps. One project reported SSIM of only 0.18 to 0.36 against raster reference output and kept its raster font (second-hand, from the earlier note; not re-read) |
| Single polyline fonts | `minf`, CC0, 2024: 26 letters x 4 points x 2 coordinates x 2 bits = 52 bytes; the author disclaims legibility. A 7 by 9 grid font is under 1 KB for 73 characters (GearGenerator, licence not stated) | Shows the floor, not a usable face |
| Tiny pixel fonts, 3 by 5 | VGAtonic 4x6 font, MIT: 2 bytes per glyph, 96 glyphs, 192 bytes | A stored bitmap at the entropy bound for 15 pixels. Cannot represent the 23-pixel face |
| Signed distance fields from a few primitives | the rectangle-and-stroke letters in `rfdslabs/demoscene` (second-hand, from the earlier note, not re-read); Valve's 2007 signed-distance-field glyphs and Glyphy's arc approximation (both from search summaries, not opened) | Good for large logo shapes and soft effects; at 9 by 17 pixels, hinting decides legibility and distance fields give none |
| Rule-based glyph generators | ALICE-Font: skeleton and radical rules for CJK, stroke data about 150 KB | Wrong scale and wrong script; shows composition rules are workable |
| Parametric font programs | Metafont and Computer Modern: a font as a program with a pen and parameters | The oldest form of "font as code"; no tiny implementation to reuse, and its output needs a rasteriser and hinting |

Findings: I found no demoscene or size-coding source that reproduces a hinted Latin bitmap font at 9 to 23 pixels
from generator code at a size below the stored bitmaps, and none that gives a measured pixel-fidelity figure. The
accessible claims are code size for stroke renderers and data size for polyline tables. Two features of the SGI
data do help a generator: the console font is monospaced (advance 9 for every entry), and the entries above 0xa0
(Latin-1, inferred, roughly half of the 190) are largely accented variants of a smaller base set, so composition (base
glyph plus mark) could shrink the table before any stroke coding. That last point is a hypothesis to test.

Logos in size-coded intros are drawn as shapes: filled polygons or Bezier paths scan-converted, or distance-field
shapes with a threshold. For a one-bit, high-contrast mark such as the 494 by 237 italic logo, a handful of path
segments and a scanline filler fit well, and the output is a 1-bit mask, so a pixel gate can be exact except at
edges.

### 2.3 Tables computed at boot

- CRC-8, CRC-16 and CRC-32 need no table: a bit-at-a-time loop is a few instructions, and the stock O2 PROM already
  does it for CRC-8. A 256-entry table built at start-up costs about 8 shift steps per entry and 1 KB of RAM for
  CRC-32, which is not available before memory is up; before that point use the bit loop.
- The character-class table is a function of the character code (digit, upper, lower, space, hex, punctuation, control);
  it can be a function with no table, or a 257-byte table filled once in RAM.
- Palette, gradient and gamma are already formulas in the stock O2 code; keep them.
- The 4-bit audio step table (Indy) does not fall out of a formula. Measured here: I compared the 89-entry table
  against closed forms (`7 * 1.1^i` floored, rounded or ceilinged, and recurrences with a minimum step of 1) and found
  76 to 88 mismatches; a two-parameter exponential fit searched over the start value and ratio matched the first
  about 55 entries to within one count and then drifted by up to 175 at the tail. So that table stays data, at 178 bytes
  as 16-bit values, or is dropped with the sampled chime that needs it. (Search not exhaustive.)
- Float `const fn` is allowed since Rust 1.82 but not bit-exact guaranteed; build-time `const` integer evaluation
  is exact and is what the owner has called acceptable but weak. Use start-up code where exactness is cheap, and
  `const` integer tables only where RAM is not yet available.

### 2.4 Packers, and Shrinkler's licence

Shrinkler is usable. The earlier note said the repository has no licence; that is wrong. The repository root holds
`LICENSE.txt`, written by the author, Aske Simon Christensen (copyright 1999-2022). It permits anyone to "compile,
use, copy, modify, merge and/or distribute it, in whole or in part", on three conditions: source distribution carries
the licence text; binary distribution must not be misattributed; and the Amiga decrunch headers and their output are
unrestricted and need no attribution. It adds that the data decompression code (`ShrinklerDecompress.S`) has its own
licence inside the file. That file's header reads: "The code herein is free to use, in whole or in part, modified or
as is, for any legal purpose. No warranties of any kind are given." The GitHub licence field says "Other" because the
text is custom, not because it is absent. The README names no licence, which is how the earlier note missed it.

libdragon's MIPS port (`src/compress/shrinkler_dec_fast.S` and `shrinkler_dec.c`, by Giovanni Bajo) sits in a repository
under the Unlicense (GitHub licence field and `LICENSE.md`); the files carry no header of their own. The repository
is archived (last push 2026-09-14); the Unlicense dedication stands regardless.

| Packer | Licence (checked) | Decoder, measured here as MIPS III text | Decoder RAM | Notes |
|---|---|---|---|---|
| Shrinkler (libdragon fast assembly) | author licence above; port Unlicense | **656 bytes** (assembled, `-DN64`, big-endian; includes a PI-DMA wait that is N64 specific) | 1,025 contexts x 2 bytes = 2,050 bytes plus 16 | Best-ratio family; libdragon says it is "so slow that PI DMA is always faster". Reads the stream in 32-bit big-endian words, so a little-endian build needs a byte-load variant |
| upkr 0.2.3 | Unlicense (`UNLICENSE`, Cargo `license`) | **544 bytes** from the reference C unpacker at `-Os`, 592 with the bitstream variant; RISC-V assembly is about 80 instructions | 385 probability bytes | rANS, byte-oriented, so endian-neutral. README: ratio "on par with Shrinkler" (author's claim). Rust library and CLI; push 2025-07-16 |
| ZX0 | BSD-3-Clause (API); attribution needed | Z80 standard routine 68 bytes (README); no MIPS port; not measured here | none beyond the output | simplest format, lower ratio; compressor Salvador (zlib, with a CC0 match finder) is faster |
| LZMA as used today | n/a | 3,620 bytes big-endian, 3,952 little-endian (`docs/research/elite-packers.md`) | the dual-image design's budget | decoder runs 73 to 118 instructions per byte (same note) |

Size claim to flag: the two measured decoders are about a sixth of the LZMA decoder. Whether either beats LZMA on
ratio and decode time for our code and text is **unknown**. The existing comparison in `elite-packers.md` rejected a
context-mixing decoder for being 74 to 186 times over the cold-path allowance; Shrinkler is not that heavy, but its
instruction count per byte was not measured.

If the resources become generator code, none of this matters for them: nothing stored to pack. The packers apply to
the remaining code and strings.

## Part 3. Recommendation per resource

The rule used below: a generated resource ships only if it passes its gate against the **converted original** (the
stock data decoded to a plain form by a tool that reads the user's image, never committed, used only to judge). A
stored, packed bitmap is the baseline to beat, not an option to ship.

| Resource | Build | Size target | Quality gate against the converted original |
|---|---|---|---|
| Chime, O2 and Indigo2 | Port the stock voice as the synthesiser (already ported in `ip32/prom/firmware/src/audio_chime.rs`). Replace the voice-record table by a note list: for each voice a note, a start step and a tune-wide decay; derive delay length, the loss and the all-pass coefficient from the pitch with the textbook fractional-delay tuning. Use a fixed seed of our own for the noise burst | tune data under 100 bytes for all eleven tunes against 2,048 (computed); synthesiser code no larger than the stock 2,048 bytes | 1) with the stock 32-byte records and the stock seed, our synthesiser reproduces stock's samples bit for bit (the existing 31-case emulator comparison already does this). 2) The generated tunes match the stock render on: total length exact (tune 0: 124,278 frames); each voice's fundamental within 10 cents (by FFT peak); decay time within 10 percent; peak level within 1 dB; smoothed magnitude spectrum correlation at least 0.95. Waveform equality is not required, since stock's noise seed is stale stack contents. 3) A fit check: how many of the 64 stock records a note-and-decay formula reproduces to within the stock floats' rounding; if few, the data stay as records and say so |
| Chime, Indy and Octane | The same synthesiser, new tunes authored to the stock tune's measured properties. Drop the 4-bit decoder and its tables | removes about 98,405 bytes (Indy) and at least 31,941 bytes plus 440 of decoder (Octane); adds under 100 bytes of tune data | The stock tune is a recording, so the match is perceptual: duration within 5 percent (92,150, 74,460 and 30,200 frames at 44.1 kHz; Octane 63,882 voiced frames at an inferred 32 kHz); the strongest partials within 15 cents (needs the decoded stock tune analysed first: one analysis of an Indigo2 tune lists 261, 328, 392, 522, 661 and 785 Hz, and the Indy's own set is **unknown**); RMS level within 3 dB; no clipping; the owner listens. State plainly in the release notes that the sound differs |
| Chime playback | Render into the ring from the top-up loop instead of into a whole buffer first | a few hundred bytes of state | The ring's contents equal the whole-buffer render's, sample for sample; the bus trace differs and the divergence is declared |
| Palette, gradient, gamma | Keep the formulas (zero data) | none | 0 differing pixels on the existing menu comparison (`spike-prom-assets.md`, section 4) |
| Logo (494 by 237 mask) | Outline as a short list of path segments, scan-converted into the same fills the stock draw uses, in the logo colour and its shadow colour | data plus filler at or under 500 bytes against 1,084 (a smaller target is not claimed: the stored form is already a run-length code) | intersection over union at least 0.98 against the decoded mask, bounding box exact, no isolated pixels beyond 1 pixel of the converted original's edge; a drawn menu compared in the menu comparison with a tolerance of that edge band only |
| Tagline glyph strip (19 glyphs) | Same method as the logo, or fold into the font generator | under 400 bytes against 845 | per glyph intersection over union at least 0.9; advances exact |
| Fonts (4) | Stroke programs on the pixel grid: each glyph a short list of integer strokes (thick lines and arcs, drawn by Bresenham-style code), plus composition for accented glyphs; font 0 first, because it is monospaced with a fixed advance of 9. Not scaled outlines: at these sizes scaling needs hinting | font 0: under 12 bytes per glyph on average and 150 bytes of code against about 30 bytes per glyph stored (4,252 + 1,520 over 190 entries, computed). Treat any figure beyond that as unproven | per glyph: advance, bounding box and baseline offsets exact; intersection over union of ink at least 0.85, none below 0.70; all menu and monitor strings read back correctly by an OCR pass on a rendered screen; menu-region SSIM at least 0.98 against the stock screen dump. If font 0 fails, report the measured numbers and the packed-bitmap size so the decision is the owner's, with data |
| Icons (10, 11,636 bytes) | Draw-call lists (filled rectangles, ellipses, lines, stipples) in the stock colour indices, written fresh as clean drawings of the same subjects | under 150 bytes per icon against about 1,160 stored | same colour-index set; silhouette intersection over union at least 0.90 at the stock size; SSIM of the 50 by 50 button crop at least 0.90. These thresholds are proposals: no measured baseline exists, and the earlier font result (SSIM 0.18 to 0.36) says a naive stroke rendering can miss badly |
| CRC-8, CRC-16, CRC-32 | Bit-at-a-time routines; build a table in RAM only where a loop is hot | tens of bytes of code each against 256 (IP27, IP35 CRC-8), 16 words (CRC-16 parity), 1,024 (CRC-32) | exact output equality against the stock table for every byte value, plus the stock checksums of sample records |
| Character-class table | Function of the code, or a table filled once in RAM | under 100 bytes | equal to the stock table for all 257 entries |
| 4-bit audio step table | none, if both sampled chimes are dropped; otherwise keep 89 16-bit values (178 bytes) | 178 bytes or zero | exact equality |
| Keyboard layouts, strings, environment defaults, SCSI sequencer, base I/O monitor stream | not generated | unchanged | n/a |
| Packer for what remains (code and text) | Measure upkr, Shrinkler and ZX0 against the current LZMA stream with the existing `tools/pack` measure command on the real dual image; switch only for a measured win on both size and decode time | decoder 544 to 656 bytes against 3,620 | decode time inside the cold-path allowance of the dual-image design; byte-identical round trip |

Two order-of-work consequences:

- The chime is the cheapest and largest first step: it removes stored audio on the Indy and Octane, and makes the O2's
  and Indigo2's tune table a note list, with the synthesiser already ported and tested.
- The fonts and icons are the risky part and should start with a single prototype (font 0) judged by the gate above;
  its numbers decide whether the rest follow the same method.

## Open questions and risks

- SGI's logo and tagline are trademarked artwork. A generator that reproduces them is still a reproduction. The
  project's earlier boot-art decision records the owner's stance on "real logos"; this note does not decide it.
- Whether the owner accepts a different Indy and Octane chime is a product decision, not a technical one.
- The Indy and Octane font, logo and icon data sizes are not measured; the Octane's tunes 1 and 2 are not sized.

## Unverified

- No SGI image was opened for this note, so the Indy, Indigo2 and Octane asset sizes and the Indy's tune spectra are
  unmeasured, and every Part 1 size is either computed from committed ranges or taken from a reverse-engineering page.
- The Indy and Indigo2 tune details rest on a reverse-engineering page that read public PROM source in part; the
  frame counts and play lengths are therefore rated inferred.
- The Octane decoder's algorithm is not identified; nothing was run on hardware; the Indy and Octane chimes were never
  heard or captured.
- Decoder sizes are from `mips64-linux-gnu-gcc`, assembled or compiled and measured, not run. The Shrinkler figure
  includes N64-specific wait code. The fixed-point voice is C, not Rust.
- Shrinkler's and upkr's compression ratios and speeds on our data were not measured. The "on par with Shrinkler"
  statement is upkr's author's.
- The sizecoding.org size figures and the MUZAK58 size are second-hand, from search results; the site itself did not
  load. Clinkster's licence was not found. Demozoo and Pouet were not searched exhaustively.
- The IMA table fit search was a bounded grid, not a proof that no formula exists.
- All proposed thresholds in Part 3 are proposals to be validated on a prototype, not established limits.

## Sources

- Sointu: https://github.com/vsariola/sointu (README, `CHANGELOG.md`, licence MIT)
- 4klang: https://github.com/gopher-atz/4klang (MIT)
- Oidos: https://github.com/askeksa/Oidos (`LICENSE.md`, `player/oidos.asm`)
- WaveSabre: https://github.com/logicomacorp/WaveSabre
- Shrinkler: https://github.com/askeksa/Shrinkler (`LICENSE.txt`, `decrunchers/ShrinklerDecompress.S`)
- libdragon compression code: https://github.com/DragonMinded/libdragon/tree/trunk/src/compress (Unlicense)
- upkr: https://github.com/exoticorn/upkr (README, `c_unpacker/unpack.c`, `asm_unpackers/unpack_riscv.S`)
- ZX0: https://github.com/einar-saukas/ZX0; Salvador: https://github.com/emmanuel-marty/salvador
- Rust 1.82 release notes: https://blog.rust-lang.org/2024/10/17/Rust-1.82.0/
- libm: https://crates.io/crates/libm
- smolhershey: http://canonical.org/~kragen/sw/dev3/smolhershey.md.html
- Hershey terms: https://github.com/kamalmostafa/hershey-fonts (`hershey.txt`)
- minf and single-line fonts: https://github.com/golanlevin/p5-single-line-font-resources
- VGAtonic 4x6 font: https://hackaday.io/project/6309-vga-graphics-over-spi-and-serial-vgatonic
- ALICE-Font: https://github.com/ext-sakamoro/ALICE-Font
- sizecoding.org (synth table, MUZAK58): http://www.sizecoding.org/wiki/4K_Intro and http://www.sizecoding.org/wiki/MUZAK58
- In this repository: `docs/research/spike-prom-assets.md`, `docs/research/specs/spec-fw-audio-chime.md`,
  `docs/research/specs/spec-ip24prom-p.md`, `-y.md`, `docs/research/specs/spec-ip30prom-m.md`,
  `docs/research/elite-packers.md`, `docs/designs/dual-boot-image.md`, `docs/designs/prom-boot-art.md`,
  `ip32/prom/firmware/assets.d/`, `ip32/prom/firmware-modules.json`, `ip27/prom/data.txt`, `ip35/prom/data.txt`
- In `chips` at `06dee598cbba`: `platforms/ip22/boot-chime.md`, `platforms/ip30/prom-boot-tune.md`,
  `platforms/ip32/prom-assets.md`, `platforms/ip22/prom-software.md`
