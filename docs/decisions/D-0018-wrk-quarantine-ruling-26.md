# D-0018: Windows Research Kernel notes: one quarantined writer, reviewed into a clean directory

- Date: 2026-11-24
- Decided by: owner (replan ruling 26)
- Status: in force

## Context

The XP and XP x64 kernel-HAL contract for the Visual Workstation cannot be had from shipped binaries alone, and the WRK stays out of every other read path.

## Decision

A quarantined writer may read the WRK and write contract facts in our words: exports and imports, calling conventions, structure layouts, ordering requirements, with no code, pseudo-code, comments or file structure. Drafts live in `docs/research/wrk-drafts/`, which implementers never open. A reviewer who has not read the WRK clears each note into `docs/research/xp-hal-contract/`, the only place implementers read. The writer never writes or reviews shoji code.

## Alternatives rejected

Letting implementers read the WRK; treating the WRK like a shipped binary.

## Consequences

Everyone else keeps the no-WRK rule. This effort never opens either directory beyond their READMEs.

## Links

- [wrk-drafts README](../research/wrk-drafts/README.md)
- [xp-hal-contract README](../research/xp-hal-contract/README.md)
- [AGENTS.md, Sources](../../AGENTS.md)
