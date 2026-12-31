# gr2

The Express (GR2) board of the Indigo, Indigo2 and Indy XZ, below the drivers: the board probe, the byte-lane probe,
the microcode image checker, the HQ2 and GE7 loaders and the text-mode start as an ordered list over `gr2-defs`.
Design: [graphics-gr2](../../docs/designs/graphics-gr2.md), step 1 and the console-set half of steps 3 and 4.

- `probe`: `probe` reads the probe word, the four board ports and the geometry-engine slots in the vendor kernel's
  order and refuses a board with no probe word, a zero revision or back end, monitor code 6 or 14, or a flat-panel
  adapter on the I2C window (revision 4 and up). `attach` decodes the ports of a board that is already running
  without any store, for a driver that must not disturb the text console. `probe_lane` finds the
  byte-lane rule for the byte ports through XMAP5 chip 0's address-low port: byte and half-word accesses at +3 and +2 of the
  port's word first (the host contract's advice, and what the vendor code issues), then the three word-store rules, of which exactly one
  must round-trip; it returns `None` otherwise and the caller must refuse the start.
- `image`: `Image::parse` checks magic, header, exact record length, terminator, record addresses and every record's
  checksum. `Checker::full` also requires one of the listed lengths and SHA-256s (the four published `hq2.bin` and
  `ge7.bin`), and `Checker::pair` that both come from one release. No microcode bytes are in the repository; the
  checker takes the user's files. `console_pair` identifies the two console pairs (the kernel's, without `RECTCOPY`, and the
  PROM's, with it) by SHA-256.
- `load`: `load_hq2` and `load_ge7` store and read back as the vendor loaders do. The GE7 verify walk applies the
  `0x7f` and `0x03dfffff` masks.
- `stream`: the recorded-store stream of the `TOKENS` escape ([design 8.3](../../docs/designs/graphics-gr2.md)): each record is checked against the slots
  with a word in the 6.5 `hq2.bin`, and `gdi`'s head replays a good stream through the FIFO writer only while the full microcode runs. Nothing starts
  the full microcode or records a stream yet, so no board has run it.
- `bringup`: the text-mode start as an ordered list of ops, executed by `text_start` on a `Bus` (the window plus the MC reset and
  the INT2 latch pulse, which the HAL supplies because they differ by host). Boards below revision 4 and from 4 up differ in the
  clock load (a 56-bit serial store, LSB first) and the display-ID tables; both are ops. Tests record the sequence against the one
  written out from the gr2 pages and compare word for word.
- `timing`: `Timing::parse` splits the user's VC1 `.u` timing file (2176 bytes, four blocks) into SRAM loads and the clock
  bytes for 60 or 72 Hz; `Rate::for_monitor` picks the set from the monitor code.
- `palette`: `load` writes XMAP5 colour-table entries of the text page through the broadcast port, polling the status word first; `load_at` takes any index.
- `cursor`: VC1's 32 by 32 hardware cursor. `place` takes the `Picture` (height, flat panel) for the kernel's y term. `glyph_words` makes the two planes (black, white; an inverting pixel has none), `load` writes
  them at SRAM 0xa00, registers 0x26 and 0x20 and colour-table entries 0x1c01 to 0x1c03, `position` writes registers 0x22 and 0x24
  (and the frame table, register 0, when the x rule switches it) and `show` sets or clears `sysctl` bits 4 and 5. `gdi::Chip` uses them for
  `set_pointer`, `move_pointer` and `restore_pointer`.
- `text`: `TextHead` is `hal_display::Head` over the board: it runs the text start, sets the text colours, fills with
  `RECTI2D` and draws a glyph as its background box and then `CMOV2I` and `DRAWCHAR` (the cell's rows bottom row first, one
  halfword a row with the leftmost pixel in bit 15, strips of 18 rows with one `CMOV2I` each; the token is transparent). The
  console tokens count y from the bottom, so `RECTI2D` and `CMOV2I` take `height - 1 - y` (`token::recti2d_top`; inferred, see
  the commit that settled it). A cell cut off by the picture's last line keeps its clipped box and draws no glyph. `copy_up` reports
  false (the text head does not use `RECTCOPY`).
