# odsy-defs

Register definitions of the Odyssey (VPro) graphics subsystem, copied unchanged from the odsy reverse-engineering repository's `generated/rust/src`
([D-0035](../../docs/decisions/D-0035-register-definitions-are-generated.md)). Modules: `board`, `buzz`, `compositor`, `display`, `dma`, `pbj`, `texture`.
`PIN` names the repository, the commit (`ed2b34b`, tag `defs-20261128`) and each file's SHA-256; a layout changes in odsy and
`tools/defs-pin/defs-pin update` copies the files at a new commit. `tools/defs-pin/defs-pin check` fails when a file differs from its digest.

**Serves** the VPro head ([graphics-vpro](../../docs/designs/graphics-odsy.md)); nothing uses it yet.

**Not here:** a token or slot catalogue and wire lengths. `buzz` holds a few named microcode words, not a table. See the
[graphics notebook](../../docs/notebooks/graphics.md).
