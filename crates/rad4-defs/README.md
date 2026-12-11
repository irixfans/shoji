# rad4-defs

Register definitions of the PsiTech RAD4 board (its PLX 9060-compatible bus interface, RGB561 RAMDAC, timing banks and keyboard-mouse controller), copied
unchanged from the psitech reverse-engineering repository's `generated/rust/src/rad4.rs` ([D-0035](../../docs/decisions/D-0035-register-definitions-are-generated.md)).
`PIN` names the repository, the commit (`48ab95b`, psitech main on 2026-12-10; the earlier pin was `08a2a1e`, tag `defs-20261128`) and the file's SHA-256. `tools/defs-pin/defs-pin check` fails when the file differs.

**Serves** nothing yet: `crates/rad4` still holds its own constants (follow-up in the graphics notebook).
