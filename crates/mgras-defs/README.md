# mgras-defs

Register definitions of the IMPACT (MGRAS) graphics subsystem, copied unchanged from the gr4 reverse-engineering repository's `generated/rust/src`
([D-0035](../../docs/decisions/D-0035-register-definitions-are-generated.md)). Modules: `mgras` (board), `hq3`, `re4`, `pp1`, `te1`, `ge11`, `xtalk`.
Each register is a module with its `OFFSET` and fields, graded as the repository grades them. `PIN` names the repository, the commit (`077eb45`, tag
`defs-20261128b`) and each file's SHA-256; a layout changes in gr4 and `tools/defs-pin/defs-pin update` copies the files at a new commit.
`tools/defs-pin/defs-pin check` fails when a file differs from its digest.

**Serves** the IMPACT head ([graphics-mgras](../../docs/designs/graphics-mgras.md)); nothing uses it yet.

**Not here:** the geometry-engine token catalogue, FIFO slots and wire lengths (the repository has prose for the tokens, no generated data). The
[graphics notebook](../../docs/notebooks/graphics.md) lists what is present and missing.