- `display`: the firmware stage's display-node configuration (`SGI-GR2`, one window, width and height) parsed from the registry's
  resource descriptor. `loader`: `IOCTL_CHECK_UCODE`, the miniport's check of the user's `hq2.bin` and `ge7.bin` against the
  full pair (IRIX 6.5's).
- `token`: `color` (slot 402), `recti2d` (slot 405), `cmov2i` (406) and `drawchar` (408, 25 words) as a command, the token's address and its operand words; the first word goes to the
  slot, the rest to the data port: `+0x4077c` with the kernel's console pair, `+0x40000` (slot 0, as the PROM's routines send them)
  with the PROM's. `rectcopy` (409) is the PROM pair's screen copy (gr2 `platforms/express/pipeline.md` at 4ce69fde3e67). `fifo`: `Fifo::send` polls the status word's count (bits 12:6, depth 63, overflow reads as no
  room), bursts whole commands in what fits and gives up after a bounded wait, marking the board dead (`cmd-core`'s accounting).
- `gdi`: `Chip` is the display DLL's head (`gdi_core::Chip`). `push` writes a dirty rectangle of the 8-bit mirror as runs of one colour, each
  `COLOR` plus `RECTI2D` (5 words), a run merged downward while the next row repeats it exactly. `fill` takes a solid fill as the same pair
  and declines a colour over 255. `glyphs` is one `COLOR`, then `CMOV2I` and `DRAWCHAR` for each strip of 32 columns by 18 rows of
  each glyph (the mirror already holds the text, so an opaque background is the platform's own fill); a colour over 255 or a
  glyph not wholly on the screen is declined and the platform pushes the rest. A screen copy is `RECTCOPY`, one token for each pass of 4864 / ((width + 3) / 4) lines, y the top row counted down in
  the 1024-line space, when the HQ2 microstore word of slot 409 is not zero (`load::has_copy`; the loader zeroes it for an image
  without the routine); else it is declined and pushed. y is sent from the bottom
  (`recti2d_top`): **inferred**.
- The tests run a board model that executes the two tokens into a framebuffer and print the step 3 baseline, stores per scene
  (`cargo test -p gr2 -- --nocapture the_baseline`): 5 words for a solid screen, 5 a run in general, so a checkerboard costs 5 per pixel.

Clock bytes, VC1 timing images and the microcode come from the user's media through `Data`.

## Gaps

- **The full microcode is verified, not started.** Starting it needs the host's graphics reset, which the HAL owns, so `gr2.sys`
  only checks the files (`IOCTL_CHECK_UCODE`). The console pair is what runs; hardware acceleration beyond fills, glyphs and the copy is later.
- The revision 4 and up start (clock, `INIT` class, monitor decode, I2C) is built from the gr2 pages and tested against our own model
  only.
- Which byte lane the byte ports answer on from a little-endian CPU is unknown (request GR2-9); the probe finds it
  at run time instead of assuming it. A word store to a port is not a neutral fallback: iris's colour table port takes a
  word as a whole packed entry and its VC1 takes a half-word as the register value, so the narrow accesses come first.
- The text head does not scroll by copy. Whether the PROM's pair also takes data at `+0x4077c` is unknown.
- The cursor's plane order (plane A is colour 0x1c01, plane B 0x1c02) is inferred. Its y register is the kernel's rule, the pointer's
  line in the picture (`cursor::Picture::line`: `max(0, y + height - 1024)`, or `max(0, y)` for the flat panel) less the hot spot plus the
  timing file's adjustment; that the pointer's y is top-origin in a 1024-line space, with a short CRT picture in the bottom rows, is a
  reading of the kernel's constants (inferred). The probe refuses a panel, so only the CRT picture is reachable. A screen under 1026 wide
  has no cursor.
- `DRAWCHAR` and the origin (gr2 `platforms/express/pipeline.md`, "DRAWCHAR row words"): the words sent are established from the PROM and kernel text-port routines (a halfword a row zero-extended, two as `first << 16 | second`, 18 row words after six header words, the count word saying how many count, the first row word the glyph's bottom row). That the board draws the top bit as the leftmost pixel and the first row at the bottom is a software expectation from the PROM banner reading upright only that way (inferred); the kernel's text port sends one halfword a row and a wider glyph in 16-pixel columns, which is what the head sends for an 8-pixel cell. The console tokens' bottom-origin y is from NetBSD and the kernel's constants (inferred). Neither has been seen on a board.
- Word stores (the FIFO's tokens and the microcode loads) and the status read carry the same value in both byte orders; only the byte and half-word ports follow the probed lane rule (`Fifo` takes no lane). That word accesses are neutral is inferred (design table, host contract 12).
- The token catalogue is hand-written for the two tokens used, not generated (request GR2-10).
- NT runs on this board in iris only; the board model in the tests and iris's are both built from the gr2 pages and show nothing about the hardware.
- The XMAP5 colour-table pass writes zero entries 256 to 8191 after the text colours, as the kernel does; the
  text port reloads its colours itself, so a head built on this must too.
