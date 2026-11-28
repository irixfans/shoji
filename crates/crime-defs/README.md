# crime-defs

Register definitions of the O2's rendering engine (`re`), memory transfer engine (`mte`) and GBE (`gbe`), copied unchanged from the crime
reverse-engineering repository's `generated/rust/src` ([D-0035](../../docs/decisions/D-0035-register-definitions-are-generated.md)).
Each register is a module with its `OFFSET`, and each field a module with `SHIFT`, `MASK`, `get`, `set` and its named values, graded as the
repository grades them (established, inferred). `PIN` names the repository, the commit (`c35c46c`, tag `defs-20261128`) and each file's SHA-256; the files are
never edited here. A layout is changed in the crime repository, and `tools/defs-pin/defs-pin update` copies the files at a new commit
and rewrites `PIN`. `tools/defs-pin/defs-pin check` (run by `tools/build check`) fails when a file differs from its digest.

**Serves** `crates/gbe` (the mode set), `crates/crime` (the display driver head) and through them `drivers/crime` and `drivers/crime-dll`.
The O2's CRIME 1.5 and GBE 1.1 as the repository cites them.

**Not here:** the definitions of CRIME's own registers, MACE and VICE (the repository generates them; nothing here uses them yet).
