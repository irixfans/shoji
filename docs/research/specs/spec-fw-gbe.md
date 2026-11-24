# O2 PROM `firmware` segment (4.18): GBE display bring-up, rendering-engine drawing operations and the uncached tile pool

Reviewed against the shipped segment; the reviewed pages are in the chips repository, platforms/ip32/prom-firmware-gbe.md (commit 7e43e2f8).

Written from the shipped 4.18 `firmware` segment (flat image at `0x81000000`, run-time addresses), from the stock
request trace of QEMU's `o2` (R10000 offering, console=d, AutoLoad=No) up to the first `Option? `, and from the
rebuild's own run compared request for request against it. Grades: **established** = read in the instructions and
reproduced by the run comparison; **observed** = seen in the stock trace; **inferred** = what a name or value means;
**not run** = read in the instructions, never executed by the serial-console boot (the graphical console runs it,
and that run is not part of this comparison). Register names follow the public Linux `gbefb` and NetBSD `crmfb`
drivers where those name a register.

Rebuilt in `windo2/prom/firmware/src/{gbe_display,gbe_display_regs,dma_tile_pool,dma_tile_pool_regs}.rs`. The module
map's names are kept for the entry points other code calls (`display_init`, `console_jumper_selects_display`,
`dma_tile_pool_init`, `dma_tile_pool_fn_002bac`, `freeTile`, and the ten entries of the console driver's drawing
table). The map's descriptions of three bring-up steps mislead: the routine it calls "program timing" resets the
rendering engine's frame-buffer tables, the "colour map and cursor" one builds the frame buffer's tile tables, and the
"enable output" one loads the gamma ramp.

## Where it sits in the start-up

The init chain runs, in this order: an empty hook, `dma_tile_pool_init`, `display_init(reason)`, the service
initialisation, `apply_av_timing`, the memory sizing and clear. `display_init` runs on every boot, console variable
or not (established, observed: the d capture performs the whole bring-up).

## State (all read by later code; names are the rebuild's)

The controller's three register bases (rendering engine `0xb5000000`, CRIME `0xb4000000`, GBE `0xb6000000`), the
text "CRM", the chosen timing (a pointer into the timing table), the width and height in pixels, the flat-panel
identity code and "panel present" flag, the result of the 0x7f probe on the panel bus, a 128-byte EDID buffer, the four
frame words (`FRM_SIZE_TILE`, `FRM_SIZE_PIXEL`, list address `0x00d60000`, control `0x00d60001`), a cached CRM
revision, and the pen position and colour of the drawing operations. Stock keeps these in RAM at `0x81060a80` to
`0x81060b84` and `0x810557c0` to `0x810557c8` and `0x810720c0` to `0x810720c8`; the rebuild keeps them as
statics at other addresses (nothing outside the module reads them yet).

## `display_init(reason)` (0x8100dde4; established)

1. Map the registers (below).
2. `getenv("console")`; the display is wanted when it is set and starts with `g` or `G`, or, when it starts with anything
   else, when the console jumper selects the display (the MACE ISA word at `0xbf31000c`, bit 1 clear). A null
   variable never wants it, and the jumper is not read then.
3. Read the low word of CRIME's ID (`0xb4000004`). Only when it is `0xa1` (the O2's CRIME) does anything else happen.
4. `gbe_quiesce`. If the display is wanted: choose the timing, reset the rendering engine's tables, load the gamma ramp,
   stop or unfreeze the timing counter, build the frame-buffer tile tables, program the timing and DMA, finish (cursor).
   If not: when a flat panel was seen, call the panel-off routine of the i2c module for it (`0x84` panels use a different one), write
   `0x80000000` to the timing counter register (`VT_XY`) and `0x020aa000` to CTRLSTAT.
5. `getenv("no_gbe_reset_war")`; when unset or empty run the reset-war probe (4.18 only).

The d boot (console=d, CRIME ID `0xa1`, the console jumper clear) takes the full bring-up (observed): the jumper test
returns true, so the display is brought up even though the console is serial.

