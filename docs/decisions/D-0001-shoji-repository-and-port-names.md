# D-0001: The Windows side lives in a repository called shoji, with Win-plus-SGI port names

- Date: 2026-11-22
- Decided by: owner
- Status: in force

## Context

The first plan kept plans and research in Launcher and had no home for HALs, drivers and firmware. NT for MIPS and the x86 Visual Workstation work needed one place for Windows-side code.

## Decision

The repository is named shoji (a Japanese paper window). Machine ports take Win-plus-SGI names: windigo for the Indigo family, windy for the Indy, windo2 for the O2. Later ports follow the pattern (origint, ip35, ip30, vixnt). Plans, designs and notebooks now live in shoji too.

## Alternatives rejected

Keeping plans in Launcher until the project had its own repository (the earlier plan's stance). Collision checks on the other names are in the naming note.

## Consequences

Every port directory and its README follow this layout. The plan.md text that says plans stay in Launcher is stale.

## Links

- [plan.md, Decisions](../plan.md)
- [naming collisions](../research/naming-collisions.md)
