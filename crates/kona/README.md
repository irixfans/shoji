# kona

The InfiniteReality (KONA) pipe's XIO widget below the drivers: the byte-lane probe, the XG attach
sequence, the map RAM test, the command writer with the finish rule for a cut command, and the display head's
image-write push and solid fills, and what the miniport and display driver need of it (the display node the stage writes, the KX window, the private request that hands the DLL what the attach found).
Design: [graphics-kona](../../docs/designs/graphics-kona.md), steps B, D and the fill half of E.

- `lanes`: `Lanes` (the `mmio::Lane` rule and the `SYS_END` setting the probe chose) and `Rule`, the writer's store rule over it.
- `probe`: `probe_lanes` sends the textport sync probe (`1, 9, 0`, reply `0x1234abcd`) under each of six candidates, IRIX's
  `SYS_END` setting first and then cleared, each over the three `mmio::Lane` rules, those of the rule the identity word read under going first, and returns the first that answers.
  `None` means refuse the mode. `start_arm` is the ARM start from the EEPROM that `bring_up` runs before one retry.
- `attach`: `bring_up` checks identity (read under each lane rule) and classification (`SUBSYSTEM` must be 0), finds the lanes, runs `attach`
  (the four recorded writes, see `steps`), the map RAM test and `load_display_ids`. `paint_display_id` then paints display ID 0 over the
  screen. `Pipe::writer` builds the `cmd-core` writer for the command page.
- `board`: `probe` makes IRIX's two reads through the display-bus port (selectors `0x8800` and `0x0b00`) and `classify` names the product,
  `Kind::Ir3` (board set 5), `Kind::Ir4` (6) or `Unspecified` (anything else, which includes IR2, IR2E and Reality). `node_agrees` is the miniport's check
  that a display node naming a board matches the read.
- `display`: the display node the firmware stage writes and the miniport parses (`Config`, version 2; version 1 reads as an unspecified board).
- `kx`: the pipe through the KX window, the access path the miniport and display driver use (feature `kx`, MIPS builds only).
- `head`: `TextHead`, the pipe as the HAL's text head: solid boxes through `gdi::Chip`, which needs no firmware.
- `mapram`: `test` writes `0x10000000 | index` to every entry and reads it back; `entries` is the count from the classification word.
- `wire`: the wire-length table (payload words after the token; a command's length adds the token), `owed` (the finish rule
  as data: the words a cut command still owes, written as `PAD_WORD` zeros and no more) and the writer's framing and flow status. `Writer::pad` is the STOP-time finish.
- `stop`: the take-back at a bug check. The display driver's `Chip::with_stop` keeps the writer's `Accounting` (6 words) in the
  tail of the shared STOP block, updated in place; `take_back` reads it and pads exactly the words the open command owes. If
  the count is lost (never published, the dead flag set, or an open command the wire table cannot finish) it sends the
  privileged mop-up packet (kick `0x30000`, token `0x1f8`, kick `0x10000`, `0x103`, kick 0) instead. Every wait is bounded; a
  timeout leaves the block dead.
- `fw`: the firmware load from the four files of the user's own IRIX install (`arm1.u`, `geif.u`, `ged1b.u`, `ge11.u`; none is
  bundled). `plan` checks every file, lays the ten sections and the 56-word section directory out and reads each section through
  once; `load` then writes IRIX's order: `HH_RESET` pulse, ARM access on, the sections, the directory last, `HH_TFIFO_HI` = 5,
  ARM access off, `HH_ARM_UNSTALL`. A file that fails the checks leaves the pipe in its textport (`LoadError::Refused`, no
  register written); a read that fails mid-load leaves the ARM stalled (`Aborted`). `Files` is the host's file access; the
  miniport's is over `ZwCreateFile` in `drivers/kona`.
- `xg`: kona-defs's generated XG module under the names the attach code uses, plus the flow-controlled kick register and `ctrl_fields`, which builds the widget-control fields (interrupt target, crossbar credits, widget number) the attach adds.
- `tokens`: the words of the six commands a push sends and the three a fill sends, with the payload counts hard-coded from
  the design's table (kona-defs has none for host tokens) and the recorded 24-bit and 8-bit graphics-context and set-up words.