## Register map used (offsets from `0xb6000000` unless noted)

CTRLSTAT 0, DOTCLOCK 4, VT_XY `0x10000` (bit 31 freezes), VT_XYMAX `0x10004`, VT_VSYNC `0x10008`, VT_HSYNC `0x1000c`,
VT_VBLANK `0x10010`, VT_HBLANK `0x10014`, VT_FLAGS `0x10018`, FP_HDRV `0x10028`, FP_VDRV `0x1002c`, FP_DE `0x10030`,
VT_HPIX_EN `0x10034`, VT_VPIX_EN `0x10038`, VT_HCMAP `0x1003c`, VT_VCMAP `0x10040`, DID/CRS/VC start `0x10044` to
`0x1004c`, overlay width in tiles `0x20000` (control `0x20008`, status `0x20004`), frame size in tiles `0x30000`,
in pixels `0x30004`, frame status `0x30008`, frame control `0x3000c`, DID status `0x40000`, control `0x40004`, mode registers `0x48000`
(32 words), colour map `0x50000`, colour-map FIFO `0x58000`, gamma map `0x60000` (256 words), cursor position `0x70000`, control `0x70004`, colours `0x70008`/`0x7000c`,
glyph RAM `0x78000` (64 words). Rendering engine (`0xb5000000`): interface buffer `0x400`/`0x408`, frame-buffer TLBs A, B,
C at `0x1000`, `0x1200`, `0x1400`, pixel pipeline `0x2000` to `0x21f8`, start offset `+0x800`, queue status `0x4000`
(depth in bits 24:18). The rendering engine's registers are written as words except the TLB entries and the
pipeline-clear block, which are doublewords.

## Bring-up steps (the d capture runs them all; request order and values established)

**Register mapping** (`gbe_map_registers`, 0x8100c4a0): store the three bases, `strncpy` "CRM" into 16 bytes, read
CTRLSTAT; when `CTRLSTAT & 0x300aa000` is zero write `0x020aa000`. A byte the stock stores last (from four bits that
the mask has already cleared) is always zero.

**Quiesce** (0x8100db6c): read CTRLSTAT, mask `0x300aa000`; only when the result is `0x300aa000` or `0x000aa000` and VT_XY bit 31 is clear
does it act: clear bit 0 of overlay control, of frame control, bit 16 of DID control (a 1000 us delay after each), poll up to 10000 times
(10 us) the three live status words (frame bit 0, overlay bit 0, DID bit 16) until each reads 1, then write `(frame control & ~1) + 0x20` and poll
up to 20000 times for frame status to equal it. In the capture (CTRLSTAT already `0x03ffffd1` with VT_XY frozen)
it makes two reads and nothing else (observed).

**Timing choice** (0x8100c6cc): the i2c module scans for a monitor into the EDID buffer; when its header check fails, the
`monitor` variable picks `h`/`H` (or unset, or anything else) the 1280 by 1024 60 Hz entry and `l`/`L` the 1024 by 768
60 Hz entry; with a valid EDID the established-timing bytes 0x23 and 0x24 and a read of the rendering engine's `0x400`
choose (not run). A flat-panel identity read afterwards overrides: `0x82` gives 1024 by 768, `0x83` 1280 by 1024, `0x84` 1600 by 1024 at
50 Hz, each with "panel present" set; any other code clears it. The 0x7f probe result is stored at `0x810557c4`; width and height come
from the chosen entry. The capture takes the `monitor` path with no panel (observed): entry 9, 1280 by 1024 at 59.94 Hz, 107.245 MHz.

**Rendering-engine reset** (0x8100c860): write 0 to `0x408`, delay 10 us, zero `0x2000` and `0x2008`, then (when the start
flag is set) zero 16 doublewords at stride 0x20 in each of the three TLBs and four doubleword columns, then eight
doublewords `0x2020` to `0x2058`.

