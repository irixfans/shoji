# gr2

The Express (GR2) board of the Indigo, Indigo2 and Indy XZ, below the drivers: the board probe, the byte-lane probe,
the microcode image checker, the HQ2 and GE7 loaders and the text-mode start as an ordered list over `gr2-defs`.
Design: [graphics-gr2](../../docs/designs/graphics-gr2.md), step 1 and the console-set half of steps 3 and 4.

- `probe`: `probe` reads the probe word, the four board ports and the geometry-engine slots in the vendor kernel's
  order and refuses a board with no probe word, a zero revision or back end, monitor code 6 or 14, or a flat-panel
  adapter on the I2C window (revision 4 and up). `attach` decodes the ports of a board that is already running
  without any store, for a driver that must not disturb the text console. `probe_lane` finds the
  byte-lane rule for the byte ports through XMAP5 chip 0's address-low port; it returns `None` unless exactly one rule
  round-trips, and the caller must then refuse the start.
- `image`: `Image::parse` checks magic, header, exact record length, terminator, record addresses and every record's
  checksum. `Checker::full` also requires one of the listed lengths and SHA-256s (the four published `hq2.bin` and
  `ge7.bin`), and `Checker::pair` that both come from one release. No microcode bytes are in the repository; the
  checker takes the user's files. `console_pair` identifies the two console pairs (the kernel's, without `RECTCOPY`, and the
  PROM's, with it) by SHA-256.
- `load`: `load_hq2` and `load_ge7` store and read back as the vendor loaders do. The GE7 verify walk applies the
  `0x7f` and `0x03dfffff` masks.
- `bringup`: the text-mode start as an ordered list of ops, executed by `text_start` on a `Bus` (the window plus the MC reset and
  the INT2 latch pulse, which the HAL supplies because they differ by host). Boards below revision 4 and from 4 up differ in the
  clock load (a 56-bit serial store, LSB first) and the display-ID tables; both are ops. Tests record the sequence against the one
  written out from the gr2 pages and compare word for word.
- `timing`: `Timing::parse` splits the user's VC1 `.u` timing file (2176 bytes, four blocks) into SRAM loads and the clock
  bytes for 60 or 72 Hz; `Rate::for_monitor` picks the set from the monitor code.
- `palette`: `load` writes XMAP5 colour-table entries of the text page through the broadcast port, polling the status word first; `load_at` takes any index.
- `cursor`: VC1's 32 by 32 hardware cursor. `glyph_words` makes the two planes (black, white; an inverting pixel has none), `load` writes
  them at SRAM 0xa00, registers 0x26 and 0x20 and colour-table entries 0x1c01 to 0x1c03, `position` writes registers 0x22 and 0x24
  (and the frame table, register 0, when the x rule switches it) and `show` sets or clears `sysctl` bits 4 and 5. `gdi::Chip` uses them for
  `set_pointer`, `move_pointer` and `restore_pointer`.
- `text`: `TextHead` is `hal_display::Head` over the board: it runs the text start, sets the text colours, fills with
  `RECTI2D` and draws a glyph as a background box plus one foreground box per run of set bits (the glyph token's operands are read now: width on the token, then rows in the strip, words per row, x and y offsets, two advances and 18 row words, bottom row first, established from the PROM routine; the head keeps boxes because the console tokens' y origin is not settled: the gr2 header says y runs from the bottom, this head sends it from the top, inferred). `copy_up` reports false (no `RECTCOPY` in the kernel's console microcode).
- `display`: the firmware stage's display-node configuration (`SGI-GR2`, one window, width and height) parsed from the registry's
  resource descriptor. `loader`: `IOCTL_CHECK_UCODE`, the miniport's check of the user's `hq2.bin` and `ge7.bin` against the
  full pair (IRIX 6.5's).
- `token`: `color` (slot 402) and `recti2d` (slot 405) as a command, the token's address and its operand words; the first word goes to the
  slot, the rest to the data port at `+0x4077c`. `fifo`: `Fifo::send` polls the status word's count (bits 12:6, depth 63, overflow reads as no
  room), bursts whole commands in what fits and gives up after a bounded wait, marking the board dead (`cmd-core`'s accounting).
- `gdi`: `Chip` is the display DLL's head (`gdi_core::Chip`). `push` writes a dirty rectangle of the 8-bit mirror as runs of one colour, each
  `COLOR` plus `RECTI2D` (5 words), a run merged downward while the next row repeats it exactly. `fill` takes a solid fill as the same pair
  and declines a colour over 255. Copy and glyphs are declined. y is from the top of the screen for both tokens: **inferred**
  (only `RECTCOPY` is known to run from the bottom).
- The tests run a board model that executes the two tokens into a framebuffer and print the step 3 baseline, stores per scene
  (`cargo test -p gr2 -- --nocapture the_baseline`): 5 words for a solid screen, 5 a run in general, so a checkerboard costs 5 per pixel.

Clock bytes, VC1 timing images and the microcode come from the user's media through `Data`.

## Gaps

- **The full microcode is verified, not started.** Starting it needs the host's graphics reset, which the HAL owns, so `gr2.sys`
  only checks the files (`IOCTL_CHECK_UCODE`). The console pair is what runs; hardware acceleration beyond the two tokens is later.
- The revision 4 and up start (clock, `INIT` class, monitor decode, I2C) is built from the gr2 pages and tested against our own model
  only.
- Which byte lane the byte ports answer on from a little-endian CPU is unknown (request GR2-9); the probe finds it
  at run time instead of assuming it.
- The text head has no scroll by copy on the kernel's console pair.
- The cursor's plane order (plane A is colour 0x1c01, plane B 0x1c02) and the y rule (the PROM text port's, without the kernel's extra
  term) are inferred, and which screen lines a mode under 1280 by 1024 occupies is unknown, so a screen under 1026 wide has no cursor.
- Word stores and the status read go through the probed lane rule like the narrow ports. Whether word accesses need it at all is the same
  open question as GR2-9 (the design reads them as byte-order neutral, which `Lane::Through` is).
- The token catalogue is hand-written for the two tokens used, not generated (request GR2-10).
- No emulator boots NT with this board (iris's xz model is in bring-up), so the head is code-complete with host tests only. The board model
  in the tests is ours, built from the gr2 pages, and shows nothing about the hardware.
- The XMAP5 colour-table pass writes zero entries 256 to 8191 after the text colours, as the kernel does; the
  text port reloads its colours itself, so a head built on this must too.