- `gdi`: `Chip`, `gdi_core::Chip` over the XG window. `push` sends `X_LOADGC`, `X_PIX_SETUP`, `X_LOADPOS`, `X_LOADCLIP`,
  `X_PIX_WRITE`, `X_PIX_FINISH` by FIFO; the pixel write is streamed in bursts of at most the FIFO's free room because it is
  longer than the FIFO and `Writer::send` takes no command that long, with the accounting exact after every word so `pad` can
  finish it. `fill` sends `X_LOADGC`, `X_LOADCLIP`, `X_BOX` (and `X_LOADPOS` once, first). Copies, text, patterns, the pointer
  and the 8-bit palette are declined (K9, K10), so the platform pushes them.
- `glwire`: the wire lengths of 128 GL tokens and `check`, which accepts a run only as whole commands of that table; privileged
  tokens and the packed byte and short forms are not in it. `wire::XFramer` falls back to it, so the writer's cut-command rule covers GL commands.
- `glctx`: the pipe's owner and the privileged packets of a GL context switch (deactivate and wait for event `0x101`, load or init,
  clip, read-clip, bank, activate), planned as data and run over a `Bus`. Refuses where the pages are silent: no pinned save area or
  return page, no way to wait for the event, an X token in a GL context, a switch back to the desktop.
- `glsub`: the `CREATE`, `SUBMIT`, `DELETE` and `WINDOW` sub-escapes the ICD sends and `Port`, which answers them over a `Chip` (1 done, -1 bad or given
  up, 0 unsupported), lends each GL context a slot of the miniport's pool and swaps a window's buffers. `Chip::gl_run` writes a checked run; `Chip::privileged` frames a packet with the kicks.
- `hostmem`, `events`, `startup`, `window`, `pool`: host memory named to the pipe in its two address forms and the map RAM runs behind one, the event page and the
  ARM's text channel, the start-up packets after the firmware runs (event page, desktop context, board configuration, `X_INIT`, display IDs), a window's clip, bank, swap and
  display-ID painting words, and the record the miniport hands the display driver. None has run on a pipe; K3 (the lanes of words the pipe writes into host memory) is
  taken from the register lane rule as a software expectation.

## Gaps

- The Onyx 350 attach (`ip35::attach`) reads the crossbar's identity word from widget 0's window (offset 4, under the pipe's lane rule; that this is the
  word the kernels read through their `0x92000000e0000000` alias is inferred), plans (`ip35::plan`: the window `0x9200000000000000 + (nasid << 33) + (widget << 24)`,
  the crossbar's credit rule, the widget-control fields and the Hub's request-buffer entry, `hub::prb_value`: NACK counters cleared, overflow count 1, credits in the low
  byte, bit 42 for mode 2, at the kernels' node alias `0x9200000001c00000 + (nasid << 33) + 0x198 + 8 * i`), writes the entry through the node's local alias, then `bring_up`s with the
  planned control word. The interrupt target is the Bedrock's widget (11 on the Onyx 350: observed once). A crossbar word that does not read refuses and writes nothing (chips `platforms/ip35/graphics-widget-attach.md`,
  kona `platforms/ir/ip35-attach.md`, `reset-and-interrupts.md`). The model's credits, link speed and interrupt route for the pipe are unknown. `display` still computes the window as `widget << 24`, the Onyx2's form. Which widget the
  Onyx 3000's N-brick pipe sits on is unknown, and nothing attaches it. Per kona `ir4-against-ir3.md` the Onyx 350's IR4 has the same
  registers and firmware as IR3; what this crate models of the difference is `board::Kind` (board set 6, texture code 6).