**Gamma ramp** (0x8100d1ac): delay 10 us, read CTRLSTAT once; for 256 entries write `v << 24 | v << 16 | v << 8` at `0x60000 + 4n`
where `v` is `n`, or its bit-reversed byte when the panel is not `0x82`/`0x83` and CTRLSTAT bits 12, 14, 16 and 18 are all clear. The capture
writes the identity ramp (CTRLSTAT bits set).

**Tile tables** (0x8100cb38): zero the colour map's first word; rows are `(height + 0x7f) >> 7` and tiles per row
`(width + 0x1ff) >> 9`. Each tile has a 16-bit number `0xd7 + index` (tile addresses start at `0x00d70000`, 64 KiB each); the
numbers are stored as halfwords at `0x00d60000` (the uncached view `0xa0d60000`) and, when the start flag is set, packed
four to a doubleword with each one's bit 15 set into the TLB at `0x1000 + 8 * slot`, four slots per row. Full groups of four
tiles go first; the remainder of the row is packed from the top with the filler `0x80d5` for the rest (a row of three tiles
gives `0x80d780d880d980d5`; a row with a multiple of four tiles still ends in an all-filler doubleword). Then the frame
words: `FRM_SIZE_TILE = (width & 0x1ff) >> 5` or (when zero) `tiles << 5`, ORed with `(tiles - 1) * 0x20 & 0x1fe0` in the
non-zero case; `FRM_SIZE_PIXEL = height << 16`; list `0x00d60000`, control `0x00d60001`. The pipeline is set for a full-screen
rectangle (`0x20d0`, `0x2018` = `0xf8`, `0x21b8`, `0x2070`, `0x2074` = (width-1, height-1), `0x2060` = `0x03020000`, `0x29f0`, `0x21f8`) and the
32 mode registers at `0x48000` are set to 3 (start flag set).

**Timing and DMA** (0x8100d430): in order DOTCLOCK `&= 0xffff`, VT_XYMAX 0, the six interval registers (each is two 12-bit halves
taken from the timing entry; the horizontal-blank start is `(hblank_start + htotal - 5) % htotal`, end `hblank_end - 3`), then the panel
registers, chosen by the 0x7f probe result at `0x810557c4`. When it is zero they are `FP_DE`, `FP_HDRV`, `FP_VDRV` written from four constants c1 to c4. With a panel found these are the panel code's constants (`0x82`: `0x326 0x303 0x300 0x400`; `0x83`: `0x429 0x400 0x400 0x500`; `0x84`: only c3 and c4, `0x401 0x640`, giving `FP_HDRV` = c4 and `FP_VDRV` = c3 `| 0x1000` with `VT_FLAGS &= 0x7d`; any other code under "panel present": `0xfff`). For every code except `0x84`, FP_DE = `c2 << 12 | c1`, FP_HDRV = c4, FP_VDRV = `(c3 + 1) | 0x1000`. With no panel the constants are the tile-table routine's stale locals (see Open items): `8 3 3 0` at 1280 by 1024, giving FP_DE `0x3008`, FP_HDRV 0, FP_VDRV `0x1004`. When the probe result is non-zero, FP_DE is `0xfff000`, FP_HDRV `((width + 2) & 0xfff) << 12 | 2` and FP_VDRV `((height + 1) & 0xfff) << 12 | 1`. Then the start-position words, frame size words, DOTCLOCK (`pll_n-1` in bits 13:8, `pll_p` bits 15:14, `pll_m-1` bits 7:0, bit 20),
an 11000 us delay, VT_VPIX_EN and VT_HPIX_EN `0xffffff`, VT_XYMAX = `vtotal << 12 | htotal`, frame size toggles, overlay width `0x2000` then 0, frame control, DID control 0,
a poll of the frame status bit 0 with a 1 us delay (stock: about 74000 polls; the count depends on time), a wait until VT_XY sits in the first half
of a blank interval (a poll without delay), the pixel-enable windows, and, when CTRLSTAT & `0x020aa000` shows the reset value, the panel-on routine
of the i2c module (when a panel is present) followed by CTRLSTAT := `0x300aa000`.

