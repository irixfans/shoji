# D-0035: Register definitions are generated from the RE repositories at a cited commit

- Date: 2026-11-27
- Decided by: owner
- Status: in force; nothing built

## Context

The graphics drivers need register layouts for six boards. Our reverse-engineering repositories keep them as reviewed definitions and generate Rust from them (`generated/rust`). Copying values by hand, with a commit named, lets the two drift and loses the grade on each field.

## Decision

shoji's register definitions are generated from the reverse-engineering repositories' generated definitions at a cited commit, never copied by hand. The generated code builds `no_std` for MIPS. A change to a layout is made in the repository it came from and picked up by moving the cited commit.

## Alternatives rejected

Copying constants with the commit named; deriving them from the emulator models (ruling 24).

## Consequences

The generation step and the commit pin belong in the build, with a check that fails when a pinned definition and the committed output differ. Where a repository has no definitions yet (REX3 in newport, request G1) the driver waits for them. The same rule applies to any chip crate that moves to generated definitions, but this record decides it for graphics only.

## Links

- [graphics section 3.4](../designs/graphics.md#34-register-definitions)
- [D-0016](D-0016-driver-sources-ruling-24.md)
