# port-core

What the video miniports share ([shared graphics design, 1](../../docs/designs/graphics-shared.md#1-answer-first)), so a head's miniport keeps only its board: finding, mapping, mode set and palette.

- `req`: `in_buf` and `out_buf` over a pointer and length, and the `IOCTL_SAY` line.
- `modes`: the mode type with a **source** (PROM, cited, user file) on every entry, and the check that index 0, the boot mode, is first.
- `shared`: allocating the shared block and answering the private request that hands it to the display driver. The block's layout is not defined yet.
- `pin`: the `PinnedMemory` trait (lock, map, write back, invalidate), implemented by each miniport over the video port. Nothing implements it yet.
- `nt` (feature): the same helpers over `VIDEO_REQUEST_PACKET`, the `QUERY_*_MODE` and `SET_CURRENT_MODE` answers, `IOCTL_SAY` and the hand-over request.

Used by `drivers/newport`. The O2's and the RAD4's miniports still carry their own copies.

**Build and test.** Everything but `nt` runs on the host without kits (`tools/build host-tests`). The `nt` feature needs the DDK headers (`NT_DDK_FARM`, see [nt-bindings](../nt-bindings/README.md)); with it, `tests/newport_parity.rs` runs the old Newport miniport's mode answers and `IOCTL_SAY` arm, transcribed, against the shared code on the driver's own mode table.