**Finish** (0x8100d358): cursor colours `0xffffff00`, `0xff000000`, position 0, 32 words of the cursor picture from the image
(an asset at `0x810587b0`, not committed), the rest of the glyph RAM zero, control 0.

**Reset-war probe** (0x8100d2e0): save glyph RAM word 0, write `0xdeadbeef`, read it back; equal restores the saved word;
different stops in the error blinker (code `0x800`).

**Freeze or quiesce** (0x8100dabc): when VT_XY bit 31 is clear call quiesce; otherwise write 0 to VT_XY and up to 100 times wait 1 us and check
bit 31 gone (rewriting 0 while it stays).

## Timing table (0x810554c0, sixteen 0x30-byte entries; established, plain numbers in Rust)

Fields: id, flags, width, height, refresh (milli-Hz), pixel clock (kHz), then ten halfwords (htotal, hblank start and end,
hsync start and end, vtotal, vblank start and end, vsync start and end) and the PLL words m, n, p. Entries 0, 12 and 14 are empty;
entry 13 (flags 2) is 1280 by 492 stereo. A layout test pins offsets `0x14` (htotal) and `0x28` (m). 4.8's table starts at `0x81054790`: the same entries 0, 12 and 14,
the same totals and edges, different m, n and p (entry 9: m 177, n 33, p 0), and no entry 15.

## Drawing operations (ten entries called through the console driver's table at 0x8105f1d4; not run, read in the instructions)

All take the rendering engine base first and, where they draw, wait until bits 24:18 of the queue status are below 10 (the word at `0x8105f1d0`); when the start
flag is clear they first zero `0x2000` and `0x2008`. Rows are flipped: y is stored as `height - y`.
`039bd0` display on (flag 0: panel-on routine when present, cursor control 1, CTRLSTAT `0x300aa000`) or off (panel-off, 0, `0x000aa000`);
`039c88` sets the colour byte in the four lanes of `0x20d0` and `0x3018`; `039cb4` sets colour-map entry `n` after the colour-map FIFO is
empty (revision below 2) or full (otherwise); `039d88` fills a rectangle; `039e6c` draws a pixel; `039f18` moves the pen; `039f30` draws a glyph (width up to 16,
up to 32, or in 16-pixel chunks, one stippled line per row) and advances the pen; `03a258` copies a rectangle (four directions by the
sign of the row and column displacement, the first vertex pair stored as one doubleword whose high word has the low word's sign ORed in);
`03a5a8` returns the screen width and height through two pointers; `03a5c8` sets the cursor position (CRS_0 = `(y << 16 & 0x0fff0000) | (x & 0xfff)`).
The cursor entry starts right after the size routine's delay slot, so a tool that stops at the size routine's end misses it. Pixel exactness for these is for the graphical-console comparison.

## DMA tile pool (0x81002b30 to 0x81002c70)

`dma_tile_pool_init`: head and start `0xa1100000`, then link 21 tiles of 64 KiB (the last link 0), end `0xa1250000` (observed in the d capture: the
stores of the links, four per pass). `dma_tile_pool_fn_002bac` pops the head (0 when empty; not run). `freeTile(tile)` checks that the tile is inside
the pool and 64 KiB aligned (panic "freeTile: invalid tile address" otherwise, and it carries on), writes a doubleword 0 to CRIME's memory-control
register, clears the tile, pushes it (not run; the ethernet and display drivers call it).

## Open items

- The stale-locals constants above are graded established from the routines' frames; they depend on the resolution (1024 by 768 gives `6 2 2 0`). Whether the real GBE cares about flat-panel edges with no panel attached is unknown; nothing on QEMU's O2 reads them.
- The quiesce poll waits for the live enable words to read 1; the kernel's equivalent waits for them to clear. Which polarity the hardware follows is open.
- The stored "ctrl bits" byte, the RE queue limit (stock reads the word at `0x8105f1d0`, which is also the drawing table's entry count) are constants here.
- The graphical console run (pixel exactness of the drawing operations, EDID path, flat panels) is not exercised by the d comparison.
