# gr2-defs

Register definitions of the GR2 (Express) board's `hq2`, `ge7`, `re3`, `xmap5`, `vc1_express`, `clock`, `bt457` and `bt475`, copied unchanged from the gr2
reverse-engineering repository's `generated/rust/src` ([D-0035](../../docs/decisions/D-0035-register-definitions-are-generated.md)). `PIN` names the
repository, the commit (`ee7fe13`, tag `defs-20261128`) and each file's SHA-256; the files are never edited here. Change a layout in the gr2 repository,
then run `tools/defs-pin/defs-pin update`. `tools/defs-pin/defs-pin check` (run by `tools/build check`) fails when a file differs from its digest.

**Not here:** the FIFO slot table and RE3's registers (the repository has neither).
