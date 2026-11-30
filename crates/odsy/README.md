# odsy

The VPro (Odyssey) chip crate over [`odsy-defs`](../odsy-defs), step 1 of the [VPro design](../../docs/designs/graphics-odsy.md#10-order-of-work).

- `probe`: the widget identity and strap word (revision nibble as the shipped driver accepts it, memory size), `probe_lane` (the one `mmio::Lane`
  rule under which the identity reads), and `microcode_ready` (the start-up probe word, for bring-up).
- `fifo`: `cmd-core`'s poll-then-burst writer with status0 bit 17 as the flow gate, a burst of 1,024 words, command framing from the count field
  (bits 13:10), and `mmio::Lane` as the store rule. One `sync` per burst is the default; `SyncPolicy::PerWord` is the shipped drivers' form,
  kept until a measurement says otherwise. `Stage` collects chunks into bursts.
- `words`: the quad fill (19 words and the 4-word quick settle) and the PIO pixel cell (state, full settle, destination box, per-row pairs and
  bursts of at most 14 pixels, end, restore), as the public OpenBSD console driver sends them. The cell leaves out that driver's cell-sized quad
  fill; whether the pixel path needs the state it leaves is unknown. Expected streams are kept in `tests/data/` and written from the driver's source, not from the encoder.
- `gdi`: the display driver head. `fill` is the quad and `push` is cells at most 16 pixels wide; copy, glyphs and the pointer punt. `Chip::bus`
  does not count.

Not here: overlapping or any hardware copy, DMA, bring-up, modes, context switch and every row the design rates below observed.

## Bench

Code-complete only. VPro becomes bench-ready when `octane2-desktop` runs with a V12 fitted (the graphics notebook's judgement, 2026-11-29): its
two NT checks run on a VGA fixture with the board kept out. QEMU fits the board with `-M octane2 -device sgi-odyssey,slot=widget-11,product=v12`
(the pipe is also the default unless `-vga none`; `fuel` has a V12 at `widget-13`, `onyx350` and `tezro` at `widget-12`, and `octane` refuses VPro).
QEMU's model matches the microcode load by its stores, so it cannot prove the lane probe.

## Product, revision, sources, build and test

Product: the VPro (Odyssey) graphics board, as fitted to the Octane2, Fuel, Onyx350 and Tezro. Chip revision: the widget identity's revision
nibble, accepted as the shipped driver accepts it (`0x1`-`0x3` and `0x9`-`0xf`, established in `odsy-defs`); the probe reports the nibble and
refuses the rest. Sources: `odsy-defs`, pinned to the odsy reverse-engineering repository at `ed2b34b`; the public OpenBSD console driver for the
quad fill and PIO cell word streams; the [VPro design](../../docs/designs/graphics-odsy.md).

Test: `cargo test -p odsy` runs on the host, in the toolchain image under `tools/build check`. The data files in `tests/data/` are the expected streams.
No_std: `cargo build --locked --release -p odsy --target ip32/targets/<mips|mipsel>-r5000-none.json -Zjson-target-spec -Zbuild-std=core,compiler_builtins`.
