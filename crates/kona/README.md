# kona

The InfiniteReality (KONA) pipe's XIO widget below the drivers, without firmware: the byte-lane probe, the XG attach
sequence, the map RAM test, the command writer with the finish rule for a cut command, and the display head's
image-write push and solid fills.
Design: [graphics-kona](../../docs/designs/graphics-kona.md), steps B, D and the fill half of E.

- `probe`: `probe_lanes` sends the textport sync probe (`1, 9, 0`, reply `0x1234abcd`) under each of six candidates, IRIX's
  `SYS_END` setting first and then cleared, each over the three `mmio::Lane` rules, and returns the first that answers.
  `None` means refuse the mode. `start_arm` is the ARM start from the EEPROM that `bring_up` runs before one retry.
- `attach`: `bring_up` checks identity and classification, finds the lanes, runs `attach` (the four recorded writes, see
  `steps`) and the map RAM test. `Pipe::writer` builds the `cmd-core` writer for the command page.
- `mapram`: `test` writes `0x10000000 | index` to every entry and reads it back; `entries` is the count from the classification word.
- `wire`: the wire-length table (payload words after the token; a command's length adds the token), `owed` (the finish rule
  as data: the words a cut command still owes, written as `PAD_WORD` zeros and no more) and the writer's framing and flow status. `Writer::pad` is the STOP-time finish.
- `xg`: hand-written XG layout, each constant flagged K14.
- `tokens`: the words of the six commands a push sends and the three a fill sends, with the payload counts hard-coded from
  the design's table (kona-defs has none for host tokens) and the recorded 24-bit and 8-bit graphics-context and set-up words.
- `gdi`: `Chip`, `gdi_core::Chip` over the XG window. `push` sends `X_LOADGC`, `X_PIX_SETUP`, `X_LOADPOS`, `X_LOADCLIP`,
  `X_PIX_WRITE`, `X_PIX_FINISH` by FIFO; the pixel write is streamed in bursts of at most the FIFO's free room because it is
  longer than the FIFO and `Writer::send` takes no command that long, with the accounting exact after every word so `pad` can
  finish it. `fill` sends `X_LOADGC`, `X_LOADCLIP`, `X_BOX` (and `X_LOADPOS` once, first). Copies, text, patterns, the pointer
  and the 8-bit palette are declined (K9, K10), so the platform pushes them.

## Gaps

- No Onyx2 NT boot exists, so none of this has run against a guest or a model: host tests only, against a scripted pipe.
  QEMU's `onyx2-rack` refuses `product=ir2`, so a bench would need `ir2e` or `ir3`, not the InfiniteReality this head drives.
  The probe passes on QEMU's model by construction and proves nothing about silicon.
- K14: XG, DG and GE definitions are not in kona-defs. The tokens in `wire::WIRE` come from kona-defs's descriptive names,
  not the header names, and that map is unconfirmed. `X_BOX6` and `X_LOADPOS` are the least certain.
- The widget control register's target-widget and credit fields, the water marks at `+0x74`, and the interrupt destination
  and vector words have no known field positions; `attach` takes the control fields from the caller and leaves the others
  out (interrupts stay off). The write that clears `+0x6c` writes zero, clear semantics unread.
- Which rule the host window and command page follow is taken as one rule for the whole window; the widget block and map RAM are
  plain. The probe tests the command page and the mailbox only.
- A pixel write's pixel-word count is the caller's (`XFramer::pixels`); `tokens::pixel_words` holds the formula for the plain pixel sizes only.
- The writer syncs per word: `cmd-core` has no per-command policy, and the design's flush after each command is a subset of it.
  Its cost is unmeasured.
- No Windows NT boot of any Onyx2 topology exists, so the head is code-complete with host tests only: a model in the tests reads the
  word stream back into pixels, which shows the push and a fill agree with each other and the push reproduces the mirror, not that
  the pipe does.
- K1: the start-up sequence that puts the pipe in the 24-bit or 8-bit pixel mode is unassembled, so `Mode` takes the recorded
  words on trust and nothing here sets the mode up.
- K3: the byte order is found by the probe, and `Lanes` only moves the stores. A push builds its words as a big-endian server's
  (first 8-bit pixel in the high byte, a 32-bit pixel as it sits in a big-endian mirror), which is inferred; a little-endian
  mirror needs the answer first.
- K15: coordinate conventions. A box is sent as the module's clip repaint sends it, high edges minus one, with no y offset
  (the module's is the stereo eye offset, zero in mono, inferred); the kona note reads the fill path's high edge as exclusive,
  which would leave a fill one pixel short. `BOX_HIGH_EDGE_ADJUST` is the one line to change. A clip rectangle is sent with
  exclusive high edges, as the full-screen form `1, 0, 0, w, h` is; the push's destination is the x and y of two header words
  (inferred), and a fill clips to its own rectangle because the platform hands the chip no clip.
- The push is by FIFO only; the DMA form waits on pinned memory (open question 2). So a full-screen push is about 1.3 million stores.
- `fill` and `push` do not drain the writer: `fence` is not implemented.
