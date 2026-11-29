# newport-defs

Register definitions of Newport's REX3 raster engine (`rex3`) and the Indigo Entry board's REX1 (`rex1`), copied unchanged from the newport
reverse-engineering repository's `generated/rust/src` ([D-0035](../../docs/decisions/D-0035-register-definitions-are-generated.md)). `PIN` names the
repository, the commit (`85d42ef`, tag `defs-20261128b`) and each file's SHA-256; the files are never edited here. Change a layout in the newport
repository, then run `tools/defs-pin/defs-pin update`. `tools/defs-pin/defs-pin check` (run by `tools/build check`) fails when a file differs from its digest.

**Not here:** the Newport colour map, VC2 and XMAP9 registers (the repository has pages, no generated definitions). `crates/newport` still holds its own constants.
