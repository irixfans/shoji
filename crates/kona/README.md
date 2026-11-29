# kona

The InfiniteReality (KONA) pipe's XIO widget below the drivers, without firmware: the byte-lane probe, the XG attach
sequence, the map RAM test, and the command writer with the finish rule for a cut command.
Design: [graphics-kona](../../docs/designs/graphics-kona.md), step B.

- `probe`: `probe_lanes` sends the textport sync probe (`1, 9, 0`, reply `0x1234abcd`) under each of six candidates, IRIX's
  `SYS_END` setting first and then cleared, each over the three `mmio::Lane` rules, and returns the first that answers.
  `None` means refuse the mode. `start_arm` is the ARM start from the EEPROM that `bring_up` runs before one retry.
- `attach`: `bring_up` checks identity and classification, finds the lanes, runs `attach` (the four recorded writes, see
  `steps`) and the map RAM test. `Pipe::writer` builds the `cmd-core` writer for the command page.
- `mapram`: `test` writes `0x10000000 | index` to every entry and reads it back; `entries` is the count from the classification word.
- `wire`: the wire-length table, `owed` (the finish rule as data: the words a cut command still owes, written as `PAD_WORD`
  zeros and no more) and the writer's framing and flow status. `Writer::pad` is the STOP-time finish.
- `xg`: hand-written XG layout, each constant flagged K14.

## Gaps

- No Onyx2 NT boot exists, so none of this has run against a guest or a model: host tests only, against a scripted pipe.
  The probe passes on QEMU's model by construction and proves nothing about silicon.
- K14: XG, DG and GE definitions are not in kona-defs. The tokens in `wire::WIRE` come from kona-defs's descriptive names,
  not the header names, and that map is unconfirmed. `X_BOX6` and `X_LOADPOS` are the least certain.
- The widget control register's target-widget and credit fields, the water marks at `+0x74`, and the interrupt destination
  and vector words have no known field positions; `attach` takes the control fields from the caller and leaves the others
  out (interrupts stay off). The write that clears `+0x6c` writes zero, clear semantics unread.
- Which rule the host window and command page follow is taken as one rule for the whole window; the widget block and map RAM are
  plain. The probe tests the command page and the mailbox only.
- A pixel write's pixel-word count is the caller's (`XFramer::pixels`); the formula is not in this crate.
- The writer syncs per word: `cmd-core` has no per-command policy, and the design's flush after each command is a subset of it.
  Its cost is unmeasured.