- A pipe with no firmware (QEMU's model) has no pinned memory and no event page: `Port` stays power-up-only, one context runs and a second answers unsupported.
  On a pipe whose firmware ran, a window overlapped by another is clipped by an obscured flag and no window-ID painting (K6), `wnd_changed` does nothing, and the
  first clip a new context draws with is unknown.
- It has run against QEMU's `sgi-kona` model only (`onyx2-rack`, `product=ir3`; the rack refuses `ir2`): the stage attaches, the
  miniport attaches again and the DLL fills and pushes, in `onyx2-kona-desktop`. The probe passes on the model by construction and
  proves nothing about silicon. The model has no firmware, so `kona.sys` loads none and sends no start-up packets (K1): the model draws from power-up.
  The firmware load and the start-up packets have run on host tests with made-up files and a scripted pipe only.
- The widget block follows the lane rule like the rest of the window. On the model a little-endian processor reads the identity
  word byte-reversed (lane `Reversed`), so `bring_up` reads it under each rule and every attach write goes through the rule.
  The design's "widget block is plain" was wrong for the model; what hardware does is K3.
- A full map RAM test is 262144 entries, minutes of KX accesses on the model, so `bring_up` takes how many to test (the stage and
  miniport pass 4096). Not every entry is tested.
- The DG and GE definitions are not in kona-defs yet. The tokens in `wire::WIRE` come from kona-defs's descriptive names,
  not the header names, and that map is unconfirmed. `X_BOX6` and `X_LOADPOS` are the least certain.
- The water marks at `+0x74` and the interrupt destination and vector words are generated now but not written: `attach` takes
  the widget-control fields from the caller and leaves the rest out (interrupts stay off). The write that clears `+0x6c` writes zero, clear semantics unread.
- Which rule the host window and command page follow is taken as one rule for the whole window; the widget block and map RAM are
  plain. The probe tests the command page and the mailbox only.
- A pixel write's pixel-word count is the caller's (`XFramer::pixels`); `tokens::pixel_words` holds the formula for the plain pixel sizes only.
- The writer syncs per word: `cmd-core` has no per-command policy, and the design's flush after each command is a subset of it.
  Its cost is unmeasured.
- NT has booted on QEMU's pipe model only (`onyx2-kona-desktop`, `-gdi-scene`, `-stop`), which draws without firmware. The firmware-loaded path has host
  tests only: a model in the tests reads the word stream back into pixels, which shows the push and a fill agree with each other and the push
  reproduces the mirror, not that the pipe does.
- The mop-up packet is inferred to work from inside a half command (kona `command-cut-short.md` section 4), needs the pipe-setup
  packet to have been sent (`kona.sys` sends it only when the firmware loaded, so never on the model), and the interface may read it as payload. The pad of a half image
  write paints black into its own box; the HAL's STOP text then covers it. The 13-word template for the HAL's text head does
  not fit beside the accounting in the block's 16-word tail; how the HAL learns it is open (graphics-shared S6).
- K1: the start-up packets are built (`startup::run` and `paint_desktop`, which `kona.sys` sends once the firmware loaded) and give the
  desktop its 24-bit display ID, but no pipe has run them. The sequence for the 8-bit pixel mode is not built, so `Mode` takes the recorded words
  on trust.
- K3: the byte order is found by the probe, and `Lanes` only moves the stores. A 32-bit pixel is the word `0x00RRGGBB` from NT's
  little-endian mirror, which the model draws as that colour (a 16 x 8 image write read back exactly); 8-bit pixels still pack first
  pixel in the high byte, which is inferred and has not run.
- K15: coordinate conventions. A box's high corner is exclusive, as is a rectangle's: `X_BOX` sends x + width and y + height
  with no minus one, `X_RECT` sends x and y as signed halfwords and width and height as unsigned ones (kona `box-edge-rule.md`,
  a software expectation, not a hardware measurement; the model agrees: a box sent with the corner minus one left the last row
  and column unpainted). No y offset is added (the module's is the stereo eye offset, zero in mono, inferred). A clip rectangle
  is sent with exclusive high edges, as the full-screen form `1, 0, 0, w, h` is; the push's destination is the x and y of two
  header words (inferred), and a fill clips to its own rectangle because the platform hands the chip no clip.
- The push is by FIFO only; the DMA form waits on pinned memory (open question 2). So a full-screen push is about 1.3 million stores.
- `fill` and `push` do not drain the writer: `fence` is not implemented.
- The firmware load follows IRIX's order and the section table of kona `devices/hip` (graded established for 6.5.30m's files);
  whether another release's files lay out the same is unknown, so a file whose header differs is refused. What holds the ARM
  between the `HH_RESET` pulse and the unstall is unknown; what `SYS_END` does to the stores through `HH_ARM_DATA_INCR` is unknown
  (each file word is stored as the number its big-endian bytes make, under the lane rule like any register); the directory's
  record order across tags is the load order, which the ARM's search by tag does not depend on. IRIX's `KONA_VERIFYUCODE` read-back
  is not done. The directory's `occmask` and flags words are IRIX's defaults (15, 0x82); the miniport does not read overrides.
  After the load the textport is gone; `kona.sys` then sends the start-up packets (K1), which no pipe has run, so whether a loaded pipe shows a desktop is unknown.
