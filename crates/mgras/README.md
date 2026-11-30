# mgras

The IMPACT (MGRAS) board's chip crate: identity read and byte-lane probe, the numeric FIFO packet writer
with bounded waits, the six-write solid fill, glyph rows, a read-only board-state check, and the `Chip` head
the display driver DLL links. `no_std`, over `mmio::Io`, tested on the recording double. Registers come from
`mgras-defs`.

Every packet is a numeric register write (a software expectation from the public driver and gr4's
`2d-transactions` page). gr4 defines no GL command tokens yet, so none is encoded. Nothing here initialises
the board; `check_state` only reads.

What is assumed, not known:

- The 64-bit packet store uses the lane the identity probe found. A read cannot confirm it.
- The FIFO writer sends while the level in the low byte of `0x020008` is below the driver's high threshold
  `0x47`. The FIFO's depth, the burst size (16) and the wait bound (1000 reads, 10 us apart) are not measured.
- A glyph background's 12-bit fields are the component shifted left four. The low nibble's treatment on the
  board is unknown, and gr4's two descriptions of the driver disagree for components that have one set.
- Glyph rows past 8 columns, and the 9 to 16 form's one-row arming, are inferred from the driver's loop.
  The `Chip` head does not draw glyphs; the encoder is here for the next batch.

Model gaps (from the QEMU `sgi-mgras` manual page, not run): the model reads FIFO status as always empty, so
the poll-timeout path and the open-command report cannot be exercised on it; it takes only the console fill
and glyph rows, so the burst and block pixel writes would be logged unimplemented; whether it answers the busy
word at `0x020200` was not checked.

## Product, revision, sources, build and test

Product: the IMPACT (MGRAS) graphics board of the Octane. Chip revision: the HQ3 identity word's revision nibble (31:28) is reported and not checked;
the crate accepts the part and manufacturer pair `0xc003` and `0x2aa`, which `mgras-defs` rates inferred. Sources: `mgras-defs`, pinned to the gr4
reverse-engineering repository at `077eb45`; the public driver and gr4's `2d-transactions` page; the [IMPACT design](../../docs/designs/graphics-mgras.md).

Test: `cargo test -p mgras` runs on the host, in the toolchain image under `tools/build check`.
No_std: `cargo build --locked --release -p mgras --target ip32/targets/<mips|mipsel>-r5000-none.json -Zjson-target-spec -Zbuild-std=core,compiler_builtins`.
