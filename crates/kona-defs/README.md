# kona-defs

Register, token and word definitions of the InfiniteReality2 (KONA) pipe, copied unchanged from the kona reverse-engineering repository's
`generated/rust/src` ([D-0035](../../docs/decisions/D-0035-register-definitions-are-generated.md)). Modules: `hip`, `fm`, `xmap`, `voc`, `dac`,
`dacidx`, `dispreq`, `query`, `token`, `words`, `xg`, `ucode`. `PIN` names the repository, the commit (`0707fd947f60fa5fc502a3e8120dac34ea83a66c`, kona main on 2026-12-11; the earlier pins were `e72a3f91`, `c52b63b0` and `ce3ae213`) and each file's SHA-256; a layout
changes in kona and `tools/defs-pin/defs-pin update` copies the files at a new commit. `tools/defs-pin/defs-pin check` fails when a file differs from its digest.

**Serves** the InfiniteReality head ([graphics-kona](../../docs/designs/graphics-kona.md)): `kona` takes its XG layout from `xg` and its firmware-file constants from `ucode`.

**Not here:** the DG and GE register modules (the repository generates them; they are not pinned in this crate yet), per-token word counts
(prose in the repository only), a slot table, and a map from `token` names to the headers' names. See the
[graphics notebook](../../docs/notebooks/graphics.md).
